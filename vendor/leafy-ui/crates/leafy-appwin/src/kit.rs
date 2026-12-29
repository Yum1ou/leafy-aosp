//! Pieces the bigger apps share: what is under the pointer, a scrolled
//! column, one-line fields, option chips, a background command with its
//! output, and a file chooser.

use crate::app::{sym, Cx, Ev, Key, Ui, BTN_LEFT};
use crate::textedit::TextEdit;
use crate::ui::{self, glyph};
use leafy_core::i18n::t;
use leafy_core::layout::Rect;
use leafy_core::Color;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

thread_local! {
    /// Something was found under a finger since the host last looked.
    pub static HIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What was painted where; the last painted is on top.
pub struct Hits<T>(Vec<(Rect, T)>);

impl<T: Clone> Hits<T> {
    pub fn new() -> Self {
        Hits(Vec::new())
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn add(&mut self, r: Rect, what: T) {
        self.0.push((r, what));
    }
    /// The same, but only the part inside `clip` can be hit.
    pub fn add_in(&mut self, r: Rect, clip: Rect, what: T) {
        let (x, y) = (r.x.max(clip.x), r.y.max(clip.y));
        let (w, h) = (r.right().min(clip.right()) - x, r.bottom().min(clip.bottom()) - y);
        if w > 0.0 && h > 0.0 {
            self.0.push((Rect::new(x, y, w, h), what));
        }
    }
    /// Everything of `other`, cut to `clip` (a scrolled part).
    pub fn extend_in(&mut self, other: Hits<T>, clip: Rect) {
        for (r, what) in other.0 {
            self.add_in(r, clip, what);
        }
    }
    pub fn at(&self, x: f32, y: f32) -> Option<T> {
        let hit = self.0.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, w)| w.clone());
        HIT.with(|h| h.set(h.get() | hit.is_some()));
        hit
    }
    pub fn nth(&self, i: usize) -> Option<Rect> {
        self.0.get(i).map(|h| h.0)
    }
    pub fn rect(&self, is: impl Fn(&T) -> bool) -> Option<Rect> {
        self.0.iter().find(|(_, w)| is(w)).map(|(r, _)| *r)
    }
}

/// The longest column on the screen, for pictures of all of it.
#[derive(Clone, Copy, Default)]
pub struct Page {
    pub area: Rect,
    pub at: f32,
    pub max: f32,
    pub want: Option<f32>,
    seen: Option<std::time::Instant>,
}

static PAGE: std::sync::Mutex<Option<Page>> = std::sync::Mutex::new(None);

