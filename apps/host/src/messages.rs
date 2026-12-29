//! Messages: SMS and MMS as conversations.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::people::{self, Faces, Person};
use crate::pocket::{self, l, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::textedit::{clipboard_set, TextEdit};
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Default, Debug, PartialEq)]
struct Thread {
    id: String,
    numbers: Vec<String>,
    names: Vec<String>,
    person: String,
    words: String,
    at: i64,
    unread: usize,
}

impl Thread {
    fn title(&self) -> String {
        if self.names.len() == 1 && self.names[0] == self.numbers[0] { people::pretty(&self.names[0]) } else { self.names.join(", ") }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Msg {
    id: String,
    mine: bool,
    at: i64,
    /// 0 fine, 1 on its way, 2 failed, 3 to be fetched.
    state: i32,
    who: String,
    text: String,
    pic: String,
}

#[derive(Clone, PartialEq, Debug)]
enum Page {
    List,
    Chat,
    New,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Allow,
    BeTheApp,
    Back,
    New,
    Find,
    Thread(usize),
    To(String),
    Msg(usize),
    Copy(String),
    Link(String),
    Compose,
    Send,
    Attach,
    NoPicture,
    Call,
    Menu,
    Bottom,
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Copy(String),
    Share(String),
    Drop(String),
    Again(String),
    Pin(String),
    Read(String),
    DropThread(String),
    Block(String),
    Contact(String),
    Select(usize),
}

struct Laid {
    lines: Vec<String>,
    w: f32,
    h: f32,
    pic: Option<(f32, f32)>,
    code: String,
}

pub struct Messages {
    ready: bool,
    default: bool,
    threads: Vec<Thread>,
    people: Vec<Person>,
    loading: Option<Receiver<(Vec<Thread>, Vec<Person>)>>,
    again: bool,
    faces: Faces,
    page: Page,
    slide: Slide,
    open: Thread,
    msgs: Vec<Msg>,
    laid: Vec<Laid>,
    laid_for: f32,
    pics: HashMap<String, Option<Arc<Image>>>,
    given: Option<Arc<Image>>,
    /// Drafts by conversation.
    drafts: HashMap<String, String>,
    compose: TextEdit,
    typing: bool,
    compose_at: Rect,
    find: Line,
    to: Line,
    pinned: Vec<String>,
    scroll: [Scroll; 3],
    follow: bool,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

fn pins() -> PathBuf {
    leafy_core::paths::data_dir().join("pinned")
}

fn load() -> (Vec<Thread>, Vec<Person>) {
    let threads = sys::part("threads", "")
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let list = |s: &str| s.split(',').filter(|v| !v.is_empty()).map(str::to_string).collect::<Vec<_>>();
            (f.len() > 6 && !f[1].is_empty()).then(|| Thread { id: f[0].into(), numbers: list(f[1]), names: list(f[2]), person: f[3].into(), words: f[4].replace('\u{2028}', " "), at: f[5].parse().unwrap_or(0), unread: f[6].parse().unwrap_or(0) })
        })
        .collect();
    (threads, people::parse(&sys::part("people", "")))
}

/// A code worth copying, as the notification finds it.
fn code(text: &str) -> String {
    let low = text.to_lowercase();
    if !["kod", "code", "hasło", "haslo", "otp", "pin", "token", "verif", "weryf", "autoryz", "potwierd"].iter().any(|w| low.contains(w)) {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], ' ' | '-') && i - from == 3 && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            i += 1;
        }
        let run: String = chars[from..i].iter().filter(|c| c.is_ascii_digit()).collect();
        let before = from.checked_sub(1).map(|b| chars[b]);
        let money = matches!(chars.get(i), Some('.' | ',')) && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if (4..=8).contains(&run.len()) && !matches!(before, Some('+' | '.' | ',' | '/')) && !money {
            return run;
        }
    }
    String::new()
}

fn link(text: &str) -> Option<String> {
    text.split_whitespace().find(|w| w.starts_with("https://") || w.starts_with("http://")).map(|w| w.trim_end_matches(['.', ',', ')', '!', '?']).to_string())
}

/// Nothing but a few emoji: shown big.
fn big(text: &str) -> bool {
    let n = text.chars().filter(|c| !leafy_render::emoji::joins(*c)).count();
    (1..=3).contains(&n) && text.chars().all(|c| leafy_render::emoji::joins(c) || leafy_render::emoji::is_picture(c, Some('\u{fe0f}')) && !c.is_alphanumeric())
}

