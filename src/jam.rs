//! Backing tracks: each scale gets the chord progression that makes it sound like itself,
//! played by drums, bass and a strummed guitar over a looping groove.
//!
//! Chords are computed from the scale (stacked thirds), never typed by hand, except the
//! 12-bar blues, which is a form rather than a property of the scale.

use crate::theory::{self, chord_suffix, fit, Degree, Note, Scale, MAJOR_MODES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inst {
    Kick,
    Snare,
    Hat,
    OpenHat,
    Rim,
    Crash,
    Bass,
    /// A strummed chord note: a new strum mutes the previous one.
    Guitar,
    /// An arpeggiated note, left to ring.
    Arp,
}

impl Inst {
    pub const DRUMS: [Inst; 6] = [
        Inst::Kick,
        Inst::Snare,
        Inst::Hat,
        Inst::OpenHat,
        Inst::Rim,
        Inst::Crash,
    ];
}

/// One note or drum hit of the loop.
#[derive(Clone, Debug)]
pub struct Hit {
    pub inst: Inst,
    pub midi: u8,
    pub vel: f32,
    /// Delay after the step, for strums.
    pub offset_ms: f32,
}

/// A loop ready for the audio engine: `steps[i]` holds the hits of step `i`.
#[derive(Clone, Debug)]
pub struct Pattern {
    pub steps: Vec<Vec<Hit>>,
    pub steps_per_beat: u32,
    pub bpm: u32,
    /// Fraction of a step by which odd steps are delayed.
    pub swing: f32,
}

/// A drum-and-comping feel. Every line has one character per step of a bar.
///
/// Drums: `X` accent, `x` normal, `g` ghost. Bass: `x` root, `3` `5` `7` chord tones, `6`
/// major sixth, `o` octave, `>` a half step into the next bar's root. Guitar: `D`/`U` strum
/// down/up (`d`/`u` softer), `a` next note of an arpeggio.
pub struct Groove {
    pub id: &'static str,
    pub name: &'static str,
    pub bpm: u32,
    pub steps_per_beat: u32,
    pub swing: f32,
    pub kick: &'static str,
    pub snare: &'static str,
    pub hat: &'static str,
    pub open_hat: &'static str,
    pub rim: &'static str,
    pub bass: &'static str,
    pub comp: &'static str,
    /// Snare line replacing `snare` on the last bar of the loop.
    pub fill: &'static str,
}

impl Groove {
    pub fn steps_per_bar(&self) -> usize {
        self.steps_per_beat as usize * 4
    }

    fn drum_lines(&self) -> [(Inst, &'static str); 5] {
        [
            (Inst::Kick, self.kick),
            (Inst::Snare, self.snare),
            (Inst::Hat, self.hat),
            (Inst::OpenHat, self.open_hat),
            (Inst::Rim, self.rim),
        ]
    }
}

pub static GROOVES: &[Groove] = &[
    Groove {
        id: "pop",
        name: "Pop anthem",
        bpm: 104,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "x.....x.x.......",
        snare: "....X.......X...",
        hat: "x.x.x.x.x.x.x.x.",
        open_hat: "................",
        rim: "................",
        bass: "x.....x.x...5.>.",
        comp: "D...D.U...U.D.U.",
        fill: "....X.......xxXX",
    },
    Groove {
        id: "funk",
        name: "Funk",
        bpm: 96,
        steps_per_beat: 4,
        swing: 0.12,
        kick: "x..x......x..x..",
        snare: "....X..g.g..X..g",
        hat: "XxXxXxXxXxXxXxX.",
        open_hat: "...............x",
        rim: "................",
        bass: "x..o..x.5.x..o.>",
        comp: "..d.D..u..u.D..u",
        fill: "....X..g.g..XgXX",
    },
    Groove {
        id: "rock",
        name: "Rock",
        bpm: 116,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "x.......x.x.....",
        snare: "....X.......X...",
        hat: "x.x.x.x.x.x.x.x.",
        open_hat: "................",
        rim: "................",
        bass: "x.x.x.x.x.x.x.x>",
        comp: "D.....D.....D.U.",
        fill: "....X.......XXXX",
    },
    Groove {
        id: "halftime",
        name: "Half-time",
        bpm: 132,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "xx......x.x.....",
        snare: "........X.......",
        hat: "x...x...x...x...",
        open_hat: "................",
        rim: "................",
        bass: "x..x..x...x.x...",
        comp: "D..D..D...D.D...",
        fill: "........X...xxXX",
    },
    Groove {
        id: "dream",
        name: "Dreamy ballad",
        bpm: 80,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "x.........x.....",
        snare: "................",
        hat: "x.x.x.x.x.x.x...",
        open_hat: "..............x.",
        rim: "....x.......x...",
        bass: "x.........5.....",
        comp: "a.a.a.a.a.a.a.a.",
        fill: "............x.xX",
    },
    Groove {
        id: "shuffle",
        name: "Blues shuffle",
        bpm: 92,
        steps_per_beat: 3,
        swing: 0.0,
        kick: "x.....x.....",
        snare: "...X.....X..",
        hat: "x.xx.xx.xx.x",
        open_hat: "............",
        rim: "............",
        bass: "x.x5.56.67.6",
        comp: "...D.....D..",
        fill: "...X.....xXX",
    },
    Groove {
        id: "swing",
        name: "Jazz swing",
        bpm: 152,
        steps_per_beat: 3,
        swing: 0.0,
        kick: "g..g..g..g..",
        snare: "......g....g",
        hat: "x..x.xx..x.x",
        open_hat: "............",
        rim: "...x.....x..",
        bass: "x..3..5..>..",
        comp: "d....u......",
        fill: "......g..gXX",
    },
    Groove {
        id: "bossa",
        name: "Bossa nova",
        bpm: 132,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "x..gx..gx..gx..g",
        snare: "................",
        hat: "x.x.x.x.x.x.x.x.",
        open_hat: "................",
        rim: "x..x..x...x..x..",
        bass: "x.....5.x.....5.",
        comp: "d..u..d...u..d..",
        fill: "............x.xx",
    },
    Groove {
        id: "bulgar",
        name: "Klezmer bulgar",
        bpm: 138,
        steps_per_beat: 4,
        swing: 0.0,
        kick: "x..x..x.x..x..x.",
        snare: "....X.......X...",
        hat: "x.x.x.x.x.x.x.x.",
        open_hat: "................",
        rim: "................",
        bass: "x..5..o.x..5..>.",
        comp: "..D...D...D...D.",
        fill: "....X.......XXXX",
    },
];

fn groove(id: &str) -> &'static Groove {
    GROOVES.iter().find(|g| g.id == id).expect("known groove")
}

/// One chord of a progression.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    /// Chord root as a degree of the key.
    pub degree: Degree,
    /// Semitones above the chord root: root, third, fifth, and the seventh when there is one.
    pub tones: Vec<u8>,
    pub bars: u32,
}