/// What was drawn a moment ago; `None` when nothing on the screen scrolls.
pub fn page() -> Option<Page> {
    *PAGE.lock().unwrap_or_else(|e| e.into_inner())
}
/// Have the column stand at `want` until told otherwise.
pub fn page_to(want: Option<f32>) {
    let mut p = PAGE.lock().unwrap_or_else(|e| e.into_inner());
    match (p.as_mut(), want) {
        (Some(p), _) => p.want = want,
        (None, _) => {}
    }
}
pub fn page_forget() {
    *PAGE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A column longer than its area: wheel and finger scrolling, a thin bar.
#[derive(Default)]
pub struct Scroll {
    pub at: f32,
    pub area: Rect,
    max: f32,
    held: Option<(f32, f32)>,
    moved: bool,
}

impl Scroll {
    /// Set by painting: the area and the height of everything in it.
    pub fn fit(&mut self, area: Rect, content: f32) {
        self.area = area;
        self.max = (content - area.h).max(0.0);
        self.at = self.at.clamp(0.0, self.max);
        if self.max > 0.0 {
            let mut p = PAGE.lock().unwrap_or_else(|e| e.into_inner());
            let same = p.is_some_and(|p| p.area == area);
            if let Some(want) = p.filter(|_| same).and_then(|p| p.want) {
                self.at = want.clamp(0.0, self.max);
            }
            let old = p.is_none_or(|p| p.want.is_none() && p.seen.is_none_or(|t| t.elapsed().as_millis() > 60));
            if same || old || p.is_some_and(|p| p.want.is_none() && p.area.w * p.area.h < area.w * area.h) {
                *p = Some(Page { area, at: self.at, max: self.max, want: p.filter(|_| same).and_then(|p| p.want), seen: Some(std::time::Instant::now()) });
            }
        }
    }
    pub fn bar(&self, ui: &mut Ui) {
        if self.max > 0.0 {
            let s = ui.scale;
            let h = (self.area.h * self.area.h / (self.area.h + self.max)).max(28.0 * s);
            let y = self.area.y + (self.area.h - h) * self.at / self.max;
            // In the margin beside the column, never over what is in it.
            let x = (self.area.right() + 3.5 * s).min(ui.scene.size.0 - 5.0 * s);
            ui.scene.push_solid(Rect::new(x, y, 3.0 * s, h), 1.5 * s, ui.theme.roles.on_surface_variant.with_alpha(0.4));
        }
    }
    /// Take the event if it scrolls. A press is taken only once it moves, so
    /// ask [`Scroll::dragged`] before acting on a release.
    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> bool {
        match ev {
            Ev::Scroll { x, y, dy, .. } if self.area.contains(*x, *y) => {
                self.at = (self.at + dy * 48.0 * cx.scale).clamp(0.0, self.max);
                cx.redraw();
                true
            }
            Ev::Down { x, y, .. } => {
                self.moved = false;
                self.held = self.area.contains(*x, *y).then_some((*y, self.at));
                false
            }
            Ev::Move(_, y) => {
                let Some((from, at)) = self.held else { return false };
                self.moved |= (*y - from).abs() > 8.0 * cx.scale;
                if self.moved && self.max > 0.0 {
                    self.at = (at - (*y - from)).clamp(0.0, self.max);
                    cx.redraw();
                    return true;
                }
                false
            }
            Ev::Up { .. } => {
                self.held = None;
                false
            }
            _ => false,
        }
    }
    pub fn dragged(&self) -> bool {
        self.moved && self.max > 0.0
    }
}

/// A drum of numbers turned by a finger or the wheel. It slows down by
/// itself and always stops on a number; each one passed is a click.
pub struct Drum {
    n: usize,
    /// Which number is in the middle; it grows past `n` and wraps.
    at: f32,
    area: Rect,
    row: f32,
    /// Finger, where it started, `at` then, whether it moved.
    held: Option<(i32, f32, f32, bool)>,
    /// When it last moved and how fast (numbers a second).
    last: (Option<std::time::Instant>, f32),
    /// Where it is turning to.
    to: Option<f32>,
    told: i32,
}

impl Drum {
    /// Rows seen above and below the middle one.
    const SIDE: i32 = 2;
    pub const ROW: f32 = 46.0;

    pub fn new(n: usize, at: usize) -> Drum {
        Drum { n, at: at as f32, area: Rect::default(), row: 1.0, held: None, last: (None, 0.0), to: None, told: at as i32 }
    }
    /// The number it shows, or is about to stop at.
    pub fn value(&self) -> usize {
        (self.to.unwrap_or(self.at).round() as i32).rem_euclid(self.n as i32) as usize
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.area.contains(x, y)
    }
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    pub fn moving(&self) -> bool {
        self.to.is_some()
    }
    pub fn height(scale: f32) -> f32 {
        Self::ROW * scale * 4.2
    }
    /// Somewhere no finger reaches: it is not on the page now.
    pub fn away(&mut self) {
        self.area = Rect::default();
        self.held = None;
    }

    fn click(&mut self) {
        let now = self.at.round() as i32;
        if now != self.told {
            self.told = now;
            leafy_shell::widgets::PASSED.set(true);
        }
    }

    pub fn finger(&mut self, id: i32, tip: crate::app::Tip, x: f32, y: f32) {
        use crate::app::Tip;
        match tip {
            Tip::Down if self.held.is_none() && self.contains(x, y) => {
                // Caught while it turns: that is not a tap on a number.
                self.held = Some((id, y, self.at, self.to.take().is_some()));
                self.last = (Some(std::time::Instant::now()), 0.0);
            }
            Tip::Move => {
                let Some((_, from, at, moved)) = self.held.filter(|h| h.0 == id) else { return };
                let by = (from - y) / self.row;
                if !moved && by.abs() < 0.15 {
                    return;
                }
                let new = at + by;
                let dt = self.last.0.map_or(0.016, |t| t.elapsed().as_secs_f32()).max(0.001);
                let speed = (new - self.at) / dt;
                self.last = (Some(std::time::Instant::now()), self.last.1 + (speed - self.last.1) * (dt * 30.0).min(0.8));
                self.at = new;
                self.held = Some((id, from, at, true));
                self.click();
            }
            Tip::Up | Tip::Cancel => {
                let Some((_, _, _, moved)) = self.held.take_if(|h| h.0 == id) else { return };
                let resting = self.last.0.is_none_or(|t| t.elapsed() > Duration::from_millis(80));
                self.to = Some(if !moved && tip == Tip::Up {
                    // A number above or below was tapped.
                    self.at.round() + ((y - self.area.y - self.area.h * 0.5) / self.row).round()
                } else if resting {
                    self.at.round()
                } else {
                    (self.at + self.last.1.clamp(-90.0, 90.0) * Self::SLOW).round()
                });
            }
            _ => {}
        }
    }

    /// One notch of a mouse wheel is one number.
    pub fn turn(&mut self, by: f32) {
        self.to = Some((self.to.unwrap_or(self.at) + by).round());
    }

    const SLOW: f32 = 0.28;
    pub fn tick(&mut self, dt: f32) {
        let Some(to) = self.to else { return };
        self.at = to + (self.at - to) * (-dt / Self::SLOW * 1.6).exp();
        if (self.at - to).abs() < 0.004 {
            self.at = to.rem_euclid(self.n as f32);
            self.told = self.at as i32;
            self.to = None;
        } else {
            self.click();
        }
    }

    /// Its numbers only; what is behind them is the caller's.
    pub fn paint(&mut self, ui: &mut Ui, r: Rect, pad: bool) {
        let s = ui.scale;
        (self.area, self.row) = (r, Self::ROW * s);
        let c = ui.theme.roles.clone();
        let near = self.at.round() as i32;
        let radius = r.h * 0.5;
        for i in near - Self::SIDE - 1..=near + Self::SIDE + 1 {
            let turn = (i as f32 - self.at) * self.row / radius;
            if turn.abs() > 1.35 {
                continue;
            }
            let (y, flat) = (r.y + r.h * 0.5 + turn.sin() * radius, turn.cos());
            let mid = (1.0 - (i as f32 - self.at).abs()).clamp(0.0, 1.0);
            let v = i.rem_euclid(self.n as i32);
            let text = if pad { format!("{v:02}") } else { v.to_string() };
            // Whole sizes: each one is its own set of letters.
            let px = (34.0 * (0.62 + 0.38 * flat)).round();
            let color = c.on_surface_variant.mix(c.primary, mid).with_alpha((flat * flat * 0.75 + mid * 0.5).min(1.0));
            ui::label_centered(ui, &text, ui::BOLD, px, Rect::new(r.x, y - self.row * 0.5, r.w, self.row), color);
        }
    }
}

/// Drums side by side on a card, a colon or a unit after each.
pub fn drums(ui: &mut Ui, r: Rect, drums: &mut [Drum], units: Option<&[&str]>) {
    let s = ui.scale;
    let c = ui.theme.roles.clone();
    ui::pane(ui.scene, ui.theme, r, leafy_render::Corners::uniform(28.0 * s), ui.theme.card());
    let n = drums.len();
    let w = ((r.w - 32.0 * s) / n as f32).min(120.0 * s);
    let x = r.x + (r.w - w * n as f32) * 0.5;
    let mid = Rect::new(x - 4.0 * s, r.y + (r.h - 48.0 * s) * 0.5, w * n as f32 + 8.0 * s, 48.0 * s);
    ui::pane(ui.scene, ui.theme, mid, leafy_render::Corners::uniform(18.0 * s), ui.theme.control());
    for (i, d) in drums.iter_mut().enumerate() {
        let at = Rect::new(x + i as f32 * w, r.y, w, r.h);
        if let Some(units) = units {
            let uw = text_width(ui, units[i], ui::REGULAR, 13.0);
            let end = at.right() - uw - 8.0 * s;
            d.paint(ui, Rect::new(at.x, at.y, end - at.x, at.h), false);
            ui::label(ui, units[i], ui::REGULAR, 13.0, end, r.y + r.h * 0.5 + 3.0 * s, c.on_surface_variant, r);
        } else {
            d.paint(ui, at, true);
            if i + 1 < n {
                ui::label_centered(ui, ":", ui::BOLD, 30.0, Rect::new(at.right() - 10.0 * s, mid.y - 2.0 * s, 20.0 * s, mid.h), c.on_surface_variant);
            }
        }
    }
}

/// Whether a window is as narrow as a phone.
pub fn narrow(area: Rect, scale: f32) -> bool {
    area.w < 600.0 * scale
}

/// A row of tools longer than a phone is wide, moved by a finger.
#[derive(Default)]
pub struct Strip {
    at: f32,
    area: Rect,
    max: f32,
    held: Option<(f32, f32, f32)>,
    moved: bool,
}

/// What a [`Strip`] did with an event.
pub enum Swipe {
    Not,
    Took,
    /// A press that did not move: only now is it certain what was meant.
    Tap(f32, f32),
}

impl Strip {
    /// Where painting starts.
    pub fn start(&mut self, area: Rect) -> f32 {
        self.area = area;
        area.x + 10.0 - self.at
    }
    /// `end`: where it ended; `from`: the first command painted.
    pub fn finish(&mut self, ui: &mut Ui, from: usize, end: f32) {
        self.max = (end + self.at - self.area.right() + 14.0).max(0.0);
        self.at = self.at.clamp(0.0, self.max);
        ui.scene.clip_from(from, self.area);
    }
    /// Not on a phone: nothing to move.
    pub fn none(&mut self) {
        *self = Strip::default();
    }
    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> Swipe {
        match ev {
            Ev::Down { x, y, button } if *button == BTN_LEFT && self.area.contains(*x, *y) => {
                (self.held, self.moved) = (Some((*x, *y, self.at)), false);
                Swipe::Took
            }
            Ev::Scroll { x, y, dx, dy } if self.area.contains(*x, *y) => {
                self.at = (self.at + (dx + dy) * 48.0 * cx.scale).clamp(0.0, self.max);
                cx.redraw();
                Swipe::Took
            }
            Ev::Move(x, _) => {
                let Some((from, _, at)) = self.held else { return Swipe::Not };
                self.moved |= (x - from).abs() > 8.0 * cx.scale;
                if self.moved {
                    self.at = (at - (x - from)).clamp(0.0, self.max);
                }
                cx.redraw();
                Swipe::Took
            }
            Ev::Up { .. } => match self.held.take() {
                Some((x, y, _)) if !self.moved => Swipe::Tap(x, y),
                Some(_) => Swipe::Took,
                None => Swipe::Not,
            },
            Ev::Leave => {
                self.held = None;
                Swipe::Not
            }
            _ => Swipe::Not,
        }
    }
}

/// A one-line field has the focus.
pub static FIELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The secret on the page is a PIN.
pub static DIGITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A field shown as dots has the focus: what is typed there is nobody's to remember.
pub static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A one-line text field in a pill.
pub struct Line {
    pub edit: TextEdit,
    pub focused: bool,
    pub glyph: char,
    pub hint: String,
    /// Shown as dots.
    pub secret: bool,
    rect: Rect,
}

impl Line {
    pub fn new(text: &str, hint: &str, glyph: char) -> Line {
        Line { edit: TextEdit::new(text, false), focused: false, glyph, hint: hint.to_string(), secret: false, rect: Rect::default() }
    }
    pub fn text(&self) -> &str {
        self.edit.text.trim()
    }
    pub fn paint(&mut self, ui: &mut Ui, id: &str, r: Rect) {
        self.paint_joined(ui, id, r, true, true);
    }
    /// A part of a row of fields: round only at the row's ends.
    pub fn paint_joined(&mut self, ui: &mut Ui, id: &str, r: Rect, first: bool, last: bool) {
        self.rect = r;
        let end = |e: bool| if e { r.h * 0.5 } else { 6.0 * ui.scale };
        let (l, e) = (end(first), end(last));
        let inside = ui::field_in(ui, id, r, self.glyph, self.focused, leafy_render::Corners { tl: l, bl: l, tr: e, br: e });
        let color = ui.theme.roles.on_surface;
        if self.focused {
            FIELD.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if self.secret && self.focused {
            HIDDEN.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if self.secret && !self.edit.text.is_empty() {
            let mut dots = TextEdit::new("", false);
            dots.set(&"•".repeat(self.edit.text.chars().count()));
            dots.paint(inside, ui::REGULAR, 15.0 * ui.scale, color, "", self.focused, ui.theme, ui.text, ui.quads, ui.scene, ui.scale);
            return;
        }
        self.edit.paint(inside, ui::REGULAR, 15.0 * ui.scale, color, t(&self.hint), self.focused, ui.theme, ui.text, ui.quads, ui.scene, ui.scale);
    }
    /// It stands at `r`, drawn by somebody else.
    pub fn place(&mut self, r: Rect) {
        self.rect = r;
    }
    /// A press anywhere moves the focus here or away; `true`: it was here.
    pub fn press(&mut self, cx: &mut Cx, x: f32, y: f32) -> bool {
        self.focused = self.rect.contains(x, y);
        if self.focused {
            self.edit.press(cx.text, x, y, cx.shift, false);
        }
        cx.redraw();
        self.focused
    }
    pub fn key(&mut self, cx: &mut Cx, k: &Key) -> bool {
        let took = self.focused && !matches!(k.sym, sym::RETURN | sym::KP_ENTER | sym::ESCAPE | sym::TAB) && self.edit.key(cx.text, k);
        if took {
            cx.redraw();
        }
        took
    }
}

pub fn text_width(ui: &Ui, s: &str, font: u8, px: f32) -> f32 {
    ui.text.measure(s, font, px * ui.scale)
}

/// A small option pill with its left end at `x`; returns its rect.
pub fn chip(ui: &mut Ui, id: &str, x: f32, y: f32, text: &str, on: bool) -> Rect {
    let s = ui.scale;
    let r = Rect::new(x, y, text_width(ui, text, ui::BOLD, 13.0) + 24.0 * s, 32.0 * s);
    let k = ui.press_scale(id, r);
    let hov = ui.hover_mix(id, r);
    let shape = ui.fx.mix(&format!("{id}:on"), if on { 1.0 } else { 0.0 });
    let c = &ui.theme.roles;
    let bg = ui.theme.control().mix(c.container_highest, hov).mix(c.primary, shape);
    let fg = c.on_surface.mix(c.on_primary, shape);
    let d = ui::scaled(r, k);
    leafy_shell::pane(ui.scene, ui.theme, d, leafy_render::Corners::uniform(d.h * (0.5 - 0.2 * shape)), bg);
    ui::label_centered(ui, text, ui::BOLD, 13.0, d, fg);
    r
}

/// A label and its chips, wrapped to `area.w`; returns where the next group
/// starts. Each chip is added to `hits` as `what(i)`.
#[allow(clippy::too_many_arguments)]
pub fn chips<T: Clone>(ui: &mut Ui, hits: &mut Hits<T>, id: &str, area: Rect, y: f32, title: &str, options: &[&str], picked: Option<usize>, what: impl Fn(usize) -> T) -> f32 {
    let s = ui.scale;
    let (mut x, mut y) = (area.x, y);
    if !title.is_empty() {
        ui::label(ui, title, ui::REGULAR, 12.0, x, y + 8.0 * s, ui.theme.roles.on_surface_variant, area);
        y += 22.0 * s;
    }
    for (i, o) in options.iter().enumerate() {
        let w = text_width(ui, o, ui::BOLD, 13.0) + 24.0 * s;
        if x > area.x && x + w > area.right() {
            x = area.x;
            y += 38.0 * s;
        }
        let visible = y + 32.0 * s > area.y && y < area.bottom();
        if visible {
            let r = chip(ui, &format!("{id}:{i}"), x, y, o, picked == Some(i));
            hits.add_in(r, area, what(i));
        }
        x += w + 6.0 * s;
    }
    y + 46.0 * s
}

/// A labelled slider row with its value; the track rect is what to hit.
pub fn slider(ui: &mut Ui, area: Rect, y: f32, title: &str, value: &str, f: f32) -> Rect {
    let s = ui.scale;
    let c = &ui.theme.roles;
    ui::label(ui, title, ui::REGULAR, 13.0, area.x, y + 9.0 * s, c.on_surface, area);
    let w = text_width(ui, value, ui::REGULAR, 13.0);
    ui::label(ui, value, ui::REGULAR, 13.0, area.right() - w, y + 9.0 * s, c.on_surface_variant, area);
    let track = Rect::new(area.x, y + 22.0 * s, area.w, 20.0 * s);
    leafy_shell::widgets::slider(ui.scene, track, f, ui.theme, s);
    track
}

pub fn bar(ui: &mut Ui, r: Rect, f: f32, color: Color) {
    ui.scene.push_solid(r, r.h * 0.5, ui.theme.roles.surface_variant.with_alpha(0.6));
    if f > 0.0 {
        ui.scene.push_solid(Rect::new(r.x, r.y, (r.w * f.min(1.0)).max(r.h), r.h), r.h * 0.5, color);
    }
}

pub enum Out {
    Line(String),
    /// It ended; the exit code (-1: killed).
    End(i32),
}

/// A command running in the background, its output (both streams) line by
/// line. Dropping it stops the command and everything it started.
pub struct Task {
    rx: mpsc::Receiver<Out>,
    pid: i32,
    done: bool,
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn setsid() -> i32;
}

impl Task {
    pub fn start(cmd: &mut Command) -> std::io::Result<Task> {
        use std::os::unix::process::CommandExt;
        let (read, write) = std::io::pipe()?;
        cmd.stdin(Stdio::null()).stdout(write.try_clone()?).stderr(write);
        // SAFETY: `setsid` is async-signal-safe.
        unsafe {
            cmd.pre_exec(|| {
                setsid();
                Ok(())
            });
        }
        let mut child = cmd.spawn()?;
        // The parent's write ends must go, or reading never ends.
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        let pid = child.id() as i32;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = std::io::BufReader::new(read);
            let mut buf = Vec::new();
            while matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
                // Progress meters rewrite their line with carriage returns.
                let text = String::from_utf8_lossy(&buf).into_owned();
                for line in text.split(['\n', '\r']).filter(|l| !l.is_empty()) {
                    let _ = tx.send(Out::Line(line.to_string()));
                }
                buf.clear();
            }
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            let _ = tx.send(Out::End(code));
        });
        Ok(Task { rx, pid, done: false })
    }

    pub fn sh(script: &str, args: &[&str]) -> std::io::Result<Task> {
        Task::start(Command::new("sh").arg("-c").arg(script).arg("sh").args(args))
    }

    pub fn next(&mut self) -> Option<Out> {
        let o = self.rx.try_recv().ok()?;
        self.done |= matches!(o, Out::End(_));
        Some(o)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if !self.done {
            // SAFETY: signals the session the child leads, started above.
            unsafe { kill(-self.pid, 15) };
        }
    }
}

