//! The voice recorder.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use std::time::{Duration, Instant};

#[derive(Clone, Default, Debug)]
struct Tape {
    file: String,
    at: i64,
    ms: i64,
    size: i64,
}

impl Tape {
    fn name(&self) -> &str {
        self.file.trim_end_matches(".m4a")
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Record,
    Pause,
    Drop,
    Tape(usize),
    Toggle,
    Seek(Rect),
    Jump(i64),
    Speed,
    Menu(usize),
    Field,
    Named,
    Back,
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Share(usize),
    Name(usize),
    Delete(usize),
    Discard,
}

pub struct Recorder {
    tapes: Vec<Tape>,
    /// Milliseconds and whether it is held, while recording.
    going: Option<(i64, bool)>,
    /// How loud it was, 25 times a second.
    wave: Vec<f32>,
    want: bool,
    /// Which one is open, where it is and whether it plays.
    open: Option<(usize, i64, bool)>,
    speed: usize,
    naming: Option<(usize, Line)>,
    asked: Instant,
    scroll: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

const SPEEDS: [f32; 5] = [1.0, 1.25, 1.5, 2.0, 0.5];

fn clock(ms: i64) -> String {
    crate::kit::clock(ms as f64 / 1000.0)
}

impl Recorder {
    pub fn new() -> Recorder {
        let mut r = Recorder {
            tapes: Vec::new(),
            going: None,
            wave: Vec::new(),
            want: false,
            open: None,
            speed: 0,
            naming: None,
            asked: Instant::now(),
            scroll: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        r.reload();
        r.sync();
        r
    }

    fn reload(&mut self) {
        self.tapes = sys::part("list", "")
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 3).then(|| Tape { file: f[0].into(), at: f[1].parse().unwrap_or(0), ms: f[2].parse().unwrap_or(0), size: f[3].parse().unwrap_or(0) })
            })
            .collect();
    }

    fn sync(&mut self) {
        let was = self.going.is_some();
        let s = sys::part("state", "");
        let f: Vec<i64> = s.split('\t').filter_map(|v| v.parse().ok()).collect();
        // A service needs a moment to start.
        if s.is_empty() && was && self.wave.is_empty() && self.asked.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.going = (f.len() > 2).then(|| (f[0], f[1] == 1));
        if let (Some((_, false)), Some(a)) = (self.going, f.get(2)) {
            // As loud as an ear hears it.
            let db = 20.0 * ((*a as f32).max(1.0) / 32768.0).log10();
            self.wave.push(((db + 50.0) / 50.0).clamp(0.0, 1.0));
        }
        if was && self.going.is_none() {
            self.wave.clear();
            self.reload();
        }
        if let Some((i, at, on)) = &mut self.open {
            let s = sys::part("at", "");
            if let Some((a, p)) = s.split_once('\t') {
                (*at, *on) = (a.parse().unwrap_or(0), p == "1");
                if !*on && *at + 60 >= self.tapes.get(*i).map_or(0, |t| t.ms) {
                    *at = 0;
                }
            }
        }
    }