impl Chord {
    pub fn root_semis(&self) -> u8 {
        self.degree.semitones().rem_euclid(12) as u8
    }

    pub fn name(&self, key: Note) -> String {
        format!("{}{}", key.up(self.degree), chord_suffix(&self.tones))
    }

    /// Roman numeral: `bVII7`, `iv`, `iim7b5`... Lower case when the third is minor.
    pub fn numeral(&self) -> String {
        const ROMAN: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
        let acc = match self.degree.acc {
            a if a < 0 => "b".repeat(-a as usize),
            a => "#".repeat(a as usize),
        };
        let r = ROMAN[self.degree.num as usize - 1];
        let r = if self.tones.get(1) == Some(&3) {
            r.to_lowercase()
        } else {
            r.to_string()
        };
        format!("{acc}{r}{}", chord_suffix(&self.tones))
    }

    /// Pitch-class set of the chord in the given key.
    pub fn pc_mask(&self, key_pc: u8) -> u16 {
        self.tones
            .iter()
            .fold(0, |m, t| m | 1 << ((key_pc + self.root_semis() + t) % 12))
    }
}

pub struct Vamp {
    pub chords: Vec<Chord>,
    pub groove: &'static Groove,
    /// The scale whose chords are used, when it is not the scale itself (pentatonics).
    pub host: Option<&'static Scale>,
}

