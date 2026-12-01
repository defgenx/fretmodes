//! Interactive terminal app: Learn, Fretboard, Compare and Exercises tabs.

use std::io::stdout;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, TableState, Tabs, Wrap};

use crate::audio::{self, Audio, Cmd};
use crate::fretboard::{self, Board, Kind, Labels, TUNINGS};
use crate::jam::{self, Mix};
use crate::lessons::LESSONS;
use crate::player;
use crate::quiz::{self, Level, Question, Rng};
use crate::theory::{self, chord_suffix, fit, Note, ROOTS, SCALES};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Learn,
    Fretboard,
    Compare,
    Exercises,
}

const TABS: [(Tab, &str); 4] = [
    (Tab::Learn, "1 Learn"),
    (Tab::Fretboard, "2 Fretboard"),
    (Tab::Compare, "3 Compare"),
    (Tab::Exercises, "4 Exercises"),
];

/// Where the last fretboard was drawn, to map mouse clicks back to frets.
#[derive(Default, Clone, Copy)]
struct BoardHit {
    area: Rect,
    prefix: u16,
    first: u8,
    visible: u8,
    strings: usize,
}

struct Answered {
    correct: bool,
}

pub struct App {
    tab: Tab,
    audio: Option<Audio>,
    quit: bool,
    help: bool,
    status: String,
    root: usize,
    scale: usize,
    tuning: usize,
    labels: Labels,
    frets: u8,
    bpm: u32,
    drone: bool,
    position: Option<usize>,
    cursor: (usize, u8),
    first_fret: u8,
    hit: BoardHit,
    lessons: Vec<String>,
    lesson: usize,
    lesson_scroll: u16,
    cmp_a: usize,
    cmp_state: TableState,
    kind: usize,
    level: Level,
    question: Option<Question>,
    choice: usize,
    answered: Option<Answered>,
    score: (u32, u32),
    streak: u32,
    rng: Rng,
    jam: bool,
    /// Root and scale the band was last given.
    jam_sent: Option<(usize, usize)>,
}

