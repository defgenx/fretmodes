//! Short phrases in a scale: a lick library, random phrases for call and response, their
//! tablature, and scoring a phrase played back.

use crate::audio::NoteEvent;
use crate::fretboard::Tuning;
use crate::quiz::Rng;
use crate::theory::{Degree, Note, Scale};

/// One note of a phrase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PNote {
    /// Semitones from the root; negative below it.
    pub semis: i8,
    /// Length in eighth notes.
    pub len: u8,
}

pub struct Lick {
    pub scale: &'static str,
    pub name: &'static str,
    /// Degrees of the scale, `'` an octave up, `,` an octave down, `:n` lasting n eighths.
    pub notes: &'static str,
}

pub static LICKS: &[Lick] = &[
    Lick {
        scale: "minor-pentatonic",
        name: "Box one, down and home",
        notes: "b3 4 5 b7 1':2 b7 5:2 4 b3 1:3",
    },
    Lick {
        scale: "minor-pentatonic",
        name: "Rock bend spot",
        notes: "4:2 5 4 b3 1 b3:2 b7, 1:3",
    },
    Lick {
        scale: "blues",
        name: "Blue note slide",
        notes: "1 b3 4 b5 5:2 b3 1:2 b7, 1:3",
    },
    Lick {
        scale: "major-pentatonic",
        name: "Country turnaround",
        notes: "6 1' 2' 1' 6 5:2 3 2 1:3",
    },
    Lick {
        scale: "major-blues",
        name: "Slide into the third",
        notes: "5, 6, 1 b3 3:2 5 3 1:3",
    },
    Lick {
        scale: "ionian",
        name: "Home sweet home",
        notes: "3 4 5:2 4 3 2 3 1:3",
    },
    Lick {
        scale: "dorian",
        name: "The natural 6 lift",
        notes: "1 b3 4 5 6:2 5 b3 4:2 1:2",
    },
    Lick {
        scale: "dorian",
        name: "Funk sixteenth",
        notes: "1 1 b3 1 6, b7, 1:2 4 b3 1:2",
    },
    Lick {
        scale: "phrygian",
        name: "Dark half step",
        notes: "1 b2 b3 b2 1:2 b7, 1 b2:2 1:2",
    },
    Lick {
        scale: "lydian",
        name: "Floating #4",
        notes: "5 #4 3 2 3 #4:2 5 7 5:3",
    },
    Lick {
        scale: "mixolydian",
        name: "Rock b7",
        notes: "1 3 5 b7:2 6 5 3 4 3 1:2",
    },
    Lick {
        scale: "aeolian",
        name: "Minor ballad",
        notes: "5 b6 5 4 b3:2 2 b3 2 1:3",
    },
    Lick {
        scale: "locrian",
        name: "Unstable ground",
        notes: "1 b2 b3 b5:2 b3 b2 1:2 b7, 1:2",
    },
    Lick {
        scale: "harmonic-minor",
        name: "Neoclassical climb",
        notes: "1 2 b3 4 5 b6 7 1':2 7 b6 5:2",
    },
    Lick {
        scale: "phrygian-dominant",
        name: "Flamenco cadence",
        notes: "4 3 b2 1:2 b2 3 4 5:2 b6 5 4 3:2",
    },
    Lick {
        scale: "melodic-minor",
        name: "Jazz minor run",
        notes: "1 2 b3 4 5 6 7 1':2 5:2",
    },
    Lick {
        scale: "lydian-dominant",
        name: "Cartoon sparkle",
        notes: "1 3 #4 5 6 b7 6 #4 3:2 1:2",
    },
    Lick {
        scale: "altered",
        name: "Tension, then let go",
        notes: "b7 b6 #4 3 #2 b2 1:3",
    },
    Lick {
        scale: "bebop-dominant",
        name: "Bebop down from the top",
        notes: "1' 7 b7 6 5 4 3 2 1:2",
    },
    Lick {
        scale: "bebop-major",
        name: "Chord tones on the beat",
        notes: "5 #5 6 7 1':2 7 6 #5 5:2",
    },
    Lick {
        scale: "ukrainian-dorian",
        name: "Klezmer cry",
        notes: "1 2 b3 #4 5:2 #4 b3 2 1:2",
    },
    Lick {
        scale: "double-harmonic",
        name: "Snake charmer",
        notes: "1 b2 3 4 5 b6 5 4 3 b2 1:2",
    },
    Lick {
        scale: "hirajoshi",
        name: "Koto",
        notes: "1 2 b3 5 b6:2 5 b3 2 1:3",
    },
    Lick {
        scale: "in-sen",
        name: "Temple steps",
        notes: "1 b2 4 5 b7:2 5 4 b2 1:3",
    },
    Lick {
        scale: "egyptian",
        name: "Neither major nor minor",
        notes: "1 2 4 5 b7 5 4 2 1:2",
    },
    Lick {
        scale: "whole-tone",
        name: "Weightless",
        notes: "1 2 3 #4 #5 b7 1':3",
    },
    Lick {
        scale: "half-whole",
        name: "Diminished ladder",
        notes: "1 b2 #2 3 #4 5 6 b7 1':2",
    },
];