impl Vamp {
    pub fn bars(&self) -> u32 {
        self.chords.iter().map(|c| c.bars).sum()
    }

    pub fn steps(&self) -> u32 {
        self.bars() * self.groove.steps_per_bar() as u32
    }

    /// Where a loop step falls in the progression.
    pub fn locate(&self, step: u32) -> Place {
        let spb = self.groove.steps_per_bar() as u32;
        let step = step % self.steps().max(1);
        let bar = step / spb;
        let (mut start, mut chord) = (0, 0);
        for (i, c) in self.chords.iter().enumerate() {
            if bar < start + c.bars {
                chord = i;
                break;
            }
            start += c.bars;
        }
        let in_bar = step % spb;
        let spbeat = self.groove.steps_per_beat;
        Place {
            chord,
            beat: in_bar / spbeat,
            beat_frac: (in_bar % spbeat) as f32 / spbeat as f32,
            chord_frac: (step - start * spb) as f32 / (self.chords[chord].bars * spb) as f32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub chord: usize,
    /// Beat within the bar, from 0.
    pub beat: u32,
    /// How far into the beat (0..1).
    pub beat_frac: f32,
    /// How far into the chord (0..1).
    pub chord_frac: f32,
}

/// Seventh chord stacked in thirds on degree `idx` of a 7-note scale.
fn diatonic(s: &Scale, idx: usize, bars: u32) -> Chord {
    let semis = s.semitones();
    let root = semis[idx];
    let tones = [0, 2, 4, 6]
        .iter()
        .map(|k| (semis[(idx + k) % 7] + 12 - root) % 12)
        .collect();
    Chord {
        degree: s.degrees()[idx],
        tones,
        bars,
    }
}

/// The tonic chord of any scale: the best third, fifth and seventh it contains.
/// A major third prefers a raised fifth to a lowered one; a minor third the reverse.
fn tonic(s: &Scale) -> Chord {
    let m = s.mask();
    let pick = |opts: &[u8]| opts.iter().copied().find(|&t| m & 1 << t != 0);
    let third = pick(&[4, 3, 5, 2]);
    let fifth = pick(if third == Some(4) {
        &[7, 8, 6]
    } else {
        &[7, 6, 8]
    });
    let seventh = pick(if (third, fifth) == (Some(3), Some(6)) {
        &[9, 10, 11]
    } else {
        &[10, 11, 9]
    });
    let mut tones = vec![0];
    tones.extend(third);
    tones.extend(fifth);
    tones.extend(seventh);
    Chord {
        degree: Degree { num: 1, acc: 0 },
        tones,
        bars: 2,
    }
}

/// Degrees (0-based) of each 7-note scale's signature progression.
fn progression(id: &str) -> Option<&'static [usize]> {
    Some(match id {
        "ionian" => &[0, 4, 5, 3],
        "dorian" => &[0, 3],
        "phrygian" => &[0, 1, 2, 1],
        "lydian" => &[0, 1],
        "mixolydian" => &[0, 6, 3, 0],
        "aeolian" => &[0, 6, 5, 6],
        "locrian" => &[0, 1],
        "harmonic-minor" => &[0, 3, 4, 0],
        "phrygian-dominant" => &[0, 1],
        "melodic-minor" => &[0, 3],
        "lydian-dominant" => &[0, 1],
        "double-harmonic" => &[0, 1],
        "hungarian-minor" => &[0, 4],
        "locrian-sharp6" => &[0, 1],
        "ionian-sharp5" => &[0, 3],
        "ukrainian-dorian" => &[0, 1],
        "lydian-sharp2" => &[0, 1],
        "dorian-b2" => &[0, 1],
        "lydian-augmented" => &[0, 1],
        "mixolydian-b6" => &[0, 3],
        "locrian-sharp2" => &[0, 6],
        "harmonic-major" => &[0, 3],
        "neapolitan-minor" => &[0, 1, 4, 0],
        "neapolitan-major" => &[0, 1],
        "hungarian-major" => &[0, 1],
        "persian" => &[0, 1],
        "enigmatic" => &[0],
        _ => return None,
    })
}

/// Hosts tried when a scale carries no mode's colour, most common sound first.
const FALLBACK_HOSTS: [&str; 7] = [
    "aeolian",
    "ionian",
    "dorian",
    "mixolydian",
    "lydian",
    "phrygian",
    "locrian",
];

/// Scales that play over another scale's chords: (host, its degrees).
fn borrowed(id: &str) -> Option<(&'static str, &'static [usize])> {
    Some(match id {
        "bebop-major" => ("ionian", &[1, 4, 0, 0]),
        "bebop-dorian" => ("dorian", &[0, 3]),
        "spanish-8" => ("phrygian-dominant", &[0, 1]),
        _ => return None,
    })
}

fn groove_for(id: &str) -> &'static Groove {
    groove(match id {
        "ionian" | "major-pentatonic" | "yo" => "pop",
        "dorian" | "melodic-minor" => "funk",
        "phrygian" | "locrian" | "phrygian-dominant" | "in-sen" | "double-harmonic"
        | "hungarian-minor" | "harmonic-minor" | "iwato" | "locrian-sharp6" | "dorian-b2"
        | "neapolitan-minor" | "persian" | "spanish-8" => "halftime",
        "lydian" | "lydian-dominant" | "whole-tone" | "hirajoshi" | "kumoi" | "pelog"
        | "lydian-augmented" | "lydian-sharp2" | "ionian-sharp5" | "enigmatic" | "prometheus"
        | "augmented" => "dream",
        "blues" | "major-blues" => "shuffle",
        "bebop-major" | "bebop-dominant" | "bebop-dorian" | "altered" | "half-whole"
        | "whole-half" | "locrian-sharp2" => "swing",
        "harmonic-major" | "mixolydian-b6" | "neapolitan-major" => "bossa",
        "ukrainian-dorian" | "hungarian-major" => "bulgar",
        _ => "rock",
    })
}

