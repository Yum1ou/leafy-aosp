//! LeafyUI's on-screen keyboard as Android's: the same keys, painted by the
//! same code. Java (`Keyboard`) tells what kind of field it is and passes on
//! what was typed.

use crate::app::{App, Cx, Ev, Finger, Tip, Ui};
use crate::sys;
use leafy_core::layout::Rect;
use leafy_shell::osk::{Osk, Out, Page, Purpose, KEY_BACKSPACE};
use crate::words::{self, Words};
use crate::g;
use crate::pocket::l;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

/// dp. `metrics` in `osk` turns this screen height into 52 dp keys.
const SCREEN: f32 = 765.0;

pub struct Keyboard {
    osk: Osk,
    moving: bool,
    /// What pops up now, as a digest; 0: nothing.
    popped: u64,
    /// How large the keys are; 1: 52 dp.
    size: f32,
    words: Words,
    loading: Option<Receiver<Words>>,
    /// Whether words are wanted in this field, and may be remembered.
    offers: bool,
    learns: bool,
    before: String,
    list: Vec<String>,
    /// What was copied or came in a message: the kind and the text.
    chip: Option<(String, String)>,
    /// Fingers on the row over the keys, and what it holds.
    hits: Vec<(Rect, Pick)>,
    held: Option<(i32, usize)>,
    pressed: Option<Pick>,
    spaced: bool,
    /// The emoji used most: a row of them, how often each was used, and what draws them.
    faces: bool,
    row: Vec<char>,
    counts: Vec<(char, u32)>,
    pad: leafy_shell::emojipad::EmojiPad,
    /// The row of quick things, and what was copied lately.
    tools: bool,
    past: Vec<String>,
    since: Instant,
    again: Instant,
}

const TOOLS: f32 = 42.0;
/// What the row does: the name Java knows, and its icon.
const QUICK: [(&str, char); 9] = [
    ("list", g::ASSIGNMENT),
    ("all", g::SELECT_ALL),
    ("cut", g::CONTENT_CUT),
    ("copy", g::CONTENT_COPY),
    ("paste", g::CONTENT_PASTE),
    ("undo", g::UNDO),
    ("redo", g::REDO),
    ("left", g::ARROW_BACK),
    ("right", g::ARROW_FORWARD),
];
/// A copied text held this long is forgotten; an arrow goes on.
const HOLD: std::time::Duration = std::time::Duration::from_millis(500);

/// Until there are some of one's own.
const FIRST: &str = "😂🥰😭😅👍🙏🔥🥺😊🎉";
const FACES: f32 = 42.0;

fn often() -> PathBuf {
    memory().with_file_name("emoji-often")
}

/// The emoji a text is, if it is one.
fn face(t: &str) -> Option<char> {
    let mut c = t.chars().filter(|c| *c != '\u{fe0f}');
    c.next().filter(|ch| c.next().is_none() && leafy_shell::emojipad::KINDS.iter().any(|k| k.1.contains(*ch)))
}

#[derive(Clone)]
enum Pick {
    Word(String),
    Chip,
    Face(char),
    Tool(usize),
    Past(usize),
}

fn memory() -> PathBuf {
    leafy_core::paths::config_file().with_file_name("words")
}

impl Keyboard {
    pub fn new() -> Keyboard {
        let mut osk = Osk::default();
        osk.bare = true;
        osk.show(Purpose::Text, true, None);
        // Android slides the window in; the keys are in their places.
        osk.tick(Instant::now(), 0.0, false);
        Keyboard { osk, moving: false, popped: 0, size: 1.0, words: Words::default(), loading: None, offers: false, learns: false, before: String::new(), list: Vec::new(), chip: None, hits: Vec::new(), held: None, pressed: None, spaced: false, faces: false, row: Vec::new(), counts: Vec::new(), pad: Default::default(), tools: false, past: Vec::new(), since: Instant::now(), again: Instant::now() }
    }

