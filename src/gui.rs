//! Graphical app (egui): the same four tabs as the TUI, with a drawn fretboard.

use eframe::egui::{
    self, text::LayoutJob, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense,
    Stroke, TextFormat, Vec2,
};

use crate::audio::{self, Audio, Cmd};
use crate::fretboard::{self, Board, Kind, Labels, TUNINGS};
use crate::jam::{self, Mix, Vamp, GROOVES};
use crate::lessons::LESSONS;
use crate::licks::{self, PNote};
use crate::listen::{Heard, Mic};
use crate::player;
use crate::quiz::{self, Level, Question, Rng};
use crate::record;
use crate::theory::{self, chord_suffix, fit, Note, Scale, ROOTS, SCALES};

const ROOT: Color32 = Color32::from_rgb(229, 72, 77);
const COLOUR: Color32 = Color32::from_rgb(245, 165, 36);
const TONE: Color32 = Color32::from_rgb(61, 183, 196);
const COMMON: Color32 = Color32::from_rgb(70, 167, 88);
const ONLY_A: Color32 = Color32::from_rgb(214, 64, 159);
const ONLY_B: Color32 = Color32::from_rgb(62, 99, 221);
/// Notes the player plays into the microphone.
const YOU: Color32 = Color32::from_rgb(140, 230, 255);
const LICK: Color32 = Color32::from_rgb(196, 140, 255);
const WOOD: Color32 = Color32::from_rgb(58, 40, 30);
const WOOD_EDGE: Color32 = Color32::from_rgb(38, 26, 20);
const FRET: Color32 = Color32::from_rgb(190, 190, 198);
const BONE: Color32 = Color32::from_rgb(236, 228, 210);
const INLAY: Color32 = Color32::from_rgb(214, 204, 186);

fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Root => ROOT,
        Kind::Color => COLOUR,
        Kind::Tone => TONE,
        Kind::Common => COMMON,
        Kind::OnlyA => ONLY_A,
        Kind::OnlyB => ONLY_B,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Learn,
    Fretboard,
    Compare,
    Exercises,
    Jam,
}

/// What the running jam was built from; a change means the band gets a new pattern.
#[derive(Clone, Copy, PartialEq)]
struct JamKey {
    root: usize,
    scale: usize,
    journey: bool,
    groove: Option<usize>,
    bpm: u32,
    mix: [bool; 3],
}

/// What the player has played since listening started.
#[derive(Default)]
struct Tally {
    notes: u32,
    in_scale: u32,
    chord: u32,
    colour: u32,
}

struct Flash {
    cell: (usize, u8),
    at: f64,
}

/// Call and response: the app plays a phrase, then listens to it played back.
enum Call {
    Idle,
    /// The phrase is sounding; listening starts at `listen_at`.
    Calling {
        listen_at: f64,
    },
    Listening {
        until: f64,
    },
    Done {
        hits: Vec<bool>,
    },
}

struct Recording {
    label: String,
    started: f64,
}

struct App {
    tab: Tab,
    audio: Option<Audio>,
    root: usize,
    scale: usize,
    tuning: usize,
    labels: Labels,
    frets: u8,
    bpm: u32,
    drone: bool,
    position: Option<usize>,
    flash: Option<Flash>,
    hover: Option<(usize, u8)>,
    lessons: Vec<String>,
    lesson: usize,
    cmp_a: usize,
    cmp_b: usize,
    kind: usize,
    level: Level,
    question: Question,
    picked: Option<usize>,
    hunt_pick: Option<(usize, u8)>,
    answered: Option<bool>,
    score: (u32, u32),
    streak: u32,
    rng: Rng,
    jam_on: bool,
    jam_bpm: u32,
    /// Feel chosen by hand; `None` follows the scale.
    jam_groove: Option<usize>,
    jam_mix: [bool; 3],
    jam_sent: Option<JamKey>,
    /// Groove the tempo was last reset for.
    jam_tempo_for: &'static str,
    mic: Option<Mic>,
    /// Listening was asked for but no input device could be opened.
    mic_missing: bool,
    heard: Option<Heard>,
    /// Recent notes and when they started, for the fading trail on the neck.
    trail: Vec<(u8, f64)>,
    tally: Tally,
    jam_journey: bool,
    jam_words: String,
    /// What the last description was understood as.
    jam_words_reply: String,
    /// Seconds each pitch class was heard, fading over about 20 s: what scale is this?
    detect: [f32; 12],
    last_frame: f64,
    recording: Option<Recording>,
    rec_msg: String,
    /// Chosen lick of the current scale; one past the last is a random phrase.
    lick: usize,
    random: Vec<PNote>,
    call: Call,
    call_played: Vec<u8>,
    call_level: u32,
    call_score: (u32, u32),
    #[cfg(debug_assertions)]
    frames: u32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        style(&cc.egui_ctx);
        if cfg!(debug_assertions) && std::env::var("FRETMODES_THEME").as_deref() == Ok("light") {
            cc.egui_ctx.set_theme(egui::Theme::Light);
        }
        let mut rng = Rng::seeded();
        let question = quiz::generate(quiz::Kind::Ear, Level::Easy, &TUNINGS[0], &mut rng);
        // Debug builds only: open on a given tab (used to take screenshots of each tab).
        let tab = match std::env::var("FRETMODES_TAB")
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .as_deref()
        {
            Some("learn") => Tab::Learn,
            Some("compare") => Tab::Compare,
            Some("exercises") => Tab::Exercises,
            Some("jam") => Tab::Jam,
            _ => Tab::Fretboard,
        };
        let position = std::env::var("FRETMODES_POS")
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .and_then(|p| p.parse().ok());
        let mut app = App {
            tab,
            audio: Audio::new(),
            root: 2,
            scale: theory::scale_index("dorian"),
            tuning: 0,
            labels: Labels::Notes,
            frets: 24,
            bpm: 110,
            drone: false,
            position,
            flash: None,
            hover: None,
            lessons: LESSONS.iter().map(|l| (l.body)()).collect(),
            lesson: 0,
            cmp_a: theory::scale_index("egyptian"),
            cmp_b: theory::scale_index("phrygian"),
            kind: 0,
            level: Level::Easy,
            question,
            picked: None,
            hunt_pick: None,
            answered: None,
            score: (0, 0),
            streak: 0,
            rng,
            jam_on: false,
            jam_bpm: 96,
            jam_groove: None,
            jam_mix: [true; 3],
            jam_sent: None,
            jam_tempo_for: "",
            mic: None,
            mic_missing: false,
            heard: None,
            trail: Vec::new(),
            tally: Tally::default(),
            jam_journey: false,
            jam_words: String::new(),
            jam_words_reply: String::new(),
            detect: [0.0; 12],
            last_frame: 0.0,
            recording: None,
            rec_msg: String::new(),
            lick: 0,
            random: Vec::new(),
            call: Call::Idle,
            call_played: Vec::new(),
            call_level: 0,
            call_score: (0, 0),
            #[cfg(debug_assertions)]
            frames: 0,
        };
        // Debug builds only: start with the band playing (for screenshots of the Jam tab),
        // on the mode journey, or from a description.
        if cfg!(debug_assertions) {
            app.jam_journey = std::env::var_os("FRETMODES_JOURNEY").is_some();
            if let Ok(words) = std::env::var("FRETMODES_WORDS") {
                app.jam_words = words;
                app.apply_words();
            }
            if std::env::var_os("FRETMODES_JAM").is_some() {
                app.set_jam(true);
            }
        }
        app
    }

    fn root_note(&self) -> Note {
        Note::from_root_index(self.root)
    }

    fn tuning(&self) -> &'static fretboard::Tuning {
        &TUNINGS[self.tuning]
    }

    fn send(&self, cmd: Cmd) {
        if let Some(a) = &self.audio {
            a.send(cmd);
        }
    }

    fn refresh_drone(&self) {
        if self.drone {
            self.send(Cmd::Drone(Some(player::drone_midi(self.root_note()))));
        }
    }

    fn set_drone(&mut self, on: bool) {
        self.drone = on;
        if on {
            self.refresh_drone();
        } else {
            self.send(Cmd::Drone(None));
        }
    }

    fn play_notes(&self, midis: &[u8]) {
        self.send(Cmd::Stop);
        self.refresh_drone();
        self.send(Cmd::Notes(audio::sequence(
            midis,
            player::step_ms(self.bpm),
        )));
    }

    fn play_scale(&self, scale: &Scale) {
        let midis = match self.position {
            Some(p) => player::position_run(scale, self.root_note(), self.tuning(), p, self.frets),
            None => player::scale_run(scale, self.root_note(), self.tuning()),
        };
        self.play_notes(&midis);
    }

    fn play_chord(&self, scale: &Scale) {
        let m = player::chord(scale, self.root_note(), self.tuning());
        self.send(Cmd::Notes(audio::strum(&m, 0)));
    }

    fn pluck(&mut self, cell: (usize, u8), now: f64) {
        self.send(Cmd::Notes(player::single(
            self.tuning().open[cell.0] + cell.1,
        )));
        self.flash = Some(Flash { cell, at: now });
    }

    fn new_question(&mut self) {
        let kind = quiz::Kind::ALL[self.kind];
        self.question = quiz::generate(kind, self.level, self.tuning(), &mut self.rng);
        self.picked = None;
        self.hunt_pick = None;
        self.answered = None;
        self.play_question();
    }

    fn play_question(&self) {
        let q = &self.question;
        if q.kind == quiz::Kind::Ear {
            self.send(Cmd::Stop);
            self.send(Cmd::Drone(Some(player::drone_midi(q.root))));
            self.send(Cmd::Notes(player::ear_phrase(
                &SCALES[q.scale],
                q.root,
                self.tuning(),
                self.bpm,
            )));
        }
    }

    fn answer(&mut self, correct: bool, picked: Option<usize>) {
        self.picked = picked;
        self.answered = Some(correct);
        self.score.1 += 1;
        if correct {
            self.score.0 += 1;
            self.streak += 1;
        } else {
            self.streak = 0;
        }
        if self.question.kind == quiz::Kind::Ear && !self.drone {
            self.send(Cmd::Drone(None));
        }
    }

    fn vamp(&self) -> Vamp {
        let mut v = if self.jam_journey {
            jam::journey()
        } else {
            jam::vamp(&SCALES[self.scale])
        };
        if let Some(g) = self.jam_groove {
            v.groove = &GROOVES[g];
        }
        v
    }

    fn jam_key(&self) -> JamKey {
        JamKey {
            root: self.root,
            scale: self.scale,
            journey: self.jam_journey,
            groove: self.jam_groove,
            bpm: self.jam_bpm,
            mix: self.jam_mix,
        }
    }

    /// Keeps the band in step with the controls: called every frame, sends only on change.
    fn sync_jam(&mut self) {
        let groove = self.vamp().groove;
        if self.jam_tempo_for != groove.id {
            self.jam_tempo_for = groove.id;
            self.jam_bpm = groove.bpm;
        }
        let key = self.jam_key();
        if !self.jam_on || self.jam_sent == Some(key) {
            return;
        }
        let [drums, bass, guitar] = self.jam_mix;
        let mix = Mix {
            drums,
            bass,
            guitar,
        };
        let pattern = jam::pattern(&self.vamp(), self.root_note(), self.jam_bpm, mix);
        self.send(Cmd::Jam(Some(pattern)));
        self.jam_sent = Some(key);
    }

    fn set_jam(&mut self, on: bool) {
        self.jam_on = on;
        if !on {
            self.send(Cmd::Jam(None));
            self.jam_sent = None;
        }
        self.sync_jam();
    }

    /// The chord being played (or the first one when the band is stopped) and the beat pulse.
    fn jam_place(&self, v: &Vamp) -> (jam::Place, bool) {
        match self.audio.as_ref().and_then(|a| a.jam_step()) {
            Some(step) if self.jam_on => (v.locate(step), true),
            _ => (v.locate(0), false),
        }
    }

    fn set_listen(&mut self, on: bool) {
        self.mic = if on { Mic::new() } else { None };
        self.mic_missing = on && self.mic.is_none();
        self.heard = None;
        self.trail.clear();
        self.tally = Tally::default();
    }

    /// Where a note stands against the scale and, while the band plays, the chord.
    fn judge(&self, midi: u8) -> (String, Color32) {
        let v = self.vamp();
        let s = self.jam_scale(&v);
        let root = self.root_note().pc();
        let semis = (midi % 12 + 12 - root) % 12;
        let degree = theory::offset_label(s, semis);
        let chord = self
            .jam_on
            .then(|| v.chords[self.jam_place(&v).0.chord].clone());
        match s.degree_index(semis) {
            _ if chord
                .as_ref()
                .is_some_and(|c| c.pc_mask(root) & 1 << (midi % 12) != 0) =>
            {
                (
                    format!(
                        "{degree}: a tone of {}, landed!",
                        chord.unwrap().name(self.root_note())
                    ),
                    COMMON,
                )
            }
            Some(i) if s.is_color(i) => (format!("{degree}: the colour note"), COLOUR),
            Some(_) => (format!("{degree}: in the scale"), TONE),
            None => (format!("{degree}: outside {}", s.name), ROOT),
        }
    }

    /// Read the input once a frame; count each new note once.
    fn update_listen(&mut self, now: f64) {
        let dt = ((now - self.last_frame) as f32).clamp(0.0, 0.25);
        self.last_frame = now;
        self.update_call(now);
        let Some(mic) = &self.mic else { return };
        let h = mic.heard();
        let fade = (-dt / 20.0).exp();
        self.detect.iter_mut().for_each(|w| *w *= fade);
        if let Some(n) = h {
            self.detect[n.midi as usize % 12] += dt;
        }
        if let Some(n) = h.filter(|n| self.heard.map(|o| o.midi) != Some(n.midi)) {
            if matches!(self.call, Call::Listening { .. }) {
                self.call_played.push(n.midi);
            }
            let (_, color) = self.judge(n.midi);
            self.tally.notes += 1;
            self.tally.in_scale += (color != ROOT) as u32;
            self.tally.chord += (color == COMMON) as u32;
            self.tally.colour += (color == COLOUR) as u32;
            self.trail.push((n.midi, now));
        }
        self.trail.retain(|&(_, t)| now - t < 2.5);
        self.heard = h;
    }

    /// Rings to draw on the neck for what the player played: the current note and a fading trail.
    fn heard_rings(&self, now: f64) -> Vec<(u8, f32)> {
        let mut rings: Vec<(u8, f32)> = self
            .trail
            .iter()
            .map(|&(m, t)| (m, (1.0 - (now - t) as f32 / 2.5).max(0.0) * 0.6))
            .collect();
        if let Some(h) = self.heard {
            rings.push((h.midi, 1.0));
        }
        rings
    }

    fn chord_highlight(&self, v: &Vamp) -> Option<Highlight> {
        let (place, live) = self.jam_place(v);
        Some(Highlight {
            mask: v.chords[place.chord].pc_mask(self.root_note().pc()),
            pulse: if live {
                (1.0 - place.beat_frac).powi(2)
            } else {
                0.0
            },
        })
    }
}

