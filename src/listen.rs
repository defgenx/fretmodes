//! Hearing the player: pitch detection (YIN) on the microphone or a guitar interface.

/// A note picked up from the input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub midi: u8,
    /// How far from the tempered pitch, -50..50.
    pub cents: f32,
}

/// Lowest pitch looked for: below the low B of a 7-string.
const MIN_HZ: f32 = 55.0;
const MAX_HZ: f32 = 1400.0;
/// Below this RMS the input counts as silence.
const GATE: f32 = 0.01;

/// Fundamental frequency of a frame by YIN, or `None` for silence and noise.
/// The frame must hold at least `2 * sr / MIN_HZ` samples.
pub fn pitch(x: &[f32], sr: f32) -> Option<f32> {
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    if rms < GATE {
        return None;
    }
    let max_tau = ((sr / MIN_HZ) as usize).min(x.len() / 2);
    let min_tau = (sr / MAX_HZ) as usize;
    let w = x.len() - max_tau;
    // Cumulative mean normalised difference.
    let mut d = vec![1.0f32; max_tau + 1];
    let mut sum = 0.0;
    for tau in 1..=max_tau {
        let diff: f32 = (0..w).map(|i| (x[i] - x[i + tau]).powi(2)).sum();
        sum += diff;
        d[tau] = if sum > 0.0 {
            diff * tau as f32 / sum
        } else {
            1.0
        };
    }
    // First dip under the threshold, followed down to its minimum.
    let mut tau = (min_tau.max(2)..max_tau).find(|&t| d[t] < 0.15)?;
    while tau + 1 < max_tau && d[tau + 1] < d[tau] {
        tau += 1;
    }
    let (a, b, c) = (d[tau - 1], d[tau], d[tau + 1]);
    let shift = 0.5 * (a - c) / (a - 2.0 * b + c);
    let period = tau as f32 + if shift.is_finite() { shift } else { 0.0 };
    Some(sr / period)
}

pub fn heard(freq: f32) -> Heard {
    let m = 69.0 + 12.0 * (freq / 440.0).log2();
    let midi = m.round();
    Heard {
        midi: midi.clamp(0.0, 127.0) as u8,
        cents: (m - midi) * 100.0,
    }
}

#[cfg(feature = "audio")]
mod backend {
    use super::{heard, pitch, Heard, MIN_HZ};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Everything captured while recording.
    type Tap = Arc<Mutex<Option<Vec<f32>>>>;

    /// The input stream plus a thread analysing it about 30 times a second.
    pub struct Mic {
        latest: Arc<Mutex<Option<Heard>>>,
        stop: Arc<AtomicBool>,
        tap: Tap,
        /// Microseconds from capture to the callback.
        latency_us: Arc<AtomicU32>,
        sr: u32,
        _stream: cpal::Stream,
    }

