//! The volume over whatever is on the screen: one slider when a key is
//! pressed, all of them when asked. Android's own interface keeps the window
//! (`Loud.java`).

use crate::app::{App, Cx, Ev, Finger, Tip, Ui};
use crate::sys;
use leafy_core::config::Config;
use leafy_core::layout::Rect;
use leafy_core::spring::{tokens, Spring, SpringState};
use leafy_render::Corners;
use leafy_shell::cc;
use leafy_shell::iconfont;
use leafy_render::png::Image;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Material's signs for it.
mod mat {
    pub const CALL: char = '\u{e0b0}';
    pub const RING: char = '\u{e0d1}';
    pub const BELL_RINGS: char = '\u{e7f7}';
    pub const ALARM: char = '\u{e855}';
    pub const BELL: char = '\u{e7f4}';
    pub const BELL_OFF: char = '\u{e7f6}';
    pub const VIBRATE: char = '\u{e62d}';
    pub const VOLUME_OFF: char = '\u{e04f}';
    pub const VOLUME_DOWN: char = '\u{e04d}';
    pub const VOLUME_UP: char = '\u{e050}';
    pub const EXPAND_MORE: char = '\u{e5cf}';
    pub const EXPAND_LESS: char = '\u{e5ce}';
    pub const CHEVRON_LEFT: char = '\u{e314}';
    pub const CHEVRON_RIGHT: char = '\u{e315}';
    pub const SETTINGS: char = '\u{e8b8}';
}

/// From here on a row's number is an app's, with its user number added.
const APPS: i32 = 1_000_000;

const STAY: Duration = Duration::from_millis(2600);
const LONG: Duration = Duration::from_millis(5000);
const CELL: f32 = 56.0;
const LEN: f32 = 220.0;
const GAP: f32 = 10.0;
const PAD: f32 = 10.0;
const BUTTON: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Left,
    Right,
}

struct Row {
    id: i32,
    value: f32,
    shown: SpringState,
    /// The app whose sound it is; without one it is a stream of Android's.
    face: Option<Arc<Image>>,
}

pub struct Volume {
    rows: Vec<Row>,
    side: Side,
    /// How much the card covers.
    cover: f32,
    ringer: i32,
    wide: bool,
    open: SpringState,
    grow: SpringState,
    until: Instant,
    shown: bool,
    drag: Option<usize>,
    own_until: Instant,
    area: Rect,
    scale: f32,
    frame: String,
    animate: bool,
}

struct Shape {
    card: Rect,
    cells: Vec<Rect>,
    /// More or less, the ringer, the settings.
    buttons: [Rect; 3],
}

impl Volume {
    pub fn new() -> Volume {
        let now = Instant::now();
        Volume {
            rows: Vec::new(),
            side: Side::Top,
            cover: 0.4,
            ringer: 2,
            wide: false,
            open: SpringState::at(0.0),
            grow: SpringState::at(0.0),
            until: now,
            shown: false,
            drag: None,
            own_until: now,
            area: Rect::default(),
            scale: 1.0,
            frame: String::new(),
            animate: true,
        }
    }

