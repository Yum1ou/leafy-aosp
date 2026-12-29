//! What comes up over the home screen: an app's picture and category, and the
//! widgets the installed apps offer. While one is up fingers are a pointer.

use crate::app::{sym, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{Hits, Scroll};
use crate::pocket::{self, l, Answer, Ask, Later, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::png::Image;
use leafy_render::Corners;
use leafy_shell::iconcache::IconCache;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// What was decided; the home screen does it.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// The picture of an app: `None` is its own again.
    Icon(String, Option<String>),
    Photo(String),
    Pack(Option<String>),
    /// Choose among these: signs, or a pack's.
    Signs(String),
    From(String, String),
    Category(String, usize),
    NewCategory(String),
    CategoryName(usize),
    CategoryFirst(usize),
    CategoryGone(usize),
    Widget(String),
    Nothing,
}

/// A thing of a list with a picture: its value and what is under it.
#[derive(Clone)]
struct Offer {
    id: String,
    app: String,
    name: String,
    size: String,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Close,
    One(usize),
    Clear,
    All,
}

pub enum Sheet {
    Ask(Ask<Do>),
    Icons(Icons),
    Offers(Offers),
}

/// A grid of pictures for one app.
pub struct Icons {
    app: String,
    title: String,
    /// The pack they are from.
    pack: Option<String>,
    all: Vec<String>,
    read: Later<Vec<String>>,
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    since: Instant,
}

/// Widgets of the installed apps.
pub struct Offers {
    all: Vec<Offer>,
    read: Later<Vec<Offer>>,
    pictures: HashMap<usize, Option<Arc<Image>>>,
    load: Later<(usize, Option<Image>)>,
    seen: Vec<usize>,
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    since: Instant,
}

/// What an app may look like: from its own picture to a photo.
pub fn faces(id: &str, name: &str, changed: bool, pack: bool) -> Sheet {
    let mut rows = vec![(g::STYLE, l("A sign", "Znak").to_string(), Do::Signs(id.into())), (g::IMAGE, l("A picture", "Obraz").into(), Do::Photo(id.into()))];
    for line in sys::ask("packs", "").unwrap_or_default().lines().take(5) {
        if let Some((p, n)) = line.split_once('\t') {
            rows.push((g::PALETTE, n.into(), Do::From(id.into(), p.into())));
        }
    }
    if changed {
        rows.push((g::UNDO, l("Its own again", "Przywróć własną").into(), Do::Icon(id.into(), None)));
    }
    if pack {
        rows.push((g::CLOSE, l("Stop using the icon pack", "Wyłącz paczkę ikon").into(), Do::Pack(None)));
    }
    Sheet::Ask(Ask::new(name, "", rows))
}

pub fn categories(id: &str, name: &str, now: usize) -> Sheet {
    let mut rows: Vec<(char, String, Do)> = leafy_shell::apps::category_order().into_iter().map(|i| (if i == now { g::CHECK } else { g::FOLDER }, leafy_shell::apps::category_name(i), Do::Category(id.into(), i))).collect();
    rows.insert(0, (g::ADD, l("New category", "Nowa kategoria").into(), Do::NewCategory(id.into())));
    Sheet::Ask(Ask::new(name, "", rows))
}

pub fn category(i: usize, own: bool) -> Sheet {
    let mut rows = vec![(g::EDIT, l("Rename", "Zmień nazwę").to_string(), Do::CategoryName(i)), (g::ARROW_BACK, l("Show first", "Pokazuj jako pierwszą").into(), Do::CategoryFirst(i))];
    if own {
        rows.push((g::DELETE, l("Delete; the apps go back to theirs", "Usuń; aplikacje wrócą do swoich").into(), Do::CategoryGone(i)));
    }
    Sheet::Ask(Ask::new(leafy_shell::apps::category_name(i), "", rows))
}

impl Icons {
    pub fn signs(app: &str) -> Icons {
        let all = g::ALL.iter().map(|c| format!("sign:{:x}", *c as u32)).collect();
        Icons { app: app.into(), title: l("Choose a sign", "Wybierz znak").into(), pack: None, all, read: Later::default(), scroll: Scroll::default(), hits: Hits::new(), pressed: None, since: Instant::now() }
    }

    pub fn pack(app: &str, pack: &str) -> Icons {
        let mut i = Icons::signs(app);
        i.all.clear();
        i.title = l("Choose an icon", "Wybierz ikonę").into();
        i.pack = Some(pack.into());
        let ask = format!("{pack}\t{app}");
        let p = pack.to_string();
        i.read.start(move || sys::ask("pack", &ask).unwrap_or_default().lines().map(|n| format!("pack:{p}/{n}")).collect());
        i
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect, icons: &mut IconCache, look: &str) {
        let s = ui.scale;
        self.hits.clear();
        let mut p = panel(ui, area, self.since);
        pocket::head(ui, &mut self.hits, &mut p, &self.title, Some(Hit::Close), &[]);
        let mut list = Rect::new(p.x + PAD * s, p.y, p.w - 2.0 * PAD * s, p.h);
        if self.pack.is_some() {
            let r = Rect::new(list.x, list.y, list.w, 48.0 * s);
            ui::pill_button(ui, "all", r, Some(g::APPS), l("Use the pack for every app", "Użyj paczki dla wszystkich aplikacji"), true);
            self.hits.add(r, Hit::All);
            (list.y, list.h) = (list.y + 60.0 * s, list.h - 60.0 * s);
        }
        if self.all.is_empty() {
            let t = if self.read.busy() { l("Reading the icons…", "Wczytywanie ikon…") } else { l("Nothing in this pack", "Nic w tej paczce") };
            pocket::empty(ui, list, g::PALETTE, t, "");
            return;
        }
        let cols = 5;
        let cell = list.w / cols as f32;
        self.scroll.fit(list, self.all.len().div_ceil(cols) as f32 * cell + 24.0 * s);
        let start = ui.scene.cmds.len();
        let first = (self.scroll.at / cell) as usize * cols;
        for i in first..(first + ((list.h / cell) as usize + 2) * cols).min(self.all.len()) {
            let r = Rect::new(list.x + (i % cols) as f32 * cell, list.y + (i / cols) as f32 * cell - self.scroll.at, cell, cell);
            let d = cell * 0.76;
            let b = Rect::new(r.x + (cell - d) * 0.5, r.y + (cell - d) * 0.5, d, d);
            match icons.get(&format!("droid:{look};{}", self.all[i])) {
                Some(img) => drop(ui.scene.push_image(b, 0.0, img)),
                None => ui.scene.push_solid(b, d * 0.5, ui.theme.control()),
            }
            self.hits.add_in(r, list, Hit::One(i));
        }
        ui::clip_page(ui, start, list);
        self.scroll.bar(ui);
    }
}

impl Offers {
    pub fn new() -> Offers {
        let mut o = Offers { all: Vec::new(), read: Later::default(), pictures: HashMap::new(), load: Later::default(), seen: Vec::new(), scroll: Scroll::default(), hits: Hits::new(), pressed: None, since: Instant::now() };
        o.read.start(|| {
            let mut all: Vec<Offer> = sys::ask("offers", "")
                .unwrap_or_default()
                .lines()
                .filter_map(|l| {
                    let mut c = l.split('\t').map(str::to_string);
                    Some(Offer { id: c.next()?, app: c.next()?, name: c.next()?, size: c.next()? })
                })
                .collect();
            all.sort_by_key(|o| (pocket::plain(&o.app), pocket::plain(&o.name)));
            all
        });
        o
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        self.seen.clear();
        let mut p = panel(ui, area, self.since);
        pocket::head(ui, &mut self.hits, &mut p, l("Widgets of apps", "Widżety aplikacji"), Some(Hit::Close), &[]);
        let list = Rect::new(p.x + PAD * s, p.y, p.w - 2.0 * PAD * s, p.h);
        if self.all.is_empty() {
            let t = if self.read.busy() { l("Asking the apps…", "Pytam aplikacje…") } else { l("No app has a widget", "Żadna aplikacja nie ma widżetu") };
            pocket::empty(ui, list, g::STYLE, t, "");
            return;
        }
        let (gap, high, head) = (10.0 * s, 176.0 * s, 42.0 * s);
        let one = (list.w - gap) * 0.5;
        // Two side by side, a new line for every app.
        let (mut y, mut col) = (0.0, 0);
        let mut at = Vec::with_capacity(self.all.len());
        let mut heads = Vec::new();
        for (i, o) in self.all.iter().enumerate() {
            if i == 0 || self.all[i - 1].app != o.app {
                if i > 0 {
                    y += high + gap;
                }
                heads.push((y, i));
                (y, col) = (y + head, 0);
            } else if col == 2 {
                (y, col) = (y + high + gap, 0);
            }
            at.push((col as f32 * (one + gap), y));
            col += 1;
        }
        self.scroll.fit(list, y + high + 30.0 * s);
        let start = ui.scene.cmds.len();
        for (y, i) in heads {
            let y = list.y + y - self.scroll.at;
            if y < list.bottom() && y + head > list.y {
                ui::label(ui, &self.all[i].app, BOLD, 15.0, list.x + 6.0 * s, y + head * 0.55, c.primary, list);
            }
        }
        for (i, (x, y)) in at.into_iter().enumerate() {
            let r = Rect::new(list.x + x, list.y + y - self.scroll.at, one, high);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            self.seen.push(i);
            pocket::plate(ui, &format!("w{i}"), r, Corners::uniform(ui.theme.r(22.0) * s), false);
            let room = Rect::new(r.x + 12.0 * s, r.y + 12.0 * s, r.w - 24.0 * s, r.h - 66.0 * s);
            if let Some(Some(img)) = self.pictures.get(&i) {
                let z = (room.w / img.width as f32).min(room.h / img.height as f32);
                let (w, h) = (img.width as f32 * z, img.height as f32 * z);
                ui.scene.push_image(Rect::new(room.x + (room.w - w) * 0.5, room.y + (room.h - h) * 0.5, w, h), 10.0 * s, img.clone());
            }
            let o = &self.all[i];
            let name = ui::fit(ui, &o.name, BOLD, 13.5, r.w - 26.0 * s);
            ui::label(ui, &name, BOLD, 13.5, r.x + 14.0 * s, r.bottom() - 36.0 * s, c.on_surface, list);
            ui::label(ui, &o.size.replace(' ', " × "), REGULAR, 12.0, r.x + 14.0 * s, r.bottom() - 17.0 * s, c.on_surface_variant, list);
            self.hits.add_in(r, list, Hit::One(i));
        }
        ui::clip_page(ui, start, list);
        self.scroll.bar(ui);
    }
}

/// The panel these lists lie on, coming up from below.
fn panel(ui: &mut Ui, area: Rect, since: Instant) -> Rect {
    let s = ui.scale;
    let k = 1.0 - (1.0 - (since.elapsed().as_secs_f32() / 0.26).min(1.0)).powi(3);
    let (w, h) = ui.scene.size;
    ui.scene.push_frost(k);
    ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, leafy_core::Color::BLACK.with_alpha(0.25 * k));
    let y = area.y + 18.0 * s + (1.0 - k) * h * 0.4;
    let r = Rect::new(0.0, y, w, h - y);
    let c = ui.theme.roles.container.with_alpha(0.97 * k);
    let d = ui.theme.r(28.0) * s;
    ui::pane(ui.scene, ui.theme, r, Corners { tl: d, tr: d, br: 0.0, bl: 0.0 }, c);
    Rect::new(area.x, y + 6.0 * s, area.w, (area.bottom() - y - 6.0 * s).max(0.0))
}

