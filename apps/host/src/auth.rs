//! Two-step codes. The secrets lie encrypted in the Java half (`Codes`).

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::pocket::{self, l, plural, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
struct Key {
    who: String,
    name: String,
    secret: Vec<u8>,
    algo: &'static str,
    digits: u32,
    /// Seconds a code lives; 0: a new one for each press, counted.
    period: u64,
    count: u64,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}

fn base32(s: &str) -> Option<Vec<u8>> {
    let (mut acc, mut n, mut out) = (0u32, 0, Vec::new());
    for c in s.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u32 - 65,
            c @ '2'..='7' => c as u32 - 24,
            _ => return None,
        };
        acc = (acc << 5 | v) & 0xfff;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn to32(b: &[u8]) -> String {
    let (mut acc, mut n, mut out) = (0u32, 0, String::new());
    let mut put = |v: u32| out.push(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(v & 31) as usize] as char);
    for x in b {
        acc = (acc << 8 | *x as u32) & 0xffff;
        n += 8;
        while n >= 5 {
            n -= 5;
            put(acc >> n);
        }
    }
    if n > 0 {
        put(acc << (5 - n));
    }
    out
}

fn base64(s: &str) -> Vec<u8> {
    let (mut acc, mut n, mut out) = (0u32, 0, Vec::new());
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - 65,
            b'a'..=b'z' => c - 71,
            b'0'..=b'9' => c + 4,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        acc = (acc << 6 | v as u32) & 0xffff;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    out
}

/// %20 and the like.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 2;
            }
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn algo(s: &str) -> &'static str {
    match s.to_ascii_uppercase().replace("HMAC", "").trim_start_matches('-') {
        "SHA256" => "SHA256",
        "SHA512" => "SHA512",
        "MD5" => "MD5",
        _ => "SHA1",
    }
}

/// One `otpauth://` address.
fn uri(s: &str) -> Option<Key> {
    let rest = s.trim().strip_prefix("otpauth://")?;
    let (kind, rest) = rest.split_once('/')?;
    let (label, query) = rest.split_once('?')?;
    let label = unescape(label);
    let mut k = Key { who: String::new(), name: label.clone(), secret: Vec::new(), algo: "SHA1", digits: 6, period: if kind == "hotp" { 0 } else { 30 }, count: 0 };
    if let Some((w, n)) = label.split_once(':') {
        (k.who, k.name) = (w.trim().into(), n.trim().into());
    }
    for (n, v) in query.split('&').filter_map(|p| p.split_once('=')) {
        let v = unescape(v);
        match n {
            "secret" => k.secret = base32(&v)?,
            "issuer" if !v.is_empty() => k.who = v.replace('+', " "),
            "algorithm" => k.algo = algo(&v),
            "digits" => k.digits = v.parse().ok().filter(|d| (4..=10).contains(d))?,
            "period" if k.period > 0 => k.period = v.parse().ok().filter(|p| (1..=3600).contains(p))?,
            "counter" => k.count = v.parse().ok()?,
            _ => {}
        }
    }
    (!k.secret.is_empty()).then_some(k)
}

/// A protobuf message as its fields: number, a number, bytes.
fn proto(b: &[u8]) -> Vec<(u64, u64, &[u8])> {
    fn var(b: &[u8], i: &mut usize) -> Option<u64> {
        let (mut v, mut n) = (0u64, 0);
        loop {
            let x = *b.get(*i)?;
            *i += 1;
            v |= ((x & 127) as u64) << n;
            n += 7;
            if x < 128 {
                return Some(v);
            }
            if n > 63 {
                return None;
            }
        }
    }
    let (mut i, mut out) = (0, Vec::new());
    while let Some(tag) = var(b, &mut i) {
        let Some(v) = var(b, &mut i) else { break };
        match tag & 7 {
            0 => out.push((tag >> 3, v, &b[..0])),
            2 => {
                let Some(d) = i.checked_add(v as usize).and_then(|e| b.get(i..e)) else { break };
                i += d.len();
                out.push((tag >> 3, 0, d));
            }
            _ => break,
        }
    }
    out
}

