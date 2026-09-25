//! Note sequences behind the "play" actions, shared by the TUI and the GUI.

use crate::audio::{self, NoteEvent};
use crate::fretboard::{self, Tuning};
use crate::theory::{Note, Scale};

/// Eighth notes at the given tempo.
pub fn step_ms(bpm: u32) -> u32 {
    60_000 / bpm / 2
}

/// The drone sits in the second octave, below everything the guitar plays.
pub fn drone_midi(root: Note) -> u8 {
    36 + root.pc()
}

/// The root on the lowest string, raised an octave if it would sound muddy (below A2).
fn base(root: Note, tuning: &Tuning) -> u8 {
    let low = tuning.open[0];
    let b = (low..).find(|m| m % 12 == root.pc()).unwrap();
    if b < 45 {
        b + 12
    } else {
        b
    }
}

fn up_and_down(mut up: Vec<u8>) -> Vec<u8> {
    let down: Vec<u8> = up.iter().rev().skip(1).copied().collect();
    up.extend(down);
    up
}

/// One octave up from the root and back down.
pub fn scale_run(scale: &Scale, root: Note, tuning: &Tuning) -> Vec<u8> {
    let b = base(root, tuning);
    let mut up: Vec<u8> = scale.semitones().iter().map(|s| b + s).collect();
    up.push(b + 12);
    up_and_down(up)
}

/// Every note of one fingering position, low to high and back.
pub fn position_run(scale: &Scale, root: Note, tuning: &Tuning, pos: usize, frets: u8) -> Vec<u8> {
    let mut m: Vec<u8> = fretboard::position(scale, root.pc(), tuning, pos, frets)
        .iter()
        .map(|&(s, f)| tuning.open[s] + f)
        .collect();
    m.sort();
    up_and_down(m)
}

/// Tonic seventh chord (or a power chord for scales that are not 7 notes) plus the octave.
pub fn chord(scale: &Scale, root: Note, tuning: &Tuning) -> Vec<u8> {
    let b = base(root, tuning);
    let tones = scale.tonic_chord().unwrap_or_else(|| vec![0, 7]);
    let mut m: Vec<u8> = tones.iter().map(|t| b + t).collect();
    m.push(b + 12);
    m
}

fn delayed(events: Vec<NoteEvent>, ms: u32) -> impl Iterator<Item = NoteEvent> {
    events.into_iter().map(move |mut e| {
        e.at_ms += ms;
        e
    })
}

/// The chord, then the scale up and down: what an ear-training question plays.
pub fn ear_phrase(scale: &Scale, root: Note, tuning: &Tuning, bpm: u32) -> Vec<NoteEvent> {
    let mut ev = audio::strum(&chord(scale, root, tuning), 0);
    ev.extend(delayed(
        audio::sequence(&scale_run(scale, root, tuning), step_ms(bpm)),
        1200,
    ));
    ev
}

/// Scale `a`, a short pause, then scale `b`, on the same root.
pub fn compare_phrase(
    a: &Scale,
    b: &Scale,
    root: Note,
    tuning: &Tuning,
    bpm: u32,
) -> Vec<NoteEvent> {
    let step = step_ms(bpm);
    let first = scale_run(a, root, tuning);
    let offset = (first.len() as u32 + 2) * step;
    let mut ev = audio::sequence(&first, step);
    ev.extend(delayed(
        audio::sequence(&scale_run(b, root, tuning), step),
        offset,
    ));
    ev
}

pub fn single(midi: u8) -> Vec<NoteEvent> {
    vec![NoteEvent {
        midi,
        at_ms: 0,
        velocity: 0.9,
    }]
}
