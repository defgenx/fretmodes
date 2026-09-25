//! Exercise generation. Answers are computed from `theory`, never stored.

use crate::fretboard::Tuning;
use crate::theory::{self, scale, scale_index, Degree, Note, MAJOR_MODES, ROOTS};

/// xorshift64*: plenty for shuffling quiz questions, no dependency needed.
pub struct Rng(u64);

impl Rng {
    pub fn seeded() -> Rng {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        Rng(t | 1)
    }

    #[cfg(test)]
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ear,
    Color,
    Relative,
    Formula,
    Hunt,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Ear,
        Kind::Color,
        Kind::Relative,
        Kind::Formula,
        Kind::Hunt,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Ear => "Ear training",
            Kind::Color => "Colour note",
            Kind::Relative => "Parent key",
            Kind::Formula => "Name the formula",
            Kind::Hunt => "Fretboard hunt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Easy => "Easy",
            Level::Medium => "Medium",
            Level::Hard => "Hard",
        }
    }

    pub fn next(self) -> Level {
        match self {
            Level::Easy => Level::Medium,
            Level::Medium => Level::Hard,
            Level::Hard => Level::Easy,
        }
    }

    /// Modes in play: easy starts with the major/minor contrast, hard uses all seven.
    pub fn modes(self) -> &'static [&'static str] {
        match self {
            Level::Easy => &["ionian", "aeolian"],
            Level::Medium => &["ionian", "dorian", "mixolydian", "aeolian"],
            Level::Hard => &MAJOR_MODES,
        }
    }
}

pub struct Hunt {
    pub string: usize,
    pub pc: u8,
}

pub struct Question {
    pub kind: Kind,
    pub prompt: String,
    pub choices: Vec<String>,
    pub answer: usize,
    pub explain: String,
    pub scale: usize,
    pub root: Note,
    pub hunt: Option<Hunt>,
}

fn with_distractors(
    rng: &mut Rng,
    correct: String,
    pool: impl IntoIterator<Item = String>,
    n: usize,
) -> (Vec<String>, usize) {
    let mut others: Vec<String> = pool.into_iter().filter(|c| *c != correct).collect();
    others.sort();
    others.dedup();
    rng.shuffle(&mut others);
    let mut choices: Vec<String> = others.into_iter().take(n - 1).collect();
    choices.push(correct.clone());
    rng.shuffle(&mut choices);
    let answer = choices.iter().position(|c| *c == correct).unwrap();
    (choices, answer)
}

/// A root whose spelling of the scale needs no double sharps or flats.
fn friendly_root(rng: &mut Rng, id: &str) -> Note {
    let s = scale(id).unwrap();
    loop {
        let root = Note::parse(rng.pick(&ROOTS)).unwrap();
        if s.spell(root).iter().all(|n| n.acc.abs() <= 1) {
            return root;
        }
    }
}