    /// The letter over a finger reaches out of the window: a window of its
    /// own shows it, painted here.
    fn pop(&mut self, ui: &mut Ui, screen: Rect) {
        if !self.osk.pops() {
            if std::mem::take(&mut self.popped) != 0 {
                sys::pop(&[], 0, 0, 0, 0);
            }
            return;
        }
        let s = ui.scale;
        // The upper keys and a row over them, moved to the top of a picture.
        let top = self.osk.panel.y - 74.0 * s;
        let (w, h) = (screen.w.round(), (self.osk.panel.h * 0.8 + 74.0 * s).round());
        let mut scene = leafy_render::Scene::new();
        scene.clear(w, h);
        self.osk.paint_pops(ui.theme, ui.text, ui.quads, &mut scene, s);
        scene.transform_from(0, (0.0, 0.0), 1.0, 0.0, -top);
        scene.flat_glass();
        let now = crate::damage::digest(&crate::damage::signatures(&scene)).max(1);
        if now == std::mem::replace(&mut self.popped, now) {
            return;
        }
        let mut canvas = leafy_render::software::Canvas::new(w as u32, h as u32);
        canvas.paint(&scene, ui.text.atlas());
        for px in canvas.pixels.chunks_exact_mut(4) {
            let a = px[3] as u32;
            for c in &mut px[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        sys::pop(&canvas.pixels, w as i32, h as i32, screen.x as i32, top.round() as i32);
    }

    /// The lists take a moment to read: not on the way of the first key.
    fn load(&mut self) {
        if self.offers && self.words.is_empty() && self.loading.is_none() {
            let (to, from) = std::sync::mpsc::channel();
            self.loading = Some(from);
            let polish = leafy_core::i18n::is_polish();
            std::thread::spawn(move || {
                let mut w = Words::load(polish);
                w.restore(&std::fs::read_to_string(memory()).unwrap_or_default());
                let _ = to.send(w);
            });
        }
    }

    fn think(&mut self) {
        self.list.clear();
        if self.offers && !self.words.is_empty() {
            let (word, last) = words::parts(&self.before);
            self.list = self.words.offer(word, last);
        }
    }

    /// Which emoji stand in the row: settled when the keyboard comes, so
    /// that they do not jump about under the finger.
    fn settle(&mut self) {
        if self.counts.is_empty() {
            let text = std::fs::read_to_string(often()).unwrap_or_default();
            self.counts = text.lines().filter_map(|l| Some((l.chars().next()?, l[l.chars().next()?.len_utf8()..].trim().parse().ok()?))).collect();
        }
        self.counts.sort_by_key(|c| std::cmp::Reverse(c.1));
        self.row = self.counts.iter().map(|c| c.0).collect();
        let more: Vec<char> = FIRST.chars().filter(|c| !self.row.contains(c)).collect();
        self.row.extend(more);
        self.row.truncate(9);
    }

    fn count(&mut self, ch: char) {
        match self.counts.iter_mut().find(|c| c.0 == ch) {
            Some(c) => c.1 += 1,
            None => self.counts.push((ch, 1)),
        }
        if self.learns {
            let _ = std::fs::write(often(), self.counts.iter().map(|(c, n)| format!("{c} {n}\n")).collect::<String>());
        }
    }

    fn learn(&mut self) {
        let (word, last) = words::parts(&self.before);
        if self.offers && self.learns && !word.is_empty() {
            let (word, last) = (word.to_string(), last.to_string());
            self.words.learn(&last, &word);
        }
    }

    fn keep(&mut self) {
        if std::mem::take(&mut self.words.learned) {
            let _ = std::fs::write(memory(), self.words.save());
        }
    }

    /// Words, or what was copied, over the keys.
    fn paint_strip(&mut self, ui: &mut Ui) {
        self.hits.clear();
        if self.osk.strip <= 0.0 {
            return;
        }
        let s = ui.scale;
        let p = self.osk.panel;
        let top = if self.tools { TOOLS } else { 0.0 };
        if self.tools {
            self.paint_tools(ui, Rect::new(p.x + 8.0 * s, p.y + 5.0 * s, p.w - 16.0 * s, TOOLS * s));
        }
        let row = Rect::new(p.x + 8.0 * s, p.y + (5.0 + top) * s, p.w - 16.0 * s, (self.osk.strip - top - if self.faces { FACES } else { 0.0 }) * s);
        if self.faces && !self.row.is_empty() {
            let w = row.w / self.row.len() as f32;
            let d = 27.0 * s;
            for (i, ch) in self.row.clone().into_iter().enumerate() {
                let r = Rect::new(row.x + i as f32 * w, row.bottom(), w, (FACES - 2.0) * s);
                let on = self.held.is_some_and(|h| matches!(self.pressed, Some(Pick::Face(c)) if c == ch) && h.0 >= 0);
                let d = if on { d * 0.86 } else { d };
                self.pad.draw(ui.scene, ch, Rect::new(r.x + (r.w - d) * 0.5, r.y + (r.h - d) * 0.5, d, d));
                self.hits.push((r, Pick::Face(ch)));
            }
        }
        if row.h < 20.0 * s {
            return;
        }
        let ink = ui.theme.roles.on_surface;
        let typing = !words::parts(&self.before).0.is_empty() && self.offers;
        let px = 16.0;
        if let (Some((kind, text)), false) = (&self.chip, typing) {
            let shown = crate::ui::fit(ui, text, leafy_shell::fonts::MEDIUM, px, row.w * 0.7);
            let w = ui.text.measure(&shown, leafy_shell::fonts::MEDIUM, px * s) + 58.0 * s;
            let r = Rect::new(row.x + (row.w - w) * 0.5, row.y + 4.0 * s, w, row.h - 8.0 * s);
            ui.scene.push_solid(r, r.h * 0.5, ink.with_alpha(if matches!(self.pressed, Some(Pick::Chip)) { 0.2 } else { 0.1 }));
            let d = 20.0;
            let sign = if kind == "code" { g::PASSWORD } else { g::CONTENT_PASTE };
            crate::ui::icon(ui, Rect::new(r.x + 14.0 * s, r.y + (r.h - d * s) * 0.5, d * s, d * s), sign, d, ui.theme.roles.primary);
            crate::ui::label(ui, &shown, leafy_shell::fonts::MEDIUM, px, r.x + 42.0 * s, r.y + r.h * 0.5, ink, r);
            self.hits.push((r, Pick::Chip));
            return;
        }
        let n = self.list.len().max(1) as f32;
        for (i, w) in self.list.clone().into_iter().enumerate() {
            // The best one in the middle, where the thumb is nearest.
            let at = if self.list.len() == 3 { [1.0, 0.0, 2.0][i] } else { i as f32 };
            let r = Rect::new(row.x + at * row.w / n, row.y, row.w / n, row.h);
            if matches!(&self.pressed, Some(Pick::Word(p)) if *p == w) {
                ui.scene.push_solid(Rect::new(r.x + 4.0 * s, r.y + 4.0 * s, r.w - 8.0 * s, r.h - 8.0 * s), (r.h - 8.0 * s) * 0.3, ink.with_alpha(0.12));
            }
            let shown = crate::ui::fit(ui, &w, leafy_shell::fonts::MEDIUM, px, r.w - 16.0 * s);
            let tw = ui.text.measure(&shown, leafy_shell::fonts::MEDIUM, px * s);
            crate::ui::label(ui, &shown, leafy_shell::fonts::MEDIUM, px, r.x + (r.w - tw) * 0.5, r.y + r.h * 0.5, if i == 0 { ink } else { ink.with_alpha(0.75) }, r);
            self.hits.push((r, Pick::Word(w)));
        }
    }

    fn paint_tools(&mut self, ui: &mut Ui, row: Rect) {
        let s = ui.scale;
        let (ink, on) = (ui.theme.roles.on_surface, ui.theme.roles.primary);
        let w = row.w / QUICK.len() as f32;
        for (i, (name, sign)) in QUICK.iter().enumerate() {
            let r = Rect::new(row.x + i as f32 * w, row.y, w, row.h);
            if matches!(self.pressed, Some(Pick::Tool(t)) if t == i) {
                let d = 36.0 * s;
                ui.scene.push_solid(Rect::new(r.x + (r.w - d) * 0.5, r.y + (r.h - d) * 0.5, d, d), d * 0.3, ink.with_alpha(0.14));
            }
            let d = 22.0;
            let open = *name == "list" && self.osk.page == Page::Clear;
            crate::ui::icon(ui, Rect::new(r.x + (r.w - d * s) * 0.5, r.y + (r.h - d * s) * 0.5, d * s, d * s), *sign, d, if open { on } else { ink.with_alpha(0.85) });
            self.hits.push((r, Pick::Tool(i)));
        }
        if self.osk.page != Page::Clear {
            return;
        }
        let a = self.osk.upper;
        let px = 14.0;
        if self.past.is_empty() {
            for (i, t) in [l("What you copy waits here for an hour", "Tu przez godzinę czeka to, co skopiujesz"), l("Hold it to have it forgotten", "Przytrzymaj, żeby zapomnieć")].iter().enumerate() {
                let tw = ui.text.measure(t, leafy_shell::fonts::MEDIUM, px * s);
                crate::ui::label(ui, t, leafy_shell::fonts::MEDIUM, px, a.x + (a.w - tw) * 0.5, a.y + a.h * 0.5 + (i as f32 * 24.0 - 12.0) * s, ink.with_alpha(if i == 0 { 0.9 } else { 0.6 }), a);
            }
            return;
        }
        let gap = 8.0 * s;
        let lines = ((a.h + gap) / (60.0 * s * self.size)).round().max(1.0);
        let (cw, ch) = ((a.w - gap) * 0.5, (a.h - (lines - 1.0) * gap) / lines);
        for (i, t) in self.past.clone().iter().take(lines as usize * 2).enumerate() {
            let r = Rect::new(a.x + (i % 2) as f32 * (cw + gap), a.y + (i / 2) as f32 * (ch + gap), cw, ch);
            let held = matches!(self.pressed, Some(Pick::Past(n)) if n == i);
            ui.scene.push_solid(r, 16.0 * s, ink.with_alpha(if held { 0.2 } else { 0.1 }));
            let shown = crate::ui::fit(ui, t, leafy_shell::fonts::MEDIUM, px, r.w - 28.0 * s);
            crate::ui::label(ui, &shown, leafy_shell::fonts::MEDIUM, px, r.x + 14.0 * s, r.y + r.h * 0.5, ink, r);
            self.hits.push((r, Pick::Past(i)));
        }
    }

    /// What is held down over the keys: an arrow goes on, a copied text goes away.
    fn holding(&mut self) {
        let now = Instant::now();
        if self.held.is_none() || now.duration_since(self.since) < HOLD {
            return;
        }
        match self.pressed.clone() {
            Some(Pick::Tool(i)) if matches!(QUICK[i].0, "left" | "right") && now >= self.again => {
                self.again = now + std::time::Duration::from_millis(60);
                sys::call_text("tool", QUICK[i].0);
            }
            Some(Pick::Past(i)) => {
                self.pressed = None;
                crate::feel::play("step");
                sys::call_text("tool", &format!("forget {i}"));
            }
            _ => {}
        }
    }

    fn take(&mut self, p: Pick) {
        match p {
            Pick::Tool(i) if QUICK[i].0 == "list" => self.osk.page = if self.osk.page == Page::Clear { Page::Letters } else { Page::Clear },
            // (Already gone on by itself.)
            Pick::Tool(i) if matches!(QUICK[i].0, "left" | "right") && self.since.elapsed() >= HOLD => {}
            Pick::Tool(i) => sys::call_text("tool", QUICK[i].0),
            Pick::Past(i) => sys::call_text("tool", &format!("past {i}")),
            Pick::Face(ch) => {
                self.count(ch);
                sys::call_text("typed", &if (ch as u32) < 0x1f000 { format!("{ch}\u{fe0f}") } else { ch.to_string() });
            }
            Pick::Chip => {
                self.chip = None;
                sys::call("paste");
            }
            Pick::Word(w) => {
                let (word, last) = words::parts(&self.before);
                let (n, last) = (word.encode_utf16().count(), last.to_string());
                sys::call_text("swap", &format!("{n}\t{w} "));
                self.spaced = true;
                if self.learns {
                    self.words.learn(&last, &w);
                }
            }
        }
    }

    fn send(&mut self) {
        for o in self.osk.take_out() {
            if matches!(&o, Out::Text(t) if !t.chars().all(|c| c.is_alphabetic() || c == '\'')) || matches!(o, Out::Key(k) if k != KEY_BACKSPACE) {
                self.learn();
            }
            let after = std::mem::take(&mut self.spaced);
            if let Out::Text(t) = &o {
                if let Some(ch) = face(t) {
                    self.count(ch);
                }
            }
            match o {
                // The space that came with an offered word goes behind the sign.
                Out::Text(t) if after && matches!(t.as_str(), "." | "," | "!" | "?" | ":" | ";") => sys::call_text("swap", &format!("1\t{t} ")),
                Out::Text(t) => sys::call_text("typed", &t),
                Out::Key(k) => sys::call(if k == KEY_BACKSPACE { "erase" } else { "enter" }),
                Out::Hide => sys::call("leave"),
            }
        }
    }
}

impl App for Keyboard {
    fn wakeup(&self) -> Option<std::time::Duration> {
        self.loading.is_some().then_some(std::time::Duration::from_millis(60))
    }
    fn poll(&mut self) -> bool {
        let Some(w) = self.loading.as_ref().and_then(|l| l.try_recv().ok()) else { return false };
        (self.words, self.loading) = (w, None);
        self.think();
        true
    }
    fn closing(&mut self) {
        self.keep();
    }
    fn app_id(&self) -> &'static str {
        "leafy-keyboard"
    }
    fn title(&self) -> String {
        String::new()
    }
    fn size(&self) -> (u32, u32) {
        (411, 290)
    }
    fn canvas(&self, _: f32, _: f32) -> bool {
        true
    }
    fn animating(&self) -> bool {
        self.moving
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let bottom = ui.scene.size.1;
        let screen = Rect::new(area.x, bottom - SCREEN * self.size * s, area.w, SCREEN * self.size * s);
        self.osk.layout(screen, area.bottom(), s);
        self.osk.paint(ui.theme, ui.text, ui.quads, ui.scene, s, Instant::now());
        self.paint_strip(ui);
        self.pop(ui, screen);
    }

    fn tick(&mut self, dt: f32) {
        // (Closed by Android, never by itself.)
        self.osk.open = true;
        self.moving = self.osk.tick(Instant::now(), dt, false) || self.held.is_some();
        self.holding();
        self.send();
    }

    fn finger(&mut self, _: &mut Cx, f: &Finger) {
        let now = Instant::now();
        let on = |k: &Keyboard| k.hits.iter().position(|h| h.0.contains(f.x, f.y));
        match (f.tip, self.held) {
            (Tip::Down, None) => {
                if let Some(i) = on(self) {
                    self.held = Some((f.id, i));
                    (self.since, self.again) = (now, now);
                    self.pressed = Some(self.hits[i].1.clone());
                    self.moving = true;
                    crate::feel::play("step");
                    return;
                }
            }
            (Tip::Up | Tip::Cancel, Some((id, i))) if id == f.id => {
                self.held = None;
                let was = self.pressed.take();
                self.moving = true;
                if f.tip == Tip::Up && on(self) == Some(i) {
                    if let Some(p) = was {
                        self.take(p);
                    }
                }
                return;
            }
            (Tip::Move, Some((id, _))) if id == f.id => return,
            _ => {}
        }
        match f.tip {
            Tip::Down => {
                if self.osk.press(f.id, f.x, f.y, now) {
                    crate::feel::play("step");
                }
            }
            Tip::Move => self.osk.motion(f.id, f.x, f.y, now),
            Tip::Up => self.osk.release(f.id, f.x, f.y, now),
            Tip::Cancel => {
                // Typed nothing: as if it slid off the keys.
                self.osk.hide();
                self.osk.open = true;
            }
        }
        self.moving = true;
        self.send();
    }

    /// "KIND CAPITALS TEXT-BEFORE" about the field.
    fn event(&mut self, cx: &mut Cx, _: Rect, ev: &Ev) {
        let Ev::Drop { files, .. } = ev else { return };
        let Some(told) = files.first().and_then(|f| f.to_str()) else { return };
        if let Some(v) = told.strip_prefix("cover ").and_then(|v| v.parse::<f32>().ok()) {
            self.osk.cover = v.clamp(0.0, 1.0);
            return cx.redraw();
        }
        if let Some(v) = told.strip_prefix("keys ") {
            let v: Vec<f32> = v.split(' ').filter_map(|v| v.parse().ok()).collect();
            if let [size, strip, offers, learns, forget, faces, tools, digits] = v[..] {
                (self.tools, self.osk.digits) = (tools > 0.0, digits > 0.0);
                self.faces = faces > 0.0;
                (self.size, self.osk.strip, self.offers, self.learns) = (size.clamp(0.7, 1.4), strip, offers > 0.0, learns > 0.0);
                if forget > 0.0 {
                    self.words = Words::default();
                    let _ = std::fs::remove_file(memory());
                    let _ = std::fs::remove_file(often());
                    self.counts.clear();
                }
                self.load();
            }
            return cx.redraw();
        }
        if let Some(v) = told.strip_prefix("past ") {
            self.past = v.split('\u{1f}').filter(|t| !t.is_empty()).map(str::to_string).collect();
            return cx.redraw();
        }
        if let Some(v) = told.strip_prefix("chip ") {
            self.chip = v.split_once(' ').map(|(k, t)| (k.to_string(), t.to_string()));
            return cx.redraw();
        }
        let mut p = told.splitn(3, ' ');
        let (kind, caps, before) = (p.next().unwrap_or(""), p.next() == Some("1"), p.next().unwrap_or(""));
        self.before = before.to_string();
        self.think();
        if kind == "same" {
            self.osk.context(Some(before));
        } else {
            let purpose = match kind {
                "digits" => Purpose::Digits,
                "phone" => Purpose::Phone,
                "email" => Purpose::Email,
                "url" => Purpose::Url,
                "password" => Purpose::Password,
                _ => Purpose::Text,
            };
            self.keep();
            self.settle();
            self.osk.hide();
            self.osk.show(purpose, caps, Some(before));
        }
        cx.redraw();
    }
}
