//! Mail: every account's folders, letters, writing. The network is `Post`'s.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll, Strip, Swipe};
use crate::pocket::{self, l, Answer, Ask, Later, Slide, PAD};
use crate::sys;
use crate::textedit::TextEdit;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use std::time::{Duration, Instant};

#[derive(Clone, Default, Debug)]
struct Account {
    id: String,
    address: String,
    name: String,
}

#[derive(Clone, Default, Debug)]
struct Folder {
    path: String,
    name: String,
    kind: String,
}

impl Folder {
    fn title(&self) -> &str {
        match self.kind.as_str() {
            "inbox" => l("Inbox", "Odebrane"),
            "sent" => l("Sent", "Wysłane"),
            "drafts" => l("Drafts", "Szkice"),
            "trash" => l("Bin", "Kosz"),
            "spam" => "Spam",
            "archive" => l("Archive", "Archiwum"),
            "all" => l("All mail", "Wszystkie"),
            "star" => l("Starred", "Z gwiazdką"),
            _ => &self.name,
        }
    }
    fn sign(&self) -> char {
        match self.kind.as_str() {
            "inbox" => g::INBOX,
            "sent" => g::SEND,
            "drafts" => g::DRAFTS,
            "trash" => g::DELETE,
            "spam" => g::REPORT,
            "archive" => g::ARCHIVE,
            "all" => g::MAIL,
            "star" => g::STAR,
            _ => g::FOLDER,
        }
    }
    /// The order people look for them in.
    fn order(&self) -> usize {
        ["inbox", "star", "sent", "drafts", "archive", "all", "spam", "trash", ""].iter().position(|k| *k == self.kind).unwrap_or(9)
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Row {
    uid: String,
    seen: bool,
    star: bool,
    answered: bool,
    from: String,
    address: String,
    to: String,
    subject: String,
    at: i64,
    files: bool,
}

#[derive(Clone, Default)]
struct Letter {
    row: Row,
    from: String,
    address: String,
    to: String,
    cc: String,
    subject: String,
    at: i64,
    id: String,
    chain: String,
    reply: String,
    far: bool,
    /// Number, name, size.
    files: Vec<(String, String, i64)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Join,
    List,
    Letter,
    Write,
    Folders,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Field(usize),
    Reveal,
    Next,
    Servers,
    Find,
    Folders,
    Write,
    Row(usize),
    Back,
    Star,
    Unread,
    Drop,
    Archive,
    Menu,
    Pictures,
    Answer,
    Everyone,
    Forward,
    File(usize),
    Body,
    Attach,
    Detach(usize),
    Send,
    Folder(usize),
    Account(usize),
    Join,
}

#[derive(Clone, Debug)]
enum Act {
    Keep(String),
    Open(String),
    Spam,
    MoveTo(String),
    Move,
    Forget(String),
    Switch(usize),
    Erase,
    Leave,
    Stay,
    Mark(Row, bool),
    Drop(Row),
}

pub struct Mail {
    accounts: Vec<Account>,
    who: usize,
    folders: Vec<Folder>,
    at: Folder,
    rows: Vec<Row>,
    count: usize,
    /// No more letters below.
    all: bool,
    letter: Letter,
    page: Page,
    /// address, password, name, user, imap, smtp
    join: Vec<Line>,
    dots: Line,
    reveal: bool,
    servers: bool,
    find: Line,
    sought: String,
    to: Line,
    cc: Line,
    subject: Line,
    body: TextEdit,
    typing: bool,
    /// What it answers: id and chain.
    answers: (String, String),
    files: Vec<(String, i64)>,
    list: Later<(String, String)>,
    dirs: Later<String>,
    open: Later<(Row, String)>,
    joined: Later<String>,
    guess: Later<String>,
    sending: Later<String>,
    quiet: Later<String>,
    due: Vec<(String, String)>,
    wrong: String,
    note: Option<(String, Instant)>,
    placed: String,
    tints: String,
    scroll: [Scroll; 3],
    strip: Strip,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
    /// Opened from a notification, once the list is here.
    wanted: String,
}

fn rows(text: &str) -> Vec<Row> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() > 10).then(|| Row {
                uid: f[0].into(),
                seen: f[1] == "1",
                star: f[2] == "1",
                answered: f[3] == "1",
                from: if f[4].is_empty() { f[5].into() } else { f[4].into() },
                address: f[5].into(),
                to: f[6].into(),
                subject: f[7].into(),
                at: f[8].parse().unwrap_or(0),
                files: f[10] == "1",
            })
        })
        .collect()
}

/// "Re: Re: x" is "Re: x".
fn subject(mark: &str, s: &str) -> String {
    let mut t = s.trim();
    loop {
        let low = t.to_lowercase();
        let Some(p) = ["re:", "odp:", "fwd:", "fw:", "pd:"].iter().find(|p| low.starts_with(*p)) else { break };
        t = t[p.len()..].trim_start();
    }
    format!("{mark}: {t}")
}

impl Mail {
    pub fn new() -> Mail {
        let line = |en, pl, ch| Line::new("", l(en, pl), ch);
        let mut body = TextEdit::new("", true);
        body.wrap = true;
        let mut m = Mail {
            accounts: Vec::new(),
            who: 0,
            folders: Vec::new(),
            at: Folder { path: "INBOX".into(), name: String::new(), kind: "inbox".into() },
            rows: Vec::new(),
            count: 50,
            all: false,
            letter: Letter::default(),
            page: Page::List,
            join: vec![line("Address", "Adres", g::MAIL), line("Password", "Hasło", g::LOCK), line("Your name", "Twoje imię", g::PERSON), line("User", "Użytkownik", g::PERSON), line("IMAP server:port", "Serwer IMAP:port", g::INBOX), line("SMTP server:port", "Serwer SMTP:port", g::SEND)],
            dots: line("Password", "Hasło", g::LOCK),
            reveal: false,
            servers: false,
            find: line("Search the letters", "Szukaj w poczcie", g::SEARCH),
            sought: String::new(),
            to: line("To", "Do", g::PERSON),
            cc: line("Copy to", "Kopia do", g::GROUP),
            subject: line("Subject", "Temat", g::TITLE),
            body,
            typing: false,
            answers: Default::default(),
            files: Vec::new(),
            list: Later::default(),
            dirs: Later::default(),
            open: Later::default(),
            joined: Later::default(),
            guess: Later::default(),
            sending: Later::default(),
            quiet: Later::default(),
            due: Vec::new(),
            wrong: String::new(),
            note: None,
            placed: String::new(),
            tints: String::new(),
            scroll: Default::default(),
            strip: Strip::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
            wanted: String::new(),
        };
        m.load();
        m
    }