impl App {
    fn new(audio: Option<Audio>) -> App {
        let status = if audio.is_some() {
            "Sound on. Press ? for help."
        } else {
            "No audio device found: running silently. Press ? for help."
        };
        let mut app = App {
            tab: Tab::Learn,
            audio,
            quit: false,
            help: false,
            status: status.into(),
            root: 2,
            scale: theory::scale_index("dorian"),
            tuning: 0,
            labels: Labels::Notes,
            frets: 24,
            bpm: 110,
            drone: false,
            position: None,
            cursor: (0, 5),
            first_fret: 0,
            hit: BoardHit::default(),
            lessons: LESSONS.iter().map(|l| (l.body)()).collect(),
            lesson: 0,
            lesson_scroll: 0,
            cmp_a: theory::scale_index("egyptian"),
            cmp_state: TableState::default().with_selected(0),
            kind: 0,
            level: Level::Easy,
            question: None,
            choice: 0,
            answered: None,
            score: (0, 0),
            streak: 0,
            rng: Rng::seeded(),
            jam: false,
            jam_sent: None,
        };
        app.new_question();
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

    fn play_scale(&mut self) {
        let s = &SCALES[self.scale];
        let midis = match self.position {
            Some(p) => player::position_run(s, self.root_note(), self.tuning(), p, self.frets),
            None => player::scale_run(s, self.root_note(), self.tuning()),
        };
        self.send(Cmd::Stop);
        self.refresh_drone();
        self.send(Cmd::Notes(audio::sequence(
            &midis,
            player::step_ms(self.bpm),
        )));
    }

    fn play_chord(&mut self) {
        let m = player::chord(&SCALES[self.scale], self.root_note(), self.tuning());
        self.send(Cmd::Notes(audio::strum(&m, 0)));
    }

    fn refresh_drone(&self) {
        if self.drone {
            self.send(Cmd::Drone(Some(player::drone_midi(self.root_note()))));
        }
    }

    fn toggle_drone(&mut self) {
        self.drone = !self.drone;
        if self.drone {
            self.refresh_drone();
        } else {
            self.send(Cmd::Drone(None));
        }
        self.status = format!("Drone {}", if self.drone { "on" } else { "off" });
    }

    fn play_cursor(&self, cursor: (usize, u8)) {
        self.send(Cmd::Notes(player::single(
            self.tuning().open[cursor.0] + cursor.1,
        )));
    }

    fn move_cursor(&mut self, ds: i32, df: i32, max_fret: u8) {
        let strings = self.tuning().open.len() as i32;
        self.cursor.0 = (self.cursor.0 as i32 + ds).clamp(0, strings - 1) as usize;
        self.cursor.1 = (self.cursor.1 as i32 + df).clamp(0, max_fret as i32) as u8;
    }

    fn change_root(&mut self, d: i32) {
        self.root = (self.root as i32 + d).rem_euclid(12) as usize;
        self.refresh_drone();
    }

    fn change_scale(&mut self, d: i32) {
        self.scale = (self.scale as i32 + d).rem_euclid(SCALES.len() as i32) as usize;
        self.position = None;
    }

    fn change_tuning(&mut self) {
        self.tuning = (self.tuning + 1) % TUNINGS.len();
        self.cursor.0 = self.cursor.0.min(self.tuning().open.len() - 1);
        self.new_question();
        self.status = format!("Tuning: {}", self.tuning().name);
    }

    fn cycle_position(&mut self, d: i32) {
        let n = fretboard::position_count(&SCALES[self.scale]) as i32;
        // -1 stands for "whole neck".
        let cur = self.position.map_or(-1, |p| p as i32);
        let next = (cur + 1 + d).rem_euclid(n + 1) - 1;
        self.position = (next >= 0).then_some(next as usize);
        if let Some(p) = self.position {
            let frets = fretboard::position(
                &SCALES[self.scale],
                self.root_note().pc(),
                self.tuning(),
                p,
                self.frets,
            );
            if let Some(&(s, f)) = frets.first() {
                self.cursor = (s, f);
            }
        }
    }

    fn toggle_labels(&mut self) {
        self.labels = if self.labels == Labels::Notes {
            Labels::Degrees
        } else {
            Labels::Notes
        };
    }

    /// Scales offered as targets in the Compare tab (everything but the melody scale).
    fn cmp_targets(&self) -> Vec<usize> {
        (0..SCALES.len()).filter(|&i| i != self.cmp_a).collect()
    }

    fn cmp_b(&self) -> usize {
        let t = self.cmp_targets();
        t[self.cmp_state.selected().unwrap_or(0).min(t.len() - 1)]
    }

    fn new_question(&mut self) {
        let kind = quiz::Kind::ALL[self.kind];
        let q = quiz::generate(kind, self.level, self.tuning(), &mut self.rng);
        self.choice = 0;
        self.answered = None;
        if kind == quiz::Kind::Hunt {
            self.cursor = (q.hunt.as_ref().unwrap().string, 0);
        }
        self.question = Some(q);
        if kind == quiz::Kind::Ear && self.tab == Tab::Exercises {
            self.play_question();
        }
    }

    fn play_question(&mut self) {
        let Some(q) = &self.question else { return };
        if q.kind != quiz::Kind::Ear {
            return;
        }
        let ev = player::ear_phrase(&SCALES[q.scale], q.root, self.tuning(), self.bpm);
        self.send(Cmd::Stop);
        self.send(Cmd::Drone(Some(player::drone_midi(q.root))));
        self.send(Cmd::Notes(ev));
    }

    fn answer(&mut self, pick: Option<usize>) {
        if self.answered.is_some() {
            self.new_question();
            return;
        }
        let Some(q) = &self.question else { return };
        let correct = match &q.hunt {
            Some(h) => {
                self.cursor.0 == h.string
                    && (self.tuning().open[h.string] + self.cursor.1) % 12 == h.pc
            }
            None => pick == Some(q.answer),
        };
        if let Some(p) = pick {
            self.choice = p;
        }
        self.score.1 += 1;
        if correct {
            self.score.0 += 1;
            self.streak += 1;
        } else {
            self.streak = 0;
        }
        self.answered = Some(Answered { correct });
        if !self.drone {
            self.send(Cmd::Drone(None));
        }
    }

    fn toggle_jam(&mut self) {
        self.jam = !self.jam;
        if self.jam {
            self.sync_jam();
            self.status = "The band is playing: ringed notes are the chord's. j stops it.".into();
        } else {
            self.send(Cmd::Jam(None));
            self.jam_sent = None;
            self.status = "Band stopped.".into();
        }
    }

    /// Give the band a new pattern when the root or scale changed under it.
    fn sync_jam(&mut self) {
        if !self.jam || self.jam_sent == Some((self.root, self.scale)) {
            return;
        }
        let v = jam::vamp(&SCALES[self.scale]);
        let mix = Mix {
            drums: true,
            bass: true,
            guitar: true,
        };
        let p = jam::pattern(&v, self.root_note(), v.groove.bpm, mix);
        self.send(Cmd::Jam(Some(p)));
        self.jam_sent = Some((self.root, self.scale));
    }

    /// The chord the band is on, with the beat: `None` when no jam is playing.
    fn jam_now(&self) -> Option<(jam::Vamp, jam::Place)> {
        let step = self.audio.as_ref()?.jam_step().filter(|_| self.jam)?;
        let v = jam::vamp(&SCALES[self.scale]);
        let p = v.locate(step);
        Some((v, p))
    }

    fn on_key(&mut self, k: KeyEvent) {
        if self.help {
            self.help = false;
            return;
        }
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                self.quit = true;
                return;
            }
            KeyCode::Char('?') => {
                self.help = true;
                return;
            }
            KeyCode::Char('x') => {
                self.send(Cmd::Stop);
                if self.jam {
                    self.toggle_jam();
                }
                self.drone = false;
                self.status = "Silence.".into();
                return;
            }
            KeyCode::Char(c @ '1'..='4') => {
                self.set_tab(TABS[c as usize - '1' as usize].0);
                return;
            }
            KeyCode::Tab => {
                let i = TABS.iter().position(|t| t.0 == self.tab).unwrap();
                self.set_tab(TABS[(i + 1) % 4].0);
                return;
            }
            KeyCode::BackTab => {
                let i = TABS.iter().position(|t| t.0 == self.tab).unwrap();
                self.set_tab(TABS[(i + 3) % 4].0);
                return;
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.bpm = (self.bpm + 10).min(240);
                self.status = format!("Tempo {} bpm", self.bpm);
                return;
            }
            KeyCode::Char('-') => {
                self.bpm = self.bpm.saturating_sub(10).max(40);
                self.status = format!("Tempo {} bpm", self.bpm);
                return;
            }
            _ => {}
        }
        match self.tab {
            Tab::Learn => self.key_learn(k),
            Tab::Fretboard => self.key_fretboard(k),
            Tab::Compare => self.key_compare(k),
            Tab::Exercises => self.key_exercises(k),
        }
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab == Tab::Exercises && self.answered.is_none() {
            self.play_question();
        }
    }

    fn key_learn(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Up => {
                self.lesson = self.lesson.saturating_sub(1);
                self.lesson_scroll = 0;
            }
            KeyCode::Down => {
                self.lesson = (self.lesson + 1).min(LESSONS.len() - 1);
                self.lesson_scroll = 0;
            }
            KeyCode::Char('j') => self.lesson_scroll = self.lesson_scroll.saturating_add(1),
            KeyCode::Char('k') => self.lesson_scroll = self.lesson_scroll.saturating_sub(1),
            KeyCode::PageDown | KeyCode::Char(' ') => {
                self.lesson_scroll = self.lesson_scroll.saturating_add(10)
            }
            KeyCode::PageUp => self.lesson_scroll = self.lesson_scroll.saturating_sub(10),
            KeyCode::Enter | KeyCode::Right => {
                // Jump from a mode lesson to that mode on the fretboard.
                if let Some(s) = theory::scale(LESSONS[self.lesson].title) {
                    self.scale = theory::scale_index(s.id);
                    self.root = 0;
                    self.position = None;
                    self.tab = Tab::Fretboard;
                }
            }
            _ => {}
        }
        let max = self.lessons[self.lesson].lines().count().saturating_sub(5) as u16;
        self.lesson_scroll = self.lesson_scroll.min(max);
    }

    fn key_fretboard(&mut self, k: KeyEvent) {
        let frets = self.frets;
        match k.code {
            KeyCode::Left => self.move_cursor(0, -1, frets),
            KeyCode::Right => self.move_cursor(0, 1, frets),
            KeyCode::Up => self.move_cursor(1, 0, frets),
            KeyCode::Down => self.move_cursor(-1, 0, frets),
            KeyCode::Enter | KeyCode::Char(' ') => self.play_cursor(self.cursor),
            KeyCode::Char('r') => self.change_root(1),
            KeyCode::Char('R') => self.change_root(-1),
            KeyCode::Char('s') => self.change_scale(1),
            KeyCode::Char('S') => self.change_scale(-1),
            KeyCode::Char('p') => self.cycle_position(1),
            KeyCode::Char('P') => self.cycle_position(-1),
            KeyCode::Char('t') => self.change_tuning(),
            KeyCode::Char('l') => self.toggle_labels(),
            KeyCode::Char('a') => self.play_scale(),
            KeyCode::Char('c') => self.play_chord(),
            KeyCode::Char('d') => self.toggle_drone(),
            KeyCode::Char('j') => self.toggle_jam(),
            KeyCode::Char('f') => {
                self.frets = if self.frets == 24 { 12 } else { 24 };
                self.cursor.1 = self.cursor.1.min(self.frets);
            }
            _ => {}
        }
    }

    fn key_compare(&mut self, k: KeyEvent) {
        let n = self.cmp_targets().len();
        let sel = self.cmp_state.selected().unwrap_or(0);
        match k.code {
            KeyCode::Up => self.cmp_state.select(Some(sel.saturating_sub(1))),
            KeyCode::Down => self.cmp_state.select(Some((sel + 1).min(n - 1))),
            KeyCode::Char('s') | KeyCode::Char('S') => {
                let b = self.cmp_b();
                let d = if k.code == KeyCode::Char('s') { 1 } else { -1 };
                self.cmp_a = (self.cmp_a as i32 + d).rem_euclid(SCALES.len() as i32) as usize;
                let t = self.cmp_targets();
                self.cmp_state
                    .select(Some(t.iter().position(|&i| i == b).unwrap_or(0)));
            }
            KeyCode::Char('r') => self.change_root(1),
            KeyCode::Char('R') => self.change_root(-1),
            KeyCode::Char('l') => self.toggle_labels(),
            KeyCode::Char('t') => self.change_tuning(),
            KeyCode::Char('d') => self.toggle_drone(),
            KeyCode::Char('a') | KeyCode::Enter => {
                let root = self.root_note();
                let ev = player::compare_phrase(
                    &SCALES[self.cmp_a],
                    &SCALES[self.cmp_b()],
                    root,
                    self.tuning(),
                    self.bpm,
                );
                self.send(Cmd::Stop);
                self.refresh_drone();
                self.send(Cmd::Notes(ev));
                self.status = format!(
                    "Playing {} then {}",
                    SCALES[self.cmp_a].name,
                    SCALES[self.cmp_b()].name
                );
            }
            _ => {}
        }
    }

    fn key_exercises(&mut self, k: KeyEvent) {
        let hunt = self.question.as_ref().is_some_and(|q| q.hunt.is_some());
        let n = self.question.as_ref().map_or(0, |q| q.choices.len());
        match k.code {
            KeyCode::Char('m') => {
                self.kind = (self.kind + 1) % quiz::Kind::ALL.len();
                self.new_question();
            }
            KeyCode::Char('v') => {
                self.level = self.level.next();
                self.new_question();
            }
            KeyCode::Char('n') => self.new_question(),
            KeyCode::Char(' ') if hunt => self.play_cursor(self.cursor),
            KeyCode::Char(' ') => self.play_question(),
            KeyCode::Left if hunt => self.move_cursor(0, -1, 12),
            KeyCode::Right if hunt => self.move_cursor(0, 1, 12),
            KeyCode::Up if hunt => self.move_cursor(1, 0, 12),
            KeyCode::Down if hunt => self.move_cursor(-1, 0, 12),
            KeyCode::Up if self.answered.is_none() => self.choice = self.choice.saturating_sub(1),
            KeyCode::Down if self.answered.is_none() => {
                self.choice = (self.choice + 1).min(n.saturating_sub(1))
            }
            KeyCode::Enter if hunt => self.answer(None),
            KeyCode::Enter => self.answer(Some(self.choice)),
            KeyCode::Char(c @ 'a'..='g') if !hunt && ((c as u8 - b'a') as usize) < n => {
                self.answer(Some((c as u8 - b'a') as usize))
            }
            _ => {}
        }
    }

    fn on_mouse(&mut self, col: u16, row: u16) {
        let h = self.hit;
        let inner_x = h.area.x + h.prefix;
        // Row 0 of the board area is the fret-number header.
        if col < inner_x || row <= h.area.y || row > h.area.y + h.strings as u16 {
            return;
        }
        let fret = h.first + ((col - inner_x) / 4) as u8;
        if fret >= h.first + h.visible {
            return;
        }
        let string = h.strings - (row - h.area.y) as usize;
        self.cursor = (string, fret);
        self.play_cursor(self.cursor);
    }
}