    fn record(&mut self) {
        if sys::part("may", "ask").is_empty() {
            self.want = true;
            return;
        }
        self.want = false;
        self.open = None;
        self.wave.clear();
        let d = leafy_shell::datetime::DateTime::now();
        let name = format!("{} {} {} {:02}.{:02}.{:02}", l("Recording", "Nagranie"), d.day, d.month_name(true).trim_end_matches('.'), d.hour, d.minute, d.second);
        sys::part("record", &name);
        self.asked = Instant::now();
        self.going = Some((0, false));
        self.slide.moved(true);
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Record => {
                if self.going.is_some() {
                    sys::part("end", "");
                } else {
                    self.record();
                }
            }
            Hit::Pause => {
                sys::part("pause", "");
            }
            Hit::Drop => self.ask = Some(Ask::new(l("Throw this recording away?", "Wyrzucić to nagranie?"), "", vec![(g::DELETE, l("Throw away", "Wyrzuć").into(), Act::Discard)])),
            Hit::Tape(i) => {
                if self.open.is_some_and(|o| o.0 == i) {
                    sys::part("quiet", "");
                    self.open = None;
                    return;
                }
                sys::part("play", &self.tapes[i].file);
                self.open = Some((i, 0, true));
                self.speed = 0;
            }
            Hit::Toggle => drop(sys::part("toggle", "")),
            Hit::Jump(d) => {
                if let Some((i, at, _)) = &mut self.open {
                    *at = (*at + d).clamp(0, self.tapes[*i].ms);
                    sys::part("seek", &at.to_string());
                }
            }
            Hit::Speed => {
                self.speed = (self.speed + 1) % SPEEDS.len();
                sys::part("speed", &SPEEDS[self.speed].to_string());
            }
            Hit::Menu(i) => {
                let t = &self.tapes[i];
                let about = format!("{} · {}", clock(t.ms), pocket::size(t.size));
                self.ask = Some(Ask::new(t.name(), about, vec![(g::SHARE, l("Share", "Udostępnij").into(), Act::Share(i)), (g::EDIT, l("Rename", "Zmień nazwę").into(), Act::Name(i)), (g::DELETE, l("Delete", "Usuń").into(), Act::Delete(i))]));
            }
            Hit::Named => {
                if let Some((i, line)) = self.naming.take() {
                    sys::part("rename", &format!("{}\n{}", self.tapes[i].file, line.text()));
                    self.open = None;
                    self.reload();
                }
            }
            Hit::Back => self.back(),
            Hit::Seek(_) | Hit::Field => {}
        }
        self.sync();
    }

    fn seek(&mut self, r: Rect, x: f32) {
        if let Some((i, at, _)) = &mut self.open {
            *at = ((x - r.x) / r.w * self.tapes[*i].ms as f32).max(0.0) as i64;
            sys::part("seek", &at.to_string());
        }
    }

    fn back(&mut self) {
        if self.naming.take().is_none() && self.open.take().is_some() {
            sys::part("quiet", "");
        }
    }

    fn paint_going(&mut self, ui: &mut Ui, area: Rect, ms: i64, held: bool) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let t = format!("{}:{:02}.{}", ms / 60000, ms / 1000 % 60, ms / 100 % 10);
        ui::label_centered(ui, &t, BOLD, 58.0, Rect::new(area.x, area.y + area.h * 0.12, area.w, 70.0 * s), c.on_surface);
        ui::label_centered(ui, if held { l("Paused", "Wstrzymane") } else { l("Recording", "Nagrywanie") }, REGULAR, 16.0, Rect::new(area.x, area.y + area.h * 0.12 + 74.0 * s, area.w, 24.0 * s), if held { c.on_surface_variant } else { c.error });
        let (mid, step, wide) = (area.y + area.h * 0.47, 7.0 * s, 4.0 * s);
        let n = (area.w / step) as usize + 2;
        for k in 0..n.min(self.wave.len()) {
            let v = self.wave[self.wave.len() - 1 - k];
            let h = (v * v * 180.0 * s).max(4.0 * s);
            let x = area.right() - 24.0 * s - k as f32 * step;
            if x < area.x {
                break;
            }
            let edge = ((x - area.x) / (60.0 * s)).clamp(0.0, 1.0);
            ui.scene.push_solid(Rect::new(x, mid - h * 0.5, wide, h), wide * 0.5, c.primary.with_alpha(edge));
        }
    }
}

