//! Synthesised guitar sound: Karplus-Strong plucked strings, a sustained drone, and the
//! backing band of the Jam tab (plucked bass and guitar over embedded drum one-shots).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::jam::{Inst, Pattern};

pub struct NoteEvent {
    pub midi: u8,
    pub at_ms: u32,
    pub velocity: f32,
}

pub enum Cmd {
    Notes(Vec<NoteEvent>),
    Drone(Option<u8>),
    /// Start, change or stop the backing track. A new pattern keeps the current place in the loop.
    Jam(Option<Pattern>),
    /// Silence the notes and the drone; a running jam carries on.
    Stop,
}

/// Notes one after another, `step_ms` apart.
pub fn sequence(midis: &[u8], step_ms: u32) -> Vec<NoteEvent> {
    midis
        .iter()
        .enumerate()
        .map(|(i, &midi)| NoteEvent {
            midi,
            at_ms: i as u32 * step_ms,
            velocity: 0.8,
        })
        .collect()
}

/// A strummed chord starting at `at_ms`.
pub fn strum(midis: &[u8], at_ms: u32) -> Vec<NoteEvent> {
    midis
        .iter()
        .enumerate()
        .map(|(i, &midi)| NoteEvent {
            midi,
            at_ms: at_ms + i as u32 * 30,
            velocity: 0.6,
        })
        .collect()
}

struct Pluck {
    buf: Vec<f32>,
    idx: usize,
    gain: f32,
    ap_c: f32,
    ap_x1: f32,
    ap_y1: f32,
}

impl Pluck {
    /// `bright` (0..1) is how much of the pick noise's treble survives the first pass.
    fn new(sr: f32, freq: f32, velocity: f32, bright: f32, seed: &mut u32) -> Pluck {
        // Loop delay = n samples - 0.5 (averaging with the *next* sample) + d (allpass) = sr/freq.
        let period = sr / freq;
        let n = ((period + 0.4).floor() as usize).max(2);
        let d = period + 0.5 - n as f32;
        let ap_c = (1.0 - d) / (1.0 + d);
        let mut lp = 0.0;
        let buf = (0..n)
            .map(|_| {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 17;
                *seed ^= *seed << 5;
                let noise = (*seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
                lp += bright * (noise - lp);
                lp * velocity
            })
            .collect();
        // Per-pass gain for a ~2 s decay to -60 dB whatever the pitch.
        let gain = 10f32.powf(-3.0 / (freq * 2.2)).clamp(0.9, 0.9995);
        Pluck {
            buf,
            idx: 0,
            gain,
            ap_c,
            ap_x1: 0.0,
            ap_y1: 0.0,
        }
    }

    fn next(&mut self) -> f32 {
        let n = self.buf.len();
        let out = self.buf[self.idx];
        let avg = self.gain * 0.5 * (out + self.buf[(self.idx + 1) % n]);
        let y = self.ap_c * avg + self.ap_x1 - self.ap_c * self.ap_y1;
        self.ap_x1 = avg;
        self.ap_y1 = y;
        self.buf[self.idx] = y;
        self.idx = (self.idx + 1) % n;
        out
    }
}

/// Drum one-shots made with ElevenLabs by `scripts/drum-kit.py`: raw s16le mono, in `Inst::DRUMS` order.
const KIT_RATE: f32 = 32_000.0;
const KIT_PCM: [&[u8]; 10] = [
    include_bytes!("../assets/drums/kick.pcm"),
    include_bytes!("../assets/drums/snare.pcm"),
    include_bytes!("../assets/drums/hat.pcm"),
    include_bytes!("../assets/drums/open_hat.pcm"),
    include_bytes!("../assets/drums/rim.pcm"),
    include_bytes!("../assets/drums/crash.pcm"),
    include_bytes!("../assets/drums/clap.pcm"),
    include_bytes!("../assets/drums/shaker.pcm"),
    include_bytes!("../assets/drums/tambourine.pcm"),
    include_bytes!("../assets/drums/ride.pcm"),
];

/// The kit decoded to floats, each sample peak-normalised.
fn kit() -> Vec<Vec<f32>> {
    KIT_PCM
        .iter()
        .map(|pcm| {
            let s: Vec<f32> = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b) as f32)
                .collect();
            let peak = s.iter().fold(1.0f32, |m, v| m.max(v.abs()));
            s.into_iter().map(|v| v / peak).collect()
        })
        .collect()
}

