//! Synthesised guitar sound: Karplus-Strong plucked strings plus a sustained drone.
//! No samples are shipped; everything is generated in the audio callback.

pub struct NoteEvent {
    pub midi: u8,
    pub at_ms: u32,
    pub velocity: f32,
}

pub enum Cmd {
    Notes(Vec<NoteEvent>),
    Drone(Option<u8>),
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
    age: u32,
}

impl Pluck {
    fn new(sr: f32, freq: f32, velocity: f32, seed: &mut u32) -> Pluck {
        // Loop delay = n samples - 0.5 (averaging with the *next* sample) + d (allpass) = sr/freq.
        let period = sr / freq;
        let n = ((period + 0.4).floor() as usize).max(2);
        let d = period + 0.5 - n as f32;
        let ap_c = (1.0 - d) / (1.0 + d);
        let mut lp = 0.0;
        let bright = 0.35 + 0.5 * velocity;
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
            age: 0,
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
        self.age += 1;
        out
    }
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

/// The DSP core, independent of the audio backend so it can be unit tested.
pub struct Engine {
    sr: f32,
    clock: u64,
    pending: Vec<(u64, u8, f32)>,
    voices: Vec<Pluck>,
    drone: Option<Drone>,
    seed: u32,
}

impl Engine {
    const MAX_VOICES: usize = 24;

    pub fn new(sr: f32) -> Engine {
        Engine {
            sr,
            clock: 0,
            pending: Vec::new(),
            voices: Vec::new(),
            drone: None,
            seed: 0x9e37_79b9,
        }
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Notes(evs) => {
                for e in evs {
                    let at = self.clock + (e.at_ms as f32 * self.sr / 1000.0) as u64;
                    self.pending.push((at, e.midi, e.velocity));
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
            Cmd::Stop => {
                self.pending.clear();
                self.voices.clear();
                if let Some(d) = &mut self.drone {
                    d.target = 0.0;
                }
            }
        }
    }

    pub fn next(&mut self) -> f32 {
        if !self.pending.is_empty() {
            let now = self.clock;
            let mut i = 0;
            while i < self.pending.len() {
                if self.pending[i].0 <= now {
                    let (_, midi, vel) = self.pending.swap_remove(i);
                    if self.voices.len() >= Self::MAX_VOICES {
                        self.voices.remove(0);
                    }
                    let freq = crate::theory::midi_freq(midi as f32);
                    self.voices
                        .push(Pluck::new(self.sr, freq, vel, &mut self.seed));
                } else {
                    i += 1;
                }
            }
        }
        let max_age = (self.sr * 3.5) as u32;
        self.voices.retain(|v| v.age < max_age);
        let mut v: f32 = self.voices.iter_mut().map(Pluck::next).sum::<f32>() * 0.35;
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
    use super::{Cmd, Engine};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};
    use std::sync::mpsc::{channel, Receiver, Sender};

    pub struct Audio {
        tx: Sender<Cmd>,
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
            let channels = config.channels as usize;
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, config, channels, engine, rx),
                SampleFormat::I16 => build::<i16>(&device, config, channels, engine, rx),
                SampleFormat::U16 => build::<u16>(&device, config, channels, engine, rx),
                SampleFormat::I32 => build::<i32>(&device, config, channels, engine, rx),
                _ => return None,
            }?;
            stream.play().ok()?;
            Some(Audio {
                tx,
                _stream: stream,
            })
        }

        pub fn send(&self, cmd: Cmd) {
            let _ = self.tx.send(cmd);
        }
    }

    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        channels: usize,
        mut engine: Engine,
        rx: Receiver<Cmd>,
    ) -> Option<cpal::Stream> {
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    while let Ok(cmd) = rx.try_recv() {
                        engine.handle(cmd);
                    }
                    for frame in data.chunks_mut(channels) {
                        let v = T::from_sample(engine.next());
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
}