impl Messages {
    pub fn new(at: Option<PathBuf>) -> Messages {
        let mut compose = TextEdit::new("", true);
        compose.wrap = true;
        let mut m = Messages {
            ready: !sys::part("ready", "").is_empty(),
            default: !sys::part("role", "").is_empty(),
            threads: Vec::new(),
            people: Vec::new(),
            loading: None,
            again: false,
            faces: Faces::default(),
            page: Page::List,
            slide: Slide::default(),
            open: Thread::default(),
            msgs: Vec::new(),
            laid: Vec::new(),
            laid_for: 0.0,
            pics: HashMap::new(),
            given: None,
            drafts: HashMap::new(),
            compose,
            typing: false,
            compose_at: Rect::default(),
            find: Line::new("", l("Search messages", "Szukaj w wiadomościach"), g::SEARCH),
            to: Line::new("", l("Name or number", "Imię albo numer"), g::PERSON),
            pinned: std::fs::read_to_string(pins()).unwrap_or_default().lines().map(str::to_string).collect(),
            scroll: Default::default(),
            follow: true,
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        if m.ready {
            m.reload();
        }
        if let Some(at) = at.and_then(|a| a.to_str().map(str::to_string)) {
            m.told(&format!("open\n{at}"));
        }
        m
    }

    fn reload(&mut self) {
        if self.loading.is_some() {
            self.again = true;
            return;
        }
        self.loading = Some(crate::kit::background(load));
    }

    fn sort(&mut self) {
        let pinned = &self.pinned;
        self.threads.sort_by_key(|t| (!pinned.contains(&t.id), -t.at));
    }

    fn read_chat(&mut self) {
        let msgs: Vec<Msg> = sys::part("thread", &self.open.id)
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 6).then(|| Msg { id: f[0].into(), mine: f[1] == "1", at: f[2].parse().unwrap_or(0), state: f[3].parse().unwrap_or(0), who: f[4].into(), text: f[5].replace('\u{2028}', "\n"), pic: f[6].into() })
            })
            .collect();
        if msgs != self.msgs {
            self.msgs = msgs;
            self.laid.clear();
        }
    }

    fn enter(&mut self, t: Thread) {
        self.keep_draft();
        sys::part("shown", &t.id);
        self.compose.set(self.drafts.get(&t.id).map(String::as_str).unwrap_or(""));
        self.open = t;
        self.msgs.clear();
        self.laid.clear();
        self.read_chat();
        self.follow = true;
        self.typing = false;
        self.scroll[1] = Scroll::default();
        self.page = Page::Chat;
        self.slide.moved(true);
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == self.open.id) {
            t.unread = 0;
        }
    }

    fn keep_draft(&mut self) {
        if self.page == Page::Chat {
            let text = self.compose.text.trim().to_string();
            if text.is_empty() {
                self.drafts.remove(&self.open.id);
            } else {
                self.drafts.insert(self.open.id.clone(), text);
            }
        }
    }

    /// The conversation with these numbers, new or not.
    fn write_to(&mut self, numbers: Vec<String>, text: &str) {
        let numbers: Vec<String> = numbers.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        if numbers.is_empty() {
            return;
        }
        let id = sys::part("id", &numbers.join("\n"));
        if id.is_empty() {
            return;
        }
        let t = self.threads.iter().find(|t| t.id == id).cloned().unwrap_or_else(|| {
            let who = |n: &String| self.people.iter().find(|p| p.numbers.iter().any(|m| people::digits(&m.value) == people::digits(n)));
            Thread { id, names: numbers.iter().map(|n| who(n).map_or(n.clone(), |p| p.name.clone())).collect(), person: numbers.first().and_then(who).map(|p| p.id.clone()).unwrap_or_default(), numbers, ..Default::default() }
        });
        self.enter(t);
        if !text.is_empty() {
            self.compose.set(text);
        }
        self.typing = true;
    }

    fn send(&mut self) {
        let text = self.compose.text.trim().to_string();
        if text.is_empty() && self.given.is_none() {
            return;
        }
        let arg = format!("{}\n{}\n{text}", self.open.id, self.open.numbers.join(","));
        sys::part(if self.given.take().is_some() { "send_picture" } else { "send" }, &arg);
        self.compose.set("");
        self.drafts.remove(&self.open.id);
        self.follow = true;
        self.read_chat();
    }

    fn back(&mut self) {
        match self.page {
            Page::List => {
                self.find.focused = false;
                self.find.edit.set("");
            }
            _ => {
                self.keep_draft();
                sys::part("shown", "");
                if self.given.take().is_some() {
                    sys::part("nopicture", "");
                }
                self.page = Page::List;
                self.slide.moved(false);
                self.reload();
            }
        }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Allow => drop(sys::part("ready", "ask")),
            Hit::BeTheApp => drop(sys::part("role", "ask")),
            Hit::Back => self.back(),
            Hit::New => {
                self.to.edit.set("");
                self.to.focused = true;
                self.page = Page::New;
                self.slide.moved(true);
                sys::call_bool("setKeyboard", true);
            }
            Hit::Thread(i) => {
                if let Some(t) = self.threads.get(i).cloned() {
                    self.enter(t);
                }
            }
            Hit::To(n) => self.write_to(vec![n], ""),
            Hit::Msg(i) => match self.msgs.get(i) {
                Some(m) if m.state == 3 => drop(sys::part("fetch", &m.id)),
                Some(m) if m.state == 2 => self.message_menu(i),
                Some(m) if !m.pic.is_empty() => drop(sys::part("view", &m.pic)),
                _ => {}
            },
            Hit::Copy(c) => clipboard_set(&c),
            Hit::Link(u) => drop(sys::part("link", &u)),
            Hit::Send => self.send(),
            Hit::Attach => drop(sys::part("pick", "")),
            Hit::NoPicture => {
                self.given = None;
                sys::part("nopicture", "");
            }
            Hit::Call => drop(sys::part("call", &self.open.numbers[0])),
            Hit::Menu => {
                let i = self.threads.iter().position(|t| t.id == self.open.id);
                if let Some(i) = i {
                    self.thread_menu(i);
                }
            }
            Hit::Bottom => self.follow = true,
            Hit::Find | Hit::Compose => {}
        }
    }

    fn thread_menu(&mut self, i: usize) {
        let t = self.threads[i].clone();
        let mut rows = vec![(g::BOOKMARK, if self.pinned.contains(&t.id) { l("Unpin", "Odepnij") } else { l("Pin at the top", "Przypnij u góry") }.to_string(), Act::Pin(t.id.clone()))];
        if t.unread > 0 {
            rows.push((g::CHECK, l("Mark as read", "Oznacz jako przeczytane").into(), Act::Read(t.id.clone())));
        }
        if t.numbers.len() == 1 {
            if t.person.is_empty() {
                rows.push((g::PERSON_ADD, l("Add to contacts", "Dodaj do kontaktów").into(), Act::Contact(t.numbers[0].clone())));
            }
            rows.push((g::BLOCK, l("Block the number", "Zablokuj numer").into(), Act::Block(t.numbers[0].clone())));
        }
        rows.push((g::DELETE, l("Delete the conversation", "Usuń rozmowę").into(), Act::DropThread(t.id.clone())));
        self.ask = Some(Ask::new(t.title(), "", rows));
    }

    fn message_menu(&mut self, i: usize) {
        let Some(m) = self.msgs.get(i).cloned() else { return };
        let mut rows = Vec::new();
        if m.state == 2 && m.id.starts_with('s') {
            rows.push((g::REFRESH, l("Send again", "Wyślij ponownie").to_string(), Act::Again(m.id.clone())));
        }
        if !m.text.is_empty() {
            rows.push((g::CONTENT_COPY, l("Copy", "Kopiuj").into(), Act::Copy(m.text.clone())));
            rows.push((g::EDIT, l("Take a part of it", "Weź fragment").into(), Act::Select(i)));
            rows.push((g::SHARE, l("Share", "Udostępnij").into(), Act::Share(m.text.clone())));
        }
        rows.push((g::DELETE, l("Delete", "Usuń").into(), Act::Drop(m.id.clone())));
        let d = format!("{}, {}", pocket::day_name(m.at), pocket::hm(m.at));
        self.ask = Some(Ask::new("", d, rows));
    }

    fn done(&mut self, a: Act) {
        match a {
            Act::Copy(t) => clipboard_set(&t),
            Act::Share(t) => drop(sys::part("share", &t)),
            Act::Select(i) => {
                if let Some(m) = self.msgs.get(i) {
                    self.compose.set(&m.text.clone());
                    self.compose.select_all();
                    self.typing = true;
                }
            }
            Act::Drop(id) => {
                sys::part("drop", &id);
                self.read_chat();
            }
            Act::Again(id) => {
                sys::part("again", &id);
                self.read_chat();
            }
            Act::Pin(id) => {
                if self.pinned.contains(&id) {
                    self.pinned.retain(|p| *p != id);
                } else {
                    self.pinned.push(id);
                }
                let _ = std::fs::create_dir_all(leafy_core::paths::data_dir());
                let _ = std::fs::write(pins(), self.pinned.join("\n"));
                self.sort();
            }
            Act::Read(id) => {
                sys::part("read", &id);
                self.reload();
            }
            Act::DropThread(id) => {
                sys::part("drop_thread", &id);
                self.threads.retain(|t| t.id != id);
                if self.page == Page::Chat {
                    self.compose.set("");
                    self.back();
                }
            }
            Act::Block(n) => drop(sys::part("block", &n)),
            Act::Contact(n) => drop(sys::part("contact", &n)),
        }
    }

    // -------------------------------------------------------------- paint

    fn paint_list(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Messages", "Wiadomości"), None, &[]);
        if !self.default {
            let r = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 46.0 * s);
            ui::pill_button(ui, "default", r, Some(g::CHAT), l("Use for messages", "Używaj do wiadomości"), true);
            self.hits.add(r, Hit::BeTheApp);
            area.y += 56.0 * s;
            area.h -= 56.0 * s;
        }
        let search = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 48.0 * s);
        self.find.paint(ui, "find", search);
        self.hits.add(search, Hit::Find);
        let list = Rect::new(search.x, search.bottom() + 12.0 * s, search.w, area.bottom() - search.bottom() - 12.0 * s);
        let want = pocket::plain(self.find.text());
        let shown: Vec<usize> = (0..self.threads.len())
            .filter(|i| {
                let t = &self.threads[*i];
                want.is_empty() || pocket::plain(&t.title()).contains(&want) || pocket::plain(&t.words).contains(&want) || t.numbers.iter().any(|n| people::digits(n).contains(&want))
            })
            .collect();
        if shown.is_empty() && self.loading.is_none() {
            pocket::empty(ui, list, g::FORUM, if want.is_empty() { l("Conversations will be here", "Tu będą rozmowy") } else { l("Nothing found", "Nic nie znaleziono") }, "");
        }
        let (row, gap) = (76.0 * s, 3.0 * s);
        self.scroll[0].fit(list, shown.len() as f32 * (row + gap) + 90.0 * s);
        let start = ui.scene.cmds.len();
        let n = shown.len();
        for (k, i) in shown.into_iter().enumerate() {
            let r = Rect::new(list.x, list.y + k as f32 * (row + gap) - self.scroll[0].at, list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let t = self.threads[i].clone();
            let new = t.unread > 0;
            let ink = pocket::plate(ui, &format!("t{}", t.id), r, ui::row_corners(k, n, ui.theme.r(24.0) * s, 5.0 * s), false);
            let f = Rect::new(r.x + 13.0 * s, r.y + 13.0 * s, 50.0 * s, 50.0 * s);
            let photo = self.faces.get(&t.person);
            let known = t.names != t.numbers;
            if t.numbers.len() > 1 {
                ui.scene.push_solid(f, f.w * 0.5, c.primary_container);
                ui::icon(ui, f, g::GROUP, 25.0, c.on_primary_container);
            } else {
                pocket::face(ui, f, if known { &t.names[0] } else { "" }, photo);
            }
            let when = pocket::when(t.at);
            let ww = crate::kit::text_width(ui, &when, REGULAR, 12.5);
            let wx = r.right() - 14.0 * s - ww;
            ui::label(ui, &when, if new { BOLD } else { REGULAR }, 12.5, wx, r.y + row * 0.5 - 11.0 * s, if new { c.primary } else { c.on_surface_variant }, list);
            let x = f.right() + 14.0 * s;
            let font = if new { BOLD } else { REGULAR };
            let title = ui::fit(ui, &t.title(), font, 16.0, wx - x - 8.0 * s);
            ui::label(ui, &title, font, 16.0, x, r.y + row * 0.5 - 11.0 * s, ink, list);
            let mut right = r.right() - 14.0 * s;
            if new {
                let text = t.unread.to_string();
                let w = (crate::kit::text_width(ui, &text, BOLD, 12.0) + 12.0 * s).max(20.0 * s);
                let b = Rect::new(right - w, r.y + row * 0.5 + 2.0 * s, w, 20.0 * s);
                ui.scene.push_solid(b, 10.0 * s, c.primary);
                ui::label_centered(ui, &text, BOLD, 12.0, b, c.on_primary);
                right = b.x - 8.0 * s;
            } else if self.pinned.contains(&t.id) {
                ui::icon(ui, Rect::new(right - 16.0 * s, r.y + row * 0.5 + 3.0 * s, 16.0 * s, 16.0 * s), g::BOOKMARK, 14.0, c.on_surface_variant);
                right -= 24.0 * s;
            }
            let (words, tint) = match self.drafts.get(&t.id) {
                Some(d) => (format!("{} {d}", l("Draft:", "Szkic:")), c.primary),
                None => (t.words.clone(), if new { ink } else { c.on_surface_variant }),
            };
            let words = ui::fit(ui, &words, font, 14.0, right - x);
            ui::label(ui, &words, font, 14.0, x, r.y + row * 0.5 + 12.0 * s, tint, list);
            self.hits.add_in(r, list, Hit::Thread(i));
        }
        ui::clip_page(ui, start, list);
        self.scroll[0].bar(ui);
        let r = pocket::fab(ui, area, g::CHAT, l("Write", "Napisz"));
        self.hits.add(r, Hit::New);
    }

    fn paint_new(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        pocket::head(ui, &mut self.hits, &mut area, l("New message", "Nowa wiadomość"), Some(Hit::Back), &[]);
        let to = Rect::new(area.x + PAD * s, area.y + 4.0 * s, area.w - 2.0 * PAD * s, 52.0 * s);
        self.to.paint(ui, "to", to);
        self.hits.add(to, Hit::Find);
        let list = Rect::new(to.x, to.bottom() + 12.0 * s, to.w, area.bottom() - to.bottom() - 12.0 * s);
        let want = pocket::plain(self.to.text());
        let mut rows: Vec<(String, String, String, String)> = Vec::new();
        let typed = people::digits(self.to.text());
        if typed.len() >= 3 && typed.len() == self.to.text().replace([' ', '-'], "").len() {
            rows.push((String::new(), people::pretty(&typed), l("Write to this number", "Napisz na ten numer").into(), typed.clone()));
        }
        for p in &self.people {
            if want.is_empty() || p.plain.contains(&want) || !typed.is_empty() && p.numbers.iter().any(|n| people::digits(&n.value).contains(&typed)) {
                rows.extend(p.numbers.iter().map(|n| (if p.photo { p.id.clone() } else { "-".into() }, p.name.clone(), format!("{} · {}", people::pretty(&n.value), n.label), n.value.clone())));
            }
        }
        let (row, gap) = (62.0 * s, 3.0 * s);
        self.scroll[2].fit(list, rows.len() as f32 * (row + gap) + 20.0 * s);
        let start = ui.scene.cmds.len();
        let n = rows.len();
        for (i, (id, name, under, number)) in rows.into_iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as f32 * (row + gap) - self.scroll[2].at, list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let ink = pocket::plate(ui, &format!("to{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let f = Rect::new(r.x + 12.0 * s, r.y + 10.0 * s, 42.0 * s, 42.0 * s);
            let photo = if id == "-" { None } else { self.faces.get(&id) };
            pocket::face(ui, f, if id.is_empty() { "" } else { &name }, photo);
            pocket::two(ui, r, f.right() + 14.0 * s, r.right() - 12.0 * s, &name, &under, ink, false, list);
            self.hits.add_in(r, list, Hit::To(number));
        }
        ui::clip_page(ui, start, list);
        self.scroll[2].bar(ui);
    }

    fn lay(&mut self, ui: &Ui, wide: f32) {
        if self.laid.len() == self.msgs.len() && (self.laid_for - wide).abs() < 0.5 {
            return;
        }
        let s = ui.scale;
        self.laid_for = wide;
        self.laid = self
            .msgs
            .iter()
            .map(|m| {
                let px = if big(&m.text) { 38.0 } else { 15.5 };
                let step = px * 1.38 * s;
                let text = if m.state == 3 { l("Tap to fetch the picture", "Dotknij, aby pobrać obraz") } else { &m.text };
                let lines: Vec<String> = text.lines().flat_map(|p| if p.trim().is_empty() { vec![String::new()] } else { leafy_shell::notify::wrap_lines(ui.text, p, REGULAR, px * s, wide - 28.0 * s, 0) }).collect();
                let pic = (!m.pic.is_empty()).then(|| {
                    let img = self.pics.entry(m.pic.clone()).or_insert_with(|| sys::part_image("part", &m.pic).map(Arc::new));
                    let (iw, ih) = img.as_ref().map_or((4.0, 3.0), |i| (i.width as f32, i.height as f32));
                    let k = (wide / iw).min(320.0 * s / ih);
                    (iw * k, ih * k)
                });
                let tw = lines.iter().map(|t| ui.text.measure(t, REGULAR, px * s)).fold(0.0, f32::max);
                let th = if lines.is_empty() { 0.0 } else { lines.len() as f32 * step + 18.0 * s };
                Laid { w: pic.map_or(tw + 28.0 * s, |p| p.0.max(if lines.is_empty() { 0.0 } else { tw + 28.0 * s })), h: th + pic.map_or(0.0, |p| p.1), lines, pic, code: if m.mine { String::new() } else { code(&m.text) } }
            })
            .collect();
    }

    fn paint_chat(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let one = self.open.numbers.len() == 1;
        let mut tools = Vec::new();
        if one {
            tools.push((g::CALL, Hit::Call));
        }
        if self.threads.iter().any(|t| t.id == self.open.id) {
            tools.push((g::MORE_VERT, Hit::Menu));
        }
        // The face stands in the title's place, the title after it.
        let bar = Rect::new(area.x, area.y, area.w, 60.0 * s);
        pocket::head(ui, &mut self.hits, &mut area, "", Some(Hit::Back), &tools);
        let f = Rect::new(bar.x + 62.0 * s, bar.y + 10.0 * s, 40.0 * s, 40.0 * s);
        let photo = self.faces.get(&self.open.person);
        let known = self.open.names != self.open.numbers;
        pocket::face(ui, f, if known && one { &self.open.names[0] } else { "" }, photo);
        let title = ui::fit(ui, &self.open.title(), BOLD, 18.0, bar.right() - 14.0 * s - tools.len() as f32 * 48.0 * s - f.right() - 12.0 * s);
        ui::label(ui, &title, BOLD, 18.0, f.right() + 12.0 * s, bar.y + 30.0 * s, c.on_surface, bar);

        // What is being written.
        let inside_w = area.w - 2.0 * 12.0 * s - 122.0 * s;
        let line = (16.0 * s * 1.45).round();
        let lines = leafy_shell::notify::wrap_lines(ui.text, &self.compose.text, REGULAR, 16.0 * s, inside_w, 0).len().max(self.compose.text.matches('\n').count() + 1);
        let pic_h = if self.given.is_some() { 96.0 * s } else { 0.0 };
        let field_h = (lines.min(6) as f32 * line + 26.0 * s).max(52.0 * s) + pic_h;
        let field = Rect::new(area.x + 12.0 * s, area.bottom() - field_h - 10.0 * s, area.w - 24.0 * s, field_h);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, field.y - area.y - 8.0 * s);

        let wide = (list.w * 0.8).min(520.0 * s);
        self.lay(ui, wide);
        // How each one sits: near the one before it when it is the same person's.
        let near = |a: &Msg, b: &Msg| a.mine == b.mine && a.who == b.who && (b.at - a.at).abs() < 5 * 60_000;
        let mut tops = Vec::with_capacity(self.msgs.len());
        let mut y = 8.0 * s;
        for (i, m) in self.msgs.iter().enumerate() {
            let day = i == 0 || pocket::day_of(self.msgs[i - 1].at) != pocket::day_of(m.at);
            if day {
                y += 40.0 * s;
            } else {
                y += if near(&self.msgs[i - 1], m) { 3.0 * s } else { 14.0 * s };
            }
            if !one && !m.mine && (day || !near(&self.msgs[i - 1], m)) {
                y += 20.0 * s;
            }
            tops.push((y, day));
            y += self.laid[i].h;
            if !self.laid[i].code.is_empty() {
                y += 44.0 * s;
            }
            let last = i + 1 == self.msgs.len() || !near(m, &self.msgs[i + 1]);
            if last && (i + 1 == self.msgs.len() || m.state != 0) {
                y += 22.0 * s;
            }
        }
        let total = y + 6.0 * s;
        let was = self.scroll[1].at;
        self.scroll[1].fit(list, total);
        let end = (total - list.h).max(0.0);
        if self.follow {
            self.scroll[1].at = end;
        }
        let _ = was;
        if self.msgs.is_empty() {
            pocket::empty(ui, list, g::CHAT, l("Write the first message", "Napisz pierwszą wiadomość"), "");
        }
        let start = ui.scene.cmds.len();
        let up = (list.h - total).max(0.0);
        for i in 0..self.msgs.len() {
            let (top, day) = tops[i];
            let y = list.y + top - self.scroll[1].at + up;
            let m = self.msgs[i].clone();
            let laid = &self.laid[i];
            if y - 44.0 * s > list.bottom() || y + laid.h + 70.0 * s < list.y {
                continue;
            }
            let first = day || !near(&self.msgs[i - 1], &m);
            let last = i + 1 == self.msgs.len() || !near(&m, &self.msgs[i + 1]);
            if day {
                let text = format!("{}, {}", pocket::day_name(m.at), pocket::hm(m.at));
                let extra = if !one && !m.mine { 20.0 * s } else { 0.0 };
                ui::label_centered(ui, &text, REGULAR, 12.5, Rect::new(list.x, y - 34.0 * s - extra, list.w, 24.0 * s), c.on_surface_variant);
            }
            if first && !one && !m.mine {
                ui::label(ui, &m.who, BOLD, 12.5, list.x + 14.0 * s, y - 10.0 * s, c.primary, list);
            }
            let x = if m.mine { list.right() - laid.w } else { list.x };
            let b = Rect::new(x, y, laid.w, laid.h);
            let (r, tight) = ((ui.theme.r(20.0) * s).min(b.h * 0.5), 5.0 * s);
            let (a, z) = (if first { r } else { tight }, if last { r } else { tight });
            let corners = if m.mine { Corners { tl: r, bl: r, tr: a, br: z } } else { Corners { tl: a, bl: z, tr: r, br: r } };
            let (bg, ink) = if m.mine { (c.primary, c.on_primary) } else { (ui.theme.card(), c.on_surface) };
            let lone = big(&m.text) && laid.pic.is_none();
            if !lone && !(laid.lines.is_empty()) || m.state == 3 {
                ui::pane(ui.scene, ui.theme, b, corners, bg.with_alpha(if m.mine && m.state == 1 { 0.6 } else { bg.a as f32 / 255.0 }));
            }
            let mut ty = b.y;
            if let Some((pw, ph)) = laid.pic {
                let p = Rect::new(if m.mine { b.right() - pw } else { b.x }, b.y, pw, ph);
                match self.pics.get(&m.pic).cloned().flatten() {
                    Some(img) => drop(ui.scene.push_image_corners(p, if laid.lines.is_empty() { corners } else { Corners { tl: corners.tl, tr: corners.tr, bl: 0.0, br: 0.0 } }, img)),
                    None => {
                        ui.scene.push_solid_corners(p, corners, c.container_high);
                        ui::icon(ui, p, g::IMAGE, 34.0, c.on_surface_variant);
                    }
                }
                ty += ph;
            }
            let px = if lone { 38.0 } else { 15.5 };
            let step = px * 1.38 * s;
            for (k, t) in laid.lines.iter().enumerate() {
                let mid = ty + 9.0 * s + (k as f32 + 0.5) * step;
                if mid > list.y - step && mid < list.bottom() + step {
                    ui::label(ui, t, REGULAR, px, b.x + 14.0 * s, mid, if lone { c.on_surface } else { ink }, list);
                }
            }
            self.hits.add_in(b, list, match link(&m.text) {
                Some(u) if m.state == 0 => Hit::Link(u),
                _ => Hit::Msg(i),
            });
            let mut under = b.bottom();
            if !laid.code.is_empty() {
                let text = format!("{} {}", l("Copy", "Kopiuj"), laid.code);
                let r = crate::kit::chip(ui, &format!("code{i}"), b.x, under + 7.0 * s, &text, false);
                self.hits.add_in(r, list, Hit::Copy(laid.code.clone()));
                under += 44.0 * s;
            }
            if last && (i + 1 == self.msgs.len() || m.state != 0) {
                let (text, tint) = match m.state {
                    1 => (l("Sending…", "Wysyłanie…").to_string(), c.on_surface_variant),
                    2 => (l("Not sent. Tap it", "Nie wysłano. Dotknij").to_string(), c.error),
                    _ => (pocket::hm(m.at), c.on_surface_variant),
                };
                let w = crate::kit::text_width(ui, &text, REGULAR, 12.0);
                ui::label(ui, &text, REGULAR, 12.0, if m.mine { list.right() - w - 4.0 * s } else { list.x + 4.0 * s }, under + 12.0 * s, tint, list);
            }
        }
        ui::clip_page(ui, start, list);
        self.scroll[1].bar(ui);
        if end - self.scroll[1].at > 240.0 * s {
            let r = Rect::new(area.right() - 60.0 * s, field.y - 56.0 * s, 44.0 * s, 44.0 * s);
            ui.scene.push_shadow_off(r, 2.0 * s, r.w * 0.5, leafy_core::Color::BLACK.with_alpha(0.2), 8.0 * s);
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(r.w * 0.5), c.container_high);
            ui::icon(ui, r, g::EXPAND_MORE, 24.0, c.on_surface);
            self.hits.add(r, Hit::Bottom);
        }

        let radius = (26.0 * s).min(field.h * 0.5);
        ui::pane(ui.scene, ui.theme, field, Corners::uniform(radius), ui.theme.control());
        if let Some(img) = self.given.clone() {
            let k = 78.0 * s / img.height.max(1) as f32;
            let p = Rect::new(field.x + 14.0 * s, field.y + 14.0 * s, (img.width as f32 * k).min(160.0 * s), 78.0 * s);
            ui.scene.push_image(p, 14.0 * s, img);
            let x = Rect::new(p.right() - 14.0 * s, p.y - 8.0 * s, 28.0 * s, 28.0 * s);
            ui::icon_button(ui, "nopic", x, g::CLOSE, false, true);
            self.hits.add(field, Hit::Compose);
            self.hits.add(x, Hit::NoPicture);
        } else {
            self.hits.add(field, Hit::Compose);
        }
        let inside = Rect::new(field.x + 56.0 * s, field.y + pic_h + 13.0 * s, inside_w, field.h - pic_h - 26.0 * s);
        self.compose.paint(inside, REGULAR, 16.0 * s, c.on_surface, l("Message", "Wiadomość"), self.typing, ui.theme, ui.text, ui.quads, ui.scene, s);
        self.compose_at = field;
        let d = 40.0 * s;
        let add = Rect::new(field.x + 7.0 * s, field.bottom() - d - 6.0 * s, d, d);
        ui::icon(ui, add, g::IMAGE, 23.0, c.on_surface_variant);
        self.hits.add(add, Hit::Attach);
        let can = !self.compose.text.trim().is_empty() || self.given.is_some();
        let b = Rect::new(field.right() - d - 14.0 * s, field.bottom() - d - 6.0 * s, d + 8.0 * s, d);
        let k = ui.press_scale("send", b);
        let on = ui.fx.mix("send:can", can as u8 as f32);
        let b2 = ui::scaled(b, k);
        ui::pane(ui.scene, ui.theme, b2, Corners::uniform(b2.h * 0.5), ui.theme.control().mix(c.primary, on));
        ui::icon(ui, b2, g::SEND, 20.0, c.on_surface_variant.mix(c.on_primary, on));
        self.hits.add(b, Hit::Send);
        // Long ones cost more than one message.
        let units: usize = self.compose.text.encode_utf16().count();
        let gsm = self.compose.text.chars().all(|c| c.is_ascii() || "£¥èéùìòÇØøÅåÆæßÉÄÖÑÜ§¿äöñüà€".contains(c));
        let (alone, many) = if gsm { (160, 153) } else { (70, 67) };
        if units > alone * 4 / 5 && self.given.is_none() {
            let n = if units <= alone { 1 } else { units.div_ceil(many) };
            let left = if n == 1 { alone - units } else { n * many - units };
            let text = format!("{left} / {n}");
            let w = crate::kit::text_width(ui, &text, REGULAR, 11.0);
            ui::label(ui, &text, REGULAR, 11.0, b.x + (b.w - w) * 0.5, b.y - 9.0 * s, c.on_surface_variant, area);
        }
    }
}