impl App {
    /// The scale to play now: the journey's current mode, or the chosen scale.
    fn jam_scale(&self, v: &Vamp) -> &'static Scale {
        let chord = &v.chords[self.jam_place(v).0.chord];
        chord
            .scale
            .and_then(theory::scale)
            .unwrap_or(&SCALES[self.scale])
    }

    /// The lick or phrase chosen for the scale of the moment, with its name.
    fn phrase(&mut self, s: &'static Scale) -> (String, Vec<PNote>) {
        let mut all = licks::licks(s);
        if self.lick > all.len() {
            self.lick = 0;
        }
        if self.lick == all.len() {
            if self.random.is_empty() {
                self.random = licks::random_phrase(s, self.call_level, &mut self.rng);
            }
            return (
                format!("Random phrase, level {}", self.call_level + 1),
                self.random.clone(),
            );
        }
        all.swap_remove(self.lick)
    }

    /// Milliseconds to the next downbeat while the band plays, so phrases start on the one.
    fn ms_to_bar(&self) -> u32 {
        let (Some(step), true) = (self.audio.as_ref().and_then(|a| a.jam_step()), self.jam_on)
        else {
            return 0;
        };
        let g = self.vamp().groove;
        let spb = g.steps_per_bar() as u32;
        let step_ms = 60_000.0 / (self.jam_bpm * g.steps_per_beat) as f32;
        ((spb - step % spb) as f32 * step_ms) as u32
    }

    fn play_phrase(&self, phrase: &[PNote]) -> u32 {
        let delay = self.ms_to_bar();
        let bpm = if self.jam_on { self.jam_bpm } else { self.bpm };
        self.send(Cmd::Notes(licks::events(
            self.root_note(),
            phrase,
            bpm,
            delay,
        )));
        delay + licks::eighths(phrase) * 30_000 / bpm
    }

    /// Play the phrase, then listen for it.
    fn start_call(&mut self, now: f64, phrase: &[PNote]) {
        if self.mic.is_none() {
            self.set_listen(true);
        }
        let ms = self.play_phrase(phrase);
        self.call_played.clear();
        // A little after the last note, so its ring from the speakers is not taken for the player.
        self.call = Call::Calling {
            listen_at: now + ms as f64 / 1000.0 + 0.25,
        };
    }

    fn update_call(&mut self, now: f64) {
        match self.call {
            Call::Calling { listen_at } if now >= listen_at => {
                let bpm = if self.jam_on { self.jam_bpm } else { self.bpm };
                let s = self.jam_scale(&self.vamp());
                let (_, p) = self.phrase(s);
                let secs = licks::eighths(&p) as f64 * 30.0 / bpm as f64;
                self.call = Call::Listening {
                    until: now + secs * 1.6 + 2.0,
                };
                self.call_played.clear();
            }
            Call::Listening { until } => {
                let s = self.jam_scale(&self.vamp());
                let (_, p) = self.phrase(s);
                let enough = self.call_played.len() >= p.len() && self.heard.is_none();
                if now >= until || enough {
                    let expected = licks::midis(self.root_note(), &p);
                    let hits = licks::compare(&expected, &self.call_played);
                    let all = hits.iter().all(|&h| h);
                    self.call_score.1 += 1;
                    if all {
                        self.call_score.0 += 1;
                        if self.lick == licks::licks(s).len() {
                            self.call_level = (self.call_level + 1).min(5);
                        }
                    }
                    self.call = Call::Done { hits };
                }
            }
            _ => {}
        }
    }

    fn start_recording(&mut self, now: f64) {
        let Some(a) = &self.audio else { return };
        a.record();
        if let Some(m) = &self.mic {
            m.record();
        }
        let label = if self.jam_journey {
            format!("{}-journey", self.root_note())
        } else {
            format!("{}-{}", self.root_note(), SCALES[self.scale].id)
        };
        self.recording = Some(Recording {
            label,
            started: now,
        });
        self.rec_msg.clear();
    }

    fn stop_recording(&mut self) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        let Some((band, sr, out_latency)) = self.audio.as_ref().and_then(|a| a.stop_recording())
        else {
            return;
        };
        let mixed = match self.mic.as_ref().and_then(|m| m.stop_recording()) {
            Some((guitar, gsr, in_latency)) => {
                record::mix(&band, sr, &guitar, gsr, out_latency + in_latency)
            }
            None => record::mix(&band, sr, &[], sr, 0.0),
        };
        let path = record::path(&rec.label);
        self.rec_msg = match std::fs::write(&path, record::wav(&mixed, sr)) {
            Ok(()) => format!(
                "Saved {:.0} s to {}",
                mixed.len() as f32 / sr as f32,
                path.display()
            ),
            Err(e) => format!("Could not save {}: {e}", path.display()),
        };
    }

    /// Set up the band from a description.
    fn apply_words(&mut self) {
        let Some(r) = jam::from_words(&self.jam_words) else {
            self.jam_words_reply =
                "No idea yet: try words like sad, spanish, jazz, dreamy, klezmer, japanese, funky, slow…"
                    .into();
            return;
        };
        self.jam_journey = false;
        self.scale = theory::scale_index(r.scale.id);
        if let Some(n) = r.root {
            self.root = n.pc() as usize;
        }
        self.jam_groove = r
            .groove
            .and_then(|g| GROOVES.iter().position(|x| x.id == g.id));
        let groove = self.vamp().groove;
        self.jam_tempo_for = groove.id;
        self.jam_bpm = ((groove.bpm as f32 * r.tempo).round() as u32).clamp(50, 200);
        self.jam_words_reply = r.reasons.join(" · ");
        self.set_jam(true);
    }
}

fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::proportional(15.0));
        s.text_styles.insert(Button, FontId::proportional(15.0));
        s.text_styles.insert(Heading, FontId::proportional(24.0));
        s.text_styles.insert(Small, FontId::proportional(12.0));
        s.text_styles.insert(Monospace, FontId::monospace(14.0));
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        s.visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        s.visuals.widgets.active.corner_radius = CornerRadius::same(6);
        s.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
        s.visuals.selection.bg_fill = Color32::from_rgb(91, 91, 214);
        s.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    });
}

/// A rounded panel. Content is always laid out top to bottom, even inside a horizontal row.
fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(10)
        .inner_margin(12)
        .stroke(Stroke::new(
            1.0,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .show(ui, |ui| ui.vertical(add).inner)
        .inner
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().weak());
}

// ---------------------------------------------------------------------------
// Fretboard drawing

struct Geometry {
    nut: f32,
    right: f32,
    open_w: f32,
    top: f32,
    gap: f32,
    strings: usize,
    frets: u8,
}

impl Geometry {
    /// Halfway between real (logarithmic) and even fret spacing: realistic but readable up to fret 24.
    fn fret_x(&self, n: u8) -> f32 {
        let total = self.frets as f32;
        let real = (1.0 - 2f32.powf(-(n as f32) / 12.0)) / (1.0 - 2f32.powf(-total / 12.0));
        let even = n as f32 / total;
        self.nut + (self.right - self.nut) * (0.55 * real + 0.45 * even)
    }

    fn cell_x(&self, fret: u8) -> f32 {
        if fret == 0 {
            self.nut - self.open_w / 2.0
        } else {
            (self.fret_x(fret - 1) + self.fret_x(fret)) / 2.0
        }
    }

    /// Highest string on top, as seen when looking down at the guitar.
    fn string_y(&self, s: usize) -> f32 {
        self.top + (self.strings - 1 - s) as f32 * self.gap
    }

    fn cell_at(&self, p: Pos2) -> Option<(usize, u8)> {
        let row = ((p.y - self.top) / self.gap).round();
        if row < 0.0
            || row >= self.strings as f32
            || (p.y - self.string_y(self.strings - 1 - row as usize)).abs() > self.gap * 0.6
        {
            return None;
        }
        let s = self.strings - 1 - row as usize;
        if p.x < self.nut - self.open_w || p.x > self.right {
            return None;
        }
        if p.x < self.nut {
            return Some((s, 0));
        }
        (1..=self.frets)
            .find(|&f| p.x <= self.fret_x(f))
            .map(|f| (s, f))
    }
}

#[derive(Default)]
struct BoardOpts {
    /// Ring drawn around a cell (e.g. the last answer in the hunt).
    mark: Option<(usize, u8)>,
    /// Chord tones to bring forward; the other notes shrink back.
    chord: Option<Highlight>,
    /// Notes the player played (MIDI) and how strongly to ring them (0..1).
    heard: Vec<(u8, f32)>,
    /// A lick's fingering, (string, fret), numbered in playing order.
    path: Vec<(usize, u8)>,
}

#[derive(Clone, Copy)]
struct Highlight {
    /// Pitch classes of the chord.
    mask: u16,
    /// 1 on the beat, fading to 0 before the next one.
    pulse: f32,
}

/// Draw a fretboard; returns the cell clicked this frame.
fn fretboard_ui(
    ui: &mut egui::Ui,
    board: &Board,
    app: &mut App,
    opts: BoardOpts,
) -> Option<(usize, u8)> {
    let strings = board.cells.len();
    let gap = (ui.ctx().content_rect().height() * 0.042).clamp(28.0, 44.0);
    let width = ui.available_width().max(640.0);
    let height = gap * (strings - 1) as f32 + 64.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter_at(rect);
    let label_w = 26.0;
    let g = Geometry {
        nut: rect.left() + label_w + 40.0,
        right: rect.right() - 8.0,
        open_w: 40.0,
        top: rect.top() + 18.0,
        gap,
        strings,
        frets: board.frets,
    };
    let bottom = g.string_y(0);
    let dark = ui.visuals().dark_mode;
    let text = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();

    // Neck, inlays, frets, nut.
    let neck = Rect::from_min_max(
        Pos2::new(g.nut, g.top - 13.0),
        Pos2::new(g.right, bottom + 13.0),
    );
    painter.rect_filled(neck, 4, WOOD);
    painter.hline(neck.x_range(), neck.bottom(), Stroke::new(3.0, WOOD_EDGE));
    let mid = (g.top + bottom) / 2.0;
    for f in 1..=board.frets {
        let x = g.cell_x(f);
        match fretboard::inlay(f) {
            "•" => {
                painter.circle_filled(Pos2::new(x, mid), 5.5, INLAY);
            }
            "••" => {
                painter.circle_filled(Pos2::new(x, mid - g.gap * 1.5), 5.5, INLAY);
                painter.circle_filled(Pos2::new(x, mid + g.gap * 1.5), 5.5, INLAY);
            }
            _ => {}
        }
        painter.vline(g.fret_x(f), neck.y_range(), Stroke::new(2.2, FRET));
    }
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(g.nut - 5.0, neck.top()),
            Pos2::new(g.nut + 1.0, neck.bottom()),
        ),
        1,
        BONE,
    );

    // Strings: heavier and bronze on the bass side.
    for s in 0..strings {
        let y = g.string_y(s);
        let t = s as f32 / (strings - 1).max(1) as f32;
        let thick = 2.8 - 1.8 * t;
        let color = if s < strings / 2 {
            Color32::from_rgb(205, 175, 125)
        } else {
            Color32::from_rgb(215, 215, 222)
        };
        painter.hline(g.nut - g.open_w..=g.right, y, Stroke::new(thick, color));
        painter.text(
            Pos2::new(rect.left() + 4.0, y),
            Align2::LEFT_CENTER,
            board.tuning.labels[s],
            FontId::proportional(14.0),
            text,
        );
    }

    // Fret numbers.
    for f in 0..=board.frets {
        let strong = !fretboard::inlay(f).is_empty() || f == 0;
        let color = if strong { text } else { weak };
        painter.text(
            Pos2::new(g.cell_x(f), neck.bottom() + 14.0),
            Align2::CENTER_CENTER,
            f.to_string(),
            FontId::proportional(12.0),
            color,
        );
    }

    // Notes.
    let now = ui.input(|i| i.time);
    let min_cell = g.fret_x(board.frets) - g.fret_x(board.frets - 1);
    let r = (min_cell * 0.42).clamp(8.0, 12.5);
    for (s, row) in board.cells.iter().enumerate() {
        for (f, cell) in row.iter().enumerate() {
            let Some(m) = cell else { continue };
            let c = Pos2::new(g.cell_x(f as u8), g.string_y(s));
            let base = kind_color(m.kind);
            if m.dim {
                // Outside the selected position: a small unlabelled ghost, so the position stands out.
                painter.circle_filled(c, r * 0.5, base.gamma_multiply(0.55));
                continue;
            }
            let pc = (board.tuning.open[s] + f as u8) % 12;
            let (r, base, glow) = match opts.chord {
                // Colour notes stay large: they are what the player should still reach for.
                Some(h) if h.mask & 1 << pc == 0 && m.kind == Kind::Color => {
                    (r * 0.9, base.gamma_multiply(0.7), None)
                }
                Some(h) if h.mask & 1 << pc == 0 => (r * 0.8, base.gamma_multiply(0.45), None),
                Some(h) => (r, base, Some(h.pulse)),
                None => (r, base, None),
            };
            if let Some(p) = glow {
                painter.circle_filled(c, r + 2.0 + 5.0 * p, base.gamma_multiply(0.18 + 0.3 * p));
                painter.circle_stroke(
                    c,
                    r + 2.5,
                    Stroke::new(2.0, Color32::WHITE.gamma_multiply(0.35 + 0.65 * p)),
                );
            }
            let dark_text = matches!(m.kind, Kind::Color | Kind::Tone | Kind::Common);
            let label = if dark_text {
                Color32::from_rgb(20, 20, 24)
            } else {
                Color32::WHITE
            };
            painter.circle_filled(c, r, base);
            painter.circle_stroke(
                c,
                r,
                Stroke::new(1.2, Color32::from_black_alpha(if dark { 140 } else { 90 })),
            );
            let size = if m.label.len() >= 3 {
                r * 0.85
            } else {
                r * 1.05
            };
            painter.text(
                c,
                Align2::CENTER_CENTER,
                &m.label,
                FontId::proportional(size),
                label,
            );
        }
    }

    // A lick: small numbered badges above each note, in order.
    let mut seen: Vec<((usize, u8), u32)> = Vec::new();
    for (i, &cell) in opts.path.iter().enumerate() {
        let n = seen.iter().filter(|(c, _)| *c == cell).count() as f32;
        seen.push((cell, i as u32));
        let c = Pos2::new(g.cell_x(cell.1), g.string_y(cell.0))
            + Vec2::new(r * 0.85 + n * r * 0.9, -r * 0.85);
        painter.circle_filled(c, r * 0.5, LICK);
        painter.text(
            c,
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(r * 0.62),
            Color32::BLACK,
        );
    }

    // What the player is playing: a ring wherever that pitch sits on the neck.
    for &(midi, alpha) in &opts.heard {
        for s in 0..strings {
            let open = board.tuning.open[s];
            let Some(f) = midi.checked_sub(open).filter(|&f| f <= board.frets) else {
                continue;
            };
            let c = Pos2::new(g.cell_x(f), g.string_y(s));
            let color = if board.cells[s][f as usize].is_some() {
                YOU
            } else {
                ROOT
            };
            painter.circle_stroke(
                c,
                r + 4.0,
                Stroke::new(3.5 * alpha, color.gamma_multiply(alpha)),
            );
            if alpha >= 1.0 {
                painter.circle_filled(c, r * 0.45, color);
            }
        }
    }

    // Hover, flash, mark.
    let hovered = resp.hover_pos().and_then(|p| g.cell_at(p));
    app.hover = hovered;
    if let Some((s, f)) = hovered {
        painter.circle_stroke(
            Pos2::new(g.cell_x(f), g.string_y(s)),
            r + 3.0,
            Stroke::new(2.0, Color32::WHITE),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some((s, f)) = opts.mark {
        painter.circle_stroke(
            Pos2::new(g.cell_x(f), g.string_y(s)),
            r + 4.0,
            Stroke::new(3.0, Color32::from_rgb(91, 91, 214)),
        );
    }
    if let Some(fl) = &app.flash {
        let age = (now - fl.at) as f32;
        if age < 0.6 && fl.cell.0 < strings && fl.cell.1 <= board.frets {
            let c = Pos2::new(g.cell_x(fl.cell.1), g.string_y(fl.cell.0));
            let alpha = ((1.0 - age / 0.6) * 255.0) as u8;
            painter.circle_stroke(
                c,
                r + 2.0 + age * 30.0,
                Stroke::new(2.5, Color32::from_rgba_unmultiplied(255, 255, 255, alpha)),
            );
            ui.ctx().request_repaint();
        }
    }
    if resp.clicked() {
        if let Some(cell) = resp.interact_pointer_pos().and_then(|p| g.cell_at(p)) {
            app.pluck(cell, now);
            return Some(cell);
        }
    }
    None
}

/// The twelve semitones as a clock face, with the scale's notes joined up.
/// Modes of the same scale are rotations of the same shape.
fn shape_ui(ui: &mut egui::Ui, scale: &Scale, compare: Option<&Scale>) {
    let size = 176.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    let c = rect.center();
    let radius = size / 2.0 - 24.0;
    let at = |semi: u8, r: f32| {
        let a = (semi as f32 * 30.0 - 90.0).to_radians();
        c + Vec2::new(a.cos(), a.sin()) * r
    };
    let weak = ui.visuals().weak_text_color();
    painter.circle_stroke(c, radius, Stroke::new(1.0, weak.gamma_multiply(0.5)));
    let semis = scale.semitones();
    let pts: Vec<Pos2> = semis.iter().map(|&s| at(s, radius)).collect();
    let line = Stroke::new(2.0, ROOT.gamma_multiply(0.7));
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], line);
    }
    if let Some(b) = compare {
        let bp: Vec<Pos2> = b.semitones().iter().map(|&s| at(s, radius)).collect();
        for i in 0..bp.len() {
            painter.line_segment(
                [bp[i], bp[(i + 1) % bp.len()]],
                Stroke::new(1.5, ONLY_B.gamma_multiply(0.8)),
            );
        }
    }
    for semi in 0..12u8 {
        let idx = scale.degree_index(semi);
        let label = theory::offset_label(scale, semi);
        let in_b = compare.is_some_and(|b| b.degree_index(semi).is_some());
        let color = match idx {
            Some(0) => ROOT,
            Some(_) if compare.is_some() => {
                if in_b {
                    COMMON
                } else {
                    ONLY_A
                }
            }
            Some(i) if scale.is_color(i) => COLOUR,
            Some(_) => TONE,
            None if in_b => ONLY_B,
            None => Color32::TRANSPARENT,
        };
        let p = at(semi, radius);
        if color == Color32::TRANSPARENT {
            painter.circle_filled(p, 3.0, weak.gamma_multiply(0.6));
        } else {
            painter.circle_filled(p, 7.0, color);
        }
        let strong = idx.is_some() || in_b;
        painter.text(
            at(semi, radius + 16.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            if strong {
                ui.visuals().strong_text_color()
            } else {
                weak
            },
        );
    }
}