// ---------------------------------------------------------------------------
// Drawing

fn mark_style(kind: Kind, dim: bool) -> Style {
    if dim {
        return Style::new().fg(Color::DarkGray);
    }
    match kind {
        Kind::Root => Style::new().fg(Color::White).bg(Color::Red).bold(),
        Kind::Color => Style::new().fg(Color::Black).bg(Color::Yellow).bold(),
        Kind::Tone => Style::new().fg(Color::Cyan).bold(),
        Kind::Common => Style::new().fg(Color::Green).bold(),
        Kind::OnlyA => Style::new().fg(Color::Black).bg(Color::Magenta).bold(),
        Kind::OnlyB => Style::new().fg(Color::Black).bg(Color::Blue).bold(),
    }
}

/// Draw a fretboard, scrolling horizontally to keep the cursor visible.
fn draw_board(
    f: &mut Frame,
    area: Rect,
    board: &Board,
    cursor: Option<(usize, u8)>,
    first: &mut u8,
    chord: Option<u16>,
) -> BoardHit {
    let prefix = board
        .tuning
        .labels
        .iter()
        .map(|l| l.len())
        .max()
        .unwrap_or(1) as u16
        + 2;
    let visible = ((area.width.saturating_sub(prefix)) / 4).clamp(1, board.frets as u16 + 1) as u8;
    if let Some((_, cf)) = cursor {
        if cf < *first {
            *first = cf;
        } else if cf >= *first + visible {
            *first = cf + 1 - visible;
        }
    }
    *first = (*first).min(board.frets + 1 - visible);
    let range = *first..(*first + visible);
    let grid = Style::new().fg(Color::DarkGray);
    let mut lines = Vec::new();

    let mut head = vec![Span::raw(" ".repeat(prefix as usize))];
    for fr in range.clone() {
        head.push(Span::styled(
            format!("{fr:^3} "),
            Style::new().fg(Color::Gray),
        ));
    }
    lines.push(Line::from(head));

    for s in (0..board.cells.len()).rev() {
        let edge = if *first == 0 { " " } else { "│" };
        let mut spans = vec![
            Span::styled(
                format!("{:<w$}", board.tuning.labels[s], w = prefix as usize - 1),
                Style::new().fg(Color::Gray).bold(),
            ),
            Span::styled(edge, grid),
        ];
        for fr in range.clone() {
            let here = cursor == Some((s, fr));
            let (text, mut style) = match &board.cells[s][fr as usize] {
                Some(m) => (format!("{:^3}", m.label), mark_style(m.kind, m.dim)),
                None if fr == 0 => ("   ".to_string(), grid),
                None => ("───".to_string(), grid),
            };
            if let (Some(mask), Some(_)) = (chord, &board.cells[s][fr as usize]) {
                let pc = (board.tuning.open[s] + fr) % 12;
                style = if mask & 1 << pc != 0 {
                    style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                } else {
                    style.add_modifier(Modifier::DIM)
                };
            }
            if here {
                style = style.add_modifier(Modifier::REVERSED | Modifier::UNDERLINED);
            }
            spans.push(Span::styled(text, style));
            spans.push(Span::styled(if fr == 0 { "║" } else { "│" }, grid));
        }
        lines.push(Line::from(spans));
    }

    let mut dots = vec![Span::raw(" ".repeat(prefix as usize))];
    for fr in range {
        dots.push(Span::styled(
            format!("{:^3} ", fretboard::inlay(fr)),
            Style::new().fg(Color::Gray),
        ));
    }
    lines.push(Line::from(dots));
    f.render_widget(Paragraph::new(lines), area);
    BoardHit {
        area,
        prefix,
        first: *first,
        visible,
        strings: board.cells.len(),
    }
}

fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let next = [rest.find("**"), rest.find('`')]
            .into_iter()
            .flatten()
            .min();
        let Some(i) = next else {
            spans.push(Span::styled(rest.to_string(), base));
            break;
        };
        if i > 0 {
            spans.push(Span::styled(rest[..i].to_string(), base));
        }
        let (marker, style) = if rest[i..].starts_with("**") {
            ("**", base.bold())
        } else {
            ("`", base.fg(Color::Cyan))
        };
        let after = &rest[i + marker.len()..];
        match after.find(marker) {
            Some(j) => {
                spans.push(Span::styled(after[..j].to_string(), style));
                rest = &after[j + marker.len()..];
            }
            None => {
                spans.push(Span::styled(rest[i..].to_string(), base));
                break;
            }
        }
    }
    spans
}

fn markdown(src: &str) -> Text<'static> {
    let mut lines = Vec::new();
    for l in src.lines() {
        let line = if let Some(h) = l.strip_prefix("# ") {
            Line::from(Span::styled(
                h.to_string(),
                Style::new().fg(Color::Yellow).bold().underlined(),
            ))
        } else if let Some(h) = l.strip_prefix("## ") {
            Line::from(Span::styled(
                h.to_string(),
                Style::new().fg(Color::Cyan).bold(),
            ))
        } else if let Some(q) = l.strip_prefix("> ") {
            let mut s = vec![Span::styled("▌ ", Style::new().fg(Color::Magenta))];
            s.extend(inline(q, Style::new().italic()));
            Line::from(s)
        } else if let Some(b) = l.strip_prefix("- ") {
            let mut s = vec![Span::styled("  • ", Style::new().fg(Color::Yellow))];
            s.extend(inline(b, Style::new()));
            Line::from(s)
        } else if l.starts_with('|') {
            let style = if l.contains("---") {
                Style::new().fg(Color::DarkGray)
            } else {
                Style::new()
            };
            Line::from(Span::styled(format!("  {}", l.replace('|', "│")), style))
        } else if l == "---" {
            Line::from(Span::styled(
                "─".repeat(40),
                Style::new().fg(Color::DarkGray),
            ))
        } else {
            Line::from(inline(l, Style::new()))
        };
        lines.push(line);
    }
    Text::from(lines)
}

