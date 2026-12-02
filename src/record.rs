//! Recording a jam: the band as it was played, mixed with the guitar heard on the input.

/// A 16-bit mono WAV file.
pub fn wav(samples: &[f32], sr: u32) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(sr.to_le_bytes());
    out.extend((sr * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Band and guitar on one track at the band's sample rate.
///
/// The player hears the band `delay` seconds after it is computed and the guitar reaches the
/// input later still, so the guitar is moved `delay` earlier. It is resampled linearly and
/// brought to the band's peak level; the mix is normalised to -1 dBFS.
pub fn mix(band: &[f32], band_sr: u32, guitar: &[f32], guitar_sr: u32, delay: f32) -> Vec<f32> {
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let gain = if peak(guitar) > 1e-4 {
        peak(band).max(0.3) / peak(guitar)
    } else {
        0.0
    };
    let ratio = guitar_sr as f32 / band_sr as f32;
    let at = |i: usize| -> f32 {
        let p = (i as f32 / band_sr as f32 + delay) * guitar_sr as f32;
        let (k, f) = (p as usize, p.fract());
        match (guitar.get(k), guitar.get(k + 1)) {
            (Some(a), Some(b)) => a + (b - a) * f,
            (Some(a), None) => *a,
            _ => 0.0,
        }
    };
    let n = band
        .len()
        .max(((guitar.len() as f32 / ratio) - delay * band_sr as f32).max(0.0) as usize);
    let mut out: Vec<f32> = (0..n)
        .map(|i| 0.8 * band.get(i).copied().unwrap_or(0.0) + 0.8 * gain * at(i))
        .collect();
    let p = peak(&out);
    if p > 0.0 {
        let g = 0.89 / p;
        out.iter_mut().for_each(|v| *v *= g);
    }
    out
}

/// A new file name in ~/Music/fretmodes (or the home directory, or here).
pub fn path(label: &str) -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let dir = match home {
        Some(h) if h.join("Music").is_dir() => h.join("Music").join("fretmodes"),
        Some(h) => h,
        None => ".".into(),
    };
    let _ = std::fs::create_dir_all(&dir);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let label: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '#' {
                c
            } else {
                '-'
            }
        })
        .collect();
    dir.join(format!("fretmodes-{label}-{secs}.wav"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guitar_is_aligned_and_resampled() {
        // A click at 0.1 s in the band, the same click heard 0.05 s later on a 48 kHz input.
        let mut band = vec![0.0; 8820];
        band[4410] = 0.5;
        let mut guitar = vec![0.0; 9600];
        guitar[7200] = 0.2;
        let m = mix(&band, 44_100, &guitar, 48_000, 0.05);
        let loud: Vec<usize> = (0..m.len()).filter(|&i| m[i].abs() > 0.3).collect();
        assert!(
            !loud.is_empty() && loud.iter().all(|&i| i.abs_diff(4410) <= 1),
            "{loud:?}"
        );
        assert!(m.iter().all(|v| v.abs() <= 0.9));
    }

    #[test]
    fn wav_header() {
        let w = wav(&[0.0, 1.0, -1.0], 44_100);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(w.len(), 44 + 6);
    }
}