/// Run `f` on a thread; its result arrives on the channel.
pub fn background<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}

pub fn capture(cmd: &mut Command, seconds: u64) -> Option<String> {
    leafy_core::proc::run_capture(cmd, Duration::from_secs(seconds))
}

pub fn has(tool: &str) -> bool {
    leafy_core::proc::on_path(tool)
}

/// "1:05", "1:02:05".
pub fn clock(seconds: f64) -> String {
    let n = seconds.max(0.0).round() as u64;
    if n >= 3600 { format!("{}:{:02}:{:02}", n / 3600, n % 3600 / 60, n % 60) } else { format!("{}:{:02}", n / 60, n % 60) }
}

/// A small fast generator for games (not for secrets).
pub struct Rng(u64);

impl Rng {
    pub fn new() -> Rng {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Rng(t | 1)
    }
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A menu at the pointer: maybe colours, then rows.
pub struct Popup<T> {
    pub rows: Vec<(char, &'static str, T)>,
    colors: Vec<(Color, T)>,
    pub at: (f32, f32),
    since: std::time::Instant,
    hits: Hits<T>,
    card: Rect,
}

pub enum Chosen<T> {
    No,
    Close,
    This(T),
}

impl<T: Clone> Popup<T> {
    pub fn new(x: f32, y: f32, rows: Vec<(char, &'static str, T)>) -> Popup<T> {
        Popup { rows, colors: Vec::new(), at: (x, y), since: std::time::Instant::now(), hits: Hits::new(), card: Rect::default() }
    }

    pub fn colors(x: f32, y: f32, colors: Vec<(Color, T)>) -> Popup<T> {
        Popup { colors, ..Popup::new(x, y, Vec::new()) }
    }

    pub fn moving(&self) -> bool {
        self.since.elapsed() < Duration::from_millis(200)
    }

    pub fn paint(&mut self, ui: &mut Ui, area: Rect) {
        ui::no_tip();
        let s = ui.scale;
        let r = ui.theme.roles.clone();
        self.hits.clear();
        let (rh, gap, sw) = (40.0 * s, 2.0 * s, 36.0 * s);
        let lines = self.colors.len().div_ceil(7) as f32;
        let top = if self.colors.is_empty() { 0.0 } else { lines * sw + 16.0 * s + gap };
        let words = self.rows.iter().map(|row| text_width(ui, t(row.1), ui::REGULAR, 14.0)).fold(0.0, f32::max) + 68.0 * s;
        let w = if self.colors.is_empty() { words } else { words.max(7.0 * sw + 16.0 * s) };
        let h = top + self.rows.len() as f32 * rh - gap;
        let k = 1.0 - (1.0 - (self.since.elapsed().as_secs_f32() / 0.16).min(1.0)).powi(3);
        let x = self.at.0.min(area.right() - w - 8.0 * s).max(area.x);
        let up = self.at.1 + h + 8.0 * s > area.bottom();
        let y = if up { (self.at.1 - h).min(area.bottom() - h - 8.0 * s).max(area.y + 4.0 * s) } else { self.at.1 };
        self.card = Rect::new(x, y, w, h);
        let start = ui.scene.cmds.len();
        ui::menu_shadow(ui, self.card, 20.0 * s);
        let n = self.rows.len() + (top > 0.0) as usize;
        if top > 0.0 {
            ui::pane(ui.scene, ui.theme, Rect::new(x, y, w, top - gap), ui::row_corners(0, n, 20.0 * s, 5.0 * s), r.container_high);
            for (i, (col, what)) in self.colors.iter().enumerate() {
                let q = Rect::new(x + 8.0 * s + (i % 7) as f32 * sw, y + 8.0 * s + (i / 7) as f32 * sw, sw, sw);
                let big = 1.0 + 0.12 * ui.hover_mix(&format!("popup:c{i}"), q);
                let d = ui::scaled(Rect::new(q.x + 5.0 * s, q.y + 5.0 * s, sw - 10.0 * s, sw - 10.0 * s), big);
                ui::pane(ui.scene, ui.theme, d, leafy_render::Corners::uniform(d.h * 0.5), *col);
                self.hits.add(q, what.clone());
            }
        }
        for (i, (ch, text, what)) in self.rows.iter().enumerate() {
            let q = Rect::new(x, y + top + i as f32 * rh, w, rh - gap);
            let lit = ui.hover_mix(&format!("popup:{i}"), q);
            ui::pane(ui.scene, ui.theme, q, ui::row_corners(i + (top > 0.0) as usize, n, 20.0 * s, 5.0 * s), r.container_high.mix(r.on_surface, 0.12 * lit));
            ui::icon(ui, Rect::new(q.x + 8.0 * s, q.y, 28.0 * s, q.h), *ch, 17.0, r.on_surface);
            ui::label(ui, t(text), ui::REGULAR, 14.0, q.x + 44.0 * s, q.y + q.h * 0.5, r.on_surface, q);
            self.hits.add(q, what.clone());
        }
        ui.scene.transform_from(start, (self.at.0, if up { self.card.bottom() } else { y }), 0.92 + 0.08 * k, 0.0, 0.0);
        ui.scene.fade_from(start, k);
    }

    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> Chosen<T> {
        cx.redraw();
        match ev {
            Ev::Down { x, y, .. } if !self.card.contains(*x, *y) => Chosen::Close,
            Ev::Up { x, y, button: BTN_LEFT } => self.hits.at(*x, *y).filter(|_| self.since.elapsed() > Duration::from_millis(120)).map_or(Chosen::No, Chosen::This),
            Ev::Key(k) if k.sym == sym::ESCAPE => Chosen::Close,
            Ev::Move(x, y) => {
                cx.cursor = if self.hits.at(*x, *y).is_some() { crate::app::Cursor::Pointer } else { Default::default() };
                Chosen::No
            }
            _ => Chosen::No,
        }
    }
}

/// A picture of thick lines with round ends, smooth at the edges; one colour
/// a line of points.
pub fn lines(w: usize, h: usize, thick: f32, lines: &[(Vec<(f32, f32)>, Color)]) -> leafy_render::png::Image {
    let mut rgba = vec![0u8; w * h * 4];
    let half = thick * 0.5;
    for (points, c) in lines {
        let mut cover = vec![0f32; w * h];
        for p in points.windows(2) {
            let (a, b) = (p[0], p[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let long = (dx * dx + dy * dy).max(1e-6);
            let out = half + 1.0;
            for y in ((a.1.min(b.1) - out).max(0.0) as usize)..((a.1.max(b.1) + out).max(0.0) as usize + 1).min(h) {
                for x in ((a.0.min(b.0) - out).max(0.0) as usize)..((a.0.max(b.0) + out).max(0.0) as usize + 1).min(w) {
                    let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                    let k = ((px * dx + py * dy) / long).clamp(0.0, 1.0);
                    let d = (px - k * dx).hypot(py - k * dy);
                    let v = &mut cover[y * w + x];
                    *v = v.max((half + 0.5 - d).clamp(0.0, 1.0));
                }
            }
        }
        for (px, v) in rgba.chunks_exact_mut(4).zip(cover).filter(|(_, v)| *v > 0.0) {
            over(px, *c, v);
        }
    }
    leafy_render::png::Image { width: w as u32, height: h as u32, rgba }
}

pub fn over(px: &mut [u8], c: Color, v: f32) {
    let (a, b) = (v * c.a as f32 / 255.0, px[3] as f32 / 255.0);
    let sum = a + b * (1.0 - a);
    for (p, q) in px.iter_mut().zip([c.r, c.g, c.b]) {
        *p = ((q as f32 * a + *p as f32 * b * (1.0 - a)) / sum.max(1e-6)).round() as u8;
    }
    px[3] = (sum * 255.0).round() as u8;
}

/// A ring cut into shares, from the top and clockwise, with thin gaps.
pub fn pie(d: usize, shares: &[(f32, Color)]) -> leafy_render::png::Image {
    use std::f32::consts::TAU;
    let mut rgba = vec![0u8; d * d * 4];
    let r = d as f32 * 0.5;
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % d) as f32 + 0.5 - r, (i / d) as f32 + 0.5 - r);
        let far = x.hypot(y);
        let edge = (r - far).min(far - r * 0.52).clamp(0.0, 1.0);
        if edge <= 0.0 {
            continue;
        }
        let at = (x.atan2(-y) + TAU) % TAU;
        let mut from = 0.0;
        for (share, c) in shares {
            let to = from + share * TAU;
            if at < to || share == &shares[shares.len() - 1].0 && at <= to + 1e-3 {
                let gap = if *share > 0.995 { 1.0 } else { ((at - from).min(to - at) * far - d as f32 * 0.005).clamp(0.0, 1.0) };
                over(px, *c, edge * gap);
                break;
            }
            from = to;
        }
    }
    leafy_render::png::Image { width: d as u32, height: d as u32, rgba }
}

/// Choosing files or a folder, over the window.
pub struct Browse {
    dir: PathBuf,
    /// Extensions shown (lower case); empty: only folders are chosen.
    exts: Vec<&'static str>,
    entries: Vec<(PathBuf, bool)>,
    scroll: Scroll,
    hits: Hits<BrowseHit>,
    title: String,
    /// Saving: the name to save under.
    name: Option<Line>,
}

#[derive(Clone)]
enum BrowseHit {
    Up,
    Entry(usize),
    Take,
    Cancel,
}

pub enum Browsed {
    No,
    Cancel,
    Path(PathBuf),
}

pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "avif", "tiff"];
pub const FILMS: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "m4v", "ts", "flv", "wmv", "mpg", "mpeg"];
pub const SOUNDS: &[&str] = &["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac"];

