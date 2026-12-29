//! LeafyUI's home screen and all-apps sheet as Android's launcher. The grid,
//! folders, widgets, dock and drawer are the desktop shell's own; here are
//! only the pages, the gestures between them and what Android has to do.

use crate::app::{sym, App, Cx, Ev, Finger, Tip, Ui};
use crate::homesheets::{self, Do, Icons, Offers, Sheet};
use crate::styles::{Board, Hit as On, Style};
use crate::sys;
use crate::walls::{Tap, Walls};
use leafy_core::config::{Config, DrawerStyle, GridLook};
use leafy_core::i18n::t;
use leafy_core::layout::Rect;
use leafy_core::spring::{Spring, SpringState};
use leafy_shell::apps::{AppEntry, AppIndex};
use leafy_shell::drawer::{self, Drawer, DrawerEvent, MenuItem};
use leafy_shell::home::{Event, Home, Item, MenuAction};
use leafy_shell::homewidgets::{self, Hit};
use leafy_shell::iconcache::IconCache;
use leafy_shell::shell::ICONS;
use leafy_shell::taskbar;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const SLOP: f32 = 10.0;
const DOCK_MAX: usize = 5;

#[derive(Clone, Copy, PartialEq)]
enum DockLook {
    /// As wide as the grid, the apps in its columns.
    Grid,
    /// The same without a background.
    Clear,
    /// The desktop's: as wide as its apps.
    Pill,
    Off,
}
const PAGE: Spring = Spring::new(380.0, 0.9);
const SHEET: Spring = Spring::new(420.0, 0.92);

fn file(name: &str) -> PathBuf {
    leafy_core::paths::config_dir().join(name)
}

fn read(name: &str) -> String {
    std::fs::read_to_string(file(name)).unwrap_or_default()
}

fn save(name: &str, text: &str) {
    let _ = std::fs::create_dir_all(leafy_core::paths::config_dir());
    let _ = leafy_core::fsio::save(&file(name), text.as_bytes());
}

/// What a finger on the home screen turned out to be.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Undecided,
    /// Between pages.
    Pages,
    /// The all-apps sheet comes up with it.
    Sheet,
    /// The same, from the right and back.
    Side,
    Back,
    /// The board of another style.
    Board,
    Letters,
    Used,
}

struct Touch {
    id: i32,
    start: (f32, f32),
    last: (f32, f32),
    at: Instant,
    speed: (f32, f32),
    way: Way,
    from: f32,
    drawer: bool,
}

/// What gets a name.
enum Named {
    App(String),
    /// A new category, for this app first.
    Into(String),
    Category(usize),
}

struct Naming {
    what: Named,
    draft: String,
    panel: Rect,
    done: Rect,
}

/// What Android tells about the music.
#[derive(Default, PartialEq)]
struct Music {
    title: String,
    artist: String,
    playing: bool,
    progress: f32,
}

pub struct Launcher {
    /// Icons as they were painted last, and those of the page that Android was told of.
    icons_at: Vec<(String, Rect)>,
    spots: String,
    config: Config,
    stamp: Option<SystemTime>,
    apps: AppIndex,
    icons: IconCache,
    /// `id`, Android's name, category and whether it came with the phone.
    listed: Vec<(String, String, String, bool)>,
    /// The icons' look the entries were made for.
    drawn: String,
    pages: Vec<Home>,
    page: usize,
    at: SpringState,
    dock: Vec<String>,
    dock_look: DockLook,
    dock_layout: Option<taskbar::TaskbarLayout>,
    dock_press: Option<(usize, Instant)>,
    drawer: Drawer,
    sheet: SpringState,
    open: bool,
    query: String,
    order: Vec<usize>,
    touch: Option<Touch>,
    edge: Option<Instant>,
    naming: Option<Naming>,
    /// Hidden apps and names of the user's own.
    hidden: Vec<String>,
    /// The drawer shows the apps behind the lock, and only them.
    secret: bool,
    /// A second finger beside the first: which, and how far apart they were.
    second: Option<(i32, (f32, f32), f32)>,
    names: Vec<(String, String)>,
    /// Pictures of the user's own, an icon pack for the rest, categories.
    faces: Vec<(String, String)>,
    pack: Option<String>,
    kinds: Vec<(String, usize)>,
    over: Option<Sheet>,
    /// Asked for a photo for this app.
    photo_for: String,
    /// The look the icons are made in.
    look: String,
    /// The button by an open category's name.
    tune: Rect,
    /// Where the widgets of Android apps were put last.
    placed: String,
    system: (f32, f32),
    /// The finger is on the spinner in this place, since then.
    spin: Option<(f32, f32, Instant)>,
    clicked: f32,
    battery: Option<(f32, bool)>,
    music: Music,
    cover: Option<std::sync::Arc<leafy_render::png::Image>>,
    toys: leafy_shell::toys::Toys,
    press: leafy_shell::mediapop::Press,
    board: Board,
    walls: Option<Walls>,
    /// An icon was held: it gets its menu.
    ask: Option<String>,
    blur: i32,
    slow: Instant,
    /// The lock screen's clock for the widget: what is asked for, and what came.
    face_of: String,
    face_new: std::sync::Arc<std::sync::Mutex<Option<Option<leafy_render::png::Image>>>>,
    face_busy: bool,
    clock_seen: bool,
    tapped: Option<Instant>,
    minute: u32,
    area: Rect,
    scale: f32,
}