pub fn generate(kind: Kind, level: Level, tuning: &Tuning, rng: &mut Rng) -> Question {
    let modes = level.modes();
    match kind {
        Kind::Ear => {
            let id = *rng.pick(modes);
            let root = Note::from_root_index(rng.below(12));
            let s = scale(id).unwrap();
            let choices: Vec<String> = modes
                .iter()
                .map(|m| scale(m).unwrap().name.to_string())
                .collect();
            Question {
                kind,
                prompt: "Listen over the drone: which mode is it?".into(),
                answer: modes.iter().position(|m| *m == id).unwrap(),
                choices,
                explain: format!(
                    "{root} {}: {}. Listen for {}.",
                    s.name,
                    s.formula,
                    colour_list(id)
                ),
                scale: scale_index(id),
                root,
                hunt: None,
            }
        }
        Kind::Color => {
            let pool: Vec<&str> = MAJOR_MODES
                .iter()
                .copied()
                .filter(|m| *m != "ionian")
                .collect();
            let id = *rng.pick(&pool);
            let s = scale(id).unwrap();
            let correct = s.color_degrees()[0].to_string();
            let distract = pool
                .iter()
                .map(|m| scale(m).unwrap().color_degrees()[0].to_string())
                .chain(["3", "5", "b3"].map(String::from));
            let (choices, answer) = with_distractors(rng, correct, distract, 4);
            Question {
                kind,
                prompt: format!("Which degree gives {} its colour?", s.name),
                choices,
                answer,
                explain: format!("{} = {}. {}", s.name, s.formula, s.mood),
                scale: scale_index(id),
                root: Note::parse("C").unwrap(),
                hunt: None,
            }
        }
        Kind::Relative => {
            let pool: Vec<&str> = MAJOR_MODES
                .iter()
                .copied()
                .filter(|m| *m != "ionian")
                .collect();
            let id = *rng.pick(&pool);
            let s = scale(id).unwrap();
            let n = s.major_mode_number().unwrap();
            let (root, parent) = loop {
                let root = friendly_root(rng, id);
                let parent = root.down(Degree { num: n, acc: 0 });
                if parent.acc.abs() <= 1 {
                    break (root, parent);
                }
            };
            let distract = ROOTS
                .iter()
                .filter(|r| Note::parse(r).unwrap().pc() != parent.pc())
                .map(|r| r.to_string());
            let (choices, answer) = with_distractors(rng, parent.to_string(), distract, 4);
            let ordinal = ["1st", "2nd", "3rd", "4th", "5th", "6th", "7th"][n as usize - 1];
            Question {
                kind,
                prompt: format!("{root} {} uses the notes of which major scale?", s.name),
                choices,
                answer,
                explain: format!("{} is the {ordinal} mode: {root} is the {ordinal} note of {parent} major ({}).", s.name, spell(scale("ionian").unwrap(), parent)),
                scale: scale_index(id),
                root,
                hunt: None,
            }
        }
        Kind::Formula => {
            let mut pool: Vec<&str> = modes.to_vec();
            if level == Level::Hard {
                pool.extend([
                    "major-pentatonic",
                    "minor-pentatonic",
                    "egyptian",
                    "blues",
                    "harmonic-minor",
                    "phrygian-dominant",
                    "melodic-minor",
                    "lydian-dominant",
                ]);
            } else {
                pool.extend(["major-pentatonic", "minor-pentatonic"]);
            }
            let id = *rng.pick(&pool);
            let s = scale(id).unwrap();
            let (choices, answer) = with_distractors(
                rng,
                s.name.to_string(),
                pool.iter().map(|m| scale(m).unwrap().name.to_string()),
                4,
            );
            Question {
                kind,
                prompt: format!("Which scale is  {}  ?", s.formula),
                choices,
                answer,
                explain: format!("{}: {}", s.name, s.mood),
                scale: scale_index(id),
                root: Note::parse("C").unwrap(),
                hunt: None,
            }
        }
        Kind::Hunt => {
            let id = *rng.pick(modes);
            let s = scale(id).unwrap();
            let root = friendly_root(rng, id);
            let idx = rng.below(s.len());
            let note = s.spell(root)[idx];
            let string = rng.below(tuning.open.len());
            let frets: Vec<String> = (0..=12u8)
                .filter(|f| (tuning.open[string] + f) % 12 == note.pc())
                .map(|f| f.to_string())
                .collect();
            Question {
                kind,
                prompt: format!(
                    "Find the {} of {root} {} ({note}) on the {} string, then press Enter.",
                    s.degrees()[idx],
                    s.name,
                    tuning.labels[string]
                ),
                choices: Vec::new(),
                answer: 0,
                explain: format!(
                    "{note} is at fret {} on the {} string.",
                    frets.join(" and "),
                    tuning.labels[string]
                ),
                scale: scale_index(id),
                root,
                hunt: Some(Hunt {
                    string,
                    pc: note.pc(),
                }),
            }
        }
    }
}

fn colour_list(id: &str) -> String {
    let s = scale(id).unwrap();
    let d: Vec<String> = s.color_degrees().iter().map(|d| d.to_string()).collect();
    format!("the {}", d.join(" and "))
}

fn spell(s: &theory::Scale, root: Note) -> String {
    s.spell(root)
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fretboard::TUNINGS;
    use crate::theory::SCALES;

    #[test]
    fn questions_are_well_formed() {
        let mut rng = Rng::new(42);
        for _ in 0..500 {
            for kind in Kind::ALL {
                for level in [Level::Easy, Level::Medium, Level::Hard] {
                    let q = generate(kind, level, &TUNINGS[0], &mut rng);
                    if kind == Kind::Hunt {
                        assert!(q.hunt.is_some());
                    } else {
                        assert!(q.answer < q.choices.len(), "{kind:?}");
                        let mut c = q.choices.clone();
                        c.sort();
                        c.dedup();
                        assert_eq!(
                            c.len(),
                            q.choices.len(),
                            "duplicate choices in {kind:?}: {:?}",
                            q.choices
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn parent_key_answers_are_correct() {
        let mut rng = Rng::new(7);
        for _ in 0..200 {
            let q = generate(Kind::Relative, Level::Hard, &TUNINGS[0], &mut rng);
            let parent = Note::parse(&q.choices[q.answer]).unwrap();
            let s = &SCALES[q.scale];
            assert_eq!(
                theory::pc_set(s, q.root.pc()),
                theory::pc_set(scale("ionian").unwrap(), parent.pc()),
                "{}",
                q.prompt
            );
        }
    }
}
