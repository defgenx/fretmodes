//! Fretboard model shared by the CLI printer and the TUI.

use crate::theory::{self, Note, Scale};

pub struct Tuning {
    pub id: &'static str,
    pub name: &'static str,
    /// MIDI note of each open string, lowest string first.
    pub open: &'static [u8],
    pub labels: &'static [&'static str],
}

pub static TUNINGS: &[Tuning] = &[
    Tuning {
        id: "standard",
        name: "Standard (E A D G B E)",
        open: &[40, 45, 50, 55, 59, 64],
        labels: &["E", "A", "D", "G", "B", "e"],
    },
    Tuning {
        id: "drop-d",
        name: "Drop D (D A D G B E)",
        open: &[38, 45, 50, 55, 59, 64],
        labels: &["D", "A", "D", "G", "B", "e"],
    },
    Tuning {
        id: "eb",
        name: "Half step down (Eb)",
        open: &[39, 44, 49, 54, 58, 63],
        labels: &["Eb", "Ab", "Db", "Gb", "Bb", "eb"],
    },
    Tuning {
        id: "dadgad",
        name: "DADGAD",
        open: &[38, 45, 50, 55, 57, 62],
        labels: &["D", "A", "D", "G", "A", "d"],
    },
    Tuning {
        id: "open-g",
        name: "Open G (D G D G B D)",
        open: &[38, 43, 50, 55, 59, 62],
        labels: &["D", "G", "D", "G", "B", "d"],
    },
    Tuning {
        id: "seven",
        name: "7-string (B E A D G B E)",
        open: &[35, 40, 45, 50, 55, 59, 64],
        labels: &["B", "E", "A", "D", "G", "B", "e"],
    },
];

pub fn tuning(id: &str) -> Option<&'static Tuning> {
    TUNINGS.iter().find(|t| t.id == id.to_ascii_lowercase())
}

