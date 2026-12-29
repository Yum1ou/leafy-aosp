//! The translator.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{Hits, Scroll};
use crate::pocket::{self, l, Later, Slide, PAD};
use crate::sys;
use crate::textedit::{clipboard_get, clipboard_set, TextEdit};
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::Corners;
use std::time::{Duration, Instant};

const TONGUES: [(&str, &str, &str); 36] = [
    ("ar", "Arabic", "arabski"),
    ("bg", "Bulgarian", "bułgarski"),
    ("zh-CN", "Chinese", "chiński"),
    ("hr", "Croatian", "chorwacki"),
    ("cs", "Czech", "czeski"),
    ("da", "Danish", "duński"),
    ("nl", "Dutch", "niderlandzki"),
    ("en", "English", "angielski"),
    ("eo", "Esperanto", "esperanto"),
    ("et", "Estonian", "estoński"),
    ("fi", "Finnish", "fiński"),
    ("fr", "French", "francuski"),
    ("de", "German", "niemiecki"),
    ("el", "Greek", "grecki"),
    ("he", "Hebrew", "hebrajski"),
    ("hi", "Hindi", "hindi"),
    ("hu", "Hungarian", "węgierski"),
    ("is", "Icelandic", "islandzki"),
    ("id", "Indonesian", "indonezyjski"),
    ("it", "Italian", "włoski"),
    ("ja", "Japanese", "japoński"),
    ("ko", "Korean", "koreański"),
    ("la", "Latin", "łacina"),
    ("lv", "Latvian", "łotewski"),
    ("lt", "Lithuanian", "litewski"),
    ("no", "Norwegian", "norweski"),
    ("pl", "Polish", "polski"),
    ("pt", "Portuguese", "portugalski"),
    ("ro", "Romanian", "rumuński"),
    ("sk", "Slovak", "słowacki"),
    ("sl", "Slovenian", "słoweński"),
    ("es", "Spanish", "hiszpański"),
    ("sv", "Swedish", "szwedzki"),
    ("tr", "Turkish", "turecki"),
    ("uk", "Ukrainian", "ukraiński"),
    ("vi", "Vietnamese", "wietnamski"),
];

fn name(code: &str) -> String {
    TONGUES.iter().find(|t| t.0 == code || t.0.split('-').next() == Some(code)).map_or(code.into(), |t| l(t.1, t.2).into())
}

/// What goes in one question: the service takes 500 bytes at a time.
fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        let mut now = String::new();
        for word in line.split_inclusive(' ') {
            // After a sentence when it is long enough, else wherever a word ends.
            let ends = now.len() > 250 && now.trim_end().ends_with(['.', '!', '?', '…']);
            if !now.is_empty() && (ends || now.len() + word.len() > 440) {
                out.push(std::mem::take(&mut now));
            }
            for c in word.chars() {
                if now.len() > 440 {
                    out.push(std::mem::take(&mut now));
                }
                now.push(c);
            }
        }
        out.push(now);
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    From,
    To,
    Swap,
    Text,
    Clear,
    Paste,
    Say(bool),
    Copy,
    Go,
    Pick(usize),
    Back,
}

pub struct Translate {
    text: TextEdit,
    focused: bool,
    /// Empty: whatever the text is in.
    from: String,
    seen: String,
    to: String,
    /// The language list is open: for the text, or for its translation.
    picking: Option<bool>,
    out: String,
    wrong: String,
    asked: (String, String, String),
    typed: Instant,
    work: Later<Result<(String, String), String>>,
    note: Option<(String, Instant)>,
    under: Scroll,
    list: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
}

impl Translate {
    pub fn new() -> Translate {
        Translate {
            text: TextEdit::new("", true),
            focused: false,
            from: String::new(),
            seen: String::new(),
            to: l("en", "pl").into(),
            picking: None,
            out: String::new(),
            wrong: String::new(),
            asked: Default::default(),
            typed: Instant::now(),
            work: Later::default(),
            note: None,
            under: Scroll::default(),
            list: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
        }
    }