    /// What the levels are; the first is the one the keys change now.
    fn state(&mut self) {
        let text = sys::ask("state", "").unwrap_or_default();
        let held = self.drag.map(|i| self.rows[i].id);
        let own = Instant::now() < self.own_until;
        let mut rows = Vec::new();
        for l in text.lines() {
            let Some((k, v)) = l.split_once('\t') else { continue };
            match k {
                "side" => self.side = match v { "left" => Side::Left, "right" => Side::Right, _ => Side::Top },
                "glass" => self.cover = v.parse().unwrap_or(0.4),
                "ringer" => self.ringer = v.parse().unwrap_or(2),
                _ => {
                    let (Ok(id), Ok(value)) = (k.parse::<i32>(), v.parse::<f32>()) else { continue };
                    let was = self.rows.iter().find(|r| r.id == id);
                    let value = match was {
                        Some(r) if own || held == Some(id) => r.value,
                        _ => value,
                    };
                    let face = match was {
                        Some(r) => r.face.clone(),
                        None if id >= APPS => sys::picture("face", &(id - APPS).to_string()).map(Arc::new),
                        None => None,
                    };
                    rows.push(Row { id, value, shown: was.map_or(SpringState::at(value), |r| r.shown), face });
                }
            }
        }
        if self.drag.is_some() || self.shown && self.wide {
            // Nothing changes places under the finger.
            let order: Vec<i32> = self.rows.iter().map(|r| r.id).collect();
            rows.sort_by_key(|r| order.iter().position(|o| *o == r.id).unwrap_or(99));
        }
        // As many as the screen has room for.
        let room = if self.side == Side::Top { 7 } else { (((self.area.w / self.scale - 24.0 - 2.0 * PAD + GAP) / (CELL + GAP)) as usize).max(3) };
        rows.truncate(room);
        self.rows = rows;
        self.drag = held.and_then(|h| self.rows.iter().position(|r| r.id == h));
    }

    fn stay(&mut self) {
        self.until = Instant::now() + if self.wide { LONG } else { STAY };
    }

    fn show(&mut self) {
        if !self.shown {
            self.wide = false;
            self.grow.reset_to(0.0);
        }
        self.state();
        self.stay();
        self.animate = Config::load(&leafy_core::paths::config_file()).unwrap_or_default().theme.animations;
        if !self.shown {
            self.rows.iter_mut().for_each(|r| r.shown.reset_to(r.value));
            self.shown = true;
            sys::call("reveal");
        }
    }

    fn shape(&self) -> Shape {
        let s = self.scale;
        let e = self.grow.position.clamp(0.0, 1.1);
        let n = self.rows.len().max(1);
        let (cell, len, gap, pad, b) = (CELL * s, LEN * s, GAP * s, PAD * s, BUTTON * s);
        let more = (n - 1) as f32 * (cell + gap);
        let a = self.area;
        if self.side == Side::Top {
            let w = (a.w - 24.0 * s).min(420.0 * s);
            let card = Rect::new(a.x + (a.w - w) * 0.5, a.y + 8.0 * s, w, pad * 2.0 + cell + e * (more + gap + b));
            let inner = w - pad * 2.0;
            let cells = (0..n)
                .map(|i| {
                    let y = card.y + pad + i as f32 * (cell + gap) * if i == 0 { 1.0 } else { e };
                    Rect::new(card.x + pad, y, inner - if i == 0 { b + gap } else { 0.0 }, cell)
                })
                .collect();
            let y = card.bottom() - pad - b;
            let buttons = [
                Rect::new(card.right() - pad - b, card.y + pad + (cell - b) * 0.5, b, b),
                Rect::new(card.x + pad, y, b, b),
                Rect::new(card.x + pad + b + gap, y, b, b),
            ];
            return Shape { card, cells, buttons };
        }
        let w = pad * 2.0 + cell + e * more;
        let h = pad * 2.0 + len + gap + b;
        let y = a.y + ((a.h - h) * 0.36).max(8.0 * s);
        let x = if self.side == Side::Left { a.x + 12.0 * s } else { a.right() - 12.0 * s - w };
        let card = Rect::new(x, y, w, h);
        // The one the keys change stays at the edge; the others come in from it.
        let column = |i: f32| if self.side == Side::Left { card.x + pad + i * (cell + gap) } else { card.right() - pad - cell - i * (cell + gap) };
        let cells = (0..n).map(|i| Rect::new(column(i as f32 * e), card.y + pad, cell, len)).collect();
        let row = |i: f32| Rect::new(column(i * e) + (cell - b) * 0.5, card.bottom() - pad - b, b, b);
        Shape { card, cells, buttons: [row(0.0), row(1.0), row(2.0)] }
    }