/// One box per chord, as wide as its bars; the playing one is lit and fills up as it goes.
fn progression_ui(
    ui: &mut egui::Ui,
    v: &Vamp,
    key: Note,
    place: jam::Place,
    live: bool,
    audio: Option<&Audio>,
) {
    let bars = v.bars() as f32;
    let gap = 6.0;
    let unit = ((ui.available_width() - gap * v.chords.len() as f32) / bars).clamp(40.0, 400.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, c) in v.chords.iter().enumerate() {
            let size = Vec2::new(unit * c.bars as f32, 70.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter();
            let now = i == place.chord;
            let (fill, stroke) = if now {
                (COLOUR.gamma_multiply(0.28), Stroke::new(2.0, COLOUR))
            } else {
                (
                    ui.visuals().extreme_bg_color,
                    Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
                )
            };
            p.rect_filled(rect, 8, fill);
            p.rect_stroke(rect, 8, stroke, egui::StrokeKind::Inside);
            if now && live {
                let w = rect.width() * place.chord_frac;
                let bar = Rect::from_min_size(
                    rect.left_bottom() - Vec2::new(0.0, 5.0),
                    Vec2::new(w, 5.0),
                );
                p.rect_filled(bar, 2, COLOUR);
            }
            let name_size = if unit < 70.0 { 16.0 } else { 22.0 };
            p.text(
                rect.center() - Vec2::new(0.0, 9.0),
                Align2::CENTER_CENTER,
                c.name(key),
                FontId::proportional(name_size),
                ui.visuals().strong_text_color(),
            );
            p.text(
                rect.center() + Vec2::new(0.0, 15.0),
                Align2::CENTER_CENTER,
                c.numeral(),
                FontId::proportional(12.0),
                if now {
                    COLOUR
                } else {
                    ui.visuals().weak_text_color()
                },
            );
            if resp.on_hover_text("Click to hear the chord").clicked() {
                if let Some(a) = audio {
                    a.send(Cmd::Notes(audio::strum(&jam::voicing(key.pc(), c), 0)));
                }
            }
        }
    });
}

/// A needle from -50 to +50 cents: green when in tune.
fn tuner(ui: &mut egui::Ui, cents: Option<f32>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(260.0, 14.0), Sense::hover());
    let p = ui.painter();
    let weak = ui.visuals().weak_text_color();
    p.hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, weak.gamma_multiply(0.6)),
    );
    p.vline(rect.center().x, rect.y_range(), Stroke::new(1.0, weak));
    if let Some(c) = cents {
        let x = rect.center().x + rect.width() / 2.0 * (c / 50.0).clamp(-1.0, 1.0);
        let color = if c.abs() < 10.0 { COMMON } else { COLOUR };
        p.circle_filled(Pos2::new(x, rect.center().y), 6.0, color);
        p.text(
            rect.right_center() + Vec2::new(8.0, 0.0),
            Align2::LEFT_CENTER,
            format!("{c:+.0} cents"),
            FontId::proportional(12.0),
            weak,
        );
    }
}

/// Four beats of the bar; the current one swells on the beat.
fn beat_dots(ui: &mut egui::Ui, place: jam::Place, live: bool) {
    ui.horizontal(|ui| {
        for b in 0..4 {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            let now = live && b == place.beat;
            let radius = if now {
                7.0 + 4.0 * (1.0 - place.beat_frac).powi(2)
            } else {
                5.0
            };
            let color = match (now, b) {
                (true, 0) => ROOT,
                (true, _) => COLOUR,
                _ => ui.visuals().weak_text_color().gamma_multiply(0.5),
            };
            ui.painter().circle_filled(r.center(), radius, color);
        }
    });
}

fn legend(ui: &mut egui::Ui, items: &[(Color32, &str)]) {
    ui.horizontal_wrapped(|ui| {
        for (color, label) in items {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 6.5, *color);
            ui.label(RichText::new(*label).small());
            ui.add_space(10.0);
        }
    });
}