/// "org.app/.Main" is of org.app.
fn package(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

impl Launcher {
    pub fn new() -> Launcher {
        let _ = leafy_shell::iconcache::DROID.set(sys::app_icon);
        let fresh = !file("home").exists();
        if fresh {
            save("home", "widget:clock 0 0\n");
        }
        let mut l = Launcher {
            icons_at: Vec::new(),
            spots: String::new(),
            config: Config::default(),
            stamp: None,
            apps: AppIndex::new(Vec::new()),
            icons: IconCache::new("hicolor"),
            listed: Vec::new(),
            drawn: String::new(),
            pages: Vec::new(),
            page: 0,
            at: SpringState::at(0.0),
            dock: read("dock").lines().map(str::to_string).collect(),
            dock_look: DockLook::Grid,
            dock_layout: None,
            dock_press: None,
            drawer: Drawer::default(),
            sheet: SpringState::at(0.0),
            open: false,
            query: String::new(),
            order: Vec::new(),
            touch: None,
            edge: None,
            naming: None,
            hidden: Vec::new(),
            secret: false,
            second: None,
            names: Vec::new(),
            faces: Vec::new(),
            pack: None,
            kinds: Vec::new(),
            over: None,
            photo_for: String::new(),
            look: String::new(),
            tune: Rect::default(),
            placed: String::new(),
            system: (0.0, 0.0),
            spin: None,
            clicked: 0.0,
            battery: None,
            music: Music::default(),
            cover: None,
            toys: Default::default(),
            press: Default::default(),
            board: Board::default(),
            walls: None,
            ask: None,
            blur: 0,
            slow: Instant::now() - Duration::from_secs(60),
            face_of: String::new(),
            face_new: Default::default(),
            face_busy: false,
            clock_seen: false,
            tapped: None,
            minute: 99,
            area: Rect::default(),
            scale: 1.0,
        };
        let mut own = leafy_shell::apps::OwnCategories::default();
        for line in read("apps").lines() {
            match line.split_once(' ') {
                Some(("face", rest)) => l.faces.extend(rest.split_once(' ').map(|(id, f)| (id.to_string(), f.to_string()))),
                Some(("pack", p)) => l.pack = Some(p.into()),
                Some(("in", rest)) => l.kinds.extend(rest.split_once(' ').and_then(|(id, n)| Some((id.to_string(), n.parse().ok()?)))),
                Some(("category", n)) => own.names.push(n.into()),
                Some(("called", rest)) => own.renamed.extend(rest.split_once(' ').and_then(|(i, n)| Some((i.parse().ok()?, n.to_string())))),
                Some(("first", rest)) => own.order = rest.split(' ').filter_map(|n| n.parse().ok()).collect(),
                // (Up to 0.1 the home screen kept these itself.)
                Some(("hide", id)) => l.hidden.push(package(id).into()),
                Some(("name", rest)) => l.names.extend(rest.split_once(' ').map(|(id, n)| (id.to_string(), n.to_string()))),
                _ => {}
            }
        }
        let old = !l.hidden.is_empty();
        for h in sys::settings().iter().filter(|s| s.0 == "home.hidden").flat_map(|s| s.1.split([' ', ','])).filter(|h| !h.is_empty()) {
            if !l.hidden.iter().any(|o| o == h) {
                l.hidden.push(h.into());
            }
        }
        if old {
            sys::call_text("put", &format!("home.hidden\t{}", l.hidden.join(",")));
        }
        *leafy_shell::apps::OWN.write().unwrap_or_else(|e| e.into_inner()) = own;
        l.list();
        if !file("dock").exists() {
            l.dock = sys::ask("usual", "").unwrap_or_default().lines().map(str::to_string).filter(|id| l.listed.iter().any(|a| a.0 == *id)).take(4).collect();
            l.save_dock();
        }
        let mut n = 0;
        while n == 0 || (n < 12 && file(&format!("home-{n}")).exists()) {
            l.pages.push(Home::on(n, false));
            n += 1;
        }
        // Widgets that went away with their page or by the badge.
        let mut live = Vec::new();
        for i in 0..12 {
            let name = if i == 0 { "home".to_string() } else { format!("home-{i}") };
            live.extend(leafy_shell::home::parse(&read(&name)).into_iter().filter_map(|i| i.id.strip_prefix("droid:").map(str::to_string)));
        }
        sys::call_text("keepWidgets", &live.join(" "));
        l
    }

    fn save_dock(&self) {
        save("dock", &self.dock.iter().map(|d| format!("{d}\n")).collect::<String>());
    }

    fn save_tiles(&self) {
        save("tiles", &self.board.tiles.iter().map(|(id, n)| format!("{id} {n}\n")).collect::<String>());
    }

    fn hides(&self, id: &str) -> bool {
        self.hidden.iter().any(|h| h == package(id))
    }

    /// The style as the settings have it now.
    fn restyle(&mut self) {
        let set = sys::settings();
        self.dock_look = match set.iter().find(|s| s.0 == "home.dock_style").map_or("", |s| &s.1) {
            "clear" => DockLook::Clear,
            "pill" => DockLook::Pill,
            "off" => DockLook::Off,
            _ => DockLook::Grid,
        };
        let style = Style::parse(set.iter().find(|s| s.0 == "home.style").map_or("", |s| &s.1));
        if style != self.board.style {
            self.board.reset();
            self.board.style = style;
        }
        if style == Style::Tiles && self.board.tiles.is_empty() {
            self.board.tiles = read("tiles").lines().filter_map(|l| l.rsplit_once(' ')).map(|(id, n)| (id.to_string(), n.parse().unwrap_or(0))).collect();
            if !file("tiles").exists() && !self.listed.is_empty() {
                self.dress_later();
            }
        }
    }

    /// New tiles need the entries, and those come with the next picture.
    fn dress_later(&mut self) {
        self.board.edit = None;
        self.drawn.clear();
    }

    /// A finger on a board that is not the grid.
    fn board_down(&mut self, x: f32, y: f32) {
        self.board.down(x, y);
        if self.board.finger.is_some() {
            crate::feel::hold();
            if let Some(t) = self.touch.as_mut() {
                t.way = Way::Letters;
            }
        }
    }

    fn board_tap(&mut self, hit: Option<On>) {
        let editing = self.board.edit.take();
        match hit {
            Some(On::App(id)) if editing.is_none() => self.launch(&id, None),
            Some(On::Size(i)) => {
                if let Some(t) = self.board.tiles.get_mut(i) {
                    t.1 = (t.1 + 1) % 3;
                }
                self.board.edit = Some(i);
                self.save_tiles();
            }
            Some(On::Remove(i)) if i < self.board.tiles.len() => {
                self.board.tiles.remove(i);
                self.save_tiles();
            }
            _ => {}
        }
    }

    fn board_held(&mut self) {
        let locked = self.config.theme.home_locked;
        match self.board.held() {
            Some(Some(On::App(id))) if self.board.style == Style::Tiles => {
                if !locked {
                    self.board.edit = self.board.tiles.iter().position(|t| t.0 == id);
                }
            }
            Some(Some(On::App(id))) => self.ask = Some(id),
            Some(None) => self.on_home(Event::Menu(MenuAction::Wallpaper)),
            _ => return,
        }
        crate::feel::hold();
        if let Some(t) = self.touch.as_mut() {
            t.way = Way::Used;
        }
    }

    fn save_apps(&self) {
        let mut s = String::new();
        s.extend(self.names.iter().map(|(id, n)| format!("name {id} {n}\n")));
        s.extend(self.faces.iter().map(|(id, f)| format!("face {id} {f}\n")));
        s.extend(self.pack.iter().map(|p| format!("pack {p}\n")));
        s.extend(self.kinds.iter().map(|(id, k)| format!("in {id} {k}\n")));
        let own = leafy_shell::apps::OWN.read().unwrap_or_else(|e| e.into_inner());
        s.extend(own.names.iter().map(|n| format!("category {n}\n")));
        s.extend(own.renamed.iter().map(|(i, n)| format!("called {i} {n}\n")));
        if !own.order.is_empty() {
            s += &format!("first {}\n", own.order.iter().map(usize::to_string).collect::<Vec<_>>().join(" "));
        }
        save("apps", &s);
    }

    /// Ask Android which apps there are.
    fn list(&mut self) {
        let all = sys::ask("apps", "").unwrap_or_default();
        self.listed = all
            .lines()
            .filter_map(|l| {
                let mut c = l.split('\t');
                Some((c.next()?.to_string(), c.next()?.to_string(), c.next().unwrap_or("").to_string(), c.next().is_some()))
            })
            .collect();
        self.drawn.clear();
        if self.listed.is_empty() {
            return;
        }
        // Only what is there now is shown, but the file keeps the rest: while
        // the phone starts or an app is updated the list is short for a moment.
        self.dock = read("dock").lines().filter(|id| self.listed.iter().any(|a| a.0 == *id)).map(str::to_string).collect();
    }

    /// The entries as the shell wants them, dressed for this look.
    fn dress(&mut self, theme: &leafy_core::theme::Theme) {
        let set = sys::settings();
        let get = |k: &str, d: &str| set.iter().find(|s| s.0 == k).map_or(d.to_string(), |s| s.1.clone());
        let hex = |c: leafy_core::Color| format!("{:02x}{:02x}{:02x}", c.r, c.g, c.b);
        let size = (60.0 * self.scale * self.config.theme.home_icon.max(self.config.theme.drawer_icon)).round().clamp(48.0, 320.0);
        let look = format!("{};{};{};{};{size}", get("home.icons", "tinted") + ":" + &get("home.sign", "1"), get("home.shape", "circle"), format!("{:02x}{}", (get("home.plate_seen", "1").parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8, hex(leafy_shell::shell::plate_color(theme))), hex(leafy_shell::shell::icon_color(theme)));
        let all = get("home.show_hidden", "false") == "true";
        let behind = get("home.secret", "");
        let behind = |id: &str| behind.split([' ', ',']).any(|p| !p.is_empty() && id.strip_prefix(p).is_some_and(|r| r.starts_with('/')));
        let hidden = get("home.hidden", "");
        let drawn = format!("{look}{all}{}{}{hidden}", self.secret, get("home.secret", ""));
        if drawn == self.drawn {
            return;
        }
        self.drawn = drawn;
        self.hidden = hidden.split([' ', ',']).filter(|h| !h.is_empty()).map(str::to_string).collect();
        self.look = look.clone();
        let entries = self
            .listed
            .iter()
            // Behind the lock: as if it were not there.
            .filter(|a| self.secret || !behind(&a.0))
            .map(|(id, name, kind, _)| AppEntry {
                id: id.clone(),
                name: self.names.iter().find(|n| n.0 == *id).map_or(name.clone(), |n| n.1.clone()),
                exec: String::new(),
                icon: match (self.faces.iter().find(|f| f.0 == *id), &self.pack) {
                    (Some(f), _) => format!("droid:{look};{}", f.1),
                    (None, Some(p)) => format!("droid:{look};all:{p}/{id}"),
                    _ => format!("droid:{look};{id}"),
                },
                terminal: false,
                categories: vec![self.kinds.iter().find(|k| k.0 == *id).map_or_else(|| category(id, kind).to_string(), |k| format!("own:{}", k.1))],
                hidden: if self.secret { !behind(id) } else { !all && self.hides(id) },
            })
            .collect();
        self.apps.set_entries(entries);
        self.search();
    }

    fn search(&mut self) {
        if self.query.trim().is_empty() {
            self.order = self.apps.shown().map(|e| e.0).collect();
        } else {
            let mut out = Vec::new();
            self.apps.search(&self.query, 60, &mut out);
            self.order = out;
        }
    }

    fn page(&mut self) -> &mut Home {
        let n = self.page.min(self.pages.len() - 1);
        &mut self.pages[n]
    }

    fn editing(&self) -> bool {
        self.pages.iter().any(|p| p.editing)
    }

    fn go(&mut self, page: usize) {
        if page != self.page {
            crate::feel::step();
        }
        let editing = self.editing();
        self.page = page.min(self.pages.len() - 1);
        self.at.set_target(self.page as f32);
        for (i, p) in self.pages.iter_mut().enumerate() {
            // One page is edited, so all are.
            p.editing = editing;
            if i != self.page {
                p.leave();
            }
        }
    }

    /// One empty page to put things on while editing, none left behind.
    fn trim(&mut self) {
        let editing = self.editing();
        let used = self.pages.iter().rposition(|p| !p.items.is_empty()).map_or(1, |i| i + 1);
        let want = if editing { (used + 1).min(12) } else { used.max(1) };
        while self.pages.len() < want {
            self.pages.push(Home::on(self.pages.len(), editing));
        }
        while self.pages.len() > want && self.pages.last().is_some_and(|p| p.is_loaded() && p.drag.is_none()) {
            let p = self.pages.pop().unwrap();
            let _ = std::fs::remove_file(p.path());
        }
        if self.page >= self.pages.len() {
            self.go(self.pages.len() - 1);
        }
    }

    fn show(&mut self, on: bool) {
        if on != self.open {
            crate::feel::step();
        }
        if on && !self.open {
            self.query.clear();
            self.search();
            self.drawer.reset();
        }
        if !on {
            sys::call_bool("setKeyboard", false);
        }
        if !on && std::mem::take(&mut self.secret) {
            self.drawn.clear();
        }
        self.open = on;
        self.sheet.set_target(if on { 1.0 } else { 0.0 });
    }

    /// Back to how Home should look: first the sheet, then the first page.
    fn home(&mut self) {
        self.naming = None;
        self.walls = None;
        self.over = None;
        self.drawer.menu = None;
        if self.open {
            return self.show(false);
        }
        self.board.home();
        let quiet = !self.editing();
        for p in &mut self.pages {
            p.editing = false;
            p.leave();
        }
        if quiet {
            self.go(0);
        }
    }

    /// Windows on their way home land in these icons.
    fn tell_spots(&mut self) {
        let now = ICONS.with(|i| i.borrow().iter().map(|(id, r)| format!("{id}\t{}\t{}\t{}\t{}\n", r.x as i32, r.y as i32, r.w as i32, r.h as i32)).collect::<String>());
        if now != self.spots && self.dock_press.is_none() && self.touch.is_none() {
            sys::call_text("spots", &now);
            self.spots = now;
        }
    }

    fn launch(&mut self, id: &str, at: Option<Rect>) {
        crate::feel::tap();
        let (x, y) = self.touch.as_ref().map_or((self.area.x + self.area.w * 0.5, self.area.y + self.area.h * 0.5), |t| t.last);
        let d = 60.0 * self.scale;
        // The icon under the finger, or the nearest one of that app.
        let near = |r: &Rect| (r.x + r.w * 0.5 - x).hypot(r.y + r.h * 0.5 - y);
        let own = self.icons_at.iter().filter(|(i, r)| i == id && near(r) < 200.0 * self.scale).map(|(_, r)| *r).min_by(|a, b| near(a).total_cmp(&near(b)));
        let r = at.or(own).unwrap_or(Rect::new(x - d * 0.5, y - d * 0.5, d, d));
        sys::call_text("launch", &format!("{id}\t{}\t{}\t{}\t{}", r.x as i32, r.y as i32, r.w as i32, r.h as i32));
        leafy_shell::apps::note_use(id);
    }

    fn on_home(&mut self, e: Event) {
        match e {
            Event::None => {}
            Event::Tap => {
                if self.tapped.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(320)) {
                    self.tapped = None;
                    sys::call("sleep");
                }
            }
            Event::Launch(id) => self.launch(&id, None),
            Event::Menu(MenuAction::Wallpaper) => {
                self.walls = Walls::open();
                if self.walls.is_none() {
                    sys::call("wallpaper");
                }
            }
            Event::Menu(MenuAction::HomeSettings) => sys::call("homeSettings"),
            Event::Menu(_) => {}
            Event::Typing(on) => sys::call_bool("setKeyboard", on),
            Event::Grid(cols, rows) => {
                let Some(l) = self.page().layout else { return };
                if cols != 0 {
                    sys::call_text("put", &format!("home.cols\t{}", (l.cols as i32 + cols).clamp(3, 8)));
                }
                if rows != 0 {
                    sys::call_text("put", &format!("home.rows\t{}", (l.rows as i32 + rows).clamp(3, 10)));
                }
            }
            Event::Widget(hit) => match hit {
                Hit::Prev | Hit::Play | Hit::Next => {
                    let i = [Hit::Prev, Hit::Play, Hit::Next].iter().position(|h| *h == hit).unwrap_or(1);
                    self.press.hit(i);
                    sys::call_text("media", ["prev", "play", "next"][i]);
                }
                Hit::Search => {
                    self.show(true);
                    sys::call_bool("setKeyboard", true);
                }
                Hit::Toy(toy, of) => self.toys.tap(toy, of),
                _ => {}
            },
        }
    }

    fn on_drawer(&mut self, e: DrawerEvent) {
        let id = |l: &Launcher, app: usize| l.apps.entries.get(app).map(|e| e.id.clone()).unwrap_or_default();
        match e {
            DrawerEvent::None => {}
            DrawerEvent::Typing => sys::call_bool("setKeyboard", true),
            DrawerEvent::Close => self.show(false),
            DrawerEvent::Launch(app) | DrawerEvent::Item(MenuItem::Open, app) => {
                let id = id(self, app);
                self.launch(&id, None);
                sys::call_bool("setKeyboard", false);
            }
            DrawerEvent::Item(item, app) => {
                let id = id(self, app);
                match item {
                    MenuItem::AddHome => {
                        self.show(false);
                        self.add(&id);
                    }
                    MenuItem::Dock => {
                        if self.dock.contains(&id) {
                            self.dock.retain(|d| *d != id);
                        } else if self.dock.len() < DOCK_MAX {
                            self.dock.push(id);
                        }
                        self.save_dock();
                    }
                    MenuItem::Rename => {
                        let draft = self.apps.entries.get(app).map(|e| e.name.clone()).unwrap_or_default();
                        self.naming = Some(Naming { what: Named::App(id), draft, panel: Rect::default(), done: Rect::default() });
                        sys::call_bool("setKeyboard", true);
                    }
                    MenuItem::Hide | MenuItem::Unhide => {
                        if item == MenuItem::Hide {
                            self.hidden.push(package(&id).into());
                        } else {
                            self.hidden.retain(|h| h != package(&id));
                        }
                        sys::call_text("put", &format!("home.hidden\t{}", self.hidden.join(",")));
                    }
                    MenuItem::Info => sys::call_text("info", &id),
                    MenuItem::Icon => {
                        let name = self.apps.entries.get(app).map(|e| e.name.clone()).unwrap_or_default();
                        let changed = self.faces.iter().any(|f| f.0 == id);
                        self.over = Some(homesheets::faces(&id, &name, changed, self.pack.is_some()));
                    }
                    MenuItem::Category => {
                        let e = self.apps.entries.get(app);
                        let now = e.map_or(9, |e| leafy_shell::apps::category_of(&e.categories));
                        let name = e.map(|e| e.name.clone()).unwrap_or_default();
                        self.over = Some(homesheets::categories(&id, &name, now));
                    }
                    MenuItem::Uninstall => sys::call_text("uninstall", &id),
                    _ => {}
                }
            }
        }
    }

    /// On this page, else on the first one with room.
    fn add(&mut self, id: &str) {
        if self.board.style == Style::Tiles {
            self.board.tiles.push((id.into(), 0));
            return self.save_tiles();
        }
        let n = self.pages.len();
        for i in (0..n).map(|k| (self.page + k) % n) {
            if self.pages[i].layout.is_some() && self.pages[i].add(id) {
                self.pages[i].save();
                return self.go(i);
            }
        }
    }

    fn end_naming(&mut self, keep: bool) {
        let Some(n) = self.naming.take() else { return };
        sys::call_bool("setKeyboard", false);
        if keep {
            let name = n.draft.split_whitespace().collect::<Vec<_>>().join(" ");
            match n.what {
                Named::App(id) => {
                    self.names.retain(|x| x.0 != id);
                    let own = self.listed.iter().any(|a| a.0 == id && a.1 == name);
                    if !name.is_empty() && !own {
                        self.names.push((id, name));
                    }
                }
                _ if name.is_empty() => {}
                Named::Into(id) => {
                    let i = {
                        let mut own = leafy_shell::apps::OWN.write().unwrap_or_else(|e| e.into_inner());
                        own.names.push(name);
                        leafy_shell::apps::AppCategory::ALL.len() + own.names.len() - 1
                    };
                    self.kinds.retain(|k| k.0 != id);
                    self.kinds.push((id, i));
                }
                Named::Category(i) => {
                    let mut own = leafy_shell::apps::OWN.write().unwrap_or_else(|e| e.into_inner());
                    own.renamed.retain(|r| r.0 != i);
                    match own.names.get_mut(i.wrapping_sub(leafy_shell::apps::AppCategory::ALL.len())) {
                        Some(n) => *n = name,
                        None => own.renamed.push((i, name)),
                    }
                }
            }
            self.save_apps();
            self.drawn.clear();
        }
    }

    fn key(&mut self, key: &crate::app::Key) {
        let c = key.text.chars().next();
        if let Some(n) = self.naming.as_mut() {
            match key.sym {
                sym::ESCAPE => self.end_naming(false),
                sym::RETURN => self.end_naming(true),
                sym::BACKSPACE => drop(n.draft.pop()),
                _ => n.draft.extend(c.filter(|c| !c.is_control() && n.draft.chars().count() < 40)),
            }
            return;
        }
        if self.open {
            match key.sym {
                sym::ESCAPE if self.drawer.menu.is_some() => self.drawer.menu = None,
                sym::ESCAPE if !self.query.is_empty() => {
                    self.query.clear();
                    self.search();
                    sys::call_bool("setKeyboard", false);
                }
                sym::ESCAPE if self.drawer.category.is_some() => self.drawer.set_category(None, Instant::now()),
                sym::ESCAPE => self.show(false),
                sym::RETURN => {
                    if let Some(id) = self.order.first().filter(|_| !self.query.is_empty()).and_then(|i| self.apps.entries.get(*i)).map(|e| e.id.clone()) {
                        self.launch(&id, None);
                        sys::call_bool("setKeyboard", false);
                    }
                }
                sym::BACKSPACE => {
                    self.query.pop();
                    self.search();
                }
                _ => {
                    self.query.extend(c.filter(|c| !c.is_control()));
                    self.drawer.scroll = 0.0;
                    self.search();
                }
            }
            return;
        }
        if self.page().key(key.sym, c) {
            if self.page().naming.is_none() {
                sys::call_bool("setKeyboard", false);
            }
        } else if key.sym == sym::ESCAPE {
            for p in &mut self.pages {
                p.editing = false;
                p.leave();
            }
        }
    }

    fn down(&mut self, f: &Finger) {
        let now = Instant::now();
        let (x, y) = (f.x, f.y);
        self.touch = Some(Touch { id: f.id, start: (x, y), last: (x, y), at: now, speed: (0.0, 0.0), way: Way::Undecided, from: self.at.position, drawer: self.open });
        if let Some(n) = &self.naming {
            let (panel, done) = (n.panel, n.done);
            if done.contains(x, y) || !panel.contains(x, y) {
                self.end_naming(done.contains(x, y));
            }
            self.touch.as_mut().unwrap().way = Way::Used;
            return;
        }
        if let Some(w) = &self.walls {
            match w.tap(x, y) {
                Tap::Set(name) => {
                    sys::call_text("setWall", &name);
                    self.walls = None;
                }
                Tap::More => {
                    self.walls = None;
                    sys::call("wallpaper");
                }
                Tap::Close => self.walls = None,
                Tap::None => {}
            }
            self.touch.as_mut().unwrap().way = Way::Used;
            return;
        }
        if self.open && self.drawer.menu.is_none() && self.tune.contains(x, y) {
            if let Some(i) = self.drawer.category {
                self.over = Some(homesheets::category(i, i >= leafy_shell::apps::AppCategory::ALL.len()));
            }
            self.touch.as_mut().unwrap().way = Way::Used;
            return;
        }
        if self.open || self.drawer.menu.is_some() {
            let e = self.drawer.press(x, y, now);
            if !self.open {
                self.touch.as_mut().unwrap().way = Way::Used;
            }
            if e != DrawerEvent::None {
                self.touch.as_mut().unwrap().way = Way::Used;
            }
            return self.on_drawer(e);
        }
        if self.board.style.own() {
            return self.board_down(x, y);
        }
        let scale = self.scale;
        let busy = self.page().is_active();
        if !busy {
            if let Some(taskbar::Hit::Item(k)) = self.dock_layout.as_ref().filter(|_| !self.editing()).map(|l| taskbar::hit(l, x, y)) {
                self.dock_press = Some((k, now));
                return;
            }
        }
        if !busy && !self.editing() {
            let h = self.page();
            let on = h.layout.and_then(|l| h.items.iter().filter(|i| i.id == "widget:spinner").map(|i| Home::item_rect(&l, i)).find(|r| r.contains(x, y)));
            if let Some(r) = on {
                let c = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                self.toys.grab(x - c.0, y - c.1);
                self.spin = Some((c.0, c.1, now));
            }
        }
        self.page().press(x, y, now, scale);
        if std::mem::take(&mut self.page().wants_droid) {
            self.over = Some(Sheet::Offers(Offers::new()));
        }
    }

    /// What a sheet decided.
    fn decide(&mut self, d: Do) {
        self.over = None;
        let ask = |l: &mut Launcher, what, draft| {
            l.naming = Some(Naming { what, draft, panel: Rect::default(), done: Rect::default() });
            sys::call_bool("setKeyboard", true);
        };
        let ten = leafy_shell::apps::AppCategory::ALL.len();
        match d {
            Do::Nothing => return,
            Do::Icon(id, face) => {
                self.faces.retain(|f| f.0 != id);
                self.faces.extend(face.map(|f| (id, f)));
            }
            Do::Photo(id) => {
                self.photo_for = id;
                return sys::call("askPhoto");
            }
            Do::Pack(p) => self.pack = p.map(|p| p.to_string()),
            Do::Signs(id) => return self.over = Some(Sheet::Icons(Icons::signs(&id))),
            Do::From(id, p) => return self.over = Some(Sheet::Icons(Icons::pack(&id, &p))),
            Do::Category(id, i) => {
                self.kinds.retain(|k| k.0 != id);
                self.kinds.push((id, i));
            }
            Do::NewCategory(id) => return ask(self, Named::Into(id), String::new()),
            Do::CategoryName(i) => return ask(self, Named::Category(i), leafy_shell::apps::category_name(i)),
            Do::CategoryFirst(i) => {
                let mut own = leafy_shell::apps::OWN.write().unwrap_or_else(|e| e.into_inner());
                own.order.retain(|o| *o != i);
                own.order.insert(0, i);
            }
            Do::CategoryGone(i) => {
                let mut own = leafy_shell::apps::OWN.write().unwrap_or_else(|e| e.into_inner());
                if i >= ten && i - ten < own.names.len() {
                    own.names.remove(i - ten);
                }
                own.order.retain(|o| *o != i);
                own.order.iter_mut().filter(|o| **o > i).for_each(|o| *o -= 1);
                self.kinds.retain(|k| k.1 != i);
                self.kinds.iter_mut().filter(|k| k.1 > i).for_each(|k| k.1 -= 1);
                drop(own);
                self.drawer.set_category(None, Instant::now());
            }
            Do::Widget(id) => return sys::call_text("offer", &id),
        }
        self.save_apps();
        self.drawn.clear();
    }

    /// Android tells where its widgets go: only when that has changed.
    fn place(&mut self, on: Vec<(&'static str, Rect, f32)>) {
        let touch = !self.editing() && !self.open && self.over.is_none() && self.walls.is_none() && self.drawer.menu.is_none() && self.pages.iter().all(|p| p.menu.is_none() && p.picker.is_none() && !p.folder_open);
        let text: String = on.iter().map(|(id, r, a)| format!("{} {:.1} {:.1} {:.0} {:.0} {a:.2} {}\n", id.trim_start_matches("droid:"), r.x, r.y, r.w, r.h, touch as u8)).collect();
        if text != self.placed {
            sys::call_text("widgets", &text);
            self.placed = text;
        }
    }

    fn moved(&mut self, f: &Finger) {
        let now = Instant::now();
        let scale = self.scale;
        let (x, y) = (f.x, f.y);
        let Some(t) = self.touch.as_mut().filter(|t| t.id == f.id) else { return };
        let before = t.last.1;
        let dt = now.saturating_duration_since(t.at).as_secs_f32();
        if dt > 0.002 {
            let v = ((x - t.last.0) / dt, (y - t.last.1) / dt);
            t.speed = (t.speed.0 * 0.4 + v.0 * 0.6, t.speed.1 * 0.4 + v.1 * 0.6);
            (t.last, t.at) = ((x, y), now);
        }
        let step = y - before;
        let (dx, dy, way, from, in_drawer) = (x - t.start.0, y - t.start.1, t.way, t.from, t.drawer);
        if let Some((cx, cy, _)) = self.spin {
            if way == Way::Used || dx.hypot(dy) > SLOP * scale {
                self.toys.drag(x - cx, y - cy, dt);
                self.page().press = None;
                if let Some(t) = self.touch.as_mut() {
                    t.way = Way::Used;
                }
                return;
            }
        }
        if way == Way::Used {
            return;
        }
        let w = self.area.w.max(1.0);
        match way {
            Way::Side => return self.sheet.reset_to((-dx / w).clamp(0.0, 1.0)),
            Way::Back => return self.sheet.reset_to((1.0 - dx / w).clamp(0.0, 1.0)),
            _ => {}
        }
        if in_drawer {
            if self.board.style.beside() && self.open && self.drawer.menu.is_none() && dx > SLOP * scale * 1.5 && dx > dy.abs() * 1.5 {
                self.drawer.press = None;
                if let Some(t) = self.touch.as_mut() {
                    (t.way, t.start.0) = (Way::Back, x);
                }
                return;
            }
            // Held, then carried off: onto the home screen.
            let app = self.drawer.menu.as_ref().and_then(|m| self.apps.entries.get(m.app)).map(|a| a.id.clone());
            if let (Some(id), true) = (app, self.open && dx.hypot(dy) > SLOP * scale * 1.5 && !self.config.theme.home_locked) {
                self.show(false);
                if let Some(t) = self.touch.as_mut() {
                    (t.drawer, t.way) = (false, Way::Undecided);
                }
                if self.page().lift(&id, x, y) {
                    crate::feel::hold();
                }
                return;
            }
            return self.drawer.motion(x, y, now, scale);
        }
        if self.board.style.own() {
            match way {
                Way::Letters => self.board.slide(y),
                Way::Board => self.board.drag(step),
                _ if dx.hypot(dy) < SLOP * scale => {}
                _ => {
                    self.board.press = None;
                    let way = if dx < 0.0 && dx.abs() > dy.abs() {
                        self.from_side(x);
                        Way::Side
                    } else if dx.abs() > dy.abs() {
                        Way::Used
                    } else if dy > 0.0 && self.board.scroll <= 0.5 {
                        sys::call("shade");
                        Way::Used
                    } else {
                        Way::Board
                    };
                    if let Some(t) = self.touch.as_mut() {
                        t.way = way;
                    }
                }
            }
            return;
        }
        match way {
            Way::Pages => {
                let last = (self.pages.len() - 1) as f32;
                if self.board.style == Style::Pages && from >= last - 0.01 && dx < 0.0 && !self.editing() {
                    self.from_side(x);
                    if let Some(t) = self.touch.as_mut() {
                        t.way = Way::Side;
                    }
                    return;
                }
                let mut p = from - dx / w;
                if p < 0.0 {
                    p *= 0.3;
                } else if p > last {
                    p = last + (p - last) * 0.3;
                }
                self.at.reset_to(p);
                return;
            }
            Way::Sheet => {
                self.sheet.reset_to(((-dy - SLOP * scale) / (self.area.h * 0.62)).clamp(0.0, 1.0));
                return;
            }
            _ => {}
        }
        let kept = self.dock_press.is_none() && self.page().motion(x, y, scale);
        let h = self.page();
        if kept && (h.drag.is_some() || h.resize.is_some() || h.folder_open) || h.menu.is_some() || h.picker.is_some() || h.folder_open || h.drag.is_some() {
            return;
        }
        if dx.hypot(dy) < SLOP * scale {
            return;
        }
        let editing = self.editing();
        let way = if dx.abs() > dy.abs() {
            Way::Pages
        } else if editing || (dy < 0.0 && self.board.style.beside()) {
            Way::Used
        } else if dy < 0.0 {
            self.show(true);
            self.open = false;
            self.sheet.reset_to(0.0);
            Way::Sheet
        } else {
            sys::call("shade");
            Way::Used
        };
        self.dock_press = None;
        self.page().press = None;
        if let Some(t) = self.touch.as_mut() {
            t.way = way;
        }
    }

    /// The drawer comes in from the right with the finger, from here on.
    fn from_side(&mut self, x: f32) {
        self.board.edit = None;
        self.show(true);
        self.open = false;
        self.sheet.reset_to(0.0);
        if let Some(t) = self.touch.as_mut() {
            t.start.0 = x;
        }
    }

    fn up(&mut self, f: &Finger) {
        if self.touch.as_ref().is_none_or(|t| t.id != f.id) {
            return;
        }
        self.moved(f);
        let now = Instant::now();
        let scale = self.scale;
        let (way, in_drawer, speed, still) = self.touch.as_ref().map(|t| (t.way, t.drawer, t.speed, t.at.elapsed() > Duration::from_millis(80))).unwrap();
        let speed = if still { (0.0, 0.0) } else { speed };
        self.edge = None;
        if self.spin.take().is_some() {
            self.toys.let_go(self.touch.as_ref().map_or(1.0, |t| t.at.elapsed().as_secs_f32()));
        }
        match way {
            Way::Used => {
                self.drawer.press = None;
                self.dock_press = None;
            }
            Way::Side | Way::Back => {
                let v = 350.0 * scale;
                let open = speed.0 < -v || (speed.0 < v && self.sheet.position > 0.5);
                self.sheet.velocity = (-speed.0 / self.area.w.max(1.0)).clamp(-12.0, 12.0);
                self.open = open;
                self.sheet.set_target(if open { 1.0 } else { 0.0 });
                if !open {
                    sys::call_bool("setKeyboard", false);
                }
            }
            Way::Letters => self.board.finger = None,
            Way::Board => self.board.fling(speed.1),
            _ if in_drawer => {
                let e = self.drawer.release(f.x, f.y, now, scale);
                self.on_drawer(e);
            }
            Way::Pages => {
                let p = self.at.position;
                let to = if speed.0.abs() > 350.0 * scale { if speed.0 < 0.0 { p.ceil() } else { p.floor() } } else { p.round() };
                self.at.velocity = -speed.0 / self.area.w.max(1.0);
                self.go(to.max(0.0) as usize);
            }
            Way::Sheet => {
                let open = speed.1 < -500.0 * scale || (speed.1 < 500.0 * scale && self.sheet.position > 0.35);
                self.sheet.velocity = (-speed.1 / (self.area.h * 0.62)).clamp(-12.0, 12.0);
                self.open = open;
                self.sheet.set_target(if open { 1.0 } else { 0.0 });
            }
            Way::Undecided if self.board.style.own() => {
                if let Some((hit, _)) = self.board.press.take() {
                    self.board_tap(hit);
                }
            }
            Way::Undecided => {
                if let Some((k, _)) = self.dock_press.take() {
                    if let (Some(id), Some(r)) = (self.dock.get(k).cloned(), self.dock_layout.as_ref().and_then(|l| l.icons.get(k)).copied()) {
                        self.launch(&id, Some(r));
                    }
                } else if !self.to_dock(f) {
                    let e = self.page().release(f.x, f.y, scale);
                    self.on_home(e);
                }
            }
        }
        self.touch = None;
    }

    /// An app let go over the dock stays there.
    fn to_dock(&mut self, f: &Finger) -> bool {
        if self.editing() {
            return false;
        }
        let Some(idx) = self.page().drag.map(|d| d.idx) else { return false };
        let Some(bar) = self.dock_layout.as_ref().map(|l| l.bar) else { return false };
        let Some(it) = self.page().items.get(idx).cloned() else { return false };
        if f.y < bar.y || it.folder.is_some() || it.id.contains(':') || self.dock.len() >= DOCK_MAX || self.dock.contains(&it.id) {
            return false;
        }
        let k = self.dock_layout.as_ref().map_or(0, |l| l.icons.iter().filter(|r| r.x + r.w * 0.5 < f.x).count()).min(self.dock.len());
        self.dock.insert(k, it.id);
        self.save_dock();
        let h = self.page();
        h.drag = None;
        h.items.remove(idx);
        h.save();
        true
    }

    /// Held still: a dock icon lifts, the drawer's icon has its menu, and an
    /// icon carried to the edge goes over to the next page.
    fn held(&mut self) {
        let now = Instant::now();
        let scale = self.scale;
        if let (Some((k, at)), Some((x, y))) = (self.dock_press, self.touch.as_ref().map(|t| t.last)) {
            if now.saturating_duration_since(at) >= leafy_shell::home::LONG_PRESS && !self.config.theme.home_locked {
                self.dock_press = None;
                let id = self.dock[k].clone();
                if self.page().lift(&id, x, y) {
                    self.dock.remove(k);
                    self.save_dock();
                    crate::feel::hold();
                }
            }
        }
        let Some((x, _)) = self.touch.as_ref().map(|t| t.last) else { return };
        if self.page().drag.is_none() {
            return;
        }
        let side = 22.0 * scale;
        let to = if x < side { self.page.checked_sub(1) } else if x > self.area.right() - side { Some(self.page + 1).filter(|p| *p < self.pages.len()) } else { None };
        let Some(to) = to else {
            self.edge = None;
            return;
        };
        if self.edge.get_or_insert(now).elapsed() < Duration::from_millis(550) {
            return;
        }
        self.edge = Some(now);
        if let Some((it, d)) = self.page().hand_over() {
            if let Err(it) = self.pages[to].receive(it, d) {
                // Full: it stays where it was.
                let _ = self.page().receive(it, d);
            } else {
                self.go(to);
                crate::feel::hold();
            }
        }
    }

    fn wants(&self, id: &str) -> bool {
        self.pages.iter().any(|p| p.picker.is_some() || p.items.iter().any(|i| i.id == id))
    }

    fn slowly(&mut self) -> bool {
        let mut changed = false;
        if self.slow.elapsed() > Duration::from_secs(30) {
            self.slow = Instant::now();
            let b = sys::ask("battery", "").and_then(|b| b.split_once(' ').and_then(|(p, c)| Some((p.parse::<f32>().ok()? / 100.0, c == "1"))));
            changed |= b != self.battery;
            self.battery = b;
        }
        if self.wants("widget:system") {
            let now = (processor(), sys::ask("memory", "").and_then(|m| m.parse().ok()).unwrap_or(0.0));
            changed |= (now.0 - self.system.0).abs() + (now.1 - self.system.1).abs() > 0.02;
            self.system = now;
        }
        if self.wants("widget:media") {
            let said = sys::ask("playing", "").unwrap_or_default();
            let mut l = said.lines();
            let mut next = || l.next().unwrap_or("").to_string();
            let m = Music { title: next(), artist: next(), playing: next() == "1", progress: next().parse().unwrap_or(0.0) };
            if m.title != self.music.title || m.artist != self.music.artist || (self.cover.is_none() && !m.title.is_empty()) {
                self.cover = sys::cover().map(std::sync::Arc::new);
            }
            changed |= m != self.music;
            self.music = m;
        }
        let dt = leafy_shell::datetime::DateTime::now();
        changed |= std::mem::replace(&mut self.minute, dt.minute) != dt.minute;
        changed
    }

    fn widgets(&self, theme: &leafy_core::theme::Theme) -> homewidgets::Ctx {
        let lang = leafy_core::i18n::current();
        let dt = leafy_shell::datetime::DateTime::now();
        let (name, month) = (leafy_core::i18n::weekday, leafy_core::i18n::month);
        homewidgets::Ctx {
            card: leafy_shell::shell::widget_card(&self.config, theme),
            hour: format!("{:02}", dt.hour),
            minute: format!("{:02}", dt.minute),
            weekday: name(lang, dt.weekday, false).to_string(),
            weekday_short: name(lang, dt.weekday, true).to_string(),
            day: dt.day,
            month_long: month(lang, dt.month, false, false).to_string(),
            month: month(lang, dt.month, true, false).to_string(),
            battery: self.battery.map(|b| b.0),
            charging: self.battery.is_some_and(|b| b.1),
            media: (!self.music.title.is_empty()).then(|| (self.music.title.clone(), self.music.artist.clone(), self.music.playing, self.music.progress)),
            cover: self.cover.clone(),
            now: dt,
            system: self.system,
            toys: self.toys,
            press: self.press,
        }
    }

    /// The widget's clock painted anew when the minute, its size or its style is another.
    fn face(&mut self, r: Rect, light: bool) {
        let dt = leafy_shell::datetime::DateTime::now();
        let now = format!("{} {} {} {}:{}", r.w.round(), r.h.round(), light as u8, dt.hour, dt.minute);
        if now == self.face_of || self.face_busy {
            return;
        }
        self.face_of = now;
        self.face_busy = true;
        let (to, own) = (self.face_new.clone(), sys::mine());
        let what = format!("{}/{}/{}", r.w.round(), r.h.round(), light as u8);
        std::thread::spawn(move || {
            sys::own(own);
            let i = sys::picture("face", &what);
            if let Ok(mut to) = to.lock() {
                *to = Some(i);
            }
        });
    }

    fn paint_naming(&mut self, ui: &mut Ui, area: Rect) {
        let Some(n) = self.naming.as_mut() else { return };
        let (s, r) = (ui.scale, &ui.theme.roles);
        let k = ui.fx.mix("naming", 1.0);
        ui.scene.push_frost(k);
        ui.scene.push_solid(Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1), 0.0, r.scrim.with_alpha(0.25 * k));
        let w = (area.w - 48.0 * s).min(360.0 * s);
        let p = Rect::new(area.x + (area.w - w) * 0.5, area.y + (area.h * 0.4 - 90.0 * s).max(24.0 * s), w, 188.0 * s);
        ui.scene.push_solid(p, 28.0 * s, r.container_high);
        let say = |ui: &mut Ui, text: &str, font, px: f32, x: f32, y: f32, c| {
            ui.quads.clear();
            let end = ui.text.layout(text, font, px, x, y, c, ui.quads);
            ui.scene.push_text(ui.quads, Some(p));
            end
        };
        use leafy_shell::fonts::{MEDIUM, REGULAR};
        let title = if matches!(n.what, Named::Into(_)) { crate::pocket::l("New category", "Nowa kategoria") } else { t("Rename") };
        say(ui, title, MEDIUM, 20.0 * s, p.x + 24.0 * s, p.y + 42.0 * s, r.on_surface);
        let f = Rect::new(p.x + 20.0 * s, p.y + 62.0 * s, p.w - 40.0 * s, 52.0 * s);
        ui.scene.push_solid(f, 16.0 * s, r.container_highest);
        let end = say(ui, &n.draft, REGULAR, 16.0 * s, f.x + 16.0 * s, f.y + 32.0 * s, r.on_surface);
        ui.scene.push_solid(Rect::new(f.x + 16.0 * s + end + 1.0 * s, f.y + 15.0 * s, 2.0 * s, 22.0 * s), s, r.primary);
        let done = t("Done");
        let dw = ui.text.measure(done, MEDIUM, 14.0 * s) + 40.0 * s;
        let d = Rect::new(p.right() - 20.0 * s - dw, p.bottom() - 60.0 * s, dw, 42.0 * s);
        ui.scene.push_solid(d, d.h * 0.5, r.primary);
        say(ui, done, MEDIUM, 14.0 * s, d.x + 20.0 * s, d.y + 26.0 * s, r.on_primary);
        (n.panel, n.done) = (p, d);
    }
}

impl App for Launcher {
    fn app_id(&self) -> &'static str {
        "leafy-home"
    }
    fn title(&self) -> String {
        String::new()
    }
    fn size(&self) -> (u32, u32) {
        (411, 891)
    }
    fn canvas(&self, _: f32, _: f32) -> bool {
        self.over.is_none()
    }

    fn animating(&self) -> bool {
        self.at.is_moving()
            || self.over.as_ref().is_some_and(Sheet::moving)
            || self.sheet.is_moving()
            || self.board.moving()
            || self.drawer.menu.as_ref().is_some_and(|m| m.opened.elapsed() < Duration::from_millis(220))
            || self.dock_press.is_some()
            || self.toys.is_moving()
            || self.press.moving()
            || self.pages.iter().enumerate().any(|(i, p)| i == self.page && (p.is_moving() || p.is_gliding()))
            || (self.sheet.position > 0.0 && self.drawer.is_moving())
    }

    fn wakeup(&self) -> Option<Duration> {
        if self.over.as_ref().is_some_and(Sheet::busy) {
            return Some(Duration::from_millis(30));
        }
        (self.icons.loading() || self.face_busy).then_some(Duration::from_millis(24))
    }

    fn poll(&mut self) -> bool {
        let mut new = self.over.as_mut().is_some_and(Sheet::poll);
        if self.face_busy {
            if let Some(i) = self.face_new.lock().ok().and_then(|mut f| f.take()) {
                self.face_busy = false;
                homewidgets::FACE.with(|f| f.borrow_mut().0 = i.map(std::sync::Arc::new));
                new = true;
            }
            if new || !self.icons.loading() {
                return new;
            }
        }
        if self.icons.loading() {
            return self.icons.poll() || new;
        }
        if new {
            return true;
        }
        self.slowly()
    }

    fn closing(&mut self) {
        // Out of sight: everything as it should be on the way back.
        self.touch = None;
        self.dock_press = None;
        self.naming = None;
        self.walls = None;
        self.spin = None;
        if !matches!(self.over, Some(Sheet::Ask(_))) {
            self.over = None;
        }
        self.drawer.press = None;
        self.drawer.menu = None;
        self.board.reset();
        self.open = false;
        self.sheet.reset_to(0.0);
        for p in &mut self.pages {
            p.editing = false;
            p.leave();
        }
    }

    fn tick(&mut self, dt: f32) {
        let now = Instant::now();
        if self.board.style.own() {
            self.board_held();
        } else {
            self.held();
        }
        let anim = self.config.theme.animations;
        for (v, s) in [(&mut self.at, PAGE), (&mut self.sheet, SHEET)] {
            if anim {
                v.update(s, dt);
            } else if v.is_moving() {
                v.reset_to(v.target());
            }
        }
        self.board.tick(dt, anim);
        let t = self.sheet.position.clamp(0.0, 1.0);
        let (page, scale) = (self.page, self.scale);
        let mut lifted = false;
        let locked = self.config.theme.home_locked;
        for (i, p) in self.pages.iter_mut().enumerate() {
            let had = p.drag.is_some() || p.menu.is_some();
            p.locked = locked;
            p.tick(now, dt, true, anim, scale);
            p.shown_t = 1.0 - t;
            lifted |= i == page && !had && (p.drag.is_some() || p.menu.is_some());
        }
        if lifted {
            crate::feel::hold();
        }
        let editing = self.pages[page.min(self.pages.len() - 1)].editing;
        for p in &mut self.pages {
            p.editing = editing;
        }
        if self.touch.is_none() {
            self.trim();
        }
        if self.open && self.drawer.tick(now, dt, scale) {
            crate::feel::hold();
        }
        if self.toys.is_moving() {
            self.toys.tick(dt);
        }
        // Each arm of the spinner clicks past the finger, as a real one does.
        if self.toys.speed != 0.0 && self.wants("widget:spinner") {
            self.clicked += self.toys.speed.abs().min(60.0) * dt;
            if self.clicked > std::f32::consts::TAU / 3.0 {
                self.clicked = 0.0;
                sys::call_text("clack", &format!("{:.2}", (self.toys.speed.abs() / 40.0).clamp(0.15, 1.0)));
            }
        }
        self.press.tick(dt, anim);
        // The wallpaper blurs as the sheet comes up.
        let blur = (t.max(self.board.depth()) * 6.0).round() as i32;
        if blur != self.blur {
            self.blur = blur;
            sys::call_text("blur", &format!("{:.3}", blur as f32 / 6.0));
        }
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.area = area;
        self.scale = ui.scale;
        let s = ui.scale;
        let stamp = std::fs::metadata(leafy_core::paths::config_file()).and_then(|m| m.modified()).ok();
        if stamp != self.stamp || self.stamp.is_none() {
            self.stamp = stamp;
            self.config = Config::load(&leafy_core::paths::config_file()).unwrap_or_default();
            leafy_shell::shell::set_icon_plate(&self.config.theme);
            self.drawn.clear();
            self.face_of.clear();
            self.restyle();
        }
        if self.drawn.is_empty() {
            self.dress(ui.theme);
            if self.board.style == Style::Tiles && self.board.tiles.is_empty() && !file("tiles").exists() && !self.apps.is_empty() {
                self.board.seed(&self.dock, &self.apps);
                self.save_tiles();
            }
        }
        if let Some(id) = self.ask.take() {
            if let Some(app) = self.apps.entries.iter().position(|e| e.id == id) {
                self.icon_menu(ui, app, Rect::default());
            }
        }
        if let Some(app) = self.drawer.menu.as_ref().filter(|m| m.rows.iter().any(|r| r.1 == MenuItem::Open)).map(|m| (m.app, m.rows[0].0)) {
            self.icon_menu(ui, app.0, app.1);
        }
        let th = &self.config.theme;
        let mut look = GridLook { icon: th.home_icon, cols: th.home_cols, rows: th.home_rows, labels: th.home_labels, dock: th.home_dock };
        let dock_size = look.dock;
        match self.dock_look {
            DockLook::Off => look.dock = taskbar::NO_DOCK,
            // Its icons are the grid's, not the taskbar's.
            DockLook::Grid | DockLook::Clear => look.dock *= leafy_shell::home::ICON_DP * look.icon / taskbar::ICON_DP,
            DockLook::Pill => {}
        }
        let deep = GridLook { icon: th.drawer_icon, cols: th.drawer_cols, rows: 0, labels: th.drawer_labels, dock: 1.0 };
        let (weight, search_at, fill, categories) = (th.icon_weight, th.drawer_search, th.drawer_fill, th.drawer_style == DrawerStyle::Categories);
        let screen = Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1);
        let t = self.sheet.position.clamp(0.0, 1.0);
        let wctx = self.widgets(ui.theme);
        let beside = self.board.style.beside();
        ICONS.with(|i| i.borrow_mut().clear());
        let under = ui.scene.cmds.len();
        let mut guests: Vec<(&'static str, Rect, f32)> = Vec::new();
        let mut seen = self.board.style.own() && t < 0.5;
        if self.board.style.own() && t < 0.999 {
            homewidgets::FACE.with(|f| f.borrow_mut().1 = None);
            self.board.paint(ui, area, &self.apps, &mut self.icons, &self.dock, look.icon, look.labels, &wctx, weight);
            if let Some(r) = homewidgets::FACE.with(|f| f.borrow().1) {
                let ink = ui.theme.roles.on_surface;
                self.face(r, (ink.r as u32 + ink.g as u32 + ink.b as u32) < 380);
            }
            self.dock_layout = None;
        } else if t < 0.999 {
            let at = self.at.position;
            let start = ui.scene.cmds.len();
            // The dock first: what is carried goes over it.
            let items: Vec<taskbar::Item> = self.dock.iter().filter_map(|d| self.apps.entries.iter().position(|e| e.id == *d)).map(|app| taskbar::Item { app, pinned: true, running: false, minimized: false }).collect();
            let l = match self.dock_look {
                DockLook::Off => None,
                DockLook::Pill => Some(taskbar::layout(screen, s, dock_size, &items)),
                _ => Some(taskbar::layout_in_grid(screen, s, dock_size, &leafy_shell::home::layout_for(screen, s, look), &items)),
            };
            if let Some(l) = &l {
                if self.dock_look == DockLook::Clear {
                    taskbar::paint_icons(l, &items, None, &self.apps, &mut self.icons, ui.theme, ui.text, ui.scene, s);
                } else {
                    taskbar::paint(l, l.bar, 1.0, &items, None, &self.apps, &mut self.icons, ui.theme, ui.text, ui.scene, s, weight);
                }
            }
            self.dock_layout = l;
            // The editing bar takes its place.
            let edit = self.pages[self.page.min(self.pages.len() - 1)].edit_t;
            if edit > 0.001 {
                ui.scene.fade_from(start, 1.0 - edit);
            }
            if t > 0.001 && !beside {
                ui.scene.fade_from(start, 1.0 - t);
                ui.scene.transform_from(start, (0.0, 0.0), 1.0, 0.0, -40.0 * s * t);
            }
            let mut face = None;
            let ink = ui.theme.roles.on_surface;
            let light = (ink.r as u32 + ink.g as u32 + ink.b as u32) < 380;
            for (i, p) in self.pages.iter_mut().enumerate() {
                homewidgets::FACE.with(|f| f.borrow_mut().1 = None);
                homewidgets::PLACED.with(|p| p.borrow_mut().clear());
                let off = (i as f32 - at) * screen.w;
                if off.abs() >= screen.w && p.is_loaded() {
                    continue;
                }
                let from = ui.scene.cmds.len();
                let known = ICONS.with(|i| i.borrow().len());
                p.paint(screen, &self.apps, &mut self.icons, ui.theme, ui.text, ui.quads, ui.scene, s, weight, look, &wctx);
                if let Some(r) = homewidgets::FACE.with(|f| f.borrow().1) {
                    face = Some((r, off.abs() < screen.w * 0.5 && p.picker.is_none()));
                }
                if off.abs() >= screen.w * 0.5 {
                    ICONS.with(|i| i.borrow_mut().truncate(known));
                }
                if off.abs() >= screen.w {
                    // (Only measured.)
                    ui.scene.cmds.truncate(from);
                } else {
                    let a = (1.0 - t) * (1.0 - 0.6 * p.covered()) * if p.picker.is_some() { 0.0 } else if p.menu.is_some() || self.drawer.menu.is_some() { 0.25 } else { 1.0 };
                    let side = if beside { -screen.w * t } else { 0.0 };
                    let up = if beside { 0.0 } else { -40.0 * s * t };
                    guests.extend(homewidgets::PLACED.with(|p| p.borrow().iter().map(|(id, r)| (*id, Rect::new(r.x + off + side, r.y + up, r.w, r.h), a)).collect::<Vec<_>>()));
                    if off != 0.0 {
                        ui.scene.transform_from(from, (0.0, 0.0), 1.0, off, 0.0);
                    }
                }
            }
            seen = face.is_some_and(|f| f.1) && t < 0.5;
            if let Some((r, _)) = face {
                self.face(r, light);
            }
            // Which page, only while that matters.
            let moving = self.at.is_moving() || self.touch.as_ref().is_some_and(|t| t.way == Way::Pages);
            if self.pages.len() > 1 && (moving || self.editing()) {
                let (d, gap) = (6.0 * s, 8.0 * s);
                let n = self.pages.len() as f32;
                let y = self.dock_layout.as_ref().map_or(screen.bottom() - 26.0 * s, |l| l.bar.y) - 14.0 * s;
                let x0 = screen.x + (screen.w - n * d - (n - 1.0) * gap) * 0.5;
                for i in 0..self.pages.len() {
                    let near = (1.0 - (i as f32 - at).abs()).clamp(0.0, 1.0);
                    ui.scene.push_solid(Rect::new(x0 + i as f32 * (d + gap), y, d, d), d * 0.5, leafy_core::Color::WHITE.with_alpha(0.35 + 0.6 * near));
                }
            }
        }
        if beside && t > 0.001 {
            ui.scene.fade_from(under, 1.0 - t);
            ui.scene.transform_from(under, (0.0, 0.0), 1.0, -screen.w * t, 0.0);
        }
        if seen != self.clock_seen {
            self.clock_seen = seen;
            sys::call_bool("clockSeen", seen);
        }
        self.place(guests);
        if t < 0.001 && !self.at.is_moving() && self.over.is_none() && !self.editing() {
            self.tell_spots();
        }
        let sheet = ui.scene.cmds.len();
        if t > 0.001 || self.drawer.layout.is_none() {
            let mut l = drawer::layout(screen, area.y, area.bottom(), s, self.order.len(), deep, search_at);
            // The tiles of categories reach further out than icons.
            if categories && l.search.w < l.grid.w {
                (l.search.x, l.search.w) = (l.grid.x, l.grid.w);
            }
            let order = std::mem::take(&mut self.order);
            let t = if beside && t > 0.001 { 1.0 } else { t };
            drawer::paint(&mut self.drawer, l, t, &self.query, &order, &self.apps, &mut self.icons, ui.theme, ui.text, ui.quads, ui.scene, s, Instant::now(), categories, fill);
            self.order = order;
            self.tune = Rect::default();
            if let (Some(l), true, true) = (self.drawer.layout, self.drawer.category.is_some() && self.query.is_empty(), t > 0.99) {
                let d = 44.0 * s;
                let r = Rect::new(l.search.right() - d, l.search.y + (l.search.h - d) * 0.5, d, d);
                crate::ui::icon_button(ui, "tune", r, crate::g::EDIT, false, true);
                self.tune = r;
            }
        }
        if beside && t > 0.001 {
            ui.scene.transform_from(sheet, (0.0, 0.0), 1.0, screen.w * (1.0 - t), 0.0);
        }
        self.icons_at = ICONS.with(|i| i.borrow().clone());
        if t <= 0.001 {
            if let Some(m) = &self.drawer.menu {
                drawer::paint_menu(m, None, false, ui.theme, ui.text, ui.quads, ui.scene, s, Instant::now());
            }
        }
        if let Some(w) = self.walls.as_mut() {
            w.paint(ui, area);
        }
        if let Some(mut o) = self.over.take() {
            let look = std::mem::take(&mut self.look);
            o.paint(ui, area, &mut self.icons, &look);
            (self.over, self.look) = (Some(o), look);
        }
        self.paint_naming(ui, area);
    }

    fn finger(&mut self, _: &mut Cx, f: &Finger) {
        match f.tip {
            Tip::Down if self.touch.is_none() => self.down(f),
            Tip::Down => {
                // Two fingers on a bare page: spread apart they ask for what is behind the lock.
                if let Some(t) = self.touch.as_ref().filter(|_| !self.open && !self.editing() && self.over.is_none() && self.walls.is_none() && self.naming.is_none()) {
                    self.second = Some((f.id, (f.x, f.y), (f.x - t.last.0).hypot(f.y - t.last.1)));
                }
            }
            Tip::Move if self.second.is_some() => {
                let (Some(s), Some(t)) = (self.second.as_mut(), self.touch.as_mut()) else { return };
                if s.0 == f.id {
                    s.1 = (f.x, f.y);
                } else if t.id == f.id {
                    t.last = (f.x, f.y);
                }
                if (s.1 .0 - t.last.0).hypot(s.1 .1 - t.last.1) - s.2 > 90.0 * self.scale {
                    self.second = None;
                    // The first finger does nothing more.
                    t.way = Way::Used;
                    let page = self.page;
                    self.pages[page].press = None;
                    self.dock_press = None;
                    (self.board.press, self.board.finger) = (None, None);
                    self.go(page);
                    if sys::settings().iter().any(|s| s.0 == "home.secret" && !s.1.trim().is_empty()) {
                        crate::feel::hold();
                        sys::call("secret");
                    }
                }
            }
            Tip::Move => self.moved(f),
            Tip::Up => {
                self.second = None;
                self.up(f);
            }
            Tip::Cancel => {
                self.second = None;
                self.touch = None;
                self.dock_press = None;
                self.drawer.press = None;
                (self.board.press, self.board.finger) = (None, None);
                let page = self.page;
                self.pages[page].press = None;
                self.pages[page].drag = None;
                self.go(page);
                self.sheet.set_target(if self.open { 1.0 } else { 0.0 });
            }
        }
    }

    fn event(&mut self, cx: &mut Cx, _: Rect, ev: &Ev) {
        if !matches!(ev, Ev::Drop { .. }) {
            if let Some(o) = self.over.as_mut() {
                if let Some(d) = o.event(cx, ev) {
                    self.decide(d);
                }
                return;
            }
        }
        match ev {
            Ev::Key(k) => self.key(k),
            Ev::Drop { files, .. } => match files.first().and_then(|f| f.to_str()) {
                Some("home") => self.home(),
                Some("apps") => self.list(),
                Some("drawer") => self.show(true),
                Some("secret") => {
                    self.secret = true;
                    self.drawn.clear();
                    self.show(true);
                }
                // Left: locked again.
                Some("left") if self.secret => self.show(false),
                Some(w) if w.starts_with("pin ") => self.add(&w[4..]),
                Some(w) if w.starts_with("photo ") => {
                    let id = std::mem::take(&mut self.photo_for);
                    if !id.is_empty() {
                        self.decide(Do::Icon(id, Some(w[6..].into())));
                    }
                }
                Some(w) if w.starts_with("widget ") => {
                    let mut n = w[7..].split(' ').map(|n| n.parse::<u32>().unwrap_or(1));
                    let (id, w, h) = (n.next().unwrap_or(0), n.next().unwrap_or(2), n.next().unwrap_or(2));
                    let n = self.pages.len();
                    for i in (0..n).map(|k| (self.page + k) % n) {
                        if self.pages[i].add_droid(&format!("droid:{id}"), w as u8, h as u8) {
                            self.go(i);
                            break;
                        }
                    }
                }
                _ => {}
            },
            _ => return,
        }
        cx.redraw();
    }
}