    impl Mic {
        /// `None` when there is no input device or it cannot be opened.
        pub fn new() -> Option<Mic> {
            let device = cpal::default_host().default_input_device()?;
            let supported = device.default_input_config().ok()?;
            let config = supported.config();
            let sr = config.sample_rate as f32;
            let channels = config.channels as usize;
            let frame = (2.4 * sr / MIN_HZ) as usize;
            let buf = Arc::new(Mutex::new(VecDeque::with_capacity(frame * 2)));
            let tap: Tap = Arc::new(Mutex::new(None));
            let latency_us = Arc::new(AtomicU32::new(0));
            let input = In {
                channels,
                keep: frame,
                buf: buf.clone(),
                tap: tap.clone(),
                latency_us: latency_us.clone(),
            };
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, config, input),
                SampleFormat::I16 => build::<i16>(&device, config, input),
                SampleFormat::I32 => build::<i32>(&device, config, input),
                SampleFormat::U16 => build::<u16>(&device, config, input),
                _ => return None,
            }?;
            stream.play().ok()?;
            let latest = Arc::new(Mutex::new(None));
            let stop = Arc::new(AtomicBool::new(false));
            let (out, quit) = (latest.clone(), stop.clone());
            std::thread::spawn(move || {
                // A note counts once two frames in a row agree, so pick noise does not flicker.
                let mut last: Option<u8> = None;
                while !quit.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(33));
                    let x: Vec<f32> = {
                        let b = buf.lock().unwrap();
                        if b.len() < frame {
                            continue;
                        }
                        b.iter().skip(b.len() - frame).copied().collect()
                    };
                    let h = pitch(&x, sr).map(heard);
                    let stable = h.filter(|h| last == Some(h.midi));
                    last = h.map(|h| h.midi);
                    if h.is_none() || stable.is_some() {
                        *out.lock().unwrap() = stable;
                    }
                }
            });
            Some(Mic {
                latest,
                stop,
                tap,
                latency_us,
                sr: sr as u32,
                _stream: stream,
            })
        }

        /// The note sounding now, if any.
        pub fn heard(&self) -> Option<Heard> {
            *self.latest.lock().unwrap()
        }

        pub fn record(&self) {
            *self.tap.lock().unwrap() = Some(Vec::with_capacity(self.sr as usize * 120));
        }

        /// The input since `record`, its sample rate and the input latency in seconds.
        pub fn stop_recording(&self) -> Option<(Vec<f32>, u32, f32)> {
            let pcm = self.tap.lock().unwrap().take()?;
            let latency = self.latency_us.load(Ordering::Relaxed) as f32 / 1e6;
            Some((pcm, self.sr, latency))
        }
    }

    impl Drop for Mic {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    struct In {
        channels: usize,
        keep: usize,
        buf: Arc<Mutex<VecDeque<f32>>>,
        tap: Tap,
        latency_us: Arc<AtomicU32>,
    }

    fn build<T: SizedSample>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        i: In,
    ) -> Option<cpal::Stream>
    where
        f32: FromSample<T>,
    {
        device
            .build_input_stream(
                config,
                move |data: &[T], info: &cpal::InputCallbackInfo| {
                    let ts = info.timestamp();
                    let lat = ts.callback.duration_since(ts.capture).as_micros();
                    i.latency_us.store(lat as u32, Ordering::Relaxed);
                    let mono = data
                        .chunks(i.channels)
                        .map(|f| <f32 as FromSample<T>>::from_sample_(f[0]));
                    // Only `record` and `stop_recording` take this lock, so it is almost never busy.
                    if let Ok(mut tap) = i.tap.try_lock() {
                        if let Some(r) = tap.as_mut() {
                            r.extend(mono.clone());
                        }
                    }
                    // Never block the audio thread: skip a buffer rather than wait.
                    let Ok(mut b) = i.buf.try_lock() else { return };
                    b.extend(mono);
                    while b.len() > i.keep * 2 {
                        b.pop_front();
                    }
                },
                |_| {},
                None,
            )
            .ok()
    }
}

#[cfg(not(feature = "audio"))]
mod backend {
    use super::Heard;

    pub struct Mic;

    impl Mic {
        pub fn new() -> Option<Mic> {
            None
        }

        pub fn heard(&self) -> Option<Heard> {
            None
        }

        pub fn record(&self) {}

        pub fn stop_recording(&self) -> Option<(Vec<f32>, u32, f32)> {
            None
        }
    }
}

pub use backend::Mic;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{Cmd, Engine, NoteEvent};

    /// Play a string through the engine and listen to it 100 ms in, as a microphone would.
    fn hear_pluck(midi: u8) -> Option<Heard> {
        let sr = 48_000.0;
        let mut e = Engine::new(sr);
        e.handle(Cmd::Notes(vec![NoteEvent {
            midi,
            at_ms: 0,
            velocity: 0.8,
        }]));
        let x: Vec<f32> = (0..sr as usize / 10 + 2200).map(|_| e.next()).collect();
        let frame = &x[x.len() - 2200..];
        pitch(frame, sr).map(heard)
    }

    #[test]
    fn hears_every_string_of_the_guitar() {
        for midi in [35u8, 40, 45, 50, 55, 59, 64, 76, 88] {
            let h = hear_pluck(midi).unwrap_or_else(|| panic!("midi {midi}: nothing heard"));
            assert_eq!(h.midi, midi, "heard {h:?}");
            assert!(h.cents.abs() < 10.0, "midi {midi}: {h:?}");
        }
    }

    #[test]
    fn silence_and_noise_are_not_notes() {
        let sr = 48_000.0;
        assert_eq!(pitch(&vec![0.0; 2200], sr), None);
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..2200)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
            })
            .collect();
        assert_eq!(pitch(&noise, sr), None);
    }
}