fn degree_chips(ui: &mut egui::Ui, scale: &Scale, root: Note, labels: Labels) {
    let names = scale.spell(root);
    ui.horizontal_wrapped(|ui| {
        for (i, d) in scale.degrees().iter().enumerate() {
            let color = if i == 0 {
                ROOT
            } else if scale.is_color(i) {
                COLOUR
            } else {
                TONE
            };
            let (top, bottom) = match labels {
                Labels::Notes => (names[i].to_string(), d.to_string()),
                Labels::Degrees => (d.to_string(), names[i].to_string()),
            };
            let (r, _) = ui.allocate_exact_size(Vec2::new(48.0, 50.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 8, color.gamma_multiply(0.18));
            p.rect_stroke(r, 8, Stroke::new(1.5, color), egui::StrokeKind::Inside);
            p.text(
                r.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                top,
                FontId::proportional(19.0),
                ui.visuals().strong_text_color(),
            );
            p.text(
                r.center() + Vec2::new(0.0, 13.0),
                Align2::CENTER_CENTER,
                bottom,
                FontId::proportional(12.0),
                ui.visuals().weak_text_color(),
            );
        }
    });
}

fn scale_combo(ui: &mut egui::Ui, id: &str, value: &mut usize) -> bool {
    let before = *value;
    egui::ComboBox::from_id_salt(id)
        .selected_text(RichText::new(SCALES[*value].name).strong())
        .width(210.0)
        .height(520.0)
        .show_ui(ui, |ui| {
            let mut family = None;
            for (i, s) in SCALES.iter().enumerate() {
                if family != Some(s.family) {
                    if family.is_some() {
                        ui.separator();
                    }
                    caption(ui, s.family.label());
                    family = Some(s.family);
                }
                ui.selectable_value(value, i, s.name);
            }
        });
    *value != before
}

fn root_picker(ui: &mut egui::Ui, root: &mut usize) -> bool {
    let before = *root;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (i, r) in ROOTS.iter().enumerate() {
            ui.selectable_value(root, i, RichText::new(*r).strong());
        }
    });
    *root != before
}

// ---------------------------------------------------------------------------
// Tabs

