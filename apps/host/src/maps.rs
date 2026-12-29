//! Maps: the world drawn here (`mapdraw`), places, routes and the way told aloud.

use crate::app::{sym, App, Cx, Ev, Finger, Tip, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::mapdraw::{self, Kind, Paint, Word};
use crate::pocket::{self, l, Later, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

type At = (f64, f64);
type Key = (u32, u32, u32);

/// Latitude and longitude to the square world, 0…1, and back.
fn flat((lat, lon): At) -> At {
    let s = lat.clamp(-85.05, 85.05).to_radians().sin();
    ((lon + 180.0) / 360.0, 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI))
}

fn round((x, y): At) -> At {
    ((std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees(), x * 360.0 - 180.0)
}

fn metres(a: At, b: At) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let h = ((lb - la) * 0.5).sin().powi(2) + la.cos() * lb.cos() * ((b.1 - a.1).to_radians() * 0.5).sin().powi(2);
    12_742_000.0 * h.sqrt().min(1.0).asin()
}

fn far(m: f64) -> String {
    match m {
        m if m < 950.0 => format!("{} m", ((m / 10.0).round() * 10.0).max(10.0)),
        m if m < 9950.0 => format!("{:.1} km", m / 1000.0).replace('.', if leafy_core::i18n::is_polish() { "," } else { "." }),
        m => format!("{:.0} km", m / 1000.0),
    }
}

fn long(s: f64) -> String {
    let m = (s / 60.0).round().max(1.0) as i64;
    if m < 60 { format!("{m} min") } else { format!("{} h {:02} min", m / 60, m % 60) }
}

/// Google's packed line, as OSRM sends it.
fn unpack(s: &str) -> Vec<At> {
    let (mut out, mut at, mut b) = (Vec::new(), [0i64; 2], s.bytes());
    'all: loop {
        for v in &mut at {
            let (mut r, mut n) = (0i64, 0);
            loop {
                let Some(c) = b.next() else { break 'all };
                let c = c as i64 - 63;
                r |= (c & 31) << n;
                n += 5;
                if c < 32 || n > 40 {
                    break;
                }
            }
            *v += if r & 1 == 1 { !(r >> 1) } else { r >> 1 };
        }
        out.push((at[0] as f64 / 1e5, at[1] as f64 / 1e5));
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
struct Place {
    name: String,
    rest: String,
    at: At,
}

#[derive(Clone, Debug)]
struct Step {
    /// From the start of the way to where it is done.
    at: f64,
    kind: String,
    side: String,
    street: String,
    exit: usize,
}

struct Way {
    metres: f64,
    seconds: f64,
    line: Vec<At>,
    /// How far along each point is.
    along: Vec<f64>,
    steps: Vec<Step>,
}

impl Step {
    fn words(&self) -> String {
        let pl = leafy_core::i18n::is_polish();
        let side = match (self.side.as_str(), pl) {
            ("left", true) => "w lewo",
            ("right", true) => "w prawo",
            ("sharp left", true) => "ostro w lewo",
            ("sharp right", true) => "ostro w prawo",
            ("slight left", true) => "lekko w lewo",
            ("slight right", true) => "lekko w prawo",
            ("uturn", true) => "zawróć",
            (_, true) => "prosto",
            ("uturn", _) => "back",
            ("straight" | "", _) => "straight on",
            (s, _) => s,
        };
        let what = match (self.kind.as_str(), pl) {
            ("arrive", true) => return "jesteś na miejscu".into(),
            ("arrive", _) => return "you are there".into(),
            ("depart", true) => "ruszaj".to_string(),
            ("depart", _) => "set off".into(),
            ("roundabout" | "rotary", true) => format!("na rondzie {} zjazd", self.exit.max(1)),
            ("roundabout" | "rotary", _) => format!("at the roundabout take exit {}", self.exit.max(1)),
            ("merge", true) => "włącz się do ruchu".into(),
            ("merge", _) => "merge".into(),
            ("off ramp", true) => format!("zjedź {side}"),
            ("off ramp", _) => format!("take the exit {side}"),
            ("fork", true) => format!("trzymaj się {}", if self.side.contains("left") { "lewej strony" } else { "prawej strony" }),
            ("fork", _) => format!("keep {side}"),
            (_, true) if self.side == "uturn" => "zawróć".into(),
            (_, true) if matches!(self.side.as_str(), "straight" | "") => "jedź prosto".into(),
            (_, true) => format!("skręć {side}"),
            (_, _) if self.side == "straight" => "go straight on".into(),
            _ => format!("turn {side}"),
        };
        if self.street.is_empty() { what } else { format!("{what}, {}", self.street) }
    }
    /// Which way the arrow points, in quarters of a right angle from ahead.
    fn sign(&self) -> char {
        match self.kind.as_str() {
            "arrive" => g::HOME,
            "roundabout" | "rotary" => g::REFRESH,
            _ if self.side.contains("left") => g::ARROW_BACK,
            _ if self.side.contains("right") => g::ARROW_FORWARD,
            _ if self.side == "uturn" => g::UNDO,
            _ => g::EXPAND_LESS,
        }
    }
}

fn way(text: &str) -> Option<Way> {
    let mut rows = text.lines();
    let first: Vec<&str> = rows.next()?.split('\t').collect();
    let line = unpack(first.get(2)?);
    let mut along = vec![0.0];
    for p in line.windows(2) {
        along.push(along.last()? + metres(p[0], p[1]));
    }
    let mut steps = Vec::new();
    let mut at = 0.0;
    for r in rows {
        let f: Vec<&str> = r.split('\t').collect();
        if f.len() < 5 {
            continue;
        }
        steps.push(Step { at, kind: f[1].into(), side: f[2].into(), street: f[3].into(), exit: f[4].parse().unwrap_or(0) });
        at += f[0].parse::<f64>().ok()?;
    }
    (line.len() > 1).then(|| Way { metres: first[0].parse().unwrap_or(0.0), seconds: first[1].parse().unwrap_or(0.0), line, along, steps })
}

impl Way {
    /// The nearest point: how far along it is and how far from it we are.
    fn near(&self, p: At) -> (f64, f64, At) {
        let k = p.0.to_radians().cos();
        let mut best = (0.0, f64::MAX, p);
        for (i, w) in self.line.windows(2).enumerate() {
            let (ax, ay, bx, by) = ((w[0].1 - p.1) * k, w[0].0 - p.0, (w[1].1 - p.1) * k, w[1].0 - p.0);
            let (dx, dy) = (bx - ax, by - ay);
            let t = if dx == 0.0 && dy == 0.0 { 0.0 } else { (-(ax * dx + ay * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0) };
            let d = ((ax + t * dx).powi(2) + (ay + t * dy).powi(2)).sqrt() * 111_195.0;
            if d < best.1 {
                best = (self.along[i] + (self.along[i + 1] - self.along[i]) * t, d, (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
            }
        }
        best
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Field,
    Clear,
    Row(usize),
    Me,
    Plan,
    Mode(usize),
    Go,
    End,
    Voice,
    Star,
    Share,
    Close,
    Nothing,
}

const MODES: [&str; 3] = ["car", "bike", "foot"];

struct Tile {
    image: Arc<Image>,
    words: Vec<Word>,
    used: u64,
}

struct Pinch {
    /// Fingers down: number, where.
    all: Vec<(i32, f32, f32)>,
    from: (f32, f32),
    since: Instant,
    moved: bool,
    held: bool,
    speed: (f32, f32),
    last: Instant,
}

pub struct Maps {
    centre: At,
    zoom: f64,
    /// Where the view flies to.
    fly: Option<(At, f64)>,
    glide: (f32, f32),
    screen: Rect,
    scale: f32,
    tiles: HashMap<Key, Tile>,
    raw: HashMap<Key, Arc<Vec<u8>>>,
    failed: HashMap<Key, Instant>,
    paint: Option<Paint>,
    work: [Later<(Key, Option<Arc<Vec<u8>>>, Option<(Image, Vec<Word>)>)>; 3],
    doing: Vec<Key>,
    wanted: Vec<Key>,
    frame: u64,
    here: Option<(At, f32, f32, f32)>,
    centred: bool,
    follow: bool,
    find: Line,
    typing: bool,
    kept: Vec<Place>,
    found: Vec<Place>,
    seek: Later<Vec<Place>>,
    what: Later<Vec<Place>>,
    place: Option<Place>,
    mode: usize,
    route: Later<Option<Way>>,
    way: Option<Way>,
    planned: bool,
    going: bool,
    lost: u32,
    voice: bool,
    /// The step last spoken of and how near it was.
    told: (usize, u8),
    fingers: Option<Pinch>,
    tapped: Option<(Instant, f32, f32)>,
    covers: Vec<Rect>,
    spots: Vec<(Rect, Place)>,
    note: Option<(String, Instant)>,
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default()).join(name)
}

fn places(text: &str) -> Vec<Place> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() > 3).then(|| Some(Place { name: f[0].into(), rest: f[1].into(), at: (f[2].parse().ok()?, f[3].parse().ok()?) }))?
        })
        .collect()
}

impl Maps {
    pub fn new() -> Maps {
        let seen: Vec<f64> = std::fs::read_to_string(file("view")).unwrap_or_default().split(' ').filter_map(|v| v.parse().ok()).collect();
        let (centre, zoom) = if seen.len() > 2 { ((seen[0], seen[1]), seen[2].clamp(2.0, 19.0)) } else { (flat((52.1, 19.4)), 6.0) };
        sys::part("may", "ask");
        Maps {
            centre,
            zoom,
            fly: None,
            glide: (0.0, 0.0),
            screen: Rect::default(),
            scale: 1.0,
            tiles: HashMap::new(),
            raw: HashMap::new(),
            failed: HashMap::new(),
            paint: None,
            work: Default::default(),
            doing: Vec::new(),
            wanted: Vec::new(),
            frame: 0,
            here: None,
            centred: seen.len() > 2,
            follow: false,
            find: Line::new("", l("Where to?", "Dokąd?"), g::SEARCH),
            typing: false,
            kept: places(&std::fs::read_to_string(file("places")).unwrap_or_default()),
            found: Vec::new(),
            seek: Later::default(),
            what: Later::default(),
            place: None,
            mode: 0,
            route: Later::default(),
            way: None,
            planned: false,
            going: false,
            lost: 0,
            voice: true,
            told: (usize::MAX, 0),
            fingers: None,
            tapped: None,
            covers: Vec::new(),
            spots: Vec::new(),
            note: None,
            scroll: Scroll::default(),
            hits: Hits::new(),
            pressed: None,
        }
    }

    fn save(&self) {
        let _ = std::fs::write(file("places"), self.kept.iter().map(|p| format!("{}\t{}\t{}\t{}\n", p.name, p.rest, p.at.0, p.at.1)).collect::<String>());
    }

    /// Pixels in the whole world now.
    fn world(&self) -> f64 {
        256.0 * self.scale as f64 * 2f64.powf(self.zoom)
    }
    fn to(&self, p: At) -> (f32, f32) {
        let w = self.world();
        (self.screen.x + self.screen.w * 0.5 + ((p.0 - self.centre.0) * w) as f32, self.screen.y + self.screen.h * 0.5 + ((p.1 - self.centre.1) * w) as f32)
    }
    fn from(&self, x: f32, y: f32) -> At {
        let w = self.world();
        (self.centre.0 + (x - self.screen.x - self.screen.w * 0.5) as f64 / w, self.centre.1 + (y - self.screen.y - self.screen.h * 0.5) as f64 / w)
    }
    fn hold(&mut self) {
        self.zoom = self.zoom.clamp(2.0, 20.0);
        self.centre = (self.centre.0.clamp(0.0, 1.0), self.centre.1.clamp(0.0, 1.0));
    }
    /// Nearer or farther, with what is under (x, y) staying there.
    fn zoom_at(&mut self, by: f64, x: f32, y: f32) {
        let was = self.from(x, y);
        self.zoom = (self.zoom + by).clamp(2.0, 20.0);
        let now = self.from(x, y);
        self.centre = (self.centre.0 + was.0 - now.0, self.centre.1 + was.1 - now.1);
        self.hold();
    }

    fn show(&mut self, p: Place, fly: bool) {
        if fly {
            self.fly = Some((flat(p.at), self.zoom.max(15.5)));
        }
        self.follow = false;
        self.place = Some(p);
        self.way = None;
        self.planned = false;
    }

    fn search(&mut self) {
        let q = self.find.text().to_string();
        if q.is_empty() || self.seek.busy() {
            return;
        }
        let (a, b) = (round(self.from(self.screen.x, self.screen.y)), round(self.from(self.screen.right(), self.screen.bottom())));
        self.found.clear();
        self.seek.start(move || places(&sys::part("find", &format!("{q}\n{},{},{},{}", a.1, a.0, b.1, b.0))));
        sys::call_bool("setKeyboard", false);
    }

    fn plan(&mut self) {
        let (Some(p), Some(h)) = (&self.place, &self.here) else {
            if sys::part("may", "ask").is_empty() || self.here.is_none() {
                self.say(l("I don't know where you are yet", "Nie wiem jeszcze, gdzie jesteś"));
            }
            return;
        };
        if self.route.busy() {
            return;
        }
        let ask = format!("{} {},{};{},{}", MODES[self.mode], h.0 .1, h.0 .0, p.at.1, p.at.0);
        self.planned = true;
        self.route.start(move || way(&sys::part("route", &ask)));
    }

    fn say(&mut self, t: &str) {
        self.note = Some((t.into(), Instant::now()));
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Field => {
                self.typing = true;
                self.find.focused = true;
                self.scroll = Scroll::default();
                sys::call_bool("setKeyboard", true);
            }
            Hit::Clear => {
                self.find.edit.set("");
                self.found.clear();
            }
            Hit::Row(i) => {
                let p = if self.found.is_empty() { self.kept.get(i) } else { self.found.get(i) }.cloned();
                self.leave_search();
                if let Some(p) = p {
                    self.show(p, true);
                }
            }
            Hit::Me => {
                if sys::part("may", "ask").is_empty() {
                    return;
                }
                match &self.here {
                    Some(h) => {
                        self.fly = Some((flat(h.0), self.zoom.max(15.0)));
                        self.follow = true;
                    }
                    None => self.say(l("Looking for you…", "Szukam cię…")),
                }
            }
            Hit::Plan => self.plan(),
            Hit::Mode(i) => {
                self.mode = i;
                self.way = None;
                self.plan();
            }
            Hit::Go => {
                self.going = true;
                self.follow = true;
                self.told = (usize::MAX, 0);
                sys::part("follow", "1");
                self.guide();
                if let Some(h) = &self.here {
                    self.fly = Some((flat(h.0), 17.0));
                }
            }
            Hit::End => {
                self.going = false;
                self.follow = false;
                self.way = None;
                self.planned = false;
                sys::part("follow", "0");
            }
            Hit::Voice => self.voice = !self.voice,
            Hit::Star => {
                if let Some(p) = self.place.clone() {
                    match self.kept.iter().position(|k| k.at == p.at) {
                        Some(i) => drop(self.kept.remove(i)),
                        None => self.kept.insert(0, p),
                    }
                    self.save();
                }
            }
            Hit::Share => {
                if let Some(p) = &self.place {
                    sys::part("share", &format!("{}\nhttps://www.openstreetmap.org/?mlat={:.5}&mlon={:.5}#map=17/{:.5}/{:.5}", p.name, p.at.0, p.at.1, p.at.0, p.at.1));
                }
            }
            Hit::Close => self.back(),
            Hit::Nothing => {}
        }
    }

    fn leave_search(&mut self) {
        self.typing = false;
        self.find.focused = false;
        sys::call_bool("setKeyboard", false);
    }

    fn back(&mut self) {
        if self.typing {
            self.leave_search();
        } else if self.going {
            self.act(Hit::End);
        } else if self.planned || self.way.is_some() {
            self.way = None;
            self.planned = false;
        } else {
            self.place = None;
        }
    }

    /// Where we are on the way, and what to say now.
    fn guide(&mut self) {
        let (Some(h), Some(w)) = (&self.here, &self.way) else { return };
        let (at, off, _) = w.near(h.0);
        // Lost: a new way from here.
        if off > 45.0 + h.1 as f64 {
            self.lost += 1;
            if self.lost > 3 && !self.route.busy() {
                self.lost = 0;
                self.told = (usize::MAX, 0);
                self.plan();
            }
            return;
        }
        self.lost = 0;
        let Some((i, s)) = w.steps.iter().enumerate().find(|(_, s)| s.at > at + 4.0) else { return };
        let left = s.at - at;
        // By car, there is less time.
        let (first, near) = if self.mode == 0 { ((h.3 as f64 * 18.0).max(220.0), (h.3 as f64 * 4.0).max(45.0)) } else { (90.0, 22.0) };
        let stage = if left <= near { 2 } else if left <= first { 1 } else { 0 };
        if self.told.0 == i && self.told.1 >= stage {
            return;
        }
        let fresh = self.told.0 != i;
        self.told = (i, stage);
        let words = s.words();
        let t = match stage {
            2 => words,
            _ if stage == 1 || fresh => {
                let far = if left < 950.0 { format!("{} {}", ((left / 50.0).round() * 50.0).max(50.0), l("metres", "metrów")) } else { format!("{:.0} km", left / 1000.0) };
                if leafy_core::i18n::is_polish() { format!("Za {far} {words}") } else { format!("In {far}, {words}") }
            }
            _ => return,
        };
        if self.voice {
            sys::part("say", &t);
        }
    }

    fn visible(&self) -> (u32, Vec<(Key, Rect)>) {
        let z = self.zoom.round().clamp(2.0, 19.0) as u32;
        let n = 1u32 << z;
        let (a, b) = (self.from(0.0, 0.0), self.from(self.screen.right() + self.screen.x, self.screen.bottom() + 200.0 * self.scale));
        let i = |v: f64| (v * n as f64).floor().clamp(0.0, n as f64 - 1.0) as u32;
        let mut out = Vec::new();
        for y in i(a.1)..=i(b.1) {
            for x in i(a.0)..=i(b.0) {
                let p = self.to((x as f64 / n as f64, y as f64 / n as f64));
                let q = self.to(((x + 1) as f64 / n as f64, (y + 1) as f64 / n as f64));
                out.push(((z, x, y), Rect::new(p.0.round(), p.1.round(), q.0.round() - p.0.round(), q.1.round() - p.1.round())));
            }
        }
        // From the middle outwards.
        let mid = (self.screen.x + self.screen.w * 0.5, self.screen.y + self.screen.h * 0.5);
        let d = |r: &Rect| (r.x + r.w * 0.5 - mid.0).powi(2) + (r.y + r.h * 0.5 - mid.1).powi(2);
        out.sort_by(|a, b| d(&a.1).total_cmp(&d(&b.1)));
        (z, out)
    }

    fn paint_map(&mut self, ui: &mut Ui) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let paint = Paint::new(ui.theme);
        if self.paint.as_ref() != Some(&paint) {
            self.tiles.clear();
            self.paint = Some(paint.clone());
        }
        self.frame += 1;
        let (w, h) = ui.scene.size;
        ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, paint.land);
        let (z, shown) = self.visible();
        self.wanted.clear();
        let mut words: Vec<(f32, f32, Word)> = Vec::new();
        for (key, r) in &shown {
            if let Some(t) = self.tiles.get_mut(key) {
                t.used = self.frame;
                ui.scene.push_image(*r, 0.0, t.image.clone());
                words.extend(t.words.iter().map(|x| (r.x + x.x * r.w, r.y + x.y * r.h, x.clone())));
                continue;
            }
            self.wanted.push(*key);
            // Until it comes: the same place out of a coarser one.
            for up in 1..=5.min(z) {
                let k = (key.0 - up, key.1 >> up, key.2 >> up);
                if let Some(t) = self.tiles.get_mut(&k) {
                    t.used = self.frame;
                    let n = (1u32 << up) as f32;
                    let big = Rect::new(r.x - (key.1 % (1 << up)) as f32 * r.w, r.y - (key.2 % (1 << up)) as f32 * r.h, r.w * n, r.h * n);
                    let at = ui.scene.cmds.len();
                    ui.scene.push_image(big, 0.0, t.image.clone());
                    ui.scene.clip_from(at, *r);
                    break;
                }
            }
        }
        // The way under the words.
        if let Some(way) = &self.way {
            let done = if self.going { self.here.as_ref().map_or(0.0, |h| way.near(h.0).0) } else { 0.0 };
            for (wide, color) in [(9.0, paint.edge), (6.0, c.primary)] {
                let mut left = 0.0f32;
                let step = 2.4 * s;
                for (i, p) in way.line.windows(2).enumerate() {
                    if way.along[i + 1] < done {
                        continue;
                    }
                    let (a, b) = (self.to(flat(p[0])), self.to(flat(p[1])));
                    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                    if a.0.max(b.0) < -20.0 || a.0.min(b.0) > w + 20.0 || a.1.max(b.1) < -20.0 || a.1.min(b.1) > h + 20.0 {
                        left = 0.0;
                        continue;
                    }
                    let d = wide * s;
                    let mut at = left;
                    while at <= len {
                        let k = if len > 0.0 { at / len } else { 0.0 };
                        let (x, y) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
                        if x > -d && y > -d && x < w + d && y < h + d {
                            ui.scene.push_solid(Rect::new(x - d * 0.5, y - d * 0.5, d, d), d * 0.5, color);
                        }
                        at += step;
                    }
                    left = at - len;
                }
            }
        }
        // Words, the weightier first, each where nothing is yet.
        words.sort_by(|a, b| (a.2.rank, &a.2.text).cmp(&(b.2.rank, &b.2.text)));
        self.spots.clear();
        let mut taken: Vec<(Rect, String)> = Vec::new();
        let halo = paint.land.with_alpha(0.85);
        for (x, y, word) in words {
            if x < -60.0 * s || y < -20.0 || x > w + 60.0 * s || y > h + 20.0 {
                continue;
            }
            let (font, px, ink) = match word.kind {
                Kind::Land => (BOLD, 15.0, c.on_surface_variant),
                Kind::City => (BOLD, if word.rank < 16 { 16.0 } else { 14.0 }, c.on_surface),
                Kind::Town => (BOLD, 12.5, c.on_surface),
                Kind::Water => (REGULAR, 12.0, paint.water.mix(c.on_surface, 0.6)),
                Kind::Street => (REGULAR, 11.0, c.on_surface_variant),
                Kind::Spot => (REGULAR, 11.0, c.on_surface.mix(c.primary, 0.45)),
            };
            let text = ui::fit(ui, &word.text, font, px, 150.0 * s);
            let tw = ui.text.measure(&text, font, px * s);
            let spot = word.kind == Kind::Spot;
            let r = Rect::new(x - tw * 0.5, if spot { y + 5.0 * s } else { y - px * 0.7 * s }, tw, px * 1.4 * s);
            let room = Rect::new(r.x - 5.0 * s, r.y - if spot { 12.0 * s } else { 3.0 * s }, r.w + 10.0 * s, r.h + if spot { 14.0 * s } else { 6.0 * s });
            let over = |o: &Rect| room.x < o.right() && o.x < room.right() && room.y < o.bottom() && o.y < room.bottom();
            if taken.iter().any(|(o, t)| over(o) || *t == word.text && (o.x - r.x).abs() + (o.y - r.y).abs() < 260.0 * s) {
                continue;
            }
            let mid = r.y + r.h * 0.5;
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                ui::label(ui, &text, font, px, r.x + dx * s, mid + dy * s, halo, Rect::new(0.0, 0.0, w, h));
            }
            ui::label(ui, &text, font, px, r.x, mid, ink, Rect::new(0.0, 0.0, w, h));
            if spot {
                ui.scene.push_solid(Rect::new(x - 4.5 * s, y - 4.5 * s, 9.0 * s, 9.0 * s), 4.5 * s, halo);
                ui.scene.push_solid(Rect::new(x - 3.0 * s, y - 3.0 * s, 6.0 * s, 6.0 * s), 3.0 * s, c.primary);
                self.spots.push((room, Place { name: word.text.clone(), rest: String::new(), at: round(self.from(x, y)) }));
            }
            taken.push((room, word.text));
        }
        // Us.
        if let Some((p, wide, way, _)) = &self.here {
            let on = if self.going { self.way.as_ref().map(|w| w.near(*p)).filter(|n| n.1 < 30.0).map_or(*p, |n| n.2) } else { *p };
            let (x, y) = self.to(flat(on));
            let r = (*wide as f64 / (40_075_016.0 * p.0.to_radians().cos()) * self.world()) as f32;
            if r > 14.0 * s && r < w {
                ui.scene.push_solid(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, c.primary.with_alpha(0.12));
            }
            if *way >= 0.0 {
                // Where we face: a little one ahead.
                let a = way.to_radians();
                let (hx, hy) = (x + a.sin() * 14.0 * s, y - a.cos() * 14.0 * s);
                ui.scene.push_solid(Rect::new(hx - 5.0 * s, hy - 5.0 * s, 10.0 * s, 10.0 * s), 5.0 * s, c.primary);
            }
            ui.scene.push_shadow_off(Rect::new(x - 10.0 * s, y - 10.0 * s, 20.0 * s, 20.0 * s), 1.0 * s, 10.0 * s, Color::BLACK.with_alpha(0.35), 6.0 * s);
            ui.scene.push_solid(Rect::new(x - 10.0 * s, y - 10.0 * s, 20.0 * s, 20.0 * s), 10.0 * s, Color::WHITE);
            ui.scene.push_solid(Rect::new(x - 7.0 * s, y - 7.0 * s, 14.0 * s, 14.0 * s), 7.0 * s, c.primary);
        }
        if let Some(p) = &self.place {
            let (x, y) = self.to(flat(p.at));
            // A drop standing on its point.
            let d = 34.0 * s;
            let r = Rect::new(x - d * 0.5, y - d - 8.0 * s, d, d);
            ui.scene.push_solid(Rect::new(x - 3.0 * s, y - 3.0 * s, 6.0 * s, 6.0 * s), 3.0 * s, c.tertiary);
            ui.scene.push_solid(Rect::new(x - 1.5 * s, y - 12.0 * s, 3.0 * s, 12.0 * s), 1.5 * s, c.tertiary);
            ui.scene.push_solid(r, d * 0.5, c.tertiary);
            ui.scene.push_solid(ui::scaled(r, 0.36), d * 0.2, c.on_tertiary);
        }
        // What was not seen for long goes.
        if self.tiles.len() > 90 {
            let mut ages: Vec<u64> = self.tiles.values().map(|t| t.used).collect();
            ages.sort_unstable();
            let line = ages[ages.len() - 60];
            self.tiles.retain(|_, t| t.used >= line);
        }
        if self.raw.len() > 40 {
            self.raw.clear();
        }
    }

    fn panel(&mut self, ui: &mut Ui, r: Rect) {
        let c = ui.theme.roles.clone();
        ui.scene.push_shadow_off(r, 2.0 * ui.scale, ui.theme.r(26.0) * ui.scale, Color::BLACK.with_alpha(0.25), 14.0 * ui.scale);
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(26.0) * ui.scale), c.container.with_alpha(0.94));
        self.covers.push(r);
        self.hits.add(r, Hit::Nothing);
    }

    fn paint_place(&mut self, ui: &mut Ui, area: Rect, p: Place) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let way = self.way.as_ref().map(|w| (w.metres, w.seconds));
        let high = if self.planned { 196.0 } else { 154.0 } * s;
        let r = Rect::new(area.x + 10.0 * s, area.bottom() - high - 10.0 * s, area.w - 20.0 * s, high);
        self.panel(ui, r);
        let top = Rect::new(r.x, r.y + 6.0 * s, r.w, 72.0 * s);
        let kept = self.kept.iter().any(|k| k.at == p.at);
        let far_ = self.here.as_ref().map(|h| far(metres(h.0, p.at)));
        let under = match (way, far_) {
            (Some((m, t)), _) if self.planned => format!("{} · {}", long(t), far(m)),
            (_, Some(f)) if p.rest.is_empty() => f,
            (_, Some(f)) => format!("{f} · {}", p.rest),
            _ => p.rest.clone(),
        };
        pocket::two(ui, top, r.x + 22.0 * s, r.right() - 158.0 * s, &p.name, &under, c.on_surface, true, r);
        for (i, (ch, hit)) in [(if kept { g::FAVORITE } else { g::STAR }, Hit::Star), (g::SHARE, Hit::Share), (g::CLOSE, Hit::Close)].into_iter().enumerate() {
            let b = Rect::new(r.right() - 150.0 * s + i as f32 * 46.0 * s, top.y + 15.0 * s, 42.0 * s, 42.0 * s);
            ui::icon_button(ui, &format!("p{i}"), b, ch, false, true);
            self.hits.add(b, hit);
        }
        let b = Rect::new(r.x + 14.0 * s, r.bottom() - 66.0 * s, r.w - 28.0 * s, 52.0 * s);
        if self.planned {
            let m = Rect::new(b.x, top.bottom() + 2.0 * s, b.w, 44.0 * s);
            let names = [(l("By car", "Autem"), '\0'), (l("By bike", "Rowerem"), '\0'), (l("On foot", "Pieszo"), '\0')];
            for (i, q) in ui::segmented(ui, "mode", m, &names, self.mode).into_iter().enumerate() {
                self.hits.add(q, Hit::Mode(i));
            }
            let t = if way.is_some() { l("Start", "Ruszaj") } else if self.route.busy() { l("Looking for a way…", "Szukam drogi…") } else { l("Try again", "Spróbuj jeszcze raz") };
            ui::pill_button(ui, "go", b, Some(g::NAVIGATION), t, true);
            self.hits.add(b, if way.is_some() { Hit::Go } else { Hit::Plan });
        } else {
            ui::pill_button(ui, "plan", b, Some(g::NAVIGATION), l("Directions", "Wyznacz trasę"), true);
            self.hits.add(b, Hit::Plan);
        }
    }

    fn paint_going(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let Some(w) = &self.way else { return };
        let at = self.here.as_ref().map_or(0.0, |h| w.near(h.0).0);
        let next = w.steps.iter().find(|x| x.at > at + 4.0).cloned();
        let left = (w.metres - at).max(0.0);
        let time = w.seconds * left / w.metres.max(1.0);
        if let Some(n) = next {
            let r = Rect::new(area.x + 10.0 * s, area.y + 8.0 * s, area.w - 20.0 * s, 92.0 * s);
            self.panel(ui, r);
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(26.0) * s), c.primary);
            ui::icon(ui, Rect::new(r.x + 14.0 * s, r.y, 56.0 * s, r.h), n.sign(), 40.0, c.on_primary);
            ui::label(ui, &far(n.at - at), BOLD, 24.0, r.x + 84.0 * s, r.y + 32.0 * s, c.on_primary, r);
            let t = ui::fit(ui, &pocket::capital(&n.words()), BOLD, 15.0, r.w - 104.0 * s);
            ui::label(ui, &t, BOLD, 15.0, r.x + 84.0 * s, r.y + 62.0 * s, c.on_primary, r);
        }
        let r = Rect::new(area.x + 10.0 * s, area.bottom() - 86.0 * s, area.w - 20.0 * s, 76.0 * s);
        self.panel(ui, r);
        let when = pocket::hm(pocket::now_ms() + (time * 1000.0) as i64);
        pocket::two(ui, r, r.x + 22.0 * s, r.right() - 170.0 * s, &long(time), &format!("{} · {when}", far(left)), c.on_surface, true, r);
        let b = Rect::new(r.right() - 164.0 * s, r.y + 16.0 * s, 44.0 * s, 44.0 * s);
        ui::icon_button(ui, "voice", b, if self.voice { g::VOLUME_UP } else { g::VOLUME_OFF }, self.voice, true);
        self.hits.add(b, Hit::Voice);
        let b = Rect::new(r.right() - 112.0 * s, r.y + 14.0 * s, 98.0 * s, 48.0 * s);
        ui::pill_button(ui, "end", b, None, l("End", "Koniec"), true);
        self.hits.add(b, Hit::End);
    }

    fn paint_search(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (w, h) = ui.scene.size;
        self.covers.push(Rect::new(0.0, 0.0, w, h));
        self.hits.add(Rect::new(0.0, 0.0, w, h), Hit::Nothing);
        ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, c.container.with_alpha(0.97));
        let f = Rect::new(area.x + 10.0 * s, area.y + 8.0 * s, area.w - 20.0 * s, 54.0 * s);
        self.find.paint(ui, "find", f);
        self.hits.add(f, Hit::Field);
        if !self.find.edit.text.is_empty() {
            let b = Rect::new(f.right() - 48.0 * s, f.y + 5.0 * s, 44.0 * s, 44.0 * s);
            ui::icon(ui, b, g::CLOSE, 20.0, c.on_surface_variant);
            self.hits.add(b, Hit::Clear);
        }
        let list = Rect::new(area.x + PAD * s, f.bottom() + 12.0 * s, area.w - 2.0 * PAD * s, area.bottom() - f.bottom() - 12.0 * s);
        let rows = if self.found.is_empty() { &self.kept } else { &self.found };
        if rows.is_empty() || self.seek.busy() {
            let t = if self.seek.busy() { l("Searching…", "Szukam…") } else { l("Places you keep will be here", "Tu będą zapisane miejsca") };
            pocket::empty(ui, list, g::MAP, t, "");
            return;
        }
        let rows = rows.clone();
        let (row, gap, n) = (66.0 * s, 3.0 * s, rows.len());
        self.scroll.fit(list, n as f32 * (row + gap) + 10.0 * s);
        let at = ui.scene.cmds.len();
        for (i, p) in rows.iter().enumerate() {
            let r = Rect::new(list.x, list.y - self.scroll.at + i as f32 * (row + gap), list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let ink = pocket::plate(ui, &format!("r{i}"), r, ui::row_corners(i, n, ui.theme.r(20.0) * s, 5.0 * s), false);
            let d = self.here.as_ref().map(|h| far(metres(h.0, p.at))).unwrap_or_default();
            let dw = ui.text.measure(&d, BOLD, 13.0 * s);
            ui::label(ui, &d, BOLD, 13.0, r.right() - dw - 16.0 * s, r.y + r.h * 0.5, c.primary, list);
            pocket::two(ui, r, r.x + 18.0 * s, r.right() - dw - 30.0 * s, &p.name, &p.rest, ink, false, list);
            self.hits.add_in(r, list, Hit::Row(i));
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }
}

