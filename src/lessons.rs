//! Lesson texts, in a small Markdown subset (headings, bullets, quotes, tables,
//! **bold**, `code`). The TUI renders them and `fretmodes lessons --markdown`
//! exports them to docs/THEORY.md, so the two never diverge.
//! Tables that state musical facts are computed from `theory`, not typed by hand.

use crate::theory::{
    self, chord_suffix, fit, scale, Degree, Family, Note, BRIGHTNESS, MAJOR_MODES, SCALES,
};

pub struct Lesson {
    pub title: &'static str,
    pub body: fn() -> String,
}

pub static LESSONS: &[Lesson] = &[
    Lesson {
        title: "Welcome",
        body: welcome,
    },
    Lesson {
        title: "Notes and intervals",
        body: intervals,
    },
    Lesson {
        title: "Scale vs key",
        body: scale_vs_key,
    },
    Lesson {
        title: "What is a mode?",
        body: what_is_a_mode,
    },
    Lesson {
        title: "The brightness ladder",
        body: brightness,
    },
    Lesson {
        title: "Ionian",
        body: || mode_lesson("ionian"),
    },
    Lesson {
        title: "Dorian",
        body: || mode_lesson("dorian"),
    },
    Lesson {
        title: "Phrygian",
        body: || mode_lesson("phrygian"),
    },
    Lesson {
        title: "Lydian",
        body: || mode_lesson("lydian"),
    },
    Lesson {
        title: "Mixolydian",
        body: || mode_lesson("mixolydian"),
    },
    Lesson {
        title: "Aeolian",
        body: || mode_lesson("aeolian"),
    },
    Lesson {
        title: "Locrian",
        body: || mode_lesson("locrian"),
    },
    Lesson {
        title: "Pentatonics and modes",
        body: pentatonics,
    },
    Lesson {
        title: "The Egyptian scale",
        body: egyptian,
    },
    Lesson {
        title: "Can I play X over Y?",
        body: x_over_y,
    },
    Lesson {
        title: "Beyond the major modes",
        body: beyond,
    },
    Lesson {
        title: "Practice routine",
        body: practice,
    },
];

fn c() -> Note {
    Note::parse("C").unwrap()
}

