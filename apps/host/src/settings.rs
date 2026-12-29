//! Settings of LeafyAOSP. What is on the pages comes from
//! `core/schema/settings.txt`; this only draws it and writes the values down.

use crate::g;
mod about;
mod device;
mod mods;
mod arrange;
mod looks;
mod walls;
mod rules;

use crate::app::{sym, App, Cursor, Cx, Ev, Ui};
use crate::kit::{self, Hits, Line, Scroll};
use crate::sys;
use crate::ui::{self, glyph, BOLD, REGULAR};
use leafy_core::color::{Color, Oklch};
use leafy_core::i18n;
use leafy_core::layout::Rect;
use leafy_core::spring::{BANDS, BAND_HIGH, BAND_LOW, CURVE};
use leafy_render::Corners;
use leafy_schema::{pages, Both, Item, Kind, Setting, Values};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, PartialEq, Debug)]
enum Place {
    Home,
    Page(usize),
    /// Choosing apps for a setting.
    Apps(&'static str),
    /// Typing a PIN for a setting.
    Pin(&'static str),
    /// The page of root, at its first tab.
    Modules,
    /// One of Xposed's modules, one of root's.
    Xposed(String),
    Root(String),
    Rules,
    Rule(usize),
    /// Choosing the app of a rule's word.
    RuleApp(usize),
    /// All apps, and one of them.
    AllApps,
    Walls,
    Looks,
    Arrange,
    About(String),
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    /// The row of clocks.
    Clocks,
    Wall(walls::WallHit),
    Look(looks::LookHit),
    Arrange(arrange::ArrangeHit),
    /// Something that only keeps touches from what lies under it.
    None,
    Back,
    Open(Place),
    Switch(&'static str),
    Pick(&'static str, &'static str),
    Slide(&'static str),
    /// Hue, chroma or lightness of a colour.
    Mix(&'static str, u8),
    Curve(&'static str),
    Bands(&'static str),
    Colour(&'static str, &'static str),
    Field(&'static str),
    Search,
    Do(&'static str),
    App(String),
    Mod(mods::ModHit),
    Phone(device::PhoneHit),
    Rule(rules::RuleHit),
    About(about::AboutHit),
    SavePin(&'static str),
    DropPin(&'static str),
}

struct Installed {
    id: String,
    name: String,
    system: bool,
}

pub struct Settings {
    files: PathBuf,
    v: Values,
    stack: Vec<Place>,
    scrolls: HashMap<String, Scroll>,
    hits: Hits<Hit>,
    fields: HashMap<&'static str, Line>,
    search: Line,
    apps: Vec<Installed>,
    apps_stamp: Option<std::time::SystemTime>,
    mods: mods::Mods,
    device: device::Device,
    held: Option<(Hit, Rect)>,
    pin: [Line; 2],
    /// The typed words of the rule that is open, and how tall its cards are.
    words: HashMap<usize, Line>,
    rule_tall: [f32; 2],
    about: about::About,
    walls: walls::Walls,
    looks: looks::Looks,
    arrange: arrange::Arrange,
    /// The clocks on the wallpaper of now, and those being drawn.
    clocks: Vec<std::sync::Arc<leafy_render::png::Image>>,
    update_stamp: Option<std::time::SystemTime>,
    /// The row of clocks under a finger, and where it stood when last painted:
    /// which is in the middle, how far apart they are, how many.
    strip: Option<Strip>,
    strip_at: (f32, f32, usize),
    clocks_coming: Option<std::sync::mpsc::Receiver<Vec<leafy_render::png::Image>>>,
    note: &'static str,
}

const SWATCHES: [&str; 12] = ["#e57373", "#f0885a", "#e0a63a", "#9dbb4b", "#4fae7b", "#3fb0ac", "#4aa3df", "#7c9cff", "#9a86f0", "#c178de", "#e57ab0", "#8d9199"];

fn polish() -> bool {
    i18n::is_polish()
}

fn say(b: Both) -> &'static str {
    if polish() { b.1 } else { b.0 }
}

const LOCK: char = '\u{e2fa}';

/// The schema's names (Material Symbols) in LeafyUI's own icon font.
/// The row of clocks dragged by a finger.
#[derive(Clone, Copy)]
struct Strip {
    start: f32,
    x: f32,
    from: f32,
    speed: f32,
    at: std::time::Instant,
}

/// How tall a clock's picture is.
const CLOCK: f32 = 230.0;

fn icon_of(name: &str) -> char {
    match name {
        "palette" => '\u{e6c8}',
        "wallpaper" => '\u{e2ca}',
        "update" => '\u{e094}',
        "blur_on" => '\u{e6a2}',
        "animation" => '\u{e802}',
        "signal_cellular_alt" => '\u{e4ea}',
        "gesture" => '\u{ec92}',
        "tune" => '\u{e434}',
        "lock" => LOCK,
        "home" => '\u{e2c6}',
        "shield" => '\u{e288}',
        "bolt" => '\u{e2de}',
        "volume_up" => '\u{e44a}',
        "graphic_eq" => '\u{ebbc}',
        "apps" => '\u{e464}',
        "account_tree" => '\u{e67c}',
        "security" => '\u{eae8}',
        "mobile" => g::MOBILE,
        "keyboard" => g::KEYBOARD,
        "flare" => '\u{e474}',
        _ => '\u{e270}',
    }
}

/// Lines no wider than `w`, broken between words.
fn wrap(ui: &Ui, text: &str, px: f32, w: f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split_whitespace() {
        let line = out.last_mut().unwrap();
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if line.is_empty() || kit::text_width(ui, &longer, REGULAR, px) <= w {
            *line = longer;
        } else {
            out.push(word.to_string());
        }
    }
    out.retain(|l| !l.is_empty());
    out
}

fn number(v: f32, unit: &str) -> String {
    let (v, unit) = if unit == "%" { (v * 100.0, "%") } else { (v, unit) };
    let n = format!("{v:.2}");
    let n = n.trim_end_matches('0').trim_end_matches('.');
    let n = if polish() { n.replace('.', ",") } else { n.to_string() };
    match unit {
        "" => n,
        "%" | "×" | ":00" => format!("{n}{unit}"),
        _ => format!("{n} {unit}"),
    }
}

/// The value at `f` (0…1) of the track, on the setting's own steps.
fn stepped(f: f32, from: f32, to: f32, step: f32) -> String {
    let v = from + ((to - from) * f.clamp(0.0, 1.0) / step).round() * step;
    let n = format!("{:.3}", v.clamp(from, to));
    n.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Lower case without Polish marks, for searching.
fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'ą' => 'a', 'ć' => 'c', 'ę' => 'e', 'ł' => 'l', 'ń' => 'n', 'ó' => 'o', 'ś' => 's', 'ź' | 'ż' => 'z', c => c }).collect()
}

fn points(text: &str) -> [f32; BANDS] {
    let mut out = CURVE;
    for (o, v) in out.iter_mut().zip(text.split_whitespace().filter_map(|n| n.parse::<f32>().ok())) {
        *o = v.clamp(BAND_LOW, BAND_HIGH);
    }
    out
}

/// An equaliser: how far the movement is at each of its moments, and the
/// line it makes.
fn bands(ui: &mut Ui, r: Rect, p: &[f32; BANDS]) {
    let k = ui.scale;
    let c = ui.theme.roles.clone();
    let y = |v: f32| r.bottom() - (v - BAND_LOW) / (BAND_HIGH - BAND_LOW) * r.h;
    for v in [0.0, 1.0] {
        ui.scene.push_solid(Rect::new(r.x, y(v), r.w, k), 0.0, c.outline_variant);
    }
    let step = r.w / BANDS as f32;
    for (i, v) in p.iter().enumerate() {
        let track = Rect::new(r.x + (i as f32 + 0.5) * step - 9.0 * k, r.y, 18.0 * k, r.h);
        ui::pane(ui.scene, ui.theme, track, Corners::uniform(track.w * 0.5), c.container_highest.with_alpha(0.7));
        let v = ui.fx.spring(&format!("band:{i}"), *v);
        let top = y(v).clamp(track.y, track.bottom() - track.w);
        ui.scene.push_solid(Rect::new(track.x, top, track.w, track.bottom() - top), track.w * 0.5, c.primary.with_alpha(0.45));
    }
    let n = (r.w / (2.0 * k)) as usize;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let at = y(leafy_core::spring::curve(p, t)).clamp(r.y, r.bottom());
        ui.scene.push_solid(Rect::new(r.x + t * r.w - 2.0 * k, at - 2.0 * k, 4.0 * k, 4.0 * k), 2.0 * k, c.primary);
    }
}

const TONES: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
/// The most an equaliser's band gives or takes, in decibels.
const LOUD: f32 = 12.0;
const PRESETS: [(&str, [f32; 10]); 10] = [
    ("flat", [0.0; 10]),
    ("bass", [6.0, 5.5, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("warm", [2.0, 3.0, 3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -2.0, -2.0]),
    ("bright", [-1.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.5, 4.5, 5.0]),
    ("voice", [-6.0, -4.0, -1.0, 1.0, 3.0, 4.0, 4.0, 3.0, 0.0, -2.0]),
    ("rock", [4.0, 3.0, 1.5, 0.0, -1.0, -0.5, 1.0, 2.5, 3.5, 4.0]),
    ("pop", [-1.0, 1.0, 2.5, 3.0, 2.0, 0.0, -0.5, 0.5, 1.5, 2.0]),
    ("electro", [5.0, 4.5, 2.0, 0.0, -1.5, 1.0, 0.5, 2.0, 4.0, 4.5]),
    ("acoustic", [2.0, 2.5, 2.0, 1.0, 1.5, 1.0, 2.0, 2.5, 2.0, 1.5]),
    ("small", [-8.0, -4.0, 2.0, 4.0, 2.0, 0.0, 1.0, 2.0, 1.0, 0.0]),
];

fn tones(text: &str) -> [f32; 10] {
    let mut out = [0.0; 10];
    for (o, v) in out.iter_mut().zip(text.split_whitespace().filter_map(|n| n.parse::<f32>().ok())) {
        *o = v.clamp(-LOUD, LOUD);
    }
    out
}

/// The equaliser of the sound: a slider for each tone, from the middle.
fn equaliser(ui: &mut Ui, r: Rect, p: &[f32; 10]) {
    let k = ui.scale;
    let c = ui.theme.roles.clone();
    let step = r.w / 10.0;
    let high = r.h - 22.0 * k;
    for (i, v) in p.iter().enumerate() {
        let track = Rect::new(r.x + (i as f32 + 0.5) * step - 9.0 * k, r.y, 18.0 * k, high);
        ui::pane(ui.scene, ui.theme, track, Corners::uniform(9.0 * k), c.container_highest.with_alpha(0.7));
        let v = ui.fx.spring(&format!("tone:{i}"), *v);
        let room = high - track.w;
        let (mid, at) = (track.y + high * 0.5, track.y + track.w * 0.5 + (0.5 - v / (2.0 * LOUD)) * room);
        ui.scene.push_solid(Rect::new(track.x + 6.0 * k, mid.min(at), 6.0 * k, (mid - at).abs()), 3.0 * k, c.primary.with_alpha(0.55));
        ui.scene.push_solid(Rect::new(track.x + 1.0 * k, at - 8.0 * k, 16.0 * k, 16.0 * k), 8.0 * k, c.primary);
        let w = kit::text_width(ui, TONES[i], BOLD, 10.5);
        ui::label(ui, TONES[i], BOLD, 10.5, track.x + 9.0 * k - w * 0.5, r.bottom() - 8.0 * k, c.on_surface_variant, r);
    }
}

/// An M3 switch in `r`.
fn switch(ui: &mut Ui, id: &str, r: Rect, on: bool) {
    let k = ui.fx.spring(id, if on { 1.0 } else { 0.0 });
    leafy_shell::settings::paint_switch(ui.scene, ui.theme, r, k, ui.scale);
}

/// The space behind the other PIN (a user of Android other than the first) does
/// not speak of locks and PINs.
fn other_space() -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() >= 100_000)
}

impl Settings {
    pub fn new(page: Option<PathBuf>) -> Settings {
        let config = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default());
        let files = config.parent().map(PathBuf::from).unwrap_or_default();
        let v = Values::parse(&std::fs::read_to_string(files.join("leafy.conf")).unwrap_or_default());
        let line = || {
            let mut l = Line::new("", "", LOCK);
            l.secret = true;
            l
        };
        let mut s = Settings {
            files,
            v,
            stack: Vec::new(),
            scrolls: HashMap::new(),
            hits: Hits::new(),
            fields: HashMap::new(),
            search: Line::new("", if polish() { "Szukaj w ustawieniach" } else { "Search settings" }, glyph::MAGNIFYING_GLASS),
            apps: Vec::new(),
            apps_stamp: None,
            mods: mods::Mods::default(),
            device: device::Device::default(),
            held: None,
            pin: [line(), line()],
            words: HashMap::new(),
            rule_tall: [0.0; 2],
            about: about::About::default(),
            walls: walls::Walls::default(),
            looks: looks::Looks::default(),
            arrange: arrange::Arrange::default(),
            clocks: Vec::new(),
            clocks_coming: None,
            update_stamp: None,
            strip: None,
            strip_at: (0.0, 1.0, 1),
            note: "",
        };
        s.go_to(page);
        s
    }

    /// The Glyph's page is there only where a Glyph is.
    fn here(&self, page: &str) -> bool {
        page != "glyph" || std::fs::read_to_string(self.files.join("lamps")).is_ok_and(|t| t.contains("glyph=1"))
    }

    /// The page a tile of the system's Settings asked for.
    fn go_to(&mut self, page: Option<PathBuf>) {
        let id = page.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(app) = id.strip_prefix("app:") {
            self.stack.clear();
            return self.enter(Place::About(app.into()));
        }
        if id == "looks" {
            self.stack.clear();
            return self.enter(Place::Looks);
        }
        self.stack = vec![pages().iter().position(|p| p.id == id).map_or(Place::Home, Place::Page)];
        match id.as_str() {
            "root" => self.mods_enter(),
            "phone" => self.device_enter(),
            _ => {}
        }
    }

    fn save(&mut self) {
        let path = self.files.join("leafy.conf");
        let new = self.files.join("leafy.new");
        if std::fs::write(&new, self.v.write()).and_then(|_| std::fs::rename(&new, &path)).is_ok() {
            sys::call("changed");
        }
    }

    fn set(&mut self, key: &str, value: &str) {
        self.v.set(key, value);
        self.save();
        if key.starts_with("lock.") || key.starts_with("wall.") {
            self.look_keep();
        }
    }

    fn updates(&self) -> bool {
        matches!(self.stack.last(), Some(Place::Page(i)) if pages()[*i].id == "updates")
    }

    fn phoned(&self) -> bool {
        matches!(self.stack.last(), Some(Place::Page(i)) if pages()[*i].id == "phone")
    }

    fn rooted(&self) -> bool {
        matches!(self.stack.last(), Some(Place::Page(i)) if pages()[*i].id == "root")
    }

    /// A word to leafyd.
    fn ask(&self, what: &str) {
        let new = self.files.join("do.new");
        let _ = std::fs::write(&new, what).and_then(|_| std::fs::rename(&new, self.files.join("do")));
    }

    fn read_apps(&mut self) {
        let text = std::fs::read_to_string(self.files.join("apps.tsv")).unwrap_or_default();
        self.apps = text
            .lines()
            .filter_map(|l| {
                let mut p = l.split('\t');
                Some(Installed { id: p.next()?.into(), name: p.next()?.into(), system: p.next()? == "1" })
            })
            .collect();
    }

    fn leave(&mut self) {
        if self.stack.pop() == Some(Place::Arrange) {
            sys::call_text("edges", "");
        }
    }

    fn enter(&mut self, place: Place) {
        self.blur();
        match place {
            Place::About(ref id) => self.about = about::About::new(id.clone()),
            Place::Apps("root.icons") => {
                sys::call("listApps");
                self.mods_read();
            }
            Place::Apps(_) | Place::RuleApp(_) | Place::Rules | Place::AllApps => sys::call("listApps"),
            Place::Rule(_) => self.words.clear(),
            Place::Modules => {
                self.mods.tab = 0;
                let at = pages().iter().position(|p| p.id == "root").unwrap_or(0);
                return self.enter(Place::Page(at));
            }
            Place::Page(i) if pages()[i].id == "phone" => self.device_enter(),
            Place::Page(i) if pages()[i].id == "root" => {
                self.mods_enter();
            }
            Place::Pin(key) => {
                let hint = match (key == "secret.finger", polish()) {
                    (true, true) => "PIN, 4 do 16 cyfr",
                    (true, false) => "PIN, 4 to 16 digits",
                    (false, true) => "PIN, 6 do 16 cyfr",
                    (false, false) => "PIN, 6 to 16 digits",
                };
                for l in &mut self.pin {
                    l.edit.set("");
                    l.hint = hint.into();
                }
                crate::kit::DIGITS.store(true, std::sync::atomic::Ordering::Relaxed);
                self.note = "";
            }
            _ => {}
        }
        self.search.edit.set("");
        if place == Place::Walls {
            self.walls.enter();
        }
        if place == Place::Arrange {
            self.arrange = arrange::Arrange::default();
        }
        if place == Place::Looks {
            self.looks_enter();
        }
        self.stack.push(place);
    }

    /// Leave the text fields; what was typed counts.
    fn blur(&mut self) {
        self.rule_blur();
        let typed: Vec<(&'static str, String)> = self.fields.iter().filter(|(_, l)| l.focused).map(|(k, l)| (*k, l.text().to_string())).collect();
        for (k, text) in typed {
            self.fields.get_mut(k).unwrap().focused = false;
            if self.v.get(k) != text {
                self.set(k, &text);
            }
        }
        self.search.focused = false;
        self.pin.iter_mut().for_each(|l| l.focused = false);
    }

    fn drag(&mut self, x: f32, y: f32) {
        let Some((hit, r)) = self.held.clone() else { return };
        let f = ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
        match hit {
            Hit::Rule(rules::RuleHit::Slide(slot)) => self.rule_drag(slot, f),
            Hit::Slide(key) => {
                if let Some(Kind::Slide { from, to, step, .. }) = leafy_schema::find(key).map(|s| &s.kind) {
                    self.v.set(key, &stepped(f, *from, *to, *step));
                }
            }
            Hit::Curve(key) => {
                let mut p = points(self.v.get(key));
                let band = ((f * BANDS as f32) as usize).min(BANDS - 1);
                p[band] = BAND_LOW + (BAND_HIGH - BAND_LOW) * (1.0 - ((y - r.y) / r.h.max(1.0)).clamp(0.0, 1.0));
                self.v.set(key, &p.map(|v| format!("{v:.2}")).join(" "));
            }
            Hit::Bands(key) => {
                let mut p = tones(self.v.get(key));
                let v = LOUD * (1.0 - 2.0 * ((y - r.y - 9.0) / (r.h * 0.86).max(1.0)).clamp(0.0, 1.0));
                // The middle is easy to find.
                p[((f * 10.0) as usize).min(9)] = if v.abs() < 0.7 { 0.0 } else { (v * 2.0).round() / 2.0 };
                self.v.set(key, &p.map(|v| format!("{v}")).join(" "));
                self.v.set("sound.preset", "own");
            }
            Hit::Mix(key, part) => {
                let mut c = Color::from_hex(self.v.get(key)).unwrap_or(Color::WHITE).to_oklch();
                match part {
                    0 => c = Oklch { h: f * std::f32::consts::TAU, c: c.c.max(0.03), ..c },
                    1 => c.c = (f * 0.25).max(0.005),
                    _ => c.l = 0.25 + f * 0.65,
                }
                self.v.set(key, &Color::from_oklch(c).to_hex());
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, x: f32, y: f32) {
        self.blur();
        cx.redraw();
        let Some(hit) = self.hits.at(x, y) else { return };
        match hit.clone() {
            Hit::Back if self.walls.seen.is_some() => self.walls.seen = None,
            Hit::Back => {
                self.leave();
                if self.stack.is_empty() {
                    self.stack.push(Place::Home);
                }
            }
            Hit::Open(p) => self.enter(p),
            Hit::Switch(key) => {
                let on = !self.v.on(key);
                self.set(key, if on { "true" } else { "false" });
            }
            Hit::Pick("sound.preset", value) => {
                if let Some((_, p)) = PRESETS.iter().find(|p| p.0 == value) {
                    self.v.set("sound.bands", &p.map(|v| format!("{v}")).join(" "));
                }
                self.set("sound.preset", value);
            }
            Hit::Pick("look.boot", "own") => sys::call("boot"),
            Hit::Pick(key, value) | Hit::Colour(key, value) => self.set(key, value),
            Hit::Clocks => self.strip = Some(Strip { start: x, x, from: self.strip_at.0, speed: 0.0, at: std::time::Instant::now() }),
            Hit::Slide(_) | Hit::Mix(..) | Hit::Curve(_) | Hit::Bands(_) => {
                self.held = self.hits.rect(|h| *h == hit).map(|r| (hit, r));
                self.drag(x, y);
            }
            Hit::Field(key) => {
                if let Some(l) = self.fields.get_mut(key) {
                    l.press(cx, x, y);
                    cx.cursor = Cursor::Text;
                }
            }
            Hit::Search => {
                for l in std::iter::once(&mut self.search).chain(self.pin.iter_mut()) {
                    l.press(cx, x, y);
                }
                cx.cursor = Cursor::Text;
            }
            Hit::Rule(h) => self.rule_press(cx, h, x, y),
            Hit::About(h) => self.about_press(h),
            Hit::Do("glyph.music") => sys::call_text("shop", "com.better.nothing.music.vizualizer"),
            Hit::Do("update.lineage") => sys::call_text("update", "lineage"),
            Hit::Do("update.look") => sys::call_text("update", "look"),
            Hit::Do("update.get") => sys::call_text("update", "get"),
            Hit::Do("lock.looks") => self.enter(Place::Looks),
            Hit::Do("lock.arrange") => self.enter(Place::Arrange),
            Hit::Arrange(h) => self.arrange_press(h),
            Hit::None => {}
            Hit::Look(h) => self.look_press(h, x),
            Hit::Do("wall.pick") => self.enter(Place::Walls),
            Hit::Do("wall.android") => sys::call("wallpaper"),
            Hit::Wall(h) => self.wall_press(h, x),
            Hit::Do("wall.file") => sys::call("film"),
            Hit::Do(key) => self.ask(key),
            Hit::App(id) => {
                let Some(Place::Apps(key)) = self.stack.last().cloned() else { return };
                let mut all: Vec<String> = self.v.list(key).map(str::to_string).collect();
                match all.iter().position(|a| *a == id) {
                    Some(i) => drop(all.remove(i)),
                    None => all.push(id),
                }
                self.set(key, &all.join(","));
            }
            Hit::Mod(h) => self.mods_press(h),
            Hit::Phone(h) => self.device_press(h),
            Hit::SavePin(key) => {
                let (a, b) = (self.pin[0].text().to_string(), self.pin[1].text().to_string());
                self.note = if !(if key == "secret.finger" { 4 } else { 6 }..=16).contains(&a.len()) || !a.bytes().all(|b| b.is_ascii_digit()) {
                    if key == "secret.finger" { say(("It needs 4 to 16 digits.", "Potrzebne jest od 4 do 16 cyfr.")) } else { say(("It needs 6 to 16 digits.", "Potrzebne jest od 6 do 16 cyfr.")) }
                } else if a != b {
                    say(("The two are not the same.", "Wpisane PIN-y się różnią."))
                } else {
                    sys::call_text("secret", &format!("{key}\t{a}"));
                    self.pin.iter_mut().for_each(|l| l.edit.set(""));
                    if key == "secret.finger" { say(("Saved. The phone asks for it after a fingerprint.", "Zapisano. Telefon poprosi o niego po odcisku palca.")) } else { say(("Saved. Do not use it to unlock the phone.", "Zapisano. Nie używaj go do odblokowywania telefonu.")) }
                };
            }
            Hit::DropPin(key) => {
                sys::call_text("secret", &format!("{key}\t"));
                self.note = say(("Removed.", "Usunięto."));
            }
        }
    }

    /// Title, hint and what the row needs under them; the row's height.
    fn row(&mut self, ui: &mut Ui, s: &'static Setting, area: Rect, y: f32, at: (usize, usize), clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let (px, py) = (20.0 * k, 14.0 * k);
        let wide = area.w - 2.0 * px;
        let side = match s.kind {
            Kind::Switch => 68.0 * k,
            Kind::Apps | Kind::Do => 36.0 * k,
            _ => 0.0,
        };
        let mut hint = wrap(ui, say(s.hint), 13.0, wide - side);
        if s.later() {
            hint.extend(wrap(ui, say(("Works after a restart.", "Działa po ponownym uruchomieniu.")), 13.0, wide - side));
        }
        if s.key == "sound.dac" && self.v.on(s.key) {
            let now = std::fs::read_to_string(self.files.join("dac")).unwrap_or_default();
            hint = wrap(ui, say(match now.trim() {
                "on" => ("The DAC plays with this curve now", "DAC gra teraz z tą krzywą"),
                "old" => ("This DAC's firmware is too old and could hang: update it to 1.3.0 or newer in FiiO Control", "Oprogramowanie tego DAC-a jest za stare i mogłoby się zawiesić: zaktualizuj je do 1.3.0 lub nowszego w FiiO Control"),
                "closed" | "failed" => ("The DAC does not take the curve; the phone does it instead", "DAC nie przyjmuje krzywej, robi to za niego telefon"),
                _ => ("No DAC with an equaliser that Leafy knows (SNOWSKY TINY A) is plugged in; the phone does it instead", "Nie ma podłączonego DAC-a z korektorem, który Leafy zna (SNOWSKY TINY A); robi to za niego telefon"),
            }), 13.0, wide - side);
        }
        let calm = hint.len();
        if s.key == "aod.fps" && self.v.number(s.key) > 45.0 {
            hint.extend(wrap(ui, say(("More than 45 takes a lot of battery while music plays or the phone is moved.", "Powyżej 45 mocno zużywa baterię, gdy gra muzyka lub ruszasz telefonem.")), 13.0, wide - side));
        }
        let under = match &s.kind {
            Kind::Slide { .. } => 34.0 * k,
            Kind::Text => 56.0 * k,
            Kind::Color => 186.0 * k,
            Kind::Curve => 190.0 * k,
            Kind::Bands => 200.0 * k,
            Kind::Pick(options) if s.key == "lock.clock" => {
                let _ = options;
                (CLOCK + 46.0) * k
            },
            Kind::Pick(options) => {
                let (mut x, mut lines) = (0.0, 1.0);
                for o in options {
                    let w = kit::text_width(ui, say((o.1, o.2)), BOLD, 13.0) + 24.0 * k;
                    if x > 0.0 && x + w > wide {
                        (x, lines) = (0.0, lines + 1.0);
                    }
                    x += w + 6.0 * k;
                }
                lines * 38.0 * k + 6.0 * k
            }
            _ => 0.0,
        };
        let head = 22.0 * k + hint.len() as f32 * 18.0 * k;
        let h = (py * 2.0 + head + under).max(60.0 * k);
        let card = Rect::new(area.x, y, area.w, h);
        if card.bottom() < clip.y || card.y > clip.bottom() {
            return h;
        }
        let whole = match s.kind {
            Kind::Switch => Some(Hit::Switch(s.key)),
            Kind::Apps => Some(Hit::Open(Place::Apps(s.key))),
            Kind::Do if s.key.starts_with("secret.") => Some(Hit::Open(Place::Pin(s.key))),
            Kind::Do if s.key == "apps.all" => Some(Hit::Open(Place::AllApps)),
            Kind::Do if s.key == "auto.rules" => Some(Hit::Open(Place::Rules)),
            Kind::Do if s.key == "do.modules" => Some(Hit::Open(Place::Modules)),
            Kind::Do => Some(Hit::Do(s.key)),
            _ => None,
        };
        let hov = if whole.is_some() { ui.hover_mix(s.key, card) } else { 0.0 };
        ui::pane(ui.scene, ui.theme, card, ui::row_corners(at.0, at.1, 24.0 * k, 6.0 * k), ui.theme.card().mix(c.on_surface, 0.06 * hov));
        if let Some(hit) = whole {
            self.hits.add_in(card, clip, hit);
        }
        let x = card.x + px;
        // A short row stands in its middle.
        let top = if under == 0.0 { card.y + (h - head) * 0.5 } else { card.y + py };
        ui::label(ui, say(s.name), BOLD, 15.5, x, top + 10.0 * k, c.on_surface, card);
        for (i, line) in hint.iter().enumerate() {
            ui::label(ui, line, REGULAR, 13.0, x, top + (31.0 + 18.0 * i as f32) * k, if i < calm { c.on_surface_variant } else { c.error }, card);
        }
        let below = Rect::new(x, top + head + 4.0 * k, wide, under);
        match &s.kind {
            Kind::Switch => {
                let r = Rect::new(card.right() - px - 52.0 * k, card.y + (h - 32.0 * k) * 0.5, 52.0 * k, 32.0 * k);
                switch(ui, &format!("sw:{}", s.key), r, self.v.on(s.key));
            }
            Kind::Apps | Kind::Do => {
                let r = Rect::new(card.right() - px - 24.0 * k, card.y, 24.0 * k, h);
                if s.kind == Kind::Apps {
                    let n = self.v.list(s.key).count();
                    if n > 0 {
                        ui::label(ui, &n.to_string(), BOLD, 14.0, r.x - 14.0 * k, card.y + h * 0.5, c.primary, card);
                    }
                }
                ui::icon(ui, r, glyph::CARET_RIGHT, 16.0, c.on_surface_variant);
            }
            Kind::Slide { from, to, unit, .. } => {
                let v = self.v.number(s.key);
                let text = number(v, unit);
                let w = kit::text_width(ui, &text, BOLD, 14.0);
                ui::label(ui, &text, BOLD, 14.0, card.right() - px - w, top + 10.0 * k, c.primary, card);
                let track = Rect::new(below.x, below.y + 8.0 * k, below.w, 18.0 * k);
                leafy_shell::widgets::slider(ui.scene, track, (v - from) / (to - from), ui.theme, k);
                self.hits.add_in(Rect::new(track.x, track.y - 10.0 * k, track.w, track.h + 20.0 * k), clip, Hit::Slide(s.key));
            }
            Kind::Pick(options) if s.key == "lock.clock" => {
                let (w, h) = (CLOCK * 0.6 * k, CLOCK * k);
                if self.clocks.is_empty() && self.clocks_coming.is_none() {
                    let all: Vec<&str> = options.iter().map(|o| o.0).collect();
                    let (pw, ph) = (w as u32, h as u32);
                    self.clocks_coming = Some(kit::background(move || all.iter().filter_map(|o| sys::part_image("clock", &format!("{o} {pw} {ph}"))).collect()));
                }
                let step = w * 0.92;
                let now = options.iter().position(|o| o.0 == self.v.get(s.key)).unwrap_or(0);
                let at = match self.strip {
                    Some(d) => {
                        let at = (d.from - (d.x - d.start) / step).clamp(-0.3, options.len() as f32 - 0.7);
                        ui.fx.place("clocks", at);
                        at
                    }
                    None => ui.fx.mix("clocks", now as f32),
                };
                self.strip_at = (at, step, options.len());
                let band = Rect::new(card.x, below.y + 4.0 * k, card.w, h + 10.0 * k);
                let start = ui.scene.cmds.len();
                // From the edges to the middle: the one in the middle lies on top.
                let mut order: Vec<usize> = (0..options.len()).collect();
                order.sort_by(|a, b| (*b as f32 - at).abs().total_cmp(&(*a as f32 - at).abs()));
                for i in order {
                    let off = i as f32 - at;
                    let near = 1.0 - off.abs().min(1.0);
                    let z = 0.78 + 0.22 * near;
                    let (rw, rh) = (w * z, h * z);
                    let r = Rect::new(card.x + card.w * 0.5 + off * step - rw * 0.5, below.y + 9.0 * k + (h - rh) * 0.5, rw, rh);
                    if r.right() < card.x || r.x > card.right() {
                        continue;
                    }
                    if near > 0.01 {
                        let out = 3.5 * k * near;
                        ui.scene.push_solid(Rect::new(r.x - out, r.y - out, r.w + out * 2.0, r.h + out * 2.0), 21.0 * k * z, c.primary.with_alpha(near));
                    }
                    match self.clocks.get(i) {
                        Some(p) => drop(ui.scene.push_image(r, 18.0 * k * z, p.clone())),
                        None => ui.scene.push_solid(r, 18.0 * k * z, c.container_high),
                    }
                }
                ui.scene.clip_from(start, leafy_render::scene::intersect(band, clip));
                let o = &options[(at.round().max(0.0) as usize).min(options.len() - 1)];
                ui::label_centered(ui, say((o.1, o.2)), BOLD, 14.0, Rect::new(card.x, below.y + 20.0 * k + h, card.w, 22.0 * k), c.primary);
                self.hits.add_in(Rect::new(card.x, below.y, card.w, below.h), clip, Hit::Clocks);
            }
            Kind::Pick(options) => {
                let names: Vec<&str> = options.iter().map(|o| say((o.1, o.2))).collect();
                let picked = options.iter().position(|o| o.0 == self.v.get(s.key));
                let mut inner = Hits::new();
                kit::chips(ui, &mut inner, s.key, Rect::new(below.x, clip.y, below.w, clip.h), below.y + 4.0 * k, "", &names, picked, |i| Hit::Pick(s.key, options[i].0));
                self.hits.extend_in(inner, clip);
            }
            Kind::Text => {
                let v = self.v.get(s.key).to_string();
                let l = self.fields.entry(s.key).or_insert_with(|| Line::new(&v, "", glyph::PENCIL));
                let r = Rect::new(below.x, below.y + 6.0 * k, below.w, 46.0 * k);
                l.paint(ui, s.key, r);
                self.hits.add_in(r, clip, Hit::Field(s.key));
            }
            Kind::Curve => {
                let r = Rect::new(below.x, below.y + 8.0 * k, below.w, below.h - 12.0 * k);
                bands(ui, r, &points(self.v.get(s.key)));
                self.hits.add_in(r, clip, Hit::Curve(s.key));
            }
            Kind::Bands => {
                let r = Rect::new(below.x, below.y + 8.0 * k, below.w, below.h - 12.0 * k);
                equaliser(ui, r, &tones(self.v.get(s.key)));
                self.hits.add_in(r, clip, Hit::Bands(s.key));
            }
            Kind::Color => self.colour(ui, s.key, below, clip),
        }
        h
    }

    fn colour(&mut self, ui: &mut Ui, key: &'static str, r: Rect, clip: Rect) {
        let k = ui.scale;
        let now = self.v.get(key).to_string();
        let c = Color::from_hex(&now).unwrap_or(Color::WHITE);
        let step = r.w / 6.0;
        let d = (step - 10.0 * k).min(34.0 * k);
        for (i, hex) in SWATCHES.iter().enumerate() {
            let q = Rect::new(r.x + (i % 6) as f32 * step, r.y + 4.0 * k + (i / 6) as f32 * 40.0 * k, step, 40.0 * k);
            let on = ui.fx.mix(&format!("{key}:{i}"), if *hex == now { 1.0 } else { 0.0 });
            let b = Rect::new(q.x + (step - d) * 0.5, q.y + (q.h - d) * 0.5, d, d);
            ui::pane(ui.scene, ui.theme, b, Corners::uniform(d * (0.5 - 0.2 * on)), Color::from_hex(hex).unwrap());
            if on > 0.5 {
                ui::icon(ui, b, glyph::CHECK, 16.0, Color::WHITE);
            }
            self.hits.add_in(q, clip, Hit::Colour(key, hex));
        }
        let o = c.to_oklch();
        let parts = [o.h / std::f32::consts::TAU, o.c / 0.25, (o.l - 0.25) / 0.65];
        for (i, f) in parts.into_iter().enumerate() {
            let y = r.y + 94.0 * k + i as f32 * 30.0 * k;
            let bar = Rect::new(r.x, y, r.w, 14.0 * k);
            let n = 24;
            let w = bar.w / n as f32;
            for j in 0..n {
                let t = (j as f32 + 0.5) / n as f32;
                let col = match i {
                    0 => Oklch { l: 0.72, c: 0.13, h: t * std::f32::consts::TAU, alpha: 1.0 },
                    1 => Oklch { c: t * 0.25, ..o },
                    _ => Oklch { l: 0.25 + t * 0.65, ..o },
                };
                let e = bar.h * 0.5;
                let round = Corners { tl: if j == 0 { e } else { 0.0 }, bl: if j == 0 { e } else { 0.0 }, tr: if j == n - 1 { e } else { 0.0 }, br: if j == n - 1 { e } else { 0.0 } };
                // One pixel over the next: no seams between them.
                let wide = if j == n - 1 { w } else { w + 1.0 };
                ui.scene.push_solid_corners(Rect::new(bar.x + j as f32 * w, bar.y, wide, bar.h), round, Color::from_oklch(col));
            }
            let x = bar.x + bar.h * 0.5 + (bar.w - bar.h) * f.clamp(0.0, 1.0);
            let q = 22.0 * k;
            let knob = Rect::new(x - q * 0.5, bar.y + (bar.h - q) * 0.5, q, q);
            ui.scene.push_solid(knob, q * 0.5, ui.theme.roles.on_surface);
            let inner = ui::scaled(knob, 0.72);
            ui.scene.push_solid(inner, inner.h * 0.5, c);
            self.hits.add_in(Rect::new(bar.x, bar.y - 8.0 * k, bar.w, 30.0 * k), clip, Hit::Mix(key, i as u8));
        }
    }

    /// Settings and pages in the search's words.
    fn found(&self) -> Vec<(usize, &'static Setting)> {
        let q = plain(self.search.text());
        let words: Vec<&str> = q.split_whitespace().collect();
        let all = pages().iter().enumerate().filter(|(_, p)| self.here(p.id)).flat_map(|(i, p)| p.settings().map(move |s| (i, s)));
        all.filter(|(i, s)| {
            let p = &pages()[*i];
            if other_space() && (s.key.starts_with("secret.") || s.key == "apps.lock" || s.key == "home.secret") {
                return false;
            }
            let text = plain(&format!("{} {} {} {} {} {}", s.name.0, s.name.1, s.hint.0, s.hint.1, p.name.0, p.name.1));
            words.iter().all(|w| text.contains(w))
        })
        .collect()
    }

    fn home(&mut self, ui: &mut Ui, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let bar = Rect::new(area.x, y, area.w, 52.0 * k);
        self.search.paint(ui, "search", bar);
        self.hits.add_in(bar, clip, Hit::Search);
        y += 66.0 * k;
        if !self.search.text().is_empty() {
            let found = self.found();
            if found.is_empty() {
                ui::label_centered(ui, i18n::t("Nothing found"), REGULAR, 14.0, Rect::new(area.x, y, area.w, 60.0 * k), c.on_surface_variant);
            }
            let n = found.len();
            for (i, (_, s)) in found.into_iter().enumerate() {
                y += self.row(ui, s, area, y, (i, n), clip) + 3.0 * k;
            }
            return y;
        }
        // Looks, the parts of the screen, what is inside: groups as they are used.
        for group in [0..3, 3..8, 8..11, 11..pages().len()] {
            let shown: Vec<usize> = group.filter(|at| self.here(pages()[*at].id)).collect();
            let n = shown.len();
            for (i, at) in shown.into_iter().enumerate() {
                let p = &pages()[at];
                let r = Rect::new(area.x, y, area.w, 72.0 * k);
                y += r.h + 3.0 * k;
                if r.bottom() < clip.y || r.y > clip.bottom() {
                    continue;
                }
                let hov = ui.hover_mix(p.id, r);
                ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, n, 24.0 * k, 6.0 * k), ui.theme.card().mix(c.on_surface, 0.06 * hov));
                let d = Rect::new(r.x + 16.0 * k, r.y + 16.0 * k, 40.0 * k, 40.0 * k);
                let hue = Color::from_oklch(Oklch::from_hue_deg(0.82, 0.10, at as f32 * 137.5 + 260.0));
                // From the wallpaper, as in Android's own Settings beside it.
                let (hue, ink) = if self.v.get("look.settings_icons") == "colour" { (hue, Color::rgb(34, 34, 48)) } else { (c.primary_container, c.on_primary_container) };
                ui.scene.push_solid(d, d.h * 0.5, hue);
                ui::icon(ui, d, icon_of(p.icon), 20.0, ink);
                ui::label(ui, say(p.name), BOLD, 16.0, d.right() + 16.0 * k, r.y + 26.0 * k, c.on_surface, r);
                let about = ui::fit(ui, say(p.about), REGULAR, 13.0, r.right() - d.right() - 32.0 * k);
                ui::label(ui, &about, REGULAR, 13.0, d.right() + 16.0 * k, r.y + 48.0 * k, c.on_surface_variant, r);
                self.hits.add_in(r, clip, Hit::Open(Place::Page(at)));
            }
            y += 11.0 * k;
        }
        y
    }

    fn page(&mut self, ui: &mut Ui, at: usize, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let items = &pages()[at].items;
        if pages()[at].id == "updates" {
            y = self.update_card(ui, area, y, clip) + 12.0 * k;
        }
        let mut i = 0;
        while i < items.len() {
            if let Item::Heading(h) = &items[i] {
                y += if i > 0 { 12.0 * k } else { 0.0 };
                ui::label(ui, say(*h), BOLD, 13.5, area.x + 20.0 * k, y + 12.0 * k, ui.theme.roles.primary, clip);
                y += 30.0 * k;
                i += 1;
            }
            let n = items[i..].iter().take_while(|x| matches!(x, Item::Setting(_))).count();
            // Chosen on the pages of the modules themselves.
            let shown: Vec<&'static Setting> = items[i..i + n].iter().filter_map(|x| if let Item::Setting(s) = x { Some(s) } else { None }).filter(|s| match s.key {
                "apps.lock" | "home.secret" if other_space() => false,
                k if k.starts_with("secret.") && other_space() => false,
                    "root.icons" | "root.xposed" | "do.modules" => false,
                    // Only what the choice above them asks for.
                    "aod.while" => self.v.get("aod.when") == "while",
                    "aod.from" | "aod.to" => self.v.get("aod.when") == "hours",
                    "screen.colour" | "screen.contrast" | "screen.warm" => self.v.get("screen.look") == "own",
                    _ => true,
                }).collect();
            for (j, s) in shown.iter().enumerate() {
                y += self.row(ui, s, area, y, (j, shown.len()), clip) + 3.0 * k;
            }
            i += n;
        }
        y
    }

    /// The version of now and what became of looking for a later one: the file `update`.
    fn update_card(&mut self, ui: &mut Ui, area: Rect, y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let text = std::fs::read_to_string(self.files.join("update")).unwrap_or_default();
        let of = |key: &str| text.lines().filter_map(|l| l.split_once(" = ")).find(|l| l.0 == key).map_or("", |l| l.1.trim());
        let (state, version, more) = (of("state"), of("version"), of("more"));
        let new = |w: (&'static str, &'static str)| format!("{} {version}", say(w));
        let (line, button): (String, Option<((&'static str, &'static str), &'static str)>) = match state {
            "looks" => (say(("Looking…", "Sprawdzam…")).into(), None),
            "fresh" => (say(("This is the newest version", "To najnowsza wersja")).into(), Some((("Check", "Sprawdź"), "update.look"))),
            "found" => (new(("New version:", "Nowa wersja:")), Some((("Update", "Aktualizuj"), "update.get"))),
            "loads" => (format!("{} · {more}%", new(("Downloading", "Pobieram"))), None),
            "installs" => (new(("Installing", "Instaluję")), None),
            "done" => (say(("Installed, works after a restart", "Zainstalowano, działa po ponownym uruchomieniu")).into(), Some((("Restart", "Uruchom ponownie"), "do.reboot"))),
            "failed" => (format!("{} {more}", say(("Did not work.", "Nie udało się."))), Some((("Try again", "Spróbuj ponownie"), "update.look"))),
            _ => (say(("Not looked yet", "Jeszcze nie sprawdzano")).into(), Some((("Check", "Sprawdź"), "update.look"))),
        };
        let about = if matches!(state, "found" | "loads" | "installs") { wrap(ui, of("about"), 13.0, area.w - 40.0 * k) } else { Vec::new() };
        let h = 84.0 * k + about.len() as f32 * 18.0 * k + if button.is_some() { 54.0 * k } else { 6.0 * k };
        let r = Rect::new(area.x, y, area.w, h);
        ui::pane(ui.scene, ui.theme, r, leafy_render::Corners::uniform(24.0 * k), ui.theme.card());
        ui::label(ui, &format!("LeafyAOSP {}", env!("LEAFY_VERSION")), BOLD, 20.0, r.x + 20.0 * k, r.y + 32.0 * k, c.on_surface, clip);
        let line = ui::fit(ui, &line, REGULAR, 13.5, r.w - 40.0 * k);
        ui::label(ui, &line, REGULAR, 13.5, r.x + 20.0 * k, r.y + 60.0 * k, if state == "found" { c.primary } else { c.on_surface_variant }, clip);
        for (i, l) in about.iter().enumerate() {
            ui::label(ui, l, REGULAR, 13.0, r.x + 20.0 * k, r.y + (82.0 + i as f32 * 18.0) * k, c.on_surface_variant, clip);
        }
        if let Some((name, key)) = button {
            let name = say(name);
            let w = kit::text_width(ui, name, BOLD, 14.0) + 44.0 * k;
            let b = Rect::new(r.x + 20.0 * k, r.bottom() - 58.0 * k, w, 42.0 * k);
            ui::pill_button(ui, key, b, None, name, state != "fresh");
            self.hits.add_in(b, clip, Hit::Do(key));
        }
        r.bottom()
    }

    /// Rows with a switch: name, a line under it, and what a tap does.
    fn list(&mut self, ui: &mut Ui, rows: Vec<(String, String, bool, Hit)>, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let n = rows.len();
        for (i, (name, under, on, hit)) in rows.into_iter().enumerate() {
            let r = Rect::new(area.x, y, area.w, 66.0 * k);
            y += r.h + 3.0 * k;
            if r.bottom() < clip.y || r.y > clip.bottom() {
                continue;
            }
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, n, 24.0 * k, 6.0 * k), ui.theme.card());
            let room = r.w - 110.0 * k;
            let id = format!("list:{under}:{name}");
            let name = ui::fit(ui, &name, BOLD, 15.0, room);
            ui::label(ui, &name, BOLD, 15.0, r.x + 20.0 * k, r.y + 23.0 * k, c.on_surface, r);
            let under = ui::fit(ui, &under, REGULAR, 12.5, room);
            ui::label(ui, &under, REGULAR, 12.5, r.x + 20.0 * k, r.y + 45.0 * k, c.on_surface_variant, r);
            switch(ui, &id, Rect::new(r.right() - 72.0 * k, r.y + 17.0 * k, 52.0 * k, 32.0 * k), on);
            self.hits.add_in(r, clip, hit);
        }
        y
    }
}

impl App for Settings {
    fn app_id(&self) -> &'static str {
        "leafy-settings"
    }

    fn title(&self) -> String {
        match self.stack.last() {
            Some(Place::Page(i)) => say(pages()[*i].name).into(),
            Some(Place::Apps(key) | Place::Pin(key)) => leafy_schema::find(key).map_or("", |s| say(s.name)).into(),
            Some(Place::Modules) => say(("Modules", "Moduły")).into(),
            Some(Place::Xposed(id) | Place::Root(id)) => self.mods.name(id),
            Some(Place::Rules) => say(("Automations", "Automatyzacje")).into(),
            Some(Place::Rule(_)) => say(("Automation", "Automatyzacja")).into(),
            Some(Place::AllApps) => say(("All apps", "Wszystkie aplikacje")).into(),
            Some(Place::Arrange) => say(("Arrange", "Układanie")).into(),
            Some(Place::Looks) => say(("Looks", "Wyglądy")).into(),
            Some(Place::Walls) => say(("Wallpapers", "Tapety")).into(),
            Some(Place::About(_)) => say(("About the app", "O aplikacji")).into(),
            Some(Place::RuleApp(_)) => say(("Choose an app", "Wybierz aplikację")).into(),
            _ => "LeafyAOSP".into(),
        }
    }

    fn size(&self) -> (u32, u32) {
        (420, 800)
    }

    fn paint(&mut self, ui: &mut Ui, mut area: Rect) {
        self.hits.clear();
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let place = self.stack.last().cloned().unwrap_or(Place::Home);
        if place == Place::Arrange {
            return self.arrange_page(ui, area);
        }
        let title = self.title();
        if self.rooted() {
            let tabs = ui::nav_bar(ui, &mut area, &[(say(("Modules", "Moduły")), g::PACKAGE_2), ("Xposed", g::EXTENSION), ("Root", g::TAG)], self.mods.tab);
            for (i, r) in tabs.into_iter().enumerate() {
                self.hits.add(r, Hit::Mod(mods::ModHit::Tab(i)));
            }
        }
        let col = area.w.min(640.0 * k) - 32.0 * k;
        let x = area.x + (area.w - col) * 0.5;
        let mut head = area.y + 12.0 * k;
        if self.stack.len() > 1 {
            let b = Rect::new(x, head, 46.0 * k, 46.0 * k);
            ui::icon_button(ui, "back", b, glyph::ARROW_LEFT, false, true);
            self.hits.add(b, Hit::Back);
            let shown = ui::fit(ui, &title, BOLD, 21.0, col - 62.0 * k);
            ui::label(ui, &shown, BOLD, 21.0, b.right() + 14.0 * k, b.y + b.h * 0.5, c.on_surface, area);
            head = b.bottom() + 12.0 * k;
        } else {
            ui::label(ui, &title, BOLD, 30.0, x + 4.0 * k, head + 30.0 * k, c.on_surface, area);
            head += 68.0 * k;
        }
        let clip = Rect::new(x, head, col, area.bottom() - head);
        let id = if self.rooted() { format!("root{}", self.mods.tab) } else { format!("{place:?}") };
        let mut scroll = self.scrolls.remove(&id).unwrap_or_default();
        let from = clip.y - scroll.at;
        let start = ui.scene.cmds.len();
        self.search.hint = match place {
            Place::Home => say(("Search settings", "Szukaj w ustawieniach")),
            Place::Walls => say(("Search wallpapers", "Szukaj tapet")),
            _ => say(("Search apps", "Szukaj aplikacji")),
        }
        .to_string();
        let end = match place {
            Place::Home => self.home(ui, clip, from, clip),
            Place::Page(_) if self.rooted() && self.mods.tab < 2 => self.mods_page(ui, clip, from, clip),
            Place::Page(i) if self.phoned() => {
                let y = self.device_page(ui, clip, from, clip);
                self.page(ui, i, clip, y + 12.0 * k, clip)
            }
            Place::Page(i) => self.page(ui, i, clip, from, clip),
            Place::Apps(key) => {
                let bar = Rect::new(clip.x, from, clip.w, 52.0 * k);
                self.search.paint(ui, "apps", bar);
                self.hits.add_in(bar, clip, Hit::Search);
                let q = plain(self.search.text());
                let on = |id: &str| self.v.list(key).any(|a| a == id);
                let mut rows: Vec<_> = self.apps.iter().filter(|a| key != "root.icons" || self.mods.xposed.iter().any(|m| m.id() == a.id)).filter(|a| q.is_empty() && (!a.system || on(&a.id)) || !q.is_empty() && plain(&format!("{} {}", a.name, a.id)).contains(&q)).collect();
                rows.sort_by_key(|a| plain(&a.name));
                let rows = rows.into_iter().map(|a| (a.name.clone(), a.id.clone(), on(&a.id), Hit::App(a.id.clone()))).collect();
                self.list(ui, rows, clip, from + 66.0 * k, clip)
            }
            Place::Walls => self.walls_page(ui, clip, from, clip),
            Place::Looks | Place::Arrange => from,
            Place::About(_) => self.about_page(ui, clip, from, clip),
            Place::AllApps => {
                let bar = Rect::new(clip.x, from, clip.w, 52.0 * k);
                self.search.paint(ui, "apps", bar);
                self.hits.add_in(bar, clip, Hit::Search);
                let q = plain(self.search.text());
                let mut rows: Vec<_> = self.apps.iter().filter(|a| q.is_empty() && (!a.system || a.id.starts_with("org.leafy.")) || !q.is_empty() && plain(&format!("{} {}", a.name, a.id)).contains(&q)).collect();
                rows.sort_by_key(|a| plain(&a.name));
                let n = rows.len();
                let mut y = from + 66.0 * k;
                for (i, a) in rows.into_iter().enumerate() {
                    let r = Rect::new(clip.x, y, clip.w, 62.0 * k);
                    y += r.h + 3.0 * k;
                    if r.bottom() < clip.y || r.y > clip.bottom() {
                        continue;
                    }
                    ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, n, 24.0 * k, 6.0 * k), ui.theme.card());
                    let name = ui::fit(ui, &a.name, BOLD, 15.0, r.w - 70.0 * k);
                    ui::label(ui, &name, BOLD, 15.0, r.x + 20.0 * k, r.y + 22.0 * k, c.on_surface, r);
                    let id = ui::fit(ui, &a.id, REGULAR, 12.5, r.w - 70.0 * k);
                    ui::label(ui, &id, REGULAR, 12.5, r.x + 20.0 * k, r.y + 42.0 * k, c.on_surface_variant, r);
                    ui::icon(ui, Rect::new(r.right() - 42.0 * k, r.y, 30.0 * k, r.h), g::CHEVRON_RIGHT, 20.0, c.on_surface_variant);
                    self.hits.add_in(r, clip, Hit::Open(Place::About(a.id.clone())));
                }
                y
            }
            Place::Rules => self.rules_page(ui, clip, from, clip),
            Place::Rule(i) => self.rule_page(ui, i, clip, from, clip),
            Place::RuleApp(slot) => {
                let bar = Rect::new(clip.x, from, clip.w, 52.0 * k);
                self.search.paint(ui, "apps", bar);
                self.hits.add_in(bar, clip, Hit::Search);
                let q = plain(self.search.text());
                let now = self.stack.iter().rev().find_map(|p| if let Place::Rule(i) = p { self.all_rules().into_iter().nth(*i) } else { None }).map(|r| if slot == 0 { r.word } else { r.todo.get(slot - 1).map_or(String::new(), |t| t.1.clone()) }).unwrap_or_default();
                let ours = |id: &str| id.starts_with("org.leafy.");
                let mut rows: Vec<_> = self.apps.iter().filter(|a| q.is_empty() && (!a.system || ours(&a.id) || a.id == now) || !q.is_empty() && plain(&format!("{} {}", a.name, a.id)).contains(&q)).collect();
                rows.sort_by_key(|a| plain(&a.name));
                let rows = rows.into_iter().map(|a| (a.name.clone(), a.id.clone(), a.id == now, Hit::Rule(rules::RuleHit::Chosen(a.id.clone())))).collect();
                self.list(ui, rows, clip, from + 66.0 * k, clip)
            }
            Place::Modules => from,
            Place::Xposed(ref id) => self.xposed_page(ui, id, clip, from, clip),
            Place::Root(ref id) => self.root_page(ui, id, clip, from, clip),
            Place::Pin(key) => {
                let mut y = from;
                let hint = leafy_schema::find(key).map_or("", |s| say(s.hint));
                for line in wrap(ui, hint, 14.0, clip.w - 8.0 * k) {
                    ui::label(ui, &line, REGULAR, 14.0, clip.x + 4.0 * k, y + 10.0 * k, c.on_surface_variant, clip);
                    y += 20.0 * k;
                }
                y += 12.0 * k;
                for (i, l) in self.pin.iter_mut().enumerate() {
                    let r = Rect::new(clip.x, y, clip.w, 52.0 * k);
                    l.paint(ui, ["pin", "again"][i], r);
                    self.hits.add(r, Hit::Search);
                    y += 60.0 * k;
                }
                let half = (clip.w - 8.0 * k) * 0.5;
                let (a, b) = (Rect::new(clip.x, y, half, 50.0 * k), Rect::new(clip.x + half + 8.0 * k, y, half, 50.0 * k));
                ui::pill_button(ui, "drop", a, Some(glyph::TRASH), say(("Remove", "Usuń")), false);
                ui::pill_button(ui, "save", b, Some(glyph::CHECK), say(("Save", "Zapisz")), true);
                self.hits.add(a, Hit::DropPin(key));
                self.hits.add(b, Hit::SavePin(key));
                ui::label(ui, self.note, REGULAR, 14.0, clip.x + 4.0 * k, y + 74.0 * k, c.on_surface, clip);
                y + 90.0 * k
            }
        };
        ui::clip_page(ui, start, clip);
        scroll.fit(clip, end - from + 16.0 * k);
        scroll.bar(ui);
        self.scrolls.insert(id, scroll);
        if self.stack.last() == Some(&Place::Walls) {
            self.wall_seen(ui, area);
        }
        if self.stack.last() == Some(&Place::Looks) {
            self.looks_page(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, area: Rect, ev: &Ev) {
        match ev {
            Ev::Down { x, y, .. } => self.press(cx, *x, *y),
            Ev::Move(x, _) if self.looks.dragged() => {
                self.look_move(*x);
                cx.redraw();
            }
            Ev::Up { x, .. } if self.looks.dragged() => {
                self.look_up(*x, crate::host::surface().w);
                cx.redraw();
            }
            Ev::Move(x, _) if self.walls.drag.is_some() => {
                self.walls.drag = self.walls.drag.map(|d| (d.0, *x));
                cx.redraw();
            }
            Ev::Up { .. } if self.walls.drag.is_some() => {
                self.wall_up(area.w);
                cx.redraw();
            }
            Ev::Move(x, _) if self.strip.is_some() => {
                let (_, step, n) = self.strip_at;
                if let Some(d) = &mut self.strip {
                    let was = (d.from - (d.x - d.start) / step).round();
                    let dt = d.at.elapsed().as_secs_f32().max(0.004);
                    d.speed = d.speed * 0.5 + (*x - d.x) / dt * 0.5;
                    (d.x, d.at) = (*x, std::time::Instant::now());
                    let new = (d.from - (d.x - d.start) / step).round();
                    if new != was && new >= 0.0 && (new as usize) < n {
                        crate::feel::step();
                    }
                }
                cx.redraw();
            }
            Ev::Up { x, .. } if self.strip.is_some() => {
                let (at, step, n) = self.strip_at;
                let d = self.strip.take().unwrap();
                let moved = (*x - d.start).abs() > 6.0;
                // Thrown: a little further. Touched: the one under the finger.
                let speed = if d.at.elapsed().as_millis() < 80 { d.speed } else { 0.0 };
                let to = if moved { d.from - (*x - d.start + speed * 0.14) / step } else { at + (*x - area.x - area.w * 0.5) / step };
                let to = to.round().clamp(0.0, n as f32 - 1.0) as usize;
                let key = "lock.clock";
                let Some(Kind::Pick(options)) = pages().iter().flat_map(|p| &p.items).find_map(|i| match i {
                    Item::Setting(s) if s.key == key => Some(&s.kind),
                    _ => None,
                }) else { return };
                if self.v.get(key) != options[to].0 {
                    self.set(key, options[to].0);
                }
                cx.redraw();
            }
            Ev::Move(x, y) if self.held.is_some() => {
                self.drag(*x, *y);
                cx.redraw();
            }
            Ev::Up { .. } => {
                if self.held.take().is_some() {
                    self.save();
                    cx.redraw();
                }
            }
            Ev::Move(x, y) => {
                if matches!(self.hits.at(*x, *y), Some(Hit::Field(_) | Hit::Search | Hit::Rule(rules::RuleHit::Field(_)))) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Scroll { .. } if self.walls.seen.is_some() => {}
            Ev::Scroll { .. } => {
                let id = format!("{:?}", self.stack.last().unwrap_or(&Place::Home));
                if let Some(s) = self.scrolls.get_mut(&id) {
                    s.event(cx, ev);
                }
            }
            Ev::Drop { files, .. } => {
                self.go_to(files.first().cloned());
                cx.redraw();
            }
            Ev::Key(k) => match k.sym {
                sym::ESCAPE => {
                    self.blur();
                    if !self.search.edit.text.is_empty() {
                        self.search.edit.set("");
                    } else if self.walls.seen.is_some() {
                        self.walls.seen = None;
                    } else if self.stack.len() > 1 {
                        self.leave();
                    }
                    cx.redraw();
                }
                sym::RETURN | sym::KP_ENTER => {
                    self.blur();
                    if self.stack.last() == Some(&Place::Walls) {
                        let words = self.search.text().to_string();
                        self.walls.find(&words);
                    }
                    cx.redraw();
                }
                _ => {
                    let lines = self.fields.values_mut().chain(self.words.values_mut()).chain(self.pin.iter_mut()).chain(std::iter::once(&mut self.search));
                    for l in lines {
                        l.key(cx, k);
                    }
                }
            },
            _ => {}
        }
    }

    fn canvas(&self, x: f32, y: f32) -> bool {
        self.stack.last() == Some(&Place::Arrange) && self.hits.at(x, y).is_none()
    }

    fn finger(&mut self, cx: &mut Cx, f: &crate::app::Finger) {
        self.arrange_finger(cx.scale, f);
        cx.redraw();
    }

    fn told(&mut self, what: &str) {
        if let Some(page) = what.strip_prefix("open\n") {
            self.go_to(Some(page.into()));
        }
    }

    fn closing(&mut self) {
        self.blur();
    }

    fn wakeup(&self) -> Option<std::time::Duration> {
        if self.clocks_coming.is_some() {
            return Some(std::time::Duration::from_millis(60));
        }
        if self.stack.last() == Some(&Place::Arrange) && self.arrange.busy() {
            return Some(std::time::Duration::from_millis(16));
        }
        if self.stack.last() == Some(&Place::Looks) && self.looks.busy() {
            return Some(std::time::Duration::from_millis(60));
        }
        if self.stack.last() == Some(&Place::Walls) {
            return Some(std::time::Duration::from_millis(if self.walls.busy() { 60 } else { 800 }));
        }
        if self.updates() {
            return Some(std::time::Duration::from_millis(400));
        }
        if self.rooted() || self.phoned() {
            return Some(std::time::Duration::from_millis(400));
        }
        matches!(self.stack.last(), Some(Place::About(_) | Place::AllApps | Place::Apps(_) | Place::Modules | Place::Xposed(_) | Place::Root(_) | Place::Rules | Place::RuleApp(_) | Place::Rule(_))).then(|| std::time::Duration::from_millis(400))
    }

    /// The lists come from Java and from leafyd, as files.
    fn poll(&mut self) -> bool {
        if let Some(Ok(v)) = self.clocks_coming.as_ref().map(|c| c.try_recv()) {
            self.clocks = v.into_iter().map(std::sync::Arc::new).collect();
            self.clocks_coming = None;
            return true;
        }
        if self.stack.last() == Some(&Place::Arrange) {
            return self.arrange.poll();
        }
        if self.stack.last() == Some(&Place::Looks) {
            return self.looks_poll();
        }
        if self.stack.last() == Some(&Place::Walls) {
            let any = self.walls.poll();
            if self.walls.locked() {
                self.look_snap();
            }
            return any;
        }
        if self.updates() {
            let stamp = std::fs::metadata(self.files.join("update")).and_then(|m| m.modified()).ok();
            return std::mem::replace(&mut self.update_stamp, stamp) != stamp;
        }
        if matches!(self.stack.last(), Some(Place::About(_))) {
            return self.about.poll();
        }
        if self.phoned() {
            let clock = self.v.get("lock.clock").to_string();
            return self.device.poll(&clock);
        }
        if self.rooted() || matches!(self.stack.last(), Some(Place::Xposed(_) | Place::Root(_))) {
            return self.mods_poll();
        }
        let stamp = std::fs::metadata(self.files.join("apps.tsv")).and_then(|m| m.modified()).ok();
        if stamp.is_none() || stamp == self.apps_stamp {
            return false;
        }
        self.apps_stamp = stamp;
        self.read_apps();
        true
    }
}
