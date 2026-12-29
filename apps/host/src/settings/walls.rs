//! Choosing a wallpaper: one's own and Wallhaven's tall ones, by words, topic,
//! colour and order; each seen whole with the clock on it before it is set.

use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

type Image = leafy_render::png::Image;

#[derive(Clone, PartialEq, Debug)]
pub enum WallHit {
    Filter(usize),
    Choose(usize, usize),
    Own,
    See(usize),
    Set(u8),
    Page,
    Drop,
    /// The seen one itself: dragged aside.
    Photo,
}

type Choice = ((&'static str, &'static str), &'static str);
const TOPIC: usize = 0;
const COLOUR: usize = 1;
const ORDER: usize = 2;
#[rustfmt::skip]
const FILTERS: [((&str, &str), &[Choice]); 3] = [
    (("Topic", "Temat"), &[(("Anything", "Wszystko"), ""), (("Nature", "Natura"), "nature"), (("Forest", "Las"), "forest"), (("Mountains", "Góry"), "mountains"), (("Sea", "Morze"), "sea"), (("Sky", "Niebo"), "sky"), (("Space", "Kosmos"), "space"), (("City", "Miasto"), "cityscape"),
        (("Abstract", "Abstrakcja"), "abstract"), (("Minimalism", "Minimalizm"), "minimalism"), (("Drawings", "Rysunki"), "digital art"), (("Pixel art", "Pixel art"), "pixel art"), (("Animals", "Zwierzęta"), "animals"), (("Flowers", "Kwiaty"), "flowers"), (("Cars", "Auta"), "car"), (("Games", "Gry"), "video games"), (("Anime", "Anime"), "anime")]),
    (("Colour", "Kolor"), &[(("Any", "Dowolny"), ""), (("Red", "Czerwony"), "cc0000"), (("Orange", "Pomarańczowy"), "ff9900"), (("Yellow", "Żółty"), "ffff00"), (("Green", "Zielony"), "669900"), (("Teal", "Morski"), "66cccc"), (("Blue", "Niebieski"), "0066cc"), (("Purple", "Fioletowy"), "663399"),
        (("Pink", "Różowy"), "ea4c88"), (("Brown", "Brązowy"), "663300"), (("Black", "Czarny"), "000000"), (("Grey", "Szary"), "999999"), (("White", "Biały"), "ffffff")]),
    (("Order", "Kolejność"), &[(("Most liked", "Najbardziej lubiane"), "favorites"), (("Most viewed", "Najczęściej oglądane"), "views"), (("Random", "Losowe"), "random")]),
];

#[derive(Clone, Debug, PartialEq)]
struct Pic {
    /// What the Java half gets it by, small and whole.
    small: String,
    whole: String,
    /// Its page and size; empty for one's own.
    page: String,
    size: String,
}

struct Found {
    pics: Vec<Pic>,
    next: Option<u32>,
    seed: String,
    failed: bool,
}

#[derive(Default)]
pub struct Walls {
    look: [usize; 3],
    open: Option<usize>,
    words: String,
    mine: Vec<Pic>,
    pics: Vec<Pic>,
    next: Option<u32>,
    seed: String,
    failed: bool,
    coming: Option<Receiver<Found>>,
    /// Those of an older question are not wanted any more.
    have: HashMap<String, Option<Arc<Image>>>,
    asked: HashSet<String>,
    ask: Option<Sender<(String, String)>>,
    got: Option<Receiver<(String, Option<Image>)>>,
    clock: Option<Arc<Image>>,
    clock_of: String,
    /// The one seen whole; in `mine` first, then in `pics`.
    pub seen: Option<usize>,
    pub drag: Option<(f32, f32)>,
    setting: Option<(u8, Receiver<bool>)>,
    done: Option<(u8, bool)>,
    fresh: bool,
    mine_at: Option<std::time::Instant>,
}

/// Tall pictures without people one did not ask for; before the summer of
/// 2022, when those painted by AI began to come and cannot be told apart.
fn parse(text: &str) -> (Vec<Pic>, bool, String) {
    let Some(root) = leafy_core::json::parse(text) else { return (Vec::new(), false, String::new()) };
    let text = |e: &leafy_core::json::J, k: &str| e.get(k).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
    let pics = root.get("data").and_then(|d| d.arr()).map_or(&[][..], |v| v).iter().filter(|e| text(e, "purity") == "sfw" && matches!(text(e, "created_at").as_str(), d if !d.is_empty() && d < "2022-07")).filter_map(|e| {
        let small = e.get("thumbs").map(|t| text(t, "original"))?;
        let whole = text(e, "path");
        (small.starts_with("https://th.wallhaven.cc/") && whole.starts_with("https://w.wallhaven.cc/")).then(|| Pic { small, whole, page: text(e, "id"), size: text(e, "resolution").replace('x', "×") })
    });
    let meta = root.get("meta");
    let num = |k: &str| meta.and_then(|m| m.get(k)).and_then(|v| v.num()).unwrap_or(0.0);
    (pics.collect(), num("current_page") < num("last_page"), meta.map(|m| text(m, "seed")).unwrap_or_default())
}

fn question(words: &str, look: [usize; 3]) -> String {
    let of = |f: usize| FILTERS[f].1[look[f]].1;
    let what = of(TOPIC);
    let q = match (words.is_empty(), what) {
        (true, "") => "-women -model -girl".to_string(),
        // Every word has to be there, else it guesses freely.
        _ => {
            let mut q: Vec<String> = words.split_whitespace().chain(what.split(' ').filter(|w| !w.is_empty() && what != "anime")).map(|w| format!("+{w}")).collect();
            if !["girl", "woman", "women", "model", "people"].iter().any(|w| words.to_lowercase().contains(w)) {
                q.extend(["-women", "-model", "-girl"].map(String::from));
            }
            q.join(" ")
        }
    };
    let kind = if what == "anime" { "010" } else if words.is_empty() { "100" } else { "110" };
    let q: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("categories={kind}&purity=100&sorting={}&atleast=1080x1920&ratios=portrait&q={q}&colors={}", of(ORDER), of(COLOUR))
}

impl Walls {
    /// The page was opened.
    pub fn enter(&mut self) {
        if self.ask.is_none() {
            let (ask, todo) = channel::<(String, String)>();
            let (tell, got) = channel();
            let todo = Arc::new(std::sync::Mutex::new(todo));
            for _ in 0..4 {
                let (todo, tell, own) = (todo.clone(), tell.clone(), sys::mine());
                std::thread::spawn(move || {
                    sys::own(own);
                    loop {
                        let Ok((verb, arg)) = todo.lock().unwrap().recv() else { return };
                        if tell.send((format!("{verb} {arg}"), sys::part_image(&verb, &arg))).is_err() {
                            return;
                        }
                    }
                });
            }
            (self.ask, self.got) = (Some(ask), Some(got));
        }
        self.look_mine();
        if self.pics.is_empty() {
            self.find("");
        }
    }

    fn look_mine(&mut self) {
        self.mine_at = Some(std::time::Instant::now());
        let new: Vec<Pic> = sys::part("walls", "mine ").lines().map(|n| Pic { small: format!("mine:{n}"), whole: format!("mine:{n}"), page: String::new(), size: String::new() }).collect();
        if new != self.mine {
            // The one being looked at stays the same one.
            if let Some(i) = self.seen {
                let now = self.at(i).cloned();
                self.mine = new;
                self.seen = now.and_then(|p| self.mine.iter().chain(&self.pics).position(|x| *x == p));
            } else {
                self.mine = new;
            }
        }
    }

    pub fn find(&mut self, words: &str) {
        self.words = words.trim().to_string();
        self.pics.clear();
        self.next = Some(1);
        self.seed.clear();
        self.coming = None;
        self.more();
    }

    fn more(&mut self) {
        let Some(first) = self.next else { return };
        if self.coming.is_some() {
            return;
        }
        let (ask, seed, own) = (question(&self.words, self.look), self.seed.clone(), sys::mine());
        self.coming = Some(kit::background(move || {
            sys::own(own);
            let mut out = Found { pics: Vec::new(), next: Some(first), seed, failed: false };
            // Many are left out, so a few pages at once.
            for _ in 0..4 {
                let Some(n) = out.next else { break };
                let text = sys::part("walls", &format!("find {ask}&page={n}{}", if out.seed.is_empty() { String::new() } else { format!("&seed={}", out.seed) }));
                if text.is_empty() {
                    out.failed = true;
                    break;
                }
                let (mut pics, more, seed) = parse(&text);
                out.pics.append(&mut pics);
                out.next = more.then_some(n + 1);
                if seed.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    out.seed = seed;
                }
                if out.pics.len() >= 18 {
                    break;
                }
            }
            out
        }));
    }

    fn at(&self, i: usize) -> Option<&Pic> {
        self.mine.get(i).or_else(|| self.pics.get(i.checked_sub(self.mine.len())?))
    }

    fn count(&self) -> usize {
        self.mine.len() + self.pics.len()
    }

    fn pic(&mut self, verb: &str, arg: String) -> Option<Arc<Image>> {
        let k = format!("{verb} {arg}");
        if self.asked.insert(k.clone()) {
            if let Some(a) = &self.ask {
                let _ = a.send((verb.into(), arg));
            }
        }
        self.have.get(&k).cloned().flatten()
    }

    /// The lock screen's one was changed a moment ago; said once.
    pub fn locked(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    pub fn busy(&self) -> bool {
        self.coming.is_some() || self.setting.is_some() || self.asked.len() > self.have.len()
    }

    pub fn poll(&mut self) -> bool {
        let mut any = false;
        if let Some(g) = &self.got {
            while let Ok((k, p)) = g.try_recv() {
                if k.starts_with("clock ") {
                    self.clock = p.map(Arc::new);
                    self.have.insert(k, None);
                } else {
                    self.have.insert(k, p.map(Arc::new));
                }
                any = true;
            }
        }
        if let Some(Ok(f)) = self.coming.as_ref().map(|c| c.try_recv()) {
            self.coming = None;
            for p in f.pics {
                if !self.pics.contains(&p) {
                    self.pics.push(p);
                }
            }
            (self.next, self.seed, self.failed) = (f.next, f.seed, f.failed);
            any = true;
        }
        if let Some((which, Ok(ok))) = self.setting.as_ref().map(|s| (s.0, s.1.try_recv())) {
            self.setting = None;
            self.done = Some((which, ok));
            self.fresh = ok && which & 2 != 0;
            crate::feel::tap();
            any = true;
        }
        if self.mine_at.is_some_and(|t| t.elapsed().as_millis() > 1500) {
            let n = self.mine.clone();
            self.look_mine();
            any |= n != self.mine;
        }
        any
    }
}

impl Settings {
    pub fn wall_press(&mut self, hit: WallHit, x: f32) {
        let w = &mut self.walls;
        match hit {
            WallHit::Filter(f) => w.open = if w.open == Some(f) { None } else { Some(f) },
            WallHit::Choose(f, i) => {
                w.look[f] = i;
                w.open = None;
                let words = w.words.clone();
                w.find(&words);
                self.scrolls.remove("Walls");
            }
            WallHit::Own => drop(sys::part("walls", "own ")),
            WallHit::See(i) => (w.seen, w.done) = (Some(i), None),
            WallHit::Photo => w.drag = Some((x, x)),
            WallHit::Page => {
                if let Some(p) = w.seen.and_then(|i| w.at(i)) {
                    sys::part("walls", &format!("page {}", p.page));
                }
            }
            WallHit::Drop => {
                if let Some(p) = w.seen.and_then(|i| w.at(i)).cloned() {
                    sys::part("walls", &format!("drop {}", p.whole));
                    w.seen = None;
                    w.look_mine();
                }
            }
            WallHit::Set(which) => {
                if w.setting.is_some() {
                    return;
                }
                if let Some(p) = w.seen.and_then(|i| w.at(i)).cloned() {
                    let own = sys::mine();
                    w.done = None;
                    w.setting = Some((which, kit::background(move || {
                        sys::own(own);
                        sys::part("walls", &format!("set {which} {}", p.whole)) == "ok"
                    })));
                }
            }
        }
    }

    /// Let go of the photo: the next one, or this one again.
    pub fn wall_up(&mut self, wide: f32) {
        let w = &mut self.walls;
        let (Some((from, now)), Some(i)) = (w.drag.take(), w.seen) else { return };
        let d = now - from;
        let to = if d < -wide * 0.18 { i + 1 } else if d > wide * 0.18 { i.wrapping_sub(1) } else { i };
        if to != i && to < w.count() {
            (w.seen, w.done) = (Some(to), None);
            crate::feel::step();
        }
        if to + 4 > w.count() {
            w.more();
        }
    }

    pub fn walls_page(&mut self, ui: &mut Ui, area: Rect, from: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let bar = Rect::new(clip.x, from, clip.w, 52.0 * k);
        self.search.paint(ui, "walls", bar);
        self.hits.add_in(bar, clip, Hit::Search);
        let mut y = bar.bottom() + 10.0 * k;
        // What to narrow it by.
        let mut x = clip.x;
        for (f, (name, options)) in FILTERS.iter().enumerate() {
            let on = self.walls.look[f];
            let text = if on > 0 || f == ORDER { say(options[on].0) } else { say(*name) };
            let w = kit::text_width(ui, text, BOLD, 13.5) + 46.0 * k;
            if x + w > clip.right() && x > clip.x {
                x = clip.x;
                y += 42.0 * k;
            }
            let r = Rect::new(x, y, w, 36.0 * k);
            let open = self.walls.open == Some(f);
            let lit = on > 0 || open;
            let (bg, fg) = if lit { (c.primary, c.on_primary) } else { (ui.theme.control(), c.on_surface) };
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(r.h * if open { 0.3 } else { 0.5 }), bg);
            ui::label(ui, text, BOLD, 13.5, r.x + 16.0 * k, r.y + r.h * 0.5, fg, clip);
            ui::icon(ui, Rect::new(r.right() - 28.0 * k, r.y, 20.0 * k, r.h), g::EXPAND_MORE, 18.0, fg);
            self.hits.add_in(r, clip, Hit::Wall(WallHit::Filter(f)));
            x += w + 6.0 * k;
        }
        y += 48.0 * k;
        if let Some(f) = self.walls.open {
            let names: Vec<&str> = FILTERS[f].1.iter().map(|o| say(o.0)).collect();
            let mut inner = Hits::new();
            y = kit::chips(ui, &mut inner, "wallf", clip, y, "", &names, Some(self.walls.look[f]), |i| Hit::Wall(WallHit::Choose(f, i)));
            self.hits.extend_in(inner, clip);
            y += 4.0 * k;
        }
        let gap = 8.0 * k;
        let w = (clip.w - 2.0 * gap) / 3.0;
        let h = w * 1.95;
        let mine = self.walls.mine.len();
        let some = self.walls.words.is_empty() && self.walls.look[..2] == [0, 0];
        let head = |ui: &mut Ui, text: &str, y: &mut f32| {
            ui::label(ui, text, BOLD, 13.5, clip.x + 4.0 * k, *y + 12.0 * k, c.primary, clip);
            *y += 30.0 * k;
        };
        let mut cells: Vec<(Rect, Option<usize>)> = Vec::new();
        if some {
            head(ui, say(("Yours", "Twoje")), &mut y);
            for i in 0..mine.min(5) + 1 {
                cells.push((Rect::new(clip.x + (i % 3) as f32 * (w + gap), y + (i / 3) as f32 * (h + gap), w, h), i.checked_sub(1)));
            }
            y += (mine.min(5) / 3 + 1) as f32 * (h + gap) + 8.0 * k;
        }
        head(ui, "Wallhaven", &mut y);
        let n = self.walls.pics.len();
        for i in 0..n {
            cells.push((Rect::new(clip.x + (i % 3) as f32 * (w + gap), y + (i / 3) as f32 * (h + gap), w, h), Some(mine + i)));
        }
        y += n.div_ceil(3) as f32 * (h + gap);
        for (r, i) in cells {
            if r.bottom() < clip.y - h || r.y > clip.bottom() + h {
                continue;
            }
            let Some(i) = i else {
                ui::pane(ui.scene, ui.theme, r, Corners::uniform(18.0 * k), ui.theme.card());
                ui::icon(ui, Rect::new(r.x, r.y + r.h * 0.5 - 34.0 * k, r.w, 34.0 * k), g::IMAGE, 28.0, c.primary);
                ui::label_centered(ui, say(("From photos", "Ze zdjęć")), BOLD, 13.0, Rect::new(r.x, r.y + r.h * 0.5 + 4.0 * k, r.w, 24.0 * k), c.on_surface);
                self.hits.add_in(r, clip, Hit::Wall(WallHit::Own));
                continue;
            };
            let arg = format!("{} {} {}", w as u32, h as u32, self.walls.at(i).unwrap().small);
            let d = ui::scaled(r, ui.press_scale(&format!("wall{i}"), r));
            match self.walls.pic("wallpic", arg) {
                Some(p) => drop(ui.scene.push_image(d, 18.0 * k, p)),
                None => ui.scene.push_solid(d, 18.0 * k, ui.theme.card()),
            }
            self.hits.add_in(r, clip, Hit::Wall(WallHit::See(i)));
        }
        let says = if self.walls.coming.is_some() {
            Some(say(("Looking…", "Szukam…")))
        } else if self.walls.failed {
            Some(say(("Wallhaven does not answer", "Wallhaven nie odpowiada")))
        } else if n == 0 {
            Some(say(("Nothing found", "Nic nie znaleziono")))
        } else {
            None
        };
        if let Some(t) = says {
            ui::label_centered(ui, t, REGULAR, 14.0, Rect::new(clip.x, y, clip.w, 50.0 * k), c.on_surface_variant);
            y += 50.0 * k;
        } else if y < area.bottom() + h * 2.0 {
            self.walls.more();
        }
        y
    }

    /// One wallpaper as it will look, over the whole screen.
    pub fn wall_seen(&mut self, ui: &mut Ui, area: Rect) {
        let k = ui.scale;
        let Some(i) = self.walls.seen else { return };
        let Some(pic) = self.walls.at(i).cloned() else {
            self.walls.seen = None;
            return;
        };
        self.hits.clear();
        let full = crate::host::surface();
        let (pw, ph) = (full.w as u32, full.h as u32);
        ui.scene.push_solid(full, 0.0, Color::BLACK);
        self.hits.add(full, Hit::Wall(WallHit::Photo));
        let aim = match self.walls.drag {
            Some((a, b)) => {
                let at = i as f32 - (b - a) / full.w;
                ui.fx.place("wallat", at);
                at
            }
            None => ui.fx.mix("wallat", i as f32),
        };
        // (Opened from the list: no gliding past all between.)
        let at = if (aim - i as f32).abs() > 1.2 { ui.fx.place("wallat", i as f32); i as f32 } else { aim };
        for j in i.saturating_sub(1)..=(i + 1).min(self.walls.count() - 1) {
            let r = Rect::new((j as f32 - at) * (full.w + 14.0 * k), 0.0, full.w, full.h);
            let p = self.walls.at(j).cloned().unwrap();
            let show = r.x < full.w && r.right() > 0.0;
            let whole = if j == i || show { self.walls.pic("wallpic", format!("{pw} {ph} {}", p.whole)) } else { None };
            let image = whole.or_else(|| {
                let w = (area.w.min(640.0 * k) - 32.0 * k - 16.0 * k) / 3.0;
                self.walls.pic("wallpic", format!("{} {} {}", w as u32, (w * 1.95) as u32, p.small))
            });
            if let (true, Some(m)) = (show, image) {
                ui.scene.push_image(r, 0.0, m);
            }
        }
        // The clock as it is on the lock screen.
        let style = self.v.get("lock.clock").to_string();
        let ch = full.w * 0.92;
        let want = format!("{style} {pw} {} bare", ch as u32);
        if self.walls.clock_of != want {
            self.walls.clock_of = want.clone();
            self.walls.asked.remove(&format!("clock {want}"));
            self.walls.pic("clock", want);
        }
        if let Some(m) = self.walls.clock.clone() {
            ui.scene.push_image(Rect::new(0.0, area.y + 20.0 * k, full.w, ch), 0.0, m);
        }
        let glass = ui.theme.panel_glass(ui.theme.roles.container, 0.7);
        let c = ui.theme.roles.clone();
        let round = |s: &mut Settings, ui: &mut Ui, r: Rect, ch: char, hit: Hit| {
            ui.scene.push_glass(r, r.h * 0.5, glass.clone());
            ui::icon(ui, r, ch, 22.0, c.on_surface);
            s.hits.add(r, hit);
        };
        round(self, ui, Rect::new(16.0 * k, area.y + 12.0 * k, 46.0 * k, 46.0 * k), g::CLOSE, Hit::Back);
        let right = Rect::new(full.w - 62.0 * k, area.y + 12.0 * k, 46.0 * k, 46.0 * k);
        if pic.page.is_empty() {
            round(self, ui, right, g::DELETE, Hit::Wall(WallHit::Drop));
        } else {
            round(self, ui, right, g::OPEN_IN_NEW, Hit::Wall(WallHit::Page));
        }
        let w = (full.w - 32.0 * k).min(420.0 * k);
        let card = Rect::new((full.w - w) * 0.5, area.bottom() - 130.0 * k, w, 118.0 * k);
        ui.scene.push_glass(card, 30.0 * k, glass.clone());
        let line = match (&self.walls.setting, self.walls.done) {
            (Some(_), _) => say(("Setting…", "Ustawiam…")).to_string(),
            (_, Some((_, true))) => say(("Set", "Ustawiono")).into(),
            (_, Some((_, false))) => say(("Did not work", "Nie udało się")).into(),
            _ if pic.page.is_empty() => say(("Yours", "Twoja")).into(),
            _ => format!("Wallhaven · {}", pic.size),
        };
        ui::label_centered(ui, &line, BOLD, 14.0, Rect::new(card.x, card.y + 10.0 * k, card.w, 28.0 * k), c.on_surface);
        let bw = (card.w - 24.0 * k - 12.0 * k) / 3.0;
        for (n, (which, name)) in [(1u8, ("Home", "Główny")), (2, ("Lock", "Blokada")), (3, ("Both", "Oba"))].into_iter().enumerate() {
            let r = Rect::new(card.x + 12.0 * k + n as f32 * (bw + 6.0 * k), card.bottom() - 62.0 * k, bw, 48.0 * k);
            ui::pill_button(ui, name.0, r, None, say(name), which == 3);
            self.hits.add(r, Hit::Wall(WallHit::Set(which)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_and_older_ones() {
        let one = |date: &str, purity: &str| format!(r#"{{"id":"a","purity":"{purity}","created_at":"{date}","resolution":"1440x3200","path":"https://w.wallhaven.cc/full/a/a.jpg","thumbs":{{"original":"https://th.wallhaven.cc/orig/a/a.jpg"}}}}"#);
        let text = format!(r#"{{"data":[{},{},{}],"meta":{{"current_page":1,"last_page":3,"seed":"xY1"}}}}"#, one("2020-01-01", "sfw"), one("2024-01-01", "sfw"), one("2020-01-01", "sketchy"));
        let (pics, more, seed) = parse(&text);
        assert_eq!((pics.len(), more, seed.as_str(), pics[0].size.as_str()), (1, true, "xY1", "1440×3200"));
    }

    #[test]
    fn questions_ask_for_tall_ones() {
        let q = question("kot śpi", [12, 6, 0]);
        assert!(q.contains("ratios=portrait") && q.contains("purity=100") && q.contains("q=%2Bkot%20%2B%C5%9Bpi%20%2Banimals%20-women") && q.contains("colors=0066cc"), "{q}");
    }
}