    fn id(&self) -> String {
        self.accounts.get(self.who).map(|a| a.id.clone()).unwrap_or_default()
    }

    fn load(&mut self) {
        self.accounts = sys::part("accounts", "")
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 2).then(|| Account { id: f[0].into(), address: f[1].into(), name: f[2].into() })
            })
            .collect();
        self.who = self.who.min(self.accounts.len().saturating_sub(1));
        if self.accounts.is_empty() {
            self.page = Page::Join;
            return;
        }
        self.page = Page::List;
        self.enter(Folder { path: "INBOX".into(), name: String::new(), kind: "inbox".into() });
        let id = self.id();
        self.take_folders(&sys::part("folders", &format!("{id}\nkept")));
        self.dirs.start(move || sys::part("folders", &id));
    }

    fn take_folders(&mut self, text: &str) {
        if text.starts_with('!') {
            return;
        }
        self.folders = text
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 2).then(|| Folder { path: f[0].into(), name: f[1].into(), kind: f[2].into() })
            })
            .collect();
        self.folders.sort_by_key(|f| f.order());
    }

    fn enter(&mut self, f: Folder) {
        self.at = f;
        (self.count, self.all) = (50, false);
        self.sought.clear();
        self.find.edit.set("");
        self.scroll[0] = Scroll::default();
        self.rows = rows(&sys::part("kept", &format!("{}\n{}", self.id(), self.at.path)));
        self.fetch();
    }

    fn fetch(&mut self) {
        let (id, path, n, q) = (self.id(), self.at.path.clone(), self.count, self.sought.clone());
        self.list = Later::default();
        self.list.start(move || {
            let r = if q.is_empty() { sys::part("list", &format!("{id}\n{path}\n{n}")) } else { sys::part("seek", &format!("{id}\n{path}\n{q}")) };
            (format!("{id}\n{path}\n{q}"), r)
        });
    }

    fn say(&mut self, t: impl Into<String>) {
        self.note = Some((t.into(), Instant::now()));
    }

    /// Done on the server one after another; what is seen changes at once.
    fn later(&mut self, verb: &str, arg: String) {
        self.due.push((verb.into(), arg));
    }

    fn kind(&self, k: &str) -> Option<String> {
        self.folders.iter().find(|f| f.kind == k).map(|f| f.path.clone())
    }

    fn drop_row(&mut self, r: &Row, to: Option<String>) {
        let at = format!("{}\n{}\n{}", self.id(), self.at.path, r.uid);
        match to {
            Some(t) => self.later("move", format!("{at}\n{t}")),
            None => self.later("erase", at),
        }
        self.rows.retain(|x| x.uid != r.uid);
    }

    fn bin(&mut self, r: Row) {
        match self.kind("trash") {
            Some(t) if t != self.at.path => {
                self.drop_row(&r, Some(t));
                self.say(l("In the bin", "W koszu"));
            }
            _ => {
                self.ask = Some(Ask::new(l("Delete for good?", "Usunąć na zawsze?"), "", vec![(g::DELETE, l("Delete", "Usuń").into(), Act::Erase), (g::CLOSE, l("Keep it", "Zostaw").into(), Act::Stay)]));
                self.letter.row = r;
            }
        }
    }

    fn mark(&mut self, r: &Row, flag: &str, on: bool) {
        self.later("flag", format!("{}\n{}\n{}\n{}{flag}", self.id(), self.at.path, r.uid, if on { "+" } else { "-" }));
        for x in self.rows.iter_mut().filter(|x| x.uid == r.uid).chain(std::iter::once(&mut self.letter.row).filter(|x| x.uid == r.uid)) {
            if flag == "\\Seen" {
                x.seen = on;
            } else {
                x.star = on;
            }
        }
    }

    fn read(&mut self, r: Row) {
        let arg = format!("{}\n{}\n{}", self.id(), self.at.path, r.uid);
        self.letter = Letter { subject: r.subject.clone(), from: r.from.clone(), address: r.address.clone(), at: r.at, row: r.clone(), ..Default::default() };
        self.open = Later::default();
        self.open.start(move || (r, sys::part("read", &arg)));
        self.page = Page::Letter;
        self.slide.moved(true);
        self.unfocus();
    }

    fn unfocus(&mut self) {
        for f in self.join.iter_mut().chain([&mut self.find, &mut self.to, &mut self.cc, &mut self.subject]) {
            f.focused = false;
        }
        self.typing = false;
        sys::call_bool("setKeyboard", false);
    }

    fn write(&mut self, to: &str, cc: &str, subject: &str, body: &str) {
        self.hide();
        self.unfocus();
        for (f, t) in [(&mut self.to, to), (&mut self.cc, cc), (&mut self.subject, subject)] {
            f.edit.set(t);
        }
        self.body.set(body);
        self.body.caret = 0;
        self.body.anchor = 0;
        self.answers = Default::default();
        self.wrong.clear();
        self.page = Page::Write;
        self.slide.moved(true);
        if to.is_empty() {
            self.to.focused = true;
        } else {
            self.typing = true;
        }
        sys::call_bool("setKeyboard", true);
    }

    fn answer(&mut self, everyone: bool) {
        let m = self.letter.clone();
        let words = sys::part("words", "");
        let quote: String = words.lines().map(|l| format!("> {l}\n")).collect();
        let head = if leafy_core::i18n::is_polish() { format!("{}, {} – {}:", pocket::day_name(m.at), pocket::hm(m.at), m.from) } else { format!("{}, {} – {} wrote:", pocket::day_name(m.at), pocket::hm(m.at), m.from) };
        let to = if self.at.kind == "sent" { m.to.clone() } else if m.reply.is_empty() { m.address.clone() } else { m.reply.clone() };
        let me = self.accounts[self.who].address.to_lowercase();
        // Everyone but us.
        let cc = if everyone { [m.to.as_str(), m.cc.as_str()].iter().flat_map(|s| s.split(", ")).filter(|p| !p.is_empty() && !p.to_lowercase().contains(&me) && !p.contains(&to)).collect::<Vec<_>>().join(", ") } else { String::new() };
        self.write(&to, &cc, &subject("Re", &m.subject), &format!("\n\n{head}\n{quote}"));
        self.answers = (m.id, m.chain);
    }

    fn hide(&mut self) {
        if !self.placed.is_empty() {
            sys::part("place", "0 0 0 0");
            self.placed.clear();
        }
    }

    fn back(&mut self) {
        match self.page {
            Page::Join if !self.accounts.is_empty() => self.page = Page::List,
            Page::Join => {}
            Page::List if !self.sought.is_empty() || self.find.focused => {
                self.unfocus();
                if !self.sought.is_empty() {
                    let f = self.at.clone();
                    self.enter(f);
                }
            }
            Page::List if self.at.kind != "inbox" => self.enter(Folder { path: "INBOX".into(), name: String::new(), kind: "inbox".into() }),
            Page::List => {}
            Page::Letter => {
                self.hide();
                sys::part("hide", "");
                self.page = Page::List;
            }
            Page::Folders => self.page = Page::List,
            Page::Write => {
                self.unfocus();
                if self.body.text.trim().is_empty() && self.files.is_empty() || self.sending.busy() {
                    return self.leave();
                }
                self.ask = Some(Ask::new(l("Throw this letter away?", "Wyrzucić ten list?"), "", vec![(g::DELETE, l("Throw away", "Wyrzuć").into(), Act::Leave), (g::EDIT, l("Write on", "Pisz dalej").into(), Act::Stay)]));
                return;
            }
        }
        self.slide.moved(false);
    }

    fn leave(&mut self) {
        sys::part("detach", "");
        self.files.clear();
        self.page = if self.letter.id.is_empty() || self.answers.0.is_empty() { Page::List } else { Page::Letter };
        self.slide.moved(false);
    }

    fn join(&mut self) {
        if self.joined.busy() || self.guess.busy() {
            return;
        }
        self.wrong.clear();
        let v: Vec<String> = self.join.iter().map(|f| f.text().to_string()).collect();
        let good = v[0].split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !v[0].contains(' '));
        if !good || v[1].is_empty() {
            self.wrong = l("An address and a password are needed", "Potrzebny jest adres i hasło").into();
            return;
        }
        let low = v[0].to_lowercase();
        if ["outlook.", "hotmail.", "live.", "msn."].iter().any(|d| low.split_once('@').is_some_and(|x| x.1.starts_with(d))) {
            self.wrong = l("Microsoft no longer lets mail apps in with a password", "Microsoft nie wpuszcza już aplikacji pocztowych z hasłem").into();
            return;
        }
        self.unfocus();
        if self.servers {
            // Google shows its app passwords in fours.
            let pass = if v[4].ends_with("gmail.com:993") { v[1].replace(' ', "") } else { v[1].clone() };
            let arg = [&v[0], &pass, &v[2], &v[3], &v[4], &v[5]].map(String::as_str).join("\n");
            self.joined.start(move || sys::part("add", &arg));
        } else {
            let a = v[0].clone();
            self.guess.start(move || sys::part("guess", &a));
        }
    }

    fn take_guess(&mut self, r: String) {
        if let Some(e) = r.strip_prefix('!') {
            self.wrong = e.into();
            return;
        }
        for (i, v) in r.trim_end().split('\t').enumerate().take(3) {
            self.join[3 + i].edit.set(v);
        }
    }

    fn send(&mut self) {
        if self.sending.busy() {
            return;
        }
        self.wrong.clear();
        let one = |s: &str| s.replace('\n', " ");
        let arg = format!("{}\n{}\n{}\n{}\n{}\n{}\n{}", self.id(), one(self.to.text()), one(self.cc.text()), one(self.subject.text()), one(&self.answers.0), one(&self.answers.1), self.body.text);
        self.unfocus();
        self.sending.start(move || sys::part("send", &arg));
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Field(_) | Hit::Find | Hit::Body => {}
            Hit::Reveal => self.reveal = !self.reveal,
            Hit::Next => self.join(),
            Hit::Servers => {
                self.servers = !self.servers;
                if self.servers && self.join[4].text().is_empty() && self.join[0].text().contains('@') {
                    let a = self.join[0].text().to_string();
                    self.guess.start(move || sys::part("guess", &a));
                }
            }
            Hit::Folders => {
                self.unfocus();
                self.page = Page::Folders;
                self.scroll[1] = Scroll::default();
                self.slide.moved(true);
            }
            Hit::Write => {
                self.letter = Letter::default();
                self.write("", "", "", "");
            }
            Hit::Row(i) => {
                if let Some(r) = self.rows.get(i).cloned() {
                    self.read(r);
                }
            }
            Hit::Back => self.back(),
            Hit::Star => {
                let r = self.letter.row.clone();
                self.mark(&r, "\\Flagged", !r.star);
            }
            Hit::Unread => {
                let r = self.letter.row.clone();
                self.mark(&r, "\\Seen", false);
                self.back();
            }
            Hit::Drop => {
                let r = self.letter.row.clone();
                self.bin(r);
                if self.ask.is_none() {
                    self.back();
                }
            }
            Hit::Archive => {
                if let Some(t) = self.kind("archive").or_else(|| self.kind("all")) {
                    let r = self.letter.row.clone();
                    self.drop_row(&r, Some(t));
                    self.say(l("Archived", "Zarchiwizowano"));
                    self.back();
                }
            }
            Hit::Menu => {
                let mut v = vec![(g::MAIL, l("Mark as unread", "Oznacz jako nieprzeczytane").to_string(), Act::Mark(self.letter.row.clone(), false)), (g::FOLDER, l("Move to…", "Przenieś do…").into(), Act::Move)];
                if self.kind("spam").is_some_and(|s| s != self.at.path) {
                    v.push((g::REPORT, l("This is spam", "To spam").into(), Act::Spam));
                }
                self.ask = Some(Ask::new(self.letter.subject.clone(), "", v));
            }
            Hit::Pictures => {
                self.letter.far = false;
                sys::part("pictures", "");
            }
            Hit::Answer => self.answer(false),
            Hit::Everyone => self.answer(true),
            Hit::Forward => {
                let m = self.letter.clone();
                let words = sys::part("words", "");
                let head = format!("---------- {} ----------\n{}: {} <{}>\n{}: {}\n\n", l("Forwarded", "Przekazano"), l("From", "Od"), m.from, m.address, l("Subject", "Temat"), m.subject);
                sys::part("forward", "");
                self.write("", "", &subject("Fwd", &m.subject), &format!("\n\n{head}{words}"));
            }
            Hit::File(i) => {
                if let Some(f) = self.letter.files.get(i) {
                    self.ask = Some(Ask::new(f.1.clone(), pocket::size(f.2), vec![(g::OPEN_IN_NEW, l("Open", "Otwórz").into(), Act::Open(f.0.clone())), (g::DOWNLOAD, l("Save in Downloads", "Zapisz w Pobranych").into(), Act::Keep(f.0.clone()))]));
                }
            }
            Hit::Attach => drop(sys::part("pick", "")),
            Hit::Detach(i) => drop(sys::part("detach", &i.to_string())),
            Hit::Send => self.send(),
            Hit::Folder(i) => {
                if let Some(f) = self.folders.get(i).cloned() {
                    self.page = Page::List;
                    self.slide.moved(false);
                    self.enter(f);
                }
            }
            Hit::Account(i) => {
                let a = self.accounts[i].clone();
                let mut v = vec![(g::CLOSE, l("Remove from the phone", "Usuń z telefonu").to_string(), Act::Forget(a.id.clone()))];
                if i != self.who {
                    v.insert(0, (g::CHECK, l("Open", "Otwórz").into(), Act::Switch(i)));
                }
                self.ask = Some(Ask::new(a.address, a.name, v));
            }
            Hit::Join => {
                self.join.iter_mut().for_each(|f| f.edit.set(""));
                (self.servers, self.reveal) = (false, false);
                self.wrong.clear();
                self.page = Page::Join;
                self.slide.moved(true);
            }
        }
    }

    fn done(&mut self, a: Act) {
        match a {
            Act::Keep(n) => {
                let r = sys::part("file", &format!("{n}\nkeep"));
                self.say(if r.is_empty() { l("Saved in Downloads", "Zapisano w Pobranych").to_string() } else { r[1..].to_string() });
            }
            Act::Open(n) => drop(sys::part("file", &format!("{n}\nopen"))),
            Act::Spam => {
                let (r, t) = (self.letter.row.clone(), self.kind("spam"));
                self.drop_row(&r, t);
                self.back();
            }
            Act::Move => self.ask = Some(Ask::new(l("Move to", "Przenieś do"), "", self.folders.iter().filter(|f| f.path != self.at.path && !matches!(f.kind.as_str(), "star" | "drafts" | "all")).take(9).map(|f| (f.sign(), f.title().to_string(), Act::MoveTo(f.path.clone()))).collect())),
            Act::MoveTo(p) => {
                let r = self.letter.row.clone();
                self.drop_row(&r, Some(p));
                self.back();
            }
            Act::Forget(id) => {
                sys::part("forget", &id);
                self.rows.clear();
                self.folders.clear();
                self.load();
            }
            Act::Switch(i) => {
                self.who = i;
                self.folders.clear();
                self.load();
            }
            Act::Erase => {
                let r = self.letter.row.clone();
                self.drop_row(&r, None);
                if self.page == Page::Letter {
                    self.back();
                }
            }
            Act::Leave => self.leave(),
            Act::Stay => {}
            Act::Mark(r, seen) => {
                self.mark(&r, "\\Seen", seen);
                if self.page == Page::Letter {
                    self.back();
                }
            }
            Act::Drop(r) => self.bin(r),
        }
    }

    // -------------------------------------------------------------- paint

    fn paint_join(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let back = (!self.accounts.is_empty()).then_some(Hit::Back);
        pocket::head(ui, &mut self.hits, &mut area, if back.is_some() { l("Add an account", "Dodaj konto") } else { l("Mail", "Poczta") }, back, &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let n = if self.servers { 6 } else { 3 };
        let at = ui.scene.cmds.len();
        self.scroll[2].fit(list, (n as f32 * 60.0 + 330.0) * s);
        let mut y = list.y + 4.0 * s - self.scroll[2].at;
        for i in 0..n {
            let r = Rect::new(list.x, y, list.w, 52.0 * s);
            y += 60.0 * s;
            if i == 1 {
                if self.reveal {
                    self.join[1].paint(ui, "j1", r);
                } else {
                    if self.join[1].focused {
                        crate::kit::HIDDEN.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    let stars = "•".repeat(self.join[1].edit.text.chars().count());
                    if self.dots.edit.text != stars {
                        self.dots.edit.set(&stars);
                    }
                    self.dots.focused = self.join[1].focused;
                    self.dots.paint(ui, "j1", r);
                    self.join[1].place(r);
                }
                self.hits.add_in(r, list, Hit::Field(i));
                let e = Rect::new(r.right() - 48.0 * s, r.y + 5.0 * s, 42.0 * s, 42.0 * s);
                ui::icon(ui, e, if self.reveal { g::VISIBILITY_OFF } else { g::VISIBILITY }, 20.0, c.on_surface_variant);
                self.hits.add_in(e, list, Hit::Reveal);
            } else {
                self.join[i].paint(ui, &format!("j{i}"), r);
                self.hits.add_in(r, list, Hit::Field(i));
            }
        }
        let busy = self.joined.busy() || self.guess.busy();
        let b = Rect::new(list.x, y + 4.0 * s, list.w, 54.0 * s);
        ui::pill_button(ui, "next", b, None, if busy { l("Signing in…", "Logowanie…") } else { l("Sign in", "Zaloguj") }, true);
        self.hits.add_in(b, list, Hit::Next);
        y = b.bottom() + 10.0 * s;
        let b = Rect::new(list.x, y, list.w, 46.0 * s);
        ui::pill_button(ui, "servers", b, None, if self.servers { l("Find the servers for me", "Znajdź serwery za mnie") } else { l("Servers by hand", "Serwery ręcznie") }, false);
        self.hits.add_in(b, list, Hit::Servers);
        y = b.bottom() + 18.0 * s;
        let text = if self.wrong.is_empty() { l("Gmail, Yahoo and iCloud want an app password: turn on two-step verification there and make one in the account's settings", "Gmail, Yahoo i iCloud wymagają hasła aplikacji: włącz tam weryfikację dwuetapową i utwórz je w ustawieniach konta").to_string() } else { self.wrong.clone() };
        for line in leafy_shell::notify::wrap_lines(ui.text, &text, REGULAR, 14.0 * s, list.w - 20.0 * s, 6) {
            ui::label(ui, &line, REGULAR, 14.0, list.x + 10.0 * s, y + 10.0 * s, if self.wrong.is_empty() { c.on_surface_variant } else { c.error }, list);
            y += 21.0 * s;
        }
        ui::clip_page(ui, at, list);
    }

    fn paint_list(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let title = self.at.title().to_string();
        pocket::head(ui, &mut self.hits, &mut area, &title, None, &[(g::MENU, Hit::Folders)]);
        let f = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 50.0 * s);
        self.find.paint(ui, "find", f);
        self.hits.add(f, Hit::Find);
        let list = Rect::new(f.x, f.bottom() + 10.0 * s, f.w, area.bottom() - f.bottom() - 10.0 * s);
        if self.rows.is_empty() {
            let t = if self.list.busy() { l("Fetching…", "Pobieranie…") } else if self.sought.is_empty() { l("Nothing here", "Nic tu nie ma") } else { l("Nothing found", "Nic nie znaleziono") };
            pocket::empty(ui, list, g::MAIL, t, "");
        }
        let (row, gap, n) = (78.0 * s, 3.0 * s, self.rows.len());
        let whole = n as f32 * (row + gap) + 90.0 * s;
        self.scroll[0].fit(list, whole);
        // Near the end: the older ones.
        if n >= self.count && !self.all && self.sought.is_empty() && !self.list.busy() && self.scroll[0].at + list.h > whole - 500.0 * s {
            self.count += 50;
            self.fetch();
        }
        let start = ui.scene.cmds.len();
        let today = pocket::day_of(pocket::now_ms());
        let out = matches!(self.at.kind.as_str(), "sent" | "drafts");
        for i in 0..n {
            let r = Rect::new(list.x, list.y + i as f32 * (row + gap) - self.scroll[0].at, list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let m = self.rows[i].clone();
            let ink = pocket::plate(ui, &format!("m{}", m.uid), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let who = if out { &m.to } else { &m.from };
            pocket::face(ui, Rect::new(r.x + 12.0 * s, r.y + 17.0 * s, 44.0 * s, 44.0 * s), who, None);
            let x = r.x + 70.0 * s;
            let when = if pocket::day_of(m.at) == today { pocket::hm(m.at) } else { short(m.at) };
            let font = if m.seen { REGULAR } else { BOLD };
            let w = ui.text.measure(&when, font, 12.5 * s);
            ui::label(ui, &when, font, 12.5, r.right() - w - 16.0 * s, r.y + 27.0 * s, if m.seen { c.on_surface_variant } else { c.primary }, list);
            let t = ui::fit(ui, who, font, 16.0, r.right() - w - 28.0 * s - x);
            ui::label(ui, &t, font, 16.0, x, r.y + 27.0 * s, ink, list);
            let mut right = r.right() - 16.0 * s;
            for (on, ch, tint) in [(!m.seen, '\0', c.primary), (m.star, g::STAR, c.tertiary), (m.files, g::ATTACH_FILE, c.on_surface_variant), (m.answered, g::REPLY, c.on_surface_variant)] {
                if on {
                    let d = if ch == '\0' { 9.0 } else { 18.0 } * s;
                    let b = Rect::new(right - d, r.y + 52.0 * s - d * 0.5, d, d);
                    if ch == '\0' { ui.scene.push_solid(b, d * 0.5, tint) } else { ui::icon(ui, b, ch, 17.0, tint) }
                    right -= d + 6.0 * s;
                }
            }
            let subject = if m.subject.is_empty() { l("(no subject)", "(bez tematu)") } else { &m.subject };
            let t = ui::fit(ui, subject, font, 14.5, right - x - 4.0 * s);
            ui::label(ui, &t, font, 14.5, x, r.y + 52.0 * s, if m.seen { c.on_surface_variant } else { ink }, list);
            self.hits.add_in(r, list, Hit::Row(i));
        }
        ui::clip_page(ui, start, list);
        self.scroll[0].bar(ui);
        let b = pocket::fab(ui, area, g::EDIT, l("Write", "Napisz"));
        self.hits.add(b, Hit::Write);
    }

    fn paint_folders(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Folders", "Foldery"), Some(Hit::Back), &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let (row, gap) = (56.0 * s, 3.0 * s);
        let (n, m) = (self.folders.len(), self.accounts.len());
        self.scroll[1].fit(list, (n + m + 1) as f32 * (row + gap) + 40.0 * s);
        let start = ui.scene.cmds.len();
        let mut y = list.y - self.scroll[1].at;
        for i in 0..n + m + 1 {
            if i == n {
                y += 18.0 * s;
            }
            let r = Rect::new(list.x, y, list.w, row);
            y += row + gap;
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let (ch, text, on, hit, at, of) = if i < n {
                let f = &self.folders[i];
                (f.sign(), f.title().to_string(), f.path == self.at.path, Hit::Folder(i), i, n)
            } else if i < n + m {
                (g::PERSON, self.accounts[i - n].address.clone(), i - n == self.who, Hit::Account(i - n), i - n, m + 1)
            } else {
                (g::ADD, l("Add an account", "Dodaj konto").to_string(), false, Hit::Join, m, m + 1)
            };
            let ink = pocket::plate(ui, &format!("f{i}"), r, ui::row_corners(at, of, ui.theme.r(20.0) * s, 5.0 * s), on);
            ui::icon(ui, Rect::new(r.x + 16.0 * s, r.y, 26.0 * s, r.h), ch, 22.0, if on { ink } else { c.primary });
            let t = ui::fit(ui, &text, if on { BOLD } else { REGULAR }, 16.0, r.w - 76.0 * s);
            ui::label(ui, &t, if on { BOLD } else { REGULAR }, 16.0, r.x + 58.0 * s, r.y + r.h * 0.5, ink, list);
            self.hits.add_in(r, list, hit);
        }
        ui::clip_page(ui, start, list);
        self.scroll[1].bar(ui);
    }

    /// Returns where the letter itself stands.
    fn paint_letter(&mut self, ui: &mut Ui, mut area: Rect) -> Rect {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let m = self.letter.clone();
        let mut tools = vec![(if m.row.star { g::FAVORITE } else { g::STAR }, Hit::Star)];
        if self.kind("archive").or_else(|| self.kind("all")).is_some_and(|p| p != self.at.path) {
            tools.push((g::ARCHIVE, Hit::Archive));
        }
        tools.extend([(g::DELETE, Hit::Drop), (g::MORE_VERT, Hit::Menu)]);
        pocket::head(ui, &mut self.hits, &mut area, "", Some(Hit::Back), &tools);
        let x = area.x + (PAD + 6.0) * s;
        let wide = area.w - 2.0 * (PAD + 6.0) * s;
        let mut y = area.y + 2.0 * s;
        let title = if m.subject.is_empty() { l("(no subject)", "(bez tematu)") } else { &m.subject };
        for line in leafy_shell::notify::wrap_lines(ui.text, title, BOLD, 21.0 * s, wide, 3) {
            ui::label(ui, &line, BOLD, 21.0, x, y + 14.0 * s, c.on_surface, area);
            y += 28.0 * s;
        }
        let r = Rect::new(x, y + 6.0 * s, wide, 50.0 * s);
        pocket::face(ui, Rect::new(r.x, r.y + 4.0 * s, 42.0 * s, 42.0 * s), &m.from, None);
        let when = format!("{}, {}", pocket::day_name(m.at), pocket::hm(m.at));
        let who = if m.from == m.address || m.from.is_empty() { m.address.clone() } else { format!("{} <{}>", m.from, m.address) };
        pocket::two(ui, r, r.x + 56.0 * s, r.right(), &who, &when, c.on_surface, false, area);
        y = r.bottom() + 8.0 * s;
        // Files, side by side.
        if !m.files.is_empty() || m.far {
            let bar = Rect::new(area.x, y, area.w, 42.0 * s);
            let start = ui.scene.cmds.len();
            let mut at = self.strip.start(bar) + 6.0 * s;
            if m.far {
                let b = crate::kit::chip(ui, "far", at, bar.y + 2.0 * s, l("Load pictures", "Wczytaj obrazy"), false);
                self.hits.add_in(b, bar, Hit::Pictures);
                at = b.right() + 8.0 * s;
            }
            for (i, f) in m.files.iter().enumerate() {
                let name = ui::fit(ui, &f.1, REGULAR, 14.0, 200.0 * s);
                let b = crate::kit::chip(ui, &format!("file{i}"), at, bar.y + 2.0 * s, &format!("{name} · {}", pocket::size(f.2)), false);
                self.hits.add_in(b, bar, Hit::File(i));
                at = b.right() + 8.0 * s;
            }
            self.strip.finish(ui, start, at);
            y = bar.bottom() + 6.0 * s;
        } else {
            self.strip.none();
        }
        let foot = Rect::new(area.x + PAD * s, area.bottom() - 62.0 * s, area.w - 2.0 * PAD * s, 52.0 * s);
        let many = format!("{},{}", m.to, m.cc).matches('@').count() > 1;
        let mut b = vec![(g::REPLY, l("Reply", "Odpowiedz"), Hit::Answer)];
        if many {
            b.push((g::GROUP, l("All", "Wszystkim"), Hit::Everyone));
        }
        b.push((g::FORWARD, l("Forward", "Przekaż"), Hit::Forward));
        let w = (foot.w - (b.len() - 1) as f32 * 8.0 * s) / b.len() as f32;
        for (i, (ch, t, h)) in b.iter().enumerate() {
            let r = Rect::new(foot.x + i as f32 * (w + 8.0 * s), foot.y, w, foot.h);
            ui::pill_button(ui, &format!("a{i}"), r, Some(*ch), t, i == 0);
            self.hits.add(r, h.clone());
        }
        let view = Rect::new(area.x, y.round(), area.w, (foot.y - 8.0 * s - y).round().max(0.0));
        if self.open.busy() || !self.wrong.is_empty() {
            let t = if self.wrong.is_empty() { l("Fetching…", "Pobieranie…").to_string() } else { self.wrong.clone() };
            ui::label_centered(ui, &t, REGULAR, 15.0, view, c.on_surface_variant);
            return Rect::default();
        }
        view
    }

    fn paint_write(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let busy = self.sending.busy();
        pocket::head(ui, &mut self.hits, &mut area, if busy { l("Sending…", "Wysyłanie…") } else { l("New letter", "Nowy list") }, Some(Hit::Back), &[(g::ATTACH_FILE, Hit::Attach), (g::SEND, Hit::Send)]);
        let mut y = area.y;
        for (i, f) in [&mut self.to, &mut self.cc, &mut self.subject].into_iter().enumerate() {
            let r = Rect::new(area.x + PAD * s, y, area.w - 2.0 * PAD * s, 46.0 * s);
            f.paint(ui, &format!("w{i}"), r);
            self.hits.add(r, Hit::Field(10 + i));
            y += 50.0 * s;
        }
        if !self.files.is_empty() {
            let bar = Rect::new(area.x, y, area.w, 42.0 * s);
            let start = ui.scene.cmds.len();
            let mut at = self.strip.start(bar) + 6.0 * s;
            for (i, f) in self.files.iter().enumerate() {
                let name = ui::fit(ui, &f.0, REGULAR, 14.0, 180.0 * s);
                let b = crate::kit::chip(ui, &format!("out{i}"), at, bar.y + 2.0 * s, &format!("{name} · {}  ×", pocket::size(f.1)), true);
                self.hits.add_in(b, bar, Hit::Detach(i));
                at = b.right() + 8.0 * s;
            }
            self.strip.finish(ui, start, at);
            y = bar.bottom() + 6.0 * s;
        } else {
            self.strip.none();
        }
        if !self.wrong.is_empty() {
            for line in leafy_shell::notify::wrap_lines(ui.text, &self.wrong, REGULAR, 14.0 * s, area.w - 2.0 * (PAD + 8.0) * s, 3) {
                ui::label(ui, &line, REGULAR, 14.0, area.x + (PAD + 8.0) * s, y + 10.0 * s, c.error, area);
                y += 21.0 * s;
            }
            y += 6.0 * s;
        }
        let r = Rect::new(area.x + PAD * s, y, area.w - 2.0 * PAD * s, area.bottom() - y - 10.0 * s);
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(22.0) * s), ui.theme.control());
        let inside = Rect::new(r.x + 18.0 * s, r.y + 14.0 * s, r.w - 36.0 * s, r.h - 28.0 * s);
        self.body.paint(inside, REGULAR, 16.0 * s, c.on_surface, l("Letter", "Treść"), self.typing, ui.theme, ui.text, ui.quads, ui.scene, s);
        self.hits.add(r, Hit::Body);
    }

    fn fields(&mut self) -> Vec<&mut Line> {
        match self.page {
            Page::Join => self.join.iter_mut().take(if self.servers { 6 } else { 3 }).collect(),
            Page::List => vec![&mut self.find],
            Page::Write => vec![&mut self.to, &mut self.cc, &mut self.subject],
            _ => Vec::new(),
        }
    }
}

