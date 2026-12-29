//! The desktop's power menu on the phone: round buttons on glass over
//! whatever is on the screen. Android's own interface keeps the window
//! (`Loud.java`) and does what is asked.

use crate::app::{App, Cx, Ev, Finger, Tip, Ui};
use crate::{g, sys};
use leafy_core::config::Config;
use leafy_core::i18n;
use leafy_core::layout::Rect;
use leafy_core::spring::{tokens, Spring, SpringState};
use leafy_shell::iconfont::glyph;
use leafy_shell::power;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Lock,
    Shot,
    Call,
    Restart,
    Off,
    /// Kinds of a restart.
    System,
    Recovery,
    Loader,
    Shell,
}

impl What {
    fn face(self) -> (char, &'static str) {
        let pl = i18n::is_polish();
        let say = |en, pl_| if pl { pl_ } else { en };
        match self {
            What::Lock => (glyph::LOCK, "Lock"),
            What::Shot => (g::SCREENSHOT_REGION, say("Screenshot", "Zrzut ekranu")),
            What::Call => (g::WARNING, say("Emergency", "Alarmowe")),
            What::Restart => (glyph::ARROW_CLOCKWISE, say("Restart", "Zrestartuj")),
            What::Off => (glyph::POWER, "Shut down"),
            What::System => (glyph::ARROW_CLOCKWISE, "System"),
            What::Recovery => (g::HANDYMAN, "Recovery"),
            What::Loader => (g::TERMINAL, "Bootloader"),
            What::Shell => (g::PALETTE, say("Interface", "Interfejs")),
        }
    }

    fn word(self) -> &'static str {
        match self {
            What::Lock => "lock",
            What::Shot => "shot",
            What::Call => "call",
            What::Restart | What::System => "restart",
            What::Off => "off",
            What::Recovery => "restart recovery",
            What::Loader => "restart bootloader",
            What::Shell => "shell",
        }
    }
}

const FIRST: [What; 5] = [What::Lock, What::Shot, What::Call, What::Restart, What::Off];
const KINDS: [What; 4] = [What::System, What::Recovery, What::Loader, What::Shell];
const STAY: Duration = Duration::from_secs(12);

pub struct PowerMenu {
    items: Vec<What>,
    /// Pressed once; the second press does it.
    armed: Option<What>,
    held: Option<What>,
    locked: bool,
    cover: f32,
    open: SpringState,
    height: SpringState,
    /// The buttons that came with the last change of the list.
    fresh: SpringState,
    shown: bool,
    until: Instant,
    area: Rect,
    scale: f32,
    frame: String,
    animate: bool,
}

struct Shape {
    card: Rect,
    cells: Vec<(What, Rect)>,
}

impl PowerMenu {
    pub fn new() -> PowerMenu {
        PowerMenu {
            items: Vec::new(),
            armed: None,
            held: None,
            locked: true,
            cover: 0.4,
            open: SpringState::at(0.0),
            height: SpringState::at(2.0),
            fresh: SpringState::at(1.0),
            shown: false,
            until: Instant::now(),
            area: Rect::default(),
            scale: 1.0,
            frame: String::new(),
            animate: true,
        }
    }

    fn show(&mut self) {
        let text = sys::ask("state", "").unwrap_or_default();
        let mut call = false;
        for (k, v) in text.lines().filter_map(|l| l.split_once('\t')) {
            match k {
                "glass" => self.cover = v.parse().unwrap_or(0.4),
                "locked" => self.locked = v != "0",
                "call" => call = v == "1",
                _ => {}
            }
        }
        self.items = FIRST.into_iter().filter(|w| call || *w != What::Call).collect();
        (self.armed, self.held) = (None, None);
        self.animate = Config::load(&leafy_core::paths::config_file()).unwrap_or_default().theme.animations;
        self.until = Instant::now() + STAY;
        if !self.shown {
            self.shown = true;
            self.height.reset_to(self.lines());
            self.fresh.reset_to(0.0);
            sys::call("reveal");
        }
    }

    /// How many stand beside each other: three, but four are two and two.
    fn cols(&self) -> usize {
        if self.items.len() == 4 { 2 } else { 3 }
    }

    fn lines(&self) -> f32 {
        self.items.len().div_ceil(self.cols()) as f32
    }

    fn shape(&self) -> Shape {
        let a = self.area;
        // The desktop's sizes, smaller only where they would not fit.
        let s = self.scale * ((a.w - 24.0 * self.scale) / (356.0 * self.scale)).min(1.0);
        let (pad, gap, w, h) = (22.0 * s, 10.0 * s, 104.0 * s, 112.0 * s);
        let tall = pad * 2.0 + self.height.position * (h + gap) - gap;
        let card = Rect::new(a.x + (a.w - 3.0 * w - pad * 2.0) * 0.5, a.y + (a.h - tall) * 0.42, 3.0 * w + pad * 2.0, tall);
        let cols = self.cols();
        let cells = self
            .items
            .iter()
            .enumerate()
            .map(|(i, what)| {
                let (line, col) = (i / cols, i % cols);
                let here = (self.items.len() - line * cols).min(cols) as f32;
                (*what, Rect::new(card.x + (card.w - here * w) * 0.5 + col as f32 * w, card.y + pad + line as f32 * (h + gap), w, h))
            })
            .collect();
        Shape { card, cells }
    }