/// What Google Authenticator puts in its export codes.
fn moved(s: &str) -> Vec<Key> {
    let Some((_, data)) = s.split_once("data=") else { return Vec::new() };
    let all = base64(&unescape(data.split('&').next().unwrap_or("")));
    let mut out = Vec::new();
    for (_, _, one) in proto(&all).into_iter().filter(|f| f.0 == 1) {
        let mut k = Key { who: String::new(), name: String::new(), secret: Vec::new(), algo: "SHA1", digits: 6, period: 30, count: 0 };
        for (n, v, d) in proto(one) {
            let text = || String::from_utf8_lossy(d).into_owned();
            match n {
                1 => k.secret = d.to_vec(),
                2 => k.name = text(),
                3 => k.who = text(),
                4 => k.algo = ["SHA1", "SHA1", "SHA256", "SHA512", "MD5"][(v as usize).min(4)],
                5 => k.digits = if v == 2 { 8 } else { 6 },
                6 if v == 1 => k.period = 0,
                7 => k.count = v,
                _ => {}
            }
        }
        if let Some((w, n)) = k.name.clone().split_once(':') {
            if k.who.is_empty() || k.who == w {
                (k.who, k.name) = (w.into(), n.trim().into());
            }
        }
        if !k.secret.is_empty() {
            out.push(k);
        }
    }
    out
}

fn read(text: &str) -> Vec<Key> {
    let t = text.trim();
    if t.starts_with("otpauth-migration:") {
        return moved(t);
    }
    if t.starts_with('{') {
        return sys::part("aegis", t).lines().filter_map(uri).collect();
    }
    t.lines().filter_map(uri).collect()
}

fn write(k: &Key) -> String {
    let label = if k.who.is_empty() { escape(&k.name) } else { format!("{}:{}", escape(&k.who), escape(&k.name)) };
    let tail = if k.period > 0 { format!("period={}", k.period) } else { format!("counter={}", k.count) };
    format!("otpauth://{}/{label}?secret={}&issuer={}&algorithm={}&digits={}&{tail}", if k.period > 0 { "totp" } else { "hotp" }, to32(&k.secret), escape(&k.who), k.algo, k.digits)
}

fn digits(mac: &[u8], n: u32) -> String {
    if mac.len() < 16 {
        return String::new();
    }
    let at = (mac[mac.len() - 1] & 15) as usize;
    let v = mac.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0] & 127, b[1], b[2], b[3]]));
    format!("{:0w$}", v as u64 % 10u64.pow(n), w = n as usize)
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Add,
    Key(usize),
    Menu(usize),
    More,
    Unlock,
    Field(usize),
    Save,
    Back,
}

#[derive(Clone, Debug)]
enum Act {
    Scan,
    Picture,
    Type,
    Take(Vec<Key>),
    Edit(usize),
    Delete(usize),
    Really(usize),
    Lock,
    Export,
}

