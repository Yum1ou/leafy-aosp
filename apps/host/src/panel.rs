//! The desktop's control centre and notifications as Android's shade. It
//! lives in Android's own interface (`Shade.java`), which tells what is on and
//! does what the tiles say.

use crate::app::{App, Cx, Ev, Finger, Tip, Ui};
use crate::sys;
use leafy_core::config::{Config, ModeSetting};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_core::media::{Media, Repeat};
use leafy_render::png::Image;
use leafy_render::{Corners, TextEngine};
use leafy_shell::cc::{self, CcHit, ControlCenter, Drag, Kind};
use leafy_shell::iconfont::{self, glyph};
use leafy_shell::notify::{wrap_lines, ListFx, RowRelease};
use leafy_shell::{fonts, mediapop};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const SLOP: f32 = 8.0;
const HOLD: Duration = Duration::from_millis(420);
const ROW: f32 = 76.0;

#[derive(Default, Clone)]
struct Note {
    id: u32,
    app: String,
    when: String,
    title: String,
    body: String,
    clearable: bool,
    actions: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// The list of networks or devices scrolls.
    Near,
    /// Not yet a tap or a drag.
    Pending,
    /// The closed sheet comes down with it.
    Pull,
    /// The open one is pushed up or down.
    Sheet,
    Scroll,
    /// A slider, or a tile while editing: `cc.drag` knows.
    Held,
    Note,
    Player,
    /// Up and down a light's steps: which light.
    Lamp(usize),
    Dead,
}

/// The torch held: its steps, as large as a thumb. The Glyph beside it.
#[derive(Default)]
struct Lamps {
    open: bool,
    spring: Option<leafy_core::spring::SpringState>,
    /// Steps there are and the one that is on; nothing: no such light.
    now: [Option<(u32, u32)>; 2],
    /// What is drawn runs after it.
    drawn: [f32; 2],
    places: [Rect; 2],
    /// Where the drag began, and with what.
    from: u32,
    /// Android tells the old step for a moment.
    own: Option<Instant>,
}

struct Touch {
    id: i32,
    start: (f32, f32),
    last: (f32, f32),
    at: Instant,
    down: Instant,
    speed: f32,
    way: Way,
    /// Where the pull or the scroll began.
    from: f32,
}

pub struct Panel {
    cc: ControlCenter,
    /// The way it opens, and where the finger pulled it from.
    fly: String,
    pulled: f32,
    config: Config,
    stamp: Option<SystemTime>,
    notes: Vec<Note>,
    list: ListFx,
    /// Unfolded, and how tall each row is drawn.
    unfolded: Option<u32>,
    tall: HashMap<u32, f32>,
    icons: HashMap<u32, Arc<Image>>,
    volume: f32,
    /// Android tells the old level for a moment after a drag.
    own_until: Option<Instant>,
    online: bool,
    media: Media,
    media_at: Instant,
    battery: String,
    charging: bool,
    /// Bars of Wi-Fi and of the phone's network (none without a card).
    wifi: u8,
    signal: Option<u8>,
    /// `bar.battery` and `bar.hide_icons`: the panel shows what the status bar does.
    battery_look: String,
    unseen: String,
    locked: bool,
    /// Our own battery and network over the clock.
    top: bool,
    press: mediapop::Press,
    time: f32,
    area: Rect,
    screen: (f32, f32),
    scale: f32,
    scroll: f32,
    fling: f32,
    touch: Option<Touch>,
    shown: bool,
    blur: i32,
    /// The rows as drawn, with what can be pressed in them.
    rows: Vec<Rect>,
    buttons: Vec<(Rect, u32, usize)>,
    clear: Rect,
    minute: u32,
    /// Notifications without the tiles, as with the panel in two halves.
    apart: bool,
    /// Android keeps the old notifications.
    history: bool,
    past: Rect,
    /// Only the tiles: no word about notifications.
    tiles: bool,
    /// Whose cover the player shows.
    cover_of: String,
    lamps: Lamps,
    near: crate::near::Near,
}

fn list(name: &str) -> Vec<Vec<String>> {
    sys::ask(name, "").unwrap_or_default().lines().map(|l| l.split('\t').map(|s| s.replace('\u{1e}', "\n")).collect()).collect()
}

impl Panel {
    pub fn new() -> Panel {
        let mut cc = ControlCenter::load();
        cc.sheet = true;
        cc.set_short(true);
        Panel {
            cc,
            fly: "slide".into(),
            pulled: 1e6,
            config: Config::default(),
            stamp: None,
            notes: Vec::new(),
            list: ListFx::default(),
            unfolded: None,
            tall: HashMap::new(),
            icons: HashMap::new(),
            volume: 0.0,
            own_until: None,
            online: false,
            media: Media::default(),
            media_at: Instant::now(),
            battery: String::new(),
            charging: false,
            wifi: 0,
            signal: None,
            battery_look: String::new(),
            unseen: String::new(),
            locked: false,
            top: true,
            press: mediapop::Press::default(),
            time: 0.0,
            area: Rect::default(),
            screen: (0.0, 0.0),
            scale: 1.0,
            scroll: 0.0,
            fling: 0.0,
            touch: None,
            shown: false,
            blur: 0,
            rows: Vec::new(),
            buttons: Vec::new(),
            clear: Rect::default(),
            minute: 99,
            apart: false,
            history: false,
            past: Rect::default(),
            tiles: false,
            cover_of: String::new(),
            lamps: Lamps::default(),
            near: crate::near::Near::default(),
        }
    }

    fn act(&self, what: &str) {
        sys::call_text("act", what);
    }

    fn state(&mut self) {
        let map: HashMap<String, String> = list("state").into_iter().filter(|l| l.len() > 1).map(|mut l| (l.remove(0), l.remove(0))).collect();
        let get = |k: &str| map.get(k).cloned().unwrap_or_default();
        let on = |k: &str| get(k) == "1";
        let num = |k: &str| get(k).parse::<f64>().unwrap_or(0.0);
        let c = &mut self.cc;
        (self.online, c.ssid) = (on("wifi"), get("ssid"));
        (c.bt_on, c.bt_name) = (on("bt"), get("btname"));
        (c.data, c.operator, c.torch, c.hotspot, c.place) = (on("data"), get("operator"), on("torch"), on("hotspot"), on("location"));
        c.grid = on("grid");
        self.history = on("history");
        (c.saver, c.plane, c.mic_off, c.alarm, c.muted) = (on("saver"), on("plane"), on("mic"), get("alarm"), on("muted"));
        if self.lamps.own.is_none_or(|t| t < Instant::now()) && !matches!(self.touch, Some(Touch { way: Way::Lamp(_), .. })) {
            let n = |k: &str| get(k).parse::<u32>().ok();
            self.lamps.now = [n("torchsteps").filter(|n| *n > 0).map(|m| (m, n("torchstep").unwrap_or(0).min(4))), n("glyphstep").map(|v| (4, v))];
        }
        self.locked = on("locked");
        c.round = on("round");
        if self.own_until.is_none_or(|t| t < Instant::now()) && !matches!(c.drag, Drag::Slider(_)) {
            self.own_until = None;
            self.volume = num("volume") as f32;
            c.bright = num("bright") as f32;
        }
        let f = &mut self.config;
        f.theme.mode = if on("dark") { ModeSetting::Dark } else { ModeSetting::Light };
        (f.output.auto_rotate, f.output.night_light, f.output.awake, f.theme.dnd) = (on("rotate"), on("night"), on("awake"), on("dnd"));
        f.access.filter = if on("invert") { "invert".into() } else { String::new() };
        self.media = Media { title: get("title"), artist: get("artist"), playing: on("playing"), position: num("pos"), length: num("len"), shuffle: get("shuffle") == "1", liked: get("like") == "1", repeat: match get("repeat").as_str() { "1" => Repeat::All, "2" => Repeat::One, _ => Repeat::Off }, ..Media::default() };
        let now = format!("{}\n{}\n{}", self.media.title, self.media.artist, get("art"));
        if now != self.cover_of {
            c.cover = crate::sys::song_cover().map(std::sync::Arc::new);
            c.cover_seed = c.cover.as_ref().and_then(|i| {
                let pixels: Vec<[u8; 3]> = i.rgba.chunks_exact(4).step_by(37).map(|p| [p[0], p[1], p[2]]).collect();
                leafy_core::hct::accents(&pixels).first().copied()
            });
            self.cover_of = now;
        }
        c.extras = ["shuffle", "like", "repeat"].map(|k| !get(k).is_empty());
        self.media_at = Instant::now();
        c.no_media = self.media.title.is_empty();
        c.players = (num("players") as usize, num("player") as usize);
        (self.battery, self.charging, self.locked, self.top) = (get("battery"), on("charging"), on("locked"), !on("bare"));
        self.wifi = num("wifilevel") as u8;
        self.signal = get("signal").parse::<u8>().ok();
        (self.battery_look, self.unseen) = (get("batterylook"), get("unseen"));
        self.apart = get("part") == "notes";
        self.tiles = get("part") == "tiles";
    }