impl Browse {
    /// `exts` empty: choose a folder; `*`: any file.
    pub fn open(title: &str, dir: &Path, exts: Vec<&'static str>) -> Browse {
        let mut b = Browse { dir: PathBuf::new(), exts, entries: Vec::new(), scroll: Scroll::default(), hits: Hits::new(), title: title.into(), name: None };
        b.go(if dir.is_dir() { dir.to_path_buf() } else { leafy_core::paths::home() });
        b
    }

    pub fn save(title: &str, dir: &Path, name: &str) -> Browse {
        let mut b = Browse::open(title, dir, Vec::new());
        let mut line = Line::new(name, "Name", glyph::PENCIL);
        line.focused = true;
        b.name = Some(line);
        b
    }

    fn go(&mut self, dir: PathBuf) {
        let mut list: Vec<(PathBuf, bool)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| (e.path(), e.path().is_dir()))
            .filter(|(p, d)| *d || self.exts == ["*"] || p.extension().is_some_and(|x| self.exts.contains(&x.to_string_lossy().to_lowercase().as_str())))
            .collect();
        list.sort_by_key(|(p, d)| (!d, p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
        self.entries = list;
        self.dir = dir;
        self.scroll.at = 0.0;
    }

    pub fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        self.hits.clear();
        ui::dim(ui, area, 1.0);
        let (w, h) = ((560.0 * s).min(area.w - 32.0 * s), (560.0 * s).min(area.h - 32.0 * s));
        let card = Rect::new(area.x + (area.w - w) * 0.5, area.y + (area.h - h) * 0.5, w, h);
        let c = ui.theme.roles.clone();
        ui::pane(ui.scene, ui.theme, card, leafy_render::Corners::uniform(ui.theme.r(28.0) * s), c.container_high);
        let x = card.x + 20.0 * s;
        ui::label(ui, t(&self.title), ui::BOLD, 18.0, x, card.y + 30.0 * s, c.on_surface, card);
        let up = Rect::new(x, card.y + 54.0 * s, 36.0 * s, 36.0 * s);
        ui::icon_button(ui, "browse:up", up, glyph::ARROW_UP, false, self.dir.parent().is_some());
        self.hits.add(up, BrowseHit::Up);
        let path = self.dir.display().to_string();
        let path = ui::fit(ui, &path, ui::REGULAR, 13.0, w - 90.0 * s);
        ui::label(ui, &path, ui::REGULAR, 13.0, up.right() + 12.0 * s, up.y + up.h * 0.5, c.on_surface_variant, card);
        let foot = if self.name.is_some() { 116.0 } else { 64.0 } * s;
        let list = Rect::new(card.x + 12.0 * s, card.y + 100.0 * s, w - 24.0 * s, h - 100.0 * s - foot);
        let row_h = 42.0 * s;
        self.scroll.fit(list, self.entries.len() as f32 * row_h);
        let start = ui.scene.cmds.len();
        for (i, (p, dir)) in self.entries.iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as f32 * row_h - self.scroll.at, list.w, row_h);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            if ui.hovered(r) && ui.hovered(list) {
                ui::pane(ui.scene, ui.theme, r, leafy_render::Corners::uniform(r.h * 0.5), ui.theme.control());
            }
            let ic = if *dir { glyph::FOLDER } else { glyph::FILE };
            ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y, 24.0 * s, r.h), ic, 18.0, if *dir { c.primary } else { c.on_surface_variant });
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let name = ui::fit(ui, &name, ui::REGULAR, 14.0, r.w - 60.0 * s);
            ui::label(ui, &name, ui::REGULAR, 14.0, r.x + 44.0 * s, r.y + r.h * 0.5, c.on_surface, list);
            self.hits.add_in(r, list, BrowseHit::Entry(i));
        }
        crate::ui::clip_page(ui, start, list);
        self.scroll.bar(ui);
        if self.entries.is_empty() {
            ui::label_centered(ui, t("Nothing here"), ui::REGULAR, 14.0, Rect::new(list.x, list.y, list.w, 60.0 * s), c.on_surface_variant);
        }
        let by = card.bottom() - 52.0 * s;
        if let Some(n) = self.name.as_mut() {
            n.paint(ui, "browse:name", Rect::new(x, by - 52.0 * s, w - 40.0 * s, 42.0 * s));
        }
        let take = if self.name.is_some() { Some(t("Save")) } else if self.exts.is_empty() { Some(t("Choose this folder")) } else { None };
        let mut right = card.right() - 20.0 * s;
        if let Some(label) = take {
            let bw = text_width(ui, label, ui::BOLD, 14.0) + 40.0 * s;
            let r = Rect::new(right - bw, by, bw, 38.0 * s);
            ui::pill_button(ui, "browse:take", r, None, label, true);
            self.hits.add(r, BrowseHit::Take);
            right = r.x - 8.0 * s;
        }
        let bw = text_width(ui, t("Cancel"), ui::BOLD, 14.0) + 40.0 * s;
        let r = Rect::new(right - bw, by, bw, 38.0 * s);
        ui::pill_button(ui, "browse:cancel", r, None, t("Cancel"), false);
        self.hits.add(r, BrowseHit::Cancel);
    }

    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> Browsed {
        cx.redraw();
        if self.scroll.event(cx, ev) {
            return Browsed::No;
        }
        let taken = |b: &Browse| match &b.name {
            Some(n) if n.text().is_empty() || n.text().contains('/') => Browsed::No,
            Some(n) => Browsed::Path(b.dir.join(n.text())),
            None => Browsed::Path(b.dir.clone()),
        };
        match ev {
            Ev::Down { x, y, button } if *button == BTN_LEFT => {
                if let Some(n) = self.name.as_mut() {
                    n.press(cx, *x, *y);
                }
            }
            Ev::Up { x, y, .. } if !self.scroll.dragged() => match self.hits.at(*x, *y) {
                Some(BrowseHit::Up) => {
                    if let Some(p) = self.dir.parent().map(Path::to_path_buf) {
                        self.go(p);
                    }
                }
                Some(BrowseHit::Entry(i)) => {
                    let (p, dir) = self.entries[i].clone();
                    if !dir {
                        return Browsed::Path(p);
                    }
                    self.go(p);
                }
                Some(BrowseHit::Take) => return taken(self),
                Some(BrowseHit::Cancel) => return Browsed::Cancel,
                None => {}
            },
            Ev::Key(k) => {
                if k.sym == sym::ESCAPE {
                    return Browsed::Cancel;
                }
                if matches!(k.sym, sym::RETURN | sym::KP_ENTER) && (self.name.is_some() || self.exts.is_empty()) {
                    return taken(self);
                }
                if let Some(n) = self.name.as_mut() {
                    n.key(cx, k);
                }
            }
            _ => {}
        }
        Browsed::No
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drum_always_stops_on_a_number() {
        use crate::app::Tip;
        let mut d = Drum::new(60, 58);
        (d.area, d.row) = (Rect::new(0.0, 0.0, 100.0, 200.0), 40.0);
        let rest = |d: &mut Drum| {
            (0..400).for_each(|_| d.tick(0.016));
            assert!(!d.moving());
            d.value()
        };
        // Two rows below the middle: two on, past the end.
        d.finger(1, Tip::Down, 50.0, 178.0);
        d.finger(1, Tip::Up, 50.0, 178.0);
        assert_eq!(rest(&mut d), 0);
        // Pulled down by a bit over one, held still, let go.
        d.finger(1, Tip::Down, 50.0, 100.0);
        d.finger(1, Tip::Move, 50.0, 150.0);
        std::thread::sleep(Duration::from_millis(100));
        d.finger(1, Tip::Up, 50.0, 150.0);
        assert_eq!(rest(&mut d), 59);
        // Another finger does nothing.
        d.finger(1, Tip::Down, 50.0, 100.0);
        d.finger(2, Tip::Move, 50.0, 20.0);
        d.finger(1, Tip::Up, 50.0, 100.0);
        assert_eq!(rest(&mut d), 59);
        d.turn(3.0);
        assert_eq!(d.value(), 2);
    }

    fn finish(mut t: Task) -> (Vec<String>, i32) {
        let mut lines = Vec::new();
        for _ in 0..500 {
            match t.next() {
                Some(Out::Line(l)) => lines.push(l),
                Some(Out::End(c)) => return (lines, c),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        panic!("it never ended");
    }

    #[test]
    fn a_task_gives_its_lines_and_its_code() {
        let (lines, code) = finish(Task::sh("echo a; printf '1%%\\r2%%\\r' >&2; echo \"$1\"; exit 3", &["x y"]).unwrap());
        assert_eq!((lines, code), (vec!["a".into(), "1%".into(), "2%".into(), "x y".into()], 3));
    }

    #[test]
    fn dropping_a_task_stops_what_it_started() {
        let mark = std::env::temp_dir().join(format!("leafy-task-{}", std::process::id()));
        let _ = std::fs::remove_file(&mark);
        let t = Task::sh("(sleep 1; touch \"$1\") & wait", &[&mark.display().to_string()]).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        drop(t);
        std::thread::sleep(Duration::from_millis(1300));
        assert!(!mark.exists());
    }

    #[test]
    fn the_topmost_hit_wins_and_clips() {
        let mut h = Hits::new();
        h.add(Rect::new(0.0, 0.0, 10.0, 10.0), 1);
        h.add_in(Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(5.0, 0.0, 5.0, 10.0), 2);
        assert_eq!((h.at(2.0, 2.0), h.at(7.0, 2.0), h.at(20.0, 2.0)), (Some(1), Some(2), None));
        assert_eq!((clock(65.0), clock(3725.0)), ("1:05".into(), "1:02:05".into()));
    }
}

/// The app's own settings (`appset`); in tests the defaults, never the
/// user's file.
pub fn mine() -> leafy_core::appset::Mine {
    if cfg!(test) { Default::default() } else { leafy_core::appset::read() }
}

/// Write back what was changed inside the app.
pub fn keep(mine: &leafy_core::appset::Mine, now: &[(&str, leafy_core::appset::Change)]) {
    if !cfg!(test) {
        mine.keep(now);
    }
}