fn spell(id: &str, root: Note) -> String {
    scale(id)
        .unwrap()
        .spell(root)
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn degrees(list: &[Degree]) -> String {
    if list.is_empty() {
        return "-".into();
    }
    list.iter()
        .map(|d| d.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Markdown table with columns padded so it also reads well as plain text.
fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = (0..head.len())
        .map(|i| {
            rows.iter()
                .map(|r| r[i].chars().count())
                .chain([head[i].len()])
                .max()
                .unwrap()
        })
        .collect();
    let line = |cells: Vec<String>| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        format!("| {} |\n", padded.join(" | "))
    };
    let mut out = line(head.iter().map(|s| s.to_string()).collect());
    out += &line(widths.iter().map(|w| "-".repeat(*w)).collect());
    for r in rows {
        out += &line(r.clone());
    }
    out
}

fn chord_name(id: &str, root: Note) -> String {
    let s = scale(id).unwrap();
    match s.tonic_chord() {
        Some(t) => format!("{root}{}", chord_suffix(&t)),
        None => "-".into(),
    }
}

fn welcome() -> String {
    "# Welcome to fretmodes

fretmodes teaches the guitar modes (Ionian, Dorian, Phrygian, Lydian, Mixolydian, Aeolian, Locrian) and the scales around them (pentatonic, Egyptian, blues, harmonic and melodic minor...), on the whole fretboard, with sound.

## The tabs

- **Learn**: these lessons, from \"what is a scale\" to playing one scale over another.
- **Fretboard**: any scale, any root, the whole neck (24 frets), 6 tunings. Hear it, see its positions, switch between note names and degrees.
- **Compare**: pick a scale (say Egyptian) and see over which modes it can be played, and from which starting notes.
- **Exercises**: ear training and theory quizzes, with a score.

## Colours on the fretboard

- **Red**: the root (the note that feels like home).
- **Yellow**: the colour notes, the ones that make the mode sound like itself.
- **Cyan**: the other notes of the scale.

## Sound

Every sound is synthesised on the fly (a plucked-string model), so the program stays tiny. You can play the scale, its chord, any single note, and a **drone** on the root. Use the drone a lot: a mode only sounds like a mode when you can hear its root.

`fretmodes` opens a window. `fretmodes tui` runs the same app in the terminal (press `?` there for the keys), and `fretmodes --help` lists the command-line tools.
"
    .into()
}

fn intervals() -> String {
    let rows: Vec<Vec<String>> = [
        ("1", "Unison / root", 0),
        ("b2", "Minor 2nd", 1),
        ("2", "Major 2nd", 2),
        ("b3", "Minor 3rd", 3),
        ("3", "Major 3rd", 4),
        ("4", "Perfect 4th", 5),
        ("#4 / b5", "Tritone", 6),
        ("5", "Perfect 5th", 7),
        ("b6 / #5", "Minor 6th", 8),
        ("6", "Major 6th", 9),
        ("b7", "Minor 7th", 10),
        ("7", "Major 7th", 11),
    ]
    .iter()
    .map(|(d, n, s)| vec![d.to_string(), n.to_string(), s.to_string()])
    .collect();
    format!(
        "# Notes, intervals and the fretboard

Western music uses **12 notes**, then repeats them an octave higher:

`C  C#/Db  D  D#/Eb  E  F  F#/Gb  G  G#/Ab  A  A#/Bb  B`

There is no sharp or flat between **E and F** or between **B and C**: they are a half step apart.

## On the guitar

- One fret = one **half step** (semitone). Two frets = one **whole step** (tone).
- The **12th fret** is the octave of the open string: everything above it repeats the first 12 frets.
- In standard tuning the strings are a 4th apart (5 frets), except **G to B**, which is a major 3rd (4 frets). That is why every scale shape shifts one fret up when it crosses onto the B string.

## Intervals

An interval is the distance between two notes. This app names every note of a scale by its interval from the root (its **degree**): press `l` on the Fretboard tab to switch between note names and degrees. Thinking in degrees is what makes modes easy: you learn one shape of intervals and move it anywhere.

{}
The whole system of modes is just different choices among these twelve intervals.
",
        table(&["Degree", "Interval", "Half steps"], &rows)
    )
}

fn scale_vs_key() -> String {
    let major = scale("ionian").unwrap();
    let names = major.spell(c());
    let numerals = ["I", "ii", "iii", "IV", "V", "vi", "vii"];
    let rows: Vec<Vec<String>> = MAJOR_MODES
        .iter()
        .enumerate()
        .map(|(i, id)| {
            vec![
                numerals[i].into(),
                chord_name(id, names[i]),
                scale(id).unwrap().name.into(),
                spell(id, names[i]),
            ]
        })
        .collect();
    format!(
        "# Scale vs key

These two words are often mixed up, and the difference is the key (!) to understanding modes.

## A scale is a set of notes

A **scale** is a collection of notes, listed in order from a starting note, and defined by its intervals. The major scale is `W W H W W W H` (whole and half steps), or as degrees `1 2 3 4 5 6 7`. Start it on C and you get **{}**.

## A key is a home

A **key** is a **tonal centre**: one note that feels like home, where melodies want to come back and rest, plus the scale and chords that orbit around it. \"This song is in C major\" means: C is home, and the C major scale supplies the notes and chords.

## Same notes, different home

The white keys of a piano, **C D E F G A B**, are the C major scale. But play them over an A minor chord, keep coming back to A, and you are in **A minor**: same seven notes, different home, completely different mood.

> A scale is *which notes*. A key (or a mode) is *which notes + which one is home*.

That is exactly what a mode is: the same collection of notes heard from a different home. Each chord of a major key is where one of its modes lives:

{}
Songs in D Dorian are usually written with C major's key signature (no sharps or flats) because they use C major's notes. The key signature tells you *which notes*, not *which home*: your ears (and the bass) decide that.
",
        spell("ionian", c()),
        table(&["Chord", "In C", "Mode on that chord", "Notes"], &rows)
    )
}

fn what_is_a_mode() -> String {
    let names = scale("ionian").unwrap().spell(c());
    let relative: Vec<Vec<String>> = MAJOR_MODES
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let s = scale(id).unwrap();
            vec![
                format!("{} {}", names[i], s.name),
                spell(id, names[i]),
                s.formula.into(),
            ]
        })
        .collect();
    let parallel: Vec<Vec<String>> = MAJOR_MODES
        .iter()
        .map(|id| {
            let s = scale(id).unwrap();
            vec![
                format!("C {}", s.name),
                spell(id, c()),
                degrees(&s.color_degrees()),
            ]
        })
        .collect();
    format!(
        "# What is a mode?

Take the C major scale and start it on each of its seven notes. You get seven **modes**. They use exactly the same notes, but each one puts the half steps in a different place relative to its root, so each has its own character.

## Relative view: same notes, new root

{}
This is the quickest way to **find** the notes of a mode: E Phrygian is the 3rd mode, so it uses the notes of the major scale whose 3rd note is E, which is C major.

## Parallel view: same root, new notes

The relative view is handy to find notes, but it hides what you actually **hear**. Keep the root fixed and compare the modes to each other:

{}
Now the differences jump out. C Dorian is C minor with a natural 6 (A). C Lydian is C major with a #4 (F#). Those differences are the **colour notes**, shown in yellow on the fretboard.

## The trap

Playing \"C major from A to A\" over a C chord does **not** give you A Aeolian: you are still in C major, because C is still home. A mode only exists when its root is established: by a bass note, a drone, or a chord vamp. That is why the Fretboard tab has a drone (`d`): practise every mode over its own root.
",
        table(&["Mode", "Notes", "Formula"], &relative),
        table(&["Mode", "Notes", "Colour notes"], &parallel)
    )
}