    fn heard(&mut self) {
        self.notes = list("notes")
            .into_iter()
            .filter(|l| l.len() >= 6)
            .map(|l| Note {
                id: l[0].parse().unwrap_or(0),
                app: l[1].clone(),
                when: l[2].clone(),
                title: l[3].clone(),
                body: l[4].clone(),
                clearable: l[5] == "1",
                actions: l.get(6).map(|a| a.split('\u{1f}').filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default(),
            })
            .collect();
        let ids: Vec<u32> = self.notes.iter().map(|n| n.id).collect();
        self.icons.retain(|id, _| ids.contains(id));
        self.tall.retain(|id, _| ids.contains(id));
        self.unfolded = self.unfolded.filter(|id| ids.contains(id));
    }

    /// The screen as the control centre should see it: moved with the scroll,
    /// and lower under a tall status bar.
    fn view(&self) -> Rect {
        let top = (self.area.y - 40.0 * self.scale).max(0.0);
        Rect::new(0.0, top - self.scroll, self.screen.0, self.screen.1)
    }

    fn layout(&self, text: Option<&TextEngine>) -> cc::Layout {
        let mut l = cc::layout_for(self.view(), self.scale, &self.cc, text);
        if self.apart {
            l.panel.h = 96.0 * self.scale;
        }
        l
    }

    fn hit(&self, l: &cc::Layout, x: f32, y: f32) -> CcHit {
        if self.apart { if l.panel.contains(x, y) { CcHit::Chrome } else { CcHit::Outside } } else { cc::hit(&self.cc, l, self.scale, x, y) }
    }

    /// How the pieces come down, other than all at once: 0 closed, 1 open.
    fn fly(&self, scene: &mut leafy_render::Scene, start: usize) {
        let s = self.scale;
        let p = self.cc.spring.position.clamp(0.0, 1.1);
        let (w, h) = (self.screen.0.max(1.0), self.screen.1.max(1.0));
        if (p - 1.0).abs() < 0.0005 {
            return;
        }
        let left = 1.0 - p;
        let seen = |p: f32| (p * 2.0).clamp(0.0, 1.0);
        // The further from where the finger pulled, the later: each its own part of the way.
        let after = |far: f32, spread: f32| (p * (1.0 + spread) - far.clamp(0.0, 1.0) * spread).clamp(0.0, 1.1);
        let ease = |t: f32| if t >= 1.0 { t } else { 1.0 - (1.0 - t).powi(2) };
        let x0 = self.pulled.clamp(0.0, w);
        match self.fly.as_str() {
            "cascade" => scene.warp_from(start, |(_, y)| {
                let q = ease(after(y / h, 1.1));
                (0.86 + 0.14 * q, 0.0, (q - 1.0) * (90.0 * s + y * 0.35), seen(q))
            }),
            "wave" => scene.warp_from(start, |(_, y)| {
                let q = after(y / h, 0.6);
                let sway = (y / h * 7.0 - p * 5.0).sin() * (1.0 - q).max(0.0) * 46.0 * s;
                (1.0, sway, (q - 1.0) * 150.0 * s, seen(q))
            }),
            "funnel" => scene.warp_from(start, |(x, y)| {
                // Out of a narrow neck at the top, the lowest first.
                let q = ease(after(1.0 - y / h, 0.7));
                (0.25 + 0.75 * q, (x0 - x) * (1.0 - q), -y * (1.0 - q), seen(q))
            }),
            "bloom" => scene.warp_from(start, |(x, y)| {
                let q = ease(after((x - x0).hypot(y) / w.hypot(h), 0.9));
                (0.4 + 0.6 * q, (x0 - x) * (1.0 - q) * 0.5, -y * (1.0 - q) * 0.5, seen(q))
            }),
            "zoom" => {
                scene.transform_from(start, (w * 0.5, h * 0.3), 1.0 + left * 0.18, 0.0, 0.0);
                scene.fade_from(start, p);
            }
            _ => scene.fade_from(start, p),
        }
    }

    fn begin(&mut self) {
        if !self.cc.open {
            self.state();
            self.heard();
            self.list.reset();
            self.scroll = 0.0;
            self.fling = 0.0;
            // The newest one shows all of itself, as in Android.
            self.unfolded = self.notes.first().filter(|n| self.folds(n)).map(|n| n.id);
            self.cc.set_short(true);
            self.cc.open = true;
        }
        if !self.shown {
            self.shown = true;
            sys::call("reveal");
        }
    }

    fn close(&mut self) {
        if self.cc.editing {
            self.cc.save();
        }
        self.cc.close();
        self.cc.grow_pull = None;
        self.cc.pull = None;
    }

    fn end(&self) -> f32 {
        let bottom = if self.clear.h > 0.0 || self.past.h > 0.0 { self.clear.bottom().max(self.past.bottom()) } else { self.rows.last().map_or(self.layout(None).panel.bottom(), |r| r.bottom()) };
        (bottom + self.scroll + 28.0 * self.scale - self.area.bottom()).max(0.0)
    }

    fn slide(&mut self, kind: Kind, v: f32) {
        let v = v.clamp(0.0, 1.0);
        crate::feel::along(if kind == Kind::Vol { self.volume } else { self.cc.bright }, v);
        if kind == Kind::Vol {
            self.volume = v;
            self.act(&format!("volume {v:.4}"));
        } else {
            self.cc.bright = v;
            self.act(&format!("bright {v:.4}"));
        }
        self.own_until = Some(Instant::now() + Duration::from_millis(1200));
    }

    /// Down on an open sheet: what cannot wait for a tap.
    fn grab(&mut self, x: f32, y: f32) -> bool {
        if !self.cc.editing {
            return false;
        }
        let l = self.layout(None);
        let hit = self.hit(&l, x, y);
        match hit {
            CcHit::Remove(i) | CcHit::Rotate(i) => {
                let cell = l.cells[i];
                self.cc.drag = Drag::Tile { from: i, x, y, ox: x - cell.x, oy: y - cell.y, moved: false };
                self.cc.badge = Some(hit);
            }
            CcHit::Resize(i) => {
                let cell = l.cells[i];
                self.cc.drag = Drag::Resize { idx: i, sx: x, sy: y, x, y, bw: cell.w, bh: cell.h, moved: false };
            }
            CcHit::DragStart(i, ox, oy) => self.cc.drag = Drag::Tile { from: i, x, y, ox, oy, moved: false },
            _ => return false,
        }
        true
    }

    /// A pill of the list taken by the finger: a tile already, carried.
    fn take(&mut self, k: Kind, x: f32, y: f32) {
        cc::add_item(&mut self.cc, k);
        let l = self.layout(None);
        let from = self.cc.items.len() - 1;
        let (w, h) = l.cells.get(from).map_or((0.0, 0.0), |c| (c.w, c.h));
        self.cc.drag = Drag::Tile { from, x, y, ox: w * 0.5, oy: h * 0.5, moved: true };
        crate::feel::hold();
        if let Some(t) = self.touch.as_mut() {
            t.way = Way::Held;
        }
    }

    fn drag(&mut self, x: f32, y: f32) {
        let s = self.scale;
        match self.cc.drag {
            Drag::Slider(kind) => {
                let l = self.layout(None);
                if let Some(i) = self.cc.items.iter().position(|it| it.kind == kind) {
                    self.slide(kind, cc::slider_value(l.cells[i], x, y));
                }
            }
            Drag::Seek(_) => {
                let l = self.layout(None);
                if let Some(i) = self.cc.items.iter().position(|it| it.kind == Kind::Media) {
                    let at = cc::media_seek(l.cells[i], s, x);
                    self.cc.drag = Drag::Seek(at);
                    self.media.position = at as f64 * self.media.length;
                    self.media_at = Instant::now();
                }
            }
            Drag::Tile { mut from, x: sx, y: sy, ox, oy, moved } => {
                let moved = moved || (x - sx).abs() + (y - sy).abs() > SLOP * s;
                if moved {
                    let l = self.layout(None);
                    let to = cc::nearest_place(&self.cc, &l, from, x - ox, y - oy);
                    if to != from {
                        cc::reorder(&mut self.cc, from, to);
                        from = to;
                        crate::feel::hold();
                    }
                }
                let (x, y) = if moved { (x, y) } else { (sx, sy) };
                self.cc.drag = Drag::Tile { from, x, y, ox, oy, moved };
            }
            Drag::Resize { idx, sx, sy, bw, bh, moved, .. } => {
                let moved = moved || (x - sx).abs() + (y - sy).abs() > SLOP * s;
                if let (true, Some(it)) = (moved, self.cc.items.get(idx).copied()) {
                    let l = self.layout(None);
                    let w = ((bw + (x - sx) + l.gap) / (l.cell_w + l.gap)).clamp(1.0, 4.0);
                    let h = ((bh + (y - sy) + l.gap) / (l.row_h + l.gap)).clamp(1.0, 3.0);
                    let (w, h) = cc::nearest_size(it.kind, w, h);
                    self.cc.items[idx] = cc::Item { w, h, ..it };
                }
                self.cc.drag = Drag::Resize { idx, sx, sy, x, y, bw, bh, moved };
            }
            _ => {}
        }
    }

    fn drop(&mut self) {
        match std::mem::replace(&mut self.cc.drag, Drag::None) {
            Drag::Seek(at) => self.act(&format!("seek {}", (at as f64 * self.media.length * 1000.0) as i64)),
            Drag::Tile { from, x, y, ox, oy, moved: true } if from < self.cc.items.len() => {
                let l = self.layout(None);
                let kind = self.cc.items[from].kind;
                let r = Rect::new(x - ox, y - oy, l.cells[from].w, l.cells[from].h);
                self.cc.land(kind, r, &l);
                // Let go over the list: back into it.
                if l.adds.iter().any(|a| a.1.contains(x, y)) || l.adds.first().is_some_and(|a| y > a.1.y) {
                    self.cc.items.remove(from);
                }
                self.cc.save();
            }
            Drag::Tile { from, .. } if from < self.cc.items.len() => {
                match self.cc.badge.take() {
                    Some(CcHit::Remove(_)) => drop(self.cc.items.remove(from)),
                    Some(CcHit::Rotate(_)) => self.cc.items[from] = cc::rotated(self.cc.items[from]),
                    _ => {}
                }
                self.cc.save();
            }
            Drag::Resize { idx, moved, .. } if idx < self.cc.items.len() => {
                if !moved {
                    self.cc.items[idx] = cc::next_size(self.cc.items[idx]);
                }
                self.cc.save();
            }
            _ => {}
        }
        self.cc.badge = None;
    }

    fn tap(&mut self, x: f32, y: f32) {
        crate::feel::tap();
        if let Some((_, id, n)) = self.buttons.iter().find(|b| b.0.contains(x, y)).copied() {
            return self.act(&format!("do {id} {n}"));
        }
        if self.past.contains(x, y) {
            return self.act("history");
        }
        if self.clear.contains(x, y) {
            return self.list.clear_all();
        }
        if let Some(i) = self.rows.iter().position(|r| r.contains(x, y)) {
            return self.act(&format!("open {}", self.notes[i].id));
        }
        let l = self.layout(None);
        match self.hit(&l, x, y) {
            CcHit::Outside if !self.cc.editing => self.close(),
            CcHit::ToggleEdit if self.locked => self.act("unlock"),
            CcHit::ToggleEdit => {
                self.cc.editing = !self.cc.editing;
                self.cc.drag = Drag::None;
                if !self.cc.editing {
                    self.cc.save();
                    self.scroll = self.scroll.min(self.end());
                }
            }
            CcHit::Settings => self.act("settings"),
            CcHit::Power => self.act("power"),
            CcHit::Reset => self.cc.reset(),
            CcHit::Add(k) => {
                cc::add_item(&mut self.cc, k);
                self.cc.save();
            }
            CcHit::Slider(k, v) => self.slide(k, v),
            CcHit::MediaPrev => {
                self.press.hit(0);
                self.act("prev");
            }
            CcHit::MediaPlay => {
                self.press.hit(1);
                self.media.position = self.position();
                self.media_at = Instant::now();
                self.media.playing = !self.media.playing;
                self.act("play");
            }
            CcHit::MediaNext => {
                self.press.hit(2);
                self.act("next");
            }
            CcHit::MediaExtra(i) => {
                match i {
                    0 => self.media.shuffle = !self.media.shuffle,
                    1 => self.media.liked = !self.media.liked,
                    _ => {}
                }
                self.act(["extra shuffle", "extra like", "extra repeat"][i]);
            }
            CcHit::Seek(v) => self.act(&format!("seek {}", (v as f64 * self.media.length * 1000.0) as i64)),
            CcHit::Player => self.act("player"),
            CcHit::PlayerDot(i) => self.act(&format!("choose {i}")),
            // Beside the sign: what there is to connect to.
            CcHit::Tile(k @ (Kind::Wifi | Kind::Bt | Kind::Saver | Kind::Grid)) if !self.locked && self.cc.items.iter().position(|i| i.kind == k).is_some_and(|i| l.cells[i].w > l.cells[i].h * 1.6 && x > l.cells[i].x + l.cells[i].h) => self.near.begin(k),
            CcHit::Tile(k) => self.tile(k),
            _ => {}
        }
    }

    /// Whether a tile is on; none where it only opens something.
    fn lit(&self, k: Kind) -> Option<bool> {
        let (c, f) = (&self.cc, &self.config);
        Some(match k {
            Kind::Wifi => self.online,
            Kind::Bt => c.bt_on,
            Kind::Data => c.data,
            Kind::Torch => c.torch,
            Kind::Hotspot => c.hotspot,
            Kind::Place => c.place,
            Kind::Plane => c.plane,
            Kind::Saver => c.saver,
            Kind::Grid => c.grid,
            Kind::Mic => c.mic_off,
            Kind::Mute => c.muted,
            Kind::Dnd => f.theme.dnd,
            Kind::Rotate => f.output.auto_rotate,
            Kind::Night => f.output.night_light,
            Kind::Awake => f.output.awake,
            _ => return None,
        })
    }

    fn tile(&mut self, k: Kind) {
        // At once; what Android says a moment later counts.
        let on = self.lit(k);
        let (c, f) = (&mut self.cc, &mut self.config);
        let flip = |b: &mut bool| *b = !*b;
        match k {
            Kind::Wifi => flip(&mut self.online),
            Kind::Bt => flip(&mut c.bt_on),
            Kind::Data => flip(&mut c.data),
            Kind::Torch => flip(&mut c.torch),
            Kind::Hotspot => flip(&mut c.hotspot),
            Kind::Place => flip(&mut c.place),
            Kind::Plane => flip(&mut c.plane),
            Kind::Saver => flip(&mut c.saver),
            Kind::Grid => flip(&mut c.grid),
            Kind::Mic => flip(&mut c.mic_off),
            Kind::Mute => flip(&mut c.muted),
            Kind::Dnd => flip(&mut f.theme.dnd),
            Kind::Rotate => flip(&mut f.output.auto_rotate),
            Kind::Night => flip(&mut f.output.night_light),
            Kind::Awake => flip(&mut f.output.awake),
            _ => {}
        }
        crate::feel::play(match on {
            Some(false) => "on",
            Some(true) => "off",
            None => "tap",
        });
        self.act(&format!("tile {}", k.id()));
    }

    fn held(&mut self) {
        let Some(t) = self.touch.as_mut().filter(|t| t.way == Way::Pending && t.down.elapsed() >= HOLD) else { return };
        t.way = Way::Dead;
        let (x, y) = t.start;
        let l = self.layout(None);
        if let Some(i) = self.rows.iter().position(|r| r.contains(x, y)) {
            // Held once it unfolds, held again it tells whose it is.
            let id = self.notes[i].id;
            if self.folds(&self.notes[i]) && self.unfolded != Some(id) {
                self.unfolded = Some(id);
            } else {
                self.act(&format!("about {id}"));
            }
        } else if self.lamps.open || self.near.open.is_some() {
            return;
        } else if let (true, CcHit::Add(k)) = (self.cc.editing, self.hit(&l, x, y)) {
            self.take(k, x, y);
        } else if self.hit(&l, x, y) == CcHit::Tile(Kind::Torch) && !self.cc.editing && self.lamps.now.iter().any(|n| n.is_some()) {
            // The same finger goes on to choose.
            let i = self.lamps.now.iter().position(|n| n.is_some()).unwrap_or(0);
            self.lamps.open = true;
            self.lamps.from = self.lamps.now[i].map_or(0, |n| n.1);
            if let Some(t) = self.touch.as_mut() {
                (t.way, t.from) = (Way::Lamp(i), y);
            }
        } else if let (CcHit::Tile(k @ (Kind::Wifi | Kind::Bt)), false, false) = (self.hit(&l, x, y), self.cc.editing, self.locked) {
            self.near.begin(k);
        } else if let (CcHit::Tile(k @ (Kind::Grid | Kind::Saver)), false) = (self.hit(&l, x, y), self.cc.editing) {
            self.near.begin(k);
        } else if let (CcHit::Tile(k), false) = (self.hit(&l, x, y), self.cc.editing) {
            self.act(&format!("more {}", k.id()));
        } else {
            return;
        }
        crate::feel::hold();
    }

    fn moved(&mut self, x: f32, y: f32) {
        let s = self.scale;
        let now = Instant::now();
        let Some(t) = self.touch.as_mut() else { return };
        let dt = now.saturating_duration_since(t.at).as_secs_f32();
        if dt > 0.002 {
            t.speed = t.speed * 0.4 + (y - t.last.1) / dt * 0.6;
            (t.last, t.at) = ((x, y), now);
        }
        let (start, way) = (t.start, t.way);
        let (dx, dy) = (x - start.0, y - start.1);
        if way == Way::Pending {
            if dx.hypot(dy) < SLOP * s {
                return;
            }
            if self.near.open.is_some() {
                let from = self.near.scroll;
                if let Some(t) = self.touch.as_mut() {
                    (t.way, t.from) = (Way::Near, from);
                }
                return;
            }
            if self.lamps.open {
                let i = self.lamps.places.iter().position(|r| r.contains(start.0, start.1));
                self.lamps.from = i.and_then(|i| self.lamps.now[i]).map_or(0, |n| n.1.min(n.0));
                if let Some(t) = self.touch.as_mut() {
                    (t.way, t.from) = (i.map_or(Way::Dead, Way::Lamp), y);
                }
                return;
            }
            let l = self.layout(None);
            let hit = self.hit(&l, start.0, start.1);
            let across = dx.abs() > dy.abs();
            let row = self.rows.iter().position(|r| r.contains(start.0, start.1));
            let upright = |k: Kind| self.cc.items.iter().position(|i| i.kind == k).is_some_and(|i| cc::is_vertical(l.cells[i]));
            if let (true, &CcHit::Add(k)) = (self.cc.editing && (across || self.end() < 1.0), &hit) {
                self.take(k, start.0, start.1);
                return self.moved(x, y);
            }
            let way = match hit {
                CcHit::Slider(k, _) if upright(k) != across => {
                    self.cc.drag = Drag::Slider(k);
                    Way::Held
                }
                CcHit::Seek(v) if across => {
                    self.cc.drag = Drag::Seek(v);
                    Way::Held
                }
                CcHit::Player if across => Way::Player,
                _ if across => match row {
                    Some(i) if self.notes[i].clearable => {
                        self.list.press_row(self.notes[i].id, start.0);
                        Way::Note
                    }
                    _ => Way::Dead,
                },
                // Up: what is below comes first, then the sheet goes. Down:
                // back to the top, then more tiles.
                _ if self.cc.editing || dy < 0.0 && !self.cc.short && self.scroll < self.end() - 1.0 || dy > 0.0 && self.scroll > 0.5 || dy < 0.0 && row.is_some() && self.scroll < self.end() - 1.0 => Way::Scroll,
                _ => Way::Sheet,
            };
            let from = if way == Way::Scroll { self.scroll } else { y };
            if let Some(t) = self.touch.as_mut() {
                (t.way, t.from) = (way, from);
            }
            return self.moved(x, y);
        }
        let from = self.touch.as_ref().map_or(0.0, |t| t.from);
        match way {
            Way::Pull => {
                let travel = cc::sheet_travel(self.view(), s, &self.cc);
                let v = (from + dy / travel).max(0.0);
                self.cc.pull = Some(v.min(1.0));
                // Past its end: on into the long one.
                let over = (v - 1.0) * travel - 24.0 * s;
                let grow = over / self.cc.grow_travel(&self.layout(None));
                self.cc.grow_pull = (over > 0.0 && !self.apart).then_some(grow.clamp(0.0, 1.0));
            }
            Way::Scroll => self.scroll = (from - dy).clamp(0.0, self.end().max(0.0)),
            Way::Held => self.drag(x, y),
            Way::Near => self.near.drag(from, dy),
            Way::Lamp(i) => {
                let r = self.lamps.places[i];
                if let (Some((most, _)), true) = (self.lamps.now[i], r.h > 0.0) {
                    let up = (from - y) / (r.h / most as f32);
                    // A finger that only holds chooses nothing.
                    if up.abs() > 0.3 {
                        self.lamp(i, (self.lamps.from as f32 + up).round().clamp(0.0, most as f32) as u32);
                    }
                }
            }
            Way::Note => drop(self.list.drag(x)),
            Way::Sheet => {
                let dy = y - from;
                let base = !self.cc.short as u8 as f32;
                let g = base + dy / self.cc.grow_travel(&self.layout(None));
                self.cc.grow_pull = (!self.apart).then_some(g.clamp(0.0, 1.0));
                let travel = cc::sheet_travel(self.view(), s, &self.cc);
                self.cc.pull = (self.cc.short && dy < 0.0).then(|| (1.0 + dy / travel).clamp(0.0, 1.0));
            }
            _ => {}
        }
    }

    fn lamp(&mut self, i: usize, step: u32) {
        let Some((most, now)) = self.lamps.now[i] else { return };
        if now.min(most) == step {
            return;
        }
        self.lamps.now[i] = Some((most, step));
        self.lamps.own = Some(Instant::now() + Duration::from_millis(900));
        crate::feel::step();
        // (With one step it is on or off.)
        self.act(&format!("{} {}", ["torch", "glyph"][i], if most == 1 { step * 4 } else { step }));
    }

    /// Two columns at most, filled from below.
    fn paint_lamps(&mut self, ui: &mut Ui, start: usize) {
        let k = self.lamps.spring.map_or(0.0, |s| s.position);
        if k <= 0.004 {
            return;
        }
        let s = self.scale;
        ui.scene.fade_from(start, 1.0 - 0.7 * k.min(1.0));
        ui.scene.push_frost(k.min(1.0));
        let at = ui.scene.cmds.len();
        let r = ui.theme.roles.clone();
        let (w, h, gap) = (124.0 * s, 330.0 * s, 28.0 * s);
        let n = self.lamps.now.iter().flatten().count() as f32;
        let (sw, sh) = self.screen;
        let mut x = (sw - n * w - (n - 1.0).max(0.0) * gap) * 0.5;
        let top = (sh - h) * 0.5;
        for i in 0..2 {
            let Some((most, step)) = self.lamps.now[i] else {
                self.lamps.places[i] = Rect::default();
                continue;
            };
            let place = Rect::new(x, top, w, h);
            self.lamps.places[i] = place;
            x += w + gap;
            let (big, small, thin) = (38.0 * s, 7.0 * s, 4.0 * s);
            let each = (h - thin * (most - 1) as f32) / most as f32;
            for j in 0..most {
                let lit = (self.lamps.drawn[i] - j as f32).clamp(0.0, 1.0);
                let cell = Rect::new(place.x, place.bottom() - each * (j + 1) as f32 - thin * j as f32, w, each);
                let (up, down) = (if j + 1 == most { big } else { small }, if j == 0 { big } else { small });
                let corners = Corners { tl: up, tr: up, br: down, bl: down };
                ui.scene.push_solid_corners(cell, corners, r.container_high.with_alpha(0.55).mix(r.primary, lit));
                if lit < 0.5 {
                    leafy_shell::rim(ui.scene, ui.theme, cell, corners, 1.0 - lit * 2.0);
                }
            }
            let on = step > 0;
            let d = 34.0 * s;
            let mark = Rect::new(place.x + (w - d) * 0.5, place.bottom() - each * 0.5 - d * 0.5, d, d);
            let ink = if on { r.on_primary } else { r.on_surface };
            if i == 0 {
                iconfont::draw_mat(ui.scene, ui.text, mark, '\u{f00b}', true, ink);
            } else {
                iconfont::draw(ui.scene, ui.text, mark, '\u{e474}', leafy_core::config::IconWeight::Fill, ink);
            }
            let name = leafy_core::i18n::t(["Torch", "Glyph"][i]);
            let how = if !on { leafy_core::i18n::t("Off").to_string() } else if most == 1 { leafy_core::i18n::t("On").to_string() } else { format!("{}%", step * 100 / most) };
            ui.quads.clear();
            let tw = ui.text.measure(name, fonts::MEDIUM, 17.0 * s);
            ui.text.layout(name, fonts::MEDIUM, 17.0 * s, place.x + (w - tw) * 0.5, place.y - 42.0 * s, r.on_surface, ui.quads);
            let tw = ui.text.measure(&how, fonts::REGULAR, 14.0 * s);
            ui.text.layout(&how, fonts::REGULAR, 14.0 * s, place.x + (w - tw) * 0.5, place.y - 20.0 * s, r.on_surface_variant, ui.quads);
            ui.scene.push_text(ui.quads, None);
        }
        let z = 0.88 + 0.12 * k;
        ui.scene.transform_from(at, (sw * 0.5, sh * 0.5), z, 0.0, 0.0);
        ui.scene.fade_from(at, k.min(1.0));
    }

    fn up(&mut self, x: f32, y: f32) {
        let s = self.scale;
        let Some(t) = self.touch.take() else { return };
        let speed = if t.at.elapsed() > Duration::from_millis(80) { 0.0 } else { t.speed };
        let fast = 500.0 * s;
        match t.way {
            Way::Pending if self.near.open.is_some() => {
                crate::feel::tap();
                let k = self.near.open;
                if let (true, Some(k)) = (self.near.tap(x, y), k) {
                    self.tile(k);
                }
            }
            Way::Pending if self.lamps.open => match self.lamps.places.iter().position(|r| r.contains(x, y)) {
                Some(i) => {
                    let (r, (most, now)) = (self.lamps.places[i], self.lamps.now[i].unwrap_or((1, 0)));
                    let to = (((r.bottom() - y) / r.h * most as f32).ceil() as u32).clamp(1, most);
                    self.lamp(i, if to == now.min(most) { 0 } else { to });
                }
                None => self.lamps.open = false,
            },
            Way::Pending => self.tap(x, y),
            Way::Pull => {
                let (at, grow) = (self.cc.pull.take().unwrap_or(0.0), self.cc.grow_pull.take());
                // A tap on the bar opens nothing.
                if speed < -fast * 0.5 || at < 0.3 && speed < fast {
                    self.close();
                } else if grow.is_some_and(|g| g > 0.35 || speed > fast * 2.0) {
                    self.cc.set_short(self.apart);
                }
            }
            Way::Sheet => {
                let dy = y - t.from;
                let far = 44.0 * s;
                (self.cc.grow_pull, self.cc.pull) = (None, None);
                if dy > far || speed > fast {
                    self.cc.set_short(self.apart);
                } else if dy < -far || speed < -fast {
                    if self.cc.short {
                        self.close();
                    } else {
                        self.cc.set_short(true);
                    }
                }
            }
            Way::Scroll => self.fling = -speed,
            Way::Held => self.drop(),
            Way::Player if (x - t.start.0).abs() > 40.0 * s && self.cc.players.0 > 1 => {
                let n = self.cc.players.0;
                let next = (self.cc.players.1 + if x < t.start.0 { 1 } else { n - 1 }) % n;
                self.act(&format!("choose {next}"));
            }
            Way::Note => {
                if let RowRelease::Activate(id) = self.list.release() {
                    self.act(&format!("open {id}"));
                }
            }
            _ => {}
        }
    }

    fn position(&self) -> f64 {
        let p = self.media.position + if self.media.playing { self.media_at.elapsed().as_secs_f64() } else { 0.0 };
        p.min(self.media.length.max(0.0))
    }

    fn folds(&self, n: &Note) -> bool {
        !n.actions.is_empty() || n.body.contains('\n') || n.body.chars().count() > 40
    }

    fn body(&self, n: &Note, text: &TextEngine, w: f32) -> Vec<String> {
        let s = self.scale;
        wrap_lines(text, &n.body, fonts::REGULAR, 13.0 * s, w, if self.unfolded == Some(n.id) { 8 } else { 1 })
    }

    fn paint_note(&mut self, ui: &mut Ui, i: usize, row: Rect, count: usize) {
        let s = self.scale;
        let n = self.notes[i].clone();
        let (big, small) = leafy_shell::notify::row_radii(ROW * s, s, ui.theme);
        let st = self.list.style(i, n.id, count, big, small);
        if st.alpha <= 0.004 {
            return;
        }
        let start = ui.scene.cmds.len();
        let r = &ui.theme.roles;
        ui.scene.push_solid_corners(row, st.corners, r.container_high.with_alpha(0.55));
        leafy_shell::rim(ui.scene, ui.theme, row, st.corners, 1.0);
        let disc = Rect::new(row.x + 14.0 * s, row.y + 17.0 * s, 42.0 * s, 42.0 * s);
        if !self.icons.contains_key(&n.id) {
            if let Some(i) = sys::note_icon(n.id) {
                self.icons.insert(n.id, Arc::new(i));
            }
        }
        match self.icons.get(&n.id) {
            Some(img) => drop(ui.scene.push_image(disc, 0.0, img.clone())),
            None => iconfont::draw(ui.scene, ui.text, disc, glyph::BELL, self.config.theme.icon_weight, r.on_surface_variant),
        }
        let tx = disc.right() + 12.0 * s;
        let tw = row.right() - 16.0 * s - tx;
        let mut y = row.y + 22.0 * s;
        ui.quads.clear();
        let head = if n.when.is_empty() { n.app.clone() } else { format!("{}  ·  {}", n.app, n.when) };
        let head = ui.text.fit(&head, fonts::MEDIUM, 12.0 * s, tw);
        ui.text.layout(&head, fonts::MEDIUM, 12.0 * s, tx, y, r.on_surface_variant, ui.quads);
        y += 19.0 * s;
        let title = ui.text.fit(&n.title, fonts::MEDIUM, 14.5 * s, tw);
        ui.text.layout(&title, fonts::MEDIUM, 14.5 * s, tx, y, r.on_surface, ui.quads);
        y += 19.0 * s;
        for l in self.body(&n, ui.text, tw) {
            ui.text.layout(&l, fonts::REGULAR, 13.0 * s, tx, y, r.on_surface_variant, ui.quads);
            y += 18.0 * s;
        }
        ui.scene.push_text(ui.quads, Some(row));
        if self.unfolded == Some(n.id) && !n.actions.is_empty() {
            let mut x = tx;
            let h = 34.0 * s;
            let top = row.bottom() - h - 12.0 * s;
            if top > y - 14.0 * s {
                for (k, a) in n.actions.iter().take(3).enumerate() {
                    let label = ui.text.fit(a, fonts::MEDIUM, 13.0 * s, 140.0 * s);
                    let w = ui.text.measure(&label, fonts::MEDIUM, 13.0 * s) + 26.0 * s;
                    if x + w > row.right() - 12.0 * s {
                        break;
                    }
                    let b = Rect::new(x, top, w, h);
                    leafy_shell::pane(ui.scene, ui.theme, b, Corners::uniform(h * 0.5), r.container_highest.with_alpha(0.9));
                    ui.quads.clear();
                    ui.text.layout(&label, fonts::MEDIUM, 13.0 * s, x + 13.0 * s, top + h * 0.5 + 4.7 * s, r.on_surface, ui.quads);
                    ui.scene.push_text(ui.quads, None);
                    self.buttons.push((b, n.id, k));
                    x += w + 6.0 * s;
                }
            }
        }
        if st.dx != 0.0 || st.dy != 0.0 || st.grow != 1.0 {
            ui.scene.transform_from(start, (row.x, row.y + row.h * 0.5), st.grow, st.dx, st.dy);
        }
        if st.alpha < 1.0 {
            ui.scene.fade_from(start, st.alpha);
        }
    }

    /// Battery and network, where the status bar was.
    fn paint_top(&self, ui: &mut Ui, dy: f32) {
        let s = self.scale;
        let r = &ui.theme.roles;
        let y = self.view().y + 26.0 * s + dy;
        let px = 13.0 * s;
        ui.quads.clear();
        let dt = leafy_shell::datetime::DateTime::now();
        let lang = leafy_core::i18n::current();
        let mut left = format!("{}, {} {}", leafy_core::i18n::weekday(lang, dt.weekday, true), dt.day, leafy_core::i18n::month(lang, dt.month, true, false));
        if !self.cc.operator.is_empty() {
            left = format!("{left}  ·  {}", self.cc.operator);
        }
        ui.text.layout(&left, fonts::MEDIUM, px, 24.0 * s, y, r.on_surface_variant, ui.quads);
        ui.scene.push_text(ui.quads, None);
        // The same signs as on the status bar, from the right.
        let ink = r.on_surface;
        let low = y + 0.5 * s;
        let mut right = self.screen.0 - 24.0 * s;
        let level = self.battery.parse::<f32>().unwrap_or(0.0) / 100.0;
        match self.battery_look.as_str() {
            _ if self.battery.is_empty() => {}
            "hidden" => {}
            "text" => {
                let label = format!("{}%", self.battery);
                right -= ui.text.measure(&label, fonts::MEDIUM, px);
                ui.quads.clear();
                ui.text.layout(&label, fonts::MEDIUM, px, right, y, ink, ui.quads);
                ui.scene.push_text(ui.quads, None);
                right -= 7.0 * s;
            }
            look => {
                let (w, h) = (24.0 * s, 13.0 * s);
                let bolt = if self.charging { 6.5 * s } else { 0.0 };
                right -= w + bolt;
                let pill = Rect::new(right, low - h, w, h);
                let fill = if self.charging { Color::rgb(0x1a, 0xce, 0x48) } else if self.cc.saver { Color::rgb(0xff, 0xc1, 0x07) } else if level <= 0.2 { Color::rgb(0xff, 0x5a, 0x4e) } else { ink };
                ui.scene.push_solid(pill, 4.0 * s, fill.with_alpha(0.45));
                let full = w * level.clamp(0.0, 1.0);
                let end = (full - (w - 4.0 * s)).clamp(0.0, 4.0 * s);
                ui.scene.push_solid_corners(Rect::new(pill.x, pill.y, full.max(4.0 * s), h), Corners { tl: 4.0 * s, bl: 4.0 * s, tr: end, br: end }, fill);
                if look != "icon" {
                    let px = 11.0 * s;
                    let tw = ui.text.measure(&self.battery, fonts::BOLD, px);
                    ui.quads.clear();
                    let on = if fill.to_oklch().l > 0.6 { Color::rgb(0x07, 0x2a, 0x10) } else { Color::WHITE };
                    ui.text.layout(&self.battery, fonts::BOLD, px, pill.x + (w - tw) * 0.5, pill.y + h * 0.5 + px * 0.36, on, ui.quads);
                    ui.scene.push_text(ui.quads, None);
                }
                if self.charging {
                    let d = 11.0 * s;
                    iconfont::draw_mat(ui.scene, ui.text, Rect::new(pill.right() - 3.0 * s, pill.y + (h - d) * 0.5, d, d), '\u{ea0b}', true, ink);
                }
                right -= 7.0 * s;
            }
        }
        let seen = |name: &str| !self.unseen.split(',').any(|w| w.trim() == name);
        if self.online && seen("wifi") {
            let d = 16.5 * s;
            right -= d;
            let at = Rect::new(right, low - 12.4 * s, d, 12.4 * s);
            crate::ui::icon(ui, at, crate::g::WIFI, 16.5, ink.with_alpha(if self.wifi >= 3 { 1.0 } else { 0.35 }));
            if self.wifi < 3 {
                // The weaker signs are smaller: they stand on the same foot.
                let (ch, k) = if self.wifi == 2 { (crate::g::WIFI_2_BAR, 0.62) } else { (crate::g::WIFI_1_BAR, 0.2) };
                if self.wifi > 0 {
                    crate::ui::icon(ui, Rect::new(at.x, at.bottom() - at.h * k, at.w, at.h * k), ch, 16.5 * k, ink);
                }
            }
            right -= 6.5 * s;
        }
        if let Some(bars) = self.signal.filter(|_| seen("mobile")) {
            for (i, h) in [5.0, 7.6, 10.2, 12.2].into_iter().enumerate().rev() {
                right -= 2.75 * s;
                ui.scene.push_solid(Rect::new(right, low - h * s, 2.75 * s, h * s), 1.375 * s, ink.with_alpha(if i < bars as usize { 1.0 } else { 0.45 }));
                right -= 2.1 * s;
            }
        }
    }
}

impl App for Panel {
    fn app_id(&self) -> &'static str {
        "leafy-panel"
    }

