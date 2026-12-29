//! One LeafyUI app in one Android activity.
//!
//! The Android twin of LeafyUI's Wayland host: the same `App` paints the same
//! `Scene` on the CPU and only the parts that changed reach the screen. The
//! window behind the surface is Android's own glass (the wallpaper blurred by
//! SurfaceFlinger), so the background here is a tint, not a picture.
//!
//! Every app has one thread of its own. Java only sends it events; posting a
//! buffer waits for the display, which is what paces animations.

use crate::app::{App, Cursor, Cx, Ev, Finger, Fx, Key, Tip, Ui};
use crate::damage::{damage, shifted, signatures, window_fill, Sig};
use crate::sys::{self, Rect as WinRect, Window};
use leafy_core::layout::Rect;
use leafy_core::theme::Theme;
use leafy_render::software::{each_rows, Canvas};
use leafy_render::{Scene, TextEngine, TextQuad};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

/// Android's touch slop, dp.
const TOUCH_SLOP: f32 = 8.0;
/// A still finger is a long press after this (as `ViewConfiguration`).
const TOUCH_HOLD: Duration = Duration::from_millis(400);
const TOUCH_GLOW: Duration = Duration::from_millis(170);

/// What Java tells an app.
pub enum Msg {
    Surface(Option<Window>),
    /// Surface size, density, and what the bars and the keyboard cover.
    Size { w: i32, h: i32, density: f32, insets: [i32; 4] },
    Touch { id: i32, tip: Tip, x: f32, y: f32 },
    Text(String),
    /// Keysym, Ctrl, Shift.
    Key(u32, bool, bool),
    Back,
    /// Colours, language or a setting changed.
    Look,
    Visible(bool),
    Files(Vec<std::path::PathBuf>),
    /// Something happened that the app's Java half knows of.
    Told(String),
    Quit,
}

/// Windows that stand on the wallpaper; the others have something of their own behind them.
fn filled(id: &str) -> bool {
    !matches!(id, "leafy-keyboard" | "leafy-home" | "leafy-panel" | "leafy-volume" | "leafy-camera" | "leafy-browser" | "leafy-streams" | "leafy-maps" | "leafy-mail")
}

struct Look {
    theme: Theme,
    ui_scale: f32,
    decor: leafy_core::config::DecorConfig,
    bounce: bool,
    stamp: Option<SystemTime>,
    /// Icons made of dots; outlined ones.
    dots: bool,
    line: bool,
    /// The wallpaper, blurred: what the window stands on.
    ground: Option<std::sync::Arc<leafy_render::png::Image>>,
    /// The same, hardly blurred: for the edges of clear glass.
    clear: Option<std::sync::Arc<leafy_render::png::Image>>,
}

impl Look {
    fn load() -> Look {
        let path = leafy_core::paths::config_file();
        let config = leafy_core::config::Config::load(&path).unwrap_or_default();
        let icons = std::fs::read_to_string(&path).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("icon_dots = ").map(|v| if v.trim() == "true" { "dots" } else { "" }))).unwrap_or("");
        leafy_core::i18n::set(leafy_core::i18n::resolve(&config.theme.language));
        leafy_shell::iconfont::set_style(config.theme.icon_style);
        leafy_shell::iconfont::set_filled(config.theme.icon_weight);
        crate::textedit::set_smooth(config.theme.smooth_typing && config.theme.animations);
        leafy_core::spring::set_motion(config.theme.motion, &config.theme.motion_curve, config.theme.motion_speed);
        Look {
            theme: leafy_shell::shell::theme_for(&config, false),
            ui_scale: config.theme.ui_scale.clamp(0.5, 3.0),
            decor: config.decor.clone(),
            bounce: config.input.bounce && config.theme.animations,
            stamp: stamp(),
            dots: icons == "dots",
            line: config.theme.icon_weight != leafy_core::config::IconWeight::Fill && icons != "dots",
            ground: ground("ground.png"),
            clear: ground("ground-clear.png"),
        }
    }
}

fn ground(name: &str) -> Option<std::sync::Arc<leafy_render::png::Image>> {
    std::env::var_os("XDG_CACHE_HOME").and_then(|d| leafy_render::png::load_image(&std::path::Path::new(&d).join(name))).map(std::sync::Arc::new)
}

