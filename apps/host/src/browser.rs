//! The browser: Android's WebView shows the pages; the address, the tabs and
//! everything else around them are here.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Default, Debug)]
struct Page {
    url: String,
    title: String,
    progress: i32,
    back: bool,
    forward: bool,
    safe: bool,
    blocked: i32,
    tabs: usize,
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Site {
    url: String,
    title: String,
    at: i64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Page,
    Tabs,
    Marks,
    Past,
    /// Pages that are apps of their own.
    Apps,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Apps,
    Put(usize),
    Site(usize),
    SiteMenu(usize),
    Field,
    Go(String),
    Back,
    Forward,
    Reload,
    Tabs,
    Menu,
    New,
    Private,
    Pick(usize),
    Close(usize),
    Leave,
    Row(usize),
    RowMenu(usize),
    FindNext(bool),
    FindEnd,
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Do(&'static str, String),
    New,
    Mark,
    Marks,
    Past,
    Find,
    More,
    Engine,
    SetEngine(usize),
    ClearAsk,
    Clear,
    Forget(usize),
    Role,
    Apps,
    Flip(String),
    None,
}

const ENGINES: [(&str, &str); 5] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Startpage", "https://www.startpage.com/do/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Mojeek", "https://www.mojeek.com/search?q="),
    ("Google", "https://www.google.com/search?q="),
];

/// Pages worth an icon: ready to be put on the home screen.
const READY: [(&str, &str); 22] = [
    ("Discord", "https://discord.com/login"),
    ("Telegram", "https://web.telegram.org/a/"),
    ("Reddit", "https://www.reddit.com/"),
    ("Messenger", "https://www.messenger.com/"),
    ("Instagram", "https://www.instagram.com/"),
    ("X", "https://x.com/"),
    ("Bluesky", "https://bsky.app/"),
    ("Mastodon", "https://mastodon.social/"),
    ("TikTok", "https://www.tiktok.com/"),
    ("YouTube", "https://m.youtube.com/"),
    ("Twitch", "https://m.twitch.tv/"),
    ("Gmail", "https://mail.google.com/"),
    ("Google Home", "https://home.google.com/"),
    ("Apple Maps", "https://maps.apple.com/"),
    ("Claude", "https://claude.ai/"),
    ("character.ai", "https://character.ai/"),
    ("ChatGPT", "https://chatgpt.com/"),
    ("Le Chat", "https://chat.mistral.ai/"),
    ("Spotify", "https://open.spotify.com/"),
    ("Photopea", "https://www.photopea.com/"),
    ("GitHub", "https://github.com/"),
    ("Wikipedia", "https://www.wikipedia.org/"),
];

pub struct Browser {
    /// Name, address, thin ground, as on a computer.
    sites: Vec<(String, String, bool, bool)>,
    putting: Option<usize>,
    page: Page,
    view: View,
    secret: bool,
    address: Line,
    typing: bool,
    find: Option<(Line, String)>,
    marks: Vec<Site>,
    past: Vec<Site>,
    engine: usize,
    tabs: Vec<(String, String, bool, Option<Arc<Image>>)>,
    /// The bar slides away while reading.
    hide: bool,
    gone: f32,
    placed: (i32, i32, i32, i32, bool),
    ground: u32,
    scroll: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default()).join(name)
}

fn read(name: &str) -> Vec<Site> {
    std::fs::read_to_string(file(name))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(3, '\t').collect();
            (f.len() > 2).then(|| Site { at: f[0].parse().unwrap_or(0), url: f[1].into(), title: f[2].into() })
        })
        .collect()
}

fn host(url: &str) -> &str {
    let h = url.split_once("://").map_or(url, |u| u.1);
    let h = h.split(['/', '?', '#']).next().unwrap_or(h);
    h.strip_prefix("www.").unwrap_or(h)
}

/// An address, or words to look for.
fn target(text: &str, engine: usize) -> String {
    let t = text.trim();
    if t.starts_with("https://") || t.starts_with("http://") {
        return t.into();
    }
    let name = t.split(['/', '?', '#', ':']).next().unwrap_or("");
    let looks = !t.contains(char::is_whitespace) && (name == "localhost" || name.split('.').count() > 1 && name.split('.').all(|p| !p.is_empty()) && name.rsplit('.').next().is_some_and(|e| e.len() > 1 && !e.chars().all(|c| c.is_ascii_digit()) || name.split('.').count() == 4));
    if looks {
        return format!("https://{t}");
    }
    let q: String = t.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("{}{q}", ENGINES[engine].1)
}