fn twelve_bar() -> Vec<Chord> {
    let dom = |num| Chord {
        degree: Degree { num, acc: 0 },
        tones: vec![0, 4, 7, 10],
        bars: 1,
    };
    [1, 1, 1, 1, 4, 4, 1, 1, 5, 4, 1, 5]
        .into_iter()
        .map(dom)
        .collect()
}

pub fn vamp(s: &'static Scale) -> Vamp {
    let groove = groove_for(s.id);
    if matches!(s.id, "blues" | "major-blues" | "bebop-dominant") {
        return Vamp {
            chords: twelve_bar(),
            groove,
            host: None,
        };
    }
    let build = |host: &Scale, degs: &[usize]| {
        let bars = if degs.len() <= 2 { 2 } else { 1 };
        degs.iter().map(|&d| diatonic(host, d, bars)).collect()
    };
    if let Some((h, degs)) = borrowed(s.id) {
        let h = theory::scale(h).expect("known host");
        return Vamp {
            chords: build(h, degs),
            groove,
            host: Some(h),
        };
    }
    if s.len() == 7 {
        if let Some(degs) = progression(s.id) {
            return Vamp {
                chords: build(s, degs),
                groove,
                host: None,
            };
        }
    }
    // Pentatonics borrow the progression of a major mode they fit: one whose colour they
    // carry if there is one, else the most common home for their sound.
    let modes = |ids: &'static [&'static str]| ids.iter().map(|id| theory::scale(id).unwrap());
    let host = (s.len() < 7)
        .then(|| {
            modes(&MAJOR_MODES)
                .find(|m| fit(s, m).fits && fit(s, m).has_color)
                .or_else(|| modes(&FALLBACK_HOSTS).find(|m| fit(s, m).fits))
        })
        .flatten();
    match host {
        Some(h) => Vamp {
            chords: build(h, progression(h.id).unwrap()),
            groove,
            host: Some(h),
        },
        None => Vamp {
            chords: vec![tonic(s)],
            groove,
            host: None,
        },
    }
}