fn stamp() -> Option<SystemTime> {
    std::fs::metadata(leafy_core::paths::config_file()).and_then(|m| m.modified()).ok()
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Down, not yet a tap, a scroll or a press.
    Pending,
    Press,
    Scroll,
}

#[derive(Clone, Copy)]
struct Touch {
    id: i32,
    start: (f32, f32),
    last: (f32, f32),
    at: Instant,
    mode: Mode,
}

struct Host {
    app: Box<dyn App>,
    look: Look,
    text: TextEngine,
    quads: Vec<TextQuad>,
    scene: Scene,
    canvas: Canvas,
    fx: Fx,
    /// The window on the CPU, where the GPU would not have it.
    window: Option<Window>,
    gpu: Option<crate::gpu::Gpu>,
    size: (i32, i32),
    density: f32,
    insets: [i32; 4],
    hover: Option<(f32, f32)>,
    pressed: bool,
    cursor: Cursor,
    hidden: bool,
    /// A one-line field had the focus when Enter came.
    entered: bool,
    /// How round the screen's corners are.
    round: Option<f32>,
    touch: Option<Touch>,
    /// Fingers on the app's own canvas.
    raw: Vec<(i32, (f32, f32))>,
    glow: Option<Instant>,
    glide: crate::glide::Glide,
    owed: (f32, f32),
    fed: f32,
    stretch: crate::glide::Stretch,
    prev: Vec<Sig>,
    last_frame: Instant,
    running: bool,
    dirty: bool,
    settle: bool,
    visible: bool,
    full: bool,
    keyboard: bool,
    quit: bool,
    /// A tap hit something; what it did is seen in the next picture.
    tapped: bool,
}

static SURFACE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The whole surface, what the system's bars cover too.
pub fn surface() -> Rect {
    let s = SURFACE.load(std::sync::atomic::Ordering::Relaxed);
    Rect::new(0.0, 0.0, (s >> 32) as f32, s as u32 as f32)
}

impl Host {
    fn scale(&self) -> f32 {
        self.density * self.look.ui_scale
    }

    /// The part of the surface no bar and no keyboard covers.
    fn area(&self) -> Rect {
        let [l, t, r, b] = self.insets;
        Rect::new(l as f32, t as f32, (self.size.0 - l - r).max(1) as f32, (self.size.1 - t - b).max(1) as f32)
    }

    fn handle(&mut self, ev: Ev) {
        let area = self.area();
        let scale = self.scale();
        let mut cx = Cx { theme: &self.look.theme, text: &mut self.text, scale, repaint: false, close: false, cursor: Cursor::Default, ctrl: false, shift: false };
        self.app.event(&mut cx, area, &ev);
        let (close, cursor) = (cx.close, cx.cursor);
        self.dirty = true;
        if matches!(ev, Ev::Move(..) | Ev::Down { .. }) {
            self.cursor = cursor;
        }
        if close {
            self.app.closing();
            self.quit = true;
        }
        if self.app.full() != self.full {
            self.full = !self.full;
            sys::call_bool("setFull", self.full);
        }
    }

    fn show_keyboard(&mut self, on: bool) {
        if self.keyboard != on {
            self.keyboard = on;
            sys::call_bool("setKeyboard", on);
        }
    }

    fn finger(&mut self, id: i32, tip: Tip, x: f32, y: f32) {
        let scale = self.scale();
        let mut cx = Cx { theme: &self.look.theme, text: &mut self.text, scale, repaint: false, close: false, cursor: self.cursor, ctrl: false, shift: false };
        self.app.finger(&mut cx, &Finger { id, tip, x, y });
        self.dirty = true;
    }

    fn touched(&mut self, id: i32, tip: Tip, x: f32, y: f32) {
        match tip {
            Tip::Down if self.touch.is_none() && self.app.canvas(x, y) => {
                self.raw.push((id, (x, y)));
                self.finger(id, tip, x, y);
            }
            Tip::Down => self.down(id, (x, y)),
            _ if self.raw.iter().any(|f| f.0 == id) => {
                if tip != Tip::Move {
                    self.raw.retain(|f| f.0 != id);
                }
                self.finger(id, tip, x, y);
            }
            Tip::Move => self.motion(id, (x, y)),
            Tip::Up => self.up(id),
            Tip::Cancel => {
                if self.touch.take().is_some() {
                    self.unlit();
                    self.handle(Ev::Leave);
                }
            }
        }
    }

