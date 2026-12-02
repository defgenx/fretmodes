//! Notes, intervals, scales and the relations between them.
//!
//! Everything is computed from a scale's degree formula (`"1 2 b3 4 5 6 b7"`),
//! so spelling, chords and "does X fit over Y" never need hand-written tables.

use std::fmt;

const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
const LETTER_PC: [i16; 7] = [0, 2, 4, 5, 7, 9, 11];
/// Semitones of degrees 1..7 in the major scale.
const MAJOR: [i16; 7] = [0, 2, 4, 5, 7, 9, 11];

/// The twelve roots offered in the UI, with their most common spelling.
pub const ROOTS: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

/// A spelled note: a letter plus sharps (>0) or flats (<0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub letter: u8,
    pub acc: i8,
}

impl Note {
    pub fn parse(s: &str) -> Option<Note> {
        let mut chars = s.trim().chars();
        let l = chars.next()?.to_ascii_uppercase();
        let letter = LETTERS.iter().position(|&c| c == l)? as u8;
        let mut acc = 0i8;
        for c in chars {
            match c {
                '#' | '♯' => acc += 1,
                'b' | '♭' => acc -= 1,
                'x' | '𝄪' => acc += 2,
                _ => return None,
            }
        }
        (acc.abs() <= 2).then_some(Note { letter, acc })
    }

    /// Pitch class, 0 = C.
    pub fn pc(self) -> u8 {
        (LETTER_PC[self.letter as usize] + self.acc as i16).rem_euclid(12) as u8
    }

    /// The note a given degree above this one, spelled on the right letter.
    pub fn up(self, d: Degree) -> Note {
        let letter = (self.letter + d.num - 1) % 7;
        let target = self.pc() as i16 + d.semitones();
        Note {
            letter,
            acc: accidental(letter, target),
        }
    }

    /// The note a given degree below this one (e.g. the parent key of a mode).
    pub fn down(self, d: Degree) -> Note {
        let letter = (self.letter + 7 - (d.num - 1)) % 7;
        let target = self.pc() as i16 - d.semitones();
        Note {
            letter,
            acc: accidental(letter, target),
        }
    }

    pub fn from_root_index(i: usize) -> Note {
        Note::parse(ROOTS[i % 12]).expect("ROOTS are valid")
    }
}

fn accidental(letter: u8, target_pc: i16) -> i8 {
    let diff = (target_pc - LETTER_PC[letter as usize]).rem_euclid(12);
    (if diff > 6 { diff - 12 } else { diff }) as i8
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", LETTERS[self.letter as usize])?;
        let (sym, n) = if self.acc >= 0 {
            ('#', self.acc)
        } else {
            ('b', -self.acc)
        };
        for _ in 0..n {
            write!(f, "{sym}")?;
        }
        Ok(())
    }
}

/// A scale degree such as `b3` or `#4`, relative to the major scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Degree {
    pub num: u8,
    pub acc: i8,
}

impl Degree {
    pub fn parse(s: &str) -> Option<Degree> {
        let acc = s
            .chars()
            .take_while(|c| *c == 'b' || *c == '#')
            .fold(0i8, |a, c| a + if c == '#' { 1 } else { -1 });
        let num: u8 = s.trim_start_matches(['b', '#']).parse().ok()?;
        (1..=7).contains(&num).then_some(Degree { num, acc })
    }

    pub fn semitones(self) -> i16 {
        MAJOR[self.num as usize - 1] + self.acc as i16
    }
}

impl fmt::Display for Degree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sym, n) = if self.acc >= 0 {
            ('#', self.acc)
        } else {
            ('b', -self.acc)
        };
        for _ in 0..n {
            write!(f, "{sym}")?;
        }
        write!(f, "{}", self.num)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// The seven modes of the major scale.
    Major,
    HarmonicMinor,
    MelodicMinor,
    /// Seven-note scales plus one chromatic passing note.
    Bebop,
    Pentatonic,
    Blues,
    Exotic,
    Symmetric,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::Major => "Modes of the major scale",
            Family::HarmonicMinor => "Harmonic minor family",
            Family::MelodicMinor => "Melodic minor family",
            Family::Bebop => "Bebop",
            Family::Pentatonic => "Pentatonic",
            Family::Blues => "Blues",
            Family::Exotic => "Exotic / world",
            Family::Symmetric => "Symmetric",
        }
    }
}

