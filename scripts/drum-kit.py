#!/usr/bin/env python3
"""Generate the Jam drum kit (assets/drums/*.pcm) with the ElevenLabs sound-effects API.

Needs ffmpeg and an API key in ELEVENLABS_API_KEY or ~/.config/elevenlabs/api_key.
Each drum is generated a few times; the take with one clean transient wins.
Output: raw signed 16-bit little-endian mono at 32 kHz, embedded by src/audio.rs.

    python3 scripts/drum-kit.py            # all drums
    python3 scripts/drum-kit.py snare hat  # just these

Raw takes are kept in DRUM_KIT_CACHE (default /tmp/fretmodes-drums) and reused, so
re-running after changing the trimming costs no credits; delete a take to regenerate it.
"""

import array
import json
import math
import os
import subprocess
import sys
import tempfile
import urllib.request

RATE = 32_000
TAKES = int(os.environ.get("DRUM_KIT_TAKES", "8"))
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "drums")
CACHE = os.environ.get("DRUM_KIT_CACHE", "/tmp/fretmodes-drums")

# name: (prompt, seconds to generate, seconds kept, decay time constant in s,
#        expected brightness 0 = dark .. 1 = bright)
KIT = {
    "kick": ("Loud punchy kick drum, one single isolated hit with a short decay, rock drum kit sample", 1.5, 0.45, 0.12, 0.0),
    "snare": ("Loud crisp snare drum, one single isolated hit with a short decay, rock drum kit sample", 1.5, 0.38, 0.09, 0.5),
    "hat": ("Loud closed hi-hat cymbal, one single isolated tick with a short decay, drum kit sample", 1.5, 0.12, 0.03, 1.0),
    "open_hat": ("Open hi-hat cymbal hit played with a drumstick, short sizzle, drum kit sample", 1.5, 0.55, 0.2, 1.0),
    "rim": ("Loud snare drum cross-stick rim click, one single isolated knock with a short decay, drum kit sample", 1.5, 0.18, 0.04, 0.6),
    "crash": ("Single bright crash cymbal hit with natural decay, studio recording, one shot", 3.0, 1.8, 0.7, 1.0),
}


def api_key():
    key = os.environ.get("ELEVENLABS_API_KEY")
    if not key:
        with open(os.path.expanduser("~/.config/elevenlabs/api_key")) as f:
            key = f.read()
    return key.strip()


def generate(prompt, seconds, key):
    body = json.dumps({"text": prompt, "duration_seconds": seconds, "prompt_influence": 0.6}).encode()
    req = urllib.request.Request(
        "https://api.elevenlabs.io/v1/sound-generation?output_format=mp3_44100_128",
        data=body,
        headers={"xi-api-key": key, "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def to_pcm(mp3, keep, tau):
    """Cut the first hit: from just before its attack, `keep` seconds, shaped to decay with time
    constant `tau`, faded out and normalised.

    ElevenLabs takes vary a lot in level, so the onset is found relative to the take's own peak,
    and the take is decoded as floats so quiet ones keep their resolution when normalised.
    Returns the cut and the take's original peak in dBFS.
    """
    with tempfile.NamedTemporaryFile(suffix=".mp3") as f:
        f.write(mp3)
        f.flush()
        out = subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-i", f.name,
             "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
            check=True, capture_output=True,
        ).stdout
    x = array.array("f")
    x.frombytes(out)
    peak = max((abs(v) for v in x), default=0.0)
    if peak < 1e-4:
        return array.array("h"), -120.0
    onset = next(i for i, v in enumerate(x) if abs(v) > 0.1 * peak)
    start = max(0, onset - RATE // 1000)
    n = min(int(keep * RATE), len(x) - start)
    fade = n // 4
    shaped = []
    for i in range(n):
        g = math.exp(-max(0, start + i - onset) / RATE / tau)
        if i >= n - fade:
            g *= 0.5 + 0.5 * math.cos(math.pi * (i - (n - fade)) / fade)
        shaped.append(x[start + i] * g)
    gain = 0.9 * 32767 / max(abs(v) for v in shaped)
    cut = array.array("h", (int(max(-32767, min(32767, v * gain))) for v in shaped))
    return cut, 20 * math.log10(peak), decay(x[onset:], tau)


def decay(x, tau):
    """Cost of how far the take's own decay is from the wanted one: |log(t20 / wanted t20)|.

    t20 is the time from the loudest 5 ms to the envelope staying 20 dB below it.
    """
    win = RATE // 200
    env = [math.sqrt(sum(v * v for v in x[i:i + win]) / win) for i in range(0, len(x) - win, win)]
    if not env:
        return math.inf
    pk = max(env)
    at = env.index(pk)
    last = max((i for i, e in enumerate(env) if e > 0.1 * pk), default=at)
    t20 = max(last - at, 1) * win / RATE
    return abs(math.log(t20 / (tau * math.log(10))))


def score(pcm, raw_db, decay_cost, brightness):
    """Lower is better: a quiet take, a late peak, a second hit, a decay too long or too short,
    or the wrong brightness all cost."""
    if len(pcm) < RATE * 0.05:
        return math.inf
    win = RATE // 200  # 5 ms
    env = [math.sqrt(sum(x * x for x in pcm[i:i + win]) / win) for i in range(0, len(pcm) - win, win)]
    peak = max(env)
    if peak < 3000:
        return math.inf
    peak_at = env.index(peak)
    cost = peak_at * 2.0  # every 5 ms of late attack costs 2
    cost += max(0.0, -30 - raw_db)  # a faint take is mostly noise once normalised
    cost += 15 * decay_cost
    # A second transient: the envelope climbing back above 40% of the peak after it fell.
    low = peak
    for e in env[peak_at + 1:]:
        low = min(low, e)
        if e > 0.4 * peak and e > 2.5 * low:
            cost += 50
            break
    zc = sum(1 for a, b in zip(pcm, pcm[1:]) if (a < 0) != (b < 0)) / len(pcm)
    cost += 40 * abs(min(zc / 0.25, 1.0) - brightness)
    return cost


def take(name, t, prompt, seconds):
    path = os.path.join(CACHE, f"{name}-{t + 1}.mp3")
    if not os.path.exists(path):
        mp3 = generate(prompt, seconds, api_key())
        with open(path, "wb") as f:
            f.write(mp3)
    with open(path, "rb") as f:
        return f.read()


def main():
    os.makedirs(OUT, exist_ok=True)
    os.makedirs(CACHE, exist_ok=True)
    names = sys.argv[1:] or list(KIT)
    for name in names:
        prompt, seconds, keep, tau, bright = KIT[name]
        takes = []
        for t in range(TAKES):
            pcm, raw_db, d = to_pcm(take(name, t, prompt, seconds), keep, tau)
            s = score(pcm, raw_db, d, bright)
            print(f"{name} take {t + 1}: score {s:.1f}, peak {raw_db:.0f} dB, decay off by {d:.2f}")
            takes.append((s, t, pcm))
        s, t, pcm = min(takes, key=lambda x: (x[0], x[1]))
        if s == math.inf:
            sys.exit(f"{name}: no usable take (see {CACHE}); delete them to regenerate")
        with open(os.path.join(OUT, f"{name}.pcm"), "wb") as f:
            f.write(pcm.tobytes())
        print(f"{name}: kept take {t + 1}")


if __name__ == "__main__":
    main()