    fn down(&mut self, id: i32, p: (f32, f32)) {
        if self.touch.is_some() {
            return;
        }
        // A finger that catches moving content presses nothing.
        let mode = if self.glide.moving() { Mode::Scroll } else { Mode::Pending };
        self.glide.stop();
        self.touch = Some(Touch { id, start: p, last: p, at: Instant::now(), mode });
        if mode == Mode::Pending {
            self.glow = None;
            self.hover = Some(p);
            self.pressed = true;
            self.dirty = true;
        }
    }

    fn unlit(&mut self) {
        self.glow = None;
        self.hover = None;
        self.pressed = false;
        self.dirty = true;
    }

    fn press(&mut self) {
        let Some(t) = self.touch.as_mut() else { return };
        t.mode = Mode::Press;
        let (x, y) = t.start;
        self.pressed = true;
        self.handle(Ev::Move(x, y));
        // Where a mouse would show the text cursor there is a text field.
        let text = self.cursor == Cursor::Text;
        self.handle(Ev::Down { x, y, button: crate::app::BTN_LEFT });
        let text = text || self.cursor == Cursor::Text;
        if text {
            // The user may have closed it with Back since.
            self.keyboard = false;
        }
        self.show_keyboard(text);
    }

    fn motion(&mut self, id: i32, p: (f32, f32)) {
        let Some(mut t) = self.touch.filter(|t| t.id == id) else { return };
        let (dx, dy) = (p.0 - t.start.0, p.1 - t.start.1);
        if t.mode == Mode::Pending && dx.hypot(dy) > TOUCH_SLOP * self.scale() {
            if dx.abs() > dy.abs() || self.app.touch_drags() {
                self.press();
                t.mode = Mode::Press;
            } else {
                t.mode = Mode::Scroll;
                self.unlit();
            }
        }
        match t.mode {
            Mode::Press => {
                self.hover = Some(p);
                self.handle(Ev::Move(p.0, p.1));
            }
            Mode::Scroll => {
                let k = 1.0 / (48.0 * self.scale());
                let (sx, sy) = (-(p.0 - t.last.0) * k, -(p.1 - t.last.1) * k);
                if sx != 0.0 || sy != 0.0 {
                    self.scroll(t.start, sx, sy);
                    self.glide.follow(t.start, sx, sy, Instant::now());
                }
            }
            Mode::Pending => {}
        }
        t.last = p;
        self.touch = Some(t);
    }

    fn up(&mut self, id: i32) {
        let Some(t) = self.touch.filter(|t| t.id == id) else { return };
        if t.mode == Mode::Pending {
            crate::kit::HIT.set(false);
            self.press();
        }
        if t.mode == Mode::Scroll {
            self.glide.let_go(Instant::now());
        } else {
            self.handle(Ev::Up { x: t.last.0, y: t.last.1, button: crate::app::BTN_LEFT });
            self.glow = Some((t.at + TOUCH_GLOW).max(Instant::now()));
        }
        self.tapped = t.mode == Mode::Pending && crate::kit::HIT.replace(false);
        self.handle(Ev::Leave);
        self.touch = None;
    }

    /// What the finger feels of what was just painted.
    fn felt(&mut self) {
        let passed = leafy_shell::widgets::PASSED.replace(false);
        let flipped = self.fx.flipped.take();
        if std::mem::take(&mut self.tapped) {
            crate::feel::play(match flipped {
                Some(true) => "on",
                Some(false) => "off",
                None => "tap",
            });
        } else if passed && (self.touch.is_some() || !self.raw.is_empty() || self.app.animating()) {
            crate::feel::step();
        }
    }