fn draw(f: &mut Frame, app: &mut App) {
    let [top, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(f.area());
    let titles: Vec<&str> = TABS.iter().map(|t| t.1).collect();
    let sel = TABS.iter().position(|t| t.0 == app.tab).unwrap();
    let tabs = Tabs::new(titles)
        .select(sel)
        .highlight_style(Style::new().fg(Color::Black).bg(Color::Yellow).bold())
        .divider("│");
    let [tabs_area, brand] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(22)]).areas(top);
    f.render_widget(tabs, tabs_area);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            "fretmodes ".yellow().bold(),
            env!("CARGO_PKG_VERSION").dark_gray(),
        ]))
        .alignment(Alignment::Right),
        brand,
    );

    match app.tab {
        Tab::Learn => draw_learn(f, body, app),
        Tab::Fretboard => draw_fretboard(f, body, app),
        Tab::Compare => draw_compare(f, body, app),
        Tab::Exercises => draw_exercises(f, body, app),
    }

    let hints = match app.tab {
        Tab::Learn => "↑↓ lesson  j/k PgUp/PgDn scroll  Enter open mode on fretboard",
        Tab::Fretboard => "r/R root  s/S scale  p/P position  a scale  c chord  d drone  l labels  t tuning  f frets",
        Tab::Compare => "s/S melody scale  ↑↓ target  r/R root  Enter hear both  d drone  l labels",
        Tab::Exercises => "m exercise  v level  a-g answer  Enter confirm/next  space replay  n skip",
    };
    let foot_line = Line::from(vec![
        Span::styled(
            format!(" {} ", app.status),
            Style::new().fg(Color::Black).bg(Color::Cyan),
        ),
        Span::raw("  "),
        Span::styled(hints, Style::new().fg(Color::DarkGray)),
        Span::styled("  ? help  q quit", Style::new().fg(Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(foot_line), foot);

    if app.help {
        draw_help(f);
    }
}

fn draw_learn(f: &mut Frame, area: Rect, app: &App) {
    let [list, text] = Layout::horizontal([Constraint::Length(30), Constraint::Min(0)]).areas(area);
    let items: Vec<Line> = LESSONS
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let label = format!("{:>2}. {}", i + 1, l.title);
            if i == app.lesson {
                Line::from(Span::styled(
                    label,
                    Style::new().fg(Color::Black).bg(Color::Yellow).bold(),
                ))
            } else {
                Line::from(label)
            }
        })
        .collect();
    f.render_widget(
        Paragraph::new(items).block(Block::bordered().title(" Lessons ")),
        list,
    );
    let body = markdown(&app.lessons[app.lesson]);
    let title = if theory::scale(LESSONS[app.lesson].title).is_some() {
        " Enter: see it on the fretboard "
    } else {
        ""
    };
    f.render_widget(
        Paragraph::new(body)
            .wrap(Wrap { trim: false })
            .scroll((app.lesson_scroll, 0))
            .block(
                Block::bordered()
                    .title(format!(" {} ", LESSONS[app.lesson].title))
                    .title_bottom(title),
            ),
        text,
    );
}