fn brightness() -> String {
    let rows: Vec<Vec<String>> = BRIGHTNESS
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let s = scale(id).unwrap();
            let change = if i == 0 {
                "-".to_string()
            } else {
                let prev = scale(BRIGHTNESS[i - 1]).unwrap();
                let (a, b) = (prev.degrees(), s.degrees());
                let (x, y) = a.iter().zip(&b).find(|(x, y)| x != y).unwrap();
                format!("{x} -> {y}")
            };
            let parent = theory::parent_major_keys(s, 0)[0];
            vec![
                s.name.into(),
                s.formula.into(),
                change,
                format!("{}", Note::from_root_index(parent as usize)),
            ]
        })
        .collect();
    format!(
        "# The brightness ladder

Sort the seven modes from brightest to darkest and something neat appears: **each step lowers exactly one note** by a half step.

{}
- **Lydian** is the brightest (it even raises the 4).
- **Ionian** (major) and **Mixolydian** are the other major modes (major 3rd).
- **Dorian**, **Aeolian** and **Phrygian** are the minor modes (minor 3rd).
- **Locrian** is so dark that even its 5th is flat: its tonic chord is diminished.

The last column shows the major key each mode borrows its notes from when the root is C: every step darker adds one flat (it moves one step around the circle of fifths).

Try it on the Fretboard tab: set the root to C, turn on the drone (`d`), and step through the modes with `s` in this order. You will hear the light fade step by step.
",
        table(&["Mode", "Formula", "Change", "Parent key (root C)"], &rows)
    )
}

struct ModeText {
    id: &'static str,
    home: &'static str,
    vamp: &'static str,
    tip: &'static str,
    examples: &'static str,
}