impl App for Messages {
    fn app_id(&self) -> &'static str {
        "leafy-messages"
    }
    fn title(&self) -> String {
        l("Messages", "Wiadomości").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        self.page != Page::New
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        for f in [&mut self.find, &mut self.to] {
            f.place(Rect::default());
        }
        self.compose_at = Rect::default();
        let start = ui.scene.cmds.len();
        if !self.ready {
            let r = pocket::empty(ui, area, g::CHAT, l("Messages stay on this phone. Allow access to use the app.", "Wiadomości zostają w telefonie. Zezwól na dostęp, żeby używać aplikacji."), l("Allow", "Zezwól"));
            self.hits.add(r, if self.default { Hit::Allow } else { Hit::BeTheApp });
        } else {
            match self.page {
                Page::List => self.paint_list(ui, area),
                Page::New => self.paint_new(ui, area),
                Page::Chat => self.paint_chat(ui, area),
            }
        }
        self.slide.apply(ui, start);
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => self.ask = None,
                Answer::This(t) => {
                    self.ask = None;
                    self.done(t);
                }
            }
            return;
        }
        let which = match self.page {
            Page::List => 0,
            Page::Chat => 1,
            Page::New => 2,
        };
        if self.scroll[which].event(cx, ev) {
            if which == 1 {
                self.follow = false;
            }
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => match self.hits.at(*x, *y) {
                Some(Hit::Thread(i)) => self.thread_menu(i),
                Some(Hit::Msg(i)) => self.message_menu(i),
                Some(Hit::Link(_)) => {
                    // Its bubble: find the message that was drawn there.
                    let i = self.msgs.iter().position(|m| self.hits.at(*x, *y) == link(&m.text).map(Hit::Link));
                    if let Some(i) = i {
                        self.message_menu(i);
                    }
                }
                _ => {}
            },
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                self.find.press(cx, *x, *y);
                self.to.press(cx, *x, *y);
                let here = self.pressed == Some(Hit::Compose);
                // Sending keeps the keyboard where it is.
                self.typing = here || self.typing && self.pressed == Some(Hit::Send);
                if here {
                    self.compose.press(cx.text, *x, *y, cx.shift, false);
                }
                if matches!(self.pressed, Some(Hit::Find | Hit::Compose)) || self.typing {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                self.compose.release();
                let was = self.pressed.take();
                if self.scroll[which].dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Move(x, y) => {
                if self.pressed == Some(Hit::Compose) {
                    self.compose.drag(cx.text, *x, *y);
                }
                if matches!(self.hits.at(*x, *y), Some(Hit::Find | Hit::Compose)) || self.typing && self.hits.at(*x, *y) == Some(Hit::Send) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) => match self.page {
                Page::List => drop(self.find.key(cx, k)),
                Page::New if k.sym == sym::RETURN => {
                    let n = people::digits(self.to.text());
                    if n.len() > 2 {
                        self.write_to(vec![n], "");
                    }
                }
                Page::New => drop(self.to.key(cx, k)),
                Page::Chat => {
                    if k.sym == sym::RETURN && k.ctrl {
                        self.send();
                    } else {
                        self.typing = true;
                        self.compose.key(cx.text, k);
                    }
                }
            },
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving)
    }

    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.loading.is_some() { 30 } else { 60_000 }))
    }

    fn poll(&mut self) -> bool {
        let Some(rx) = &self.loading else { return false };
        let Ok((threads, people)) = rx.try_recv() else { return false };
        (self.threads, self.people) = (threads, people);
        self.loading = None;
        self.sort();
        if std::mem::take(&mut self.again) {
            self.reload();
        }
        true
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "allowed" => {
                self.default = !sys::part("role", "").is_empty();
                self.ready = !sys::part("ready", "").is_empty();
                if self.ready {
                    self.reload();
                }
            }
            "changed" => {
                if self.page == Page::Chat {
                    self.read_chat();
                    sys::part("read", &self.open.id);
                }
                self.reload();
            }
            "picture" => self.given = sys::part_image("given", "").map(Arc::new),
            "open" => {
                let (verb, rest) = arg.split_once(' ').unwrap_or((arg, ""));
                match verb {
                    "thread" => {
                        if self.threads.is_empty() {
                            (self.threads, self.people) = load();
                            self.sort();
                        }
                        if let Some(t) = self.threads.iter().find(|t| t.id == rest).cloned() {
                            self.enter(t);
                        }
                    }
                    "to" => {
                        let (to, text) = rest.split_once('\n').unwrap_or((rest, ""));
                        if self.people.is_empty() {
                            (self.threads, self.people) = load();
                            self.sort();
                        }
                        self.write_to(to.split([',', ';']).map(str::to_string).collect(), text);
                    }
                    "share" => {
                        self.given = sys::part_image("given", "").map(Arc::new);
                        if self.page == Page::Chat {
                            self.compose.set(rest);
                        } else {
                            self.act(Hit::New);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self) {
        self.keep_draft();
        sys::part("shown", "");
    }
}