impl Launcher {
    /// Android's own list in place of the desktop's (which has windows).
    fn icon_menu(&mut self, ui: &Ui, app: usize, row: Rect) {
        let Some(e) = self.apps.entries.get(app) else { return };
        let docked = self.dock.contains(&e.id);
        let mut items = vec![MenuItem::AddHome];
        if (docked || self.dock.len() < DOCK_MAX) && self.dock_look != DockLook::Off {
            items.push(MenuItem::Dock);
        }
        items.extend([MenuItem::Rename, MenuItem::Icon, MenuItem::Category, if self.hides(&e.id) { MenuItem::Unhide } else { MenuItem::Hide }, MenuItem::Info]);
        if !["com.android.settings/", "org.leafy.settings/", "org.leafy.store/"].iter().any(|k| e.id.starts_with(k)) {
            items.push(MenuItem::Uninstall);
        }
        let at = self.touch.as_ref().map_or((row.x + row.w * 0.5, row.y), |t| t.last);
        let screen = Rect::new(0.0, self.area.y, ui.scene.size.0, self.area.h);
        self.drawer.menu = Some(drawer::icon_menu(app, &items, docked, at, screen, ui.text, ui.scale, Instant::now()));
    }
}

/// How fast the processor runs of what it can: what an app may know of it.
fn processor() -> f32 {
    let read = |i: usize, n: &str| std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{i}/cpufreq/{n}")).ok()?.trim().parse::<f32>().ok();
    let all: Vec<f32> = (0..16).filter_map(|i| Some(read(i, "scaling_cur_freq")? / read(i, "cpuinfo_max_freq")?.max(1.0))).collect();
    all.iter().sum::<f32>() / all.len().max(1) as f32
}