fn parse(s: &Scale, notes: &str) -> Option<Vec<PNote>> {
    let semis = s.semitones();
    notes
        .split_whitespace()
        .map(|tok| {
            let (head, len) = match tok.split_once(':') {
                Some((h, l)) => (h, l.parse().ok()?),
                None => (tok, 1),
            };
            let up = head.matches('\'').count() as i8;
            let down = head.matches(',').count() as i8;
            let d = Degree::parse(head.trim_end_matches(['\'', ',']))?;
            let i = s.degree_index(d.semitones().rem_euclid(12) as u8)?;
            Some(PNote {
                semis: semis[i] as i8 + 12 * (up - down),
                len,
            })
        })
        .collect()
}

/// The licks for a scale: the hand-written ones, then one built on its colour note.
pub fn licks(s: &Scale) -> Vec<(String, Vec<PNote>)> {
    let mut out: Vec<(String, Vec<PNote>)> = LICKS
        .iter()
        .filter(|l| l.scale == s.id)
        .map(|l| {
            (
                l.name.to_string(),
                parse(s, l.notes).expect("lick in its scale"),
            )
        })
        .collect();
    out.push(("Lean on the colour note".into(), colour_lick(s)));
    out
}

/// Up the scale to its colour note, hold it, step back down onto the root.
fn colour_lick(s: &Scale) -> Vec<PNote> {
    let semis = s.semitones();
    let c = (0..s.len())
        .find(|&i| i > 0 && s.is_color(i))
        .unwrap_or(s.len() - 1);
    let mut v: Vec<PNote> = (0..=c)
        .map(|i| PNote {
            semis: semis[i] as i8,
            len: if i == c { 3 } else { 1 },
        })
        .collect();
    v.extend((0..c).rev().map(|i| PNote {
        semis: semis[i] as i8,
        len: if i == 0 { 3 } else { 1 },
    }));
    v
}

/// A random phrase for call and response: `3 + level` notes (at most 8), mostly by step,
/// starting and ending on the root, eighth notes with the odd held note.
pub fn random_phrase(s: &Scale, level: u32, rng: &mut Rng) -> Vec<PNote> {
    let n = (3 + level as usize).min(8);
    let semis = s.semitones();
    let k = semis.len() as i32;
    let mut idx = 0i32;
    let mut out = vec![PNote { semis: 0, len: 1 }];
    for i in 1..n {
        if i + 1 == n {
            // Home: the root in whichever octave is nearer.
            idx = if idx.rem_euclid(k) * 2 > k {
                (idx / k + 1) * k
            } else {
                idx.div_euclid(k) * k
            };
        } else {
            let leap = [-2, -1, -1, 1, 1, 2][rng.below(6)];
            idx = (idx + leap).clamp(-k / 2, k + k / 2);
        }
        let len = if i + 1 == n || rng.below(4) == 0 {
            2
        } else {
            1
        };
        out.push(PNote {
            semis: (semis[idx.rem_euclid(k) as usize] as i32 + 12 * idx.div_euclid(k)) as i8,
            len,
        });
    }
    out
}

/// The root a phrase is played from: on the D or G string, D3..C#4.
pub fn base(root: Note) -> u8 {
    50 + (root.pc() + 10) % 12
}

pub fn midis(root: Note, phrase: &[PNote]) -> Vec<u8> {
    let b = base(root) as i32;
    phrase.iter().map(|n| (b + n.semis as i32) as u8).collect()
}

/// The phrase as notes to play, eighth notes at `bpm`, starting `start_ms` from now.
pub fn events(root: Note, phrase: &[PNote], bpm: u32, start_ms: u32) -> Vec<NoteEvent> {
    let eighth = 30_000 / bpm.max(1);
    let mut at = start_ms;
    midis(root, phrase)
        .into_iter()
        .zip(phrase)
        .map(|(midi, n)| {
            let e = NoteEvent {
                midi,
                at_ms: at,
                velocity: 0.8,
            };
            at += eighth * n.len as u32;
            e
        })
        .collect()
}

/// Length of a phrase in eighth notes.
pub fn eighths(phrase: &[PNote]) -> u32 {
    phrase.iter().map(|n| n.len as u32).sum()
}