fn aligned(cells: &[String], style: Style) -> Vec<Span<'static>> {
    cells
        .iter()
        .map(|c| Span::styled(format!("{c:<5}"), style))
        .collect()
}

fn draw_fretboard(f: &mut Frame, area: Rect, app: &mut App) {
    let s = &SCALES[app.scale];
    let root = app.root_note();
    let [info, board_area, legend] = Layout::vertical([
        Constraint::Length(8),
        Constraint::Length(app.tuning().open.len() as u16 + 4),
        Constraint::Min(0),
    ])
    .areas(area);

    let names: Vec<String> = s.spell(root).iter().map(|n| n.to_string()).collect();
    let degs: Vec<String> = s.degrees().iter().map(|d| d.to_string()).collect();
    let chord = s
        .tonic_chord()
        .map(|t| format!("{root}{}", chord_suffix(&t)))
        .unwrap_or_else(|| "-".into());
    let parents: Vec<String> = theory::parent_major_keys(s, root.pc())
        .iter()
        .map(|&k| Note::from_root_index(k as usize).to_string())
        .collect();
    let parent = match (s.major_mode_number(), parents.len()) {
        (Some(n), _) => format!(
            "{} major (mode {n})",
            root.down(theory::Degree { num: n, acc: 0 })
        ),
        (None, 0) => "none (not a subset of a major scale)".into(),
        (None, _) => parents.join(", "),
    };
    let pos = match app.position {
        Some(p) => format!("{} of {}", p + 1, fretboard::position_count(s)),
        None => "whole neck".into(),
    };
    let label = Style::new().fg(Color::DarkGray);
    let mut deg_line = vec![Span::styled("Formula  ", label)];
    deg_line.extend(aligned(&degs, Style::new().fg(Color::Yellow)));
    let mut note_line = vec![Span::styled("Notes    ", label)];
    note_line.extend(aligned(&names, Style::new().bold()));
    let text = vec![
        Line::from(vec![
            Span::styled(
                format!("{root} {}", s.name),
                Style::new().fg(Color::Yellow).bold(),
            ),
            Span::raw(if s.aka.is_empty() {
                String::new()
            } else {
                format!("  ({})", s.aka)
            }),
            Span::styled(
                format!(
                    "   {}   {}/{}",
                    s.family.label(),
                    app.scale + 1,
                    SCALES.len()
                ),
                label,
            ),
        ]),
        Line::from(deg_line),
        Line::from(note_line),
        Line::from(Span::styled(s.mood, Style::new().italic())),
        Line::from(vec![
            Span::styled("Tonic chord ", label),
            chord.bold(),
            Span::styled("   Colour ", label),
            s.color.yellow().bold(),
            Span::styled("   Notes of ", label),
            parent.into(),
        ]),
        Line::from(vec![
            Span::styled("Position ", label),
            pos.into(),
            Span::styled("   Tuning ", label),
            app.tuning().name.into(),
            Span::styled("   Tempo ", label),
            format!("{} bpm", app.bpm).into(),
            Span::styled("   Drone ", label),
            if app.drone {
                "on".green().bold()
            } else {
                "off".into()
            },
        ]),
    ];
    f.render_widget(
        Paragraph::new(text).block(Block::bordered().title(" Scale ")),
        info,
    );

    let board = fretboard::build(s, root, app.tuning(), app.frets, app.labels, app.position);
    let block = Block::bordered()
        .title(" Fretboard ")
        .title_bottom(" ←→↑↓ move  Enter/click play ");
    let inner = block.inner(board_area);
    f.render_widget(block, board_area);
    let mut first = app.first_fret;
    let band = app.jam_now();
    let mask = band
        .as_ref()
        .map(|(v, p)| v.chords[p.chord].pc_mask(root.pc()));
    app.hit = draw_board(f, inner, &board, Some(app.cursor), &mut first, mask);
    app.first_fret = first;

    let cur = board.cells[app.cursor.0][app.cursor.1 as usize].as_ref();
    let midi = app.tuning().open[app.cursor.0] + app.cursor.1;
    let under = match cur {
        Some(m) => format!("{} (in scale)", m.label),
        None => format!("{} (not in scale)", ROOTS[midi as usize % 12]),
    };
    let legend_text = vec![
        Line::from(vec![
            " 1 ".white().on_red().bold(),
            " root   ".into(),
            " c ".black().on_yellow().bold(),
            " colour note   ".into(),
            " n ".cyan().bold(),
            " scale note   ".into(),
            "dim".dark_gray(),
            " outside the position".into(),
        ]),
        Line::from(vec![
            Span::styled("Cursor: ", label),
            format!(
                "string {} fret {} = {under}",
                app.tuning().labels[app.cursor.0],
                app.cursor.1
            )
            .into(),
        ]),
        match &band {
            Some((v, p)) => {
                let c = &v.chords[p.chord];
                let beats: String = (0..4)
                    .map(|b| if b == p.beat { '●' } else { '·' })
                    .collect();
                let all: Vec<String> = v.chords.iter().map(|c| c.name(root)).collect();
                Line::from(vec![
                    Span::styled("Band:   ", label),
                    format!(" {} ", c.name(root)).black().on_yellow().bold(),
                    format!(" {}  ", c.numeral()).yellow(),
                    beats.yellow().bold(),
                    Span::styled(format!("   {}   ", all.join(" | ")), label),
                    "underlined".bold().underlined(),
                    " = chord tones".into(),
                ])
            }
            None => Line::from(vec![
                Span::styled("Band:   ", label),
                "j".bold(),
                " starts a backing band in this mode".into(),
            ]),
        },
    ];
    let mut legend_text = legend_text;
    if let Some((v, p)) = &band {
        legend_text.push(Line::from(Span::styled(
            format!("        {}", jam::tip(s, v, p.chord, root)),
            Style::new().italic(),
        )));
    }
    f.render_widget(Paragraph::new(legend_text), legend);
}