pub struct Scale {
    pub id: &'static str,
    pub name: &'static str,
    pub aka: &'static str,
    pub family: Family,
    /// Degree formula, space separated, ascending from `1`.
    pub formula: &'static str,
    /// The degrees that make this scale sound like itself (its "colour").
    pub color: &'static str,
    pub mood: &'static str,
}

impl Scale {
    pub fn degrees(&self) -> Vec<Degree> {
        self.formula
            .split_whitespace()
            .map(|d| Degree::parse(d).expect("catalog formulas are valid"))
            .collect()
    }

    pub fn color_degrees(&self) -> Vec<Degree> {
        self.color
            .split_whitespace()
            .map(|d| Degree::parse(d).expect("catalog colours are valid"))
            .collect()
    }

    /// Semitone offsets from the root, ascending.
    pub fn semitones(&self) -> Vec<u8> {
        self.degrees()
            .iter()
            .map(|d| d.semitones().rem_euclid(12) as u8)
            .collect()
    }

    /// Pitch-class set relative to the root: bit n set = n semitones above the root.
    pub fn mask(&self) -> u16 {
        self.semitones().iter().fold(0, |m, s| m | 1 << s)
    }

    pub fn len(&self) -> usize {
        self.formula.split_whitespace().count()
    }

    pub fn spell(&self, root: Note) -> Vec<Note> {
        self.degrees().into_iter().map(|d| root.up(d)).collect()
    }

    /// Index of the degree `semis` semitones above the root, if it is in the scale.
    pub fn degree_index(&self, semis: u8) -> Option<usize> {
        self.semitones().iter().position(|&s| s == semis % 12)
    }

    pub fn is_color(&self, idx: usize) -> bool {
        let d = self.degrees()[idx];
        self.color_degrees().contains(&d)
    }

    /// Position (1..7) in the major scale for the diatonic modes.
    pub fn major_mode_number(&self) -> Option<u8> {
        (self.family == Family::Major)
            .then(|| MAJOR_MODES.iter().position(|id| *id == self.id).unwrap() as u8 + 1)
    }

    /// Tonic chord built by stacking thirds (7-note scales only).
    pub fn tonic_chord(&self) -> Option<Vec<u8>> {
        if self.len() != 7 {
            return None;
        }
        let s = self.semitones();
        Some(vec![s[0], s[2], s[4], s[6]])
    }
}

/// Chord suffix for a root-position chord given as semitones from its root.
pub fn chord_suffix(tones: &[u8]) -> &'static str {
    match tones {
        [0, 4, 7, 11] => "maj7",
        [0, 4, 7, 10] => "7",
        [0, 3, 7, 10] => "m7",
        [0, 3, 7, 11] => "m(maj7)",
        [0, 3, 6, 10] => "m7b5",
        [0, 3, 6, 9] => "dim7",
        [0, 4, 8, 11] => "maj7#5",
        [0, 4, 6, 10] => "7b5",
        [0, 4, 8, 10] => "7#5",
        [0, 4, 6, 11] => "maj7b5",
        [0, 3, 6, 11] => "dim(maj7)",
        [0, 4, 7] => "",
        [0, 3, 7] => "m",
        [0, 3, 6] => "dim",
        [0, 4, 8] => "aug",
        _ => "?",
    }
}

pub const MAJOR_MODES: [&str; 7] = [
    "ionian",
    "dorian",
    "phrygian",
    "lydian",
    "mixolydian",
    "aeolian",
    "locrian",
];