    fn title(&self) -> String {
        String::new()
    }

    fn size(&self) -> (u32, u32) {
        (412, 915)
    }

    fn canvas(&self, _: f32, _: f32) -> bool {
        true
    }

    fn animating(&self) -> bool {
        self.shown && (self.near.moving() || self.lamps.spring.is_some_and(|s| s.is_moving()) || self.lamps.now.iter().zip(self.lamps.drawn).any(|(n, d)| self.lamps.open && n.is_some_and(|n| (n.1.min(n.0) as f32 - d).abs() > 0.005)) || self.cc.is_moving() || self.list.is_moving() || self.press.moving() || self.fling != 0.0 || !self.cc.open || self.touch.as_ref().is_some_and(|t| t.way == Way::Pending) || self.tall.iter().any(|(id, h)| (h - h.round()).abs() > 0.001 && self.notes.iter().any(|n| n.id == *id)) || self.media.playing && self.cc.present(Kind::Media) && self.config.theme.music_wave)
    }

    fn wakeup(&self) -> Option<Duration> {
        Some(if self.shown { Duration::from_millis(500) } else { Duration::from_secs(3600) })
    }

    fn poll(&mut self) -> bool {
        self.shown && (self.near.poll() || self.media.playing)
    }

    fn tick(&mut self, dt: f32) {
        if !self.shown {
            return;
        }
        self.held();
        let under = self.touch.as_ref().filter(|t| t.way == Way::Pending).map(|t| t.start).filter(|_| self.near.open.is_none() && !self.cc.editing);
        self.cc.squeezed = under.and_then(|(x, y)| match self.hit(&self.layout(None), x, y) {
            CcHit::Tile(k) => Some(k),
            _ => None,
        });
        self.time += dt;
        let animate = self.config.theme.animations;
        self.media.progress = if self.media.length > 0.0 { (self.position() / self.media.length) as f32 } else { 0.0 };
        let mut media = self.media.clone();
        media.position = self.position();
        let ctx = cc::Ctx { config: &self.config, online: self.online, volume: self.volume, media: &media, clock: None, time: self.time, wavy: self.config.theme.music_wave, press: self.press };
        self.cc.tick(dt, &ctx, animate);
        self.press.tick(dt, animate);
        let spring = self.lamps.spring.get_or_insert(leafy_core::spring::SpringState::at(0.0));
        spring.set_target(if self.lamps.open { 1.0 } else { 0.0 });
        if animate {
            spring.update(leafy_core::spring::Spring::token(leafy_core::spring::tokens::SPATIAL_DEFAULT), dt);
        } else {
            spring.reset_to(if self.lamps.open { 1.0 } else { 0.0 });
        }
        for (d, n) in self.lamps.drawn.iter_mut().zip(self.lamps.now) {
            let to = n.map_or(0.0, |n| n.1.min(n.0) as f32);
            *d = if animate && (to - *d).abs() > 0.005 { *d + (to - *d) * (1.0 - (-dt * 16.0).exp()) } else { to };
        }
        self.near.tick(dt, animate);
        let l = self.layout(None);
        self.cc.animate_cells(&l, dt, animate);
        if self.fling != 0.0 && self.touch.is_none() {
            let to = self.scroll + self.fling * dt;
            self.scroll = to.clamp(0.0, self.end());
            self.fling *= (-dt * 3.2).exp();
            if self.fling.abs() < 20.0 * self.scale || to != self.scroll {
                self.fling = 0.0;
            }
        } else if self.touch.is_none() {
            self.scroll = self.scroll.min(self.end());
        }
        let ids: Vec<u32> = self.notes.iter().map(|n| n.id).collect();
        if self.rows.len() == ids.len() {
            self.list.magnet = Some(80.0 * self.scale);
            let t = self.list.tick(dt, &ids, &self.rows, animate);
            match t.torn {
                Some(true) => crate::feel::hold(),
                Some(false) => crate::feel::step(),
                None => {}
            }
            for id in t.gone {
                self.act(&format!("dismiss {id}"));
                self.notes.retain(|n| n.id != id);
            }
            if t.cleared {
                self.act("clear");
                self.notes.retain(|n| !n.clearable);
            }
        }
        let b = (self.cc.spring.position.clamp(0.0, 1.0) * 6.0).round() as i32;
        if b != self.blur {
            self.blur = b;
            sys::call_text("blur", &format!("{:.3}", b as f32 / 6.0));
        }
        if !self.cc.visible() {
            self.shown = false;
            self.lamps.open = false;
            self.lamps.spring = None;
            self.near.gone();
            self.touch = None;
            sys::call("hide");
        }
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        (self.area, self.scale, self.screen) = (area, ui.scale, ui.scene.size);
        let stamp = std::fs::metadata(leafy_core::paths::config_file()).and_then(|m| m.modified()).ok();
        if stamp != self.stamp || self.stamp.is_none() {
            self.stamp = stamp;
            self.config = Config::load(&leafy_core::paths::config_file()).unwrap_or_default();
            let all = std::fs::read_to_string(leafy_core::paths::config_file()).unwrap_or_default();
            self.fly = all.lines().find_map(|l| l.strip_prefix("panel_open = ")).unwrap_or("slide").trim().into();
            self.cc.flown = self.fly != "slide";
            if self.shown {
                self.state();
            }
        }
        if !self.cc.visible() {
            return;
        }
        let s = self.scale;
        let p = self.cc.spring.position.clamp(0.0, 1.0);
        let full = Rect::new(0.0, 0.0, self.screen.0, self.screen.1);
        let mut glass = leafy_shell::panel_glass(ui.theme, ui.theme.roles.container, 0.97);
        glass.border = 0.0;
        glass.fade = p;
        ui.scene.push_glass(full, 0.0, glass);

        let view = self.view();
        let sheet = self.layout(Some(ui.text)).panel;
        let (dy, fade) = cc::sheet_motion(&self.cc, view, s, sheet);
        let start = ui.scene.cmds.len();
        if self.top {
            self.paint_top(ui, 0.0);
        }
        let dt = leafy_shell::datetime::DateTime::now();
        let clock = format!("{:02}:{:02}", dt.hour, dt.minute);
        self.minute = dt.minute;
        if self.apart {
            ui.quads.clear();
            let y = sheet.y + if self.notes.is_empty() { 60.0 } else { 74.0 } * s;
            ui.text.layout(&clock, fonts::MEDIUM, 44.0 * s, 24.0 * s, y, ui.theme.roles.on_surface, ui.quads);
            if self.notes.is_empty() {
                ui.text.layout(leafy_core::i18n::t("No notifications"), fonts::REGULAR, 14.0 * s, 24.0 * s, y + 30.0 * s, ui.theme.roles.on_surface_variant, ui.quads);
            }
            ui.scene.push_text(ui.quads, None);
        }
        // Rows at rest, right under the tiles.
        let mut y = sheet.bottom() + if self.apart { 14.0 } else { 20.0 } * s;
        self.rows.clear();
        self.buttons.clear();
        self.clear = Rect::default();
        self.past = Rect::default();
        let mut under = None;
        let shown = !self.cc.editing;
        for i in 0..self.notes.len() {
            let n = &self.notes[i];
            let w = sheet.w - (14.0 + 42.0 + 12.0 + 16.0) * s;
            let lines = self.body(n, ui.text, w).len().max(1) as f32;
            let want = ROW * s + (lines - 1.0) * 18.0 * s + if self.unfolded == Some(n.id) && !n.actions.is_empty() { 44.0 * s } else { 0.0 };
            let h = self.tall.entry(n.id).or_insert(want);
            let k = if self.config.theme.animations { 0.25 } else { 1.0 };
            *h = if (want - *h).abs() < 0.6 { want.round() } else { *h + (want - *h) * k };
            let h = *h;
            self.rows.push(Rect::new(sheet.x, y, sheet.w, h));
            y += h + 3.0 * s;
        }
        // The notifications have a ground of their own, down to the edge.
        if shown && !self.apart && !self.tiles {
            let r = ui.theme.roles.clone();
            let top = sheet.bottom() + 6.0 * s;
            let plate = Rect::new(0.0, top, self.screen.0, (self.screen.1 - top).max(0.0) + 60.0 * s);
            let round = Corners { tl: 34.0 * s, tr: 34.0 * s, br: 0.0, bl: 0.0 };
            // As in Android 17: the tone 20 (light: 90) at a half.
            let light = self.config.theme.mode == ModeSetting::Light;
            let ground = if light { r.primary_container } else { r.on_primary };
            ui.scene.push_solid_corners(plate, round, ground.mix(r.container, 0.8).with_alpha(0.5));
            leafy_shell::rim(ui.scene, ui.theme, plate, round, 0.7);
            if self.notes.is_empty() && self.lamps.spring.is_none_or(|l| l.position < 0.5) {
                let d = 76.0 * s;
                let y = (top + 54.0 * s).max(top + (self.screen.1 - top) * 0.3 - d * 0.5);
                let disc = Rect::new((self.screen.0 - d) * 0.5, y, d, d);
                iconfont::draw(ui.scene, ui.text, Rect::new(disc.x + d * 0.2, disc.y + d * 0.2, d * 0.6, d * 0.6), '\u{e67e}', leafy_core::config::IconWeight::Fill, r.tertiary);
                ui.quads.clear();
                let t = leafy_core::i18n::t("You're all caught up");
                let w = ui.text.measure(t, fonts::MEDIUM, 17.0 * s);
                ui.text.layout(t, fonts::MEDIUM, 17.0 * s, (self.screen.0 - w) * 0.5, disc.bottom() + 34.0 * s, r.on_surface, ui.quads);
                ui.scene.push_text(ui.quads, None);
                under = Some(disc.bottom() + 62.0 * s);
            }
        }
        if shown {
            for i in 0..self.rows.len() {
                let row = self.rows[i];
                if row.y < self.screen.1 && row.bottom() > 0.0 {
                    self.paint_note(ui, i, row, self.rows.len());
                }
            }
        } else {
            self.rows.iter_mut().for_each(|r| *r = Rect::default());
        }
        let clears = shown && self.notes.iter().any(|n| n.clearable);
        let past = shown && self.history && !self.tiles && !self.locked;
        // Joined: less round where they meet.
        let (thin, small, side) = (3.0 * s, 8.0 * s, 48.0 * s);
        if clears {
            let label = leafy_core::i18n::t("Clear all");
            let px = 13.0 * s;
            let w = ui.text.measure(label, fonts::MEDIUM, px) + 36.0 * s;
            let b = Rect::new(sheet.x + (sheet.w - w - if past { side + thin } else { 0.0 }) * 0.5, y + 9.0 * s, w, 38.0 * s);
            let round = b.h * 0.5;
            let near = if past { small } else { round };
            leafy_shell::pane(ui.scene, ui.theme, b, Corners { tl: round, bl: round, tr: near, br: near }, ui.theme.roles.container_high.with_alpha(0.6));
            ui.quads.clear();
            ui.text.layout(label, fonts::MEDIUM, px, b.x + 18.0 * s, b.y + b.h * 0.5 + px * 0.36, ui.theme.roles.on_surface, ui.quads);
            ui.scene.push_text(ui.quads, None);
            self.clear = b;
        }
        if past {
            let h = 38.0 * s;
            let (b, near) = if clears { (Rect::new(self.clear.right() + thin, self.clear.y, side, h), small) } else { (Rect::new(sheet.x + (sheet.w - side - 12.0 * s) * 0.5, under.unwrap_or(y + 9.0 * s), side + 12.0 * s, h), h * 0.5) };
            leafy_shell::pane(ui.scene, ui.theme, b, Corners { tl: near, bl: near, tr: h * 0.5, br: h * 0.5 }, ui.theme.roles.container_high.with_alpha(0.6));
            let d = 19.0 * s;
            iconfont::draw(ui.scene, ui.text, Rect::new(b.x + (b.w - d) * 0.5, b.y + (h - d) * 0.5, d, d), '\u{e1a0}', leafy_core::config::IconWeight::Bold, ui.theme.roles.on_surface);
            self.past = b;
        }
        if dy != 0.0 {
            ui.scene.transform_from(start, (sheet.x, sheet.y), 1.0, 0.0, dy);
        }
        if fade < 1.0 {
            ui.scene.fade_from(start, fade);
        }

        if self.apart {
            if self.cc.flown {
                self.fly(ui.scene, start);
            }
            return;
        }
        let ctx = cc::Ctx { config: &self.config, online: self.online, volume: self.volume, media: &self.media, clock: Some((&clock, "")), time: self.time, wavy: self.config.theme.music_wave, press: self.press };
        cc::paint(&self.cc, &ctx, view, ui.theme, ui.text, ui.quads, ui.scene, s);
        self.paint_lamps(ui, start);
        let on = match self.near.kind { Some(Kind::Bt) => self.cc.bt_on, Some(Kind::Grid) => self.cc.grid, Some(Kind::Saver) => self.cc.saver, _ => self.online };
        self.near.paint(ui, start, self.screen, on);
        if self.cc.flown {
            self.fly(ui.scene, start);
        }
    }