impl App {
    fn fretboard_tab(&mut self, ui: &mut egui::Ui) {
        let s = &SCALES[self.scale];
        let root = self.root_note();

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                caption(ui, "ROOT");
                if root_picker(ui, &mut self.root) {
                    self.refresh_drone();
                }
                ui.add_space(12.0);
                caption(ui, "SCALE");
                if scale_combo(ui, "scale", &mut self.scale) {
                    self.position = None;
                }
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, "TUNING");
                egui::ComboBox::from_id_salt("tuning")
                    .selected_text(self.tuning().name)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for (i, t) in TUNINGS.iter().enumerate() {
                            ui.selectable_value(&mut self.tuning, i, t.name);
                        }
                    });
                ui.add_space(8.0);
                caption(ui, "SHOW");
                ui.selectable_value(&mut self.labels, Labels::Notes, "Notes");
                ui.selectable_value(&mut self.labels, Labels::Degrees, "Degrees");
                ui.add_space(8.0);
                caption(ui, "FRETS");
                ui.selectable_value(&mut self.frets, 12, "12");
                ui.selectable_value(&mut self.frets, 24, "24");
                ui.add_space(8.0);
                caption(ui, "POSITION");
                let n = fretboard::position_count(s);
                let text = self
                    .position
                    .map_or("Whole neck".to_string(), |p| format!("{} of {n}", p + 1));
                egui::ComboBox::from_id_salt("position")
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.position, None, "Whole neck");
                        for p in 0..n {
                            ui.selectable_value(
                                &mut self.position,
                                Some(p),
                                format!("Position {}", p + 1),
                            );
                        }
                    });
                if ui
                    .small_button("◀")
                    .on_hover_text("Previous position")
                    .clicked()
                {
                    self.position = match self.position {
                        None => Some(n - 1),
                        Some(0) => None,
                        Some(p) => Some(p - 1),
                    };
                }
                if ui
                    .small_button("▶")
                    .on_hover_text("Next position")
                    .clicked()
                {
                    self.position = match self.position {
                        None => Some(0),
                        Some(p) if p + 1 == n => None,
                        Some(p) => Some(p + 1),
                    };
                }
            });
        });
        ui.add_space(4.0);

        ui.horizontal_top(|ui| {
            let side = 200.0;
            let info_w = (ui.available_width() - side - 16.0).max(300.0);
            card(ui, |ui| {
                ui.set_width(info_w - 24.0);
                ui.set_min_height(side - 4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{root} {}", s.name))
                            .size(26.0)
                            .strong(),
                    );
                    if !s.aka.is_empty() {
                        ui.label(RichText::new(s.aka).weak());
                    }
                });
                ui.label(RichText::new(s.mood).italics());
                ui.add_space(4.0);
                degree_chips(ui, s, root, self.labels);
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let chord = s
                        .tonic_chord()
                        .map(|t| format!("{root}{}", chord_suffix(&t)))
                        .unwrap_or_else(|| "-".into());
                    caption(ui, "TONIC CHORD");
                    ui.label(RichText::new(chord).strong());
                    ui.add_space(8.0);
                    caption(ui, "COLOUR NOTES");
                    ui.label(RichText::new(s.color).strong().color(COLOUR));
                    ui.add_space(8.0);
                    caption(ui, "NOTES OF");
                    let parents: Vec<String> = theory::parent_major_keys(s, root.pc())
                        .iter()
                        .map(|&k| Note::from_root_index(k as usize).to_string())
                        .collect();
                    let parent = match (s.major_mode_number(), parents.is_empty()) {
                        (Some(n), _) => format!(
                            "{} major (mode {n})",
                            root.down(theory::Degree { num: n, acc: 0 })
                        ),
                        (None, true) => "no major key".into(),
                        (None, false) => format!("{} major", parents.join(", ")),
                    };
                    ui.label(parent);
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(RichText::new("▶  Play scale").strong()).clicked() {
                        self.play_scale(s);
                    }
                    if ui.button("▶  Play chord").clicked() {
                        self.play_chord(s);
                    }
                    let mut drone = self.drone;
                    if ui
                        .toggle_value(&mut drone, "◉  Drone on root")
                        .on_hover_text(
                            "A sustained root note: modes only sound like modes over their root",
                        )
                        .changed()
                    {
                        self.set_drone(drone);
                    }
                });
            });
            card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    caption(ui, "INTERVAL SHAPE");
                    shape_ui(ui, s, None);
                });
            });
        });
        ui.add_space(4.0);

        let board = fretboard::build(
            s,
            root,
            self.tuning(),
            self.frets,
            self.labels,
            self.position,
        );
        let chord = if self.jam_on {
            self.chord_highlight(&self.vamp())
        } else {
            None
        };
        let heard = self.heard_rings(ui.input(|i| i.time));
        card(ui, |ui| {
            fretboard_ui(
                ui,
                &board,
                self,
                BoardOpts {
                    chord,
                    heard,
                    ..Default::default()
                },
            );
            if self.jam_on || self.mic.is_some() {
                ui.ctx().request_repaint();
            }
            ui.horizontal(|ui| {
                legend(
                    ui,
                    &[
                        (ROOT, "root"),
                        (COLOUR, "colour note"),
                        (TONE, "scale note"),
                        (TONE.gamma_multiply(0.55), "outside the position"),
                    ],
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = match self.hover {
                        Some((st, f)) => {
                            let midi = self.tuning().open[st] + f;
                            let name = board.cells[st][f as usize].as_ref().map_or(
                                format!("{} (not in the scale)", ROOTS[midi as usize % 12]),
                                |m| m.label.clone(),
                            );
                            format!("{} string, fret {f}: {name}", self.tuning().labels[st])
                        }
                        None => "Click a note to hear it".into(),
                    };
                    ui.label(RichText::new(text).weak());
                });
            });
        });
    }

    fn jam_tab(&mut self, ui: &mut egui::Ui) {
        let root = self.root_note();
        let v = self.vamp();
        let s = self.jam_scale(&v);
        let auto = if self.jam_journey {
            v.groove
        } else {
            jam::vamp(&SCALES[self.scale]).groove
        };
        let now = ui.input(|i| i.time);

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                caption(ui, "ROOT");
                root_picker(ui, &mut self.root);
                ui.add_space(12.0);
                caption(ui, "SCALE");
                if scale_combo(ui, "jam_scale", &mut self.scale) {
                    self.jam_journey = false;
                }
                ui.toggle_value(&mut self.jam_journey, "🌈  Mode journey")
                    .on_hover_text(
                        "The band walks down the seven modes on this root, brightest to darkest, \
                         four bars each: every step lowers one note.",
                    );
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, "OR DESCRIBE IT");
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.jam_words)
                        .hint_text("sad spanish night, slow, in E")
                        .desired_width(300.0),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("✨  Make it").clicked() || enter {
                    self.apply_words();
                }
                if !self.jam_words_reply.is_empty() {
                    ui.label(RichText::new(&self.jam_words_reply).weak());
                }
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, "FEEL");
                let text = match self.jam_groove {
                    None => format!("Auto: {}", auto.name),
                    Some(g) => GROOVES[g].name.to_string(),
                };
                egui::ComboBox::from_id_salt("groove")
                    .selected_text(text)
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.jam_groove,
                            None,
                            format!("Auto: {}", auto.name),
                        );
                        for (i, g) in GROOVES.iter().enumerate() {
                            ui.selectable_value(&mut self.jam_groove, Some(i), g.name);
                        }
                    });
                ui.add_space(8.0);
                caption(ui, "TEMPO");
                ui.add(egui::Slider::new(&mut self.jam_bpm, 50..=200).suffix(" bpm"));
                ui.add_space(8.0);
                caption(ui, "BAND");
                for (on, label) in self.jam_mix.iter_mut().zip(["Drums", "Bass", "Guitar"]) {
                    ui.toggle_value(on, label);
                }
                ui.add_space(8.0);
                let mut listen = self.mic.is_some();
                if ui
                    .toggle_value(&mut listen, "🎤  Listen to me")
                    .on_hover_text(
                        "Play your guitar: the microphone hears each note and shows it on the neck. \
                         Use headphones, or it hears the band too.",
                    )
                    .changed()
                {
                    self.set_listen(listen);
                }
            });
        });
        ui.add_space(4.0);

        let (place, live) = self.jam_place(&v);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let label = if self.jam_on {
                    "⏹  Stop the band"
                } else {
                    "▶  Start the band"
                };
                let button = egui::Button::new(RichText::new(label).size(20.0).strong())
                    .min_size(Vec2::new(220.0, 48.0))
                    .fill(if self.jam_on {
                        ROOT.gamma_multiply(0.55)
                    } else {
                        COMMON.gamma_multiply(0.55)
                    });
                // Space toggles the band, unless it is typed into the description.
                let typing = ui.ctx().memory(|m| m.focused().is_some());
                let space = !typing && ui.input(|i| i.key_pressed(egui::Key::Space));
                if ui.add(button).on_hover_text("Space").clicked() || space {
                    if self.jam_on {
                        self.stop_recording();
                    }
                    self.set_jam(!self.jam_on);
                }
                let rec_label = match &self.recording {
                    Some(r) => format!("⏹  Save  {:.0} s", now - r.started),
                    None => "⏺  Record".into(),
                };
                let rec = egui::Button::new(RichText::new(rec_label).size(16.0))
                    .min_size(Vec2::new(110.0, 48.0))
                    .fill(if self.recording.is_some() {
                        ROOT.gamma_multiply(0.8)
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    });
                let hint = if self.mic.is_some() {
                    "Record the band and your guitar to a WAV file"
                } else {
                    "Record the band to a WAV file (turn on Listen to me to record your guitar too)"
                };
                if ui
                    .add_enabled(self.jam_on || self.recording.is_some(), rec)
                    .on_hover_text(hint)
                    .clicked()
                {
                    match self.recording {
                        Some(_) => self.stop_recording(),
                        None => self.start_recording(now),
                    }
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    let title = if self.jam_journey {
                        format!("{root} {}  ·  the mode journey  ·  {}", s.name, v.groove.name)
                    } else {
                        format!("{root} {}  ·  {}", s.name, v.groove.name)
                    };
                    ui.label(RichText::new(title).size(22.0).strong());
                    let host = match v.host {
                        Some(h) => format!(
                            "{} has no chords of its own: the band plays {root} {}'s, which it fits.",
                            s.name, h.name
                        ),
                        None if self.jam_journey => {
                            let i = theory::BRIGHTNESS.iter().position(|&m| m == s.id).unwrap_or(0);
                            let prev = theory::scale(theory::BRIGHTNESS[(i + 6) % 7]).unwrap();
                            match i {
                                0 => "Lydian, the brightest. Each step down lowers one note.".into(),
                                _ => format!("From {}: {}.", prev.name, jam::change(prev, s)),
                            }
                        }
                        None if v.chords.len() == 12 => {
                            "The 12-bar blues: the form the blues scale was born over.".into()
                        }
                        None => "The progression that makes this mode sound like itself.".into(),
                    };
                    ui.label(RichText::new(host).weak());
                });
            });
            ui.add_space(8.0);
            if self.jam_journey {
                // The ladder of modes, then the four chords of the one playing.
                let mode = place.chord / 4;
                ui.horizontal_wrapped(|ui| {
                    for (i, id) in theory::BRIGHTNESS.iter().enumerate() {
                        let name = theory::scale(id).unwrap().name;
                        let text = if i == mode {
                            RichText::new(name).size(18.0).strong().color(COLOUR)
                        } else {
                            RichText::new(name).size(15.0).weak()
                        };
                        ui.label(text);
                        if i < 6 {
                            ui.label(RichText::new("›").weak());
                        }
                    }
                });
                let four = Vamp {
                    chords: v.chords[mode * 4..mode * 4 + 4].to_vec(),
                    groove: v.groove,
                    host: None,
                };
                let at = jam::Place {
                    chord: place.chord % 4,
                    ..place
                };
                progression_ui(ui, &four, root, at, live, self.audio.as_ref());
            } else {
                progression_ui(ui, &v, root, place, live, self.audio.as_ref());
            }
            ui.add_space(4.0);
            beat_dots(ui, place, live);
            ui.add_space(4.0);
            ui.label(RichText::new(jam::tip(s, &v, place.chord, root)).size(16.0));
            if !self.rec_msg.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("⏺  {}", self.rec_msg)).color(COMMON));
                    if ui.small_button("✕").clicked() {
                        self.rec_msg.clear();
                    }
                });
            }
        });
        ui.add_space(4.0);
        if self.mic.is_some() || self.mic_missing {
            self.listen_card(ui);
            ui.add_space(4.0);
        }
        let path = self.licks_card(ui, s, now);
        ui.add_space(4.0);

        let board = fretboard::build(
            s,
            root,
            self.tuning(),
            self.frets,
            self.labels,
            self.position,
        );
        let chord = self.chord_highlight(&v);
        let heard = self.heard_rings(ui.input(|i| i.time));
        card(ui, |ui| {
            fretboard_ui(
                ui,
                &board,
                self,
                BoardOpts {
                    chord,
                    heard,
                    path,
                    ..Default::default()
                },
            );
            let mut items = vec![
                (ROOT, "root"),
                (COLOUR, "colour note"),
                (TONE, "scale note"),
                (Color32::WHITE, "ringed: in the chord, land here"),
                (LICK, "the lick, in order"),
            ];
            if self.mic.is_some() {
                items.push((YOU, "what you play"));
            }
            legend(ui, &items);
        });
        if live {
            ui.ctx().request_repaint();
        }
    }

    fn listen_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.mic_missing {
                ui.label(
                    RichText::new("🎤  No microphone or input device could be opened.").color(ROOT),
                );
                return;
            }
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(110.0, 64.0), Sense::hover());
                let (name, cents) = match self.heard {
                    Some(h) => (ROOTS[h.midi as usize % 12].to_string(), Some(h.cents)),
                    None => ("·".into(), None),
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(48.0),
                    YOU,
                );
                ui.vertical(|ui| {
                    match self.heard {
                        Some(h) => {
                            let (text, color) = self.judge(h.midi);
                            ui.label(RichText::new(text).size(20.0).strong().color(color));
                        }
                        None => {
                            ui.label(RichText::new("Listening… play a note.").size(20.0).weak());
                        }
                    }
                    tuner(ui, cents);
                    let t = &self.tally;
                    let pct = |n: u32| (n * 100).checked_div(t.notes).unwrap_or(0);
                    ui.label(
                        RichText::new(format!(
                            "{} notes  ·  {}% in the scale  ·  {} landed on chord tones  ·  {} colour notes",
                            t.notes,
                            pct(t.in_scale),
                            t.chord,
                            t.colour
                        ))
                        .weak(),
                    );
                    let guesses = theory::guess(&self.detect, 3);
                    let name = |g: &theory::Guess| {
                        format!("{} {}", ROOTS[g.root as usize], SCALES[g.scale].name)
                    };
                    ui.horizontal_wrapped(|ui| match guesses.first() {
                        Some(g) => {
                            ui.label(
                                RichText::new(format!("🔎  Sounds like {}", name(g)))
                                    .size(17.0)
                                    .strong()
                                    .color(YOU),
                            );
                            if guesses.len() > 1 {
                                let others: Vec<String> = guesses[1..].iter().map(name).collect();
                                ui.label(RichText::new(format!("or {}", others.join(", "))).weak());
                            }
                            if ui.button("Jam in it").clicked() {
                                self.root = g.root as usize;
                                self.scale = g.scale;
                                self.jam_journey = false;
                            }
                            if ui.small_button("Forget").clicked() {
                                self.detect = [0.0; 12];
                            }
                        }
                        None => caption(
                            ui,
                            "🔎  Noodle a few notes of any scale and I will tell you which one it is.",
                        ),
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Reset score").clicked() {
                        self.tally = Tally::default();
                    }
                });
            });
        });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }

    /// Licks of the scale of the moment, as tablature, to hear or to play back.
    /// Returns the fingering, to number the notes on the neck.
    fn licks_card(&mut self, ui: &mut egui::Ui, s: &'static Scale, now: f64) -> Vec<(usize, u8)> {
        let all = licks::licks(s);
        let (name, phrase) = self.phrase(s);
        let root = self.root_note();
        let midis = licks::midis(root, &phrase);
        let fingers = licks::fingering(&midis, root, self.tuning(), self.frets);
        let spelled: Vec<String> = midis
            .iter()
            .map(|&m| {
                let semis = (m % 12 + 12 - root.pc()) % 12;
                match s.degree_index(semis) {
                    Some(i) => s.spell(root)[i].to_string(),
                    None => ROOTS[m as usize % 12].to_string(),
                }
            })
            .collect();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                caption(ui, "LICKS");
                egui::ComboBox::from_id_salt("lick")
                    .selected_text(&name)
                    .width(280.0)
                    .show_ui(ui, |ui| {
                        for (i, (n, _)) in all.iter().enumerate() {
                            ui.selectable_value(&mut self.lick, i, n);
                        }
                        ui.separator();
                        if ui
                            .selectable_value(
                                &mut self.lick,
                                all.len(),
                                "🎲  Random phrase, levelled",
                            )
                            .clicked()
                        {
                            self.random.clear();
                        }
                    });
                if ui.button("▶  Hear it").clicked() {
                    self.play_phrase(&phrase);
                }
                let busy = matches!(self.call, Call::Calling { .. } | Call::Listening { .. });
                if ui
                    .add_enabled(!busy, egui::Button::new("🎤  Your turn"))
                    .on_hover_text(
                        "Call and response: I play it (on the next bar if the band is on), \
                         then you play it back on your guitar and I score you.",
                    )
                    .clicked()
                {
                    self.start_call(now, &phrase);
                }
                if self.lick == all.len() && ui.button("🎲  New phrase").clicked() {
                    self.random.clear();
                    self.call = Call::Idle;
                }
                let (ok, total) = self.call_score;
                if total > 0 {
                    caption(ui, &format!("{ok} of {total} played back right"));
                }
            });
            ui.label(RichText::new(licks::tab(&phrase, &fingers, self.tuning())).monospace());
            match &self.call {
                Call::Idle => {}
                Call::Calling { .. } => {
                    ui.label(RichText::new("👂  Listen…").size(18.0).strong());
                    ui.ctx().request_repaint();
                }
                Call::Listening { .. } => {
                    let heard: Vec<&str> = self
                        .call_played
                        .iter()
                        .map(|&m| ROOTS[m as usize % 12])
                        .collect();
                    ui.label(
                        RichText::new(format!("🎸  Your turn!  {}", heard.join(" ")))
                            .size(18.0)
                            .strong()
                            .color(YOU),
                    );
                    ui.ctx().request_repaint();
                }
                Call::Done { hits } => {
                    ui.horizontal_wrapped(|ui| {
                        let n = hits.iter().filter(|&&h| h).count();
                        let verdict = if n == hits.len() {
                            "🎉  Perfect!".to_string()
                        } else {
                            format!("{n} of {} notes.", hits.len())
                        };
                        ui.label(RichText::new(verdict).size(18.0).strong());
                        for (name, &hit) in spelled.iter().zip(hits) {
                            ui.label(RichText::new(name).size(18.0).strong().color(if hit {
                                COMMON
                            } else {
                                ROOT
                            }));
                        }
                    });
                }
            }
        });
        fingers
    }

    fn learn_tab(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("lessons")
            .resizable(false)
            .exact_size(250.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        for (i, l) in LESSONS.iter().enumerate() {
                            let text = RichText::new(format!("{:>2}   {}", i + 1, l.title));
                            if ui.selectable_label(self.lesson == i, text).clicked() {
                                self.lesson = i;
                            }
                        }
                    });
                });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            let title = LESSONS[self.lesson].title;
            if let Some(s) = theory::scale(title) {
                ui.horizontal(|ui| {
                    if ui.button("▶  Hear it").clicked() {
                        self.root = 0;
                        self.position = None;
                        self.set_drone(true);
                        self.play_scale(s);
                    }
                    if ui.button("Open on the fretboard").clicked() {
                        self.scale = theory::scale_index(s.id);
                        self.root = 0;
                        self.position = None;
                        self.tab = Tab::Fretboard;
                    }
                    if ui
                        .button(RichText::new(format!("🎶  Jam in {}", s.name)).color(COLOUR))
                        .clicked()
                    {
                        self.scale = theory::scale_index(s.id);
                        self.root = 0;
                        self.tab = Tab::Jam;
                        self.set_jam(true);
                    }
                });
            } else if (title.contains("Egyptian") || title.contains("over"))
                && ui.button("Explore in Compare").clicked()
            {
                self.cmp_a = theory::scale_index("egyptian");
                self.root = 0;
                self.tab = Tab::Compare;
            }
            egui::ScrollArea::vertical()
                .id_salt(("lesson", self.lesson))
                .show(ui, |ui| {
                    ui.set_max_width(860.0);
                    markdown(ui, &self.lessons[self.lesson]);
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if self.lesson > 0
                            && ui
                                .button(format!("◀  {}", LESSONS[self.lesson - 1].title))
                                .clicked()
                        {
                            self.lesson -= 1;
                        }
                        if self.lesson + 1 < LESSONS.len()
                            && ui
                                .button(format!("{}  ▶", LESSONS[self.lesson + 1].title))
                                .clicked()
                        {
                            self.lesson += 1;
                        }
                    });
                });
        });
    }

    fn compare_tab(&mut self, ui: &mut egui::Ui) {
        let root = self.root_note();
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                caption(ui, "PLAY");
                scale_combo(ui, "cmp_a", &mut self.cmp_a);
                caption(ui, "OVER");
                scale_combo(ui, "cmp_b", &mut self.cmp_b);
                caption(ui, "ROOT");
                if root_picker(ui, &mut self.root) {
                    self.refresh_drone();
                }
            });
        });
        if self.cmp_a == self.cmp_b {
            self.cmp_b = (self.cmp_b + 1) % SCALES.len();
        }
        let (a, b) = (&SCALES[self.cmp_a], &SCALES[self.cmp_b]);
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            let side = 200.0;
            let w = (ui.available_width() - side - 16.0).max(360.0);
            card(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.set_min_height(side - 4.0);
                let r = fit(a, b);
                ui.label(
                    RichText::new(format!("{root} {} over {root} {}", a.name, b.name))
                        .size(22.0)
                        .strong(),
                );
                let (verdict, color) = match (r.fits, r.has_color) {
                    (true, true) => (
                        format!("Yes, and it carries {}'s colour ({}).", b.name, b.color),
                        COMMON,
                    ),
                    (true, false) => (
                        format!(
                            "Yes, it fits, but it sounds neutral: it lacks {}'s colour note ({}).",
                            b.name, b.color
                        ),
                        COMMON,
                    ),
                    (false, _) => (
                        format!(
                            "Not from the same root: it clashes on {}.",
                            join(&r.clashes)
                        ),
                        ROOT,
                    ),
                };
                ui.label(RichText::new(verdict).size(17.0).color(color));
                if r.fits && !r.missing.is_empty() {
                    ui.label(format!(
                        "Add {} to play the full {}.",
                        join(&r.missing),
                        b.name
                    ));
                }
                let others: Vec<String> = theory::fitting_offsets(a, b)
                    .into_iter()
                    .filter(|&o| o != 0)
                    .map(|o| {
                        format!(
                            "{} {} (on the {})",
                            Note::from_root_index((root.pc() + o) as usize % 12),
                            a.name,
                            theory::offset_label(b, o)
                        )
                    })
                    .collect();
                if !others.is_empty() {
                    ui.label(format!(
                        "It also fits when started on another note: {}.",
                        others.join(", ")
                    ));
                }
                ui.add_space(4.0);
                if ui
                    .button(RichText::new(format!("▶  Hear {} then {}", a.name, b.name)).strong())
                    .clicked()
                {
                    self.send(Cmd::Stop);
                    self.refresh_drone();
                    self.send(Cmd::Notes(player::compare_phrase(
                        a,
                        b,
                        root,
                        self.tuning(),
                        self.bpm,
                    )));
                }
            });
            card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    caption(ui, "BOTH SHAPES");
                    shape_ui(ui, a, Some(b));
                });
            });
        });
        ui.add_space(4.0);
        let board = fretboard::compare(a, b, root, self.tuning(), self.frets, self.labels);
        card(ui, |ui| {
            fretboard_ui(ui, &board, self, BoardOpts::default());
            legend(
                ui,
                &[
                    (ROOT, "root"),
                    (COMMON, "in both"),
                    (ONLY_A, &format!("only in {} (clash)", a.name)),
                    (ONLY_B, &format!("only in {} (missing)", b.name)),
                ],
            );
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{root} {} over every scale", a.name)).strong());
            caption(ui, "Click a row to compare it above.");
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    egui::Grid::new("fits")
                        .striped(true)
                        .num_columns(4)
                        .spacing([18.0, 6.0])
                        .show(ui, |ui| {
                            for h in ["Over", "Same root?", "Add", "Also fits starting on"] {
                                ui.label(RichText::new(h).strong());
                            }
                            ui.end_row();
                            for (i, t) in
                                SCALES.iter().enumerate().filter(|(i, _)| *i != self.cmp_a)
                            {
                                let r = fit(a, t);
                                if ui
                                    .selectable_label(self.cmp_b == i, format!("{root} {}", t.name))
                                    .clicked()
                                {
                                    self.cmp_b = i;
                                }
                                let (v, c) = match (r.fits, r.has_color) {
                                    (true, true) => ("yes, with colour".to_string(), COMMON),
                                    (true, false) => {
                                        ("yes, neutral".to_string(), COMMON.gamma_multiply(0.8))
                                    }
                                    (false, _) => (format!("no: {}", join(&r.clashes)), ROOT),
                                };
                                ui.label(RichText::new(v).color(c));
                                ui.label(if r.fits { join(&r.missing) } else { "-".into() });
                                let others: Vec<String> = theory::fitting_offsets(a, t)
                                    .into_iter()
                                    .filter(|&o| o != 0)
                                    .map(|o| {
                                        format!(
                                            "{} ({})",
                                            theory::offset_label(t, o),
                                            Note::from_root_index((root.pc() + o) as usize % 12)
                                        )
                                    })
                                    .collect();
                                ui.label(if others.is_empty() {
                                    "-".into()
                                } else {
                                    others.join("   ")
                                });
                                ui.end_row();
                            }
                        });
                });
        });
    }

    fn exercises_tab(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("ex")
            .resizable(false)
            .exact_size(230.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                caption(ui, "EXERCISE");
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (i, k) in quiz::Kind::ALL.iter().enumerate() {
                        if ui.selectable_label(self.kind == i, k.label()).clicked()
                            && self.kind != i
                        {
                            self.kind = i;
                            self.new_question();
                        }
                    }
                });
                ui.add_space(10.0);
                caption(ui, "LEVEL");
                ui.horizontal(|ui| {
                    for l in [Level::Easy, Level::Medium, Level::Hard] {
                        if ui.selectable_label(self.level == l, l.label()).clicked()
                            && self.level != l
                        {
                            self.level = l;
                            self.new_question();
                        }
                    }
                });
                caption(
                    ui,
                    match self.level {
                        Level::Easy => "Ionian and Aeolian",
                        Level::Medium => "+ Dorian and Mixolydian",
                        Level::Hard => "all seven modes",
                    },
                );
                ui.add_space(16.0);
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    caption(ui, "SCORE");
                    ui.label(
                        RichText::new(format!("{} / {}", self.score.0, self.score.1))
                            .size(30.0)
                            .strong(),
                    );
                    let pct = (self.score.0 * 100).checked_div(self.score.1).unwrap_or(0);
                    ui.add(egui::ProgressBar::new(pct as f32 / 100.0).text(format!("{pct}%")));
                    ui.label(format!("Streak: {}", self.streak));
                });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            let q_kind = self.question.kind;
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                caption(
                    ui,
                    quiz::Kind::ALL[self.kind].label().to_uppercase().as_str(),
                );
                ui.label(RichText::new(&self.question.prompt).size(22.0).strong());
                if q_kind == quiz::Kind::Ear && ui.button("▶  Listen again").clicked() {
                    self.play_question();
                }
            });
            ui.add_space(8.0);
            if self.question.hunt.is_some() {
                let s = &SCALES[self.question.scale];
                let tuning = self.tuning();
                let board = if self.answered.is_some() {
                    fretboard::build(s, self.question.root, tuning, 12, Labels::Notes, None)
                } else {
                    Board {
                        tuning,
                        frets: 12,
                        cells: tuning
                            .open
                            .iter()
                            .map(|_| (0..=12).map(|_| None).collect())
                            .collect(),
                    }
                };
                let mark = self.hunt_pick;
                card(ui, |ui| {
                    if let Some(cell) = fretboard_ui(
                        ui,
                        &board,
                        self,
                        BoardOpts {
                            mark,
                            ..Default::default()
                        },
                    ) {
                        if self.answered.is_none() {
                            let h = self.question.hunt.as_ref().unwrap();
                            let ok =
                                cell.0 == h.string && (tuning.open[cell.0] + cell.1) % 12 == h.pc;
                            self.hunt_pick = Some(cell);
                            self.answer(ok, None);
                        }
                    }
                    caption(
                        ui,
                        "Click the fret. After answering, every note of the mode is shown.",
                    );
                });
            } else {
                let choices = self.question.choices.clone();
                ui.horizontal_wrapped(|ui| {
                    for (i, c) in choices.iter().enumerate() {
                        let mut button = egui::Button::new(RichText::new(c).size(18.0))
                            .min_size(Vec2::new(170.0, 48.0));
                        if self.answered.is_some() {
                            if i == self.question.answer {
                                button = button.fill(COMMON.gamma_multiply(0.6));
                            } else if Some(i) == self.picked {
                                button = button.fill(ROOT.gamma_multiply(0.6));
                            }
                        }
                        if ui.add(button).clicked() && self.answered.is_none() {
                            let ok = i == self.question.answer;
                            self.answer(ok, Some(i));
                        }
                    }
                });
            }
            if let Some(ok) = self.answered {
                ui.add_space(10.0);
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (t, c) = if ok {
                        ("Correct!", COMMON)
                    } else {
                        ("Not quite.", ROOT)
                    };
                    ui.label(RichText::new(t).size(20.0).strong().color(c));
                    ui.label(&self.question.explain);
                    ui.add_space(4.0);
                    if ui
                        .button(RichText::new("Next question  ▶").strong())
                        .clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        self.new_question();
                    }
                });
            }
        });
    }
}

