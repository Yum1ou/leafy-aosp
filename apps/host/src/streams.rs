//! Twitch: channels kept here, the player above, the chat with 7TV's emotes.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Later, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
enum Bit {
    Word(String),
    /// The picture's address, its name, lying over the one before.
    Emote(String, String, bool),
}

#[derive(Clone, Debug)]
struct Note {
    id: String,
    who: String,
    color: Option<Color>,
    bits: Vec<Bit>,
    gone: bool,
    /// Its height for a width, once it was laid out.
    tall: (f32, f32),
}

fn tags(line: &str) -> (HashMap<&str, &str>, &str) {
    match line.strip_prefix('@').and_then(|l| l.split_once(' ')) {
        Some((t, rest)) => (t.split(';').filter_map(|p| p.split_once('=')).collect(), rest),
        None => (HashMap::new(), line),
    }
}

/// A message in pieces: Twitch's emotes by their places, 7TV's by their names.
fn read(line: &str, seven: &HashMap<String, (String, bool)>) -> Option<Note> {
    let (t, rest) = tags(line);
    let (from, text) = rest.split_once(" PRIVMSG ")?;
    let mut text = text.split_once(" :")?.1;
    text = text.strip_prefix('\u{1}').and_then(|t| t.strip_prefix("ACTION ")).map_or(text, |t| t.trim_end_matches('\u{1}'));
    let nick = from.trim_start_matches(':').split('!').next().unwrap_or("");
    let who = t.get("display-name").filter(|n| !n.is_empty()).map_or(nick, |n| n).replace("\\s", " ");
    let mut marks: Vec<(usize, usize, &str)> = t.get("emotes").unwrap_or(&"").split('/').filter_map(|e| e.split_once(':')).flat_map(|(id, at)| at.split(',').filter_map(move |r| r.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?, id))))).collect();
    marks.sort();
    let mut bits = Vec::new();
    let mut words = |s: &str| {
        for w in s.split_whitespace() {
            bits.push(match seven.get(w) {
                Some((u, over)) => Bit::Emote(u.clone(), w.into(), *over),
                None => Bit::Word(w.into()),
            });
        }
    };
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut out: Vec<(String, Option<(String, String)>)> = Vec::new();
    for (a, b, id) in marks {
        if a < at || b >= chars.len() || b < a {
            continue;
        }
        out.push((chars[at..a].iter().collect(), Some((format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/static/dark/2.0"), chars[a..=b].iter().collect()))));
        at = b + 1;
    }
    let rest: String = chars[at..].iter().collect();
    if out.is_empty() {
        words(&rest);
    } else {
        for (before, e) in out {
            words(&before);
            if let Some((u, n)) = e {
                // (The closure holds the list: through a name of its own.)
                words(&format!("\u{0}{u}\u{0}{n}"));
            }
        }
        words(&rest);
    }
    for b in &mut bits {
        if let Bit::Word(w) = b {
            if let Some((u, n)) = w.strip_prefix('\u{0}').and_then(|w| w.split_once('\u{0}')) {
                *b = Bit::Emote(u.into(), n.into(), false);
            }
        }
    }
    let color = t.get("color").and_then(|c| c.strip_prefix('#')).filter(|c| c.len() == 6).and_then(|c| u32::from_str_radix(c, 16).ok()).map(|c| Color::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
    Some(Note { id: t.get("id").unwrap_or(&"").to_string(), who, color, bits, gone: false, tall: (0.0, 0.0) })
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Field,
    Watch(String),
    Menu(String),
    Back,
    Keep,
    Talk,
    Down,
}

#[derive(Clone, Debug)]
enum Act {
    Drop(String),
}

struct Channel {
    name: String,
    /// None: not looked at yet.
    live: Option<Option<Arc<Image>>>,
}

pub struct Streams {
    mine: Vec<Channel>,
    find: Line,
    on: Option<String>,
    notes: VecDeque<Note>,
    seven: HashMap<String, (String, bool)>,
    pictures: HashMap<String, Option<Arc<Image>>>,
    wanted: Vec<String>,
    load: Later<Vec<(String, Option<Image>)>>,
    look: Later<Vec<(String, Option<Image>)>>,
    names: Later<Vec<(String, (String, bool))>>,
    looked: Option<Instant>,
    /// How far up from the newest message.
    up: f32,
    held: Option<(f32, f32, bool)>,
    placed: String,
    scroll: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default()).join("channels")
}

fn seven(room: &str) -> Vec<(String, (String, bool))> {
    sys::part("seven", room)
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() > 2).then(|| (f[0].to_string(), (f[1].to_string(), f[2] == "1")))
        })
        .collect()
}