    /// Whole pixels only, so a scrolled picture is moved and not repainted.
    fn scroll(&mut self, at: (f32, f32), dx: f32, dy: f32) {
        let px = 48.0 * self.scale();
        let whole = |owed: &mut f32, d: f32| {
            *owed += d * px;
            let w = owed.round();
            *owed -= w;
            w / px
        };
        let (dx, dy) = (whole(&mut self.owed.0, dx), whole(&mut self.owed.1, dy));
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        self.fed += dy;
        let n = (dx.abs().max(dy.abs()) / 0.9).ceil().clamp(1.0, 40.0);
        for _ in 0..n as usize {
            self.handle(Ev::Scroll { x: at.0, y: at.1, dx: dx / n, dy: dy / n });
        }
    }

    /// Long presses and the end of a tap's glow.
    fn timers(&mut self) {
        if let Some(t) = self.touch.filter(|t| t.mode == Mode::Pending && t.at.elapsed() >= TOUCH_HOLD) {
            crate::feel::hold();
            if self.app.holds_menu() {
                let (x, y) = t.start;
                self.touch = Some(Touch { mode: Mode::Scroll, ..t });
                self.unlit();
                self.handle(Ev::Move(x, y));
                self.handle(Ev::Down { x, y, button: crate::app::BTN_RIGHT });
                self.handle(Ev::Up { x, y, button: crate::app::BTN_RIGHT });
            } else {
                self.press();
            }
        }
        if self.glow.is_some_and(|t| t <= Instant::now()) {
            self.unlit();
        }
    }

    /// There is a surface to paint on.
    fn shown(&self) -> bool {
        self.window.is_some() || self.gpu.as_ref().is_some_and(|g| g.ready())
    }

    fn moving(&self) -> bool {
        self.fx.moving() || self.glide.moving() || self.stretch.moving() || crate::textedit::flowing() || self.app.animating()
    }

    fn icons(&mut self) {
        use leafy_shell::iconfont::{FILL, OWN};
        self.text.set_dotted(if self.look.dots { FILL..OWN + 1 } else { 0..0 });
        self.text.unload_font(OWN);
        let _ = self.text.load_font_static(OWN, "More", if self.look.line { include_bytes!("../fonts/MoreLine.ttf") as &[u8] } else { include_bytes!("../fonts/More.ttf") });
    }

    fn message(&mut self, msg: Msg) {
        match msg {
            Msg::Surface(w) => {
                match (self.gpu.as_mut(), w) {
                    (Some(g), w) => g.set_window(w),
                    (None, Some(w)) => match crate::gpu::Gpu::new(w) {
                        Ok(g) => self.gpu = Some(g),
                        Err(w) => {
                            sys::log("no GPU: painting on the CPU");
                            self.window = Some(w);
                        }
                    },
                    (None, None) => self.window = None,
                }
                self.prev.clear();
                self.dirty = true;
            }
            Msg::Size { w, h, density, insets } => {
                if (w, h) != self.size {
                    self.prev.clear();
                }
                (self.size, self.density, self.insets) = ((w, h), density, insets);
                SURFACE.store((w.max(1) as u64) << 32 | h.max(1) as u64, std::sync::atomic::Ordering::Relaxed);
                self.dirty = true;
            }
            Msg::Touch { id, tip, x, y } => self.touched(id, tip, x, y),
            Msg::Text(text) => {
                for c in text.chars() {
                    let key = if c == '\n' {
                        Key { sym: crate::app::sym::RETURN, ..Default::default() }
                    } else {
                        // Latin-1 keysyms are the characters, the rest is
                        // Unicode with a flag.
                        let sym = if (c as u32) < 0x100 { c as u32 } else { 0x0100_0000 | c as u32 };
                        Key { sym, text: c.to_string(), ..Default::default() }
                    };
                    self.handle(Ev::Key(key));
                }
            }
            Msg::Key(sym, ctrl, shift) => {
                self.entered = sym == crate::app::sym::RETURN && crate::kit::FIELD.load(std::sync::atomic::Ordering::Relaxed);
                self.handle(Ev::Key(Key { sym, ctrl, shift, ..Default::default() }));
            }
            Msg::Back => {
                // An app uses Escape to go back; one with nothing left to
                // close leaves its picture as it was, and Back closes it.
                let before = self.picture();
                self.handle(Ev::Key(Key { sym: crate::app::sym::ESCAPE, ..Default::default() }));
                if !self.quit && self.picture() == before {
                    sys::call("leave");
                }
            }
            Msg::Look => {
                self.look = Look::load();
                self.icons();
                self.prev.clear();
                self.dirty = true;
            }
            Msg::Visible(on) => {
                self.visible = on;
                self.dirty |= on;
                if !on {
                    // Android may end a hidden process without a word.
                    self.app.closing();
                }
            }
            Msg::Files(files) => {
                let a = self.area();
                self.handle(Ev::Drop { x: a.x + a.w * 0.5, y: a.y + a.h * 0.5, files });
            }
            Msg::Told(what) => {
                self.app.told(&what);
                self.dirty = true;
            }
            Msg::Quit => {
                self.app.closing();
                self.quit = true;
            }
        }
    }