pub struct Auth {
    keys: Vec<Key>,
    /// The code shown for each and what it was counted from.
    codes: Vec<(u64, String)>,
    lock: bool,
    shut: bool,
    broken: bool,
    form: Option<(Option<usize>, [Line; 3], bool)>,
    note: Option<(String, Instant)>,
    export: bool,
    scroll: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

fn now() -> u64 {
    pocket::now_ms() as u64 / 1000
}

impl Auth {
    pub fn new() -> Auth {
        let mut a = Auth {
            keys: Vec::new(),
            codes: Vec::new(),
            lock: false,
            shut: false,
            broken: false,
            form: None,
            note: None,
            export: false,
            scroll: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        let text = sys::part("load", "");
        a.broken = text == "!";
        for line in text.lines() {
            if line == "lock" {
                a.lock = true;
            } else if let Some(k) = uri(line) {
                a.keys.push(k);
            }
        }
        if a.lock {
            a.shut = sys::part("lock", "") != "open";
        }
        a
    }

    fn save(&mut self) {
        let mut out = if self.lock { "lock\n".to_string() } else { String::new() };
        for k in &self.keys {
            out += &write(k);
            out.push('\n');
        }
        if sys::part("save", &out).is_empty() {
            self.say(l("Could not be saved", "Nie udało się zapisać"));
        }
        self.codes.clear();
    }

    fn say(&mut self, t: &str) {
        self.note = Some((t.into(), Instant::now()));
    }

    fn code(&mut self, i: usize) -> String {
        let k = &self.keys[i];
        let from = if k.period > 0 { now() / k.period } else { k.count };
        self.codes.resize(self.keys.len(), (u64::MAX, String::new()));
        if self.codes[i].0 != from {
            let mac = unhex(&sys::part("mac", &format!("{}\n{}\n{from}", k.algo, hex(&k.secret))));
            self.codes[i] = (from, digits(&mac, k.digits));
        }
        self.codes[i].1.clone()
    }

    fn form(&mut self, i: Option<usize>) {
        let k = i.map(|i| self.keys[i].clone());
        let t = |f: fn(&Key) -> &String| k.as_ref().map_or(String::new(), |k| f(k).clone());
        let mut lines = [Line::new(&t(|k| &k.who), l("Service", "Serwis"), g::PUBLIC), Line::new(&t(|k| &k.name), l("Account", "Konto"), g::PERSON), Line::new("", l("Key", "Klucz"), g::KEY)];
        lines[0].focused = true;
        self.form = Some((i, lines, false));
        self.slide.moved(true);
        sys::call_bool("setKeyboard", true);
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Add => {
                self.ask = Some(Ask::new(
                    l("Add an account", "Dodaj konto"),
                    l("Codes exported from Google Authenticator and files from Aegis work too", "Działają też kody z eksportu Google Authenticatora i pliki z Aegisa"),
                    vec![
                        (g::QR_CODE_SCANNER, l("Scan a code", "Zeskanuj kod").into(), Act::Scan),
                        (g::IMAGE, l("From a picture or a file", "Z obrazka lub pliku").into(), Act::Picture),
                        (g::EDIT, l("Type the key", "Wpisz klucz").into(), Act::Type),
                    ],
                ))
            }
            Hit::Key(i) => {
                if self.keys[i].period == 0 {
                    self.keys[i].count += 1;
                    self.save();
                }
                let code = self.code(i);
                sys::part("copy", &code);
                self.say(l("Copied", "Skopiowano"));
            }
            Hit::Menu(i) => {
                let k = &self.keys[i];
                self.ask = Some(Ask::new(if k.who.is_empty() { k.name.clone() } else { k.who.clone() }, "", vec![(g::EDIT, l("Rename", "Zmień nazwę").into(), Act::Edit(i)), (g::DELETE, l("Delete", "Usuń").into(), Act::Delete(i))]));
            }
            Hit::More => {
                let lock = if self.lock { l("Open without the fingerprint", "Otwieraj bez odcisku") } else { l("Open with the fingerprint", "Otwieraj odciskiem") };
                let mut rows = vec![(g::FINGERPRINT, lock.to_string(), Act::Lock)];
                if !self.keys.is_empty() {
                    rows.push((g::DOWNLOAD, l("Save a copy to a file", "Zapisz kopię do pliku").into(), Act::Export));
                }
                self.ask = Some(Ask::new(l("Codes", "Kody"), "", rows));
            }
            Hit::Unlock => self.shut = sys::part("lock", "") != "open",
            Hit::Save => {
                let Some((i, lines, wrong)) = &mut self.form else { return };
                let (who, name) = (lines[0].text().to_string(), lines[1].text().to_string());
                match *i {
                    Some(i) => (self.keys[i].who, self.keys[i].name) = (who, name),
                    None => match base32(lines[2].text()) {
                        Some(secret) => self.keys.push(Key { who, name, secret, algo: "SHA1", digits: 6, period: 30, count: 0 }),
                        None => {
                            *wrong = true;
                            return;
                        }
                    },
                }
                self.save();
                self.back();
            }
            Hit::Back => self.back(),
            Hit::Field(_) => {}
        }
    }

    fn back(&mut self) {
        if self.form.take().is_some() {
            self.slide.moved(false);
            sys::call_bool("setKeyboard", false);
        }
    }