fn drum_index(i: Inst) -> Option<usize> {
    Inst::DRUMS.iter().position(|&d| d == i)
}

enum Src {
    Pluck(Pluck),
    Sample { drum: usize, pos: f32 },
}

struct Voice {
    src: Src,
    /// `None` for notes played from the app; the jam's instrument otherwise.
    inst: Option<Inst>,
    gain: f32,
    /// Fades to zero once the voice is muted by a newer note on the same instrument.
    env: f32,
    muted: bool,
    age: u32,
}

struct Trigger {
    at: u64,
    midi: u8,
    vel: f32,
    inst: Option<Inst>,
}

struct Seq {
    pat: Pattern,
    /// Position in the loop, in steps.
    pos: f64,
    last: Option<u32>,
}

/// Value of the playhead when no jam is running.
const NO_JAM: u32 = u32::MAX;

/// The DSP core, independent of the audio backend so it can be unit tested.
pub struct Engine {
    sr: f32,
    clock: u64,
    pending: Vec<Trigger>,
    voices: Vec<Voice>,
    drone: Option<Drone>,
    seq: Option<Seq>,
    playhead: Arc<AtomicU32>,
    kit: Vec<Vec<f32>>,
    mute_coef: f32,
    seed: u32,
}

struct Drone {
    freq: f32,
    phase: [f32; 3],
    amp: f32,
    target: f32,
}

impl Drone {
    fn next(&mut self, sr: f32) -> f32 {
        self.amp += (self.target - self.amp) * 0.0004;
        let ratios = [1.0, 1.5, 2.0];
        let weights = [0.55, 0.3, 0.15];
        let mut v = 0.0;
        for i in 0..3 {
            self.phase[i] = (self.phase[i] + self.freq * ratios[i] / sr).fract();
            let p = self.phase[i] * std::f32::consts::TAU;
            v += weights[i] * (p.sin() + 0.25 * (2.0 * p).sin());
        }
        v * self.amp
    }
}

impl Engine {
    const MAX_VOICES: usize = 48;

    pub fn new(sr: f32) -> Engine {
        Engine {
            sr,
            clock: 0,
            pending: Vec::new(),
            voices: Vec::new(),
            drone: None,
            seq: None,
            playhead: Arc::new(AtomicU32::new(NO_JAM)),
            kit: kit(),
            // A muted voice fades out in about 30 ms.
            mute_coef: (-1.0 / (0.004 * sr)).exp(),
            seed: 0x9e37_79b9,
        }
    }

    /// The loop step being played, shared with the UI thread.
    pub fn playhead(&self) -> Arc<AtomicU32> {
        self.playhead.clone()
    }