    fn paint(&mut self) {
        let (w, h) = self.size;
        let area = self.area();
        let scale = self.scale();
        let theme = &self.look.theme;
        self.scene.clear(w as f32, h as f32);
        self.scene.squircle = theme.fx.squircle.max(2.0);
        // (The keyboard is a panel of its own, the home screen has the wallpaper.)
        if filled(self.app.app_id()) {
            if let Some(g) = self.look.ground.clone().filter(|_| self.gpu.is_none()) {
                let (iw, ih) = (g.width as f32, g.height as f32);
                let k = (w as f32 / iw).max(h as f32 / ih);
                self.scene.push_image(Rect::new((w as f32 - iw * k) * 0.5, (h as f32 - ih * k) * 0.5, iw * k, ih * k), 0.0, g);
            }
            self.scene.push_solid(Rect::new(0.0, 0.0, w as f32, h as f32), 0.0, window_fill(theme, &self.look.decor, true));
            // The window is a pane as large as the screen: it bends what is
            // behind it at the screen's own edges, under the bars too.
            if theme.fx.refraction > 0.0 && self.gpu.is_some() {
                let round = *self.round.get_or_insert_with(|| sys::ask("corner", "").and_then(|r| r.parse().ok()).unwrap_or(0.0));
                let mut g = theme.panel_glass(theme.roles.container, 0.96);
                (g.opacity, g.border) = (0.0, 0.0);
                self.scene.push_glass(Rect::new(0.0, 0.0, w as f32, h as f32), round, g);
            }
        }
        let mut ui = Ui { theme, text: &mut self.text, quads: &mut self.quads, scene: &mut self.scene, scale, hover: self.hover, pressed: self.pressed, fx: &mut self.fx };
        crate::kit::HIDDEN.store(false, std::sync::atomic::Ordering::Relaxed);
        crate::kit::FIELD.store(false, std::sync::atomic::Ordering::Relaxed);
        self.app.paint(&mut ui, area);
        let hidden = crate::kit::HIDDEN.load(std::sync::atomic::Ordering::Relaxed);
        if hidden != self.hidden {
            self.hidden = hidden;
            sys::call_bool("fieldDigits", crate::kit::DIGITS.load(std::sync::atomic::Ordering::Relaxed));
            sys::call_bool("fieldHidden", hidden);
        }
        crate::ui::paint_tip(&mut ui, area);
        // Sent, and nothing else is to be written.
        let done = std::mem::take(&mut self.entered) && !crate::kit::FIELD.load(std::sync::atomic::Ordering::Relaxed);
        let panes = self.app.app_id() == "leafy-home" && self.gpu.is_some() && self.look.ground.is_some();
        self.scene.flat_glass_but(panes.then_some(theme.glass_coverage()));
        if done {
            self.show_keyboard(false);
        }
    }

    fn picture(&mut self) -> u64 {
        if self.size.0 <= 0 {
            return 0;
        }
        self.paint();
        crate::damage::digest(&signatures(&self.scene))
    }