static MODE_TEXTS: &[ModeText] = &[
    ModeText { id: "ionian", home: "C", vamp: "C - F - G - C  (I - IV - V - I)", tip: "Be careful with the 4 over the tonic chord: it rubs against the 3. The 7 is a leading tone that wants to rise to the root.", examples: "Most pop, folk and children's songs." },
    ModeText { id: "dorian", home: "D", vamp: "Dm7 - G7  (i - IV)", tip: "Take the minor pentatonic and add the 2 and the **6**. A minor key whose IV chord is major is the Dorian giveaway.", examples: "Often cited: 'Oye Como Va' (Santana), 'So What' (Miles Davis), 'Scarborough Fair'." },
    ModeText { id: "phrygian", home: "E", vamp: "Em - F  (i - bII)", tip: "Lean on the **b2** and fall back onto the root (F -> E). Two power chords a half step apart are pure Phrygian.", examples: "Flamenco, and countless metal riffs built on E - F." },
    ModeText { id: "lydian", home: "F", vamp: "Fmaj7 - G  (I - II)", tip: "The major scale with a **#4**. Let the #4 ring over the major chord: it does not want to resolve, it floats. A major II chord is the Lydian signature.", examples: "Often cited: The Simpsons theme, 'Flying in a Blue Dream' (Joe Satriani), many film scores." },
    ModeText { id: "mixolydian", home: "G", vamp: "G - F - C - G  (I - bVII - IV - I)", tip: "The major pentatonic plus the 4 and the **b7**. A major bVII chord is the Mixolydian signature.", examples: "Often cited: 'Norwegian Wood' (The Beatles), 'Sweet Home Alabama' (Lynyrd Skynyrd), lots of AC/DC." },
    ModeText { id: "aeolian", home: "A", vamp: "Am - F - G  (i - bVI - bVII)", tip: "The minor pentatonic plus the 2 and the **b6**. Next to Dorian only the 6th changes: flip between them over the same drone.", examples: "Often cited: 'All Along the Watchtower' (Am - G - F); most minor-key rock." },
    ModeText { id: "locrian", home: "B", vamp: "Bm7b5 - C  (i° - bII)", tip: "Hard to use as a home because the **b5** makes the tonic chord unstable. Mostly used over m7b5 chords (the ii of a minor ii - V - i) and in metal.", examples: "Rare as a home key; Björk's 'Army of Me' is often cited." },
];

fn mode_lesson(id: &str) -> String {
    let s = scale(id).unwrap();
    let t = MODE_TEXTS.iter().find(|t| t.id == id).unwrap();
    let n = s.major_mode_number().unwrap();
    let home = Note::parse(t.home).unwrap();
    let ordinal = ["1st", "2nd", "3rd", "4th", "5th", "6th", "7th"][n as usize - 1];
    let tonic = s.tonic_chord().unwrap();
    let pos = BRIGHTNESS.iter().position(|b| *b == id).unwrap() + 1;
    let penta = if s.degrees()[2].acc == 0 {
        "major-pentatonic"
    } else {
        "minor-pentatonic"
    };
    let pf = fit(scale(penta).unwrap(), s);
    let penta_line = if pf.fits {
        format!(
            "The {} fits inside {}. Add **{}** to it and you have the full mode.",
            scale(penta).unwrap().name.to_lowercase(),
            s.name,
            degrees(&pf.missing)
        )
    } else {
        format!("Neither pentatonic fits from the root: the {} clashes on **{}**. Think of it as its own shape.", scale(penta).unwrap().name.to_lowercase(), degrees(&pf.clashes))
    };
    format!(
        "# {name}{aka}

> {mood}

- **Formula**: `{formula}`
- **Colour note(s)**: **{color}**
- **Brightness**: {pos} of 7 (1 = brightest)
- **Tonic chord**: {suffix_c} (in C: {chord_c})
- **Mode number**: {ordinal} mode of the major scale

## Notes

- On its natural root: **{home} {name}** = `{home_notes}` (the white keys, starting on {home}).
- On C: **C {name}** = `{c_notes}`.
- To find the notes on any root: the parent major scale is the one whose {ordinal} note is your root. {home} {name} -> {home} is the {ordinal} note of C major.

## How to play it

{tip}

{penta_line}

## Hear it

- Drone on the root, play the scale slowly, and stop on the colour note. That note *is* the mode.
- Two-chord vamp: `{vamp}`.
- {examples}
",
        name = s.name,
        aka = if s.aka.is_empty() { String::new() } else { format!(" ({})", s.aka) },
        mood = s.mood,
        formula = s.formula,
        color = degrees(&s.color_degrees()),
        suffix_c = if chord_suffix(&tonic).is_empty() { "major".to_string() } else { chord_suffix(&tonic).to_string() },
        chord_c = chord_name(id, c()),
        home = home,
        home_notes = spell(id, home),
        c_notes = spell(id, c()),
        ordinal = ordinal,
        tip = t.tip,
        vamp = t.vamp,
        examples = t.examples,
    )
}