impl App for Recorder {
    fn app_id(&self) -> &'static str {
        "leafy-recorder"
    }
    fn title(&self) -> String {
        l("Recorder", "Dyktafon").into()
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
        let foot = 150.0 * s;
        let start = ui.scene.cmds.len();
        if let Some((ms, held)) = self.going {
            self.paint_going(ui, area, ms, held);
        } else {
            let mut page = area;
            page.h -= foot;
            pocket::head(ui, &mut self.hits, &mut page, l("Recorder", "Dyktafon"), None, &[]);
            let list = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h);
            if self.tapes.is_empty() {
                pocket::empty(ui, list, g::GRAPHIC_EQ, l("Recordings will be here", "Tu będą nagrania"), "");
            }
            let (row, gap, more) = (66.0 * s, 3.0 * s, 122.0 * s);
            let n = self.tapes.len();
            let opened = ui.fx.mix("open", self.open.is_some() as u8 as f32);
            self.scroll.fit(list, n as f32 * (row + gap) + if self.open.is_some() { more } else { 0.0 } + 10.0 * s);
            let at = ui.scene.cmds.len();
            let mut y = list.y - self.scroll.at;
            for i in 0..n {
                let on = self.open.filter(|o| o.0 == i);
                let h = row + if on.is_some() { more * opened } else { 0.0 };
                let r = Rect::new(list.x, y, list.w, h);
                y += h + gap;
                if r.bottom() < list.y || r.y > list.bottom() {
                    continue;
                }
                let t = self.tapes[i].clone();
                let big = ui.theme.r(22.0) * s;
                let corners = if on.is_some() { Corners::uniform(big) } else { ui::row_corners(i, n, big, 5.0 * s) };
                ui::pane(ui.scene, ui.theme, r, corners, ui.theme.card());
                let head = Rect::new(r.x, r.y, r.w, row);
                self.hits.add_in(head, list, Hit::Tape(i));
                let b = Rect::new(r.x + 12.0 * s, r.y + 11.0 * s, 44.0 * s, 44.0 * s);
                let playing = on.is_some_and(|o| o.2);
                ui::icon_button(ui, &format!("play{i}"), b, if playing { g::PAUSE } else { g::PLAY_ARROW }, on.is_some(), true);
                if on.is_some() {
                    self.hits.add_in(b, list, Hit::Toggle);
                }
                pocket::two(ui, head, b.right() + 14.0 * s, r.right() - 56.0 * s, t.name(), &format!("{} · {}", pocket::when(t.at), clock(t.ms)), c.on_surface, false, list);
                let m = Rect::new(r.right() - 52.0 * s, r.y + 11.0 * s, 44.0 * s, 44.0 * s);
                ui::icon(ui, m, g::MORE_VERT, 21.0, c.on_surface_variant);
                self.hits.add_in(m, list, Hit::Menu(i));
                if let Some((_, pos, _)) = on.filter(|_| opened > 0.6) {
                    let track = Rect::new(r.x + 20.0 * s, head.bottom() + 6.0 * s, r.w - 40.0 * s, 22.0 * s);
                    leafy_shell::widgets::slider(ui.scene, track, (pos as f32 / t.ms.max(1) as f32).min(1.0), ui.theme, s);
                    self.hits.add_in(track, list, Hit::Seek(track));
                    ui::label(ui, &clock(pos), REGULAR, 12.5, track.x, track.bottom() + 24.0 * s, c.on_surface_variant, list);
                    let end = clock(t.ms);
                    let w = crate::kit::text_width(ui, &end, REGULAR, 12.5);
                    ui::label(ui, &end, REGULAR, 12.5, track.right() - w, track.bottom() + 24.0 * s, c.on_surface_variant, list);
                    let y = track.bottom() + 40.0 * s;
                    let mid = r.x + r.w * 0.5;
                    let speed = format!("{}×", SPEEDS[self.speed]);
                    for (x, w, text, hit) in [(mid - 118.0 * s, 72.0 * s, "−10 s", Hit::Jump(-10_000)), (mid - 36.0 * s, 72.0 * s, speed.as_str(), Hit::Speed), (mid + 46.0 * s, 72.0 * s, "+10 s", Hit::Jump(10_000))] {
                        let q = Rect::new(x, y, w, 38.0 * s);
                        ui::pill_button(ui, &format!("j{x}"), q, None, text, false);
                        self.hits.add_in(q, list, hit);
                    }
                }
            }
            ui::clip_page(ui, at, list);
            self.scroll.bar(ui);
        }
        self.slide.apply(ui, start);
        // The red button, the same one that ends it.
        let going = ui.fx.mix("going", self.going.is_some() as u8 as f32);
        let red = Color::rgb(0xe0, 0x45, 0x45);
        let r = Rect::new(area.x + area.w * 0.5 - 46.0 * s, area.bottom() - foot + 26.0 * s, 92.0 * s, 92.0 * s);
        let k = ui.press_scale("record", r);
        let d = ui::scaled(r, k);
        ui::pane(ui.scene, ui.theme, d, Corners::uniform(d.w * 0.5), ui.theme.control());
        let dot = ui::scaled(d, 0.74 - 0.34 * going);
        ui.scene.push_solid(dot, dot.w * (0.5 - 0.25 * going), red);
        self.hits.add(r, Hit::Record);
        if let Some((_, held)) = self.going {
            for (x, ch, hit) in [(area.x + area.w * 0.5 - 130.0 * s, g::DELETE, Hit::Drop), (area.x + area.w * 0.5 + 74.0 * s, if held { g::FIBER_MANUAL_RECORD } else { g::PAUSE }, Hit::Pause)] {
                let b = Rect::new(x, r.y + 18.0 * s, 56.0 * s, 56.0 * s);
                ui::icon_button(ui, &format!("side{x}"), b, ch, false, true);
                self.hits.add(b, hit);
            }
        }
        if let Some((_, line)) = &mut self.naming {
            ui.scene.push_frost(1.0);
            ui.scene.push_solid(Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1), 0.0, Color::BLACK.with_alpha(0.28));
            self.hits.clear();
            self.hits.add(Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1), Hit::Back);
            let card = Rect::new(area.x + 16.0 * s, area.bottom() - 150.0 * s, area.w - 32.0 * s, 134.0 * s);
            ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(26.0) * s), c.container);
            let f = Rect::new(card.x + 14.0 * s, card.y + 14.0 * s, card.w - 28.0 * s, 52.0 * s);
            line.paint(ui, "name", f);
            self.hits.add(f, Hit::Field);
            let b = Rect::new(card.right() - 134.0 * s, card.bottom() - 56.0 * s, 120.0 * s, 44.0 * s);
            ui::pill_button(ui, "named", b, None, l("Save", "Zapisz"), true);
            self.hits.add(b, Hit::Named);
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
                Answer::This(t) => {
                    self.ask = None;
                    match t {
                        Act::Share(i) => drop(sys::part("share", &self.tapes[i].file)),
                        Act::Name(i) => {
                            let mut line = Line::new(self.tapes[i].name(), l("Name", "Nazwa"), g::EDIT);
                            line.focused = true;
                            line.edit.select_all();
                            self.naming = Some((i, line));
                            sys::call_bool("setKeyboard", true);
                        }
                        Act::Delete(i) => {
                            sys::part("delete", &self.tapes[i].file);
                            self.open = None;
                            self.reload();
                        }
                        Act::Discard => drop(sys::part("drop_current", "")),
                    }
                }
            }
            return;
        }
        if let (Some(Hit::Seek(r)), Ev::Move(x, _)) = (self.pressed.clone(), ev) {
            return self.seek(r, *x);
        }
        if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => {
                if let Some(Hit::Tape(i)) = self.hits.at(*x, *y) {
                    self.act(Hit::Menu(i));
                }
            }
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if let Some((_, line)) = &mut self.naming {
                    line.press(cx, *x, *y);
                }
                match self.pressed.clone() {
                    Some(Hit::Field) => cx.cursor = Cursor::Text,
                    Some(Hit::Seek(r)) => self.seek(r, *x),
                    _ => {}
                }
            }
            Ev::Move(x, y) if self.hits.at(*x, *y) == Some(Hit::Field) => cx.cursor = Cursor::Text,
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if k.sym == sym::RETURN && self.naming.is_some() => self.act(Hit::Named),
            Ev::Key(k) => {
                if let Some((_, line)) = &mut self.naming {
                    line.key(cx, k);
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving)
    }
    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.going.is_some() { 40 } else if self.open.is_some() { 100 } else { 30_000 }))
    }
    fn poll(&mut self) -> bool {
        if self.going.is_none() && self.open.is_none() {
            return false;
        }
        self.sync();
        true
    }
    fn told(&mut self, what: &str) {
        if what.starts_with("allowed") && std::mem::take(&mut self.want) && !sys::part("may", "").is_empty() {
            self.record();
        }
    }
}