impl App for Maps {
    fn app_id(&self) -> &'static str {
        "leafy-maps"
    }
    fn title(&self) -> String {
        l("Maps", "Mapy").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn canvas(&self, x: f32, y: f32) -> bool {
        !self.typing && !self.covers.iter().any(|r| r.contains(x, y))
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        (self.screen, self.scale) = (area, s);
        self.hits.clear();
        self.covers.clear();
        self.paint_map(ui);
        if self.typing {
            self.paint_search(ui, area);
        } else {
            let mut foot = 12.0 * s;
            if self.going {
                self.paint_going(ui, area);
                foot = 98.0 * s;
            } else {
                let f = Rect::new(area.x + 10.0 * s, area.y + 8.0 * s, area.w - 20.0 * s, 54.0 * s);
                self.panel(ui, f);
                ui::icon(ui, Rect::new(f.x + 12.0 * s, f.y, 30.0 * s, f.h), g::SEARCH, 21.0, c.on_surface_variant);
                let t = if self.find.text().is_empty() { l("Where to?", "Dokąd?").to_string() } else { self.find.text().to_string() };
                ui::label(ui, &t, REGULAR, 16.0, f.x + 52.0 * s, f.y + f.h * 0.5, c.on_surface_variant, f);
                self.hits.add(f, Hit::Field);
                if let Some(p) = self.place.clone() {
                    self.paint_place(ui, area, p);
                    foot = if self.planned { 216.0 } else { 174.0 } * s;
                }
            }
            if !(self.going && self.follow) {
                let b = Rect::new(area.right() - 68.0 * s, area.bottom() - foot - 58.0 * s, 56.0 * s, 56.0 * s);
                self.covers.push(b);
                ui.scene.push_shadow_off(b, 2.0 * s, 18.0 * s, Color::BLACK.with_alpha(0.25), 10.0 * s);
                ui::pane(ui.scene, ui.theme, b, Corners::uniform(18.0 * s), if self.follow { c.primary } else { c.container.with_alpha(0.94) });
                ui::icon(ui, b, g::MY_LOCATION, 24.0, if self.follow { c.on_primary } else { c.primary });
                self.hits.add(b, Hit::Me);
            }
            let t = "© OpenStreetMap · OpenFreeMap";
            ui::label(ui, t, REGULAR, 9.5, area.x + 14.0 * s, area.bottom() - foot - 2.0 * s, c.on_surface_variant.with_alpha(0.8), Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1));
        }
        pocket::note(ui, area, &mut self.note);
    }

    fn finger(&mut self, cx: &mut Cx, f: &Finger) {
        cx.redraw();
        let now = Instant::now();
        match f.tip {
            Tip::Down => {
                self.fly = None;
                self.glide = (0.0, 0.0);
                match &mut self.fingers {
                    Some(p) => {
                        p.all.push((f.id, f.x, f.y));
                        p.moved = true;
                    }
                    None => self.fingers = Some(Pinch { all: vec![(f.id, f.x, f.y)], from: (f.x, f.y), since: now, moved: false, held: false, speed: (0.0, 0.0), last: now }),
                }
            }
            Tip::Move => {
                let Some(mut p) = self.fingers.take() else { return };
                let mean = |a: &[(i32, f32, f32)]| {
                    let n = a.len() as f32;
                    (a.iter().map(|q| q.1).sum::<f32>() / n, a.iter().map(|q| q.2).sum::<f32>() / n)
                };
                let wide = |a: &[(i32, f32, f32)]| if a.len() < 2 { 0.0 } else { ((a[0].1 - a[1].1).powi(2) + (a[0].2 - a[1].2).powi(2)).sqrt() };
                let (was, before) = (mean(&p.all), wide(&p.all));
                if let Some(q) = p.all.iter_mut().find(|q| q.0 == f.id) {
                    (q.1, q.2) = (f.x, f.y);
                }
                let (at, after) = (mean(&p.all), wide(&p.all));
                if !p.moved && (f.x - p.from.0).abs() + (f.y - p.from.1).abs() > 10.0 * self.scale {
                    p.moved = true;
                    p.last = now;
                    self.follow = false;
                } else if p.moved {
                    let w = self.world();
                    self.centre.0 -= (at.0 - was.0) as f64 / w;
                    self.centre.1 -= (at.1 - was.1) as f64 / w;
                    if before > 20.0 && after > 20.0 {
                        self.zoom_at((after / before).log2() as f64, at.0, at.1);
                    }
                    let dt = (now - p.last).as_secs_f32().max(0.004);
                    p.last = now;
                    let k = (dt * 14.0).min(1.0);
                    p.speed.0 += ((at.0 - was.0) / dt - p.speed.0) * k;
                    p.speed.1 += ((at.1 - was.1) / dt - p.speed.1) * k;
                    self.hold();
                }
                self.fingers = Some(p);
            }
            Tip::Up | Tip::Cancel => {
                let Some(mut p) = self.fingers.take() else { return };
                p.all.retain(|q| q.0 != f.id);
                if !p.all.is_empty() {
                    p.speed = (0.0, 0.0);
                    self.fingers = Some(p);
                    return;
                }
                if f.tip == Tip::Cancel || p.held {
                    return;
                }
                if p.moved {
                    if p.last.elapsed() < Duration::from_millis(60) {
                        self.glide = p.speed;
                    }
                    return;
                }
                if let Some((t, x, y)) = self.tapped.take() {
                    if t.elapsed() < Duration::from_millis(300) && (x - f.x).abs() + (y - f.y).abs() < 60.0 * self.scale {
                        let was = (self.centre, self.zoom);
                        self.zoom_at(1.0, f.x, f.y);
                        self.fly = Some((self.centre, self.zoom));
                        (self.centre, self.zoom) = was;
                        return;
                    }
                }
                self.tapped = Some((now, f.x, f.y));
                let spot = self.spots.iter().find(|(r, _)| r.contains(f.x, f.y)).map(|x| x.1.clone());
                if let (Some(s), false) = (spot, self.going) {
                    self.show(s.clone(), false);
                    self.what.start(move || places(&sys::part("what", &format!("{} {}", s.at.0, s.at.1))).into_iter().map(|p| Place { name: s.name.clone(), rest: if p.name == s.name { p.rest } else { format!("{}, {}", p.name, p.rest) }, at: s.at }).collect());
                }
            }
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if self.typing && self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.typing && self.pressed == Some(Hit::Field) {
                    self.find.press(cx, *x, *y);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if was.is_some() && was == self.hits.at(*x, *y) && !(self.typing && self.scroll.dragged()) {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if self.typing && matches!(k.sym, sym::RETURN | sym::KP_ENTER) => self.search(),
            Ev::Key(k) if self.typing => {
                if self.find.key(cx, k) {
                    self.found.clear();
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.fly.is_some() || self.glide != (0.0, 0.0) || self.note.is_some() || self.fingers.as_ref().is_some_and(|f| !f.moved && !f.held)
    }

    fn tick(&mut self, dt: f32) {
        if let Some((to, zoom)) = self.fly {
            let k = 1.0 - (-dt as f64 * 7.0).exp();
            // From far away: out of the way at once.
            self.zoom += (zoom - self.zoom) * k;
            self.centre.0 += (to.0 - self.centre.0) * k;
            self.centre.1 += (to.1 - self.centre.1) * k;
            let w = self.world();
            if (zoom - self.zoom).abs() < 0.004 && (to.0 - self.centre.0).abs() * w < 0.6 && (to.1 - self.centre.1).abs() * w < 0.6 {
                (self.centre, self.zoom, self.fly) = (to, zoom, None);
            }
        } else if self.glide != (0.0, 0.0) {
            let w = self.world();
            self.centre.0 -= (self.glide.0 * dt) as f64 / w;
            self.centre.1 -= (self.glide.1 * dt) as f64 / w;
            let k = (-dt * 4.2).exp();
            self.glide = (self.glide.0 * k, self.glide.1 * k);
            if self.glide.0.abs() + self.glide.1.abs() < 24.0 {
                self.glide = (0.0, 0.0);
            }
            self.hold();
        }
        // A finger held still: what is here?
        let held = self.fingers.as_ref().filter(|f| !f.moved && !f.held && f.since.elapsed() > Duration::from_millis(480)).map(|f| f.from);
        if let (Some((x, y)), false) = (held, self.going) {
            if let Some(f) = &mut self.fingers {
                f.held = true;
            }
            crate::feel::hold();
            let at = round(self.from(x, y));
            self.show(Place { name: format!("{:.5}, {:.5}", at.0, at.1), rest: String::new(), at }, false);
            self.what.start(move || places(&sys::part("what", &format!("{} {}", at.0, at.1))).into_iter().map(|p| Place { at, ..p }).collect());
        }
    }

    fn wakeup(&self) -> Option<Duration> {
        (!self.wanted.is_empty() || self.work.iter().any(|w| w.busy()) || self.seek.busy() || self.what.busy() || self.route.busy()).then(|| Duration::from_millis(30))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        for i in 0..self.work.len() {
            if let Some((key, raw, tile)) = self.work[i].take() {
                self.doing.retain(|d| *d != key);
                if let Some(raw) = raw {
                    let up = key.0.saturating_sub(14);
                    self.raw.insert((key.0 - up, key.1 >> up, key.2 >> up), raw);
                }
                match tile {
                    Some((image, words)) => drop(self.tiles.insert(key, Tile { image: Arc::new(image), words, used: self.frame })),
                    None => drop(self.failed.insert(key, Instant::now())),
                }
                new = true;
            }
            if self.work[i].busy() {
                continue;
            }
            let next = self.wanted.iter().copied().find(|k| !self.doing.contains(k) && self.failed.get(k).is_none_or(|t| t.elapsed() > Duration::from_secs(6)));
            if let (Some(key), Some(paint)) = (next, self.paint.clone()) {
                self.doing.push(key);
                let up = key.0.saturating_sub(14);
                let base = (key.0 - up, key.1 >> up, key.2 >> up);
                let had = self.raw.get(&base).cloned();
                let s = self.scale;
                self.work[i].start(move || {
                    let raw = had.or_else(|| Some(Arc::new(sys::part_bytes("tile", &format!("{}/{}/{}", base.0, base.1, base.2)))).filter(|d| !d.is_empty()));
                    let tile = raw.as_ref().map(|d| mapdraw::draw(d, base.0, key, (256.0 * s).round() as usize, s, &paint));
                    (key, raw, tile)
                });
            }
        }
        if let Some(f) = self.seek.take() {
            if f.is_empty() {
                self.say(l("Nothing found", "Nic nie znaleziono"));
            }
            self.found = f;
            new = true;
        }
        if let Some(p) = self.what.take().and_then(|p| p.into_iter().next()) {
            if self.place.as_ref().is_some_and(|o| o.at == p.at) {
                self.place = Some(p);
            }
            new = true;
        }
        if let Some(w) = self.route.take() {
            match w {
                Some(w) if self.planned || self.going => {
                    if !self.going {
                        // All of it in sight.
                        let p: Vec<At> = w.line.iter().map(|p| flat(*p)).collect();
                        let edge = |f: fn(f64, f64) -> f64, i: usize| p.iter().map(|q| if i == 0 { q.0 } else { q.1 }).reduce(f).unwrap_or(0.0);
                        let (a, b, c, d) = (edge(f64::min, 0), edge(f64::min, 1), edge(f64::max, 0), edge(f64::max, 1));
                        let s = self.scale as f64;
                        let room = ((self.screen.w as f64 - 70.0 * s) / (c - a).max(1e-7)).min((self.screen.h as f64 - 360.0 * s) / (d - b).max(1e-7));
                        let zoom = (room / (256.0 * s)).log2().clamp(2.0, 17.0);
                        // A little lower: the card covers the foot.
                        let down = 60.0 * s / (256.0 * s * 2f64.powf(zoom));
                        self.fly = Some((((a + c) * 0.5, (b + d) * 0.5 + down), zoom));
                    }
                    self.way = Some(w);
                }
                None if self.planned => self.say(l("No way found", "Nie znaleziono drogi")),
                _ => {}
            }
            new = true;
        }
        new || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "here" => {
                let v: Vec<f64> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                if v.len() < 5 {
                    return;
                }
                self.here = Some(((v[0], v[1]), v[2] as f32, v[3] as f32, v[4] as f32));
                if self.going {
                    self.guide();
                }
                if self.follow || !self.centred {
                    self.fly = Some((flat((v[0], v[1])), if self.going { 17.0 } else { self.zoom.max(if self.centred { 0.0 } else { 14.0 }) }));
                    self.centred = true;
                }
            }
            "allowed" => {
                sys::part("may", "");
            }
            "mute" => self.say(l("There is no voice for your language", "Nie ma głosu dla twojego języka")),
            "open" => {
                if let Some(q) = arg.strip_prefix("find ") {
                    self.find.edit.set(q);
                    self.act(Hit::Field);
                    self.search();
                } else if let Some(p) = arg.strip_prefix("at ") {
                    let f: Vec<&str> = p.splitn(3, ' ').collect();
                    if let (Some(Ok(a)), Some(Ok(b))) = (f.first().map(|v| v.parse::<f64>()), f.get(1).map(|v| v.parse::<f64>())) {
                        let name = f.get(2).filter(|n| !n.is_empty()).map_or(format!("{a:.5}, {b:.5}"), |n| n.to_string());
                        self.centred = true;
                        self.show(Place { name, rest: String::new(), at: (a, b) }, true);
                    }
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self) {
        let _ = std::fs::write(file("view"), format!("{} {} {}", self.centre.0, self.centre.1, self.zoom));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let p = round(flat((52.23, 21.01)));
        assert!((p.0 - 52.23).abs() < 1e-9 && (p.1 - 21.01).abs() < 1e-9);
        assert!((metres((52.0, 21.0), (53.0, 21.0)) - 111_195.0).abs() < 100.0);
    }

    #[test]
    fn a_packed_line() {
        assert_eq!(unpack("_p~iF~ps|U_ulLnnqC"), vec![(38.5, -120.2), (40.7, -120.95)]);
    }
}