/// The seven major modes from brightest to darkest; each step lowers one note.
pub const BRIGHTNESS: [&str; 7] = [
    "lydian",
    "ionian",
    "mixolydian",
    "dorian",
    "aeolian",
    "phrygian",
    "locrian",
];

pub static SCALES: &[Scale] = &[
    Scale { id: "ionian", name: "Ionian", aka: "Major scale", family: Family::Major, formula: "1 2 3 4 5 6 7", color: "4 7", mood: "Bright, resolved, 'home'. The reference every other mode is measured against." },
    Scale { id: "dorian", name: "Dorian", aka: "", family: Family::Major, formula: "1 2 b3 4 5 6 b7", color: "6", mood: "Minor but hopeful and groovy: the natural 6 lifts the minor sound. Funk, jazz, Santana." },
    Scale { id: "phrygian", name: "Phrygian", aka: "", family: Family::Major, formula: "1 b2 b3 4 5 b6 b7", color: "b2", mood: "Dark, tense, Spanish-flavoured: the b2 leans hard on the root. Flamenco and metal." },
    Scale { id: "lydian", name: "Lydian", aka: "", family: Family::Major, formula: "1 2 3 #4 5 6 7", color: "#4", mood: "Dreamy, floating, 'film score' major: the #4 removes the gravity of the 4th." },
    Scale { id: "mixolydian", name: "Mixolydian", aka: "Dominant scale", family: Family::Major, formula: "1 2 3 4 5 6 b7", color: "b7", mood: "Major with attitude: bluesy, rock, Celtic. The b7 never quite resolves." },
    Scale { id: "aeolian", name: "Aeolian", aka: "Natural minor", family: Family::Major, formula: "1 2 b3 4 5 b6 b7", color: "b6", mood: "Sad, serious, the classic minor key sound. The b6 is what darkens it next to Dorian." },
    Scale { id: "locrian", name: "Locrian", aka: "", family: Family::Major, formula: "1 b2 b3 4 b5 b6 b7", color: "b5 b2", mood: "Unstable: the diminished 5th means the tonic chord itself is not at rest. Heavy metal riffs." },
    Scale { id: "major-pentatonic", name: "Major pentatonic", aka: "", family: Family::Pentatonic, formula: "1 2 3 5 6", color: "3", mood: "Open, sweet, country and pop. No half steps, so no note ever clashes." },
    Scale { id: "egyptian", name: "Egyptian", aka: "Suspended pentatonic", family: Family::Pentatonic, formula: "1 2 4 5 b7", color: "4 b7", mood: "No 3rd, so neither major nor minor: ancient, modal, 'sus' sound." },
    Scale { id: "man-gong", name: "Man gong", aka: "3rd mode of major pentatonic", family: Family::Pentatonic, formula: "1 b3 4 b6 b7", color: "b6", mood: "Dark minor pentatonic with a b6 instead of a 5th." },
    Scale { id: "yo", name: "Yo", aka: "Ritsusen, 4th mode of major pentatonic", family: Family::Pentatonic, formula: "1 2 4 5 6", color: "4 6", mood: "Folk and Japanese flavour; also sus, no 3rd." },
    Scale { id: "minor-pentatonic", name: "Minor pentatonic", aka: "", family: Family::Pentatonic, formula: "1 b3 4 5 b7", color: "b3", mood: "The rock and blues workhorse. The first scale most guitarists learn." },
    Scale { id: "hirajoshi", name: "Hirajoshi", aka: "Japanese", family: Family::Pentatonic, formula: "1 2 b3 5 b6", color: "b6", mood: "Japanese koto sound: two half steps in five notes." },
    Scale { id: "in-sen", name: "In-sen", aka: "Japanese", family: Family::Pentatonic, formula: "1 b2 4 5 b7", color: "b2", mood: "Stark Japanese scale, a Phrygian sound with only five notes." },
    Scale { id: "kumoi", name: "Kumoi", aka: "Japanese", family: Family::Pentatonic, formula: "1 2 b3 5 6", color: "6", mood: "Soft Japanese minor: a minor pentatonic with the Dorian 6 in place of the b7." },
    Scale { id: "iwato", name: "Iwato", aka: "Japanese", family: Family::Pentatonic, formula: "1 b2 4 b5 b7", color: "b2 b5", mood: "The darkest Japanese scale: no 3rd, no 5th, only tension. Temple bells and metal riffs." },
    Scale { id: "pelog", name: "Pelog", aka: "Balinese gamelan, tempered", family: Family::Pentatonic, formula: "1 b2 b3 5 b6", color: "b2 b6", mood: "The gamelan of Bali and Java squeezed into twelve notes: shimmering and hypnotic." },
    Scale { id: "blues", name: "Blues", aka: "Minor blues", family: Family::Blues, formula: "1 b3 4 b5 5 b7", color: "b5", mood: "Minor pentatonic plus the 'blue note' b5." },
    Scale { id: "major-blues", name: "Major blues", aka: "", family: Family::Blues, formula: "1 2 b3 3 5 6", color: "b3", mood: "Major pentatonic plus the b3 slid into the 3." },
    Scale { id: "harmonic-minor", name: "Harmonic minor", aka: "", family: Family::HarmonicMinor, formula: "1 2 b3 4 5 b6 7", color: "b6 7", mood: "Classical and neoclassical minor: the raised 7 creates a big b6-7 gap." },
    Scale { id: "locrian-sharp6", name: "Locrian #6", aka: "2nd mode of harmonic minor", family: Family::HarmonicMinor, formula: "1 b2 b3 4 b5 6 b7", color: "6", mood: "Locrian with a natural 6: still unstable, with a strange sweetness. Over m7b5 chords in minor keys." },
    Scale { id: "ionian-sharp5", name: "Ionian #5", aka: "Ionian augmented, 3rd mode of harmonic minor", family: Family::HarmonicMinor, formula: "1 2 3 4 #5 6 7", color: "#5", mood: "Major with a raised 5th: bright but uneasy, as if the tonic chord were about to move." },
    Scale { id: "ukrainian-dorian", name: "Ukrainian Dorian", aka: "Dorian #4, Romanian minor, 4th mode of harmonic minor", family: Family::HarmonicMinor, formula: "1 2 b3 #4 5 6 b7", color: "#4 6", mood: "Dorian with a #4: klezmer, Romanian and Ukrainian folk. A clarinet crying and dancing at once." },
    Scale { id: "phrygian-dominant", name: "Phrygian dominant", aka: "Spanish / Hijaz, 5th mode of harmonic minor", family: Family::HarmonicMinor, formula: "1 b2 3 4 5 b6 b7", color: "b2 3", mood: "The 'Middle Eastern' and flamenco sound people often mean by 'Egyptian' or 'Arabic'." },
    Scale { id: "lydian-sharp2", name: "Lydian #2", aka: "6th mode of harmonic minor", family: Family::HarmonicMinor, formula: "1 #2 3 #4 5 6 7", color: "#2 #4", mood: "Lydian with an augmented 2nd: glittering and exotic, a major sound that winks at minor." },
    Scale { id: "melodic-minor", name: "Melodic minor", aka: "Jazz minor", family: Family::MelodicMinor, formula: "1 2 b3 4 5 6 7", color: "6 7", mood: "Minor with a major top half. Sophisticated, jazzy." },
    Scale { id: "dorian-b2", name: "Dorian b2", aka: "Phrygian #6, 2nd mode of melodic minor", family: Family::MelodicMinor, formula: "1 b2 b3 4 5 6 b7", color: "b2 6", mood: "Phrygian darkness with a Dorian 6: the jazz sound of sus(b9) chords." },
    Scale { id: "lydian-augmented", name: "Lydian augmented", aka: "3rd mode of melodic minor", family: Family::MelodicMinor, formula: "1 2 3 #4 #5 6 7", color: "#4 #5", mood: "Lydian pushed further: the #5 makes it float even higher. Over maj7#5 chords." },
    Scale { id: "lydian-dominant", name: "Lydian dominant", aka: "Acoustic, 4th mode of melodic minor", family: Family::MelodicMinor, formula: "1 2 3 #4 5 6 b7", color: "#4 b7", mood: "Lydian brightness plus Mixolydian bite. The 'Simpsons' chord (7#11)." },
    Scale { id: "mixolydian-b6", name: "Mixolydian b6", aka: "Hindu, Aeolian dominant, 5th mode of melodic minor", family: Family::MelodicMinor, formula: "1 2 3 4 5 b6 b7", color: "3 b6", mood: "Major at the bottom, minor at the top: heroic and melancholic at once, epic film-score sound." },
    Scale { id: "locrian-sharp2", name: "Locrian #2", aka: "Half-diminished, 6th mode of melodic minor", family: Family::MelodicMinor, formula: "1 2 b3 4 b5 b6 b7", color: "2 b5", mood: "The jazz choice over m7b5 chords: Locrian's darkness without its harsh b2." },
    Scale { id: "altered", name: "Altered", aka: "Super Locrian, 7th mode of melodic minor", family: Family::MelodicMinor, formula: "1 b2 #2 3 #4 b6 b7", color: "b2 #2 #4 b6", mood: "Every tension on a dominant chord at once. Jazz V7 before resolving." },
    Scale { id: "bebop-major", name: "Bebop major", aka: "", family: Family::Bebop, formula: "1 2 3 4 5 #5 6 7", color: "#5", mood: "Major plus a chromatic #5. Run it in eighth notes from a chord tone and every chord tone lands on the beat." },
    Scale { id: "bebop-dominant", name: "Bebop dominant", aka: "", family: Family::Bebop, formula: "1 2 3 4 5 6 b7 7", color: "b7 7", mood: "Mixolydian plus the major 7 as a passing note: Charlie Parker's scale over dominant chords." },
    Scale { id: "bebop-dorian", name: "Bebop Dorian", aka: "Bebop minor", family: Family::Bebop, formula: "1 2 b3 3 4 5 6 b7", color: "b3 3", mood: "Dorian with a passing major 3rd: the line slides b3, 3, 4." },
    Scale { id: "double-harmonic", name: "Double harmonic major", aka: "Byzantine / Arabic", family: Family::Exotic, formula: "1 b2 3 4 5 b6 7", color: "b2 7", mood: "Two augmented seconds, exotic and dramatic ('Misirlou')." },
    Scale { id: "harmonic-major", name: "Harmonic major", aka: "", family: Family::Exotic, formula: "1 2 3 4 5 b6 7", color: "b6", mood: "Major with a minor 6th, which puts a minor iv chord in a major key: sweet and wistful." },
    Scale { id: "neapolitan-minor", name: "Neapolitan minor", aka: "", family: Family::Exotic, formula: "1 b2 b3 4 5 b6 7", color: "b2 7", mood: "Harmonic minor with a b2: operatic and tragic, the Neapolitan chord turned into a scale." },
    Scale { id: "neapolitan-major", name: "Neapolitan major", aka: "", family: Family::Exotic, formula: "1 b2 b3 4 5 6 7", color: "b2 6", mood: "Melodic minor with a b2: dark at the bottom, bright at the top." },
    Scale { id: "hungarian-minor", name: "Hungarian minor", aka: "Gypsy minor", family: Family::Exotic, formula: "1 2 b3 #4 5 b6 7", color: "#4 7", mood: "Harmonic minor with a #4, dark and exotic." },
    Scale { id: "hungarian-major", name: "Hungarian major", aka: "", family: Family::Exotic, formula: "1 #2 3 #4 5 6 b7", color: "#2 #4", mood: "A dominant scale with a #2 and a #4: Liszt's Hungarian rhapsodies." },
    Scale { id: "persian", name: "Persian", aka: "", family: Family::Exotic, formula: "1 b2 3 4 b5 b6 7", color: "b2 b5", mood: "Double harmonic with a b5: intensely exotic, every step a surprise." },
    Scale { id: "spanish-8", name: "Spanish 8-tone", aka: "Spanish Phrygian", family: Family::Exotic, formula: "1 b2 #2 3 4 b5 b6 b7", color: "#2 3", mood: "Phrygian dominant plus the minor 3rd: flamenco guitar plays both thirds." },
    Scale { id: "enigmatic", name: "Enigmatic", aka: "Scala enigmatica", family: Family::Exotic, formula: "1 b2 3 #4 #5 #6 7", color: "#5 #6", mood: "Verdi set this riddle of a scale as a puzzle to harmonise: strange, beautiful, never at rest." },
    Scale { id: "prometheus", name: "Prometheus", aka: "Mystic", family: Family::Exotic, formula: "1 2 3 #4 6 b7", color: "#4 b7", mood: "Scriabin's 'mystic chord' laid out as a scale: whole-tone shimmer with a 6." },
    Scale { id: "whole-tone", name: "Whole tone", aka: "", family: Family::Symmetric, formula: "1 2 3 #4 #5 b7", color: "#4 #5", mood: "Only whole steps: dreamy, weightless, Debussy." },
    Scale { id: "half-whole", name: "Diminished (half-whole)", aka: "Dominant diminished", family: Family::Symmetric, formula: "1 b2 #2 3 #4 5 6 b7", color: "b2 #2 #4 6", mood: "Alternating half and whole steps, over dominant 7th chords." },
    Scale { id: "whole-half", name: "Diminished (whole-half)", aka: "", family: Family::Symmetric, formula: "1 2 b3 4 b5 b6 6 7", color: "b5 6", mood: "Alternating whole and half steps, over diminished chords." },
    Scale { id: "augmented", name: "Augmented", aka: "", family: Family::Symmetric, formula: "1 #2 3 5 #5 7", color: "#2 #5", mood: "Two augmented triads a half step apart: symmetric and glassy. Coltrane, Oliver Nelson." },
];