    fn ms(&self, ms: f32) -> u64 {
        (ms * self.sr / 1000.0) as u64
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Notes(evs) => {
                for e in evs {
                    let at = self.clock + self.ms(e.at_ms as f32);
                    self.pending.push(Trigger {
                        at,
                        midi: e.midi,
                        vel: e.velocity,
                        inst: None,
                    });
                }
            }
            Cmd::Drone(Some(midi)) => {
                let freq = crate::theory::midi_freq(midi as f32);
                match &mut self.drone {
                    Some(d) => {
                        d.freq = freq;
                        d.target = 0.12;
                    }
                    None => {
                        self.drone = Some(Drone {
                            freq,
                            phase: [0.0; 3],
                            amp: 0.0,
                            target: 0.12,
                        })
                    }
                }
            }
            Cmd::Drone(None) => {
                if let Some(d) = &mut self.drone {
                    d.target = 0.0;
                }
            }
            Cmd::Jam(Some(pat)) => {
                let len = pat.steps.len().max(1) as f64;
                self.seq = Some(match self.seq.take() {
                    Some(s) => Seq {
                        pos: s.pos % len,
                        last: s.last,
                        pat,
                    },
                    None => Seq {
                        pat,
                        pos: 0.0,
                        last: None,
                    },
                });
            }
            Cmd::Jam(None) => {
                self.seq = None;
                self.playhead.store(NO_JAM, Ordering::Relaxed);
                self.pending.retain(|t| t.inst.is_none());
                self.voices
                    .iter_mut()
                    .filter(|v| v.inst.is_some())
                    .for_each(|v| v.muted = true);
            }
            Cmd::Stop => {
                self.pending.retain(|t| t.inst.is_some());
                self.voices.retain(|v| v.inst.is_some());
                if let Some(d) = &mut self.drone {
                    d.target = 0.0;
                }
            }
        }
    }

    /// Queue the hits of the step the sequencer just reached, and move it along.
    fn tick(&mut self) {
        let Some(seq) = &mut self.seq else { return };
        let len = seq.pat.steps.len();
        if len == 0 {
            return;
        }
        let step = (seq.pos as usize % len) as u32;
        if seq.last != Some(step) {
            seq.last = Some(step);
            self.playhead.store(step, Ordering::Relaxed);
            let step_s = 60.0 / (seq.pat.bpm as f32 * seq.pat.steps_per_beat as f32);
            let swing = if step % 2 == 1 { seq.pat.swing } else { 0.0 };
            let base = self.clock + (swing * step_s * self.sr) as u64;
            for h in &seq.pat.steps[step as usize] {
                self.pending.push(Trigger {
                    at: base + (h.offset_ms * self.sr / 1000.0) as u64,
                    midi: h.midi,
                    vel: h.vel,
                    inst: Some(h.inst),
                });
            }
        }
        seq.pos += seq.pat.bpm as f64 * seq.pat.steps_per_beat as f64 / 60.0 / self.sr as f64;
        if seq.pos >= len as f64 {
            seq.pos -= len as f64;
        }
    }

    fn start(&mut self, t: Trigger) {
        let freq = crate::theory::midi_freq(t.midi as f32);
        let recent = self.ms(40.0) as u32;
        // Newer notes mute older ones the way a player's hand would.
        let mute = |vs: &mut Vec<Voice>, inst: Inst, older_than: u32| {
            vs.iter_mut()
                .filter(|v| v.inst == Some(inst) && v.age >= older_than)
                .for_each(|v| v.muted = true)
        };
        let (src, gain) = match t.inst {
            None => (
                Src::Pluck(Pluck::new(
                    self.sr,
                    freq,
                    t.vel,
                    0.35 + 0.5 * t.vel,
                    &mut self.seed,
                )),
                0.35,
            ),
            Some(Inst::Bass) => {
                mute(&mut self.voices, Inst::Bass, 0);
                (
                    Src::Pluck(Pluck::new(self.sr, freq, t.vel, 0.2, &mut self.seed)),
                    0.75,
                )
            }
            Some(Inst::Guitar) => {
                mute(&mut self.voices, Inst::Guitar, recent);
                (
                    Src::Pluck(Pluck::new(
                        self.sr,
                        freq,
                        t.vel,
                        0.25 + 0.35 * t.vel,
                        &mut self.seed,
                    )),
                    0.5,
                )
            }
            Some(Inst::Arp) => (
                Src::Pluck(Pluck::new(self.sr, freq, t.vel, 0.5, &mut self.seed)),
                0.7,
            ),
            Some(drum) => {
                if drum == Inst::Hat {
                    mute(&mut self.voices, Inst::OpenHat, 0);
                }
                let level = match drum {
                    Inst::Kick => 0.95,
                    Inst::Snare => 0.7,
                    Inst::Hat | Inst::OpenHat => 0.3,
                    Inst::Rim => 0.45,
                    Inst::Clap => 0.5,
                    Inst::Shaker => 0.22,
                    Inst::Tambourine => 0.28,
                    Inst::Ride => 0.3,
                    _ => 0.35,
                };
                let Some(i) = drum_index(drum) else { return };
                (Src::Sample { drum: i, pos: 0.0 }, level * t.vel)
            }
        };
        if self.voices.len() >= Self::MAX_VOICES {
            self.voices.remove(0);
        }
        self.voices.push(Voice {
            src,
            inst: t.inst,
            gain,
            env: 1.0,
            muted: false,
            age: 0,
        });
    }

    pub fn next(&mut self) -> f32 {
        self.tick();
        if !self.pending.is_empty() {
            let now = self.clock;
            let mut i = 0;
            while i < self.pending.len() {
                if self.pending[i].at <= now {
                    let t = self.pending.swap_remove(i);
                    self.start(t);
                } else {
                    i += 1;
                }
            }
        }
        let max_age = (self.sr * 3.5) as u32;
        let step = KIT_RATE / self.sr;
        let (kit, coef) = (&self.kit, self.mute_coef);
        let mut v = 0.0;
        self.voices.retain_mut(|voice| {
            let raw = match &mut voice.src {
                Src::Pluck(p) => p.next(),
                Src::Sample { drum, pos } => {
                    let s = &kit[*drum];
                    let i = *pos as usize;
                    if i + 1 >= s.len() {
                        return false;
                    }
                    let f = *pos - i as f32;
                    *pos += step;
                    s[i] + (s[i + 1] - s[i]) * f
                }
            };
            if voice.muted {
                voice.env *= coef;
            }
            voice.age += 1;
            v += raw * voice.gain * voice.env;
            voice.age < max_age && voice.env > 1e-3
        });
        if let Some(d) = &mut self.drone {
            v += d.next(self.sr);
            if d.target == 0.0 && d.amp < 1e-4 {
                self.drone = None;
            }
        }
        self.clock += 1;
        v.tanh()
    }
}

