//! The phone: recent calls, contacts, the keypad and a call itself, in one app.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::people::{self, Entry, Faces, Person};
use crate::pocket::{self, l, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Recent,
    People,
    Keys,
}

#[derive(Clone, PartialEq, Debug)]
enum Page {
    Tabs,
    Person(String),
    /// A number nobody has: its calls.
    Number(String),
    Edit,
    Call,
}

#[derive(Clone, Default, Debug)]
struct Logged {
    ids: Vec<String>,
    number: String,
    name: String,
    person: String,
    /// Android's: 1 in, 2 out, 3 missed, 5 refused, 6 blocked.
    kind: i32,
    at: i64,
    seconds: i64,
    new: bool,
    place: String,
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Live {
    id: String,
    number: String,
    name: String,
    person: String,
    state: i32,
    since: i64,
    can_hold: bool,
    can_merge: bool,
    part: bool,
}

const RINGING: i32 = 2;
const HOLDING: i32 = 3;
const ACTIVE: i32 = 4;
const DISCONNECTED: i32 = 7;
const EARPIECE: i32 = 1;
const BLUETOOTH: i32 = 2;
const WIRED: i32 = 4;
const SPEAKER: i32 = 8;

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Nav(usize),
    Back,
    Allow,
    BeThePhone,
    /// Index into the shown log.
    Log(usize),
    Call(String),
    Text(String),
    Mail(String),
    Open(String),
    New(String),
    Edit,
    Star,
    Share,
    Remove,
    Photo,
    Missed,
    Menu,
    Cards,
    Digit(char),
    Erase,
    Field(usize),
    AddNumber,
    AddMail,
    DropField(usize),
    Kind(usize),
    Save,
    Clear,
    // In a call.
    Answer,
    End,
    Refuse,
    Mute,
    Pad,
    Route,
    Hold,
    AddCall,
    Merge,
    ToCall,
    Do(Act),
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    ClearLog,
    DropLog(String),
    Block(String, bool),
    Copy(String),
    Text(String),
    Call(String),
    New(String),
    DeletePerson(String),
    Route(i32),
    Refuse(String),
    ReadCards,
    KeepCards,
    AddCards,
    Fine,
}

struct Edit {
    id: String,
    name: Line,
    fields: Vec<(bool, i32, Line)>,
}

pub struct Phone {
    ready: bool,
    asked: bool,
    default: bool,
    people: Vec<Person>,
    log: Vec<Logged>,
    loading: Option<Receiver<(Vec<Person>, Vec<Logged>)>>,
    again: bool,
    faces: Faces,
    tab: Tab,
    /// Another app waits for a contact ("") or for one of its numbers or addresses.
    pick: Option<String>,
    page: Page,
    slide: Slide,
    missed: bool,
    find: Line,
    typed: String,
    edit: Option<Edit>,
    scroll: [Scroll; 4],
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
    calls: Vec<Live>,
    muted: bool,
    route: i32,
    routes: i32,
    pad: bool,
    toned: String,
    /// The last call ended: said for a moment.
    ended: Option<(Instant, Live)>,
    blocked: bool,
    drawn: i64,
    /// The phone vibrates right now.
    shakes: bool,
}

fn load() -> (Vec<Person>, Vec<Logged>) {
    let people = people::parse(&sys::part("people", ""));
    let mut log: Vec<Logged> = Vec::new();
    for line in sys::part("log", "").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 9 {
            continue;
        }
        let num = |i: usize| f[i].parse::<i64>().unwrap_or(0);
        let one = Logged { ids: vec![f[0].into()], number: f[1].into(), name: f[2].into(), person: f[3].into(), kind: num(4) as i32, at: num(5), seconds: num(6), new: f[7] == "1", place: f[8].into() };
        // The same one again and again is one row.
        match log.last_mut() {
            Some(p) if people::digits(&p.number) == people::digits(&one.number) && (p.kind == 3) == (one.kind == 3) && pocket::day_of(p.at) == pocket::day_of(one.at) => {
                p.new |= one.new;
                p.ids.extend(one.ids);
            }
            _ => log.push(one),
        }
    }
    (people, log)
}

impl Phone {
    pub fn new(at: Option<PathBuf>) -> Phone {
        let mut p = Phone {
            ready: false,
            asked: false,
            default: true,
            people: Vec::new(),
            log: Vec::new(),
            loading: None,
            again: false,
            faces: Faces::default(),
            tab: Tab::Recent,
            pick: None,
            page: Page::Tabs,
            slide: Slide::default(),
            missed: false,
            find: Line::new("", l("Search contacts", "Szukaj w kontaktach"), g::SEARCH),
            typed: String::new(),
            edit: None,
            scroll: Default::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
            calls: Vec::new(),
            muted: false,
            route: EARPIECE,
            routes: EARPIECE | SPEAKER,
            pad: false,
            toned: String::new(),
            ended: None,
            blocked: false,
            drawn: 0,
            shakes: false,
        };
        p.default = !sys::part("role", "").is_empty();
        p.ready = !sys::part("ready", "").is_empty();
        if p.ready {
            p.reload();
        }
        p.sync();
        if let Some(at) = at.and_then(|a| a.to_str().map(str::to_string)) {
            p.open(&at);
        }
        p
    }

    fn open(&mut self, what: &str) {
        let (verb, arg) = what.split_once(' ').unwrap_or((what, ""));
        match verb {
            "call" => {
                self.sync();
                if !self.calls.is_empty() {
                    self.page = Page::Call;
                }
            }
            "dial" => {
                self.tab = Tab::Keys;
                self.typed = arg.into();
                self.go(Page::Tabs);
            }
            "pick" => {
                self.pick = Some(arg.into());
                self.tab = Tab::People;
                self.go(Page::Tabs);
            }
            "people" => {
                self.tab = Tab::People;
                self.go(Page::Tabs);
            }
            "recent" => {
                self.tab = Tab::Recent;
                self.go(Page::Tabs);
            }
            "person" => self.go(Page::Person(arg.into())),
            "new" => self.start_edit(None, arg),
            _ => {}
        }
    }

    fn reload(&mut self) {
        if self.loading.is_some() {
            self.again = true;
            return;
        }
        self.loading = Some(crate::kit::background(load));
    }