pub fn scale(id: &str) -> Option<&'static Scale> {
    let key = id.to_ascii_lowercase().replace([' ', '_'], "-");
    SCALES
        .iter()
        .find(|s| s.id == key || s.name.to_ascii_lowercase().replace(' ', "-") == key)
}

pub fn scale_index(id: &str) -> usize {
    SCALES
        .iter()
        .position(|s| s.id == id)
        .expect("known scale id")
}

/// How a melody scale `a` behaves over a mode/scale `b` sharing the same root.
pub struct Fit {
    /// Every note of `a` belongs to `b`.
    pub fits: bool,
    /// Degrees of `a` that are not in `b` (the clashes).
    pub clashes: Vec<Degree>,
    /// Degrees of `b` that `a` leaves out.
    pub missing: Vec<Degree>,
    /// `a` contains at least one of `b`'s colour notes.
    pub has_color: bool,
}

pub fn fit(a: &Scale, b: &Scale) -> Fit {
    let (ma, mb) = (a.mask(), b.mask());
    let clashes = a
        .degrees()
        .into_iter()
        .filter(|d| mb & 1 << d.semitones().rem_euclid(12) == 0)
        .collect::<Vec<_>>();
    let missing = b
        .degrees()
        .into_iter()
        .filter(|d| ma & 1 << d.semitones().rem_euclid(12) == 0)
        .collect();
    let has_color = b
        .color_degrees()
        .iter()
        .any(|d| ma & 1 << d.semitones().rem_euclid(12) != 0);
    Fit {
        fits: clashes.is_empty(),
        clashes,
        missing,
        has_color,
    }
}