fn fit_rows(melody: &str) -> Vec<Vec<String>> {
    let a = scale(melody).unwrap();
    MAJOR_MODES
        .iter()
        .map(|id| {
            let b = scale(id).unwrap();
            let f = fit(a, b);
            let verdict = match (f.fits, f.has_color) {
                (true, true) => "yes, with colour".to_string(),
                (true, false) => "yes, neutral".to_string(),
                (false, _) => format!("no, clashes on {}", degrees(&f.clashes)),
            };
            let others: Vec<String> = theory::fitting_offsets(a, b)
                .into_iter()
                .filter(|&o| o != 0)
                .map(|o| theory::offset_label(b, o))
                .collect();
            let add = if f.fits {
                degrees(&f.missing)
            } else {
                "-".into()
            };
            vec![
                b.name.into(),
                verdict,
                add,
                if others.is_empty() {
                    "-".into()
                } else {
                    others.join(" ")
                },
            ]
        })
        .collect()
}

const FIT_HEAD: [&str; 4] = [
    "Over",
    "Same root?",
    "Notes to add",
    "Also fits starting on",
];

fn pentatonics() -> String {
    let rotations: Vec<Vec<String>> = [
        "major-pentatonic",
        "egyptian",
        "man-gong",
        "yo",
        "minor-pentatonic",
    ]
    .iter()
    .enumerate()
    .map(|(i, id)| {
        let s = scale(id).unwrap();
        let root = scale("major-pentatonic").unwrap().spell(c())[i];
        vec![
            (i + 1).to_string(),
            s.name.into(),
            s.formula.into(),
            format!("{root}: {}", spell(id, root)),
        ]
    })
    .collect();
    format!(
        "# Pentatonics and the modes

A pentatonic scale has **five notes**. The two famous ones have no half steps at all, which is why they sound good almost anywhere:

- **Major pentatonic** `1 2 3 5 6` = the major scale without its 4 and 7.
- **Minor pentatonic** `1 b3 4 5 b7` = the natural minor without its 2 and b6.

The notes they remove are exactly the ones that tell modes apart, so a pentatonic is **modally neutral**: it fits several modes and commits to none.

## Major pentatonic over the seven modes

{}
## Minor pentatonic over the seven modes

{}
> **The pentatonic + colour note method.** Know your pentatonic boxes? Then you already know most modes: pick the pentatonic that fits, and add the missing notes, starting with the colour note. Dorian = minor pentatonic + 2 + 6. Lydian = major pentatonic + #4 + 7.

\"Also fits starting on\" answers the next question. C major pentatonic fits C Lydian, but it has no F#, so it sounds neutral. B minor pentatonic (starting on the 7) also fits C Lydian **and** contains its #4, so it sounds Lydian. Use the Compare tab to explore any combination.

## The pentatonic has modes too

Like the major scale, the major pentatonic can be started on each of its five notes. Here with the notes of C major pentatonic:

{}
Mode 2 has a name that intrigues many guitarists: the **Egyptian** scale. It has its own lesson.
",
        table(&FIT_HEAD, &fit_rows("major-pentatonic")),
        table(&FIT_HEAD, &fit_rows("minor-pentatonic")),
        table(&["Mode", "Name", "Formula", "Notes"], &rotations)
    )
}