/// Frets that carry an inlay dot; 12 and 24 get a double dot.
pub fn inlay(fret: u8) -> &'static str {
    match fret {
        12 | 24 => "••",
        3 | 5 | 7 | 9 | 15 | 17 | 19 | 21 => "•",
        _ => "",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Labels {
    Notes,
    Degrees,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Root,
    Color,
    Tone,
    /// Comparison overlay: in both scales / only the first / only the second.
    Common,
    OnlyA,
    OnlyB,
}

pub struct Mark {
    pub kind: Kind,
    pub label: String,
    /// Outside the selected position: still shown, but faded.
    pub dim: bool,
}

pub struct Board {
    pub tuning: &'static Tuning,
    pub frets: u8,
    /// `cells[string][fret]`, lowest string first.
    pub cells: Vec<Vec<Option<Mark>>>,
}

/// Number of positions (fingering boxes) a scale has: one per starting degree.
pub fn position_count(scale: &Scale) -> usize {
    scale.len()
}

/// Frets of one fingering position: 2 notes per string for pentatonics, 3 otherwise.
/// Positions are numbered up the neck: position 1 starts on the lowest scale note of the low string.
pub fn position(
    scale: &Scale,
    root_pc: u8,
    tuning: &Tuning,
    index: usize,
    max_fret: u8,
) -> Vec<(usize, u8)> {
    let per_string = if scale.len() <= 5 { 2 } else { 3 };
    let set = theory::pc_set(scale, root_pc);
    let low = tuning.open[0];
    let start = (low..)
        .filter(|m| set & 1 << (m % 12) != 0)
        .nth(index % scale.len())
        .unwrap();
    let pitches: Vec<u8> = (start..)
        .filter(|m| set & 1 << (m % 12) != 0)
        .take(per_string * tuning.open.len())
        .collect();
    let mut frets: Vec<(usize, i16)> = pitches
        .chunks(per_string)
        .enumerate()
        .flat_map(|(s, ps)| {
            ps.iter()
                .map(move |&p| (s, p as i16 - tuning.open[s] as i16))
        })
        .collect();
    if frets.iter().any(|&(_, f)| f < 0) {
        frets.iter_mut().for_each(|(_, f)| *f += 12);
    }
    frets
        .into_iter()
        .filter(|&(_, f)| f <= max_fret as i16)
        .map(|(s, f)| (s, f as u8))
        .collect()
}

pub fn build(
    scale: &Scale,
    root: Note,
    tuning: &'static Tuning,
    frets: u8,
    labels: Labels,
    pos: Option<usize>,
) -> Board {
    let names = scale.spell(root);
    let degrees = scale.degrees();
    let in_pos = pos.map(|i| position(scale, root.pc(), tuning, i, frets));
    let cells = tuning
        .open
        .iter()
        .enumerate()
        .map(|(s, &open)| {
            (0..=frets)
                .map(|f| {
                    let semis = (open + f + 12 - root.pc()) % 12;
                    let idx = scale.degree_index(semis)?;
                    let kind = if idx == 0 {
                        Kind::Root
                    } else if scale.is_color(idx) {
                        Kind::Color
                    } else {
                        Kind::Tone
                    };
                    let label = match labels {
                        Labels::Notes => names[idx].to_string(),
                        Labels::Degrees => degrees[idx].to_string(),
                    };
                    let dim = in_pos.as_ref().is_some_and(|p| !p.contains(&(s, f)));
                    Some(Mark { kind, label, dim })
                })
                .collect()
        })
        .collect();
    Board {
        tuning,
        frets,
        cells,
    }
}

/// Overlay of two scales on the same root: which notes are shared and which are not.
pub fn compare(
    a: &Scale,
    b: &Scale,
    root: Note,
    tuning: &'static Tuning,
    frets: u8,
    labels: Labels,
) -> Board {
    let cells = tuning
        .open
        .iter()
        .map(|&open| {
            (0..=frets)
                .map(|f| {
                    let semis = (open + f + 12 - root.pc()) % 12;
                    let (ia, ib) = (a.degree_index(semis), b.degree_index(semis));
                    let (kind, sc, idx) = match (ia, ib) {
                        (Some(0), _) => (Kind::Root, a, 0),
                        (Some(i), Some(_)) => (Kind::Common, a, i),
                        (Some(i), None) => (Kind::OnlyA, a, i),
                        (None, Some(i)) => (Kind::OnlyB, b, i),
                        (None, None) => return None,
                    };
                    let label = match labels {
                        Labels::Notes => sc.spell(root)[idx].to_string(),
                        Labels::Degrees => sc.degrees()[idx].to_string(),
                    };
                    Some(Mark {
                        kind,
                        label,
                        dim: false,
                    })
                })
                .collect()
        })
        .collect();
    Board {
        tuning,
        frets,
        cells,
    }
}

/// Plain-text rendering, highest string on top like tablature.
pub fn render_ansi(board: &Board, color: bool) -> String {
    let mut out = String::new();
    let pad = board
        .tuning
        .labels
        .iter()
        .map(|l| l.len())
        .max()
        .unwrap_or(1)
        + 1;
    out.push_str(&" ".repeat(pad));
    for f in 0..=board.frets {
        out.push_str(&format!("{f:^3} "));
    }
    out.push('\n');
    for s in (0..board.cells.len()).rev() {
        out.push_str(&format!("{:<pad$}", board.tuning.labels[s]));
        for (f, cell) in board.cells[s].iter().enumerate() {
            match cell.as_ref().filter(|m| color || !m.dim) {
                None => out.push_str(if f == 0 { "   " } else { "───" }),
                Some(m) => {
                    let text = if !color && m.kind == Kind::Root && m.label.len() < 3 {
                        format!("{}*", m.label)
                    } else {
                        m.label.clone()
                    };
                    let text = format!("{text:^3}");
                    if color {
                        out.push_str(&format!("{}{text}\x1b[0m", ansi(m)));
                    } else {
                        out.push_str(&text);
                    }
                }
            }
            out.push(if f == 0 { '║' } else { '│' });
        }
        out.push('\n');
    }
    out.push_str(&" ".repeat(pad));
    for f in 0..=board.frets {
        out.push_str(&format!("{:^3} ", inlay(f)));
    }
    out.push('\n');
    out
}

fn ansi(m: &Mark) -> &'static str {
    match (m.kind, m.dim) {
        (_, true) => "\x1b[2;37m",
        (Kind::Root, _) => "\x1b[1;97;41m",
        (Kind::Color, _) => "\x1b[1;30;43m",
        (Kind::Tone, _) => "\x1b[1;36m",
        (Kind::Common, _) => "\x1b[1;32m",
        (Kind::OnlyA, _) => "\x1b[1;30;45m",
        (Kind::OnlyB, _) => "\x1b[1;30;44m",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theory::scale;

    #[test]
    fn every_note_of_the_scale_appears_in_every_octave_of_each_string() {
        let board = build(
            scale("dorian").unwrap(),
            Note::parse("D").unwrap(),
            &TUNINGS[0],
            24,
            Labels::Notes,
            None,
        );
        for string in &board.cells {
            assert_eq!(string[..12].iter().filter(|c| c.is_some()).count(), 7);
        }
    }

    #[test]
    fn positions_cover_one_note_per_slot_and_stay_on_the_neck() {
        for id in [
            "ionian",
            "minor-pentatonic",
            "egyptian",
            "phrygian-dominant",
            "half-whole",
        ] {
            let s = scale(id).unwrap();
            let per = if s.len() <= 5 { 2 } else { 3 };
            for tuning in TUNINGS {
                for i in 0..position_count(s) {
                    let pos = position(s, 9, tuning, i, 24);
                    assert_eq!(
                        pos.len(),
                        per * tuning.open.len(),
                        "{id} pos {i} on {}",
                        tuning.id
                    );
                    let set = theory::pc_set(s, 9);
                    assert!(pos
                        .iter()
                        .all(|&(st, f)| set & 1 << ((tuning.open[st] + f) % 12) != 0));
                }
            }
        }
    }

    #[test]
    fn positions_walk_up_the_neck_and_the_root_box_is_at_fret_5() {
        let s = scale("minor-pentatonic").unwrap();
        assert_eq!(position(s, 9, &TUNINGS[0], 0, 24)[0], (0, 0));
        let pos = position(s, 9, &TUNINGS[0], 2, 24);
        assert_eq!(&pos[..2], &[(0, 5), (0, 8)]);
        assert_eq!(&pos[10..], &[(5, 5), (5, 8)]);
    }
}