    fn want(&self) -> (String, String, String) {
        (self.from.clone(), self.to.clone(), self.text.text.trim().to_string())
    }

    /// Asks for what is written now, when it was not yet.
    fn go(&mut self) {
        let want = self.want();
        if self.work.busy() || want == self.asked {
            return;
        }
        self.asked = want.clone();
        self.wrong.clear();
        if want.2.is_empty() {
            self.out.clear();
            return;
        }
        self.work.start(move || {
            let (from, mut to, text) = want;
            let mut tongue = if from.is_empty() { sys::part("tongue", &text) } else { from.clone() };
            if tongue == "zh" {
                tongue = "zh-CN".into();
            }
            // Already in the language asked for: the other way round.
            if from.is_empty() && tongue == to {
                to = if to == "en" { "pl".into() } else { "en".into() };
            }
            let mut out = String::new();
            for p in pieces(&text) {
                if p.trim().is_empty() {
                    out += &p;
                    continue;
                }
                let r = sys::part("translate", &format!("{}\n{to}\n{}", if tongue.is_empty() { "Autodetect" } else { &tongue }, p.trim()));
                match r.split_once('\n') {
                    Some(("1", t)) => out += t,
                    Some((_, why)) => return Err(why.to_string()),
                    None => return Err(String::new()),
                }
                out += &p[p.trim_end().len()..];
            }
            Ok((tongue, out))
        });
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::From | Hit::To => {
                self.picking = Some(h == Hit::To);
                self.list = Scroll::default();
                self.slide.moved(true);
                sys::call_bool("setKeyboard", false);
            }
            Hit::Swap => {
                let from = if self.from.is_empty() { self.seen.clone() } else { self.from.clone() };
                if from.is_empty() {
                    return;
                }
                self.from = std::mem::replace(&mut self.to, from);
                if !self.out.is_empty() {
                    let out = std::mem::take(&mut self.out);
                    self.text.set(&out);
                }
                self.go();
            }
            Hit::Clear => {
                self.text.set("");
                self.go();
            }
            Hit::Paste => {
                if let Some(t) = clipboard_get() {
                    self.text.set(&t);
                    self.go();
                }
            }
            Hit::Say(out) => {
                let (tongue, text) = if out { (self.to.clone(), self.out.clone()) } else { (if self.from.is_empty() { self.seen.clone() } else { self.from.clone() }, self.text.text.clone()) };
                sys::part("say", &format!("{tongue}\n{}", text.replace('\n', " ")));
            }
            Hit::Copy => {
                clipboard_set(&self.out);
                self.note = Some((l("Copied", "Skopiowano").into(), Instant::now()));
            }
            Hit::Go => self.go(),
            Hit::Pick(i) => {
                let to = self.picking == Some(true);
                let i = if to { i + 1 } else { i };
                let code = if i == 0 { String::new() } else { TONGUES[i - 1].0.to_string() };
                *if to { &mut self.to } else { &mut self.from } = code;
                self.back();
                self.go();
            }
            Hit::Back => self.back(),
            Hit::Text => {}
        }
    }

    fn back(&mut self) {
        if self.picking.take().is_some() {
            self.slide.moved(false);
        } else if self.focused {
            self.focused = false;
            sys::call_bool("setKeyboard", false);
        }
    }

    fn paint_list(&mut self, ui: &mut Ui, area: Rect, to: bool) {
        let s = ui.scale;
        let mut page = area;
        pocket::head(ui, &mut self.hits, &mut page, if to { l("Into", "Na") } else { l("From", "Z") }, Some(Hit::Back), &[]);
        let list = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h);
        let mut rows: Vec<(&str, String)> = TONGUES.iter().map(|t| (t.0, pocket::capital(l(t.1, t.2)))).collect();
        if !to {
            rows.insert(0, ("", l("Detect", "Wykryj").into()));
        }
        let (row, gap) = (54.0 * s, 3.0 * s);
        self.list.fit(list, rows.len() as f32 * (row + gap) + 16.0 * s);
        let at = ui.scene.cmds.len();
        let n = rows.len();
        for (i, (code, text)) in rows.iter().enumerate() {
            let r = Rect::new(list.x, list.y - self.list.at + i as f32 * (row + gap), list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let on = *code == if to { &self.to } else { &self.from };
            let ink = pocket::plate(ui, &format!("t{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), on);
            ui::label(ui, text, if on { BOLD } else { REGULAR }, 16.0, r.x + 20.0 * s, r.y + r.h * 0.5, ink, list);
            self.hits.add_in(r, list, Hit::Pick(i));
        }
        ui::clip_page(ui, at, list);
        self.list.bar(ui);
    }
}

impl App for Translate {
    fn app_id(&self) -> &'static str {
        "leafy-translate"
    }
    fn title(&self) -> String {
        l("Translator", "Tłumacz").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let start = ui.scene.cmds.len();
        if let Some(to) = self.picking {
            self.paint_list(ui, area, to);
            return self.slide.apply(ui, start);
        }
        let mut page = area;
        pocket::head(ui, &mut self.hits, &mut page, l("Translator", "Tłumacz"), None, &[]);
        let page = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h - 14.0 * s);
        // From, the other way, into.
        let (h, mid) = (50.0 * s, 54.0 * s);
        let w = (page.w - mid - 12.0 * s) * 0.5;
        let from = if !self.from.is_empty() { name(&self.from) } else if !self.seen.is_empty() && !self.out.is_empty() { format!("{} · {}", l("Detected", "Wykryto"), name(&self.seen)) } else { l("Detect", "Wykryj").into() };
        for (r, text, hit) in [(Rect::new(page.x, page.y, w, h), from, Hit::From), (Rect::new(page.right() - w, page.y, w, h), name(&self.to), Hit::To)] {
            let text = ui::fit(ui, &pocket::capital(&text), BOLD, 14.0, w - 24.0 * s);
            ui::pill_button(ui, &format!("{hit:?}"), r, None, &text, false);
            self.hits.add(r, hit);
        }
        let r = Rect::new(page.x + w + 6.0 * s, page.y, mid, h);
        ui::icon_button(ui, "swap", r, g::SWAP_CALLS, true, true);
        self.hits.add(r, Hit::Swap);
        let page = Rect::new(page.x, page.y + h + 12.0 * s, page.w, page.h - h - 12.0 * s);
        let round = ui.theme.r(26.0) * s;
        let top = Rect::new(page.x, page.y, page.w, (page.h - 4.0 * s) * 0.5);
        let low = Rect::new(page.x, top.bottom() + 4.0 * s, page.w, top.h);
        let foot = 56.0 * s;
        ui::pane(ui.scene, ui.theme, top, Corners { tl: round, tr: round, br: 6.0 * s, bl: 6.0 * s }, ui.theme.card());
        let inside = Rect::new(top.x + 20.0 * s, top.y + 18.0 * s, top.w - 40.0 * s, top.h - 24.0 * s - foot);
        let at = ui.scene.cmds.len();
        self.text.paint(inside, REGULAR, 19.0 * s, c.on_surface, l("Write or paste", "Napisz lub wklej"), self.focused, ui.theme, ui.text, ui.quads, ui.scene, s);
        ui::clip_page(ui, at, Rect::new(top.x, inside.y, top.w, inside.h));
        self.hits.add(top, Hit::Text);
        ui::pane(ui.scene, ui.theme, low, Corners { tl: 6.0 * s, tr: 6.0 * s, br: round, bl: round }, c.primary_container);
        let ink = c.on_primary_container;
        let inside = Rect::new(low.x + 20.0 * s, low.y + 18.0 * s, low.w - 40.0 * s, low.h - 24.0 * s - foot);
        let shown = if !self.wrong.is_empty() { self.wrong.clone() } else if self.out.is_empty() && self.work.busy() { "…".into() } else { self.out.clone() };
        let mut lines = Vec::new();
        for p in shown.split('\n') {
            let some = leafy_shell::notify::wrap_lines(ui.text, p, REGULAR, 19.0 * s, inside.w, 400);
            if some.is_empty() { lines.push(String::new()) } else { lines.extend(some) }
        }
        let step = 28.0 * s;
        self.under.fit(inside, lines.len() as f32 * step);
        let at = ui.scene.cmds.len();
        for (i, line) in lines.iter().enumerate() {
            let y = inside.y - self.under.at + (i as f32 + 0.5) * step;
            if y > inside.y - step && y < inside.bottom() + step {
                ui::label(ui, line, REGULAR, 19.0, inside.x, y, ink.with_alpha(if self.work.busy() { 0.6 } else { 1.0 }), inside);
            }
        }
        ui::clip_page(ui, at, inside);
        let mut tools = |hits: &mut Hits<Hit>, card: Rect, list: &[(char, Hit)]| {
            for (i, (ch, hit)) in list.iter().enumerate() {
                let r = Rect::new(card.right() - 12.0 * s - (list.len() - i) as f32 * 48.0 * s, card.bottom() - foot, 44.0 * s, 44.0 * s);
                ui::icon_button(ui, &format!("{hit:?}"), r, *ch, false, true);
                hits.add(r, hit.clone());
            }
        };
        if self.text.text.is_empty() {
            tools(&mut self.hits, top, &[(g::CONTENT_COPY, Hit::Paste)]);
        } else {
            tools(&mut self.hits, top, &[(g::VOLUME_UP, Hit::Say(false)), (g::CLOSE, Hit::Clear)]);
        }
        if !self.out.is_empty() && self.wrong.is_empty() {
            tools(&mut self.hits, low, &[(g::VOLUME_UP, Hit::Say(true)), (g::CONTENT_COPY, Hit::Copy)]);
        }
        // Where the words go.
        ui::label(ui, "mymemory.translated.net", REGULAR, 12.0, low.x + 20.0 * s, low.bottom() - foot * 0.5 - 6.0 * s, ink.with_alpha(0.6), low);
        self.slide.apply(ui, start);
        pocket::note(ui, area, &mut self.note);
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        let scroll = if self.picking.is_some() { &mut self.list } else { &mut self.under };
        if scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.pressed == Some(Hit::Text) {
                    self.focused = true;
                    self.text.press(cx.text, *x, *y, cx.shift, false);
                    sys::call_bool("setKeyboard", true);
                }
            }
            Ev::Move(x, y) if self.pressed == Some(Hit::Text) => drop(self.text.drag(cx.text, *x, *y)),
            Ev::Up { x, y, button: BTN_LEFT } => {
                self.text.release();
                let was = self.pressed.take();
                let dragged = if self.picking.is_some() { self.list.dragged() } else { self.under.dragged() };
                if was.is_some() && was == self.hits.at(*x, *y) && !dragged {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if self.focused && self.picking.is_none() => {
                if self.text.key(cx.text, k) {
                    self.typed = Instant::now();
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.note.is_some()
    }

    fn wakeup(&self) -> Option<Duration> {
        (self.work.busy() || self.want() != self.asked).then(|| Duration::from_millis(120))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some(r) = self.work.take() {
            match r {
                Ok((from, out)) => (self.seen, self.out) = (from, out),
                Err(why) => {
                    let limit = why.contains("429") || why.to_uppercase().contains("FREE TRANSLATIONS");
                    self.wrong = if limit { l("The service's limit for today is used up", "Dzisiejszy limit usługi się skończył") } else { l("No connection to the translator", "Brak połączenia z tłumaczem") }.into();
                }
            }
            new = true;
        }
        // Once the hand rests: every question costs some of the day's limit.
        if self.typed.elapsed() > Duration::from_millis(900) {
            self.go();
        }
        new || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "open" => {
                self.text.set(arg.strip_prefix("text ").unwrap_or(arg));
                self.go();
            }
            "mute" => self.note = Some((l("There is no voice for this language", "Nie ma głosu dla tego języka").into(), Instant::now())),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_texts_go_in_pieces() {
        let t = "Zażółć gęślą jaźń. ".repeat(80) + "\nkoniec";
        let p = super::pieces(&t);
        assert_eq!(p.concat(), t);
        assert!(p.len() > 3 && p.iter().all(|p| p.len() <= 445));
    }
}