/// Where to play each note: (string from the lowest, fret), all within one hand position.
///
/// The position is the one nearest the root on the lowest string (A minor pentatonic at the
/// 5th fret, not at the nut); open strings are used only when no fretted position holds the phrase.
pub fn fingering(midis: &[u8], root: Note, tuning: &Tuning, frets: u8) -> Vec<(usize, u8)> {
    let place = |m: u8, lo: u8, open: bool| -> Vec<(usize, u8)> {
        (0..tuning.open.len())
            .filter_map(|s| {
                let f = m.checked_sub(tuning.open[s])?;
                let ok = (lo..=lo + 4).contains(&f) || (open && f == 0);
                (f <= frets && ok).then_some((s, f))
            })
            .collect()
    };
    let root_fret = (root.pc() + 12 - tuning.open[0] % 12) % 12;
    let target = if root_fret < 3 {
        root_fret + 12
    } else {
        root_fret
    };
    let mut los: Vec<u8> = (1..=frets.saturating_sub(4)).collect();
    los.sort_by_key(|&lo| (lo + 1).abs_diff(target));
    let fits = |lo: u8, open: bool| midis.iter().all(|&m| !place(m, lo, open).is_empty());
    let (lo, open) = los
        .iter()
        .find(|&&lo| fits(lo, false))
        .map(|&lo| (lo, false))
        .or_else(|| {
            los.iter()
                .chain(&[0])
                .find(|&&lo| fits(lo, true))
                .map(|&lo| (lo, true))
        })
        .unwrap_or((0, true));
    let mut last = 2usize;
    midis
        .iter()
        .map(|&m| {
            let best = place(m, lo, open)
                .into_iter()
                .min_by_key(|&(s, f)| (f == 0, s.abs_diff(last)))
                .unwrap_or((0, m.saturating_sub(tuning.open[0])));
            last = best.0;
            best
        })
        .collect()
}

/// ASCII tablature, highest string on top, one column per eighth note.
pub fn tab(phrase: &[PNote], fingers: &[(usize, u8)], tuning: &Tuning) -> String {
    let strings = tuning.open.len();
    let mut rows: Vec<String> = (0..strings)
        .map(|s| format!("{:<2}|", tuning.labels[s]))
        .collect();
    for (n, &(string, fret)) in phrase.iter().zip(fingers) {
        let cell = fret.to_string();
        let w = 3 * n.len as usize;
        for (s, row) in rows.iter_mut().enumerate() {
            if s == string {
                row.push('-');
                row.push_str(&cell);
                row.push_str(&"-".repeat(w - 1 - cell.len()));
            } else {
                row.push_str(&"-".repeat(w));
            }
        }
    }
    rows.iter()
        .rev()
        .map(|r| format!("{r}|"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Which notes of `expected` were played back, in order, by pitch class (any octave counts).
pub fn compare(expected: &[u8], played: &[u8]) -> Vec<bool> {
    let (n, m) = (expected.len(), played.len());
    let same = |i: usize, j: usize| expected[i] % 12 == played[j] % 12;
    // Longest common subsequence, then walk back to mark the matched notes.
    let mut l = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if same(i, j) {
                l[i + 1][j + 1] + 1
            } else {
                l[i + 1][j].max(l[i][j + 1])
            };
        }
    }
    let mut hit = vec![false; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(i, j) {
            hit[i] = true;
            i += 1;
            j += 1;
        } else if l[i + 1][j] >= l[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretboard::TUNINGS;
    use crate::theory::{scale, SCALES};

    #[test]
    fn every_lick_is_in_its_scale() {
        for l in LICKS {
            let s = scale(l.scale).unwrap_or_else(|| panic!("{}", l.scale));
            assert!(parse(s, l.notes).is_some(), "{}: {}", l.scale, l.name);
        }
        for s in SCALES {
            let all = licks(s);
            assert!(!all.is_empty());
            for (_, p) in all {
                for n in p {
                    assert!(
                        s.degree_index(n.semis.rem_euclid(12) as u8).is_some(),
                        "{}",
                        s.id
                    );
                }
            }
        }
    }

    #[test]
    fn random_phrases_go_home() {
        let mut rng = Rng::new(7);
        for s in SCALES {
            for level in 0..8 {
                let p = random_phrase(s, level, &mut rng);
                assert_eq!(p.len(), (3 + level as usize).min(8));
                assert_eq!(p[0].semis, 0);
                assert_eq!(p.last().unwrap().semis.rem_euclid(12), 0, "{}", s.id);
                assert!(p.iter().all(|n| (-12..=24).contains(&n.semis)));
            }
        }
    }

    #[test]
    fn tab_fits_one_hand_position() {
        let s = scale("minor-pentatonic").unwrap();
        let (_, p) = &licks(s)[0];
        let a = Note::parse("A").unwrap();
        let m = midis(a, p);
        let f = fingering(&m, a, &TUNINGS[0], 24);
        for (&midi, &(st, fr)) in m.iter().zip(&f) {
            assert_eq!(TUNINGS[0].open[st] + fr, midi);
        }
        let frets: Vec<u8> = f.iter().map(|x| x.1).collect();
        assert!(frets.iter().all(|&x| (4..=8).contains(&x)), "{f:?}");
        let t = tab(p, &f, &TUNINGS[0]);
        assert_eq!(t.lines().count(), 6);
        assert!(t.starts_with("e |"), "{t}");
    }

    #[test]
    fn compare_follows_the_order() {
        let e = [60, 62, 64, 65, 67];
        assert_eq!(compare(&e, &[60, 62, 64, 65, 67]), [true; 5]);
        assert_eq!(compare(&e, &[72, 74, 76, 77, 79]), [true; 5]);
        assert_eq!(compare(&e, &[60, 64, 67]), [true, false, true, false, true]);
        assert_eq!(compare(&e, &[]), [false; 5]);
        assert_eq!(
            compare(&e, &[61, 60, 63, 62]),
            [true, true, false, false, false]
        );
    }
}