    fn draw(&mut self) {
        let (w, h) = self.size;
        if w <= 0 || h <= 0 || !self.shown() {
            return;
        }
        let now = Instant::now();
        let since = now.saturating_duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let dt = if self.running { since.min(0.05) } else { 1.0 / 120.0 };
        self.fx.tick(dt);
        self.app.tick(dt);
        if self.glide.moving() {
            let (dx, dy) = self.glide.step(dt);
            self.scroll(self.glide.at, dx, dy);
        }
        self.paint();
        self.felt();

        let sigs = signatures(&self.scene);
        let resized = self.gpu.is_none() && (self.canvas.width != w as u32 || self.canvas.height != h as u32);
        if resized {
            self.canvas = Canvas::new(w as u32, h as u32);
        }
        let full = [0, 0, w, h];
        let fresh = resized || self.prev.is_empty();
        let shift = if fresh { None } else { shifted(&self.prev, &sigs, w, h) };
        let mut boxes = match &shift {
            _ if fresh => vec![full],
            Some(s) => s.boxes.clone(),
            None => damage(&self.prev, &sigs, w, h),
        };
        self.prev = sigs;

        let fed = std::mem::take(&mut self.fed);
        let was = self.stretch.shown();
        if self.look.bounce && fed != 0.0 {
            let held = self.touch.is_some_and(|t| t.mode == Mode::Scroll);
            let moved: Vec<_> = shift.iter().map(|s| s.region).chain(boxes.iter().copied()).collect();
            if self.stretch.fed(self.glide.at, fed, &moved, held.then_some(48.0 * self.scale()), self.glide.speed_y(), (w, h)) {
                self.glide.stop();
            }
        }
        if was.is_none() && self.stretch.shown().is_some() {
            crate::feel::play("edge");
        }
        self.stretch.tick(dt, self.touch.is_some());
        let stretched = was.or(self.stretch.shown());
        self.dirty = false;
        self.running = self.moving();
        if boxes.is_empty() && shift.is_none() && stretched.is_none() {
            if self.running {
                std::thread::sleep(Duration::from_millis(8));
            }
            return;
        }
        if let Some(gpu) = &mut self.gpu {
            let home = self.app.app_id() == "leafy-home";
            let (theme, k) = (&self.look.theme, self.density * self.look.ui_scale);
            let ground = self.look.ground.clone().filter(|_| filled(self.app.app_id()) || home).map(|image| crate::gpu::Ground {
                image,
                clear: self.look.clear.clone(),
                panes: home,
                fill: if home { theme.roles.container.with_alpha(theme.glass_coverage()) } else { window_fill(theme, &self.look.decor, true) },
                refraction: theme.fx.refraction,
                dispersion: theme.fx.dispersion,
                thickness: theme.fx.thickness * k,
                noise: theme.fx.noise,
            });
            if !gpu.paint(&self.scene, self.text.atlas_mut(), self.stretch.shown(), ground.as_ref()) {
                // The surface is on its way out.
                self.dirty = true;
                std::thread::sleep(Duration::from_millis(16));
            }
            return;
        }
        let size = |b: &[i32; 4]| (b[2] - b[0]) as i64 * (b[3] - b[1]) as i64;
        if boxes.iter().map(size).sum::<i64>() * 2 > w as i64 * h as i64 {
            boxes = vec![full];
        }
        if let Some(s) = &shift {
            self.canvas.shift(s.region, s.by);
        }
        for b in &boxes {
            self.canvas.clip = (*b != full).then_some(*b);
            if *b == full {
                self.canvas.clear();
            } else {
                self.canvas.clear_box(*b);
            }
            self.canvas.paint(&self.scene, self.text.atlas());
        }
        self.canvas.clip = None;
        boxes.extend(shift.map(|s| s.region));
        boxes.extend(stretched.map(|s| s.0));
        let mut dirty = boxes.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or(full);
        dirty = [dirty[0].max(0), dirty[1].max(0), dirty[2].min(w), dirty[3].min(h)];
        self.post(dirty);
    }