/// Absolute pitch-class set of a scale on a root.
pub fn pc_set(s: &Scale, root_pc: u8) -> u16 {
    let m = s.mask() as u32;
    (((m << root_pc) | (m >> (12 - root_pc as u32))) & 0xfff) as u16
}

/// Major keys (as pitch classes) whose notes contain every note of the scale.
pub fn parent_major_keys(s: &Scale, root_pc: u8) -> Vec<u8> {
    let set = pc_set(s, root_pc);
    let major = scale("ionian").unwrap();
    (0..12u8)
        .map(|k| (k + root_pc) % 12)
        .filter(|&k| pc_set(major, k) & set == set)
        .collect()
}

/// Starting notes (semitones above `b`'s root) from which every note of `a` lies inside `b`.
pub fn fitting_offsets(a: &Scale, b: &Scale) -> Vec<u8> {
    let target = b.mask();
    (0..12)
        .filter(|&o| pc_set(a, o) & target == pc_set(a, o))
        .collect()
}

/// Name an offset from the root as a degree of `s` when it belongs to it.
pub fn offset_label(s: &Scale, semis: u8) -> String {
    match s.degree_index(semis) {
        Some(i) => s.degrees()[i].to_string(),
        None => [
            "1", "b2", "2", "b3", "3", "4", "b5", "5", "b6", "6", "b7", "7",
        ][semis as usize % 12]
            .to_string(),
    }
}