impl Sheet {
    pub fn paint(&mut self, ui: &mut Ui, area: Rect, icons: &mut IconCache, look: &str) {
        match self {
            Sheet::Ask(a) => a.paint(ui, area),
            Sheet::Icons(i) => i.paint(ui, area, icons, look),
            Sheet::Offers(o) => o.paint(ui, area),
        }
    }

    pub fn moving(&self) -> bool {
        match self {
            Sheet::Ask(a) => a.moving(),
            Sheet::Icons(i) => i.since.elapsed().as_millis() < 280,
            Sheet::Offers(o) => o.since.elapsed().as_millis() < 280,
        }
    }

    pub fn busy(&self) -> bool {
        match self {
            Sheet::Ask(_) => false,
            Sheet::Icons(i) => i.read.busy(),
            Sheet::Offers(o) => o.read.busy() || o.load.busy() || o.seen.iter().any(|i| !o.pictures.contains_key(i)),
        }
    }

    pub fn poll(&mut self) -> bool {
        match self {
            Sheet::Ask(_) => false,
            Sheet::Icons(i) => i.read.take().map(|a| i.all = a).is_some(),
            Sheet::Offers(o) => {
                let mut new = o.read.take().map(|a| o.all = a).is_some();
                if let Some((i, p)) = o.load.take() {
                    o.pictures.insert(i, p.map(Arc::new));
                    new = true;
                }
                if !o.load.busy() {
                    if let Some(i) = o.seen.iter().copied().find(|i| !o.pictures.contains_key(i)) {
                        let id = o.all[i].id.clone();
                        o.load.start(move || (i, sys::picture("offerPicture", &id)));
                    }
                }
                new
            }
        }
    }