    /// Copy what changed into the surface. Android says how much more the
    /// buffer it hands out has missed.
    fn post(&mut self, dirty: [i32; 4]) {
        let (w, h) = self.size;
        let Some(window) = &self.window else { return };
        let mut rect = WinRect { left: dirty[0], top: dirty[1], right: dirty[2], bottom: dirty[3] };
        let Some(mut frame) = window.lock(w, h, &mut rect) else {
            // The surface is on its way out.
            self.dirty = true;
            std::thread::sleep(Duration::from_millis(16));
            return;
        };
        let line = frame.stride as usize * 4;
        let (left, right) = (rect.left.max(0) as usize * 4, rect.right.min(w).min(frame.width) as usize * 4);
        let (top, bottom) = (rect.top.max(0) as usize, rect.bottom.min(h).min(frame.height) as usize);
        let own = w as usize * 4;
        let src = &self.canvas.pixels;
        if left < right && top < bottom {
            let stretch = self.stretch.shown();
            each_rows(&mut frame.pixels()[top * line..bottom * line], line, |first, rows| {
                for (i, row) in rows.chunks_exact_mut(line).enumerate() {
                    let y = top + first + i;
                    // Pulled past its end, the content is drawn out from there.
                    let bent = stretch.filter(|(r, _)| (y as i32) >= r[1] && (y as i32) < r[3]).map(|(r, k)| {
                        let y = y as f32;
                        let at = if k > 0.0 { r[3] as f32 - (r[3] as f32 - y) / (1.0 + k) } else { r[1] as f32 + (y - r[1] as f32) / (1.0 - k) };
                        at.clamp(r[1] as f32, (r[3] - 1) as f32) as usize
                    });
                    let at = bent.unwrap_or(y) * own;
                    for (dst, px) in row[left..right].chunks_exact_mut(4).zip(src[at + left..at + right].chunks_exact(4)) {
                        let a = px[3] as u32;
                        for c in 0..3 {
                            dst[c] = ((px[c] as u32 * a + 127) / 255) as u8;
                        }
                        dst[3] = a as u8;
                    }
                }
            });
        }
        frame.post();
    }

    fn wait(&self) -> Duration {
        if !self.visible || !self.shown() {
            return Duration::from_secs(if self.app.wakeup().is_some() { 1 } else { 3600 });
        }
        if self.dirty || self.settle || self.moving() {
            return Duration::ZERO;
        }
        let mut t = self.app.wakeup().unwrap_or(Duration::from_secs(1)).max(Duration::from_millis(4));
        if let Some(touch) = self.touch.filter(|t| t.mode == Mode::Pending) {
            t = t.min(TOUCH_HOLD.saturating_sub(touch.at.elapsed()));
        }
        if let Some(at) = self.glow {
            t = t.min(at.saturating_duration_since(Instant::now()));
        }
        t
    }
}

pub fn run(app: Box<dyn App>, rx: Receiver<Msg>) {
    let look = Look::load();
    let mut text = TextEngine::new(1024);
    let _ = leafy_shell::fonts::load_defaults(&mut text);
    leafy_shell::iconfont::load(&mut text);
    let mut host = Host {
        app,
        look,
        text,
        quads: Vec::new(),
        scene: Scene::new(),
        canvas: Canvas::new(1, 1),
        fx: Fx::default(),
        window: None,
        gpu: None,
        size: (0, 0),
        density: 1.0,
        insets: [0; 4],
        hover: None,
        pressed: false,
        cursor: Cursor::Default,
        hidden: false,
        entered: false,
        round: None,
        touch: None,
        raw: Vec::new(),
        glow: None,
        glide: Default::default(),
        owed: (0.0, 0.0),
        fed: 0.0,
        stretch: Default::default(),
        prev: Vec::new(),
        last_frame: Instant::now(),
        running: false,
        dirty: true,
        settle: false,
        visible: true,
        full: false,
        keyboard: false,
        quit: false, tapped: false,
    };
    host.icons();
    let mut polled = Instant::now();
    let mut looked = Instant::now();
    while !host.quit {
        match rx.recv_timeout(host.wait()) {
            Ok(msg) => host.message(msg),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Everything that came during the last frame, before the next one.
        while let Ok(msg) = rx.try_recv() {
            host.message(msg);
        }
        host.timers();
        if polled.elapsed() >= host.app.wakeup().unwrap_or(Duration::from_secs(1)) {
            polled = Instant::now();
            host.dirty |= host.app.poll();
        }
        if host.visible && looked.elapsed() >= Duration::from_secs(1) {
            looked = Instant::now();
            if stamp() != host.look.stamp {
                host.message(Msg::Look);
            }
        }
        let moving = host.moving();
        if host.visible && (host.dirty || moving || host.settle) {
            // After the last step of a movement, one more: how it ends.
            host.settle = moving;
            host.draw();
        }
    }
    sys::call("finish");
}