fn egyptian() -> String {
    let eg = scale("egyptian").unwrap();
    let keys: Vec<String> = theory::parent_major_keys(eg, 0)
        .iter()
        .map(|&k| Note::from_root_index(k as usize).to_string())
        .collect();
    format!(
        "# The Egyptian scale

> {mood}

- **Formula**: `{formula}`
- **In C**: `{c_notes}`
- **Also known as**: suspended pentatonic, the 2nd mode of the major pentatonic.
- **Same notes as**: Bb major pentatonic and G minor pentatonic (started on C).

## Egyptian vs \"a scale in C\"

C major (`{c_major}`) has 7 notes and a major 3rd (E): it says \"major\" loud and clear. C Egyptian keeps only five notes and has **no 3rd at all**, neither E nor Eb. Without a 3rd, the ear cannot tell major from minor: it sounds open, suspended, \"ancient\". It is the scale of sus chords: Csus2, Csus4, C7sus4.

## Can you play Phrygian, Lydian, Mixolydian... with it?

From the same root:

{fits}
- **Mixolydian, Dorian, Aeolian**: yes. The Egyptian scale sits inside all three. Over a Mixolydian vamp it brings the b7 (the colour note); add the 3 and 6 to complete the mode.
- **Phrygian**: not from the root. Egyptian has a natural **2** where Phrygian has a **b2**. But it fits when you start it on the b3, 4 or b7 of the Phrygian root: over E Phrygian, play D, G or A Egyptian.
- **Lydian**: not from the root: its 4 and b7 both clash with Lydian's #4 and 7.
- **Ionian**: not from the root: b7 against 7. Over a sus4 chord it passes, but it will fight a major 7th chord.

The general rule is in the lesson \"Can I play X over Y?\". In short, C Egyptian lives inside the major keys of **{keys}**, so it works over any mode of those keys.

## Which \"Egyptian\"?

Be careful: the name is used for at least three different things.

1. The **suspended pentatonic** above: the most common meaning in scale references, and the one used here.
2. Guitar books often sell **Phrygian dominant** (`1 b2 3 4 5 b6 b7`) or the **double harmonic** (`1 b2 3 4 5 b6 7`) as \"Egyptian\" or \"Arabic\" scales. That is the snake-charmer sound, very different from the pentatonic: both are in this app, try them on the Fretboard tab.
3. Real Egyptian and Arabic music is built on **maqamat** (Rast, Bayati, Hijaz...), several of which use intervals of about three quarters of a tone that fall **between two frets**. A standard guitar cannot play them exactly; players approximate them with small bends, or use fretless or quarter-tone guitars. Hijaz is the closest to Phrygian dominant.
",
        mood = eg.mood,
        formula = eg.formula,
        c_notes = spell("egyptian", c()),
        c_major = spell("ionian", c()),
        fits = table(&FIT_HEAD, &fit_rows("egyptian")),
        keys = keys.join(", "),
    )
}

fn x_over_y() -> String {
    let rows: Vec<Vec<String>> = MAJOR_MODES
        .iter()
        .map(|id| {
            let b = scale(id).unwrap();
            let pent = scale("minor-pentatonic").unwrap();
            let starts: Vec<String> = theory::fitting_offsets(pent, b)
                .into_iter()
                .map(|o| {
                    let colored = b
                        .color_degrees()
                        .iter()
                        .any(|d| theory::pc_set(pent, o) & 1 << d.semitones().rem_euclid(12) != 0);
                    format!(
                        "{}{}",
                        theory::offset_label(b, o),
                        if colored { "*" } else { "" }
                    )
                })
                .collect();
            let root = Note::from_root_index(0);
            let examples: Vec<String> = theory::fitting_offsets(pent, b)
                .into_iter()
                .map(|o| Note::from_root_index(o as usize).to_string())
                .collect();
            vec![
                format!("{root} {}", b.name),
                starts.join(" "),
                examples.join(" "),
            ]
        })
        .collect();
    format!(
        "# Can I play scale X over mode Y?

This is the question behind \"can I play Phrygian with the Egyptian scale\" or \"with a pentatonic\". Three rules answer it for any pair of scales.

## Rule 1: no clashes

Scale X is **safe** over mode Y (same root) when every note of X also belongs to Y. Then nothing you play will clash with the harmony. If even one note of X is missing from Y, that note will rub against the chords.

## Rule 2: colour

Being safe is not enough to *sound* like Y. X gives the colour of Y only if it contains Y's **colour note** (the 6 of Dorian, the #4 of Lydian, the b2 of Phrygian...). Otherwise it is **neutral**: the backing chords carry the mode and your melody just agrees with them.

## Rule 3: move the starting note

If X does not fit from Y's root, start it somewhere else. Any scale can be moved: what matters is the set of notes, not the name. The Compare tab lists every starting note that works.

## Example: which minor pentatonic over which mode?

The degrees are the starting notes, relative to the mode's root; `*` marks the ones that contain a colour note.

{}
Reading the Lydian row: over C Lydian you can play the minor pentatonic on E, A or B. The one on B (the 7) contains F#, the #4: that one *sounds* Lydian. This is a classic fusion trick.

## And then, chord tones

Scales tell you which notes are safe; they do not tell you which notes sound strong. Land on **chord tones** (1, 3, 5, 7 of the current chord) on the strong beats and use the other notes to move between them. Outside notes are fine too, on purpose and in passing, resolving by a half step.
",
        table(&["Mode", "Minor pentatonic on", "In C"], &rows)
    )
}