/// Chord root of the strummed guitar, in E2..D#3.
fn guitar_root(key_pc: u8, c: &Chord) -> u8 {
    40 + (key_pc + c.root_semis() + 8) % 12
}

/// A barre-chord-like voicing: root, fifth, seventh (or octave), then third and fifth on top.
pub fn voicing(key_pc: u8, c: &Chord) -> Vec<u8> {
    let r = guitar_root(key_pc, c);
    let t = &c.tones;
    let mut v = vec![r];
    if let Some(&f) = t.get(2) {
        v.push(r + f);
    }
    v.push(r + t.get(3).copied().unwrap_or(12));
    if let Some(&th) = t.get(1) {
        v.push(r + 12 + th);
    }
    if let Some(&f) = t.get(2) {
        v.push(r + 12 + f);
    }
    v.sort();
    v.dedup();
    v
}

/// Bass root in E1..D#2.
fn bass_root(key_pc: u8, c: &Chord) -> u8 {
    28 + (key_pc + c.root_semis() + 8) % 12
}

#[derive(Clone, Copy)]
pub struct Mix {
    pub drums: bool,
    pub bass: bool,
    pub guitar: bool,
}

pub fn pattern(v: &Vamp, key: Note, bpm: u32, mix: Mix) -> Pattern {
    let g = v.groove;
    let spb = g.steps_per_bar();
    let key_pc = key.pc();
    let mut steps: Vec<Vec<Hit>> = vec![Vec::new(); v.steps() as usize];
    let total_bars = v.bars() as usize;
    let bar_chords: Vec<&Chord> = v
        .chords
        .iter()
        .flat_map(|c| std::iter::repeat_n(c, c.bars as usize))
        .collect();
    let vel = |c: u8| match c {
        b'X' | b'D' | b'U' | b'A' => 1.0,
        b'g' => 0.35,
        b'd' | b'u' => 0.55,
        _ => 0.8,
    };
    let mut arp = 0usize;
    for (bar, chord) in bar_chords.iter().enumerate() {
        let next = bar_chords[(bar + 1) % total_bars];
        let last = bar + 1 == total_bars && total_bars > 1;
        let shape = voicing(key_pc, chord);
        let b0 = bass_root(key_pc, chord);
        for s in 0..spb {
            let out = &mut steps[bar * spb + s];
            if mix.drums {
                for (inst, line) in g.drum_lines() {
                    let line = if inst == Inst::Snare && last {
                        g.fill
                    } else {
                        line
                    };
                    let ch = line.as_bytes()[s];
                    if ch != b'.' {
                        out.push(Hit {
                            inst,
                            midi: 0,
                            vel: vel(ch),
                            offset_ms: 0.0,
                        });
                    }
                }
                if bar == 0 && s == 0 {
                    out.push(Hit {
                        inst: Inst::Crash,
                        midi: 0,
                        vel: 0.7,
                        offset_ms: 0.0,
                    });
                }
            }
            if mix.bass {
                let t = &chord.tones;
                let note = match g.bass.as_bytes()[s] {
                    b'x' => Some(b0),
                    b'3' => t.get(1).map(|x| b0 + x),
                    b'5' => Some(b0 + t.get(2).copied().unwrap_or(7)),
                    b'7' => Some(b0 + t.get(3).copied().unwrap_or(10)),
                    b'6' => Some(b0 + 9),
                    b'o' => Some(b0 + 12),
                    b'>' => {
                        let target = bass_root(key_pc, next);
                        Some(if target == b0 { b0 + 6 } else { target - 1 })
                    }
                    _ => None,
                };
                if let Some(midi) = note {
                    out.push(Hit {
                        inst: Inst::Bass,
                        midi,
                        vel: 0.9,
                        offset_ms: 0.0,
                    });
                }
            }
            if mix.guitar {
                let ch = g.comp.as_bytes()[s];
                match ch {
                    b'D' | b'd' | b'U' | b'u' => {
                        let up = ch.eq_ignore_ascii_case(&b'U');
                        let notes: Vec<u8> = if up {
                            shape.iter().rev().take(3).copied().collect()
                        } else {
                            shape.clone()
                        };
                        let spread = if up { 9.0 } else { 14.0 };
                        for (i, &midi) in notes.iter().enumerate() {
                            out.push(Hit {
                                inst: Inst::Guitar,
                                midi,
                                vel: vel(ch) * 0.75,
                                offset_ms: i as f32 * spread,
                            });
                        }
                    }
                    b'a' | b'A' => {
                        // Up and down the voicing, one octave higher so it rings over the bass.
                        let n = shape.len();
                        let i = arp % (2 * n - 2).max(1);
                        let idx = if i < n { i } else { 2 * n - 2 - i };
                        arp += 1;
                        out.push(Hit {
                            inst: Inst::Arp,
                            midi: shape[idx] + 12,
                            vel: vel(ch) * 0.7,
                            offset_ms: 0.0,
                        });
                    }
                    _ => {}
                }
            }
        }
    }
    Pattern {
        steps,
        steps_per_beat: g.steps_per_beat,
        bpm,
        swing: g.swing,
    }
}