/// A scale and root that explain a set of played notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guess {
    pub scale: usize,
    pub root: u8,
    pub score: f32,
}

/// The scales (on any root) that hold every note played, best explanation first.
///
/// `weight[pc]` is how much pitch class `pc` was played (seconds, or a count). A scale scores
/// for the notes it explains, loses a little for each of its notes never played (so the
/// smallest fitting scale wins), and gains for a root that was played a lot. Notes under 5%
/// of the loudest are ignored as stray.
pub fn guess(weight: &[f32; 12], max: usize) -> Vec<Guess> {
    let top = weight.iter().cloned().fold(0.0, f32::max);
    if top <= 0.0 {
        return Vec::new();
    }
    let w: Vec<f32> = weight
        .iter()
        .map(|&v| if v < 0.05 * top { 0.0 } else { v / top })
        .collect();
    let heard = w.iter().filter(|&&v| v > 0.0).count();
    if heard < 3 {
        return Vec::new();
    }
    let mut out: Vec<Guess> = Vec::new();
    for (i, s) in SCALES.iter().enumerate() {
        for root in 0..12u8 {
            let set = pc_set(s, root);
            if (0..12).any(|pc| w[pc] > 0.0 && set & 1 << pc == 0) {
                continue;
            }
            let unplayed = (0..12)
                .filter(|&pc| set & 1 << pc != 0 && w[pc] == 0.0)
                .count();
            // Catalogue order is roughly "most common first": a tiny nudge breaks ties.
            let score = 1.5 * w[root as usize] - 0.4 * unplayed as f32 - 0.002 * i as f32;
            out.push(Guess {
                scale: i,
                root,
                score,
            });
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(max);
    out
}

pub fn midi_freq(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(s: &str, root: &str) -> String {
        scale(s)
            .unwrap()
            .spell(Note::parse(root).unwrap())
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn spelling_uses_one_letter_per_degree() {
        assert_eq!(names("ionian", "C"), "C D E F G A B");
        assert_eq!(names("dorian", "D"), "D E F G A B C");
        assert_eq!(names("lydian", "F"), "F G A B C D E");
        assert_eq!(names("phrygian", "E"), "E F G A B C D");
        assert_eq!(names("mixolydian", "Bb"), "Bb C D Eb F G Ab");
        assert_eq!(names("locrian", "F#"), "F# G A B C D E");
        assert_eq!(names("lydian", "F#"), "F# G# A# B# C# D# E#");
        assert_eq!(names("egyptian", "C"), "C D F G Bb");
    }

    #[test]
    fn modes_of_c_major_share_its_notes() {
        let c_major = pc_set(scale("ionian").unwrap(), 0);
        for (i, id) in MAJOR_MODES.iter().enumerate() {
            let root = MAJOR[i] as u8;
            assert_eq!(pc_set(scale(id).unwrap(), root), c_major, "{id}");
        }
    }

    #[test]
    fn parent_key_of_a_mode() {
        let d = scale("phrygian").unwrap().degrees()[0];
        assert_eq!(d.num, 1);
        let e = Note::parse("E").unwrap();
        assert_eq!(e.down(Degree::parse("3").unwrap()).to_string(), "C");
        assert_eq!(parent_major_keys(scale("phrygian").unwrap(), 4), vec![0]);
    }

    #[test]
    fn brightness_ladder_lowers_one_note_per_step() {
        for w in BRIGHTNESS.windows(2) {
            let (a, b) = (
                scale(w[0]).unwrap().semitones(),
                scale(w[1]).unwrap().semitones(),
            );
            let diffs: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
            assert_eq!(diffs.len(), 1, "{} -> {}", w[0], w[1]);
            assert_eq!(*diffs[0].0, diffs[0].1 + 1);
        }
    }

    #[test]
    fn egyptian_fits_dorian_mixolydian_aeolian_only() {
        let eg = scale("egyptian").unwrap();
        let fitting: Vec<_> = MAJOR_MODES
            .iter()
            .filter(|m| fit(eg, scale(m).unwrap()).fits)
            .copied()
            .collect();
        assert_eq!(fitting, ["dorian", "mixolydian", "aeolian"]);
    }

    #[test]
    fn pentatonics_split_into_major_and_minor_modes() {
        let fits = |a: &str| -> Vec<&str> {
            MAJOR_MODES
                .iter()
                .filter(|m| fit(scale(a).unwrap(), scale(m).unwrap()).fits)
                .copied()
                .collect()
        };
        assert_eq!(fits("major-pentatonic"), ["ionian", "lydian", "mixolydian"]);
        assert_eq!(fits("minor-pentatonic"), ["dorian", "phrygian", "aeolian"]);
    }

    #[test]
    fn egyptian_over_phrygian_from_another_root() {
        let offs = fitting_offsets(scale("egyptian").unwrap(), scale("phrygian").unwrap());
        let labels: Vec<_> = offs
            .iter()
            .map(|&o| offset_label(scale("phrygian").unwrap(), o))
            .collect();
        assert_eq!(labels, ["b3", "4", "b7"]);
    }

    #[test]
    fn tonic_chords() {
        let q = |id: &str| chord_suffix(&scale(id).unwrap().tonic_chord().unwrap());
        assert_eq!(q("ionian"), "maj7");
        assert_eq!(q("dorian"), "m7");
        assert_eq!(q("mixolydian"), "7");
        assert_eq!(q("locrian"), "m7b5");
        assert_eq!(q("harmonic-minor"), "m(maj7)");
        assert_eq!(q("phrygian-dominant"), "7");
    }

    #[test]
    fn guesses_what_is_played() {
        let mut w = [0.0f32; 12];
        let mut play = |s: &str, root: u8, root_weight: f32| {
            let set = pc_set(scale(s).unwrap(), root);
            w = std::array::from_fn(|pc| (set & 1 << pc != 0) as u8 as f32);
            w[root as usize] = root_weight;
            let g = guess(&w, 3);
            (SCALES[g[0].scale].id, g[0].root)
        };
        assert_eq!(play("dorian", 2, 3.0), ("dorian", 2));
        assert_eq!(play("phrygian-dominant", 4, 3.0), ("phrygian-dominant", 4));
        assert_eq!(play("minor-pentatonic", 9, 3.0), ("minor-pentatonic", 9));
        assert_eq!(play("ionian", 0, 3.0), ("ionian", 0));
        assert_eq!(play("hirajoshi", 4, 3.0), ("hirajoshi", 4));
        assert!(guess(&[0.0; 12], 3).is_empty());
    }

    #[test]
    fn catalog_is_consistent() {
        for s in SCALES {
            let semis = s.semitones();
            assert!(
                semis.windows(2).all(|w| w[0] < w[1]),
                "{} not ascending",
                s.id
            );
            for c in s.color_degrees() {
                assert!(
                    s.degrees().contains(&c),
                    "{} colour {c} not in formula",
                    s.id
                );
            }
        }
    }
}