impl Browser {
    pub fn new(at: Option<PathBuf>) -> Browser {
        let mut b = Browser {
            sites: Vec::new(),
            putting: None,
            page: Page::default(),
            view: View::Page,
            secret: !sys::part("secret", "").is_empty(),
            address: Line::new("", l("Search or type an address", "Szukaj albo wpisz adres"), g::SEARCH),
            typing: false,
            find: None,
            marks: read("marks"),
            past: Vec::new(),
            engine: std::fs::read_to_string(file("engine")).ok().and_then(|t| t.trim().parse().ok()).filter(|e| *e < ENGINES.len()).unwrap_or(0),
            tabs: Vec::new(),
            hide: false,
            gone: 0.0,
            placed: (0, 0, 0, 0, false),
            ground: 0,
            scroll: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        if !b.secret {
            b.past = read("past");
        }
        if let Some(at) = at.and_then(|a| a.to_str().map(str::to_string)) {
            b.told(&format!("open\n{at}"));
        }
        b
    }

    fn save(&self, name: &str, list: &[Site]) {
        let t: String = list.iter().map(|s| format!("{}\t{}\t{}\n", s.at, s.url, s.title.replace(['\n', '\t'], " "))).collect();
        let _ = std::fs::write(file(name), t);
    }

    fn go(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let url = target(text, self.engine);
        self.typing = false;
        self.address.focused = false;
        self.view = View::Page;
        self.page.url = url.clone();
        self.page.progress = 5;
        sys::call_bool("setKeyboard", false);
        sys::part("go", &url);
    }

    fn list_tabs(&mut self) {
        self.tabs = sys::part("tabs", "")
            .lines()
            .enumerate()
            .filter_map(|(i, l)| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 2).then(|| (f[0].to_string(), f[1].to_string(), f[2] == "1", sys::part_image("shot", &i.to_string()).map(Arc::new)))
            })
            .collect();
    }

    fn show(&mut self, v: View) {
        self.slide.moved(v != View::Page);
        self.view = v;
        self.scroll = Scroll::default();
        self.typing = false;
        self.address.focused = false;
        sys::call_bool("setKeyboard", false);
    }

    fn list_sites(&mut self) {
        self.sites = sys::part("sites", "")
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 3).then(|| (f[0].to_string(), f[1].to_string(), f[2] == "1", f[3] == "1"))
            })
            .collect();
    }

    /// The ready ones that are not on the home screen yet.
    fn offers(&self) -> Vec<(&'static str, &'static str)> {
        READY.iter().filter(|r| !self.sites.iter().any(|s| s.1 == r.1)).copied().collect()
    }

    fn rows(&self) -> Vec<Site> {
        match self.view {
            View::Marks => self.marks.clone(),
            View::Past => self.past.iter().rev().take(400).cloned().collect(),
            _ => {
                // While typing: what was seen before that fits.
                let q = pocket::plain(self.address.text().trim());
                let words: Vec<&str> = q.split_whitespace().collect();
                let fits = |s: &&Site| {
                    let t = pocket::plain(&format!("{} {}", s.title, s.url));
                    words.iter().all(|w| t.contains(w))
                };
                let mut out: Vec<Site> = Vec::new();
                for s in self.marks.iter().filter(fits).chain(self.past.iter().rev().filter(fits)) {
                    if out.len() < 8 && !out.iter().any(|o| o.url == s.url) {
                        out.push(s.clone());
                    }
                }
                out
            }
        }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Field => {
                if !self.typing {
                    self.typing = true;
                    self.address.edit.set(&self.page.url);
                    self.address.edit.select_all();
                    self.address.focused = true;
                    self.scroll = Scroll::default();
                    sys::call_bool("setKeyboard", true);
                }
            }
            Hit::Go(u) => self.go(&u),
            Hit::Back => drop(sys::part("back", "")),
            Hit::Forward => drop(sys::part("forward", "")),
            Hit::Reload => drop(sys::part("reload", "")),
            Hit::Tabs => {
                sys::part("shoot", "");
                self.list_tabs();
                self.show(View::Tabs);
            }
            Hit::New => {
                self.show(View::Page);
                sys::part("new", "");
                self.page = Page { tabs: self.page.tabs + 1, ..Page::default() };
                self.act(Hit::Field);
            }
            Hit::Private => drop(sys::part("private", "")),
            Hit::Pick(i) => {
                sys::part("pick", &i.to_string());
                self.show(View::Page);
            }
            Hit::Close(i) => {
                sys::part("close", &i.to_string());
                if i < self.tabs.len() {
                    self.tabs.remove(i);
                }
                if self.tabs.is_empty() {
                    self.page = Page::default();
                    self.show(View::Page);
                }
            }
            Hit::Leave => self.back(),
            Hit::Apps => self.answer(Act::Apps),
            Hit::Put(i) => {
                if let Some((n, u)) = self.offers().get(i).filter(|_| self.putting.is_none()) {
                    sys::part("site", &format!("{n}\t{u}"));
                    self.putting = Some(i);
                }
            }
            Hit::Site(i) => {
                if let Some(s) = self.sites.get(i) {
                    sys::part("run", &format!("{}\t{}", s.0, s.1));
                }
            }
            Hit::SiteMenu(i) => {
                if let Some((name, url, clear, wide)) = self.sites.get(i).cloned() {
                    let mark = |t: &str, on: bool| format!("{t}: {}", if on { l("on", "wł.") } else { l("off", "wył.") });
                    self.ask = Some(Ask::new(name, l("To remove it, hold its icon on the home screen", "Żeby usunąć, przytrzymaj ikonę na ekranie głównym"), vec![(g::BLUR_ON, mark(l("See-through ground", "Przezroczyste tło"), clear), Act::Flip(format!("clear {url}"))), (g::DESKTOP_WINDOWS, mark(l("As on a computer", "Jak na komputerze"), wide), Act::Flip(format!("wide {url}")))]));
                }
            }
            Hit::Row(i) => {
                if let Some(s) = self.rows().get(i) {
                    let u = s.url.clone();
                    self.go(&u);
                }
            }
            Hit::RowMenu(i) => {
                if let Some(s) = self.rows().get(i) {
                    self.ask = Some(Ask::new(
                        s.title.clone(),
                        s.url.clone(),
                        vec![(g::TAB, l("Open in a new tab", "Otwórz w nowej karcie").into(), Act::Do("new", s.url.clone())), (g::SHARE, l("Share", "Udostępnij").into(), Act::Do("share", s.url.clone())), (g::DELETE, l("Remove", "Usuń").into(), Act::Forget(i))],
                    ));
                }
            }
            Hit::FindNext(on) => drop(sys::part("next", if on { "1" } else { "0" })),
            Hit::FindEnd => {
                self.find = None;
                sys::part("find", "");
                sys::call_bool("setKeyboard", false);
            }
            Hit::Menu => self.menu(),
            Hit::Nothing => {}
        }
    }

    fn menu(&mut self) {
        let u = self.page.url.clone();
        let mut rows = Vec::new();
        if !u.is_empty() {
            rows.push((g::ARROW_FORWARD, l("Forward", "Dalej").to_string(), Act::Do("forward", String::new())));
            let marked = self.marks.iter().any(|m| m.url == u);
            rows.push((g::BOOKMARK, l(if marked { "Remove the bookmark" } else { "Bookmark" }, if marked { "Usuń zakładkę" } else { "Dodaj zakładkę" }).into(), Act::Mark));
            rows.push((g::SHARE, l("Share", "Udostępnij").into(), Act::Do("share", u)));
            rows.push((g::SEARCH, l("Find on the page", "Znajdź na stronie").into(), Act::Find));
            rows.push((g::HOME, l("Add to the home screen", "Dodaj do ekranu głównego").into(), Act::Do("pin", String::new())));
        }
        if !self.secret {
            rows.push((g::DOMINO_MASK, l("Private window", "Okno prywatne").into(), Act::Do("private", String::new())));
        }
        rows.push((g::BOOKMARK, l("Bookmarks", "Zakładki").into(), Act::Marks));
        if !self.secret {
            rows.push((g::HISTORY, l("History", "Historia").into(), Act::Past));
        }
        if !self.secret {
            rows.push((g::APPS, l("Pages as apps", "Strony jako aplikacje").into(), Act::Apps));
        }
        rows.push((g::TUNE, l("Settings", "Ustawienia").into(), Act::More));
        self.ask = Some(Ask::new(l("Browser", "Przeglądarka"), "", rows));
    }

    fn settings(&mut self) {
        let o = sys::part("options", "");
        let on: Vec<bool> = o.split(' ').map(|v| v == "1").collect();
        let mark = |i: usize, t: &str| format!("{t}: {}", if on.get(i) == Some(&true) { l("on", "wł.") } else { l("off", "wył.") });
        let mut rows = vec![
            (g::SEARCH, format!("{}: {}", l("Search with", "Wyszukiwarka"), ENGINES[self.engine].0), Act::Engine),
            (g::BLOCK, mark(1, l("Block ads and trackers", "Blokowanie reklam i śledzenia")), Act::Do("ads", String::new())),
            (g::BOLT, mark(0, "JavaScript"), Act::Do("script", String::new())),
            (g::DARK_MODE, mark(2, l("Dark pages", "Ciemne strony")), Act::Do("dark", String::new())),
            (g::BLUR_ON, mark(4, l("See-through pages", "Przezroczyste strony")), Act::Do("thin", String::new())),
            (g::PALETTE, mark(5, l("Pages in Material 3", "Strony w stylu Material 3")), Act::Do("m3", String::new())),
            (g::DESKTOP_WINDOWS, mark(3, l("Desktop pages", "Strony jak na komputerze")), Act::Do("wide", String::new())),
        ];
        if !self.secret && sys::part("role", "").is_empty() {
            rows.push((g::HOME, l("Make it the default browser", "Ustaw jako domyślną").into(), Act::Role));
        }
        rows.push((g::DELETE, l("Clear browsing data", "Wyczyść dane przeglądania").into(), Act::ClearAsk));
        self.ask = Some(Ask::new(l("Settings", "Ustawienia"), "", rows));
    }

    fn answer(&mut self, a: Act) {
        match a {
            Act::Do(verb, arg) => {
                if verb == "new" {
                    self.show(View::Page);
                }
                sys::part(verb, &arg);
            }
            Act::New => self.act(Hit::New),
            Act::Mark => {
                let u = self.page.url.clone();
                if self.marks.iter().any(|m| m.url == u) {
                    self.marks.retain(|m| m.url != u);
                } else {
                    let title = if self.page.title.is_empty() { host(&u).to_string() } else { self.page.title.clone() };
                    self.marks.push(Site { url: u, title, at: pocket::now_ms() });
                }
                self.save("marks", &self.marks);
            }
            Act::Marks => self.show(View::Marks),
            Act::Past => self.show(View::Past),
            Act::Find => {
                let mut line = Line::new("", l("Find on the page", "Znajdź na stronie"), g::SEARCH);
                line.focused = true;
                self.find = Some((line, String::new()));
                sys::call_bool("setKeyboard", true);
            }
            Act::More => self.settings(),
            Act::Engine => self.ask = Some(Ask::new(l("Search with", "Wyszukiwarka"), "", ENGINES.iter().enumerate().map(|(i, e)| (g::SEARCH, e.0.to_string(), Act::SetEngine(i))).collect())),
            Act::SetEngine(i) => {
                self.engine = i;
                let _ = std::fs::write(file("engine"), i.to_string());
            }
            Act::ClearAsk => self.ask = Some(Ask::new(l("Clear browsing data?", "Wyczyścić dane przeglądania?"), l("History, cookies, sign-ins and saved pages. Bookmarks stay.", "Historia, ciasteczka, zalogowania i zapisane strony. Zakładki zostają."), vec![(g::DELETE, l("Clear", "Wyczyść").into(), Act::Clear)])),
            Act::Clear => {
                self.past.clear();
                self.save("past", &[]);
                sys::part("clear", "");
            }
            Act::Forget(i) => {
                if let Some(s) = self.rows().get(i).cloned() {
                    if self.view == View::Marks {
                        self.marks.retain(|m| *m != s);
                        self.save("marks", &self.marks);
                    } else {
                        self.past.retain(|m| m.url != s.url);
                        self.save("past", &self.past);
                    }
                }
            }
            Act::Apps => {
                self.list_sites();
                self.show(View::Apps);
            }
            Act::Flip(key) => {
                sys::part("flip", &key);
                self.list_sites();
            }
            Act::Role => drop(sys::part("role", "ask")),
            Act::None => {}
        }
    }

    fn back(&mut self) {
        if self.find.is_some() {
            self.act(Hit::FindEnd);
        } else if self.typing {
            self.typing = false;
            self.address.focused = false;
            sys::call_bool("setKeyboard", false);
        } else if self.view != View::Page {
            self.show(View::Page);
        } else if self.page.back {
            sys::part("back", "");
            // (Back with nothing changed would close the app.)
            self.page.progress = 8;
            self.hide = false;
        }
    }

    fn paint_rows(&mut self, ui: &mut Ui, list: Rect, rows: &[Site]) {
        let s = ui.scale;
        let (row, gap, n) = (60.0 * s, 3.0 * s, rows.len());
        self.scroll.fit(list, n as f32 * (row + gap) + 10.0 * s);
        let at = ui.scene.cmds.len();
        let c = ui.theme.roles.clone();
        for (k, x) in rows.iter().enumerate() {
            let r = Rect::new(list.x, list.y + k as f32 * (row + gap) - self.scroll.at, list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let ink = pocket::plate(ui, &format!("r{k}"), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
            let d = Rect::new(r.x + 12.0 * s, r.y + 11.0 * s, 38.0 * s, 38.0 * s);
            ui.scene.push_solid(d, 12.0 * s, c.secondary_container);
            let first: String = host(&x.url).chars().take(1).flat_map(char::to_uppercase).collect();
            ui::label_centered(ui, &first, BOLD, 16.0, d, c.on_secondary_container);
            pocket::two(ui, r, d.right() + 12.0 * s, r.right() - 14.0 * s, if x.title.is_empty() { host(&x.url) } else { &x.title }, host(&x.url), ink, false, list);
            self.hits.add_in(r, list, Hit::Row(k));
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn paint_apps(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Pages as apps", "Strony jako aplikacje"), Some(Hit::Leave), &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let (row, gap, title) = (60.0 * s, 3.0 * s, 42.0 * s);
        let groups = [(l("On the home screen", "Na ekranie głównym"), self.sites.iter().map(|x| (x.0.clone(), x.1.clone())).collect::<Vec<_>>(), true), (l("To add", "Do dodania"), self.offers().iter().map(|x| (x.0.to_string(), x.1.to_string())).collect(), false)];
        self.scroll.fit(list, groups.iter().filter(|x| !x.1.is_empty()).map(|x| title + x.1.len() as f32 * (row + gap)).sum::<f32>() + 16.0 * s);
        let at = ui.scene.cmds.len();
        let mut y = list.y - self.scroll.at;
        for (name, rows, there) in groups {
            if rows.is_empty() {
                continue;
            }
            ui::label(ui, name, BOLD, 14.0, list.x + 6.0 * s, y + title * 0.55, c.primary, list);
            y += title;
            let n = rows.len();
            for (k, (name, url)) in rows.into_iter().enumerate() {
                let r = Rect::new(list.x, y, list.w, row);
                y += row + gap;
                if r.bottom() < list.y || r.y > list.bottom() {
                    continue;
                }
                let ink = pocket::plate(ui, &format!("a{there}{k}"), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
                pocket::face(ui, Rect::new(r.x + 12.0 * s, r.y + 10.0 * s, 40.0 * s, 40.0 * s), &name, None);
                pocket::two(ui, r, r.x + 66.0 * s, r.right() - 60.0 * s, &name, host(&url), ink, false, list);
                self.hits.add_in(r, list, if there { Hit::Site(k) } else { Hit::Put(k) });
                let b = Rect::new(r.right() - 50.0 * s, r.y + 9.0 * s, 42.0 * s, 42.0 * s);
                let waits = !there && self.putting == Some(k);
                ui::icon(ui, b, if there { g::MORE_VERT } else if waits { g::SCHEDULE } else { g::ADD }, 21.0, if there { c.on_surface_variant } else { c.primary });
                if there {
                    self.hits.add_in(b, list, Hit::SiteMenu(k));
                }
            }
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn paint_start(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let r = Rect::new(area.x, area.y + area.h * 0.18, area.w, 60.0 * s);
        let d = Rect::new(area.x + area.w * 0.5 - 36.0 * s, r.y - 20.0 * s, 72.0 * s, 72.0 * s);
        ui.scene.push_solid(d, d.w * 0.32, c.primary_container);
        ui::icon(ui, d, if self.secret { g::DOMINO_MASK } else { g::SEARCH }, 34.0, c.on_primary_container);
        let text = if self.secret { l("Nothing from this window is kept", "Nic z tego okna nie zostaje zapisane") } else { l("Where to?", "Dokąd idziemy?") };
        ui::label_centered(ui, text, BOLD, if self.secret { 17.0 } else { 22.0 }, Rect::new(area.x, d.bottom() + 16.0 * s, area.w, 30.0 * s), c.on_surface);
        if !self.secret {
            let t = l("Pages as apps", "Strony jako aplikacje");
            let w = ui.text.measure(t, BOLD, 14.0 * s) + 66.0 * s;
            let r = Rect::new(area.x + (area.w - w) * 0.5, area.bottom() - 66.0 * s, w, 46.0 * s);
            ui::pill_button(ui, "apps", r, Some(g::APPS), t, false);
            self.hits.add(r, Hit::Apps);
        }
        // The favourites as tiles.
        let n = 4;
        let w = (area.w - 2.0 * PAD * s) / n as f32;
        for (k, m) in self.marks.iter().rev().take(8).enumerate() {
            let b = Rect::new(area.x + PAD * s + (k % n) as f32 * w, d.bottom() + 74.0 * s + (k / n) as f32 * 100.0 * s, w, 92.0 * s);
            let t = Rect::new(b.x + (w - 58.0 * s) * 0.5, b.y, 58.0 * s, 58.0 * s);
            let t = ui::scaled(t, ui.press_scale(&format!("m{k}"), b));
            ui::pane(ui.scene, ui.theme, t, Corners::uniform(20.0 * s), ui.theme.card());
            let first: String = host(&m.url).chars().take(1).flat_map(char::to_uppercase).collect();
            ui::label_centered(ui, &first, BOLD, 22.0, t, c.primary);
            let name = ui::fit(ui, &m.title, REGULAR, 11.5, w - 8.0 * s);
            ui::label_centered(ui, &name, REGULAR, 11.5, Rect::new(b.x, t.bottom() + 6.0 * s, w, 18.0 * s), c.on_surface);
            self.hits.add(b, Hit::Go(m.url.clone()));
        }
    }

    fn paint_tabs(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let n = self.tabs.len();
        let title = if leafy_core::i18n::is_polish() { pocket::plural(n, "karta", "karty", "kart") } else { pocket::plural(n, "tab", "tabs", "tabs") };
        let tools: &[(char, Hit)] = if self.secret { &[] } else { &[(g::DOMINO_MASK, Hit::Private)] };
        pocket::head(ui, &mut self.hits, &mut area, &title, Some(Hit::Leave), tools);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let w = (list.w - 12.0 * s) * 0.5;
        let h = w * 1.36;
        self.scroll.fit(list, n.div_ceil(2) as f32 * (h + 12.0 * s) + 90.0 * s);
        let at = ui.scene.cmds.len();
        for k in 0..n {
            let (url, title, on, shot) = self.tabs[k].clone();
            let r = Rect::new(list.x + (k % 2) as f32 * (w + 12.0 * s), list.y + (k / 2) as f32 * (h + 12.0 * s) - self.scroll.at, w, h);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(22.0 * s), if on { c.primary } else { c.container_high });
            let ink = if on { c.on_primary } else { c.on_surface };
            let pic = Rect::new(r.x + 5.0 * s, r.y + 40.0 * s, r.w - 10.0 * s, r.h - 45.0 * s);
            let corners = Corners { tl: 6.0 * s, tr: 6.0 * s, br: 18.0 * s, bl: 18.0 * s };
            match shot {
                Some(p) => {
                    // As much of the page as fits, from its top.
                    let start = ui.scene.cmds.len();
                    let tall = pic.w * p.height as f32 / p.width as f32;
                    ui.scene.push_image_corners(Rect::new(pic.x, pic.y, pic.w, tall), if tall > pic.h { Corners::uniform(6.0 * s) } else { corners }, p);
                    ui.scene.clip_from(start, pic);
                }
                None => {
                    ui.scene.push_solid_corners(pic, corners, c.container);
                    ui::icon(ui, pic, g::TAB, 34.0, c.on_surface_variant);
                }
            }
            let name = if title.is_empty() { if url.is_empty() { l("New tab", "Nowa karta") } else { host(&url) } } else { &title };
            let t = ui::fit(ui, name, BOLD, 12.5, r.w - 56.0 * s);
            ui::label(ui, &t, BOLD, 12.5, r.x + 14.0 * s, r.y + 20.0 * s, ink, r);
            self.hits.add_in(r, list, Hit::Pick(k));
            let x = Rect::new(r.right() - 38.0 * s, r.y + 2.0 * s, 36.0 * s, 36.0 * s);
            ui::icon(ui, x, g::CLOSE, 17.0, ink);
            self.hits.add_in(x, list, Hit::Close(k));
        }
        ui::clip_page(ui, at, list);
        let r = pocket::fab(ui, area, g::ADD, "");
        self.hits.add(r, Hit::New);
    }

    fn paint_bar(&mut self, ui: &mut Ui, r: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let mid = r.y + r.h * 0.5;
        if let Some((line, found)) = &mut self.find {
            let f = Rect::new(r.x + 10.0 * s, mid - 23.0 * s, r.w - 160.0 * s, 46.0 * s);
            line.paint(ui, "find", f);
            if !found.is_empty() {
                let w = ui.text.measure(found, REGULAR, 12.5 * s);
                ui::label(ui, found, REGULAR, 12.5, f.right() - w - 14.0 * s, mid, c.on_surface_variant, f);
            }
            self.hits.add(f, Hit::Nothing);
            for (i, (ch, hit)) in [(g::EXPAND_LESS, Hit::FindNext(false)), (g::EXPAND_MORE, Hit::FindNext(true)), (g::CLOSE, Hit::FindEnd)].into_iter().enumerate() {
                let b = Rect::new(f.right() + 6.0 * s + i as f32 * 47.0 * s, mid - 21.0 * s, 42.0 * s, 42.0 * s);
                ui::icon_button(ui, &format!("find{i}"), b, ch, false, true);
                self.hits.add(b, hit);
            }
            return;
        }
        if self.typing {
            let f = Rect::new(r.x + 10.0 * s, mid - 24.0 * s, r.w - 20.0 * s, 48.0 * s);
            self.address.paint(ui, "address", f);
            self.hits.add(f, Hit::Field);
            return;
        }
        let has = !self.page.url.is_empty();
        let mut x = r.x + 10.0 * s;
        let mut right = r.right() - 10.0 * s;
        if has {
            let b = Rect::new(x, mid - 21.0 * s, 42.0 * s, 42.0 * s);
            ui::icon_button(ui, "back", b, g::ARROW_BACK, false, self.page.back);
            self.hits.add(b, Hit::Back);
            x = b.right() + 6.0 * s;
        }
        let b = Rect::new(right - 42.0 * s, mid - 21.0 * s, 42.0 * s, 42.0 * s);
        ui::icon_button(ui, "menu", b, g::MORE_VERT, false, true);
        self.hits.add(b, Hit::Menu);
        right = b.x - 6.0 * s;
        // The number of tabs, in a tab.
        let b = Rect::new(right - 42.0 * s, mid - 21.0 * s, 42.0 * s, 42.0 * s);
        ui::icon_button(ui, "tabs", b, ' ', false, true);
        let q = Rect::new(b.x + 11.0 * s, b.y + 11.0 * s, 20.0 * s, 20.0 * s);
        let inner = Rect::new(q.x + 2.0 * s, q.y + 2.0 * s, q.w - 4.0 * s, q.h - 4.0 * s);
        ui.scene.push_ring_corners(q, Corners::uniform(6.0 * s), inner, Corners::uniform(4.0 * s), c.on_surface);
        ui::label_centered(ui, &self.page.tabs.max(1).min(99).to_string(), BOLD, 10.5, q, c.on_surface);
        self.hits.add(b, Hit::Tabs);
        right = b.x - 6.0 * s;
        let f = Rect::new(x, mid - 23.0 * s, right - x, 46.0 * s);
        ui::pane(ui.scene, ui.theme, f, Corners::uniform(f.h * 0.5), ui.theme.control());
        // How far it has loaded: the field fills up.
        let going = has && self.page.progress < 100;
        let k = ui.fx.mix("load", if going { self.page.progress as f32 / 100.0 } else { 1.0 });
        let a = ui.fx.mix("loading", going as u8 as f32);
        if a > 0.01 {
            ui.scene.push_solid(Rect::new(f.x, f.y, (f.w * k).max(f.h), f.h), f.h * 0.5, c.primary.with_alpha(0.28 * a));
        }
        self.hits.add(f, Hit::Field);
        if has {
            let ch = if self.secret { g::DOMINO_MASK } else if self.page.safe { g::LOCK } else { g::LOCK_OPEN };
            ui::icon(ui, Rect::new(f.x + 8.0 * s, f.y, 30.0 * s, f.h), ch, 16.0, if self.page.safe { c.on_surface_variant } else { c.error });
            let t = ui::fit(ui, host(&self.page.url), BOLD, 14.5, f.w - 84.0 * s);
            ui::label(ui, &t, BOLD, 14.5, f.x + 40.0 * s, mid, c.on_surface, f);
            let b = Rect::new(f.right() - 44.0 * s, f.y, 44.0 * s, f.h);
            ui::icon(ui, b, if going { g::CLOSE } else { g::REFRESH }, 19.0, c.on_surface_variant);
            self.hits.add(b, Hit::Reload);
        } else {
            ui::icon(ui, Rect::new(f.x + 8.0 * s, f.y, 32.0 * s, f.h), g::SEARCH, 19.0, c.on_surface_variant);
            let t = ui::fit(ui, l("Search or type an address", "Szukaj albo wpisz adres"), REGULAR, 14.5, f.w - 56.0 * s);
            ui::label(ui, &t, REGULAR, 14.5, f.x + 44.0 * s, mid, c.on_surface_variant, f);
        }
    }
}

impl App for Browser {
    fn app_id(&self) -> &'static str {
        "leafy-browser"
    }
    fn title(&self) -> String {
        l("Browser", "Przeglądarka").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        self.hits.clear();
        let (w, h) = ui.scene.size;
        let fill = ui.theme.roles.container.with_alpha(ui.theme.glass_coverage());
        let away = self.hide && self.view == View::Page && !self.typing && self.find.is_none() && !self.page.url.is_empty();
        self.gone += (away as u8 as f32 - self.gone) * 0.3;
        if (self.gone - away as u8 as f32).abs() < 0.01 {
            self.gone = away as u8 as f32;
        }
        let bar_h = 62.0 * s;
        let bar = Rect::new(area.x, area.bottom() - bar_h * (1.0 - self.gone), area.w, bar_h);
        let web = Rect::new(area.x, area.y, area.w, area.h - if away { 0.0 } else { bar_h });
        let live = self.view == View::Page && !self.typing && !self.page.url.is_empty();
        // The page takes fingers only where nothing of ours is over it.
        let free = live && self.ask.is_none();
        let at = (web.x as i32, web.y as i32, web.right() as i32, web.bottom() as i32, free);
        if at != self.placed && (live || at.4 != self.placed.4) {
            self.placed = at;
            sys::part("place", &format!("{} {} {} {} {}", at.0, at.1, at.2, at.3, free as u8));
        }
        let ground = (fill.a as u32) << 24 | (fill.r as u32) << 16 | (fill.g as u32) << 8 | fill.b as u32;
        if ground != self.ground {
            self.ground = ground;
            sys::part("ground", &format!("{ground:x}"));
        }
        if !live {
            ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, if self.page.url.is_empty() { fill } else { fill.with_alpha(1.0) });
        } else {
            // Around the page, as thick glass.
            for r in [Rect::new(0.0, 0.0, w, web.y), Rect::new(0.0, web.bottom(), w, h - web.bottom()), Rect::new(0.0, web.y, web.x, web.h), Rect::new(web.right(), web.y, w - web.right(), web.h)] {
                ui.scene.push_solid(r, 0.0, fill);
            }
        }
        let mut page = area;
        page.h -= bar_h;
        let start = ui.scene.cmds.len();
        match self.view {
            View::Tabs => self.paint_tabs(ui, area),
            View::Apps => self.paint_apps(ui, area),
            View::Marks | View::Past => {
                let title = if self.view == View::Marks { l("Bookmarks", "Zakładki") } else { l("History", "Historia") };
                let mut a = area;
                pocket::head(ui, &mut self.hits, &mut a, title, Some(Hit::Leave), &[]);
                let list = Rect::new(a.x + PAD * s, a.y, a.w - 2.0 * PAD * s, a.h);
                let rows = self.rows();
                if rows.is_empty() {
                    pocket::empty(ui, list, if self.view == View::Marks { g::BOOKMARK } else { g::HISTORY }, l("Nothing here yet", "Jeszcze nic tu nie ma"), "");
                }
                self.paint_rows(ui, list, &rows);
            }
            View::Page if self.typing => {
                let rows = self.rows();
                let tall = (rows.len() as f32 * 63.0 * s + 10.0 * s).min(page.h - 10.0 * s);
                // Next to the field, right above it.
                let list = Rect::new(page.x + PAD * s, page.bottom() - tall, page.w - 2.0 * PAD * s, tall);
                self.paint_rows(ui, list, &rows);
            }
            View::Page if !live => self.paint_start(ui, page),
            _ => {}
        }
        self.slide.apply(ui, start);
        if self.view == View::Page && self.gone < 1.0 {
            self.paint_bar(ui, bar);
        }
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => {
                    self.ask = None;
                    // A page that waits for leave gets a no.
                    sys::part("grant", "0");
                }
                Answer::This(t) => {
                    self.ask = None;
                    self.answer(t);
                }
            }
            return;
        }
        if (self.view != View::Page || self.typing) && self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => match self.hits.at(*x, *y) {
                Some(Hit::Row(i)) => self.act(Hit::RowMenu(i)),
                Some(Hit::Field) if !self.typing && !self.page.url.is_empty() => {
                    let u = self.page.url.clone();
                    self.ask = Some(Ask::new(host(&u).to_string(), u.clone(), vec![(g::CONTENT_COPY, l("Copy the address", "Kopiuj adres").into(), Act::Do("copy", u.clone())), (g::SHARE, l("Share", "Udostępnij").into(), Act::Do("share", u))]));
                }
                _ => {}
            },
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.typing {
                    self.address.press(cx, *x, *y);
                    if self.pressed == Some(Hit::Field) {
                        cx.cursor = Cursor::Text;
                    }
                }
                if let Some((line, _)) = &mut self.find {
                    if line.press(cx, *x, *y) {
                        cx.cursor = Cursor::Text;
                    }
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if (self.view != View::Page || self.typing) && self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                } else if self.typing && was.is_none() {
                    self.back();
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if self.typing => {
                if k.sym == sym::RETURN {
                    let t = self.address.text().to_string();
                    self.go(&t);
                } else {
                    self.address.key(cx, k);
                    self.scroll.at = 0.0;
                }
            }
            Ev::Key(k) => {
                if let Some((line, _)) = &mut self.find {
                    if k.sym == sym::RETURN {
                        sys::part("next", "1");
                    } else if line.key(cx, k) {
                        sys::part("find", line.text());
                    }
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving) || self.gone > 0.0 && self.gone < 1.0
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        let f: Vec<&str> = arg.split('\t').collect();
        match verb {
            "page" => {
                let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                if f.len() < 8 {
                    self.page = Page::default();
                } else {
                    let same = host(&self.page.url) == host(f[0]);
                    self.page = Page { url: f[0].into(), title: f[1].into(), progress: n(2), back: n(3) == 1, forward: n(4) == 1, safe: n(5) == 1, blocked: n(6), tabs: n(7) as usize };
                    if !same {
                        self.hide = false;
                    }
                }
            }
            "seen" if !self.secret && f.len() > 1 && f[0].starts_with("http") => {
                self.past.retain(|p| p.url != f[0]);
                self.past.push(Site { url: f[0].into(), title: f[1].into(), at: pocket::now_ms() });
                let n = self.past.len();
                if n > 3000 {
                    self.past.drain(..n - 3000);
                }
                self.save("past", &self.past);
            }
            "scroll" => {
                let v: Vec<i32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                if let [by, at] = v[..] {
                    if by > 12 && at > 200 {
                        self.hide = true;
                    } else if by < -12 || at < 40 {
                        self.hide = false;
                    }
                }
            }
            "shots" if self.view == View::Tabs => self.list_tabs(),
            "sites" => {
                self.putting = None;
                self.list_sites();
            }
            "found" => {
                if let Some((_, t)) = &mut self.find {
                    *t = arg.replace(' ', " / ");
                }
            }
            "link" | "image" => {
                let u = arg.to_string();
                let mut rows = vec![(g::TAB, l("Open in a new tab", "Otwórz w nowej karcie").to_string(), Act::Do("new", u.clone()))];
                if verb == "link" {
                    rows.push((g::QUEUE_MUSIC, l("Open in the background", "Otwórz w tle").into(), Act::Do("behind", u.clone())));
                    if !self.secret {
                        rows.push((g::DOMINO_MASK, l("Open privately", "Otwórz prywatnie").into(), Act::Do("private", u.clone())));
                    }
                }
                rows.push((g::CONTENT_COPY, l("Copy the address", "Kopiuj adres").into(), Act::Do("copy", u.clone())));
                rows.push((g::SHARE, l("Share", "Udostępnij").into(), Act::Do("share", u.clone())));
                rows.push((g::DOWNLOAD, l("Download", "Pobierz").into(), Act::Do("download", format!("{u}\t"))));
                self.ask = Some(Ask::new(host(&u).to_string(), u, rows));
            }
            "file" if f.len() > 2 => {
                let size: i64 = f[2].parse().unwrap_or(0);
                let about = if size > 0 { format!("{} · {}", pocket::size(size), host(f[0])) } else { host(f[0]).to_string() };
                self.ask = Some(Ask::new(f[1], about, vec![(g::DOWNLOAD, l("Download", "Pobierz").into(), Act::Do("download", format!("{}\t{}", f[0], f[1])))]));
            }
            "asks" if f.len() > 1 => {
                let what = if f[1] == "place" {
                    l("wants to know where you are", "chce wiedzieć, gdzie jesteś")
                } else if f[1].contains("VIDEO") {
                    l("wants to use the camera", "chce użyć aparatu")
                } else if f[1].contains("AUDIO") {
                    l("wants to use the microphone", "chce użyć mikrofonu")
                } else {
                    l("wants to play protected media", "chce odtworzyć chronione media")
                };
                self.ask = Some(Ask::new(f[0], what, vec![(g::CHECK, l("Allow", "Zezwól").into(), Act::Do("grant", "1".into())), (g::CLOSE, l("Don't allow", "Nie zezwalaj").into(), Act::Do("grant", "0".into()))]));
            }
            "plain" => self.ask = Some(Ask::new(l("This page has no secure connection", "Ta strona nie ma bezpiecznego połączenia"), host(arg).to_string(), vec![(g::LOCK_OPEN, l("Open it anyway", "Otwórz mimo to").into(), Act::Do("plain", arg.into()))])),
            "unsafe" => self.ask = Some(Ask::new(l("The connection is not safe", "Połączenie nie jest bezpieczne"), format!("{}: {}", host(arg), l("its certificate is wrong, so the page was not opened", "certyfikat jest nieprawidłowy, więc strona nie została otwarta")), vec![(g::CHECK, l("All right", "Dobrze").into(), Act::None)])),
            "open" => {
                if let Some(u) = arg.strip_prefix("go ") {
                    match u.strip_prefix('?') {
                        Some(q) => {
                            sys::part("new", "");
                            self.go(q);
                        }
                        None => {
                            self.view = View::Page;
                            sys::part("new", u);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_words() {
        assert_eq!(target("github.com/Yum1ou", 0), "https://github.com/Yum1ou");
        assert_eq!(target("192.168.1.1:80", 0), "https://192.168.1.1:80");
        assert!(target("3.14", 0).contains("duckduckgo"));
        assert!(target("jak upiec chleb", 0).ends_with("jak%20upiec%20chleb"));
        assert_eq!(host("https://www.wikipedia.org/wiki/A"), "wikipedia.org");
    }
}
