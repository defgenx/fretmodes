#!/usr/bin/env python3
"""Extract the guitars and the bass of the Jam band (assets/instruments/*.bin) from a SoundFont.

The samples come from FluidR3_GM by Frank Wen (MIT licence), found in Debian's
fluid-soundfont-gm package as /usr/share/sounds/sf2/FluidR3_GM.sf2.

    python3 -I scripts/instruments.py FluidR3_GM.sf2          # write the instruments
    python3 -I scripts/instruments.py FluidR3_GM.sf2 --list   # list the presets

Each zone of a preset (one recorded note and the key range it covers) is rendered as a
one-shot: its loop unrolled and the SoundFont's volume envelope applied, so the app only has
to play it back faster or slower. Output per instrument, little-endian:
    u32 zone count, then per zone: u8 lowest key, u8 highest key, f32 pitch of the recording
    (MIDI, fractional), u32 sample rate, u32 sample count, that many i16.
"""

import array
import math
import os
import struct
import sys

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "instruments")
RATE = 24_000
# name: (bank, program, seconds kept)
WANTED = {
    "nylon": (0, 24, 2.2),
    "steel": (0, 25, 2.2),
    "jazz": (0, 26, 2.0),
    "clean": (0, 27, 2.0),
    "drive": (0, 29, 2.0),
    "bass": (0, 33, 1.8),
}
VELOCITY = 100


def chunks(data, off, end):
    while off < end:
        cid, size = struct.unpack_from("<4sI", data, off)
        yield cid, off + 8, size
        off += 8 + size + (size & 1)


def parse(path):
    data = open(path, "rb").read()
    assert data[:4] == b"RIFF" and data[8:12] == b"sfbk", "not a SoundFont"
    lists = {}
    for cid, off, size in chunks(data, 12, len(data)):
        if cid == b"LIST":
            lists[data[off:off + 4]] = (off + 4, off + size)
    smpl = None
    for cid, off, size in chunks(data, *lists[b"sdta"]):
        if cid == b"smpl":
            smpl = array.array("h")
            smpl.frombytes(data[off:off + size])
    pd = {cid: data[off:off + size] for cid, off, size in chunks(data, *lists[b"pdta"])}

    def records(name, fmt):
        n = struct.calcsize(fmt)
        return [struct.unpack_from(fmt, pd[name], i) for i in range(0, len(pd[name]), n)]

    phdr = records(b"phdr", "<20sHHHIII")
    pbag = records(b"pbag", "<HH")
    pgen = records(b"pgen", "<Hh")
    inst = records(b"inst", "<20sH")
    ibag = records(b"ibag", "<HH")
    igen = records(b"igen", "<Hh")
    shdr = records(b"shdr", "<20sIIIIIBbHH")
    return smpl, phdr, pbag, pgen, inst, ibag, igen, shdr


def zones(bags, gens, first, last):
    """Generator lists of the zones of one preset or instrument; the global zone comes first."""
    out = []
    for b in range(first, last):
        g0, g1 = bags[b][0], bags[b + 1][0]
        out.append({op: amt for op, amt in gens[g0:g1]})
    return out


def key_range(g):
    if 43 not in g:
        return (0, 127)
    v = g[43] & 0xFFFF
    return (v & 0xFF, v >> 8)


def vel_range(g):
    if 44 not in g:
        return (0, 127)
    v = g[44] & 0xFFFF
    return (v & 0xFF, v >> 8)


def secs(tc, default):
    return default if tc is None else 2 ** (tc / 1200)