/// The desktop's categories from Android's, and a guess where an app has none.
fn category(id: &str, kind: &str) -> &'static str {
    let id = id.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| id.contains(w));
    if has(&["org.leafy.chess", "org.leafy.dino", "org.leafy.cookie"]) {
        return "Game";
    }
    let talk = ["discord", "telegram", "messenger", "whatsapp", "signal", "viber", "threema", "molly", "network.loki", "simplex", "briar", "element", "mail", "messag", "dialer", "org.leafy.phone", "contact", "teams", "us.zoom", ".mms"];
    if kind != "game" && has(&talk) {
        return "Communication";
    }
    if id.starts_with("pin:org.leafy.browser/") {
        return "Network";
    }
    if has(&["org.leafy.write", "org.leafy.sheet", "org.leafy.show", "org.leafy.pdf"]) {
        return "Office";
    }
    if has(&["org.leafy.draw", "org.leafy.edit", "org.leafy.animate", "org.leafy.vector"]) {
        return "Graphics";
    }
    match kind {
        "game" => "Game",
        "audio" | "video" => "AudioVideo",
        "image" => "Graphics",
        "social" | "news" => "Network",
        "productivity" => "Office",
        "maps" | "accessibility" => "Utility",
        _ if has(&["settings", "magisk", "apatch", "manager", "monitor", "vending", "store", "stk"]) => "System",
        _ if has(&["camera", "gallery", "photo", "paint"]) => "Graphics",
        _ if has(&["music", "player", "video", "youtube", "tube", "spotify", "recorder", "audio"]) => "AudioVideo",
        _ if has(&["browser", "chrome", "webview", "phone", "firefox", "twitch", "reddit"]) => "Network",
        _ if has(&["calendar", "notes", "docs"]) => "Office",
        _ if has(&["calc", "clock", "files", "org.leafy.auth", "org.leafy.translate", "org.leafy.shrink", "org.leafy.maps", "documentsui", "search", "weather", ".ai"]) => "Utility",
        _ => "",
    }
}