/// "Land on D F A C; the colour note B makes it Dorian."
pub fn tip(s: &Scale, v: &Vamp, chord: usize, key: Note) -> String {
    let c = &v.chords[chord];
    let tones: Vec<String> = c
        .tones
        .iter()
        .map(|&t| {
            let semis = (c.root_semis() + t) % 12;
            match s.degree_index(semis) {
                Some(i) => s.spell(key)[i].to_string(),
                None => Note::from_root_index(((key.pc() + semis) % 12) as usize).to_string(),
            }
        })
        .collect();
    let colour: Vec<String> = s
        .color_degrees()
        .iter()
        .map(|d| format!("{} ({d})", key.up(*d)))
        .collect();
    format!(
        "Over {}, land on {}. The colour note {} is what makes it {}.",
        c.name(key),
        tones.join(" "),
        colour.join(" and "),
        s.name
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theory::{scale, SCALES};

    #[test]
    fn groove_lines_fill_one_bar() {
        for g in GROOVES {
            let n = g.steps_per_bar();
            for line in [
                g.kick, g.snare, g.hat, g.open_hat, g.rim, g.bass, g.comp, g.fill,
            ] {
                assert_eq!(line.len(), n, "{}: '{line}'", g.id);
            }
        }
    }

    #[test]
    fn every_scale_has_a_vamp() {
        for s in SCALES {
            let v = vamp(s);
            assert!(!v.chords.is_empty(), "{}", s.id);
            let p = pattern(
                &v,
                Note::parse("E").unwrap(),
                100,
                Mix {
                    drums: true,
                    bass: true,
                    guitar: true,
                },
            );
            assert_eq!(p.steps.len() as u32, v.steps());
            assert!(p
                .steps
                .iter()
                .flatten()
                .all(|h| h.inst != Inst::Bass || (27..=52).contains(&h.midi)));
        }
    }

    #[test]
    fn modal_progressions_are_the_classic_ones() {
        let names = |id: &str, key: &str| -> Vec<String> {
            let k = Note::parse(key).unwrap();
            vamp(scale(id).unwrap())
                .chords
                .iter()
                .map(|c| c.name(k))
                .collect()
        };
        assert_eq!(names("dorian", "D"), ["Dm7", "G7"]);
        assert_eq!(names("mixolydian", "G"), ["G7", "Fmaj7", "Cmaj7", "G7"]);
        assert_eq!(names("lydian", "F"), ["Fmaj7", "G7"]);
        assert_eq!(names("phrygian", "E"), ["Em7", "Fmaj7", "G7", "Fmaj7"]);
        assert_eq!(names("aeolian", "A"), ["Am7", "G7", "Fmaj7", "G7"]);
        assert_eq!(names("ionian", "C"), ["Cmaj7", "G7", "Am7", "Fmaj7"]);
    }

    #[test]
    fn numerals() {
        let v = vamp(scale("mixolydian").unwrap());
        let n: Vec<String> = v.chords.iter().map(|c| c.numeral()).collect();
        assert_eq!(n, ["I7", "bVIImaj7", "IVmaj7", "I7"]);
        let v = vamp(scale("aeolian").unwrap());
        assert_eq!(v.chords[0].numeral(), "im7");
    }

    #[test]
    fn pentatonics_borrow_a_mode_they_colour() {
        let v = vamp(scale("minor-pentatonic").unwrap());
        assert_eq!(v.host.map(|h| h.id), Some("aeolian"));
        let v = vamp(scale("major-pentatonic").unwrap());
        assert_eq!(v.host.map(|h| h.id), Some("ionian"));
        let v = vamp(scale("egyptian").unwrap());
        assert_eq!(v.host.map(|h| h.id), Some("mixolydian"));
        let v = vamp(scale("whole-tone").unwrap());
        assert!(v.host.is_none());
        assert_eq!(chord_suffix(&v.chords[0].tones), "7#5");
        let v = vamp(scale("whole-half").unwrap());
        assert_eq!(chord_suffix(&v.chords[0].tones), "dim7");
        let v = vamp(scale("half-whole").unwrap());
        assert_eq!(chord_suffix(&v.chords[0].tones), "7");
    }

    #[test]
    fn chord_tones_belong_to_the_scale() {
        for s in SCALES.iter().filter(|s| s.len() == 7) {
            let v = vamp(s);
            if v.host.is_some() {
                continue;
            }
            for c in &v.chords {
                let set = theory::pc_set(s, 0);
                assert_eq!(c.pc_mask(0) & !set, 0, "{} {}", s.id, c.numeral());
            }
        }
    }

    #[test]
    fn every_chord_has_a_name() {
        for s in SCALES {
            for c in vamp(s).chords {
                assert_ne!(chord_suffix(&c.tones), "?", "{} {:?}", s.id, c.tones);
            }
        }
    }

    #[test]
    fn new_scales_get_their_own_band() {
        let names = |id: &str, key: &str| -> (Vec<String>, &str) {
            let v = vamp(scale(id).unwrap());
            let k = Note::parse(key).unwrap();
            (v.chords.iter().map(|c| c.name(k)).collect(), v.groove.id)
        };
        assert_eq!(
            names("bebop-major", "C"),
            (
                vec!["Dm7".into(), "G7".into(), "Cmaj7".into(), "Cmaj7".into()],
                "swing"
            )
        );
        assert_eq!(names("bebop-dominant", "F").0.len(), 12);
        assert_eq!(
            names("ukrainian-dorian", "D"),
            (vec!["Dm7".into(), "E7".into()], "bulgar")
        );
        assert_eq!(
            names("harmonic-major", "C"),
            (vec!["Cmaj7".into(), "Fm(maj7)".into()], "bossa")
        );
        assert_eq!(names("kumoi", "A").1, "dream");
        assert_eq!(
            vamp(scale("pelog").unwrap()).host.map(|h| h.id),
            Some("phrygian")
        );
    }

    #[test]
    fn locate_walks_the_progression() {
        let v = vamp(scale("ionian").unwrap());
        let at = |step| {
            let p = v.locate(step);
            (p.chord, p.beat, p.beat_frac)
        };
        assert_eq!(at(0), (0, 0, 0.0));
        assert_eq!(at(16 + 4), (1, 1, 0.0));
        assert_eq!(at(3 * 16 + 14), (3, 3, 0.5));
        assert_eq!(at(4 * 16), (0, 0, 0.0));
        let v = vamp(scale("dorian").unwrap());
        assert_eq!(v.locate(16).chord_frac, 0.5);
    }
}