def render(smpl, sh, g, keep):
    """One zone as floats at its own rate: loop unrolled, volume envelope applied."""
    name, start, end, sloop, eloop, rate, pitch, corr, _, _ = sh
    off = lambda fine, coarse: g.get(fine, 0) + 32768 * g.get(coarse, 0)
    start += off(0, 4)
    end += off(1, 12)
    sloop += off(2, 45)
    eloop += off(3, 50)
    loops = g.get(54, 0) in (1, 3) and eloop > sloop + 8
    n = int(keep * rate)
    x, pos = [], start
    for _ in range(n):
        if pos >= end:
            if not loops:
                break
            pos = sloop
        if loops and pos >= eloop:
            pos = sloop + (pos - eloop)
        x.append(smpl[pos] / 32768)
        pos += 1
    attack = secs(g.get(34), 0.001)
    hold = secs(g.get(35), 0.0)
    decay = secs(g.get(36), 1e9)
    sustain_db = g.get(37, 0) / 10
    # FluidSynth's reading of the envelope: decay is linear in dB, 96 dB over `decay` seconds.
    for i in range(len(x)):
        t = i / rate
        if t < attack:
            gain = t / attack
        elif t < attack + hold:
            gain = 1.0
        else:
            db = min(96 * (t - attack - hold) / decay, sustain_db if sustain_db > 0 else 1e9)
            gain = 10 ** (-db / 20)
        x[i] *= gain
    # A short fade at the end, wherever it falls.
    fade = min(len(x), rate // 20)
    for i in range(fade):
        x[len(x) - fade + i] *= 0.5 + 0.5 * math.cos(math.pi * i / fade)
    atten = 10 ** (-0.4 * g.get(48, 0) / 200)
    root = g.get(58, -1)
    root = pitch if root < 0 else root
    tune = g.get(51, 0) * 100 + g.get(52, 0) + corr
    return [v * atten for v in x], rate, root - tune / 100


def resample(x, src, dst):
    if src == dst:
        return x
    step = src / dst
    return [
        x[int(p)] + (x[min(int(p) + 1, len(x) - 1)] - x[int(p)]) * (p - int(p))
        for p in (i * step for i in range(int(len(x) / step)))
    ]


def measured_pitch(x, rate, nominal):
    """The pitch the recording actually sounds at (MIDI, fractional), measured where notes are
    heard: 50 to 450 ms after the attack. Real strings ring a few cents off what the SoundFont says."""
    w = x[int(0.05 * rate):int(0.45 * rate)]
    period = rate / (440 * 2 ** ((nominal - 69) / 12))
    if len(w) < 3 * period:
        return nominal
    ac = lambda lag: sum(a * b for a, b in zip(w, w[lag:]))
    lags = range(max(2, int(period * 0.97)), int(period * 1.03) + 2)
    best = max(lags, key=ac)
    y0, y1, y2 = ac(best - 1), ac(best), ac(best + 1)
    den = y0 - 2 * y1 + y2
    p = best + (0.5 * (y0 - y2) / den if den else 0)
    measured = 69 + 12 * math.log2(rate / p / 440)
    # Trust the measurement only near the SoundFont's own figure.
    return measured if abs(measured - nominal) < 0.3 else nominal


def instrument_zones(parsed, bank, program):
    smpl, phdr, pbag, pgen, inst, ibag, igen, shdr = parsed
    pi = next(i for i, p in enumerate(phdr[:-1]) if (p[2], p[1]) == (bank, program))
    pz = zones(pbag, pgen, phdr[pi][3], phdr[pi + 1][3])
    out, seen = [], set()
    for pg in pz:
        pvlo, pvhi = vel_range(pg)
        if 41 not in pg or not pvlo <= VELOCITY <= pvhi:
            continue
        ii = pg[41]
        iz = zones(ibag, igen, inst[ii][1], inst[ii + 1][1])
        glob = iz[0] if 53 not in iz[0] else {}
        for z in iz:
            if 53 not in z:
                continue
            g = dict(glob)
            g.update(z)
            lo, hi = key_range(g)
            plo, phi = key_range(pg)
            lo, hi = max(lo, plo), min(hi, phi)
            vlo, vhi = vel_range(g)
            if lo > hi or not vlo <= VELOCITY <= vhi:
                continue
            sh = shdr[g[53]]
            # Stereo pairs: keep the left (or mono) half. Layers covering the same keys: the first.
            if sh[9] & 4 or (lo, hi) in seen:
                continue
            seen.add((lo, hi))
            out.append((lo, hi, sh, g))
    return out


def main():
    path = sys.argv[1]
    parsed = parse(path)
    if "--list" in sys.argv:
        for p in parsed[1][:-1]:
            if p[2] == 0 and 24 <= p[1] <= 39:
                print(f"bank {p[2]} program {p[1]:3}: {p[0].split(b'\0')[0].decode()}")
        return
    os.makedirs(OUT, exist_ok=True)
    for name, (bank, program, keep) in WANTED.items():
        zs = instrument_zones(parsed, bank, program)
        blob = bytearray(struct.pack("<I", len(zs)))
        peak_all = 0.0
        rendered = []
        for lo, hi, sh, g in zs:
            x, rate, root = render(parsed[0], sh, g, keep)
            x = resample(x, rate, RATE)
            # Start at the attack: a note that begins with silence would sound late.
            peak = max((abs(v) for v in x), default=0.0)
            first = next((i for i, v in enumerate(x) if abs(v) > 0.05 * peak), 0)
            x = x[max(0, first - RATE // 1000):]
            root = measured_pitch(x, RATE, root)
            rendered.append((lo, hi, root, x))
            peak_all = max(peak_all, max((abs(v) for v in x), default=0.0))
        for lo, hi, root, x in rendered:
            pcm = array.array("h", (int(max(-32767, min(32767, v / peak_all * 0.95 * 32767))) for v in x))
            blob += struct.pack("<BBfII", lo, hi, root, RATE, len(pcm)) + pcm.tobytes()
        with open(os.path.join(OUT, f"{name}.bin"), "wb") as f:
            f.write(blob)
        print(f"{name}: {len(zs)} zones, {len(blob) // 1024} KB, keys "
              + " ".join(f"{lo}-{hi}@{root:.1f}" for lo, hi, root, _ in rendered))


if __name__ == "__main__":
    main()
