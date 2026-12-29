//! Photos one after another: to the left into the bin, to the right to stay.
//! Nothing is deleted before the end, when all of them are shown once more.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::Hits;
use crate::over;
use crate::pocket::{self, l, plural, Later, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone)]
struct Photo {
    path: PathBuf,
    at: i64,
    size: u64,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Back,
    Month(usize),
    Bin,
    Keep,
    Undo,
    Finish,
    Empty,
    Rescue(usize),
}

pub struct Swipe {
    scan: Later<Vec<Photo>>,
    /// Name of the month, its photos.
    months: Vec<(String, Vec<Photo>)>,
    /// Looked at before and kept.
    seen: HashSet<String>,
    deck: Vec<Photo>,
    at: usize,
    /// What was decided, for undoing: true into the bin.
    done: Vec<bool>,
    /// Looking over the bin.
    last: bool,
    pictures: HashMap<PathBuf, Option<Arc<Image>>>,
    load: Later<(PathBuf, Option<Image>)>,
    /// The card's place: moved by a finger, or flying away.
    x: f32,
    y: f32,
    held: Option<(f32, f32)>,
    fly: f32,
    scroll: crate::kit::Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    note: Option<(String, Instant)>,
}

fn kept() -> PathBuf {
    leafy_core::paths::data_dir().join("sorted")
}

fn scan() -> Vec<Photo> {
    let mut out = Vec::new();
    let mut dirs: Vec<PathBuf> = ["DCIM", "Pictures", "Download"].iter().map(|d| leafy_core::paths::home().join(d)).collect();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let (p, name) = (e.path(), e.file_name());
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| ["jpg", "jpeg", "png", "webp", "heic", "avif", "gif"].iter().any(|k| x.eq_ignore_ascii_case(k))) {
                let at = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
                out.push(Photo { path: p, at, size: m.len() });
            }
        }
    }
    out.sort_by_key(|p| -p.at);
    out
}

impl Swipe {
    pub fn new() -> Swipe {
        let mut s = Swipe {
            scan: Later::default(),
            months: Vec::new(),
            seen: std::fs::read_to_string(kept()).unwrap_or_default().lines().map(str::to_string).collect(),
            deck: Vec::new(),
            at: 0,
            done: Vec::new(),
            last: false,
            pictures: HashMap::new(),
            load: Later::default(),
            x: 0.0,
            y: 0.0,
            held: None,
            fly: 0.0,
            scroll: Default::default(),
            hits: Hits::new(),
            pressed: None,
            note: None,
        };
        s.scan.start(scan);
        s
    }

    fn binned(&self) -> Vec<&Photo> {
        self.deck.iter().zip(&self.done).filter(|d| *d.1).map(|d| d.0).collect()
    }

    fn decide(&mut self, bin: bool) {
        if self.at >= self.deck.len() || self.fly != 0.0 {
            return;
        }
        self.fly = if bin { -1.0 } else { 1.0 };
        crate::feel::hold();
    }

    fn landed(&mut self) {
        self.done.push(self.fly < 0.0);
        self.at += 1;
        (self.x, self.y, self.fly) = (0.0, 0.0, 0.0);
        if self.at >= self.deck.len() {
            self.last = true;
        }
    }

    /// Remember what stays: it is not asked about again.
    fn remember(&mut self) {
        for (p, bin) in self.deck.iter().zip(&self.done) {
            if !bin {
                self.seen.insert(p.path.to_string_lossy().into_owned());
            }
        }
        let _ = std::fs::create_dir_all(leafy_core::paths::data_dir());
        let _ = std::fs::write(kept(), self.seen.iter().cloned().collect::<Vec<_>>().join("\n"));
    }

