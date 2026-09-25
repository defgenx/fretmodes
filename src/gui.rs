//! Graphical app (egui): the same four tabs as the TUI, with a drawn fretboard.

use eframe::egui::{
    self, text::LayoutJob, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense,
    Stroke, TextFormat, Vec2,
};

use crate::audio::{self, Audio, Cmd};
use crate::fretboard::{self, Board, Kind, Labels, TUNINGS};
use crate::lessons::LESSONS;
use crate::player;
use crate::quiz::{self, Level, Question, Rng};
use crate::theory::{self, chord_suffix, fit, Note, Scale, ROOTS, SCALES};

const ROOT: Color32 = Color32::from_rgb(229, 72, 77);
const COLOUR: Color32 = Color32::from_rgb(245, 165, 36);
const TONE: Color32 = Color32::from_rgb(61, 183, 196);
const COMMON: Color32 = Color32::from_rgb(70, 167, 88);
const ONLY_A: Color32 = Color32::from_rgb(214, 64, 159);
const ONLY_B: Color32 = Color32::from_rgb(62, 99, 221);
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
}

struct Flash {
    cell: (usize, u8),
    at: f64,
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
            _ => Tab::Fretboard,
        };
        let position = std::env::var("FRETMODES_POS")
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .and_then(|p| p.parse().ok());
        App {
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
            #[cfg(debug_assertions)]
            frames: 0,
        }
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

struct BoardOpts {
    /// Ring drawn around a cell (e.g. the last answer in the hunt).
    mark: Option<(usize, u8)>,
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
        card(ui, |ui| {
            fretboard_ui(ui, &board, self, BoardOpts { mark: None });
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
            fretboard_ui(ui, &board, self, BoardOpts { mark: None });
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
                    if let Some(cell) = fretboard_ui(ui, &board, self, BoardOpts { mark }) {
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
                        self.send(Cmd::Stop);
                        self.drone = false;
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
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    caption(ui, concat!("v", env!("CARGO_PKG_VERSION")));
                });
            });
        });
        match self.tab {
            Tab::Learn => self.learn_tab(ui),
            Tab::Exercises => self.exercises_tab(ui),
            Tab::Fretboard | Tab::Compare => {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.tab == Tab::Fretboard {
                            self.fretboard_tab(ui)
                        } else {
                            self.compare_tab(ui)
                        }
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