    fn close(&mut self) {
        self.until = Instant::now();
    }

    fn tap(&mut self, what: What) {
        self.until = Instant::now() + STAY;
        crate::feel::tap();
        match what {
            // Behind the lock there is only the plain one.
            What::Restart if !self.locked => {
                self.items = KINDS.to_vec();
                self.armed = None;
                self.fresh.reset_to(if self.animate { 0.0 } else { 1.0 });
            }
            What::Restart | What::Off if self.armed != Some(what) => self.armed = Some(what),
            _ => {
                sys::call_text("act", what.word());
                self.close();
            }
        }
    }
}

impl App for PowerMenu {
    fn app_id(&self) -> &'static str {
        "leafy-power"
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
        self.shown && (self.open.is_moving() || self.height.is_moving() || self.fresh.is_moving() || Instant::now() >= self.until)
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
        let open = if Instant::now() < self.until { 1.0 } else { 0.0 };
        let lines = self.lines();
        for (s, v, token) in [(&mut self.open, open, tokens::SPATIAL_FAST), (&mut self.height, lines, tokens::SPATIAL_DEFAULT), (&mut self.fresh, 1.0, tokens::SPATIAL_DEFAULT)] {
            if self.animate {
                s.set_target(v);
                s.update(Spring::token(token), dt);
            } else {
                s.reset_to(v);
            }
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
        if !self.shown {
            return;
        }
        let s = self.scale;
        let l = self.shape();
        let k = self.open.position.clamp(0.0, 1.0);
        let radius = if ui.theme.sharp { 0.0 } else { 32.0 * s };
        let start = ui.scene.cmds.len();
        let mut glass = leafy_shell::panel_glass(ui.theme, ui.theme.roles.container, 0.9);
        glass.opacity = self.cover;
        ui.scene.push_glass(l.card, radius, glass);
        let mut quads = Vec::new();
        for (i, (what, cell)) in l.cells.iter().enumerate() {
            // One after another, a little.
            let t = (self.fresh.position * 1.6 - i as f32 * 0.12).clamp(0.0, 1.0);
            let from = ui.scene.cmds.len();
            let hover = ui.fx.mix(&format!("power{what:?}"), (self.held == Some(*what)) as u8 as f32);
            power::paint_round(what.face(), *cell, self.armed == Some(*what), hover, l.card, ui.theme, ui.text, &mut quads, ui.scene, s);
            if t < 1.0 {
                ui.scene.transform_from(from, (cell.x + cell.w * 0.5, cell.y + cell.h * 0.5), 0.8 + 0.2 * t, 0.0, 0.0);
                ui.scene.fade_from(from, t);
            }
        }
        let grow = 0.9 + 0.1 * self.open.position;
        if k < 1.0 {
            ui.scene.transform_from(start, (l.card.x + l.card.w * 0.5, l.card.y + l.card.h * 0.5), grow, 0.0, 0.0);
            ui.scene.fade_from(start, k);
        }
        let c = l.card;
        let g = if k < 1.0 { grow } else { 1.0 };
        let frame = format!("{:.0} {:.0} {:.0} {:.0} {:.0} {k:.2}", c.x + c.w * (1.0 - g) * 0.5, c.y + c.h * (1.0 - g) * 0.5, c.w * g, c.h * g, radius * g);
        if frame != self.frame {
            sys::call_text("frame", &frame);
            self.frame = frame;
        }
    }

    fn finger(&mut self, _: &mut Cx, f: &Finger) {
        if !self.shown {
            return;
        }
        let l = self.shape();
        let at = l.cells.iter().find(|(_, r)| r.contains(f.x, f.y)).map(|c| c.0);
        match f.tip {
            Tip::Down => {
                self.held = at;
                if !l.card.contains(f.x, f.y) {
                    self.close();
                }
            }
            Tip::Move => {
                if at != self.held {
                    self.held = None;
                }
            }
            Tip::Up => {
                if let Some(w) = self.held.take() {
                    self.tap(w);
                }
            }
            Tip::Cancel => self.held = None,
        }
    }

    fn event(&mut self, _: &mut Cx, _: Rect, ev: &Ev) {
        if let Ev::Drop { files, .. } = ev {
            match files.first().and_then(|f| f.to_str()).unwrap_or("") {
                "show" => self.show(),
                "hide" => self.close(),
                _ => {}
            }
        }
    }
}