    fn out(&mut self) {
        self.remember();
        self.deck.clear();
        self.done.clear();
        (self.at, self.last) = (0, false);
        self.pictures.clear();
        self.scan.start(scan);
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Back if self.deck.is_empty() => over::go(""),
            Hit::Back if self.last && self.at < self.deck.len() => self.last = false,
            Hit::Back if self.binned().is_empty() => self.out(),
            // Something waits for the bin: look at it first.
            Hit::Back if !self.last => self.last = true,
            Hit::Back => self.out(),
            Hit::Month(i) => {
                self.deck = self.months[i].1.iter().filter(|p| !self.seen.contains(p.path.to_string_lossy().as_ref())).cloned().collect();
                if self.deck.is_empty() {
                    // Everything was looked at: once more, then.
                    self.deck = self.months[i].1.clone();
                }
                (self.at, self.last) = (0, false);
                self.done.clear();
            }
            Hit::Bin => self.decide(true),
            Hit::Keep => self.decide(false),
            Hit::Undo => {
                if self.done.pop().is_some() {
                    self.at -= 1;
                    self.last = false;
                }
            }
            Hit::Finish => self.last = true,
            Hit::Rescue(i) => self.done[i] = false,
            Hit::Empty => {
                let all: Vec<Photo> = self.binned().into_iter().cloned().collect();
                let (mut n, mut size, mut bad) = (0, 0, String::new());
                for p in &all {
                    match leafy_core::fsio::trash(&p.path) {
                        Ok(_) => {
                            n += 1;
                            size += p.size;
                            sys::call_text("fresh", &p.path.to_string_lossy());
                        }
                        Err(e) => bad = format!(" · {}", e),
                    }
                }
                self.note = Some((format!("{}, {}", plural(n, l("photo in the bin", "zdjęcie w koszu"), l("photos in the bin", "zdjęcia w koszu"), l("photos in the bin", "zdjęć w koszu")), pocket::size(size as i64)) + &bad, Instant::now()));
                self.out();
            }
        }
    }

    fn picture(&self, p: &PathBuf) -> Option<Arc<Image>> {
        self.pictures.get(p).cloned().flatten()
    }

    fn paint_months(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Sort photos", "Sortuj zdjęcia"), Some(Hit::Back), &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        if self.months.is_empty() {
            let t = if self.scan.busy() { l("Looking for photos…", "Szukam zdjęć…") } else { l("There are no photos here", "Nie ma tu zdjęć") };
            pocket::empty(ui, list, g::PHOTO_CAMERA, t, "");
            return;
        }
        let (row, gap, n) = (68.0 * s, 3.0 * s, self.months.len());
        self.scroll.fit(list, n as f32 * (row + gap) + 20.0 * s);
        let start = ui.scene.cmds.len();
        for (i, (name, all)) in self.months.iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as f32 * (row + gap) - self.scroll.at, list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let ink = pocket::plate(ui, &format!("m{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let left = all.iter().filter(|p| !self.seen.contains(p.path.to_string_lossy().as_ref())).count();
            let size: u64 = all.iter().map(|p| p.size).sum();
            let under = format!("{} · {}", plural(all.len(), l("photo", "zdjęcie"), l("photos", "zdjęcia"), l("photos", "zdjęć")), pocket::size(size as i64));
            pocket::two(ui, r, r.x + 20.0 * s, r.right() - 70.0 * s, name, &under, ink, false, list);
            if left > 0 {
                let t = left.to_string();
                let w = ui.text.measure(&t, BOLD, 13.0 * s) + 20.0 * s;
                let b = Rect::new(r.right() - w - 16.0 * s, r.y + r.h * 0.5 - 13.0 * s, w, 26.0 * s);
                ui.scene.push_solid(b, 13.0 * s, c.primary_container);
                ui::label_centered(ui, &t, BOLD, 13.0, b, c.on_primary_container);
            } else {
                ui::icon(ui, Rect::new(r.right() - 46.0 * s, r.y, 26.0 * s, r.h), g::CHECK, 20.0, c.primary);
            }
            self.hits.add_in(r, list, Hit::Month(i));
        }
        ui::clip_page(ui, start, list);
        self.scroll.bar(ui);
    }

    fn paint_deck(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let mut tools = Vec::new();
        if !self.done.is_empty() {
            tools.push((g::UNDO, Hit::Undo));
            tools.push((g::CHECK, Hit::Finish));
        }
        pocket::head(ui, &mut self.hits, &mut area, &format!("{} / {}", self.at + 1, self.deck.len()), Some(Hit::Back), &tools);
        let foot = 96.0 * s;
        let room = Rect::new(area.x + 20.0 * s, area.y + 8.0 * s, area.w - 40.0 * s, area.h - foot - 16.0 * s);
        for k in (0..2).rev() {
            let Some(p) = self.deck.get(self.at + k).cloned() else { continue };
            let i = self.picture(&p.path);
            let (w, h) = i.as_ref().map_or((3.0, 4.0), |i| (i.width as f32, i.height as f32));
            let z = (room.w / w).min(room.h / h);
            let mut r = Rect::new(room.x + (room.w - w * z) * 0.5, room.y + (room.h - h * z) * 0.5, w * z, h * z);
            let gone = (self.x.abs() / (area.w * 0.5)).min(1.0);
            let start = ui.scene.cmds.len();
            if k == 1 {
                r = ui::scaled(r, 0.92 + 0.08 * gone);
            } else {
                r.x += self.x;
                r.y += self.y + self.x.abs() * 0.08;
                ui.scene.push_shadow_off(r, 4.0 * s, 24.0 * s, Color::BLACK.with_alpha(0.35), 20.0 * s);
            }
            match i {
                Some(i) => drop(ui.scene.push_image(r, 24.0 * s, i)),
                None => ui.scene.push_solid(r, 24.0 * s, c.container_high),
            }
            if k == 1 {
                ui.scene.fade_from(start, 0.35 + 0.65 * gone);
            } else if gone > 0.05 {
                let (ch, tint, ink) = if self.x < 0.0 { (g::DELETE, c.error, c.on_error) } else { (g::FAVORITE, c.primary, c.on_primary) };
                let d = (40.0 + 44.0 * gone) * s;
                let b = Rect::new(r.x + (r.w - d) * 0.5, r.y + (r.h - d) * 0.5, d, d);
                ui.scene.push_solid(b, d * 0.5, tint.with_alpha(gone * 0.95));
                ui::icon(ui, b, ch, 22.0 + 20.0 * gone, ink.with_alpha(gone));
            }
        }
        if let Some(p) = self.deck.get(self.at) {
            let t = format!("{} · {}", pocket::day_name(p.at), pocket::size(p.size as i64));
            ui::label_centered(ui, &t, REGULAR, 13.0, Rect::new(area.x, area.bottom() - foot - 8.0 * s, area.w, 18.0 * s), c.on_surface_variant);
        }
        let w = (area.w - 2.0 * PAD * s - 12.0 * s) * 0.5;
        let y = area.bottom() - 74.0 * s;
        let r = Rect::new(area.x + PAD * s, y, w, 58.0 * s);
        ui::pill_button(ui, "bin", r, Some(g::DELETE), l("Bin", "Do kosza"), false);
        self.hits.add(r, Hit::Bin);
        let r = Rect::new(r.right() + 12.0 * s, y, w, 58.0 * s);
        ui::pill_button(ui, "keep", r, Some(g::FAVORITE), l("Keep", "Zostaw"), true);
        self.hits.add(r, Hit::Keep);
    }

    fn paint_last(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let bin: Vec<(usize, Photo)> = self.deck.iter().cloned().enumerate().filter(|(i, _)| self.done.get(*i) == Some(&true)).collect();
        pocket::head(ui, &mut self.hits, &mut area, l("To the bin", "Do kosza"), Some(Hit::Back), &if self.done.is_empty() { vec![] } else { vec![(g::UNDO, Hit::Undo)] });
        if bin.is_empty() {
            pocket::empty(ui, area, g::CHECK, l("Everything stays", "Wszystko zostaje"), "");
            return;
        }
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h - 84.0 * s);
        let (n, gap) = (3, 6.0 * s);
        let one = (list.w - gap * (n - 1) as f32) / n as f32;
        self.scroll.fit(list, bin.len().div_ceil(n) as f32 * (one + gap) + 40.0 * s);
        let start = ui.scene.cmds.len();
        ui::label(ui, l("Tap one to keep it", "Dotknij, żeby któreś zostawić"), REGULAR, 13.5, list.x + 6.0 * s, list.y + 10.0 * s - self.scroll.at, c.on_surface_variant, list);
        for (k, (i, p)) in bin.iter().enumerate() {
            let r = Rect::new(list.x + (k % n) as f32 * (one + gap), list.y + 28.0 * s + (k / n) as f32 * (one + gap) - self.scroll.at, one, one);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            match self.picture(&p.path) {
                // Its middle, cut to a square.
                Some(img) => {
                    let z = (one / img.width as f32).max(one / img.height as f32);
                    let (w, h) = (img.width as f32 * z, img.height as f32 * z);
                    let at = ui.scene.cmds.len();
                    ui.scene.push_image(Rect::new(r.x + (one - w) * 0.5, r.y + (one - h) * 0.5, w, h), 0.0, img);
                    ui.scene.clip_from(at, Rect::new(r.x, r.y.max(list.y), r.w, (r.bottom().min(list.bottom()) - r.y.max(list.y)).max(0.0)));
                }
                None => ui.scene.push_solid(r, 14.0 * s, c.container_high),
            }
            self.hits.add_in(r, list, Hit::Rescue(*i));
        }
        ui::clip_page(ui, start, list);
        let size: u64 = bin.iter().map(|b| b.1.size).sum();
        let r = Rect::new(area.x + PAD * s, area.bottom() - 70.0 * s, area.w - 2.0 * PAD * s, 58.0 * s);
        ui::pill_button(ui, "empty", r, Some(g::DELETE), &format!("{} {} · {}", l("Bin", "Wyrzuć"), bin.len(), pocket::size(size as i64)), true);
        self.hits.add(r, Hit::Empty);
    }
}