    fn chosen(&mut self, a: Act) {
        match a {
            Act::Scan => drop(sys::part("scan", "")),
            Act::Picture => drop(sys::part("picture", "")),
            Act::Type => self.form(None),
            Act::Take(new) => {
                for k in new {
                    if !self.keys.iter().any(|o| o.secret == k.secret && o.name == k.name) {
                        self.keys.push(k);
                    }
                }
                self.save();
            }
            Act::Edit(i) => self.form(Some(i)),
            Act::Delete(i) => {
                self.ask = Some(Ask::new(
                    l("Delete this account?", "Usunąć to konto?"),
                    l("Turn two-step login off in the service first, or you may lose the way in", "Najpierw wyłącz logowanie dwuetapowe w serwisie, inaczej możesz stracić dostęp"),
                    vec![(g::DELETE, l("Delete", "Usuń").into(), Act::Really(i))],
                ))
            }
            Act::Really(i) => {
                self.keys.remove(i);
                self.save();
            }
            Act::Lock => {
                self.lock = !self.lock;
                self.save();
            }
            // Out only past the fingerprint.
            Act::Export => {
                self.export = true;
                if sys::part("lock", "") == "open" {
                    self.told("open_up\n");
                }
            }
        }
    }
}

impl App for Auth {
    fn app_id(&self) -> &'static str {
        "leafy-auth"
    }
    fn title(&self) -> String {
        l("Codes", "Kody").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let start = ui.scene.cmds.len();
        let mut page = area;
        if self.shut {
            let r = pocket::empty(ui, page, g::LOCK, l("The codes are locked", "Kody są zablokowane"), l("Unlock", "Odblokuj"));
            self.hits.add(r, Hit::Unlock);
        } else if let Some((i, lines, wrong)) = &mut self.form {
            pocket::head(ui, &mut self.hits, &mut page, if i.is_some() { l("Rename", "Zmień nazwę") } else { l("Type the key", "Wpisz klucz") }, Some(Hit::Back), &[]);
            let n = if i.is_some() { 2 } else { 3 };
            for (k, line) in lines.iter_mut().take(n).enumerate() {
                let r = Rect::new(page.x + PAD * s, page.y + 10.0 * s + k as f32 * 64.0 * s, page.w - 2.0 * PAD * s, 54.0 * s);
                line.paint(ui, &format!("f{k}"), r);
                self.hits.add(r, Hit::Field(k));
            }
            let y = page.y + 14.0 * s + n as f32 * 64.0 * s;
            if *wrong {
                ui::label(ui, l("The key has letters A–Z and digits 2–7", "Klucz ma litery A–Z i cyfry 2–7"), BOLD, 14.0, page.x + 26.0 * s, y + 10.0 * s, c.error, page);
            }
            let r = Rect::new(page.right() - PAD * s - 140.0 * s, y + 28.0 * s, 140.0 * s, 48.0 * s);
            ui::pill_button(ui, "save", r, None, l("Save", "Zapisz"), true);
            self.hits.add(r, Hit::Save);
        } else {
            pocket::head(ui, &mut self.hits, &mut page, l("Codes", "Kody"), None, &[(g::MORE_VERT, Hit::More)]);
            let list = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h);
            if self.keys.is_empty() {
                let t = if self.broken { l("The saved codes cannot be read", "Nie da się odczytać zapisanych kodów") } else { l("Codes for logging in will be here", "Tu będą kody do logowania") };
                pocket::empty(ui, list, g::PASSWORD, t, "");
            }
            let (row, gap) = (92.0 * s, 3.0 * s);
            let n = self.keys.len();
            self.scroll.fit(list, n as f32 * (row + gap) + 96.0 * s);
            let at = ui.scene.cmds.len();
            for i in 0..n {
                let r = Rect::new(list.x, list.y - self.scroll.at + i as f32 * (row + gap), list.w, row);
                if r.bottom() < list.y || r.y > list.bottom() {
                    continue;
                }
                let code = self.code(i);
                let k = self.keys[i].clone();
                let ink = pocket::plate(ui, &format!("k{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
                self.hits.add_in(r, list, Hit::Key(i));
                let title = if k.who.is_empty() { &k.name } else { &k.who };
                let face = Rect::new(r.x + 14.0 * s, r.y + 23.0 * s, 46.0 * s, 46.0 * s);
                pocket::face(ui, face, title, None);
                let x = face.right() + 14.0 * s;
                let line = if k.who.is_empty() || k.name.is_empty() { title.clone() } else { format!("{} · {}", k.who, k.name) };
                let line = ui::fit(ui, &line, BOLD, 13.5, r.right() - x - 54.0 * s);
                ui::label(ui, &line, BOLD, 13.5, x, r.y + 24.0 * s, c.on_surface_variant, list);
                // In two halves, easier to keep in the head.
                let half = code.len().div_ceil(2);
                let left = if k.period > 0 { k.period - now() % k.period } else { 0 };
                let hot = k.period > 0 && left <= 5;
                let shown = format!("{} {}", &code[..half], &code[half..]);
                ui::label(ui, &shown, BOLD, 29.0, x, r.y + 53.0 * s, if hot { c.error } else { ink }, list);
                if k.period > 0 {
                    let track = Rect::new(x, r.y + 77.0 * s, r.right() - x - 18.0 * s, 4.0 * s);
                    crate::kit::bar(ui, track, left as f32 / k.period as f32, if hot { c.error } else { c.primary });
                } else {
                    ui::icon(ui, Rect::new(r.right() - 84.0 * s, r.y + 36.0 * s, 24.0 * s, 24.0 * s), g::REFRESH, 20.0, c.primary);
                }
                let m = Rect::new(r.right() - 50.0 * s, r.y + 10.0 * s, 44.0 * s, 44.0 * s);
                ui::icon(ui, m, g::MORE_VERT, 21.0, c.on_surface_variant);
                self.hits.add_in(m, list, Hit::Menu(i));
            }
            ui::clip_page(ui, at, list);
            self.scroll.bar(ui);
            let r = pocket::fab(ui, area, g::ADD, l("Add", "Dodaj"));
            self.hits.add(r, Hit::Add);
        }
        self.slide.apply(ui, start);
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
                Answer::This(t) => {
                    self.ask = None;
                    self.chosen(t);
                }
            }
            return;
        }
        if self.form.is_none() && self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => {
                if let Some(Hit::Key(i)) = self.hits.at(*x, *y) {
                    self.act(Hit::Menu(i));
                }
            }
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if let (Some((_, lines, _)), Some(Hit::Field(_))) = (&mut self.form, &self.pressed) {
                    for line in lines.iter_mut() {
                        line.press(cx, *x, *y);
                    }
                    sys::call_bool("setKeyboard", true);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if was.is_some() && was == self.hits.at(*x, *y) && !self.scroll.dragged() {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) => {
                let Some((i, lines, _)) = &mut self.form else { return };
                let n = if i.is_some() { 2 } else { 3 };
                if matches!(k.sym, sym::RETURN | sym::KP_ENTER | sym::TAB) {
                    let at = lines.iter().position(|l| l.focused).unwrap_or(0);
                    if at + 1 == n {
                        return self.act(Hit::Save);
                    }
                    (lines[at].focused, lines[at + 1].focused) = (false, true);
                } else {
                    for line in lines.iter_mut() {
                        line.key(cx, k);
                    }
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(|a| a.moving()) || self.note.is_some()
    }

    fn wakeup(&self) -> Option<Duration> {
        (!self.shut && !self.keys.is_empty()).then(|| Duration::from_millis(1000 - pocket::now_ms() as u64 % 1000 + 5))
    }

    fn poll(&mut self) -> bool {
        !self.keys.is_empty() || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "open" => {
                let new = read(arg.strip_prefix("add ").unwrap_or(arg));
                if new.is_empty() {
                    return self.told("trouble\n");
                }
                let names: Vec<String> = new.iter().map(|k| if k.who.is_empty() { k.name.clone() } else if k.name.is_empty() { k.who.clone() } else { format!("{} · {}", k.who, k.name) }).collect();
                let title = if leafy_core::i18n::is_polish() { format!("Dodać {}?", plural(new.len(), "konto", "konta", "kont")) } else { format!("Add {}?", plural(new.len(), "account", "accounts", "accounts")) };
                self.ask = Some(Ask::new(title, names.join("\n"), vec![(g::ADD, l("Add", "Dodaj").into(), Act::Take(new))]));
            }
            "trouble" => self.say(l("There are no codes in it", "Nie ma w tym kodów")),
            "hidden" => {
                self.shut |= self.lock;
                self.export = false;
            }
            "shown" if self.shut => self.act(Hit::Unlock),
            "open_up" if self.export => {
                self.export = false;
                let all: Vec<String> = self.keys.iter().map(write).collect();
                sys::part("export", &all.join("\n"));
            }
            "open_up" => self.shut = false,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_there_and_back() {
        let k = uri("otpauth://totp/ACME%20Co:john@example.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA256&digits=8&period=60").unwrap();
        assert_eq!((k.who.as_str(), k.name.as_str(), k.algo, k.digits, k.period), ("ACME Co", "john@example.com", "SHA256", 8, 60));
        assert_eq!(uri(&write(&k)), Some(k));
        assert_eq!(to32(&base32("JBSWY3DPEHPK3PXP").unwrap()), "JBSWY3DPEHPK3PXP");
    }

    #[test]
    fn the_standard_s_example() {
        // RFC 4226, appendix D, count 0.
        assert_eq!(digits(&unhex("cc93cf18508d94934c64b65d8ba7667fb7cde4b0"), 6), "755224");
    }

    #[test]
    fn google_s_export() {
        // One account: secret "Hello!\xde\xad\xbe\xef", name "a:b", issuer "a", SHA1, six digits, totp.
        let k = moved("otpauth-migration://offline?data=ChoKCkhlbGxvId6tvu8SA2E6YhoBYSABKAEwAhAB");
        assert_eq!(k.len(), 1);
        assert_eq!((k[0].who.as_str(), k[0].name.as_str(), to32(&k[0].secret).as_str(), k[0].period), ("a", "b", "JBSWY3DPEHPK3PXP", 30));
    }
}