    /// `Some` when it is over.
    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> Option<Do> {
        cx.redraw();
        let (scroll, hits, pressed) = match self {
            Sheet::Ask(a) => {
                return match a.event(cx, ev) {
                    Answer::Wait => None,
                    Answer::Close => Some(Do::Nothing),
                    Answer::This(d) => Some(d),
                }
            }
            Sheet::Icons(i) => (&mut i.scroll, &i.hits, &mut i.pressed),
            Sheet::Offers(o) => (&mut o.scroll, &o.hits, &mut o.pressed),
        };
        if scroll.event(cx, ev) {
            return None;
        }
        let hit = match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                *pressed = hits.at(*x, *y);
                return None;
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = pressed.take();
                if scroll.dragged() {
                    return None;
                }
                hits.at(*x, *y).filter(|h| was.as_ref() == Some(h))?
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => Hit::Close,
            _ => return None,
        };
        Some(match (hit, self) {
            (Hit::Close, _) | (_, Sheet::Ask(_)) => Do::Nothing,
            (Hit::One(i), Sheet::Icons(s)) => Do::Icon(s.app.clone(), Some(s.all[i].clone())),
            (Hit::One(i), Sheet::Offers(o)) => Do::Widget(o.all[i].id.clone()),
            (Hit::Clear, Sheet::Icons(s)) => Do::Icon(s.app.clone(), None),
            (Hit::All, Sheet::Icons(s)) => Do::Pack(s.pack.clone()),
            _ => Do::Nothing,
        })
    }
}