impl App for Swipe {
    fn app_id(&self) -> &'static str {
        "leafy-gallery"
    }
    fn title(&self) -> String {
        l("Sort photos", "Sortuj zdjęcia").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn touch_drags(&self) -> bool {
        !self.deck.is_empty() && !self.last
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        if self.deck.is_empty() {
            self.paint_months(ui, area);
        } else if self.last {
            self.paint_last(ui, area);
        } else {
            self.paint_deck(ui, area);
        }
        pocket::note(ui, area, &mut self.note);
    }

    fn event(&mut self, cx: &mut Cx, area: Rect, ev: &Ev) {
        cx.redraw();
        let lists = self.deck.is_empty() || self.last;
        if lists && self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if !lists && self.pressed.is_none() && self.fly == 0.0 {
                    self.held = Some((*x, *y));
                }
            }
            Ev::Move(x, y) => {
                if let Some((fx, fy)) = self.held {
                    (self.x, self.y) = (x - fx, (y - fy) * 0.5);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if self.held.take().is_some() && self.x.abs() > area.w * 0.22 {
                    self.decide(self.x < 0.0);
                    return;
                }
                if lists && self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Leave => self.held = None,
            Ev::Key(k) if k.sym == sym::ESCAPE => self.act(Hit::Back),
            Ev::Key(k) if k.sym == sym::LEFT => self.decide(true),
            Ev::Key(k) if k.sym == sym::RIGHT => self.decide(false),
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.fly != 0.0 || self.held.is_none() && (self.x, self.y) != (0.0, 0.0) || self.note.is_some()
    }

    fn tick(&mut self, dt: f32) {
        if self.fly != 0.0 {
            self.x += self.fly * dt * 5200.0;
            if self.x.abs() > 1500.0 {
                self.landed();
            }
        } else if self.held.is_none() {
            let k = (-dt * 16.0).exp();
            (self.x, self.y) = (self.x * k, self.y * k);
            if self.x.abs() + self.y.abs() < 0.5 {
                (self.x, self.y) = (0.0, 0.0);
            }
        }
    }

    fn wakeup(&self) -> Option<Duration> {
        (self.scan.busy() || self.load.busy() || !self.deck.is_empty()).then(|| Duration::from_millis(40))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some(all) = self.scan.take() {
            self.months.clear();
            for p in all {
                let d = leafy_shell::datetime::DateTime::from_unix(p.at.div_euclid(1000));
                let name = pocket::capital(&format!("{} {}", month(d.month), d.year));
                match self.months.last_mut() {
                    Some(m) if m.0 == name => m.1.push(p),
                    _ => self.months.push((name, vec![p])),
                }
            }
            new = true;
        }
        if let Some((p, i)) = self.load.take() {
            self.pictures.insert(p, i.map(Arc::new));
            new = true;
        }
        if !self.load.busy() && !self.deck.is_empty() {
            // The next few ahead; those of the bin when it is looked over.
            let want: Vec<PathBuf> = if self.last { self.binned().iter().take(120).map(|p| p.path.clone()).collect() } else { self.deck.iter().skip(self.at).take(4).map(|p| p.path.clone()).collect() };
            if let Some(p) = want.iter().find(|p| !self.pictures.contains_key(*p)).cloned() {
                let side = if self.last { 300 } else { 1400 };
                self.load.start(move || {
                    let i = leafy_render::droid::file(&p, leafy_render::droid::within(side)).map(|i| i.0);
                    (p, i)
                });
            }
            let near: HashSet<&PathBuf> = want.iter().chain(self.deck.get(self.at.wrapping_sub(1)).map(|p| &p.path)).collect();
            self.pictures.retain(|p, _| near.contains(p));
        }
        new
    }

    fn closing(&mut self) {
        self.remember();
    }
}

/// A month's name on its own ("grudzień", not "grudnia").
fn month(m: u32) -> &'static str {
    let i = (m as usize).clamp(1, 12) - 1;
    l(
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][i],
        ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"][i],
    )
}