    fn set(&mut self, i: usize, value: f32) {
        self.own_until = Instant::now() + Duration::from_millis(900);
        self.stay();
        let r = &mut self.rows[i];
        crate::feel::along(r.value, value);
        r.value = value;
        r.shown.reset_to(value);
        sys::call_text("act", &format!("set {} {value:.4}", r.id));
    }
}

/// What plays through it.
fn icon(id: i32, v: f32) -> char {
    match id {
        0 => mat::CALL,
        2 => mat::RING,
        4 => mat::ALARM,
        5 => mat::BELL,
        _ if v <= 0.001 => mat::VOLUME_OFF,
        _ if v < 0.5 => mat::VOLUME_DOWN,
        _ => mat::VOLUME_UP,
    }
}

impl App for Volume {
    fn app_id(&self) -> &'static str {
        "leafy-volume"
    }

    fn title(&self) -> String {
        String::new()
    }

    fn size(&self) -> (u32, u32) {
        (412, 420)
    }

    fn canvas(&self, _: f32, _: f32) -> bool {
        true
    }

    fn animating(&self) -> bool {
        self.shown && (self.open.is_moving() || self.grow.is_moving() || self.rows.iter().any(|r| r.shown.is_moving()) || Instant::now() >= self.until)
    }

    fn wakeup(&self) -> Option<Duration> {
        Some(if self.shown { self.until.saturating_duration_since(Instant::now()) } else { Duration::from_secs(3600) })
    }

    fn poll(&mut self) -> bool {
        self.shown && Instant::now() >= self.until
    }

    fn tick(&mut self, dt: f32) {
        if !self.shown {
            return;
        }
        if self.drag.is_some() {
            self.stay();
        }
        let open = if Instant::now() < self.until { 1.0 } else { 0.0 };
        let mut to = |s: &mut SpringState, v: f32, token| {
            if self.animate {
                s.set_target(v);
                s.update(Spring::token(token), dt);
            } else {
                s.reset_to(v);
            }
        };
        to(&mut self.open, open, tokens::SPATIAL_DEFAULT);
        to(&mut self.grow, self.wide as u8 as f32, tokens::SPATIAL_DEFAULT);
        for r in &mut self.rows {
            to(&mut r.shown, r.value, tokens::SPATIAL_FAST);
        }
        if open == 0.0 && self.open.position < 0.01 {
            self.open.reset_to(0.0);
            self.shown = false;
            self.frame.clear();
            sys::call("hideNow");
        }
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        (self.area, self.scale) = (area, ui.scale);
        if !self.shown || self.rows.is_empty() {
            return;
        }
        let s = self.scale;
        let r = ui.theme.roles.clone();
        let l = self.shape();
        let k = self.open.position.clamp(0.0, 1.0);
        let e = self.grow.position.clamp(0.0, 1.0);
        let radius = if ui.theme.sharp { 0.0 } else { 32.0 * s };
        let start = ui.scene.cmds.len();
        let mut glass = leafy_shell::panel_glass(ui.theme, r.container, 0.9);
        glass.opacity = self.cover;
        ui.scene.push_glass(l.card, radius, glass);
        // The others first: the main one lies over them while they come out.
        for i in (0..self.rows.len()).rev() {
            let alpha = if i == 0 { 1.0 } else { ((e - 0.25) / 0.75).clamp(0.0, 1.0) };
            if alpha <= 0.0 {
                continue;
            }
            let row = &self.rows[i];
            let v = row.shown.position.clamp(0.0, 1.0);
            cc::level(ui.scene, ui.text, ui.theme, l.cells[i], v, s, alpha, |scene, text, area, color| match &row.face {
                Some(f) => {
                    let at = scene.cmds.len();
                    let g = 3.0 * s;
                    scene.push_image(Rect::new(area.x - g, area.y - g, area.w + 2.0 * g, area.h + 2.0 * g), area.w * 0.5 + g, f.clone());
                    scene.fade_from(at, alpha);
                }
                None => iconfont::draw_mat(scene, text, area, icon(row.id, row.value), true, color),
            });
        }
        let turn = |a: char, b: char| if self.wide { b } else { a };
        let signs = [
            match self.side {
                Side::Top => turn(mat::EXPAND_MORE, mat::EXPAND_LESS),
                Side::Left => turn(mat::CHEVRON_RIGHT, mat::CHEVRON_LEFT),
                Side::Right => turn(mat::CHEVRON_LEFT, mat::CHEVRON_RIGHT),
            },
            match self.ringer { 0 => mat::BELL_OFF, 1 => mat::VIBRATE, _ => mat::BELL_RINGS },
            mat::SETTINGS,
        ];
        for (i, b) in l.buttons.iter().enumerate() {
            let alpha = if i == 0 { 1.0 } else { ((e - 0.4) / 0.6).clamp(0.0, 1.0) };
            if alpha <= 0.0 {
                continue;
            }
            let lit = i == 1 && self.ringer != 2;
            if i > 0 {
                let fill = if lit { r.primary } else { r.on_surface.with_alpha(0.08) };
                ui.scene.push_solid(*b, b.h * 0.5, fill.with_alpha(fill.a as f32 / 255.0 * alpha));
                leafy_shell::rim(ui.scene, ui.theme, *b, Corners::uniform(b.h * 0.5), alpha);
            }
            let d = 22.0 * s;
            let at = Rect::new(b.x + (b.w - d) * 0.5, b.y + (b.h - d) * 0.5, d, d);
            iconfont::draw_mat(ui.scene, ui.text, at, signs[i], true, if lit { r.on_primary } else { r.on_surface_variant }.with_alpha(alpha));
        }
        let (dx, dy) = match self.side {
            Side::Top => (0.0, (k - 1.0) * 26.0 * s),
            Side::Left => ((k - 1.0) * 40.0 * s, 0.0),
            Side::Right => ((1.0 - k) * 40.0 * s, 0.0),
        };
        if k < 1.0 {
            ui.scene.transform_from(start, (l.card.x + l.card.w * 0.5, l.card.y + l.card.h * 0.5), 1.0, dx, dy);
            ui.scene.fade_from(start, k);
        }
        // The blur behind it and where fingers belong to it.
        let c = l.card;
        let frame = format!("{:.0} {:.0} {:.0} {:.0} {radius:.0} {:.2}", c.x + dx, c.y + dy, c.w, c.h, k);
        if frame != self.frame {
            sys::call_text("frame", &frame);
            self.frame = frame;
        }
    }

    fn finger(&mut self, _: &mut Cx, f: &Finger) {
        if !self.shown {
            return;
        }
        match f.tip {
            Tip::Down => {
                self.stay();
                let l = self.shape();
                if let Some(b) = l.buttons.iter().position(|b| b.contains(f.x, f.y)).filter(|b| *b == 0 || self.wide) {
                    match b {
                        0 => {
                            self.wide = !self.wide;
                            self.stay();
                        }
                        1 => sys::call_text("act", "ringer"),
                        _ => {
                            sys::call_text("act", "settings");
                            self.until = Instant::now();
                        }
                    }
                    return;
                }
                let seen = if self.wide { self.rows.len() } else { 1 };
                if let Some(i) = l.cells.iter().take(seen).position(|c| c.contains(f.x, f.y)) {
                    self.drag = Some(i);
                    self.set(i, cc::slider_value(l.cells[i], f.x, f.y));
                }
            }
            Tip::Move => {
                if let Some(i) = self.drag {
                    let l = self.shape();
                    self.set(i, cc::slider_value(l.cells[i], f.x, f.y));
                }
            }
            Tip::Up | Tip::Cancel => {
                self.drag = None;
                self.stay();
            }
        }
    }

    fn event(&mut self, _: &mut Cx, _: Rect, ev: &Ev) {
        if let Ev::Drop { files, .. } = ev {
            match files.first().and_then(|f| f.to_str()).unwrap_or("") {
                "show" => self.show(),
                "state" if self.shown => self.state(),
                "hide" => self.until = Instant::now(),
                _ => {}
            }
        }
    }
}