fn draw_compare(f: &mut Frame, area: Rect, app: &mut App) {
    let a = &SCALES[app.cmp_a];
    let root = app.root_note();
    let targets = app.cmp_targets();
    let [head, table_area, board_area, legend] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Min(6),
        Constraint::Length(app.tuning().open.len() as u16 + 4),
        Constraint::Length(1),
    ])
    .areas(area);

    let head_text = vec![
        Line::from(vec!["Melody scale: ".dark_gray(), format!("{root} {}", a.name).yellow().bold(), format!("   {}   ", a.formula).into(), a.spell(root).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ").bold()]),
        Line::from("Can I play it over each scale below, from the same root? If not, from which other starting note?".dark_gray()),
    ];
    f.render_widget(
        Paragraph::new(head_text).block(Block::bordered().title(" Compare ")),
        head,
    );

    let rows: Vec<Row> = targets
        .iter()
        .map(|&i| {
            let b = &SCALES[i];
            let r = fit(a, b);
            let (verdict, style) = match (r.fits, r.has_color) {
                (true, true) => (
                    "yes, with colour".to_string(),
                    Style::new().fg(Color::Green).bold(),
                ),
                (true, false) => ("yes, neutral".to_string(), Style::new().fg(Color::Green)),
                (false, _) => (
                    format!(
                        "no: {}",
                        r.clashes
                            .iter()
                            .map(|d| d.to_string())
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                    Style::new().fg(Color::Red),
                ),
            };
            let add = if r.fits {
                r.missing
                    .iter()
                    .map(|d| d.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                "-".into()
            };
            let others: Vec<String> = theory::fitting_offsets(a, b)
                .into_iter()
                .filter(|&o| o != 0)
                .map(|o| {
                    format!(
                        "{} ({})",
                        theory::offset_label(b, o),
                        Note::from_root_index((root.pc() + o) as usize % 12)
                    )
                })
                .collect();
            Row::new(vec![
                Cell::from(format!("{root} {}", b.name)),
                Cell::from(verdict).style(style),
                Cell::from(add),
                Cell::from(if others.is_empty() {
                    "-".into()
                } else {
                    others.join("  ")
                }),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(30),
            Constraint::Length(20),
            Constraint::Length(14),
            Constraint::Min(10),
        ],
    )
    .header(
        Row::new(["Over", "Same root?", "Add", "Also fits starting on"])
            .style(Style::new().fg(Color::Yellow).bold()),
    )
    .row_highlight_style(Style::new().bg(Color::DarkGray).bold())
    .block(Block::bordered());
    f.render_stateful_widget(table, table_area, &mut app.cmp_state);

    let b = &SCALES[app.cmp_b()];
    let board = fretboard::compare(a, b, root, app.tuning(), app.frets, app.labels);
    let block = Block::bordered().title(format!(" {root} {} vs {root} {} ", a.name, b.name));
    let inner = block.inner(board_area);
    f.render_widget(block, board_area);
    let mut first = 0;
    app.hit = draw_board(f, inner, &board, None, &mut first, None);
    let legend_text = Line::from(vec![
        " 1 ".white().on_red().bold(),
        " root  ".into(),
        " n ".green().bold(),
        " in both  ".into(),
        " n ".black().on_magenta().bold(),
        format!(" only in {} (clash)  ", a.name).into(),
        " n ".black().on_blue().bold(),
        format!(" only in {} (missing)", b.name).into(),
    ]);
    f.render_widget(Paragraph::new(legend_text), legend);
}

fn draw_exercises(f: &mut Frame, area: Rect, app: &mut App) {
    let Some(q) = &app.question else { return };
    let hunt = q.hunt.is_some();
    let [head, body] = Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(area);
    let pct = (app.score.0 * 100).checked_div(app.score.1).unwrap_or(0);
    let kinds: Vec<Span> = quiz::Kind::ALL
        .iter()
        .enumerate()
        .flat_map(|(i, k)| {
            let st = if i == app.kind {
                Style::new().fg(Color::Black).bg(Color::Yellow).bold()
            } else {
                Style::new().fg(Color::Gray)
            };
            [Span::styled(format!(" {} ", k.label()), st), Span::raw(" ")]
        })
        .collect();
    let head_text = vec![
        Line::from(kinds),
        Line::from(vec![
            "Level ".dark_gray(),
            app.level.label().bold(),
            "   Score ".dark_gray(),
            format!("{}/{} ({pct}%)", app.score.0, app.score.1).bold(),
            "   Streak ".dark_gray(),
            app.streak.to_string().yellow().bold(),
        ]),
    ];
    f.render_widget(Paragraph::new(head_text), head);

    let mut lines = vec![Line::from(q.prompt.clone().bold()), Line::raw("")];
    for (i, c) in q.choices.iter().enumerate() {
        let letter = (b'a' + i as u8) as char;
        let mut style = Style::new();
        if let Some(ans) = &app.answered {
            if i == q.answer {
                style = style.fg(Color::Green).bold();
            } else if i == app.choice && !ans.correct {
                style = style.fg(Color::Red).crossed_out();
            }
        } else if i == app.choice {
            style = style.bg(Color::DarkGray).bold();
        }
        lines.push(Line::from(Span::styled(format!("  {letter})  {c}"), style)));
    }
    if let Some(ans) = &app.answered {
        lines.push(Line::raw(""));
        lines.push(if ans.correct {
            Line::from("Correct!".green().bold())
        } else {
            Line::from("Not quite.".red().bold())
        });
        lines.push(Line::from(q.explain.clone()));
        lines.push(Line::from("Press Enter for the next question.".dark_gray()));
    } else if q.kind == quiz::Kind::Ear {
        lines.push(Line::raw(""));
        lines.push(Line::from(
            "space: listen again (the chord, then the scale up and down over a drone)".dark_gray(),
        ));
    }

    if hunt {
        let [text, board_area] = Layout::vertical([
            Constraint::Length(lines.len() as u16 + 2),
            Constraint::Length(app.tuning().open.len() as u16 + 4),
        ])
        .areas(body);
        f.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(Block::bordered()),
            text,
        );
        let s = &SCALES[q.scale];
        let board = if app.answered.is_some() {
            fretboard::build(s, q.root, app.tuning(), 12, Labels::Notes, None)
        } else {
            let tuning = app.tuning();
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
        let block = Block::bordered().title(" ←→↑↓ move  space listen  Enter answer ");
        let inner = block.inner(board_area);
        f.render_widget(block, board_area);
        let mut first = 0;
        app.hit = draw_board(f, inner, &board, Some(app.cursor), &mut first, None);
    } else {
        f.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(Block::bordered()),
            body,
        );
    }
}

fn draw_help(f: &mut Frame) {
    let text = "\
Global
  1-4 / Tab      switch tab
  + / -          tempo
  x              stop all sound
  ?              this help (any key closes)
  q / Esc        quit

Fretboard
  ←→↑↓           move the cursor (↑ = higher string)
  Enter / space  play the note under the cursor (or click it)
  r / R          next / previous root
  s / S          next / previous scale
  p / P          next / previous position (fingering box)
  a              play the scale      c  play the tonic chord
  d              drone on the root   l  note names / degrees
  j              jam: a backing band plays the mode's chords
  t              change tuning       f  12 / 24 frets

Compare
  s / S          choose the melody scale (e.g. Egyptian)
  ↑↓             choose the scale to play it over
  Enter          hear both, one after the other

Exercises
  m              change exercise     v  change level
  a-g / Enter    answer              n  skip
  space          listen again";
    let area = f.area();
    let w = 62.min(area.width);
    let h = 35.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    };
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(text).block(
            Block::bordered()
                .title(" Keys ")
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        rect,
    );
}

pub fn run() -> std::io::Result<()> {
    let audio = Audio::new();
    let mut app = App::new(audio);
    let mut terminal = ratatui::init();
    execute!(stdout(), EnableMouseCapture)?;
    let result = (|| -> std::io::Result<()> {
        while !app.quit {
            app.sync_jam();
            terminal.draw(|f| draw(f, &mut app))?;
            // Redraw often enough for the beat to tick while the band plays.
            let wait = if app.jam { 30 } else { 100 };
            if event::poll(Duration::from_millis(wait))? {
                match event::read()? {
                    Event::Key(k) if k.kind == KeyEventKind::Press => app.on_key(k),
                    Event::Mouse(m)
                        if m.kind == MouseEventKind::Down(MouseButton::Left)
                            && matches!(app.tab, Tab::Fretboard | Tab::Exercises) =>
                    {
                        app.on_mouse(m.column, m.row)
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}