#[cfg(feature = "audio")]
mod backend {
    use super::{Cmd, Engine, NO_JAM};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Arc, Mutex};

    /// A copy of everything sent to the speakers, while recording.
    type Tap = Arc<Mutex<Option<Vec<f32>>>>;

    // Only the window records; the terminal builds carry the recorder unused.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub struct Audio {
        tx: Sender<Cmd>,
        playhead: Arc<AtomicU32>,
        tap: Tap,
        /// Microseconds from a callback to its samples reaching the speakers.
        latency_us: Arc<AtomicU32>,
        sr: u32,
        _stream: cpal::Stream,
    }

    impl Audio {
        /// `None` when no output device is available; the app then runs silently.
        pub fn new() -> Option<Audio> {
            let device = cpal::default_host().default_output_device()?;
            let supported = device.default_output_config().ok()?;
            let config = supported.config();
            let (tx, rx) = channel();
            let engine = Engine::new(config.sample_rate as f32);
            let playhead = engine.playhead();
            let sr = config.sample_rate;
            let tap: Tap = Arc::new(Mutex::new(None));
            let latency_us = Arc::new(AtomicU32::new(0));
            let out = Out {
                channels: config.channels as usize,
                engine,
                rx,
                tap: tap.clone(),
                latency_us: latency_us.clone(),
            };
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, config, out),
                SampleFormat::I16 => build::<i16>(&device, config, out),
                SampleFormat::U16 => build::<u16>(&device, config, out),
                SampleFormat::I32 => build::<i32>(&device, config, out),
                _ => return None,
            }?;
            stream.play().ok()?;
            Some(Audio {
                tx,
                playhead,
                tap,
                latency_us,
                sr,
                _stream: stream,
            })
        }

        /// Start keeping a copy of the output.
        #[cfg_attr(not(feature = "gui"), allow(dead_code))]
        pub fn record(&self) {
            *self.tap.lock().unwrap() = Some(Vec::with_capacity(self.sr as usize * 120));
        }

        /// The output since `record`, its sample rate and the output latency in seconds.
        #[cfg_attr(not(feature = "gui"), allow(dead_code))]
        pub fn stop_recording(&self) -> Option<(Vec<f32>, u32, f32)> {
            let pcm = self.tap.lock().unwrap().take()?;
            let latency = self.latency_us.load(Ordering::Relaxed) as f32 / 1e6;
            Some((pcm, self.sr, latency))
        }

        pub fn send(&self, cmd: Cmd) {
            let _ = self.tx.send(cmd);
        }

        /// The jam's current loop step, or `None` when no jam is playing.
        pub fn jam_step(&self) -> Option<u32> {
            Some(self.playhead.load(Ordering::Relaxed)).filter(|&s| s != NO_JAM)
        }
    }

    struct Out {
        channels: usize,
        engine: Engine,
        rx: Receiver<Cmd>,
        tap: Tap,
        latency_us: Arc<AtomicU32>,
    }

    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        mut o: Out,
    ) -> Option<cpal::Stream> {
        device
            .build_output_stream(
                config,
                move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                    while let Ok(cmd) = o.rx.try_recv() {
                        o.engine.handle(cmd);
                    }
                    let ts = info.timestamp();
                    let lat = ts.playback.duration_since(ts.callback).as_micros();
                    o.latency_us.store(lat as u32, Ordering::Relaxed);
                    // Only `record` and `stop_recording` take this lock, so it is almost never busy.
                    let mut tap = o.tap.try_lock().ok();
                    let mut rec = tap.as_mut().and_then(|t| t.as_mut());
                    for frame in data.chunks_mut(o.channels) {
                        let x = o.engine.next();
                        if let Some(r) = rec.as_mut() {
                            r.push(x);
                        }
                        let v = T::from_sample(x);
                        frame.iter_mut().for_each(|s| *s = v);
                    }
                },
                // Printing would corrupt the TUI; a dropped buffer is inaudible enough.
                |_| {},
                None,
            )
            .ok()
    }
}