fn short(ms: i64) -> String {
    let d = leafy_shell::datetime::DateTime::from_unix(ms.div_euclid(1000));
    if d.year == leafy_shell::datetime::DateTime::now().year { format!("{} {}", d.day, d.month_name(true)) } else { format!("{:02}.{:02}.{}", d.day, d.month, d.year) }
}

impl App for Mail {
    fn app_id(&self) -> &'static str {
        "leafy-mail"
    }
    fn title(&self) -> String {
        l("Mail", "Poczta").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        // The letter is Android's view under a hole: it does not slide with us.
        if self.page == Page::Letter {
            let start = ui.scene.cmds.len();
            let view = self.paint_letter(ui, area);
            let mine = ui.scene.cmds.split_off(start);
            let r = if self.ask.is_some() { Rect::default() } else { view };
            let shown = r.w > 0.0;
            pocket::ground(ui, shown.then_some(r));
            let c = &ui.theme.roles;
            let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
            let tints = format!("{} {} {} #{:02x}{}", hex(c.on_surface), hex(c.primary), if c.on_surface.luminance() > 0.5 { "dark" } else { "light" }, (ui.theme.glass_coverage() * 255.0) as u8, &hex(c.container)[1..]);
            if tints != self.tints {
                sys::part("colours", &tints);
                self.tints = tints;
            }
            ui.scene.cmds.extend(mine);
            let place = format!("{} {} {} {}", r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32);
            if place != self.placed {
                sys::part("place", &place);
                self.placed = place;
            }
        } else {
            self.hide();
            pocket::ground(ui, None);
            let start = ui.scene.cmds.len();
            match self.page {
                Page::Join => self.paint_join(ui, area),
                Page::List => self.paint_list(ui, area),
                Page::Folders => self.paint_folders(ui, area),
                _ => self.paint_write(ui, area),
            }
            self.slide.apply(ui, start);
        }
        pocket::note(ui, area, &mut self.note);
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
                Answer::This(a) => {
                    self.ask = None;
                    self.done(a);
                }
            }
            return;
        }
        let which = match self.page {
            Page::List => 0,
            Page::Folders => 1,
            _ => 2,
        };
        if matches!(self.page, Page::Letter | Page::Write) {
            match self.strip.event(cx, ev) {
                Swipe::Not => {}
                Swipe::Took => return,
                Swipe::Tap(x, y) => {
                    if let Some(h) = self.hits.at(x, y) {
                        self.act(h);
                    }
                    return;
                }
            }
        }
        if matches!(self.page, Page::List | Page::Folders | Page::Join) && self.scroll[which].event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => {
                if let (Some(Hit::Row(i)), Page::List) = (self.hits.at(*x, *y), self.page) {
                    let r = self.rows[i].clone();
                    let mark = if r.seen { l("Mark as unread", "Oznacz jako nieprzeczytane") } else { l("Mark as read", "Oznacz jako przeczytane") };
                    self.ask = Some(Ask::new(r.subject.clone(), "", vec![(g::MAIL, mark.into(), Act::Mark(r.clone(), !r.seen)), (g::DELETE, l("Delete", "Usuń").into(), Act::Drop(r))]));
                }
            }
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                let mut any = false;
                for f in self.fields() {
                    any |= f.press(cx, *x, *y);
                }
                self.typing = self.pressed == Some(Hit::Body);
                if self.typing {
                    self.body.press(cx.text, *x, *y, cx.shift, false);
                }
                if any || self.typing {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Move(x, y) => {
                if self.pressed == Some(Hit::Body) {
                    self.body.drag(cx.text, *x, *y);
                }
                if matches!(self.hits.at(*x, *y), Some(Hit::Field(_) | Hit::Find | Hit::Body)) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Scroll { dy, .. } if self.page == Page::Write => self.body.scroll_by(*dy),
            Ev::Up { x, y, button: BTN_LEFT } => {
                self.body.release();
                let was = self.pressed.take();
                if matches!(self.page, Page::List | Page::Folders | Page::Join) && self.scroll[which].dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) && !self.typing => match self.page {
                Page::List => {
                    self.sought = self.find.text().to_string();
                    self.unfocus();
                    if self.sought.is_empty() {
                        let f = self.at.clone();
                        self.enter(f);
                    } else {
                        self.rows.clear();
                        self.scroll[0] = Scroll::default();
                        self.fetch();
                    }
                }
                Page::Join | Page::Write => {
                    // On to the next field.
                    let mut f = self.fields();
                    let i = f.iter().position(|x| x.focused);
                    if let Some(i) = i {
                        f[i].focused = false;
                        if i + 1 < f.len() {
                            f[i + 1].focused = true;
                        } else if self.page == Page::Write {
                            self.typing = true;
                        } else {
                            self.join();
                        }
                    }
                }
                _ => {}
            },
            Ev::Key(k) if self.typing => drop(self.body.key(cx.text, k)),
            Ev::Key(k) => {
                for f in self.fields() {
                    f.key(cx, k);
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.note.is_some() || self.ask.as_ref().is_some_and(Ask::moving)
    }

    fn wakeup(&self) -> Option<Duration> {
        (self.list.busy() || self.dirs.busy() || self.open.busy() || self.joined.busy() || self.guess.busy() || self.sending.busy() || self.quiet.busy() || !self.due.is_empty()).then(|| Duration::from_millis(80))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some((of, r)) = self.list.take() {
            new = true;
            if of == format!("{}\n{}\n{}", self.id(), self.at.path, self.sought) {
                match r.strip_prefix('!') {
                    Some(e) => self.say(e),
                    None => {
                        self.rows = rows(&r);
                        self.all = self.rows.len() < self.count;
                    }
                }
            }
            if let Some(r) = self.rows.iter().find(|r| r.uid == self.wanted).cloned() {
                self.wanted.clear();
                self.read(r);
            }
        }
        if let Some(r) = self.dirs.take() {
            self.take_folders(&r);
            new = true;
        }
        if let Some((row, r)) = self.open.take() {
            new = true;
            if let Some(e) = r.strip_prefix('!') {
                self.wrong = e.into();
            } else if self.page == Page::Letter && self.letter.row.uid == row.uid {
                self.wrong.clear();
                let mut lines = r.lines();
                let f: Vec<String> = lines.next().unwrap_or("").split('\t').map(str::to_string).collect();
                if f.len() > 9 {
                    let at = f[5].parse::<i64>().ok().filter(|t| *t > 0).unwrap_or(row.at);
                    self.letter = Letter { from: if f[0].is_empty() { f[1].clone() } else { f[0].clone() }, address: f[1].clone(), to: f[2].clone(), cc: f[3].clone(), subject: f[4].clone(), at, id: f[6].clone(), chain: f[7].clone(), reply: f[8].clone(), far: f[9] == "1", files: Vec::new(), row: row.clone() };
                }
                for x in lines {
                    let f: Vec<&str> = x.split('\t').collect();
                    if f.len() > 2 {
                        self.letter.files.push((f[0].into(), f[1].into(), f[2].parse().unwrap_or(0)));
                    }
                }
                sys::part("show", "");
                if !row.seen {
                    self.mark(&row, "\\Seen", true);
                }
            }
        }
        if let Some(r) = self.guess.take() {
            new = true;
            self.take_guess(r);
            if !self.servers && self.wrong.is_empty() {
                // Found: on with it.
                self.servers = true;
                self.join();
                self.servers = false;
            }
        }
        if let Some(r) = self.joined.take() {
            new = true;
            if let Some(e) = r.strip_prefix('!') {
                self.wrong = format!("{} {e}", l("The server said:", "Serwer odpowiedział:"));
            } else {
                self.join.iter_mut().for_each(|f| f.edit.set(""));
                self.who = usize::MAX;
                self.load();
                self.slide.moved(true);
            }
        }
        if let Some(r) = self.sending.take() {
            new = true;
            match r.strip_prefix('!') {
                Some(e) => self.wrong = e.into(),
                None => {
                    self.say(r.strip_prefix('?').map_or(l("Sent", "Wysłano").to_string(), str::to_string));
                    if !self.answers.0.is_empty() {
                        let r = self.letter.row.clone();
                        self.later("flag", format!("{}\n{}\n{}\n+\\Answered", self.id(), self.at.path, r.uid));
                        self.rows.iter_mut().filter(|x| x.uid == r.uid).for_each(|x| x.answered = true);
                    }
                    self.leave();
                }
            }
        }
        if let Some(r) = self.quiet.take() {
            if let Some(e) = r.strip_prefix('!') {
                self.say(e);
                // What is shown may not be true any more.
                self.fetch();
                new = true;
            }
        }
        if !self.due.is_empty() && !self.quiet.busy() {
            let (verb, arg) = self.due.remove(0);
            self.quiet.start(move || sys::part(&verb, &arg));
        }
        new || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "files" => {
                self.files = arg.lines().filter_map(|l| l.split_once('\t').map(|(n, z)| (n.to_string(), z.parse().unwrap_or(0)))).collect();
            }
            "big" => self.say(format!("{}: {arg}", l("Too big for a letter", "Za duży na list"))),
            "open" if self.accounts.is_empty() => {}
            "open" => {
                if let Some(r) = arg.strip_prefix("write\t") {
                    let f: Vec<String> = r.split('\t').map(|t| t.replace('\u{2028}', "\n")).collect();
                    if f.len() > 3 {
                        self.letter = Letter::default();
                        self.write(&f[0], &f[1], &f[2], &f[3]);
                    }
                } else if let Some((id, uid)) = arg.strip_prefix("read ").and_then(|r| r.split_once('/')) {
                    if let Some(i) = self.accounts.iter().position(|a| a.id == id) {
                        self.hide();
                        self.who = i;
                        self.wanted = uid.into();
                        self.load();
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
    fn one_mark_is_enough() {
        assert_eq!(subject("Re", "RE: Odp: hej"), "Re: hej");
        assert_eq!(subject("Fwd", "Zdjęcia"), "Fwd: Zdjęcia");
    }
}