fn join(list: &[theory::Degree]) -> String {
    list.iter()
        .map(|d| d.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Lesson rendering (the Markdown subset used in lessons.rs)

fn inline_job(ui: &egui::Ui, text: &str, size: f32, italic: bool) -> LayoutJob {
    let normal = ui.visuals().text_color();
    let strong = ui.visuals().strong_text_color();
    let code = if ui.visuals().dark_mode {
        Color32::from_rgb(120, 200, 210)
    } else {
        Color32::from_rgb(20, 110, 125)
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let fmt = |color: Color32, mono: bool| TextFormat {
        font_id: if mono {
            FontId::monospace(size - 1.0)
        } else {
            FontId::proportional(size)
        },
        color,
        italics: italic,
        ..Default::default()
    };
    let mut rest = text;
    while !rest.is_empty() {
        let next = [rest.find("**"), rest.find('`')]
            .into_iter()
            .flatten()
            .min();
        let Some(i) = next else {
            job.append(rest, 0.0, fmt(normal, false));
            break;
        };
        job.append(&rest[..i], 0.0, fmt(normal, false));
        let (marker, f) = if rest[i..].starts_with("**") {
            ("**", fmt(strong, false))
        } else {
            ("`", fmt(code, true))
        };
        let after = &rest[i + marker.len()..];
        match after.find(marker) {
            Some(j) => {
                job.append(&after[..j], 0.0, f);
                rest = &after[j + marker.len()..];
            }
            None => {
                job.append(&rest[i..], 0.0, fmt(normal, false));
                break;
            }
        }
    }
    job
}

fn table(ui: &mut egui::Ui, rows: &[Vec<String>], id: usize) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 6))
        .show(ui, |ui| {
            egui::Grid::new(("md-table", id))
                .striped(true)
                .spacing([22.0, 6.0])
                .show(ui, |ui| {
                    for (r, row) in rows.iter().enumerate() {
                        for cell in row {
                            if r == 0 {
                                ui.label(RichText::new(cell.replace("**", "")).strong());
                            } else {
                                ui.label(inline_job(ui, cell, 15.0, false));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

fn markdown(ui: &mut egui::Ui, src: &str) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut tables = 0;
    for line in src.lines() {
        if line.starts_with('|') {
            if !line.contains("---") {
                rows.push(
                    line.trim_matches('|')
                        .split('|')
                        .map(|c| c.trim().to_string())
                        .collect(),
                );
            }
            continue;
        }
        if !rows.is_empty() {
            table(ui, &rows, tables);
            tables += 1;
            rows.clear();
        }
        if let Some(h) = line.strip_prefix("# ") {
            ui.label(
                RichText::new(h)
                    .size(30.0)
                    .strong()
                    .color(ui.visuals().strong_text_color()),
            );
            ui.add_space(4.0);
        } else if let Some(h) = line.strip_prefix("## ") {
            ui.add_space(6.0);
            ui.label(RichText::new(h).size(20.0).strong().color(COLOUR));
        } else if let Some(q) = line.strip_prefix("> ") {
            egui::Frame::new()
                .fill(ONLY_B.gamma_multiply(0.12))
                .stroke(Stroke::new(1.0, ONLY_B.gamma_multiply(0.5)))
                .corner_radius(8)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(inline_job(ui, q, 16.0, true));
                });
        } else if let Some(b) = line.strip_prefix("- ") {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("  •").color(COLOUR).strong());
                ui.label(inline_job(ui, b, 15.5, false));
            });
        } else if line == "---" {
            ui.separator();
        } else if line.is_empty() {
            ui.add_space(4.0);
        } else {
            ui.label(inline_job(ui, line, 15.5, false));
        }
    }
    if !rows.is_empty() {
        table(ui, &rows, tables);
    }
}

/// Debug builds only: with FRETMODES_SHOT=<file.ppm>, save a screenshot once the layout has settled, then quit.
#[cfg(debug_assertions)]
fn dev_screenshot(ctx: &egui::Context, frames: &mut u32) {
    let Ok(path) = std::env::var("FRETMODES_SHOT") else {
        return;
    };
    *frames += 1;
    ctx.request_repaint();
    if *frames == 20 {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
    }
    let shot = ctx.input(|i| {
        i.raw.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(img) = shot {
        let mut ppm = format!("P6 {} {} 255\n", img.size[0], img.size[1]).into_bytes();
        ppm.extend(img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]));
        std::fs::write(path, ppm).expect("write screenshot");
        std::process::exit(0);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        dev_screenshot(ui.ctx(), &mut self.frames);
        self.sync_jam();
        self.update_listen(ui.input(|i| i.time));
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("fretmodes").size(22.0).strong().color(COLOUR));
                ui.add_space(18.0);
                for (tab, label) in [
                    (Tab::Learn, "📖  Learn"),
                    (Tab::Fretboard, "🎸  Fretboard"),
                    (Tab::Compare, "⚖  Compare"),
                    (Tab::Exercises, "🎯  Exercises"),
                    (Tab::Jam, "🎶  Jam"),
                ] {
                    if ui
                        .add(egui::Button::selectable(
                            self.tab == tab,
                            RichText::new(label).size(17.0),
                        ))
                        .clicked()
                        && self.tab != tab
                    {
                        self.tab = tab;
                        if tab == Tab::Exercises && self.answered.is_none() {
                            self.play_question();
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dark = ui.visuals().dark_mode;
                    if ui
                        .button(if dark { "☀" } else { "🌙" })
                        .on_hover_text("Light / dark")
                        .clicked()
                    {
                        ui.ctx().set_theme(if dark {
                            egui::Theme::Light
                        } else {
                            egui::Theme::Dark
                        });
                    }
                    if ui.button("⏹  Stop sound").clicked() {
                        self.stop_recording();
                        self.send(Cmd::Stop);
                        self.drone = false;
                        self.set_jam(false);
                    }
                });
            });
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let audio = if self.audio.is_some() {
                    "🔊 Sound on"
                } else {
                    "🔇 No audio device: running silently"
                };
                ui.label(RichText::new(audio).small());
                ui.separator();
                caption(ui, "TEMPO");
                ui.add(egui::Slider::new(&mut self.bpm, 40..=240).suffix(" bpm"));
                if self.jam_on {
                    let v = self.vamp();
                    let (place, _) = self.jam_place(&v);
                    ui.separator();
                    let text = format!(
                        "🎶 Band playing: {}  ({})",
                        v.chords[place.chord].name(self.root_note()),
                        v.groove.name
                    );
                    if ui.link(RichText::new(text).small().color(COLOUR)).clicked() {
                        self.tab = Tab::Jam;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    caption(ui, concat!("v", env!("CARGO_PKG_VERSION")));
                });
            });
        });
        match self.tab {
            Tab::Learn => self.learn_tab(ui),
            Tab::Exercises => self.exercises_tab(ui),
            Tab::Fretboard | Tab::Compare | Tab::Jam => {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                        Tab::Fretboard => self.fretboard_tab(ui),
                        Tab::Compare => self.compare_tab(ui),
                        _ => self.jam_tab(ui),
                    });
                });
            }
        }
    }
}

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("fretmodes")
            .with_inner_size([1320.0, 900.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "fretmodes",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
    .map_err(|e| e.to_string())
}