impl Streams {
    pub fn new() -> Streams {
        let mut s = Streams {
            mine: std::fs::read_to_string(file()).unwrap_or_default().lines().map(|n| Channel { name: n.into(), live: None }).collect(),
            find: Line::new("", l("Channel name", "Nazwa kanału"), g::SEARCH),
            on: None,
            notes: VecDeque::new(),
            seven: HashMap::new(),
            pictures: HashMap::new(),
            wanted: Vec::new(),
            load: Later::default(),
            look: Later::default(),
            names: Later::default(),
            looked: None,
            up: 0.0,
            held: None,
            placed: String::new(),
            scroll: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        s.names.start(|| seven(""));
        s
    }

    fn save(&self) {
        let _ = std::fs::write(file(), self.mine.iter().map(|c| c.name.clone() + "\n").collect::<String>());
    }

    fn watch(&mut self, name: &str) {
        let name: String = name.trim().trim_start_matches("https://").trim_start_matches("www.").trim_start_matches("twitch.tv/").trim_start_matches('@').to_lowercase();
        if name.len() < 2 || name.len() > 25 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return;
        }
        self.notes.clear();
        self.up = 0.0;
        self.find.edit.set("");
        self.find.focused = false;
        sys::call_bool("setKeyboard", false);
        sys::part("watch", &name);
        self.on = Some(name);
        self.placed.clear();
        self.slide.moved(true);
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Field => {}
            Hit::Watch(n) => self.watch(&n),
            Hit::Menu(n) => self.ask = Some(Ask::new(n.clone(), "", vec![(g::DELETE, l("Remove from the list", "Usuń z listy").into(), Act::Drop(n))])),
            Hit::Back => self.back(),
            Hit::Keep => {
                if let Some(n) = self.on.clone() {
                    match self.mine.iter().position(|c| c.name == n) {
                        Some(i) => drop(self.mine.remove(i)),
                        None => self.mine.insert(0, Channel { name: n, live: None }),
                    }
                    self.looked = None;
                    self.save();
                }
            }
            Hit::Talk => {
                if let Some(n) = &self.on {
                    sys::part("talk", n);
                }
            }
            Hit::Down => self.up = 0.0,
        }
    }

    fn back(&mut self) {
        if self.find.focused {
            self.find.focused = false;
            sys::call_bool("setKeyboard", false);
        } else if self.on.is_some() && sys::part("full", "").is_empty() {
            sys::part("leave", "");
            sys::part("place", "0 0 0 0");
            self.on = None;
            self.slide.moved(false);
        }
    }

    fn picture(&mut self, url: &str) -> Option<Arc<Image>> {
        if let Some(p) = self.pictures.get(url) {
            return p.clone();
        }
        if !self.wanted.iter().any(|w| w == url) && self.wanted.len() < 200 {
            self.wanted.push(url.into());
        }
        None
    }

    /// Draws one message with its top at `y`, or only measures it.
    fn note(&mut self, ui: &mut Ui, n: &Note, area: Rect, y: f32, draw: bool) -> f32 {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (px, line, big) = (14.5, 25.0 * s, 28.0 * s);
        let space = 4.0 * s;
        let dark = c.on_surface.luminance() > 0.5;
        // Names in their own colours, light enough to be read here.
        let ink = n.color.map_or(c.primary, |x| x.mix(if dark { Color::WHITE } else { Color::BLACK }, if dark { 0.35 } else { 0.25 }));
        let name = format!("{}:", n.who);
        let (mut x, mut at, mut last) = (area.x, y + line * 0.5, area.x);
        let w = ui.text.measure(&name, BOLD, px * s);
        if draw {
            ui::label(ui, &name, BOLD, px, x, at, ink, area);
        }
        x += w + space;
        let plain = c.on_surface.with_alpha(if n.gone { 0.35 } else { 1.0 });
        for b in &n.bits {
            match b {
                Bit::Word(t) => {
                    let w = ui.text.measure(t, REGULAR, px * s);
                    if x + w > area.right() && x > area.x {
                        (x, at) = (area.x, at + line);
                    }
                    if draw {
                        let t = if w > area.w { ui::fit(ui, t, REGULAR, px, area.w) } else { t.clone() };
                        ui::label(ui, &t, REGULAR, px, x, at, plain, area);
                    }
                    last = x;
                    x += w.min(area.w) + space;
                }
                Bit::Emote(u, t, over) => {
                    let p = self.pictures.get(u).cloned().flatten();
                    if p.is_none() && draw {
                        self.picture(u);
                    }
                    let wide = p.as_ref().map_or(big, |p| big * p.width as f32 / p.height.max(1) as f32).min(area.w);
                    let _ = t;
                    if !*over && x + wide > area.right() && x > area.x {
                        (x, at) = (area.x, at + line);
                    }
                    let to = if *over { last } else { x };
                    if let (true, Some(p)) = (draw, p) {
                        ui.scene.push_image(Rect::new(to, at - big * 0.5, wide, big), 0.0, p);
                    }
                    if !*over {
                        last = x;
                        x += wide + space;
                    }
                }
            }
        }
        at + line * 0.5 - y + 3.0 * s
    }

    fn paint_chat(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let at = ui.scene.cmds.len();
        let mut notes = std::mem::take(&mut self.notes);
        let all: f32 = notes
            .iter_mut()
            .map(|n| {
                if n.tall.0 != list.w {
                    n.tall = (list.w, 0.0);
                    n.tall.1 = self.note(ui, n, list, 0.0, false);
                }
                n.tall.1
            })
            .sum();
        self.up = self.up.clamp(0.0, (all - list.h).max(0.0));
        let mut y = list.bottom() + self.up - 6.0 * s;
        for n in notes.iter().rev() {
            y -= n.tall.1;
            if y < list.y - n.tall.1 {
                break;
            }
            if y < list.bottom() {
                self.note(ui, n, list, y, true);
            }
        }
        self.notes = notes;
        ui::clip_page(ui, at, area);
        if self.notes.is_empty() {
            let c = ui.theme.roles.on_surface_variant;
            ui::label_centered(ui, l("The chat is quiet", "Na czacie cisza"), REGULAR, 15.0, area, c);
        }
        if self.up > 40.0 * s {
            let r = Rect::new(area.x + area.w * 0.5 - 24.0 * s, area.bottom() - 58.0 * s, 48.0 * s, 48.0 * s);
            ui::icon_button(ui, "down", r, g::EXPAND_MORE, true, true);
            self.hits.add(r, Hit::Down);
        }
    }

    fn paint_list(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let mut page = area;
        pocket::head(ui, &mut self.hits, &mut page, l("Streams", "Streamy"), None, &[]);
        let f = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, 52.0 * s);
        self.find.paint(ui, "find", f);
        self.hits.add(f, Hit::Field);
        let list = Rect::new(f.x, f.bottom() + 12.0 * s, f.w, page.bottom() - f.bottom() - 12.0 * s);
        if self.mine.is_empty() {
            pocket::empty(ui, list, g::VIDEOCAM, l("Look for a channel on Twitch and keep it with the star", "Wpisz kanał z Twitcha i zachowaj go gwiazdką"), "");
            return;
        }
        // Those that are live first, with their pictures.
        let mut order: Vec<usize> = (0..self.mine.len()).collect();
        order.sort_by_key(|i| !matches!(self.mine[*i].live, Some(Some(_))));
        let (tall, low, gap) = (list.w * 9.0 / 16.0 + 52.0 * s, 60.0 * s, 8.0 * s);
        let h = |ch: &Channel| if matches!(ch.live, Some(Some(_))) { tall } else { low };
        self.scroll.fit(list, self.mine.iter().map(|m| h(m) + gap).sum::<f32>() + 10.0 * s);
        let at = ui.scene.cmds.len();
        let mut y = list.y - self.scroll.at;
        for i in order {
            let high = h(&self.mine[i]);
            let r = Rect::new(list.x, y, list.w, high);
            y += high + gap;
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let name = self.mine[i].name.clone();
            let live = self.mine[i].live.clone();
            let round = ui.theme.r(22.0) * s;
            let ink = pocket::plate(ui, &format!("c{name}"), r, Corners::uniform(round), false);
            self.hits.add_in(r, list, Hit::Watch(name.clone()));
            let foot = Rect::new(r.x, r.bottom() - low.min(high) + if high > low { 6.0 * s } else { 0.0 }, r.w, low - if high > low { 8.0 * s } else { 0.0 });
            if let Some(Some(p)) = &live {
                ui.scene.push_image_corners(Rect::new(r.x + 5.0 * s, r.y + 5.0 * s, r.w - 10.0 * s, foot.y - r.y - 7.0 * s), Corners::uniform((round - 5.0 * s).max(0.0)), p.clone());
            }
            let on = matches!(live, Some(Some(_)));
            ui.scene.push_solid(Rect::new(foot.x + 20.0 * s, foot.y + foot.h * 0.5 - 5.0 * s, 10.0 * s, 10.0 * s), 5.0 * s, if on { Color::rgb(0xe9, 0x3b, 0x4b) } else { c.outline });
            ui::label(ui, &name, BOLD, 16.0, foot.x + 42.0 * s, foot.y + foot.h * 0.5, ink, list);
            let m = Rect::new(foot.right() - 50.0 * s, foot.y + foot.h * 0.5 - 21.0 * s, 42.0 * s, 42.0 * s);
            ui::icon(ui, m, g::MORE_VERT, 21.0, c.on_surface_variant);
            self.hits.add_in(m, list, Hit::Menu(name));
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }
}

