//! The camera: the picture is Android's, everything on it is ours.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{self, Hits, Scroll};
use crate::pocket::{self, l};
use crate::sys;
use crate::ui::{self, BOLD};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Allow,
    Flash,
    Timer,
    Grid,
    Zoom(f32),
    Mode(usize),
    Hdr,
    Raw,
    Pace,
    /// Which of the Pro numbers, by itself again, its slider.
    Pro(usize),
    Auto,
    Dial(Rect),
    Sets,
    Set(usize, u8),
    Nothing,
    Shutter,
    Flip,
    Last,
    Picture,
    Light(Rect),
    Code,
}

/// How each kind of picture is called by the Java side.
const MODES: [&str; 5] = ["night", "portrait", "still", "pro", "movie"];
const PRO: [&str; 4] = ["iso", "time", "near", "white"];

/// The camera's settings: key, name, what it means, the choices; none: a switch. An empty key starts a group.
type Set = (&'static str, [&'static str; 2], [&'static str; 2], &'static [[&'static str; 2]]);
const SETS: [Set; 17] = [
    ("", ["Photos", "Zdjęcia"], ["", ""], &[]),
    ("shape", ["Shape", "Proporcje"], ["", ""], &[["4:3", "4:3"], ["16:9", "16:9"]]),
    ("quality", ["Quality", "Jakość"], ["", ""], &[["Smaller", "Mniejsze"], ["Good", "Dobra"], ["Best", "Najlepsza"]]),
    ("strip", ["Without data about the picture", "Bez danych o zdjęciu"], ["No time, phone or settings inside the file", "W pliku nie ma czasu, modelu telefonu ani ustawień"], &[]),
    ("place", ["Save the place", "Zapisuj miejsce"], ["Where it was taken, inside the file", "Gdzie zrobione, w środku pliku"], &[]),
    ("mirror", ["Selfies as in a mirror", "Selfie jak w lustrze"], ["", ""], &[]),
    ("lamp", ["The screen lights selfies", "Ekran doświetla selfie"], ["When the front camera has no lamp", "Gdy przedni aparat nie ma lampy"], &[]),
    ("", ["Films", "Filmy"], ["", ""], &[]),
    ("size", ["Size", "Rozmiar"], ["", ""], &[["720p", "720p"], ["1080p", "1080p"], ["4K", "4K"]]),
    ("rate", ["Frames a second", "Klatki na sekundę"], ["60 only where the camera can", "60 tylko tam, gdzie aparat potrafi"], &[["30", "30"], ["60", "60"]]),
    ("codec", ["Format", "Format"], ["H.265 takes less space, older devices do not play it", "H.265 zajmuje mniej, starsze urządzenia go nie odtworzą"], &[["H.264", "H.264"], ["H.265", "H.265"]]),
    ("steady", ["Steady picture", "Stabilizacja"], ["", ""], &[]),
    ("voice", ["Sound", "Dźwięk"], ["", ""], &[]),
    ("", ["The camera", "Aparat"], ["", ""], &[]),
    ("sounds", ["Shutter sounds", "Dźwięki migawki"], ["", ""], &[]),
    ("level", ["Level", "Poziomica"], ["", ""], &[]),
    ("grid", ["Grid", "Siatka"], ["The button on top shows it", "Pokazuje ją przycisk u góry"], &[["3×3", "3×3"], ["4×4", "4×4"], ["Golden", "Złota"]]),
];

pub struct Camera {
    ready: bool,
    movie: bool,
    mode: usize,
    hdr: bool,
    raw: bool,
    /// 1 as it is, 10 a time-lapse, 0 slow motion.
    pace: i32,
    /// Raw pictures, slow motion, the ends of the sensor's speed, time and focus.
    has_raw: bool,
    has_slow: bool,
    ends: [(f32, f32); 3],
    /// The Pro numbers; `None` is by itself. Which one the slider moves.
    pro: [Option<f32>; 4],
    dial: usize,
    /// Pictures being made; hold still.
    busy: u32,
    born: Instant,
    hold: bool,
    front: bool,
    /// The settings are open, how far down they are, and what is set.
    sets: bool,
    scroll: Scroll,
    set: std::collections::HashMap<String, u8>,
    lean: f32,
    /// The screen shines until this moment, when the picture is taken.
    glow: Option<Instant>,
    /// Zoom from and to, a flash, how much the light can be moved, two cameras.
    zooms: (f32, f32),
    has_flash: bool,
    lights: i32,
    two: bool,
    zoom: f32,
    flash: i32,
    timer: u32,
    grid: bool,
    light: f32,
    /// When the picture is taken, with the timer.
    due: Option<Instant>,
    filming: Option<Instant>,
    clicked: Instant,
    focus: Option<(f32, f32, Instant)>,
    last: Option<Arc<Image>>,
    trouble: bool,
    /// What a QR code in the picture says; only reading one for another app.
    code: String,
    scan: bool,
    placed: Rect,
    turn: f32,
    turned: f32,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
}

impl Camera {
    pub fn new(at: Option<PathBuf>) -> Camera {
        let ready = !sys::part("may", "").is_empty();
        if !ready {
            sys::part("may", "ask");
        }
        let mut c = Camera {
            ready,
            movie: at.as_deref() == Some(std::path::Path::new("movie")),
            mode: if at.as_deref() == Some(std::path::Path::new("movie")) { 4 } else { 2 },
            hdr: true,
            raw: false,
            pace: 1,
            has_raw: false,
            has_slow: false,
            ends: [(0.0, 0.0); 3],
            pro: [None; 4],
            dial: 0,
            busy: 0,
            born: Instant::now(),
            hold: false,
            front: false,
            sets: false,
            scroll: Scroll::default(),
            set: sys::part("sets", "").lines().filter_map(|l| l.split_once(' ')).filter_map(|(k, v)| Some((k.to_string(), v.parse().ok()?))).collect(),
            lean: 999.0,
            glow: None,
            zooms: (1.0, 1.0),
            has_flash: false,
            lights: 0,
            two: true,
            zoom: 1.0,
            flash: 0,
            timer: 0,
            grid: false,
            light: 0.0,
            due: None,
            filming: None,
            clicked: Instant::now() - Duration::from_secs(9),
            focus: None,
            last: None,
            trouble: false,
            code: String::new(),
            scan: at.as_deref() == Some(std::path::Path::new("scan")),
            placed: Rect::default(),
            turn: 0.0,
            turned: 0.0,
            hits: Hits::new(),
            pressed: None,
        };
        c.newest();
        c
    }

    fn newest(&mut self) {
        self.last = (!sys::part("last", "").is_empty()).then(|| sys::part_image("last", "").map(Arc::new)).flatten();
    }

    fn shutter(&mut self) {
        if self.movie {
            sys::part("film", "");
        } else if self.due.take().is_none() {
            if self.timer > 0 {
                self.due = Some(Instant::now() + Duration::from_secs(self.timer as u64));
            } else {
                self.shoot();
            }
        }
    }

    fn is(&self, key: &str) -> u8 {
        self.set.get(key).copied().unwrap_or(0)
    }

    /// The front camera without a lamp lights the face with the screen.
    fn shines(&self) -> bool {
        self.front && !self.has_flash && !self.movie && self.is("lamp") == 1
    }

    fn shoot(&mut self) {
        if self.shines() && self.flash > 0 {
            sys::part("glow", "1");
            // The camera needs a moment to find the light.
            self.glow = Some(Instant::now() + Duration::from_millis(900));
        } else {
            sys::part("shoot", "");
        }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Sets => self.sets = !self.sets,
            Hit::Set(i, v) => {
                self.set.insert(SETS[i].0.into(), v);
                sys::part("set", &format!("{} {v}", SETS[i].0));
            }
            Hit::Flash if self.shines() => self.flash = (self.flash == 0) as i32 * 2,
            Hit::Allow => drop(sys::part("may", "ask")),
            Hit::Flash => {
                self.flash = (self.flash + 1) % if self.movie { 2 } else { 3 };
                sys::part("flash", &self.flash.to_string());
            }
            Hit::Timer => self.timer = match self.timer { 0 => 3, 3 => 10, _ => 0 },
            Hit::Grid => self.grid = !self.grid,
            Hit::Zoom(z) => {
                self.zoom = z;
                sys::part("zoom", &z.to_string());
            }
            Hit::Hdr => {
                self.hdr = !self.hdr;
                sys::part("hdr", if self.hdr { "1" } else { "0" });
            }
            Hit::Raw => {
                self.raw = !self.raw;
                sys::part("raw", if self.raw { "1" } else { "0" });
            }
            Hit::Pace => {
                self.pace = match self.pace {
                    1 => 10,
                    10 if self.has_slow => 0,
                    _ => 1,
                };
                sys::part("pace", &self.pace.to_string());
            }
            Hit::Pro(i) => self.dial = i,
            Hit::Auto => {
                self.pro[self.dial] = None;
                self.dialled();
            }
            Hit::Mode(m) if m != self.mode && self.filming.is_none() => {
                self.mode = m;
                self.movie = m == 4;
                self.flash = 0;
                self.due = None;
                self.focus = None;
                sys::part("flash", "0");
                sys::part("mode", MODES[m]);
            }
            Hit::Shutter => self.shutter(),
            Hit::Flip if self.filming.is_none() => {
                self.zoom = 1.0;
                self.focus = None;
                sys::part("flip", "");
            }
            Hit::Code => {
                if self.code.contains(':') && !self.code.contains(char::is_whitespace) || self.code.to_uppercase().starts_with("WIFI:") {
                    sys::part("code", "");
                } else {
                    crate::textedit::clipboard_set(&self.code);
                }
            }
            Hit::Last => drop(sys::part("show", "")),
            _ => {}
        }
    }

    /// The number the slider is at, sent on.
    fn dialled(&self) {
        let v = self.pro[self.dial];
        let text = match (self.dial, v) {
            (2, None) => "-1".to_string(),
            (_, None) => "0".into(),
            (3, Some(k)) => format!("{}", 1 + (k * 3.0).round() as i32),
            (i, Some(k)) => self.number(i, k).to_string(),
        };
        sys::part("pro", &format!("{} {text}", PRO[self.dial]));
    }

    /// What `k`, 0…1 along the slider, means.
    fn number(&self, i: usize, k: f32) -> f32 {
        let (a, b) = self.ends[i];
        match i {
            // Equal steps of light, not of numbers; no handheld picture takes minutes.
            0 => a.max(1.0) * (b / a.max(1.0)).powf(k),
            1 => {
                let (a, b) = (a.max(1.0 / 8000.0), b.min(30.0));
                a * (b / a).powf(k)
            }
            // The nearest on the left, the horizon on the right.
            _ => b * (1.0 - k),
        }
    }

    fn told_as(&self, i: usize) -> String {
        let Some(k) = self.pro[i] else { return "auto".into() };
        match i {
            0 => format!("{}", (self.number(0, k) / 10.0).round() as i32 * 10),
            1 => {
                let t = self.number(1, k);
                if t < 0.4 { format!("1/{}", (1.0 / t).round() as i32) } else { format!("{t:.1} s") }
            }
            2 => {
                let d = self.number(2, k);
                if d < 0.1 { "∞".into() } else if d > 1.0 { format!("{} cm", (100.0 / d).round() as i32) } else { format!("{:.1} m", 1.0 / d) }
            }
            _ => [l("lamp", "żarówka"), l("tube", "świetlówka"), l("sun", "słońce"), l("clouds", "chmury")][(k * 3.0).round() as usize].into(),
        }
    }

    /// A glyph that stands upright however the phone is held.
    fn upright(&self, ui: &mut Ui, r: Rect, ch: char, px: f32, ink: Color) {
        let at = ui.scene.cmds.len();
        ui::icon(ui, r, ch, px, ink);
        // Quarter turns have no way through the scene; a dip marks the change.
        let k = 1.0 - ((self.turn - self.turned).abs() / 90.0).min(1.0) * 0.3;
        if k < 1.0 {
            ui.scene.transform_from(at, (r.x + r.w * 0.5, r.y + r.h * 0.5), k, 0.0, 0.0);
        }
    }
}

impl Camera {
    fn settings(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (w, h) = ui.scene.size;
        self.hits.clear();
        ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, c.container);
        self.hits.add(Rect::new(0.0, 0.0, w, h), Hit::Nothing);
        let mut view = area;
        pocket::head(ui, &mut self.hits, &mut view, l("Camera settings", "Ustawienia aparatu"), Some(Hit::Sets), &[]);
        let n = leafy_core::i18n::is_polish() as usize;
        let start = ui.scene.cmds.len();
        let inner = Rect::new(view.x + 20.0 * s, view.y, view.w - 40.0 * s, view.h);
        let mut y = view.y - self.scroll.at;
        let from = y;
        for (i, (key, name, note, picks)) in SETS.iter().enumerate() {
            if key.is_empty() {
                ui::label(ui, name[n], BOLD, 14.0, inner.x, y + 24.0 * s, c.primary, view);
                y += 42.0 * s;
                continue;
            }
            let now = self.is(key);
            let tall = if note[n].is_empty() { 0.0 } else { 18.0 * s };
            if picks.is_empty() {
                let r = Rect::new(inner.x, y, inner.w, 50.0 * s + tall);
                pocket::two(ui, r, r.x, r.right() - 70.0 * s, name[n], note[n], c.on_surface, false, view);
                let b = Rect::new(r.right() - 52.0 * s, r.y + (r.h - 32.0 * s) * 0.5, 52.0 * s, 32.0 * s);
                let on = ui.fx.mix(key, now as f32);
                ui.scene.push_solid(b, b.h * 0.5, c.on_surface.with_alpha(0.16).mix(c.primary, on));
                let d = (18.0 + 6.0 * on) * s;
                let x = b.x + b.h * 0.5 + (b.w - b.h) * on;
                ui.scene.push_solid(Rect::new(x - d * 0.5, b.y + (b.h - d) * 0.5, d, d), d * 0.5, c.on_surface.with_alpha(0.8).mix(c.on_primary, on));
                self.hits.add_in(r, view, Hit::Set(i, 1 - now.min(1)));
                y += r.h;
            } else {
                let r = Rect::new(inner.x, y, inner.w, 34.0 * s + tall);
                pocket::two(ui, r, r.x, r.right(), name[n], note[n], c.on_surface, false, view);
                let names: Vec<&str> = picks.iter().map(|p| p[n]).collect();
                y = kit::chips(ui, &mut self.hits, key, Rect::new(inner.x, view.y, inner.w, view.h), y + r.h + 4.0 * s, "", &names, Some(now as usize), |v| Hit::Set(i, v as u8));
            }
        }
        ui.scene.clip_from(start, view);
        self.scroll.fit(view, y - from + 30.0 * s);
    }
}

impl App for Camera {
    fn app_id(&self) -> &'static str {
        "leafy-camera"
    }
    fn title(&self) -> String {
        l("Camera", "Aparat").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let black = Color::rgb(0, 0, 0);
        let (w, h) = ui.scene.size;
        self.hits.clear();
        self.turned += (self.turn - self.turned) * 0.25;
        if !self.ready {
            pocket::ground(ui, None);
            let r = pocket::empty(ui, area, g::PHOTO_CAMERA, l("The camera needs your permission", "Aparat potrzebuje zgody"), l("Allow", "Zezwól"));
            self.hits.add(r, Hit::Allow);
            return;
        }
        let ratio = if self.movie || self.is("shape") == 1 { 16.0 / 9.0 } else { 4.0 / 3.0 };
        let top = 64.0 * s;
        let tall = (area.w * ratio).min(area.h - top);
        // A film may run under the buttons; a photo stands above them.
        let foot = 214.0 * s;
        let y = if ratio > 1.5 { area.y + (top * 0.0) } else { (area.y + top).min(area.bottom() - foot - tall).max(area.y) };
        let pic = Rect::new(area.x, y.round(), area.w, tall.round());
        if pic != self.placed {
            self.placed = pic;
            sys::part("place", &format!("{} {} {} {}", pic.x as i32, pic.y as i32, pic.right() as i32, pic.bottom() as i32));
        }
        pocket::ground(ui, Some(pic));
        // Between the hinge and a new camera, and as the shutter falls: dark.
        let since = self.clicked.elapsed().as_secs_f32();
        if since < 0.18 {
            ui.scene.push_solid(pic, 0.0, black.with_alpha(0.75 * (1.0 - since / 0.18)));
        }
        self.hits.add(pic, Hit::Picture);
        if self.grid {
            let at: &[f32] = match self.is("grid") { 1 => &[0.25, 0.5, 0.75], 2 => &[0.382, 0.618], _ => &[1.0 / 3.0, 2.0 / 3.0] };
            for k in at {
                ui.scene.push_solid(Rect::new(pic.x + pic.w * k, pic.y, 1.0, pic.h), 0.0, Color::WHITE.with_alpha(0.35));
                ui.scene.push_solid(Rect::new(pic.x, pic.y + pic.h * k, pic.w, 1.0), 0.0, Color::WHITE.with_alpha(0.35));
            }
        }
        if self.is("level") == 1 && self.lean < 900.0 {
            // How far from the nearest quarter turn it is held.
            let off = (self.lean + 405.0).rem_euclid(90.0) - 45.0;
            if off.abs() < 20.0 {
                let level = off.abs() < 0.8;
                let ink = if level { c.primary } else { Color::WHITE.with_alpha(0.8) };
                let side = ((self.lean / 90.0).round() as i32).rem_euclid(2) == 1;
                let a = (-off + if side { 90.0 } else { 0.0 }).to_radians();
                let (cx, cy) = (pic.x + pic.w * 0.5, pic.y + pic.h * 0.5);
                for i in -20..=20 {
                    let (d, t) = (i as f32 * 4.0 * s, if level { 3.0 } else { 2.0 } * s);
                    ui.scene.push_solid(Rect::new(cx + d * a.cos() - t * 0.5, cy + d * a.sin() - t * 0.5, t, t), t * 0.5, ink);
                }
            }
        }
        if self.trouble {
            ui::label_centered(ui, l("The camera is busy", "Aparat jest zajęty"), BOLD, 17.0, pic, Color::WHITE);
        }
        // Where it focuses, with the light beside it.
        if let Some((x, y, t)) = self.focus {
            let age = t.elapsed().as_secs_f32();
            if age < 4.0 {
                let d = (76.0 + 26.0 * (1.0 - (age / 0.22).min(1.0))) * s;
                let r = Rect::new(x - d * 0.5, y - d * 0.5, d, d);
                let a = ((4.0 - age) * 2.0).min(1.0);
                let inner = Rect::new(r.x + 2.0 * s, r.y + 2.0 * s, r.w - 4.0 * s, r.h - 4.0 * s);
                ui.scene.push_ring_corners(r, leafy_render::Corners::uniform(d * 0.3), inner, leafy_render::Corners::uniform(d * 0.3 - 2.0 * s), Color::WHITE.with_alpha(a));
                if self.lights > 0 {
                    let side = if x + 90.0 * s > pic.right() { -66.0 * s } else { 58.0 * s };
                    let bar = Rect::new(x + side - 1.0 * s, y - 60.0 * s, 2.0 * s, 120.0 * s);
                    ui.scene.push_solid(bar, 1.0 * s, Color::WHITE.with_alpha(0.5 * a));
                    let k = Rect::new(bar.x - 13.0 * s, bar.y + bar.h * (0.5 - self.light * 0.5) - 14.0 * s, 28.0 * s, 28.0 * s);
                    ui.scene.push_solid(k, k.w * 0.5, Color::WHITE.with_alpha(a));
                    ui::icon(ui, k, g::LIGHT_MODE, 18.0, black.with_alpha(a));
                    self.hits.add(Rect::new(bar.x - 26.0 * s, bar.y - 20.0 * s, 54.0 * s, 160.0 * s), Hit::Light(bar));
                }
            } else {
                self.focus = None;
            }
        }
        let ink = c.on_surface;
        let plate = c.container.mix(ink, 0.1).with_alpha(0.8);
        let mut button = |me: &mut Camera, ui: &mut Ui, r: Rect, ch: char, on: bool, hit: Hit| {
            let k = ui.press_scale(&format!("b{hit:?}"), r);
            let d = ui::scaled(r, k);
            let m = ui.fx.mix(&format!("o{hit:?}"), on as u8 as f32);
            ui.scene.push_solid(d, d.w * (0.5 - 0.2 * m), plate.mix(c.primary, m));
            me.upright(ui, d, ch, 22.0, ink.mix(c.on_primary, m));
            me.hits.add(r, hit);
        };
        // On top: flash, timer, grid.
        if self.filming.is_none() {
            let mut x = area.x + 14.0 * s;
            let y = area.y + 11.0 * s;
            let d = 44.0 * s;
            if self.has_flash || self.shines() {
                button(self, ui, Rect::new(x, y, d, d), [g::FLASH_OFF, if self.movie { g::FLASH_ON } else { g::FLASH_AUTO }, g::FLASH_ON][self.flash as usize], self.flash > 0, Hit::Flash);
                x += d + 8.0 * s;
            }
            button(self, ui, Rect::new(x, y, d, d), g::SETTINGS, false, Hit::Sets);
            x += d + 8.0 * s;
            if !self.movie {
                button(self, ui, Rect::new(x, y, d, d), g::TIMER, self.timer > 0, Hit::Timer);
                if self.timer > 0 {
                    ui::label(ui, &format!("{} s", self.timer), BOLD, 14.0, x + d + 8.0 * s, y + d * 0.5, ink, area);
                }
            }
            let mut x = area.right() - 14.0 * s - d;
            button(self, ui, Rect::new(x, y, d, d), g::GRID_ON, self.grid, Hit::Grid);
            let word = |me: &mut Camera, ui: &mut Ui, x: &mut f32, t: &str, on: bool, hit: Hit| {
                let w = (kit::text_width(ui, t, BOLD, 13.0) + 26.0 * s).max(d);
                *x -= w + 8.0 * s;
                let b = Rect::new(*x, y, w, d);
                let k = ui.press_scale(t, b);
                let r = ui::scaled(b, k);
                let m = ui.fx.mix(&format!("w{hit:?}"), on as u8 as f32);
                ui.scene.push_solid(r, r.h * (0.5 - 0.2 * m), plate.mix(c.primary, m));
                ui::label_centered(ui, t, BOLD, 13.0, r, ink.mix(c.on_primary, m));
                me.hits.add(b, hit);
            };
            if self.mode == 2 {
                word(self, ui, &mut x, "HDR", self.hdr && !self.raw, Hit::Hdr);
            }
            if self.has_raw && matches!(self.mode, 2 | 3) {
                word(self, ui, &mut x, "RAW", self.raw, Hit::Raw);
            }
            if self.movie {
                let t = match self.pace { 0 => l("Slow", "Zwolnione"), 10 => l("Time-lapse", "Poklatkowy"), _ => "1×" };
                word(self, ui, &mut x, t, self.pace != 1, Hit::Pace);
            }
        }
        if let Some(t) = self.filming {
            let text = kit::clock(t.elapsed().as_secs() as f64);
            let w = kit::text_width(ui, &text, BOLD, 16.0) + 44.0 * s;
            let r = Rect::new(area.x + (area.w - w) * 0.5, area.y + 14.0 * s, w, 36.0 * s);
            ui.scene.push_solid(r, r.h * 0.5, plate);
            let on = t.elapsed().as_millis() % 1000 < 600;
            ui.scene.push_solid(Rect::new(r.x + 14.0 * s, r.y + 13.0 * s, 10.0 * s, 10.0 * s), 5.0 * s, Color::rgb(0xff, 0x4a, 0x4a).with_alpha(if on { 1.0 } else { 0.3 }));
            ui::label(ui, &text, BOLD, 16.0, r.x + 32.0 * s, r.y + r.h * 0.5, ink, r);
        }
        if let Some(t) = self.due {
            let left = t.saturating_duration_since(Instant::now()).as_secs_f32();
            ui::label_centered(ui, &format!("{}", left.ceil() as u32), BOLD, 110.0 + 30.0 * left.fract(), pic, Color::WHITE.with_alpha(0.9));
        }
        if !self.code.is_empty() {
            let wifi = self.code.to_uppercase().starts_with("WIFI:");
            let ch = if wifi { g::PUBLIC } else if self.code.contains("://") { g::OPEN_IN_NEW } else { g::CONTENT_COPY };
            let text = if wifi { l("Join this Wi-Fi", "Połącz z tą siecią Wi-Fi").to_string() } else { self.code.trim_start_matches("https://").replace('\n', " ") };
            let text = ui::fit(ui, &text, BOLD, 14.0, area.w - 130.0 * s);
            let w = kit::text_width(ui, &text, BOLD, 14.0) + 64.0 * s;
            let r = Rect::new(area.x + (area.w - w) * 0.5, area.y + 74.0 * s, w, 44.0 * s);
            ui::pill_button(ui, "code", r, Some(ch), &text, true);
            self.hits.add(r, Hit::Code);
        }
        if self.glow.is_some() {
            ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, Color::rgb(255, 244, 232));
            // The face is seen in the middle all the same.
            return;
        }
        if self.scan {
            ui::label_centered(ui, l("Point at the code", "Wyceluj w kod"), BOLD, 17.0, Rect::new(area.x, area.bottom() - 130.0 * s, area.w, 30.0 * s), ink);
            return;
        }
        // Lenses, over the picture's lower edge.
        let base = area.bottom() - 166.0 * s;
        let mut steps: Vec<f32> = [0.5, 0.6, 1.0, 2.0, 5.0, 10.0].into_iter().filter(|z| *z >= self.zooms.0 - 0.01 && *z <= self.zooms.1 + 0.01).collect();
        if steps.contains(&0.5) {
            steps.retain(|z| *z != 0.6);
        } else if self.zooms.0 < 0.95 && steps.first() == Some(&1.0) {
            steps.insert(0, self.zooms.0);
        }
        if steps.len() > 1 {
            let d = 40.0 * s;
            let near = steps.iter().rposition(|z| *z <= self.zoom + 0.01).unwrap_or(0);
            let all = steps.len() as f32 * (d + 6.0 * s) + 6.0 * s;
            let r = Rect::new(area.x + (area.w - all) * 0.5, base - d - 6.0 * s, all, d + 8.0 * s);
            ui.scene.push_solid(r, r.h * 0.5, plate);
            for (i, z) in steps.iter().enumerate() {
                let b = Rect::new(r.x + 6.0 * s + i as f32 * (d + 6.0 * s), r.y + 4.0 * s, d, d);
                let on = ui.fx.mix(&format!("z{i}"), (i == near) as u8 as f32);
                ui.scene.push_solid(b, d * 0.5, c.primary.with_alpha(on));
                let v = if i == near { self.zoom } else { *z };
                let mut t = format!("{:.1}", v).trim_end_matches(".0").replace('.', if leafy_core::i18n::is_polish() { "," } else { "." });
                if i == near {
                    t.push('×');
                }
                ui::label_centered(ui, &t, BOLD, 12.5, b, ink.mix(c.on_primary, on));
                self.hits.add(b, Hit::Zoom(*z));
            }
        }
        if self.mode == 3 && self.ends[0].1 > 0.0 {
            // The sensor's own numbers, and the slider of the chosen one.
            let r = Rect::new(area.x + 14.0 * s, base - 158.0 * s, area.w - 28.0 * s, 100.0 * s);
            ui.scene.push_solid(r, 24.0 * s, plate);
            let count = if self.ends[2].1 > 0.0 { 4 } else { 3 };
            let w = (r.w - 12.0 * s) / count as f32;
            for (n, i) in [0, 1, 3, 2].into_iter().take(count).enumerate() {
                let b = Rect::new(r.x + 6.0 * s + n as f32 * w, r.y + 6.0 * s, w, 44.0 * s);
                let on = ui.fx.mix(&format!("pro{i}"), (self.dial == i) as u8 as f32);
                ui.scene.push_solid(Rect::new(b.x + 2.0 * s, b.y, b.w - 4.0 * s, b.h), 18.0 * s, c.primary.with_alpha(on));
                let ink = ink.mix(c.on_primary, on);
                let name = ["ISO", l("Time", "Czas"), l("Focus", "Ostrość"), l("White", "Biel")][i];
                ui::label_centered(ui, name, ui::REGULAR, 11.0, Rect::new(b.x, b.y + 4.0 * s, b.w, 16.0 * s), ink.with_alpha(0.8));
                let text = self.told_as(i);
                ui::label_centered(ui, &text, BOLD, 13.0, Rect::new(b.x, b.y + 20.0 * s, b.w, 18.0 * s), ink);
                self.hits.add(b, Hit::Pro(i));
            }
            let own = self.pro[self.dial];
            let a = Rect::new(r.x + 8.0 * s, r.y + 56.0 * s, 36.0 * s, 36.0 * s);
            let on = ui.fx.mix("auto", own.is_none() as u8 as f32);
            ui.scene.push_solid(a, 18.0 * s, ink.with_alpha(0.12).mix(c.primary, on));
            ui::label_centered(ui, "A", BOLD, 14.0, a, ink.mix(c.on_primary, on));
            self.hits.add(a, Hit::Auto);
            let bar = Rect::new(a.right() + 16.0 * s, r.y + 66.0 * s, r.right() - a.right() - 34.0 * s, 16.0 * s);
            let k = ui.fx.mix("dial", own.unwrap_or(0.5));
            let at = bar.x + bar.w * k;
            ui.scene.push_solid(Rect::new(bar.x, bar.y, (at - bar.x - 6.0 * s).max(0.0), bar.h), 8.0 * s, c.primary.with_alpha(if own.is_some() { 1.0 } else { 0.35 }));
            ui.scene.push_solid(Rect::new(at + 6.0 * s, bar.y, (bar.right() - at - 6.0 * s).max(0.0), bar.h), 8.0 * s, ink.with_alpha(0.18));
            ui.scene.push_solid(Rect::new(at - 2.0 * s, bar.y - 8.0 * s, 4.0 * s, bar.h + 16.0 * s), 2.0 * s, ink);
            self.hits.add(Rect::new(bar.x - 12.0 * s, bar.y - 14.0 * s, bar.w + 24.0 * s, bar.h + 28.0 * s), Hit::Dial(bar));
        }
        if self.hold {
            let t = l("Hold still", "Nie ruszaj");
            let w = kit::text_width(ui, t, BOLD, 15.0) + 36.0 * s;
            let r = Rect::new(area.x + (area.w - w) * 0.5, area.y + 74.0 * s, w, 40.0 * s);
            ui.scene.push_solid(r, 20.0 * s, plate);
            ui::label_centered(ui, t, BOLD, 15.0, r, ink);
        }
        // The shutter between the last picture and the other camera.
        let mid = area.x + area.w * 0.5;
        let r = Rect::new(mid - 40.0 * s, base + 14.0 * s, 80.0 * s, 80.0 * s);
        let k = ui.press_scale("shutter", r);
        let d = ui::scaled(r, k);
        let on = ui.fx.mix("movie", self.movie as u8 as f32);
        let stop = ui.fx.mix("stop", self.filming.is_some() as u8 as f32);
        // A full disc; under the finger and while filming it grows corners.
        let held = ((1.0 - k) / 0.08).clamp(0.0, 1.0);
        let dot = ui::scaled(d, 1.0 - 0.22 * stop);
        ui.scene.push_solid(dot, dot.w * (0.5 - 0.2 * held.max(stop)), c.primary.mix(c.error, on));
        self.hits.add(r, Hit::Shutter);
        if self.filming.is_none() {
            let b = Rect::new(mid - 134.0 * s, r.y + 13.0 * s, 54.0 * s, 54.0 * s);
            if let Some(p) = &self.last {
                let k = ui.press_scale("last", b);
                ui.scene.push_image(ui::scaled(b, k), 18.0 * s, p.clone());
                self.hits.add(b, Hit::Last);
            }
            if self.busy > 0 {
                // One on its way: three dots over the last picture.
                ui.scene.push_solid(b, 18.0 * s, black.with_alpha(0.5));
                let t = self.born.elapsed().as_secs_f32() * 5.0;
                for i in 0..3 {
                    let up = (t - i as f32 * 0.9).sin().max(0.0);
                    let d = (6.0 + 2.5 * up) * s;
                    ui.scene.push_solid(Rect::new(b.x + b.w * 0.5 + (i as f32 - 1.0) * 13.0 * s - d * 0.5, b.y + b.h * 0.5 - d * 0.5, d, d), d * 0.5, Color::WHITE.with_alpha(0.55 + 0.45 * up));
                }
            }
            if self.two {
                button(self, ui, Rect::new(mid + 80.0 * s, r.y + 13.0 * s, 54.0 * s, 54.0 * s), g::CAMERASWITCH, false, Hit::Flip);
            }
            // What it takes.
            let names = [l("Night", "Noc"), l("Portrait", "Portret"), l("Photo", "Zdjęcie"), "Pro", l("Video", "Film")];
            let w = ((area.w - 28.0 * s) / 5.0).min(84.0 * s);
            let row = Rect::new(mid - w * 2.5 - 4.0 * s, area.bottom() - 52.0 * s, 5.0 * w + 8.0 * s, 40.0 * s);
            let at = ui.fx.mix("mode", self.mode as f32);
            ui.scene.push_solid(row, row.h * 0.5, ink.with_alpha(0.1));
            ui.scene.push_solid(Rect::new(row.x + 4.0 * s + w * at, row.y + 4.0 * s, w, 32.0 * s), 16.0 * s, c.primary);
            for (i, t) in names.into_iter().enumerate() {
                let b = Rect::new(row.x + 4.0 * s + i as f32 * w, row.y + 4.0 * s, w, 32.0 * s);
                let k = (1.0 - (at - i as f32).abs()).max(0.0);
                ui::label_centered(ui, t, BOLD, 13.0, b, ink.mix(c.on_primary, k));
                self.hits.add(b, Hit::Mode(i));
            }
        }
        if self.sets {
            self.settings(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if self.sets && self.scroll.event(cx, ev) {
            return;
        }
        let slide = |me: &mut Camera, bar: Rect, y: f32| {
            me.light = (1.0 - (y - bar.y) / bar.h * 2.0).clamp(-1.0, 1.0);
            sys::part("light", &((me.light * me.lights as f32).round() as i32).to_string());
            if let Some(f) = &mut me.focus {
                f.2 = Instant::now() - Duration::from_millis(300);
            }
        };
        let turn = |me: &mut Camera, bar: Rect, x: f32| {
            let mut k = ((x - bar.x) / bar.w).clamp(0.0, 1.0);
            if me.dial == 3 {
                k = (k * 3.0).round() / 3.0;
            }
            if me.pro[me.dial] != Some(k) {
                me.pro[me.dial] = Some(k);
                me.dialled();
            }
        };
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if let Some(Hit::Dial(b)) = self.pressed {
                    turn(self, b, *x);
                }
                if let Some(Hit::Light(b)) = self.pressed {
                    slide(self, b, *y);
                }
            }
            Ev::Move(x, y) => {
                if let Some(Hit::Dial(b)) = self.pressed {
                    turn(self, b, *x);
                }
                if let Some(Hit::Light(b)) = self.pressed {
                    slide(self, b, *y);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if self.sets && self.scroll.dragged() {
                    return;
                }
                let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) else { return };
                if h == Hit::Picture {
                    let p = self.placed;
                    self.light = 0.0;
                    self.focus = Some((*x, *y, Instant::now()));
                    sys::part("light", "0");
                    sys::part("focus", &format!("{} {}", (x - p.x) / p.w, (y - p.y) / p.h));
                } else {
                    self.act(h);
                }
            }
            Ev::Leave => self.pressed = None,
            Ev::Key(k) if k.sym == sym::ESCAPE && self.sets => self.sets = false,
            Ev::Key(k) if k.sym == sym::ESCAPE => {
                if self.due.take().is_none() && self.filming.is_some() {
                    self.shutter();
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.clicked.elapsed().as_millis() < 200 || self.focus.is_some_and(|f| f.2.elapsed().as_secs() < 5) || self.due.is_some() || self.glow.is_some() || self.busy > 0 || (self.turn - self.turned).abs() > 1.0
    }
    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.due.is_some() || self.glow.is_some() || self.busy > 0 { 50 } else if self.filming.is_some() { 200 } else { 60_000 }))
    }
    fn poll(&mut self) -> bool {
        if self.due.is_some_and(|t| Instant::now() >= t) {
            self.due = None;
            self.shoot();
        }
        if self.glow.is_some_and(|t| Instant::now() >= t) {
            // Goes dark again when the picture is there.
            if self.busy == 0 && !self.hold {
                sys::part("shoot", "");
                self.glow = Some(Instant::now() + Duration::from_millis(1200));
                self.hold = true;
            } else {
                self.glow = None;
                self.hold = false;
                sys::part("glow", "0");
            }
        }
        self.filming.is_some() || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "allowed" => {
                self.ready = !sys::part("may", "").is_empty() || self.ready;
                sys::part("open", "");
            }
            "ready" => {
                let f: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                if f.len() > 5 {
                    self.zooms = (f[0], f[1]);
                    self.has_flash = f[2] > 0.0;
                    self.lights = f[3] as i32;
                    self.two = f[4] > 0.0;
                    self.front = f[5] > 0.0;
                }
                if f.len() > 12 {
                    self.has_raw = f[6] > 0.0;
                    self.ends = [(f[7], f[8]), (f[9], f[10]), (0.0, f[11])];
                    self.has_slow = f[12] > 0.0;
                }
                (self.trouble, self.ready) = (false, true);
            }
            "zoom" => self.zoom = arg.parse().unwrap_or(1.0),
            "turn" => {
                let t: f32 = arg.parse().unwrap_or(0.0);
                self.turn = if t > 180.0 { t - 360.0 } else { t };
            }
            "click" => self.clicked = Instant::now(),
            "saved" => self.newest(),
            "lean" => self.lean = arg.parse().unwrap_or(999.0),
            "busy" => self.busy = arg.parse().unwrap_or(0),
            "hold" => self.hold = arg == "1",
            "shutter" => self.shutter(),
            "filming" => {
                self.filming = (arg == "1").then(Instant::now);
                if self.filming.is_none() {
                    self.newest();
                }
            }
            "error" | "none" => self.trouble = true,
            "code" => self.code = arg.into(),
            "open" if arg == "scan" => self.scan = true,
            "open" => self.act(Hit::Mode(if arg == "movie" { 4 } else { 2 })),
            _ => {}
        }
    }
}