fn beyond() -> String {
    let mut out = String::from(
        "# Beyond the major modes

The seven modes come from one scale. Other scales have modes too, and some are so common that they have their own names.

- **Harmonic minor** exists to give minor keys a *major* V chord: in A minor, G# instead of G turns Em into E7, which pulls hard back to Am.
- **Phrygian dominant** is the 5th mode of harmonic minor. Play it over that V7 chord: over E7 in A minor, E Phrygian dominant uses the notes of A harmonic minor.
- **Melodic minor** (jazz minor) is minor with a major upper half. Its modes are the core of jazz improvisation: Lydian dominant over 7#11 chords, altered over V7 chords before they resolve.
- **Ukrainian Dorian** (Dorian #4), the 4th mode of harmonic minor, is the sound of klezmer and Romanian folk; over i–II7 it dances.
- **Bebop scales** add one chromatic passing note to a seven-note scale, so a line of eighth notes starting on a chord tone puts every chord tone on a beat.
- **Blues scales** add one chromatic 'blue note' to a pentatonic.
- **Japanese and gamelan scales** (Hirajoshi, In-sen, Kumoi, Iwato, Pelog) are pentatonics with half steps: they sound instantly 'elsewhere'.
- **Symmetric** scales repeat a pattern (whole tone, or half-whole), so they only have a few different transpositions.

",
    );
    for fam in [
        Family::HarmonicMinor,
        Family::MelodicMinor,
        Family::Bebop,
        Family::Blues,
        Family::Pentatonic,
        Family::Exotic,
        Family::Symmetric,
    ] {
        let rows: Vec<Vec<String>> = SCALES
            .iter()
            .filter(|s| s.family == fam)
            .map(|s| {
                vec![
                    s.name.into(),
                    s.formula.into(),
                    spell(s.id, c()),
                    chord_name(s.id, c()),
                ]
            })
            .collect();
        out += &format!(
            "## {}\n\n{}\n",
            fam.label(),
            table(&["Scale", "Formula", "In C", "Tonic chord"], &rows)
        );
    }
    out
}

fn practice() -> String {
    "# Practice routine

Fifteen minutes a day beats two hours on Sunday. A suggested session:

1. **Ear (3 min).** Exercises tab, ear training. Start with the easy level (Ionian vs Aeolian) and add modes as you get them right.
2. **One string (3 min).** Pick a mode, turn on the drone (`d`), and play it on a single string from the root to the octave. Sing the notes. Stop on the colour note and listen.
3. **Compare neighbours (2 min).** Same drone, alternate two modes that differ by one note: Dorian vs Aeolian (6 vs b6), Ionian vs Mixolydian (7 vs b7), Ionian vs Lydian (4 vs #4), Aeolian vs Phrygian (2 vs b2).
4. **One position (4 min).** On the Fretboard tab, press `p` to show one position at a time. Learn one, then connect it to the next one up the neck.
5. **Think in degrees (1 min).** Press `l` to show degrees instead of note names. Can you find every b3 in the position without looking?
6. **Improvise (2 min).** Play over the vamp from the mode's lesson. Aim for the colour note on strong beats.

Then transpose: the same mode in at least three keys during the week. And use the fretboard hunt exercise to learn where the notes are.
"
    .into()
}

/// All lessons as one Markdown document (docs/THEORY.md).
pub fn markdown() -> String {
    let mut out = String::from("<!-- Generated by `fretmodes lessons --markdown`. Edit src/lessons.rs, not this file. -->\n\n");
    for (i, l) in LESSONS.iter().enumerate() {
        if i > 0 {
            out.push_str("\n---\n\n");
        }
        out.push_str(&(l.body)());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lesson_renders() {
        for l in LESSONS {
            let body = (l.body)();
            assert!(body.starts_with("# "), "{}", l.title);
        }
    }

    #[test]
    fn theory_doc_is_up_to_date() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/THEORY.md");
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            on_disk == markdown(),
            "docs/THEORY.md is stale: run `cargo run -- lessons --markdown > docs/THEORY.md`"
        );
    }
}