impl App for Streams {
    fn app_id(&self) -> &'static str {
        "leafy-streams"
    }
    fn title(&self) -> String {
        l("Streams", "Streamy").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        if let Some(name) = self.on.clone() {
            // Wide: the player beside the chat.
            let wide = area.w > area.h;
            let v = if wide { Rect::new(area.x, area.y, area.w * 0.68, area.h) } else { Rect::new(area.x, area.y, area.w, (area.w * 9.0 / 16.0).round()) };
            let place = if self.ask.is_some() { "0 0 0 0".into() } else { format!("{} {} {} {}", v.x as i32, v.y as i32, v.right() as i32, v.bottom() as i32) };
            if place != self.placed {
                sys::part("place", &place);
                self.placed = place;
            }
            pocket::ground(ui, Some(v));
            let mut rest = if wide { Rect::new(v.right(), area.y, area.right() - v.right(), area.h) } else { Rect::new(area.x, v.bottom(), area.w, area.bottom() - v.bottom()) };
            let kept = self.mine.iter().any(|c| c.name == name);
            pocket::head(ui, &mut self.hits, &mut rest, &name, Some(Hit::Back), &[(if kept { g::FAVORITE } else { g::STAR }, Hit::Keep), (g::CHAT, Hit::Talk)]);
            self.paint_chat(ui, rest);
        } else {
            pocket::ground(ui, None);
            let start = ui.scene.cmds.len();
            self.paint_list(ui, area);
            self.slide.apply(ui, start);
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
                Answer::Close => self.ask = None,
                Answer::This(Act::Drop(n)) => {
                    self.ask = None;
                    self.mine.retain(|c| c.name != n);
                    self.save();
                }
            }
            return;
        }
        if self.on.is_none() && self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => {
                if let Some(Hit::Watch(n)) = self.hits.at(*x, *y) {
                    self.act(Hit::Menu(n));
                }
            }
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                self.held = Some((*y, self.up, false));
                if self.on.is_none() {
                    self.find.press(cx, *x, *y);
                    sys::call_bool("setKeyboard", self.find.focused);
                }
            }
            Ev::Move(_, y) => {
                if let (Some((from, up, moved)), true) = (&mut self.held, self.on.is_some()) {
                    if *moved || (*y - *from).abs() > 10.0 {
                        *moved = true;
                        self.up = (*up + *y - *from).max(0.0);
                    }
                }
            }
            Ev::Scroll { dy, .. } if self.on.is_some() => self.up = (self.up - dy).max(0.0),
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                let moved = self.held.take().is_some_and(|h| h.2);
                if was.is_some() && was == self.hits.at(*x, *y) && !moved && !(self.on.is_none() && self.scroll.dragged()) {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) => {
                let n = self.find.text().to_string();
                self.watch(&n);
            }
            Ev::Key(k) => drop(self.find.key(cx, k)),
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(|a| a.moving())
    }

    fn wakeup(&self) -> Option<Duration> {
        (self.load.busy() || self.look.busy() || self.names.busy() || !self.wanted.is_empty() || self.looked.is_none()).then(|| Duration::from_millis(120))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some(all) = self.names.take() {
            self.seven.extend(all);
            new = true;
        }
        if let Some(got) = self.load.take() {
            for (u, p) in got {
                self.pictures.insert(u, p.map(Arc::new));
            }
            for n in &mut self.notes {
                n.tall.0 = 0.0;
            }
            // Long evenings: only what is on the screen is worth its memory.
            if self.pictures.len() > 1200 {
                self.pictures.clear();
            }
            new = true;
        }
        if !self.wanted.is_empty() && !self.load.busy() {
            let now: Vec<String> = self.wanted.drain(..self.wanted.len().min(12)).collect();
            self.load.start(move || now.into_iter().map(|u| (u.clone(), sys::part_image("picture", &u))).collect());
        }
        if let Some(got) = self.look.take() {
            for (n, p) in got {
                if let Some(c) = self.mine.iter_mut().find(|c| c.name == n) {
                    c.live = Some(p.map(Arc::new));
                }
            }
            new = true;
        }
        if self.on.is_none() && !self.look.busy() && self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(90)) {
            self.looked = Some(Instant::now());
            let names: Vec<String> = self.mine.iter().map(|c| c.name.clone()).collect();
            if !names.is_empty() {
                self.look.start(move || names.into_iter().map(|n| (n.clone(), sys::part_image("live", &n))).collect());
            }
        }
        new || self.animating()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "irc" if arg.contains(" PRIVMSG ") => {
                if let Some(n) = read(arg, &self.seven) {
                    self.notes.push_back(n);
                    if self.notes.len() > 400 && self.up == 0.0 {
                        self.notes.drain(..100);
                    }
                }
            }
            "irc" if arg.contains(" CLEAR") => {
                let (t, rest) = tags(arg);
                let id = t.get("target-msg-id").unwrap_or(&"-");
                let who = rest.split_once(" :").map(|w| w.1.to_lowercase());
                for n in &mut self.notes {
                    n.gone |= n.id == *id || arg.contains(" CLEARCHAT ") && who.as_ref().is_none_or(|w| n.who.to_lowercase() == *w);
                }
            }
            "irc" => {
                if let Some(room) = tags(arg).0.get("room-id") {
                    let room = room.to_string();
                    self.names.start(move || seven(&room));
                }
            }
            "open" => {
                if let Some(n) = arg.strip_prefix("watch ") {
                    self.watch(n);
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
    fn emotes_stand_where_they_were_written() {
        let seven = HashMap::from([("PepeLaugh".to_string(), ("https://7".to_string(), false))]);
        let n = read("@color=#FF0000;display-name=Ola;emotes=25:4-8;id=x :ola!ola@ola PRIVMSG #a :hej Kappa ąę PepeLaugh ok", &seven).unwrap();
        assert_eq!(n.who, "Ola");
        assert_eq!(n.bits.len(), 5);
        assert!(matches!(&n.bits[1], Bit::Emote(u, k, false) if u.contains("/25/") && k == "Kappa"));
        assert!(matches!(&n.bits[3], Bit::Emote(u, _, _) if u == "https://7"));
    }
}