    /// The calls going on now.
    fn sync(&mut self) {
        let text = sys::part("calls", "");
        let mut lines = text.lines();
        let sound: Vec<i32> = lines.next().unwrap_or("").split('\t').map(|v| v.parse().unwrap_or(0)).collect();
        if sound.len() > 2 {
            (self.muted, self.route, self.routes) = (sound[0] == 1, sound[1], sound[2]);
        }
        let was = std::mem::take(&mut self.calls);
        self.calls = lines
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 8).then(|| Live {
                    id: f[0].into(),
                    number: f[1].into(),
                    name: f[2].into(),
                    person: f[3].into(),
                    state: f[4].parse().unwrap_or(0),
                    since: f[5].parse().unwrap_or(0),
                    can_hold: f[6] == "1",
                    can_merge: f[7] == "1",
                    part: f[8] == "1",
                })
            })
            .filter(|c| c.state != DISCONNECTED)
            .collect();
        if self.calls.is_empty() {
            if let Some(last) = was.into_iter().next() {
                self.ended = Some((Instant::now(), last));
                self.pad = false;
                self.toned.clear();
                self.ask = None;
            }
        } else {
            self.ended = None;
        }
    }

    fn go(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        let deeper = page != Page::Tabs;
        self.slide.moved(deeper);
        if let Page::Person(id) = &page {
            self.blocked = self.person(id).and_then(|p| p.numbers.first()).is_some_and(|n| !sys::part("blocked", &n.value).is_empty());
        }
        if let Page::Number(n) = &page {
            self.blocked = !sys::part("blocked", n).is_empty();
        }
        if deeper {
            self.scroll[3].at = 0.0;
        }
        self.page = page;
    }

    fn person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.id == id)
    }

    fn start_edit(&mut self, person: Option<Person>, number: &str) {
        let p = person.unwrap_or_default();
        let line = |e: &Entry, mail: bool| (mail, e.kind, Line::new(&e.value, if mail { "E-mail" } else { l("Number", "Numer") }, if mail { g::MAIL } else { g::CALL }));
        let mut fields: Vec<_> = p.numbers.iter().map(|e| line(e, false)).chain(p.mails.iter().map(|e| line(e, true))).collect();
        if fields.is_empty() || !number.is_empty() {
            fields.insert(0, line(&Entry { kind: 2, label: String::new(), value: number.into() }, false));
        }
        let mut name = Line::new(&p.name, l("Name", "Imię i nazwisko"), g::PERSON);
        name.focused = p.name.is_empty();
        self.edit = Some(Edit { id: p.id, name, fields });
        self.go(Page::Edit);
    }

    fn save(&mut self) {
        let Some(e) = self.edit.take() else { return };
        let one_line = |s: &str| s.replace(['\n', '\t'], " ");
        let mut out = format!("{}\n{}", e.id, one_line(e.name.text()));
        for (mail, kind, f) in &e.fields {
            if !f.text().is_empty() {
                out += &format!("\n{}{kind};{}", if *mail { "@" } else { "" }, one_line(f.text()));
            }
        }
        if e.name.text().is_empty() && !out.contains(';') {
            return self.go(Page::Tabs);
        }
        let id = sys::part("save", &out);
        (self.people, self.log) = load();
        self.faces.forget();
        self.go(if id.is_empty() { Page::Tabs } else { Page::Person(id) });
    }

    fn call(&mut self, number: &str) {
        if !number.is_empty() {
            sys::part("call", number);
            self.typed.clear();
        }
    }

    fn act(&mut self, hit: Hit) {
        match hit {
            Hit::Nav(i) => {
                self.tab = [Tab::Recent, Tab::People, Tab::Keys][i];
                self.find.focused = false;
                self.slide.moved(true);
                if self.tab == Tab::Recent {
                    sys::part("seen", "");
                }
            }
            Hit::Back => self.back(),
            Hit::Allow => {
                self.asked = true;
                sys::part("ready", "ask");
            }
            Hit::BeThePhone => drop(sys::part("role", "ask")),
            Hit::Log(i) => {
                if let Some(c) = self.shown_log().get(i).map(|i| self.log[*i].clone()) {
                    self.go(if c.person.is_empty() { Page::Number(c.number) } else { Page::Person(c.person) });
                }
            }
            Hit::Call(n) | Hit::Text(n) | Hit::Mail(n) if self.pick.is_some() => {
                if let Page::Person(id) = &self.page {
                    drop(sys::part("picked", &format!("{id}\t{n}")));
                }
            }
            Hit::Call(n) => self.call(&n),
            Hit::Text(n) => drop(sys::part("message", &n)),
            Hit::Mail(n) => drop(sys::part("mail", &n)),
            Hit::Open(id) if self.pick.is_some() => {
                let kind = self.pick.clone().unwrap_or_default();
                let one = self.person(&id).map(|p| if kind == "mail" { &p.mails } else { &p.numbers }).filter(|v| v.len() == 1).map(|v| v[0].value.clone());
                match (kind.as_str(), one) {
                    ("", _) => drop(sys::part("picked", &id)),
                    (_, Some(v)) => drop(sys::part("picked", &format!("{id}\t{v}"))),
                    // Which of them is chosen on its page.
                    _ => self.go(Page::Person(id)),
                }
            }
            Hit::Open(id) => self.go(Page::Person(id)),
            Hit::New(n) => self.start_edit(None, &n),
            Hit::Edit => {
                if let Page::Person(id) = &self.page {
                    let p = self.person(id).cloned();
                    self.start_edit(p, "");
                }
            }
            Hit::Star => {
                if let Page::Person(id) = &self.page {
                    let id = id.clone();
                    if let Some(p) = self.people.iter_mut().find(|p| p.id == id) {
                        p.starred = !p.starred;
                        sys::part("star", &format!("{}{id}", if p.starred { '+' } else { '-' }));
                    }
                }
            }
            Hit::Share => {
                if let Page::Person(id) = &self.page {
                    if let Some(p) = self.person(id) {
                        sys::part("share", &p.key);
                    }
                }
            }
            Hit::Photo => {
                if let Page::Person(id) = &self.page {
                    sys::part("photo", id);
                }
            }
            Hit::Remove | Hit::Menu => self.menu(),
            Hit::Cards => {
                let row = |ch, en, pl, a| (ch, l(en, pl).to_string(), a);
                self.ask = Some(Ask::new(l("Contacts", "Kontakty"), l("A .vcf file, as Google, iCloud and other phones write", "Plik .vcf, taki jak z Google, iCloud i innych telefonów"), vec![row(g::DOWNLOAD, "Add from a file", "Dodaj z pliku", Act::ReadCards), row(g::SAVE, "Save all to a file", "Zapisz wszystkie do pliku", Act::KeepCards)]));
            }
            Hit::Missed => self.missed = !self.missed,
            Hit::Digit(c) => {
                if self.page == Page::Call {
                    self.toned.push(c);
                } else {
                    self.typed.push(c);
                }
            }
            Hit::Erase => drop(self.typed.pop()),
            Hit::AddNumber | Hit::AddMail => {
                if let Some(e) = &mut self.edit {
                    let mail = hit == Hit::AddMail;
                    e.fields.push((mail, if mail { 1 } else { 2 }, Line::new("", if mail { "E-mail" } else { l("Number", "Numer") }, if mail { g::MAIL } else { g::CALL })));
                }
            }
            Hit::DropField(i) => {
                if let Some(e) = &mut self.edit {
                    e.fields.remove(i);
                }
            }
            Hit::Kind(i) => {
                if let Some(e) = &mut self.edit {
                    let (mail, kind, _) = &mut e.fields[i];
                    // Mobile, home, work, other.
                    let all: &[i32] = if *mail { &[1, 2, 3] } else { &[2, 1, 3, 7] };
                    *kind = all[(all.iter().position(|k| k == kind).unwrap_or(all.len() - 1) + 1) % all.len()];
                }
            }
            Hit::Save => self.save(),
            Hit::Clear => {
                self.ask = Some(Ask::new(l("Clear all calls?", "Wyczyścić całą historię?"), l("The list of calls is deleted from this phone.", "Lista rozmów zniknie z tego telefonu."), vec![(g::DELETE, l("Clear", "Wyczyść").into(), Act::ClearLog)]));
            }
            Hit::Answer => self.on(RINGING, "answer", ""),
            Hit::Refuse => {
                let say = |t: &str| (g::CHAT, t.to_string(), Act::Refuse(t.into()));
                self.ask = Some(Ask::new(l("Decline and write", "Odrzuć i napisz"), "", vec![say(l("I'll call you back", "Oddzwonię")), say(l("I can't talk now", "Nie mogę teraz rozmawiać")), say(l("I'm on my way", "Już jadę")), say(l("Write to me, please", "Napisz do mnie"))]));
            }
            Hit::End => {
                if let Some(c) = self.front().cloned() {
                    sys::part("end", &c.id);
                }
            }
            Hit::Mute => drop(sys::part("mute", if self.muted { "0" } else { "1" })),
            Hit::Pad => self.pad = !self.pad,
            Hit::Route => {
                let has: Vec<i32> = [EARPIECE, WIRED, SPEAKER, BLUETOOTH].into_iter().filter(|r| self.routes & r != 0).collect();
                if has.len() > 2 {
                    let name = |r: i32| match r {
                        SPEAKER => (g::VOLUME_UP, l("Speaker", "Głośnik")),
                        BLUETOOTH => (g::BLUETOOTH, "Bluetooth"),
                        WIRED => (g::HEADPHONES, l("Headphones", "Słuchawki")),
                        _ => (g::PHONE_IN_TALK, l("Phone", "Telefon")),
                    };
                    self.ask = Some(Ask::new(l("Sound goes to", "Dźwięk przez"), "", has.into_iter().map(|r| (name(r).0, name(r).1.to_string(), Act::Route(r))).collect()));
                } else {
                    let other = has.into_iter().find(|r| *r != self.route).unwrap_or(EARPIECE);
                    sys::part("route", &other.to_string());
                }
            }
            Hit::Hold => {
                if let Some(c) = self.front().cloned() {
                    // With two calls it is a swap: the other one comes back.
                    let other = self.calls.iter().find(|o| o.id != c.id && o.state == HOLDING).cloned();
                    sys::part("hold", &other.unwrap_or(c).id);
                }
            }
            Hit::AddCall => {
                self.tab = Tab::Keys;
                self.go(Page::Tabs);
            }
            Hit::Merge => {
                if let Some(c) = self.front().cloned() {
                    sys::part("merge", &c.id);
                }
            }
            Hit::ToCall => self.go(Page::Call),
            Hit::Do(_) | Hit::Field(_) => {}
        }
    }

    fn on(&self, state: i32, verb: &str, more: &str) {
        if let Some(c) = self.calls.iter().find(|c| c.state == state) {
            sys::part(verb, format!("{} {more}", c.id).trim_end());
        }
    }

    /// The call the buttons are about.
    fn front(&self) -> Option<&Live> {
        let has = |f: &dyn Fn(&&Live) -> bool| self.calls.iter().filter(|c| !c.part).find(f);
        has(&|c| c.state == RINGING).or_else(|| has(&|c| c.state != HOLDING)).or_else(|| has(&|_| true)).or(self.calls.first())
    }

    fn menu(&mut self) {
        let (number, id) = match &self.page {
            Page::Person(id) => (self.person(id).and_then(|p| p.numbers.first()).map(|n| n.value.clone()).unwrap_or_default(), id.clone()),
            Page::Number(n) => (n.clone(), String::new()),
            _ => return,
        };
        let mut rows = Vec::new();
        if !number.is_empty() {
            rows.push((g::CONTENT_COPY, l("Copy the number", "Kopiuj numer").to_string(), Act::Copy(number.clone())));
            rows.push((g::BLOCK, if self.blocked { l("Unblock", "Odblokuj") } else { l("Block", "Zablokuj") }.into(), Act::Block(number, !self.blocked)));
        }
        if !id.is_empty() {
            rows.push((g::DELETE, l("Delete the contact", "Usuń kontakt").into(), Act::DeletePerson(id)));
        }
        self.ask = Some(Ask::new("", "", rows));
    }

    fn done(&mut self, a: Act) {
        match a {
            Act::ReadCards => drop(sys::part("cards", "")),
            Act::KeepCards => drop(sys::part("keep", "")),
            Act::AddCards => drop(sys::part("add", "")),
            Act::Fine => {}
            Act::ClearLog => {
                sys::part("forget", "");
                self.log.clear();
            }
            Act::DropLog(ids) => {
                sys::part("forget", &ids);
                self.log.retain(|c| !ids.split(',').any(|i| c.ids[0] == i));
            }
            Act::Block(n, on) => {
                sys::part("block", &format!("{}{n}", if on { '+' } else { '-' }));
                self.blocked = on;
            }
            Act::Copy(n) => crate::textedit::clipboard_set(&n),
            Act::Text(n) => drop(sys::part("message", &n)),
            Act::Call(n) => self.call(&n),
            Act::New(n) => self.start_edit(None, &n),
            Act::DeletePerson(id) => {
                if let Some(p) = self.person(&id) {
                    sys::part("delete", &p.key);
                }
                self.people.retain(|p| p.id != id);
                self.go(Page::Tabs);
            }
            Act::Route(r) => drop(sys::part("route", &r.to_string())),
            Act::Refuse(text) => self.on(RINGING, "refuse", &text),
        }
    }

    fn back(&mut self) {
        if self.find.focused || !self.find.text().is_empty() && self.page == Page::Tabs {
            self.find.focused = false;
            self.find.edit.set("");
            return;
        }
        match &self.page {
            Page::Tabs if self.tab == Tab::Keys && !self.typed.is_empty() => self.typed.clear(),
            Page::Tabs => {}
            Page::Edit => {
                let id = self.edit.take().map(|e| e.id).unwrap_or_default();
                self.go(if id.is_empty() { Page::Tabs } else { Page::Person(id) });
            }
            Page::Call if self.pad => self.pad = false,
            _ => self.go(Page::Tabs),
        }
    }

    fn shown_log(&self) -> Vec<usize> {
        (0..self.log.len()).filter(|i| !self.missed || self.log[*i].kind == 3).collect()
    }

    // -------------------------------------------------------------- paint

    fn paint_recent(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let clear = (!self.log.is_empty()).then_some((g::DELETE, Hit::Clear));
        pocket::head(ui, &mut self.hits, &mut area, l("Calls", "Połączenia"), None, clear.as_slice());
        let chips = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 40.0 * s);
        for (i, r) in ui::segmented(ui, "missed", chips, &[(l("All", "Wszystkie"), '\0'), (l("Missed", "Nieodebrane"), '\0')], self.missed as usize).into_iter().enumerate() {
            if (i == 1) != self.missed {
                self.hits.add(r, Hit::Missed);
            }
        }
        let list = Rect::new(area.x + PAD * s, chips.bottom() + 10.0 * s, chips.w, area.bottom() - chips.bottom() - 10.0 * s);
        let shown = self.shown_log();
        if shown.is_empty() && self.loading.is_none() {
            pocket::empty(ui, list, g::HISTORY, if self.missed { l("No missed calls", "Brak nieodebranych") } else { l("Calls will be here", "Tu będą rozmowy") }, "");
        }
        let (row, gap, day_h) = (66.0 * s, 3.0 * s, 34.0 * s);
        // Rows of a day are one group.
        let days: Vec<i64> = shown.iter().map(|i| pocket::day_of(self.log[*i].at)).collect();
        let starts = days.iter().enumerate().filter(|(k, d)| *k == 0 || days[k - 1] != **d).count();
        self.scroll[0].fit(list, shown.len() as f32 * (row + gap) + starts as f32 * day_h + 20.0 * s);
        let start = ui.scene.cmds.len();
        let mut y = list.y - self.scroll[0].at;
        for (k, i) in shown.iter().enumerate() {
            let e = self.log[*i].clone();
            let first = k == 0 || days[k - 1] != days[k];
            let last = k + 1 == shown.len() || days[k + 1] != days[k];
            if first {
                if y + day_h > list.y && y < list.bottom() {
                    ui::label(ui, &pocket::day_name(e.at), BOLD, 13.5, list.x + 8.0 * s, y + day_h * 0.55, c.primary, list);
                }
                y += day_h;
            }
            let r = Rect::new(list.x, y, list.w, row);
            y += row + gap;
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let big = ui.theme.r(22.0) * s;
            let ink = pocket::plate(ui, &format!("log{}", e.ids[0]), r, ui::row_corners(if first { 0 } else { 1 }, if last { if first { 1 } else { 2 } } else { 3 }, big, 5.0 * s), false);
            let f = Rect::new(r.x + 12.0 * s, r.y + 11.0 * s, 44.0 * s, 44.0 * s);
            let known = !e.name.is_empty();
            let name = if e.number.is_empty() { l("Private number", "Numer zastrzeżony").into() } else if known { e.name.clone() } else { people::pretty(&e.number) };
            let photo = self.faces.get(&e.person);
            pocket::face(ui, f, if known { &name } else { "" }, photo);
            let dial = Rect::new(r.right() - 58.0 * s, r.y + 11.0 * s, 44.0 * s, 44.0 * s);
            let missed = e.kind == 3;
            let (sign, tint) = match e.kind {
                2 => (g::CALL_MADE, c.on_surface_variant),
                3 => (g::CALL_MISSED, c.error),
                5 | 6 => (g::BLOCK, c.on_surface_variant),
                _ => (g::CALL_RECEIVED, c.on_surface_variant),
            };
            let x = f.right() + 14.0 * s;
            let many = if e.ids.len() > 1 { format!(" ({})", e.ids.len()) } else { String::new() };
            let name = ui::fit(ui, &format!("{name}{many}"), if e.new && missed { BOLD } else { REGULAR }, 16.0, dial.x - x - 8.0 * s);
            ui::label(ui, &name, if e.new && missed { BOLD } else { REGULAR }, 16.0, x, r.y + row * 0.5 - 10.5 * s, if missed { c.error } else { ink }, list);
            ui::icon(ui, Rect::new(x - 1.0 * s, r.y + row * 0.5 + 3.0 * s, 16.0 * s, 16.0 * s), sign, 13.0, tint);
            let mut under = pocket::hm(e.at);
            if e.seconds > 0 {
                under += &format!(" · {}", crate::kit::clock(e.seconds as f64));
            }
            if !known && !e.place.is_empty() {
                under += &format!(" · {}", e.place);
            }
            let under = ui::fit(ui, &under, REGULAR, 13.5, dial.x - x - 30.0 * s);
            ui::label(ui, &under, REGULAR, 13.5, x + 21.0 * s, r.y + row * 0.5 + 11.0 * s, c.on_surface_variant, list);
            self.hits.add_in(r, list, Hit::Log(k));
            if !e.number.is_empty() {
                ui::icon_button(ui, &format!("dial{}", e.ids[0]), dial, g::CALL, false, true);
                self.hits.add_in(dial, list, Hit::Call(e.number));
            }
        }
        ui::clip_page(ui, start, list);
        self.scroll[0].bar(ui);
    }

    fn paint_people(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Contacts", "Kontakty"), None, &[(g::MORE_VERT, Hit::Cards)]);
        let search = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 48.0 * s);
        self.find.paint(ui, "find", search);
        self.hits.add(search, Hit::Field(0));
        let list = Rect::new(search.x, search.bottom() + 10.0 * s, search.w, area.bottom() - search.bottom() - 10.0 * s);
        let want = pocket::plain(self.find.text());
        let shown: Vec<usize> = (0..self.people.len())
            .filter(|i| {
                let p = &self.people[*i];
                want.is_empty() || p.plain.contains(&want) || p.numbers.iter().any(|n| people::digits(&n.value).contains(&want.replace(' ', ""))) || p.mails.iter().any(|m| m.value.to_lowercase().contains(&want))
            })
            .collect();
        if shown.is_empty() && self.loading.is_none() {
            pocket::empty(ui, list, g::CONTACTS, if want.is_empty() { l("People you add will be here", "Tu będą dodane osoby") } else { l("Nobody like that", "Nikogo takiego nie ma") }, "");
        }
        let stars: Vec<usize> = if want.is_empty() { shown.iter().copied().filter(|i| self.people[*i].starred).collect() } else { Vec::new() };
        let (row, gap, head) = (60.0 * s, 3.0 * s, 34.0 * s);
        let cols = ((list.w / (92.0 * s)) as usize).max(3);
        let cell = list.w / cols as f32;
        let star_h = if stars.is_empty() { 0.0 } else { head + stars.len().div_ceil(cols) as f32 * 104.0 * s };
        let letter = |p: &Person| p.name.chars().next().filter(|c| c.is_alphabetic()).map_or("#".to_string(), |c| c.to_uppercase().to_string());
        let letters: Vec<String> = shown.iter().map(|i| letter(&self.people[*i])).collect();
        let groups = letters.iter().enumerate().filter(|(k, v)| *k == 0 || letters[k - 1] != **v).count();
        self.scroll[1].fit(list, star_h + shown.len() as f32 * (row + gap) + groups as f32 * head + 90.0 * s);
        let start = ui.scene.cmds.len();
        let mut y = list.y - self.scroll[1].at;
        if !stars.is_empty() {
            ui::label(ui, l("Favourites", "Ulubione"), BOLD, 13.5, list.x + 8.0 * s, y + head * 0.55, c.primary, list);
            for (k, i) in stars.iter().enumerate() {
                let p = self.people[*i].clone();
                let r = Rect::new(list.x + (k % cols) as f32 * cell, y + head + (k / cols) as f32 * 104.0 * s, cell, 100.0 * s);
                let scale = ui.press_scale(&format!("star{}", p.id), r);
                let d = ui::scaled(Rect::new(r.x + (cell - 64.0 * s) * 0.5, r.y + 4.0 * s, 64.0 * s, 64.0 * s), scale);
                let photo = self.faces.get(if p.photo { &p.id } else { "" });
                pocket::face(ui, d, &p.name, photo);
                let name = ui::fit(ui, p.name.split(' ').next().unwrap_or(""), REGULAR, 13.0, cell - 8.0 * s);
                ui::label_centered(ui, &name, REGULAR, 13.0, Rect::new(r.x, r.y + 72.0 * s, cell, 20.0 * s), c.on_surface);
                self.hits.add_in(r, list, Hit::Open(p.id));
            }
            y += star_h;
        }
        for (k, i) in shown.iter().enumerate() {
            let first = k == 0 || letters[k - 1] != letters[k];
            let last = k + 1 == shown.len() || letters[k + 1] != letters[k];
            if first {
                ui::label(ui, &letters[k], BOLD, 13.5, list.x + 8.0 * s, y + head * 0.55, c.primary, list);
                y += head;
            }
            let r = Rect::new(list.x, y, list.w, row);
            y += row + gap;
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let p = self.people[*i].clone();
            let ink = pocket::plate(ui, &format!("p{}", p.id), r, ui::row_corners(if first { 0 } else { 1 }, if last { if first { 1 } else { 2 } } else { 3 }, ui.theme.r(22.0) * s, 5.0 * s), false);
            let f = Rect::new(r.x + 12.0 * s, r.y + 9.0 * s, 42.0 * s, 42.0 * s);
            let photo = self.faces.get(if p.photo { &p.id } else { "" });
            pocket::face(ui, f, &p.name, photo);
            pocket::two(ui, r, f.right() + 14.0 * s, r.right() - 12.0 * s, if p.name.is_empty() { l("No name", "Bez nazwy") } else { &p.name }, "", ink, false, list);
            self.hits.add_in(r, list, Hit::Open(p.id));
        }
        ui::clip_page(ui, start, list);
        self.scroll[1].bar(ui);
        let r = pocket::fab(ui, area, g::PERSON_ADD, "");
        self.hits.add(r, Hit::New(String::new()));
    }

    /// The twelve keys.
    fn paint_pad(&mut self, ui: &mut Ui, r: Rect) {
        const KEYS: [(char, &str); 12] = [('1', "∞"), ('2', "ABC"), ('3', "DEF"), ('4', "GHI"), ('5', "JKL"), ('6', "MNO"), ('7', "PQRS"), ('8', "TUV"), ('9', "WXYZ"), ('*', ""), ('0', "+"), ('#', "")];
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let gap = 7.0 * s;
        let (w, h) = ((r.w - 2.0 * gap) / 3.0, (r.h - 3.0 * gap) / 4.0);
        for (i, (ch, under)) in KEYS.iter().enumerate() {
            let k = Rect::new(r.x + (i % 3) as f32 * (w + gap), r.y + (i / 3) as f32 * (h + gap), w, h);
            let id = format!("key{ch}");
            let hov = ui.hover_mix(&id, k);
            let held = ui.pressed && ui.hovered(k);
            let m = ui.fx.mix(&format!("{id}:h"), held as u8 as f32);
            ui::pane(ui.scene, ui.theme, k, Corners::uniform(k.h * (0.5 - 0.22 * m)), ui.theme.control().mix(c.container_highest, hov).mix(c.primary_container, m));
            let one = Rect::new(k.x, k.y + if under.is_empty() { 0.0 } else { -7.0 * s }, k.w, k.h);
            ui::label_centered(ui, &ch.to_string(), REGULAR, 27.0, one, c.on_surface);
            if *ch == '1' {
                ui::icon(ui, Rect::new(k.x, k.y + k.h * 0.5 + 8.0 * s, k.w, 14.0 * s), g::VOICEMAIL, 14.0, c.on_surface_variant);
            } else if !under.is_empty() {
                ui::label_centered(ui, under, BOLD, 11.0, Rect::new(k.x, k.y + k.h * 0.5 + 7.0 * s, k.w, 16.0 * s), c.on_surface_variant);
            }
            self.hits.add(k, Hit::Digit(*ch));
        }
    }

    fn paint_keys(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let side = (area.w - 340.0 * s).max(2.0 * PAD * s) * 0.5;
        let pad_h = (area.h * 0.47).min(312.0 * s);
        let pad = Rect::new(area.x + side, area.bottom() - pad_h - 84.0 * s, area.w - 2.0 * side, pad_h);
        self.paint_pad(ui, pad);
        let call = Rect::new(area.x + area.w * 0.5 - 62.0 * s, pad.bottom() + 12.0 * s, 124.0 * s, 58.0 * s);
        let hov = ui.hover_mix("callit", call);
        let k = ui.press_scale("callit", call);
        let d = ui::scaled(call, k);
        ui::pane(ui.scene, ui.theme, d, Corners::uniform(d.h * 0.5), c.primary.mix(c.on_primary, hov * 0.1));
        ui::icon(ui, d, g::CALL, 27.0, c.on_primary);
        self.hits.add(call, Hit::Call(self.typed.clone()));
        // The number, as big as it fits.
        let num = Rect::new(area.x + 24.0 * s, pad.y - 72.0 * s, area.w - 48.0 * s, 60.0 * s);
        if !self.typed.is_empty() {
            let shown = people::pretty(&self.typed);
            let mut px = 38.0;
            while px > 18.0 && ui.text.measure(&shown, REGULAR, px * s) > num.w - 100.0 * s {
                px -= 2.0;
            }
            let shown = ui::fit(ui, &shown, REGULAR, px, num.w - 100.0 * s);
            ui::label_centered(ui, &shown, REGULAR, px, num, c.on_surface);
            let e = Rect::new(num.right() - 46.0 * s, num.y + 7.0 * s, 46.0 * s, 46.0 * s);
            ui::icon(ui, e, g::BACKSPACE, 23.0, c.on_surface_variant);
            self.hits.add(e, Hit::Erase);
        }
        // Who it may be.
        let list = Rect::new(area.x + PAD * s, area.y + 10.0 * s, area.w - 2.0 * PAD * s, num.y - area.y - 14.0 * s);
        if self.typed.is_empty() {
            if self.typed.is_empty() && list.h > 80.0 * s {
                ui::label_centered(ui, l("Type a number or a name", "Wpisz numer albo imię"), REGULAR, 15.0, Rect::new(list.x, num.y, list.w, num.h), c.on_surface_variant);
            }
            return;
        }
        let (row, gap) = (60.0 * s, 3.0 * s);
        let room = (list.h / (row + gap)).max(0.0) as usize;
        let mut found: Vec<Person> = self.people.iter().filter(|p| !p.numbers.is_empty() && people::on_keys(p, &self.typed)).take(room).cloned().collect();
        let new = found.is_empty() && self.typed.len() > 2;
        if new && room > 0 {
            found.push(Person::default());
        }
        let n = found.len();
        for (i, p) in found.into_iter().enumerate() {
            // The best one is the nearest to the fingers.
            let r = Rect::new(list.x, list.bottom() - (i + 1) as f32 * (row + gap), list.w, row);
            let ink = pocket::plate(ui, &format!("may{i}"), r, ui::row_corners(n - 1 - i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let f = Rect::new(r.x + 12.0 * s, r.y + 9.0 * s, 42.0 * s, 42.0 * s);
            if new {
                ui.scene.push_solid(f, f.w * 0.5, c.primary_container);
                ui::icon(ui, f, g::PERSON_ADD, 21.0, c.on_primary_container);
                pocket::two(ui, r, f.right() + 14.0 * s, r.right(), l("Add to contacts", "Dodaj do kontaktów"), "", ink, false, list);
                self.hits.add(r, Hit::New(self.typed.clone()));
                continue;
            }
            let photo = self.faces.get(if p.photo { &p.id } else { "" });
            pocket::face(ui, f, &p.name, photo);
            let number = p.numbers.iter().find(|n| people::digits(&n.value).contains(&self.typed)).unwrap_or(&p.numbers[0]).value.clone();
            pocket::two(ui, r, f.right() + 14.0 * s, r.right() - 12.0 * s, &p.name, &people::pretty(&number), ink, false, list);
            self.hits.add(r, Hit::Call(number));
        }
    }

    fn paint_person(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (person, number) = match self.page.clone() {
            Page::Person(id) => (self.person(&id).cloned(), String::new()),
            Page::Number(n) => (None, n),
            _ => return,
        };
        let mut tools = Vec::new();
        if let Some(p) = &person {
            tools.push((if p.starred { g::FAVORITE } else { g::STAR }, Hit::Star));
            tools.push((g::SHARE, Hit::Share));
            tools.push((g::EDIT, Hit::Edit));
        } else if !number.is_empty() {
            tools.push((g::PERSON_ADD, Hit::New(number.clone())));
        }
        tools.push((g::MORE_VERT, Hit::Menu));
        pocket::head(ui, &mut self.hits, &mut area, "", Some(Hit::Back), &tools);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let start = ui.scene.cmds.len();
        let mut hits = Hits::new();
        let mut y = list.y + 6.0 * s - self.scroll[3].at;
        let top = y;
        let f = Rect::new(list.x + (list.w - 132.0 * s) * 0.5, y, 132.0 * s, 132.0 * s);
        let name = person.as_ref().map(|p| p.name.clone()).unwrap_or_default();
        let photo = person.as_ref().filter(|p| p.photo).and_then(|p| self.faces.big(&p.id));
        pocket::face(ui, f, &name, photo);
        if person.is_some() {
            hits.add(f, Hit::Photo);
        }
        y = f.bottom() + 14.0 * s;
        let title = if name.is_empty() { people::pretty(&number) } else { name };
        let title = ui::fit(ui, if title.is_empty() { l("Private number", "Numer zastrzeżony") } else { &title }, BOLD, 26.0, list.w);
        ui::label_centered(ui, &title, BOLD, 26.0, Rect::new(list.x, y, list.w, 36.0 * s), c.on_surface);
        y += 52.0 * s;
        let first = person.as_ref().and_then(|p| p.numbers.first()).map(|n| n.value.clone()).unwrap_or(number.clone());
        if !first.is_empty() {
            let w = (list.w - 6.0 * s) * 0.5;
            for (i, (ch, text, hit)) in [(g::CALL, l("Call", "Zadzwoń"), Hit::Call(first.clone())), (g::CHAT, l("Write", "Napisz"), Hit::Text(first.clone()))].into_iter().enumerate() {
                let r = Rect::new(list.x + i as f32 * (w + 6.0 * s), y, w, 54.0 * s);
                ui::pill_button(ui, &format!("do{i}"), r, Some(ch), text, i == 0);
                hits.add(r, hit);
            }
            y += 70.0 * s;
        }
        let mut rows: Vec<(char, String, String, Hit)> = Vec::new();
        if let Some(p) = &person {
            rows.extend(p.numbers.iter().map(|n| (g::CALL, people::pretty(&n.value), n.label.clone(), Hit::Call(n.value.clone()))));
            rows.extend(p.mails.iter().map(|n| (g::MAIL, n.value.clone(), n.label.clone(), Hit::Mail(n.value.clone()))));
        }
        let (row, gap) = (62.0 * s, 3.0 * s);
        let n = rows.len();
        for (i, (ch, a, b, hit)) in rows.into_iter().enumerate() {
            let r = Rect::new(list.x, y, list.w, row);
            let ink = pocket::plate(ui, &format!("way{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            ui::icon(ui, Rect::new(r.x + 16.0 * s, r.y, 26.0 * s, r.h), ch, 21.0, c.primary);
            if let Hit::Call(v) = &hit {
                let t = Rect::new(r.right() - 56.0 * s, r.y + 10.0 * s, 42.0 * s, 42.0 * s);
                pocket::two(ui, r, r.x + 58.0 * s, t.x - 8.0 * s, &a, &b, ink, false, list);
                hits.add(r, hit.clone());
                ui::icon_button(ui, &format!("waytext{i}"), t, g::CHAT, false, true);
                hits.add(t, Hit::Text(v.clone()));
            } else {
                pocket::two(ui, r, r.x + 58.0 * s, r.right() - 12.0 * s, &a, &b, ink, false, list);
                hits.add(r, hit);
            }
            y += row + gap;
        }
        let nums: Vec<String> = person.iter().flat_map(|p| p.numbers.iter().map(|n| people::digits(&n.value))).chain((!number.is_empty()).then(|| people::digits(&number))).collect();
        let theirs: Vec<Logged> = self.log.iter().filter(|c| person.as_ref().is_some_and(|p| c.person == p.id) || nums.contains(&people::digits(&c.number))).take(30).cloned().collect();
        if !theirs.is_empty() {
            y += 14.0 * s;
            ui::label(ui, l("Calls", "Rozmowy"), BOLD, 13.5, list.x + 8.0 * s, y + 10.0 * s, c.primary, list);
            y += 28.0 * s;
        }
        let n = theirs.len();
        for (i, e) in theirs.into_iter().enumerate() {
            let r = Rect::new(list.x, y, list.w, 56.0 * s);
            y += 59.0 * s;
            let ink = pocket::plate(ui, &format!("was{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let (ch, text, tint) = match e.kind {
                2 => (g::CALL_MADE, l("Outgoing", "Wychodząca"), c.on_surface_variant),
                3 => (g::CALL_MISSED, l("Missed", "Nieodebrana"), c.error),
                5 | 6 => (g::BLOCK, l("Declined", "Odrzucona"), c.on_surface_variant),
                _ => (g::CALL_RECEIVED, l("Incoming", "Przychodząca"), c.on_surface_variant),
            };
            ui::icon(ui, Rect::new(r.x + 16.0 * s, r.y, 26.0 * s, r.h), ch, 18.0, tint);
            let mut under = format!("{}, {}", pocket::day_name(e.at), pocket::hm(e.at));
            if e.seconds > 0 {
                under += &format!(" · {}", crate::kit::clock(e.seconds as f64));
            }
            pocket::two(ui, r, r.x + 58.0 * s, r.right() - 12.0 * s, text, &under, ink, false, list);
        }
        self.scroll[3].fit(area, y - top + 30.0 * s);
        ui::clip_page(ui, start, list);
        self.hits.extend_in(hits, area);
        self.scroll[3].bar(ui);
    }

    fn paint_edit(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let Some(e) = &mut self.edit else { return };
        let new = e.id.is_empty();
        pocket::head(ui, &mut self.hits, &mut area, if new { l("New contact", "Nowy kontakt") } else { l("Edit", "Edycja") }, Some(Hit::Back), &[(g::CHECK, Hit::Save)]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let mut hits = Hits::new();
        let start = ui.scene.cmds.len();
        let mut y = list.y + 6.0 * s - self.scroll[3].at;
        let top = y;
        let r = Rect::new(list.x, y, list.w, 54.0 * s);
        e.name.paint(ui, "edit:name", r);
        hits.add(r, Hit::Field(0));
        y += 68.0 * s;
        for (i, (mail, kind, f)) in e.fields.iter_mut().enumerate() {
            let what = match (*mail, *kind) {
                (false, 2) => l("Mobile", "Komórka"),
                (false, 1) | (true, 1) => l("Home", "Dom"),
                (false, 3) | (true, 2) => l("Work", "Praca"),
                _ => l("Other", "Inny"),
            };
            let w = crate::kit::text_width(ui, what, BOLD, 13.0) + 24.0 * s;
            let r = Rect::new(list.x, y, list.w - w - 58.0 * s, 54.0 * s);
            f.paint(ui, &format!("edit:{i}"), r);
            hits.add(r, Hit::Field(i + 1));
            let k = crate::kit::chip(ui, &format!("kind{i}"), r.right() + 8.0 * s, y + 11.0 * s, what, false);
            hits.add(k, Hit::Kind(i));
            let x = Rect::new(list.right() - 42.0 * s, y + 6.0 * s, 42.0 * s, 42.0 * s);
            ui::icon_button(ui, &format!("drop{i}"), x, g::CLOSE, false, true);
            hits.add(x, Hit::DropField(i));
            y += 62.0 * s;
        }
        let w = (list.w - 6.0 * s) * 0.5;
        for (i, (ch, text, hit)) in [(g::ADD, l("Number", "Numer"), Hit::AddNumber), (g::ADD, "E-mail", Hit::AddMail)].into_iter().enumerate() {
            let r = Rect::new(list.x + i as f32 * (w + 6.0 * s), y + 6.0 * s, w, 48.0 * s);
            ui::pill_button(ui, &format!("add{i}"), r, Some(ch), text, false);
            hits.add(r, hit);
        }
        y += 70.0 * s;
        self.scroll[3].fit(area, y - top + 20.0 * s);
        ui::clip_page(ui, start, list);
        self.hits.extend_in(hits, area);
    }

    fn paint_call(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let live = self.front().cloned();
        let over = live.is_none();
        let Some(call) = live.or_else(|| self.ended.as_ref().map(|e| e.1.clone())) else { return };
        let ringing = call.state == RINGING && !over;
        // In the middle of what the buttons leave free; it glides up when they become more.
        let below = 226.0 + 100.0 * ui.fx.mix("call:up", !ringing as u8 as f32);
        let mut y = area.y + if self.pad { area.h * 0.07 } else { ((area.h - (below + 242.0) * s) * 0.5).max(area.h * 0.04) };
        // Someone else waits.
        if let Some(o) = self.calls.iter().find(|o| o.id != call.id && !o.part).cloned() {
            let r = Rect::new(area.x + PAD * s, area.y + 10.0 * s, area.w - 2.0 * PAD * s, 56.0 * s);
            let ink = pocket::plate(ui, "other", r, Corners::uniform(ui.theme.r(22.0) * s), false);
            ui::icon(ui, Rect::new(r.x + 14.0 * s, r.y, 26.0 * s, r.h), g::PHONE_PAUSED, 20.0, c.primary);
            pocket::two(ui, r, r.x + 54.0 * s, r.right() - 20.0 * s, &o.name, if o.state == HOLDING { l("On hold", "Wstrzymana") } else { l("Waiting", "Czeka") }, ink, false, r);
            self.hits.add(r, Hit::Hold);
            y = y.max(r.bottom() + 20.0 * s);
        }
        let small = self.pad;
        let side = if small { 64.0 } else { 148.0 } * s;
        let f = Rect::new(area.x + (area.w - side) * 0.5, y, side, side);
        // It trembles for as long as the phone does.
        let k = ui.fx.mix("call:shake", (self.shakes && ringing) as u8 as f32);
        let photo = self.faces.big(&call.person);
        if k > 0.02 {
            let turn = ((self.drawn % 1000) as f32 / 1000.0 * std::f32::consts::TAU * 9.0).sin() * 13.0 * k;
            crate::faces::tilted(ui, f, &call.name, photo, turn);
        } else {
            pocket::face(ui, f, &call.name, photo);
        }
        y = f.bottom() + if small { 8.0 } else { 26.0 } * s;
        let px = if small { 20.0 } else { 30.0 };
        let name = ui::fit(ui, &if call.name == call.number { people::pretty(&call.name) } else { call.name.clone() }, BOLD, px, area.w - 40.0 * s);
        ui::label_centered(ui, &name, BOLD, px, Rect::new(area.x, y, area.w, (px + 12.0) * s), c.on_surface);
        y += (px + 14.0) * s;
        let state = if over {
            l("Call ended", "Zakończono").to_string()
        } else {
            match call.state {
                RINGING => String::new(),
                HOLDING => l("On hold", "Wstrzymana").into(),
                ACTIVE if call.since > 0 => crate::kit::clock(((self.drawn - call.since) / 1000) as f64),
                ACTIVE => l("Connected", "Połączono").into(),
                10 => l("Ending…", "Kończenie…").into(),
                _ => l("Calling…", "Łączenie…").into(),
            }
        };
        let under = if !ringing || call.name == call.number || call.number.is_empty() { state } else { people::pretty(&call.number) };
        ui::label_centered(ui, &under, REGULAR, 16.0, Rect::new(area.x, y, area.w, 24.0 * s), c.on_surface_variant);
        y += 34.0 * s;
        if over {
            return;
        }
        let round = |ui: &mut Ui, hits: &mut Hits<Hit>, id: &str, r: Rect, ch: char, bg: Color, fg: Color, hit: Hit| {
            let k = ui.press_scale(id, r);
            let d = ui::scaled(r, k);
            let held = ui.pressed && ui.hovered(r);
            let m = ui.fx.mix(&format!("{id}:h"), held as u8 as f32);
            ui::pane(ui.scene, ui.theme, d, Corners::uniform(d.h * (0.5 - 0.2 * m)), bg);
            ui::icon(ui, d, ch, 30.0, fg);
            hits.add(r, hit);
        };
        let (green, red, ink) = answers(c.primary, c.on_surface.to_oklch().l > 0.5);
        if ringing {
            let by = area.bottom() - 150.0 * s;
            let w = 92.0 * s;
            let x = area.x + area.w * 0.25 - w * 0.5;
            round(ui, &mut self.hits, "refuse", Rect::new(x, by, w, 76.0 * s), g::CALL_END, red, ink, Hit::End);
            round(ui, &mut self.hits, "answer", Rect::new(area.x + area.w * 0.75 - w * 0.5, by, w, 76.0 * s), g::CALL, green, ink, Hit::Answer);
            for (at, text) in [(0.25, l("Decline", "Odrzuć")), (0.75, l("Answer", "Odbierz"))] {
                ui::label_centered(ui, text, REGULAR, 14.0, Rect::new(area.x + area.w * at - 70.0 * s, by + 84.0 * s, 140.0 * s, 20.0 * s), c.on_surface_variant);
            }
            if !call.number.is_empty() {
                let text = l("Write instead", "Odpisz");
                let w = crate::kit::text_width(ui, text, BOLD, 14.0) + 66.0 * s;
                let r = Rect::new(area.x + (area.w - w) * 0.5, by - 76.0 * s, w, 46.0 * s);
                ui::pill_button(ui, "write", r, Some(g::CHAT), text, false);
                self.hits.add(r, Hit::Refuse);
            }
            return;
        }
        let end = Rect::new(area.x + area.w * 0.5 - 62.0 * s, area.bottom() - 96.0 * s, 124.0 * s, 70.0 * s);
        round(ui, &mut self.hits, "end", end, g::CALL_END, red, ink, Hit::End);
        let wide = (area.w - 2.0 * 24.0 * s).min(380.0 * s);
        let x0 = area.x + (area.w - wide) * 0.5;
        if self.pad {
            let toned = ui::fit(ui, &self.toned, REGULAR, 26.0, wide);
            ui::label_centered(ui, &toned, REGULAR, 26.0, Rect::new(area.x, y, area.w, 34.0 * s), c.on_surface);
            let top = y + 42.0 * s;
            let h = (end.y - top - 24.0 * s).min(300.0 * s);
            self.paint_pad(ui, Rect::new(x0, end.y - 24.0 * s - h, wide, h));
            let r = Rect::new(end.right() + 18.0 * s, end.y + 12.0 * s, 46.0 * s, 46.0 * s);
            ui::icon_button(ui, "nopad", r, g::EXPAND_MORE, false, true);
            self.hits.add(r, Hit::Pad);
            return;
        }
        let two = self.calls.iter().filter(|c| !c.part).count() > 1;
        let route = match self.route {
            SPEAKER => (g::VOLUME_UP, l("Speaker", "Głośnik"), true),
            BLUETOOTH => (g::BLUETOOTH, "Bluetooth", true),
            WIRED => (g::HEADPHONES, l("Headphones", "Słuchawki"), true),
            _ => (g::VOLUME_UP, l("Speaker", "Głośnik"), false),
        };
        let buttons = [
            (if self.muted { g::MIC_OFF } else { g::MIC }, l("Mute", "Wycisz"), self.muted, true, Hit::Mute),
            (g::DIALPAD, l("Keypad", "Klawiatura"), false, true, Hit::Pad),
            (route.0, route.1, route.2, true, Hit::Route),
            (if two { g::SWAP_CALLS } else { g::PAUSE }, if two { l("Swap", "Zamień") } else { l("Hold", "Wstrzymaj") }, call.state == HOLDING, call.can_hold || two, Hit::Hold),
            (g::ADD, l("Add", "Dodaj"), false, !two, Hit::AddCall),
            (g::MERGE, l("Merge", "Połącz"), false, call.can_merge, Hit::Merge),
        ];
        let (cw, ch) = (wide / 3.0, 100.0 * s);
        let top = end.y - 2.0 * ch - 30.0 * s;
        for (i, (sign, text, on, can, hit)) in buttons.into_iter().enumerate() {
            let cell = Rect::new(x0 + (i % 3) as f32 * cw, top + (i / 3) as f32 * ch, cw, ch);
            let r = Rect::new(cell.x + (cw - 84.0 * s) * 0.5, cell.y, 84.0 * s, 62.0 * s);
            let id = format!("in{i}");
            let m = ui.fx.mix(&format!("{id}:on"), on as u8 as f32);
            let hov = if can { ui.hover_mix(&id, r) } else { 0.0 };
            let k = if can { ui.press_scale(&id, r) } else { 1.0 };
            let d = ui::scaled(r, k);
            ui::pane(ui.scene, ui.theme, d, Corners::uniform(d.h * (0.5 - 0.2 * m)), ui.theme.control().mix(c.container_highest, hov).mix(c.primary, m));
            let ink = c.on_surface.mix(c.on_primary, m).with_alpha(if can { 1.0 } else { 0.35 });
            ui::icon(ui, d, sign, 25.0, ink);
            ui::label_centered(ui, text, REGULAR, 13.0, Rect::new(cell.x, r.bottom() + 6.0 * s, cw, 18.0 * s), c.on_surface_variant.with_alpha(if can { 1.0 } else { 0.4 }));
            if can {
                self.hits.add(r, hit);
            }
        }
    }
}

/// Yes, no and what is written on them: a green and a red of one lightness,
/// each turned a little towards the theme. `Calls.java` counts the same way.
fn answers(primary: Color, dark: bool) -> (Color, Color, Color) {
    let to = primary.to_oklch().hue_deg();
    let of = |hue: f32| {
        let way = (to - hue + 540.0).rem_euclid(360.0) - 180.0;
        let hue = hue + (way * 0.5).clamp(-12.0, 12.0);
        Color::from_oklch(leafy_core::color::Oklch::from_hue_deg(if dark { 0.76 } else { 0.52 }, 0.125, hue))
    };
    (of(152.0), of(22.0), if dark { Color::rgb(0x1b, 0x1b, 0x1f) } else { Color::WHITE })
}

impl App for Phone {
    fn app_id(&self) -> &'static str {
        "leafy-phone"
    }
    fn title(&self) -> String {
        l("Phone", "Telefon").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        self.page == Page::Tabs && self.tab != Tab::People || matches!(self.page, Page::Call)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.drawn = pocket::now_ms();
        self.hits.clear();
        self.find.place(Rect::default());
        let start = ui.scene.cmds.len();
        if self.page == Page::Call {
            self.paint_call(ui, area);
        } else if !self.ready {
            let r = pocket::empty(ui, area, g::CALL, l("Contacts and calls stay on this phone. Allow access to use the app.", "Kontakty i połączenia zostają w telefonie. Zezwól na dostęp, żeby używać aplikacji."), l("Allow", "Zezwól"));
            self.hits.add(r, Hit::Allow);
        } else {
            let mut rest = area;
            if self.page == Page::Tabs {
                let bar = ui::nav_bar(ui, &mut rest, &[(l("Calls", "Połączenia"), g::HISTORY), (l("Contacts", "Kontakty"), g::PERSON), (l("Keypad", "Klawiatura"), g::DIALPAD)], self.tab as usize);
                for (i, r) in bar.into_iter().enumerate() {
                    self.hits.add(r, Hit::Nav(i));
                }
            }
            let s = ui.scale;
            let mut strip = |ui: &mut Ui, hits: &mut Hits<Hit>, ch: char, text: &str, hit: Hit| {
                let r = Rect::new(rest.x + PAD * s, rest.y + 6.0 * s, rest.w - 2.0 * PAD * s, 46.0 * s);
                ui::pill_button(ui, "strip", r, Some(ch), text, true);
                hits.add(r, hit);
                rest.y += 56.0 * s;
                rest.h -= 56.0 * s;
            };
            if let Some(c) = self.front() {
                let text = format!("{} · {}", l("Back to the call", "Wróć do rozmowy"), c.name);
                strip(ui, &mut self.hits, g::PHONE_IN_TALK, &text, Hit::ToCall);
            } else if !self.default && self.page == Page::Tabs {
                strip(ui, &mut self.hits, g::CALL, l("Use for calls", "Używaj do rozmów"), Hit::BeThePhone);
            }
            match self.page {
                Page::Tabs => match self.tab {
                    Tab::Recent => self.paint_recent(ui, rest),
                    Tab::People => self.paint_people(ui, rest),
                    Tab::Keys => self.paint_keys(ui, rest),
                },
                Page::Edit => self.paint_edit(ui, rest),
                _ => self.paint_person(ui, rest),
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
        let which = match (&self.page, self.tab) {
            (Page::Tabs, Tab::Recent) => 0,
            (Page::Tabs, Tab::People) => 1,
            (Page::Tabs, Tab::Keys) => 2,
            _ => 3,
        };
        if self.scroll[which].event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => match self.hits.at(*x, *y) {
                Some(Hit::Digit('0')) if self.page == Page::Tabs => self.typed.push('+'),
                Some(Hit::Digit('1')) if self.page == Page::Tabs => drop(sys::part("voicemail", "")),
                Some(Hit::Erase) => self.typed.clear(),
                Some(Hit::Log(i)) => {
                    let Some(e) = self.shown_log().get(i).map(|i| self.log[*i].clone()) else { return };
                    let mut rows = Vec::new();
                    if !e.number.is_empty() {
                        rows.push((g::CALL, l("Call", "Zadzwoń").to_string(), Act::Call(e.number.clone())));
                        rows.push((g::CHAT, l("Write", "Napisz").into(), Act::Text(e.number.clone())));
                        if e.person.is_empty() {
                            rows.push((g::PERSON_ADD, l("Add to contacts", "Dodaj do kontaktów").into(), Act::New(e.number.clone())));
                        }
                        rows.push((g::CONTENT_COPY, l("Copy the number", "Kopiuj numer").into(), Act::Copy(e.number.clone())));
                    }
                    rows.push((g::DELETE, l("Delete from the list", "Usuń z listy").into(), Act::DropLog(e.ids.join(","))));
                    self.ask = Some(Ask::new(if e.name.is_empty() { people::pretty(&e.number) } else { e.name }, "", rows));
                }
                _ => {}
            },
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                self.find.press(cx, *x, *y);
                if let Some(e) = &mut self.edit {
                    e.name.press(cx, *x, *y);
                    for f in &mut e.fields {
                        f.2.press(cx, *x, *y);
                    }
                }
                if matches!(self.pressed, Some(Hit::Field(_))) {
                    cx.cursor = Cursor::Text;
                }
                if let (Page::Call, Some(Hit::Digit(c)), Some(call)) = (&self.page, &self.pressed, self.front()) {
                    sys::part("tone", &format!("{} {c}", call.id));
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if let (Page::Call, Some(Hit::Digit(_)), Some(call)) = (&self.page, &was, self.front()) {
                    sys::part("quiet", &call.id);
                }
                if self.scroll[which].dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Move(x, y) => {
                if matches!(self.hits.at(*x, *y), Some(Hit::Field(_))) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) => {
                if let Some(e) = &mut self.edit {
                    if !e.name.key(cx, k) {
                        for f in &mut e.fields {
                            f.2.key(cx, k);
                        }
                    }
                } else if self.page == Page::Tabs && self.tab == Tab::Keys {
                    if k.sym == sym::BACKSPACE {
                        self.typed.pop();
                    } else if k.sym == sym::RETURN {
                        let n = self.typed.clone();
                        self.call(&n);
                    } else {
                        self.typed.extend(k.text.chars().filter(|c| c.is_ascii_digit() || "+*#".contains(*c)));
                    }
                } else {
                    self.find.key(cx, k);
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving) || self.page == Page::Call && self.calls.iter().any(|c| c.state == RINGING)
    }

    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.loading.is_some() { 30 } else if !self.calls.is_empty() || self.ended.is_some() { 500 } else { 60_000 }))
    }

    fn poll(&mut self) -> bool {
        if let Some((t, _)) = &self.ended {
            if t.elapsed() > Duration::from_millis(1400) {
                self.ended = None;
                if self.page == Page::Call {
                    self.page = Page::Tabs;
                    sys::part("over", "");
                    sys::call("leave");
                }
            }
            return true;
        }
        if let Some(rx) = &self.loading {
            if let Ok((p, log)) = rx.try_recv() {
                (self.people, self.log) = (p, log);
                self.loading = None;
                if std::mem::take(&mut self.again) {
                    self.reload();
                }
                return true;
            }
            return false;
        }
        !self.calls.is_empty()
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
                self.faces.forget();
                self.reload();
            }
            "call" => self.sync(),
            "shakes" => self.shakes = arg == "1",
            "cards" | "added" | "kept" => {
                let n: usize = arg.trim().parse().unwrap_or(0);
                let some = if leafy_core::i18n::is_polish() { pocket::plural(n, "kontakt", "kontakty", "kontaktów") } else { pocket::plural(n, "contact", "contacts", "contacts") };
                let fine = vec![(g::CHECK, "OK".to_string(), Act::Fine)];
                self.ask = Some(match verb {
                    "cards" if n > 0 => Ask::new(format!("{} {some}?", l("Add", "Dodać")), l("Those you already have are left out.", "Te, które już masz, zostaną pominięte."), vec![(g::GROUP_ADD, l("Add", "Dodaj").into(), Act::AddCards)]),
                    "cards" => Ask::new(l("No contacts in this file", "W tym pliku nie ma kontaktów"), "", fine),
                    "added" => Ask::new(format!("{} {some}", l("Added", "Dodano")), "", fine),
                    _ if n > 0 => Ask::new(l("Contacts saved", "Kontakty zapisane"), "", fine),
                    _ => Ask::new(l("Could not save the file", "Nie udało się zapisać pliku"), "", fine),
                });
                self.reload();
            }
            "open" => self.open(arg),
            _ => {}
        }
    }
}