#[cfg(not(feature = "audio"))]
mod backend {
    use super::Cmd;

    pub struct Audio;

    impl Audio {
        pub fn new() -> Option<Audio> {
            None
        }

        pub fn send(&self, _: Cmd) {}

        pub fn jam_step(&self) -> Option<u32> {
            None
        }

        pub fn record(&self) {}

        pub fn stop_recording(&self) -> Option<(Vec<f32>, u32, f32)> {
            None
        }
    }
}

pub use backend::Audio;

#[cfg(test)]
mod tests {
    use super::*;

    /// Estimate the fundamental from the autocorrelation peak within ±30% of the expected period.
    fn measured_freq(midi: u8) -> f32 {
        let sr = 48_000.0;
        let mut e = Engine::new(sr);
        e.handle(Cmd::Notes(vec![NoteEvent {
            midi,
            at_ms: 0,
            velocity: 0.3,
        }]));
        let samples: Vec<f64> = (0..sr as usize / 2).map(|_| e.next() as f64).collect();
        let x = &samples[2_400..];
        let expected = sr as f64 / crate::theory::midi_freq(midi as f32) as f64;
        let ac = |lag: usize| -> f64 {
            x[..x.len() - lag]
                .iter()
                .zip(&x[lag..])
                .map(|(a, b)| a * b)
                .sum()
        };
        let (lo, hi) = ((expected * 0.7) as usize, (expected * 1.3) as usize + 1);
        let best = (lo..=hi).max_by(|&a, &b| ac(a).total_cmp(&ac(b))).unwrap();
        // Parabolic interpolation for a sub-sample period.
        let (y0, y1, y2) = (ac(best - 1), ac(best), ac(best + 1));
        let period = best as f64 + 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2);
        (sr as f64 / period) as f32
    }

    #[test]
    fn plucks_are_in_tune() {
        for midi in [40u8, 57, 64, 76, 88] {
            let want = crate::theory::midi_freq(midi as f32);
            let got = measured_freq(midi);
            let cents = 1200.0 * (got / want).log2();
            assert!(
                cents.abs() < 5.0,
                "midi {midi}: {got} Hz vs {want} Hz ({cents:.1} cents)"
            );
        }
    }

    #[test]
    fn output_is_bounded_and_decays() {
        let mut e = Engine::new(44_100.0);
        e.handle(Cmd::Notes(strum(&[40, 45, 50, 55, 59, 64], 0)));
        let s: Vec<f32> = (0..44_100 * 4).map(|_| e.next()).collect();
        assert!(s.iter().all(|v| v.abs() <= 1.0));
        assert!(e.voices.is_empty());
    }

    /// Needs a sound card: `cargo test -- --ignored records_what_is_played`.
    #[test]
    #[ignore]
    fn records_what_is_played() {
        let a = Audio::new().expect("an output device");
        let v = crate::jam::vamp(crate::theory::scale("dorian").unwrap());
        let mix = crate::jam::Mix {
            drums: true,
            bass: true,
            guitar: true,
        };
        a.send(Cmd::Jam(Some(crate::jam::pattern(
            &v,
            crate::theory::Note::parse("D").unwrap(),
            100,
            mix,
        ))));
        a.record();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let (pcm, sr, latency) = a.stop_recording().expect("a recording");
        a.send(Cmd::Jam(None));
        let secs = pcm.len() as f32 / sr as f32;
        let rms = (pcm.iter().map(|v| v * v).sum::<f32>() / pcm.len() as f32).sqrt();
        eprintln!("recorded {secs:.2} s at {sr} Hz, rms {rms:.3}, output latency {latency:.3} s");
        assert!((1.3..1.8).contains(&secs));
        assert!(rms > 0.01);
        assert!(a.stop_recording().is_none());
    }

    #[test]
    fn drum_kit_is_embedded() {
        for (d, s) in Inst::DRUMS.iter().zip(kit()) {
            assert!(s.len() > KIT_RATE as usize / 20, "{d:?} too short");
            let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 1.0).abs() < 1e-3, "{d:?} not normalised");
        }
    }

    #[test]
    fn jam_loops_and_stops() {
        use crate::jam;
        let sr = 48_000.0;
        let mut e = Engine::new(sr);
        let s = crate::theory::scale("dorian").unwrap();
        let v = jam::vamp(s);
        let mix = jam::Mix {
            drums: true,
            bass: true,
            guitar: true,
        };
        let key = crate::theory::Note::parse("D").unwrap();
        e.handle(Cmd::Jam(Some(jam::pattern(&v, key, 120, mix))));
        // Two seconds at 120 bpm = 4 beats = 16 steps.
        let out: Vec<f32> = (0..2 * sr as usize).map(|_| e.next()).collect();
        assert!(out.iter().all(|x| x.abs() <= 1.0));
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        assert!(rms > 0.02, "jam too quiet: {rms}");
        let step = e.playhead.load(Ordering::Relaxed);
        assert!((15..=16).contains(&step), "playhead at {step}");
        e.handle(Cmd::Stop);
        assert!(e.seq.is_some(), "Stop leaves the jam running");
        e.handle(Cmd::Jam(None));
        for _ in 0..sr as usize / 10 {
            e.next();
        }
        assert!(e.voices.is_empty());
        assert_eq!(e.playhead.load(Ordering::Relaxed), NO_JAM);
    }
}