    fn finger(&mut self, _: &mut Cx, f: &Finger) {
        match f.tip {
            Tip::Down if self.touch.is_none() => {
                self.fling = 0.0;
                let mut way = Way::Pending;
                let mut from = 0.0;
                if !self.cc.open {
                    self.pulled = f.x;
                    way = Way::Pull;
                    from = self.cc.spring.position.clamp(0.0, 1.0);
                } else if !self.lamps.open && self.near.open.is_none() && self.grab(f.x, f.y) {
                    way = Way::Held;
                }
                let now = Instant::now();
                self.touch = Some(Touch { id: f.id, start: (f.x, f.y), last: (f.x, f.y), at: now, down: now, speed: 0.0, way, from });
            }
            Tip::Down => {}
            _ if self.touch.as_ref().is_none_or(|t| t.id != f.id) => {}
            Tip::Move => {
                if self.touch.as_ref().is_some_and(|t| t.way == Way::Pull && !self.cc.open) {
                    // Only a real pull opens it.
                    let far = self.touch.as_ref().map_or(0.0, |t| f.y - t.start.1);
                    if far < 6.0 * self.scale {
                        return;
                    }
                    self.begin();
                }
                self.moved(f.x, f.y);
            }
            Tip::Up => {
                self.moved(f.x, f.y);
                self.up(f.x, f.y);
            }
            Tip::Cancel => {
                self.touch = None;
                self.list.release();
                self.drop();
                (self.cc.pull, self.cc.grow_pull) = (None, None);
            }
        }
    }

    fn event(&mut self, cx: &mut Cx, _: Rect, ev: &Ev) {
        match ev {
            Ev::Key(k) if k.sym == crate::app::sym::ESCAPE => {
                if self.near.open.is_some() {
                    self.near.end();
                } else if self.lamps.open {
                    self.lamps.open = false;
                } else if self.cc.editing {
                    self.cc.editing = false;
                    self.cc.save();
                } else {
                    self.close();
                }
            }
            Ev::Drop { files, .. } => match files.first().and_then(|f| f.to_str()).unwrap_or("") {
                "state" if self.shown => self.state(),
                "notes" if self.shown => self.heard(),
                "open" => {
                    self.begin();
                    self.cc.pull = None;
                }
                "tiles" => {
                    self.begin();
                    self.cc.set_short(self.apart);
                }
                "toggle" if self.cc.open => self.close(),
                "toggle" => self.begin(),
                "close" => self.close(),
                _ => {}
            },
            _ => return,
        }
        cx.redraw();
    }
}
