//! The calendar: a month, its days, and what is in them.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{self, Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::i18n;
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use leafy_shell::datetime::{civil_from_days, days_from_civil, DateTime};
use std::path::PathBuf;
use std::time::Duration;

const DAY: i64 = 86_400_000;

#[derive(Clone, Default, Debug, PartialEq)]
struct Event {
    id: String,
    title: String,
    from: i64,
    to: i64,
    whole: bool,
    color: u32,
    place: String,
    repeats: bool,
}

impl Event {
    /// Days since 1970 it touches; whole-day ones are kept in UTC.
    fn days(&self) -> (i64, i64) {
        let day = |ms: i64| if self.whole { ms.div_euclid(DAY) } else { pocket::day_of(ms) };
        (day(self.from), day((self.to - 1).max(self.from)))
    }
}

struct Cal {
    id: String,
    name: String,
    color: u32,
    shown: bool,
    writable: bool,
    account: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Month,
    Week,
    List,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Picks {
    FromDay,
    FromTime,
    ToDay,
    ToTime,
}

struct Form {
    id: String,
    title: Line,
    place: Line,
    notes: Line,
    whole: bool,
    /// Local days and minutes.
    from: (i64, i32),
    to: (i64, i32),
    rule: String,
    remind: Option<i32>,
    cal: usize,
    color: Option<u32>,
    picks: Option<Picks>,
    /// The month the small calendar shows.
    month: (i32, u32),
    /// The occurrence that was opened.
    at: i64,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Allow,
    View(usize),
    Today,
    Month(i32),
    Day(i64),
    New(i64, i32),
    Event(usize),
    Calendars,
    Show(usize),
    Back,
    // The form.
    Field,
    Whole,
    Pick(Picks),
    PickMonth(i32),
    PickDay(i64),
    PickHour(i32),
    PickMinute(i32),
    ClosePick,
    Rule(usize),
    Remind(usize),
    Cal(usize),
    Color(usize),
    Save,
    Delete,
    Map,
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Delete,
    Skip,
}

const RULES: [&str; 5] = ["", "FREQ=DAILY", "FREQ=WEEKLY", "FREQ=MONTHLY", "FREQ=YEARLY"];
const REMIND: [Option<i32>; 6] = [None, Some(0), Some(10), Some(30), Some(60), Some(1440)];
const COLORS: [u32; 7] = [0x5b8def, 0x3fa66b, 0xe0a030, 0xe0605a, 0xb070d0, 0x30a5b5, 0xd8709a];

pub struct Calendar {
    ready: bool,
    view: View,
    /// The chosen day.
    day: i64,
    /// Fraction of a month the page is pulled by, then let go.
    pull: f32,
    pulled: Option<(f32, f32, f32)>,
    events: Vec<Event>,
    loaded: (i64, i64),
    cals: Vec<Cal>,
    choosing: bool,
    form: Option<Form>,
    slide: Slide,
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
    to_noon: bool,
}

fn today() -> i64 {
    pocket::day_of(pocket::now_ms())
}

/// Local midnight of a day, and a time in it, in milliseconds.
fn moment(day: i64, minute: i32) -> i64 {
    let raw = day * 86_400 + minute as i64 * 60;
    let off = DateTime::from_unix(raw).utc_offset as i64;
    // The offset may change that very night.
    let off = DateTime::from_unix(raw - off).utc_offset as i64;
    (raw - off) * 1000
}

fn minute_of(ms: i64) -> i32 {
    let d = DateTime::from_unix(ms.div_euclid(1000));
    (d.hour * 60 + d.minute) as i32
}

/// 0 Monday … 6 Sunday.
fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

fn month_start(y: i32, m: u32) -> i64 {
    days_from_civil(y, m, 1)
}

fn plus_months(y: i32, m: u32, n: i32) -> (i32, u32) {
    let k = y * 12 + m as i32 - 1 + n;
    (k.div_euclid(12), k.rem_euclid(12) as u32 + 1)
}

fn day_title(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    let w = i18n::weekday(i18n::current(), ((day + 4).rem_euclid(7)) as u32, false);
    let year = if y == DateTime::now().year { String::new() } else { format!(" {y}") };
    match day - today() {
        0 => l("Today", "Dziś").into(),
        1 => l("Tomorrow", "Jutro").into(),
        _ => format!("{}, {d} {}{year}", pocket::capital(w), i18n::month(i18n::current(), m, false, false)),
    }
}

fn hm(minute: i32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

impl Calendar {
    pub fn new(at: Option<PathBuf>) -> Calendar {
        let mut c = Calendar {
            ready: !sys::part("ready", "").is_empty(),
            view: View::Month,
            day: today(),
            pull: 0.0,
            pulled: None,
            events: Vec::new(),
            loaded: (0, 0),
            cals: Vec::new(),
            choosing: false,
            form: None,
            slide: Slide::default(),
            scroll: Scroll::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
            to_noon: true,
        };
        c.reload();
        if let Some(at) = at.and_then(|a| a.to_str().map(str::to_string)) {
            c.told(&format!("open\n{at}"));
        }
        c
    }

    fn reload(&mut self) {
        self.loaded = (0, 0);
        if !self.ready {
            return;
        }
        self.cals = sys::part("calendars", "")
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 5).then(|| Cal { id: f[0].into(), name: f[1].into(), color: f[2].parse().unwrap_or(0), shown: f[3] == "1", writable: f[4] == "1", account: f[5].into() })
            })
            .collect();
        self.load();
    }

    /// Half a year around the chosen day.
    fn load(&mut self) {
        if !self.ready || self.day - 45 > self.loaded.0 && self.day + 75 < self.loaded.1 {
            return;
        }
        self.loaded = (self.day - 100, self.day + 190);
        let mut all: Vec<Event> = sys::part("between", &format!("{} {}", moment(self.loaded.0, 0), moment(self.loaded.1, 0)))
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 8).then(|| Event {
                    id: f[0].into(),
                    title: if f[1].is_empty() { pocket::l("No title", "Bez tytułu").into() } else { f[1].into() },
                    from: f[2].parse().unwrap_or(0),
                    to: f[3].parse().unwrap_or(0),
                    whole: f[4] == "1",
                    color: f[5].parse().unwrap_or(0),
                    place: f[6].into(),
                    repeats: !f[8].is_empty(),
                })
            })
            .collect();
        all.sort_by_key(|e| (e.days().0, !e.whole, e.from));
        self.events = all;
    }

    fn on(&self, day: i64) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.events.len())
            .filter(|i| {
                let (a, b) = self.events[*i].days();
                (a..=b).contains(&day)
            })
            .collect();
        v.sort_by_key(|i| (!self.events[*i].whole, self.events[*i].from));
        v
    }

    fn go(&mut self, day: i64) {
        self.day = day;
        self.load();
        if self.view == View::Month {
            self.scroll.at = 0.0;
        }
    }

    fn turn(&mut self, n: i32) {
        if self.view == View::Week {
            self.go(self.day + n as i64 * 7);
        } else {
            let (y, m, d) = civil_from_days(self.day);
            let (y, m) = plus_months(y, m, n);
            let len = month_start(plus_months(y, m, 1).0, plus_months(y, m, 1).1) - month_start(y, m);
            let first = month_start(y, m);
            let t = today();
            self.go(if (first..first + len).contains(&t) { t } else { first + (d as i64 - 1).min(len - 1) });
        }
        self.slide.moved(n > 0);
    }

    fn start(&mut self, day: i64, minute: i32) {
        let cal = self.cals.iter().position(|c| c.writable).unwrap_or(0);
        let (y, m, _) = civil_from_days(day);
        let mut title = Line::new("", l("What", "Co"), g::EDIT);
        title.focused = true;
        let end = minute + 60;
        self.form = Some(Form {
            id: String::new(),
            title,
            place: Line::new("", l("Where", "Gdzie"), g::MAP),
            notes: Line::new("", l("Notes", "Notatki"), g::DESCRIPTION),
            whole: false,
            from: (day, minute),
            to: (day + (end / 1440) as i64, end % 1440),
            rule: String::new(),
            remind: Some(10),
            cal,
            color: None,
            picks: None,
            month: (y, m),
            at: 0,
        });
        self.scroll = Scroll::default();
        self.slide.moved(true);
        sys::call_bool("setKeyboard", true);
    }

    fn edit(&mut self, id: &str, at: i64) {
        let text = sys::part("event", id);
        let mut lines = text.split('\n');
        let f: Vec<String> = lines.next().unwrap_or("").split('\t').map(str::to_string).collect();
        if f.len() < 8 {
            return;
        }
        let remind = lines.next().unwrap_or("").split(' ').next().and_then(|v| v.parse().ok());
        let (mut from, mut to): (i64, i64) = (f[3].parse().unwrap_or(0), f[4].parse().unwrap_or(0));
        // Of a repeating one, the occurrence that was opened, for its date.
        if at > 0 {
            (from, to) = (at, at + to - from);
        }
        let first: i64 = f[3].parse().unwrap_or(0);
        if !f[6].is_empty() {
            (from, to) = (first, first + to - from);
        }
        let whole = f[5] == "1";
        let split = |ms: i64| if whole { (ms.div_euclid(DAY), 9 * 60) } else { (pocket::day_of(ms), minute_of(ms)) };
        let (a, mut b) = (split(from), split(to));
        if whole {
            b.0 -= 1;
        }
        let (y, m, _) = civil_from_days(a.0);
        self.form = Some(Form {
            id: id.into(),
            title: Line::new(&f[0], l("What", "Co"), g::EDIT),
            place: Line::new(&f[1], l("Where", "Gdzie"), g::MAP),
            notes: Line::new(&f[2].replace('\u{2028}', " "), l("Notes", "Notatki"), g::DESCRIPTION),
            whole,
            from: a,
            to: b,
            rule: f[6].clone(),
            remind,
            cal: self.cals.iter().position(|c| c.id == f[7]).unwrap_or(0),
            color: f.get(8).and_then(|c| c.parse().ok()),
            picks: None,
            month: (y, m),
            at,
        });
        self.scroll = Scroll::default();
        self.slide.moved(true);
    }

    fn save(&mut self) {
        let Some(f) = self.form.take() else { return };
        let one = |s: &str| s.replace('\n', "\u{2028}");
        let (from, to) = if f.whole { (f.from.0 * DAY, (f.to.0.max(f.from.0) + 1) * DAY) } else { (moment(f.from.0, f.from.1), moment(f.to.0, f.to.1).max(moment(f.from.0, f.from.1))) };
        let arg = [
            f.id,
            one(f.title.text()),
            one(f.place.text()),
            one(f.notes.text()),
            from.to_string(),
            to.to_string(),
            (f.whole as u8).to_string(),
            f.rule,
            self.cals.get(f.cal).map(|c| c.id.clone()).unwrap_or_default(),
            f.color.map(|c| c.to_string()).unwrap_or_default(),
            f.remind.map(|c| c.to_string()).unwrap_or_default(),
        ];
        sys::part("save", &arg.join("\n"));
        self.day = f.from.0;
        self.slide.moved(false);
        self.scroll = Scroll::default();
        self.reload();
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Allow => drop(sys::part("ready", "ask")),
            Hit::View(i) => {
                self.view = [View::Month, View::Week, View::List][i];
                self.scroll = Scroll::default();
                self.to_noon = true;
                self.slide.moved(true);
            }
            Hit::Today => {
                self.go(today());
                self.scroll.at = 0.0;
                self.to_noon = true;
            }
            Hit::Month(n) => self.turn(n),
            Hit::Day(d) => {
                if self.day == d && self.view == View::Month {
                    return;
                }
                self.go(d);
            }
            Hit::New(d, m) => self.start(d, m),
            Hit::Event(i) => {
                if let Some(e) = self.events.get(i).cloned() {
                    self.edit(&e.id, e.from);
                }
            }
            Hit::Calendars => {
                self.choosing = true;
                self.slide.moved(true);
            }
            Hit::Show(i) => {
                let c = &mut self.cals[i];
                c.shown = !c.shown;
                sys::part("show", &format!("{}{}", if c.shown { '+' } else { '-' }, c.id));
                self.loaded = (0, 0);
                self.load();
            }
            Hit::Back => self.back(),
            Hit::Save => self.save(),
            Hit::Delete => {
                let Some(f) = &self.form else { return };
                let rows = if f.rule.is_empty() {
                    vec![(g::DELETE, l("Delete", "Usuń").to_string(), Act::Delete)]
                } else {
                    vec![(g::EVENT, l("Only this one", "Tylko to jedno").to_string(), Act::Skip), (g::DELETE, l("All of them", "Wszystkie").to_string(), Act::Delete)]
                };
                self.ask = Some(Ask::new(l("Delete the event?", "Usunąć wydarzenie?"), f.title.text(), rows));
            }
            Hit::Map => {
                if let Some(f) = &self.form {
                    sys::part("map", f.place.text());
                }
            }
            h => self.form_act(h),
        }
    }

    fn form_act(&mut self, h: Hit) {
        let Some(f) = &mut self.form else { return };
        match h {
            Hit::Whole => f.whole = !f.whole,
            Hit::Pick(p) => {
                f.picks = Some(p);
                let day = if matches!(p, Picks::FromDay | Picks::FromTime) { f.from.0 } else { f.to.0 };
                let (y, m, _) = civil_from_days(day);
                f.month = (y, m);
                for e in [&mut f.title, &mut f.place, &mut f.notes] {
                    e.focused = false;
                }
            }
            Hit::PickMonth(n) => f.month = plus_months(f.month.0, f.month.1, n),
            Hit::PickDay(d) => {
                if f.picks == Some(Picks::FromDay) {
                    f.to.0 += d - f.from.0;
                    f.from.0 = d;
                } else {
                    f.to.0 = d.max(f.from.0);
                }
                f.picks = None;
            }
            Hit::PickHour(v) | Hit::PickMinute(v) => {
                let hour = matches!(h, Hit::PickHour(_));
                let first = f.picks == Some(Picks::FromTime);
                let t = if first { &mut f.from } else { &mut f.to };
                let was = t.1;
                t.1 = if hour { v * 60 + was % 60 } else { was / 60 * 60 + v };
                if first {
                    // The end moves along.
                    let end = f.to.0 * 1440 + (f.to.1 + f.from.1 - was) as i64;
                    f.to = (end.div_euclid(1440), end.rem_euclid(1440) as i32);
                } else if f.to < f.from {
                    f.to.0 = f.from.0 + (f.to.1 < f.from.1) as i64;
                }
                if !hour {
                    f.picks = None;
                }
            }
            Hit::ClosePick => f.picks = None,
            Hit::Rule(i) => f.rule = RULES[i].into(),
            Hit::Remind(i) => f.remind = REMIND[i],
            Hit::Cal(i) => f.cal = i,
            Hit::Color(i) => f.color = if f.color == Some(COLORS[i]) { None } else { Some(COLORS[i]) },
            _ => {}
        }
    }

    fn back(&mut self) {
        if let Some(f) = &mut self.form {
            if f.picks.take().is_none() {
                self.form = None;
                self.slide.moved(false);
                self.scroll = Scroll::default();
            }
        } else if self.choosing {
            self.choosing = false;
            self.slide.moved(false);
        } else if self.day != today() {
            self.act(Hit::Today);
        } else if self.view != View::Month {
            self.act(Hit::View(0));
        }
    }

    // -------------------------------------------------------------- paint

    /// The days of a month in `r`; what each one leads to comes from `hit`.
    #[allow(clippy::too_many_arguments)]
    fn paint_month(ui: &mut Ui, hits: &mut Hits<Hit>, r: Rect, month: (i32, u32), picked: i64, events: Option<&[Event]>, id: &str, hit: impl Fn(i64) -> Hit) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let first = month_start(month.0, month.1);
        let next = plus_months(month.0, month.1, 1);
        let end = month_start(next.0, next.1);
        let start = first - weekday(first);
        let w = r.w / 7.0;
        for i in 0..7 {
            let name = i18n::weekday(i18n::current(), ((i + 1) % 7) as u32, true);
            ui::label_centered(ui, name.trim_end_matches('.'), BOLD, 12.0, Rect::new(r.x + i as f32 * w, r.y, w, 24.0 * s), if i > 4 { c.primary } else { c.on_surface_variant });
        }
        let h = (r.h - 26.0 * s) / 6.0;
        let now = today();
        for i in 0..42i64 {
            let day = start + i;
            let cell = Rect::new(r.x + (i % 7) as f32 * w, r.y + 26.0 * s + (i / 7) as f32 * h, w, h);
            if i >= 35 && day >= end {
                break;
            }
            let own = (first..end).contains(&day);
            let d = (h - if events.is_some() { 12.0 * s } else { 4.0 * s }).min(w - 6.0 * s).min(42.0 * s);
            let disc = Rect::new(cell.x + (w - d) * 0.5, cell.y + 1.0 * s, d, d);
            let key = format!("{id}{day}");
            let on = ui.fx.mix(&format!("{key}:on"), (day == picked) as u8 as f32);
            let hov = ui.hover_mix(&key, cell);
            if day == now || on > 0.01 || hov > 0.01 {
                let bg = if day == now { c.primary_container } else { c.on_surface.with_alpha(0.08 * hov) }.mix(c.primary, on);
                ui.scene.push_solid(disc, d * (0.5 - 0.2 * on), bg);
            }
            let ink = if day == now { c.on_primary_container } else { c.on_surface }.mix(c.on_primary, on).with_alpha(if own { 1.0 } else { 0.35 });
            let (_, _, num) = civil_from_days(day);
            ui::label_centered(ui, &num.to_string(), if day == now || day == picked { BOLD } else { REGULAR }, 15.5, disc, ink);
            if let Some(ev) = events {
                let mut tints: Vec<u32> = Vec::new();
                for e in ev {
                    let (a, b) = e.days();
                    if (a..=b).contains(&day) && !tints.contains(&e.color) && tints.len() < 4 {
                        tints.push(e.color);
                    }
                }
                let dot = 5.0 * s;
                let all = tints.len() as f32 * (dot + 2.0 * s) - 2.0 * s;
                for (k, t) in tints.iter().enumerate() {
                    ui.scene.push_solid(Rect::new(cell.x + (w - all) * 0.5 + k as f32 * (dot + 2.0 * s), disc.bottom() + 3.0 * s, dot, dot), dot * 0.5, hex(*t).with_alpha(if own { 1.0 } else { 0.4 }));
                }
            }
            hits.add(cell, hit(day));
        }
    }

    fn paint_event(&mut self, ui: &mut Ui, r: Rect, i: usize, k: usize, n: usize, clip: Rect) {
        let s = ui.scale;
        let e = self.events[i].clone();
        let ink = pocket::plate(ui, &format!("e{}{}", e.id, e.from), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
        ui.scene.push_solid(Rect::new(r.x + 14.0 * s, r.y + 14.0 * s, 5.0 * s, r.h - 28.0 * s), 2.5 * s, hex(e.color));
        let mut under = if e.whole { l("All day", "Cały dzień").to_string() } else { format!("{} – {}", hm(minute_of(e.from)), hm(minute_of(e.to))) };
        if !e.place.is_empty() {
            under += &format!(" · {}", e.place);
        }
        pocket::two(ui, r, r.x + 32.0 * s, r.right() - 14.0 * s, &e.title, &under, ink, false, clip);
        self.hits.add_in(r, clip, Hit::Event(i));
    }

    fn paint_page(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (y, m, _) = civil_from_days(self.day);
        let title = format!("{}{}", i18n::month(i18n::current(), m, false, true), if y == DateTime::now().year { String::new() } else { format!(" {y}") });
        let mut tools = vec![(g::TUNE, Hit::Calendars)];
        if self.day != today() {
            tools.insert(0, (g::TODAY, Hit::Today));
        }
        pocket::head(ui, &mut self.hits, &mut area, &title, None, &tools);
        let full = area;
        let start = ui.scene.cmds.len();
        match self.view {
            View::Month => {
                let h = (area.h * 0.52).min(360.0 * s);
                let r = Rect::new(area.x + 10.0 * s, area.y, area.w - 20.0 * s, h);
                Self::paint_month(ui, &mut self.hits, r, (y, m), self.day, Some(&self.events), "d", Hit::Day);
                let title = day_title(self.day);
                ui::label(ui, &title, BOLD, 15.0, area.x + (PAD + 6.0) * s, r.bottom() + 20.0 * s, c.primary, area);
                let list = Rect::new(area.x + PAD * s, r.bottom() + 40.0 * s, area.w - 2.0 * PAD * s, area.bottom() - r.bottom() - 40.0 * s);
                let day = self.on(self.day);
                let (row, gap) = (62.0 * s, 3.0 * s);
                self.scroll.fit(list, day.len() as f32 * (row + gap) + 86.0 * s);
                if day.is_empty() {
                    ui::label(ui, l("Nothing planned", "Nic w planach"), REGULAR, 15.0, list.x + 6.0 * s, list.y + 14.0 * s, c.on_surface_variant, list);
                }
                let at = ui.scene.cmds.len();
                let n = day.len();
                for (k, i) in day.into_iter().enumerate() {
                    let r = Rect::new(list.x, list.y + k as f32 * (row + gap) - self.scroll.at, list.w, row);
                    self.paint_event(ui, r, i, k, n, list);
                }
                ui::clip_page(ui, at, list);
            }
            View::Week => {
                let monday = self.day - weekday(self.day);
                let left = 44.0 * s;
                let w = (area.w - left - 10.0 * s) / 7.0;
                for i in 0..7i64 {
                    let day = monday + i;
                    let r = Rect::new(area.x + left + i as f32 * w, area.y, w, 54.0 * s);
                    let name = i18n::weekday(i18n::current(), ((i + 1) % 7) as u32, true);
                    ui::label_centered(ui, name.trim_end_matches('.'), REGULAR, 11.5, Rect::new(r.x, r.y, w, 18.0 * s), c.on_surface_variant);
                    let d = Rect::new(r.x + (w - 32.0 * s) * 0.5, r.y + 19.0 * s, 32.0 * s, 32.0 * s);
                    let (on, now) = (day == self.day, day == today());
                    if on || now {
                        ui.scene.push_solid(d, d.w * if on { 0.3 } else { 0.5 }, if on { c.primary } else { c.primary_container });
                    }
                    let (_, _, num) = civil_from_days(day);
                    ui::label_centered(ui, &num.to_string(), BOLD, 15.0, d, if on { c.on_primary } else if now { c.on_primary_container } else { c.on_surface });
                    self.hits.add(r, Hit::Day(day));
                }
                let mut y0 = area.y + 60.0 * s;
                // Whole days on top.
                let mut deep = 0;
                for i in 0..7i64 {
                    let all: Vec<usize> = self.on(monday + i).into_iter().filter(|e| self.events[*e].whole).take(3).collect();
                    for (k, e) in all.iter().enumerate() {
                        let ev = &self.events[*e];
                        let r = Rect::new(area.x + left + i as f32 * w + 1.0 * s, y0 + k as f32 * 22.0 * s, w - 2.0 * s, 20.0 * s);
                        ui.scene.push_solid(r, 6.0 * s, hex(ev.color));
                        let t = ui::fit(ui, &ev.title, REGULAR, 10.5, r.w - 6.0 * s);
                        ui::label(ui, &t, REGULAR, 10.5, r.x + 3.0 * s, r.y + r.h * 0.5, on_tint(ev.color), r);
                        self.hits.add(r, Hit::Event(*e));
                        deep = deep.max(k + 1);
                    }
                }
                y0 += deep as f32 * 22.0 * s + if deep > 0 { 4.0 * s } else { 0.0 };
                let list = Rect::new(area.x, y0, area.w, area.bottom() - y0);
                let hour = 54.0 * s;
                self.scroll.fit(list, 24.0 * hour + 90.0 * s);
                if std::mem::take(&mut self.to_noon) {
                    let h = DateTime::now().hour as f32;
                    self.scroll.at = ((h - 2.0) * hour).max(0.0);
                    self.scroll.fit(list, 24.0 * hour + 90.0 * s);
                }
                let at = ui.scene.cmds.len();
                let top = list.y - self.scroll.at + 8.0 * s;
                for h in 0..24 {
                    let y = top + h as f32 * hour;
                    ui.scene.push_solid(Rect::new(list.x + left, y, list.w - left - 10.0 * s, 1.0), 0.0, c.outline.with_alpha(0.28));
                    if h > 0 {
                        let t = format!("{h:02}");
                        ui::label(ui, &t, REGULAR, 11.5, list.x + 14.0 * s, y, c.on_surface_variant, list);
                    }
                    for i in 0..7i64 {
                        self.hits.add_in(Rect::new(list.x + left + i as f32 * w, y, w, hour), list, Hit::New(monday + i, h * 60));
                    }
                }
                for i in 0..7i64 {
                    let day = monday + i;
                    let (a, z) = (moment(day, 0), moment(day + 1, 0));
                    let all: Vec<usize> = self.on(day).into_iter().filter(|e| !self.events[*e].whole).collect();
                    // Side by side when they overlap.
                    let mut cols: Vec<i64> = Vec::new();
                    let mut placed: Vec<(usize, usize)> = Vec::new();
                    for e in all {
                        let ev = &self.events[e];
                        let col = cols.iter().position(|end| *end <= ev.from).unwrap_or(cols.len());
                        if col == cols.len() {
                            cols.push(0);
                        }
                        cols[col] = ev.to.max(ev.from + 1_200_000);
                        placed.push((e, col));
                    }
                    let n = cols.len().max(1) as f32;
                    for (e, col) in placed {
                        let ev = self.events[e].clone();
                        let (f, t) = ((ev.from.max(a) - a) as f32 / 3_600_000.0, (ev.to.min(z) - a) as f32 / 3_600_000.0);
                        let r = Rect::new(list.x + left + i as f32 * w + col as f32 * w / n + 1.0 * s, top + f * hour + 1.0, w / n - 2.0 * s, ((t - f) * hour - 2.0).max(18.0 * s));
                        ui.scene.push_solid(r, 7.0 * s, hex(ev.color));
                        for (k, line) in leafy_shell::notify::wrap_lines(ui.text, &ev.title, REGULAR, 10.5 * s, r.w - 6.0 * s, ((r.h / (14.0 * s)) as usize).max(1)).into_iter().enumerate() {
                            ui::label(ui, &line, REGULAR, 10.5, r.x + 3.0 * s, r.y + 9.0 * s + k as f32 * 14.0 * s, on_tint(ev.color), r);
                        }
                        self.hits.add_in(r, list, Hit::Event(e));
                    }
                }
                let now = pocket::now_ms();
                let k = pocket::day_of(now) - monday;
                if (0..7).contains(&k) {
                    let y = top + minute_of(now) as f32 / 60.0 * hour;
                    ui.scene.push_solid(Rect::new(list.x + left + k as f32 * w, y - 1.0 * s, w, 2.0 * s), 1.0 * s, c.error);
                    ui.scene.push_solid(Rect::new(list.x + left + k as f32 * w - 4.0 * s, y - 4.0 * s, 8.0 * s, 8.0 * s), 4.0 * s, c.error);
                }
                ui::clip_page(ui, at, list);
            }
            View::List => {
                let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
                let mut days: Vec<(i64, Vec<usize>)> = Vec::new();
                for d in self.day..(self.day + 120).min(self.loaded.1) {
                    let on = self.on(d);
                    if !on.is_empty() {
                        days.push((d, on));
                    }
                }
                let (row, gap, head) = (62.0 * s, 3.0 * s, 40.0 * s);
                let total: f32 = days.iter().map(|d| head + d.1.len() as f32 * (row + gap)).sum();
                self.scroll.fit(list, total + 90.0 * s);
                if days.is_empty() {
                    pocket::empty(ui, list, g::EVENT, l("Nothing planned", "Nic w planach"), "");
                }
                let at = ui.scene.cmds.len();
                let mut y = list.y - self.scroll.at;
                for (d, on) in days {
                    ui::label(ui, &day_title(d), BOLD, 14.0, list.x + 6.0 * s, y + head * 0.55, c.primary, list);
                    y += head;
                    let n = on.len();
                    for (k, i) in on.into_iter().enumerate() {
                        let r = Rect::new(list.x, y, list.w, row);
                        y += row + gap;
                        if r.bottom() > list.y && r.y < list.bottom() {
                            self.paint_event(ui, r, i, k, n, list);
                        }
                    }
                }
                ui::clip_page(ui, at, list);
                self.scroll.bar(ui);
            }
        }
        self.slide.apply(ui, start);
        if self.pull != 0.0 {
            ui.scene.transform_from(start, (0.0, 0.0), 1.0, self.pull, 0.0);
        }
        let hour = (DateTime::now().hour as i32 + 1).min(23) * 60;
        let r = pocket::fab(ui, full, g::ADD, "");
        self.hits.add(r, Hit::New(self.day, hour));
    }

    fn paint_calendars(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        pocket::head(ui, &mut self.hits, &mut area, l("Calendars", "Kalendarze"), Some(Hit::Back), &[]);
        let list = Rect::new(area.x + PAD * s, area.y + 6.0 * s, area.w - 2.0 * PAD * s, area.h - 6.0 * s);
        let n = self.cals.len();
        for i in 0..n {
            let r = Rect::new(list.x, list.y + i as f32 * 65.0 * s, list.w, 62.0 * s);
            let c = &self.cals[i];
            let ink = pocket::plate(ui, &format!("cal{i}"), r, ui::row_corners(i, n, ui.theme.r(20.0) * s, 5.0 * s), false);
            ui.scene.push_solid(Rect::new(r.x + 18.0 * s, r.y + 22.0 * s, 18.0 * s, 18.0 * s), 9.0 * s, hex(c.color));
            pocket::two(ui, r, r.x + 52.0 * s, r.right() - 60.0 * s, &c.name, if c.account == c.name { "" } else { &c.account }, ink, false, list);
            ui::checkbox(ui, &format!("calon{i}"), Rect::new(r.right() - 44.0 * s, r.y + 18.0 * s, 26.0 * s, 26.0 * s), c.shown);
            self.hits.add(r, Hit::Show(i));
        }
    }

    fn paint_form(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let Some(f) = &mut self.form else { return };
        let mut tools = Vec::new();
        if !f.id.is_empty() {
            tools.push((g::DELETE, Hit::Delete));
        }
        tools.push((g::CHECK, Hit::Save));
        pocket::head(ui, &mut self.hits, &mut area, if f.id.is_empty() { l("New event", "Nowe wydarzenie") } else { l("Event", "Wydarzenie") }, Some(Hit::Back), &tools);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let mut hits = Hits::new();
        let start = ui.scene.cmds.len();
        let top = list.y + 6.0 * s - self.scroll.at;
        let mut y = top;
        let r = Rect::new(list.x, y, list.w, 54.0 * s);
        f.title.paint(ui, "f:title", r);
        hits.add(r, Hit::Field);
        y += 66.0 * s;
        let r = Rect::new(list.x, y, list.w, 54.0 * s);
        let ink = pocket::plate(ui, "f:whole", r, ui::row_corners(0, 3, ui.theme.r(20.0) * s, 5.0 * s), false);
        ui::label(ui, l("All day", "Cały dzień"), REGULAR, 16.0, r.x + 18.0 * s, r.y + r.h * 0.5, ink, list);
        ui::checkbox(ui, "f:wholeon", Rect::new(r.right() - 44.0 * s, r.y + 14.0 * s, 26.0 * s, 26.0 * s), f.whole);
        hits.add(r, Hit::Whole);
        y += 57.0 * s;
        let short = |d: i64| {
            let (_, m, n) = civil_from_days(d);
            format!("{} {n} {}", i18n::weekday(i18n::current(), ((d + 4).rem_euclid(7)) as u32, true), i18n::month(i18n::current(), m, true, false))
        };
        for (k, (text, at, d, t)) in [(l("From", "Od"), f.from, Picks::FromDay, Picks::FromTime), (l("To", "Do"), f.to, Picks::ToDay, Picks::ToTime)].into_iter().enumerate() {
            let r = Rect::new(list.x, y, list.w, 54.0 * s);
            let ink = pocket::plate(ui, &format!("f:when{k}"), r, ui::row_corners(k + 1, 3, ui.theme.r(20.0) * s, 5.0 * s), false);
            ui::label(ui, text, REGULAR, 16.0, r.x + 18.0 * s, r.y + r.h * 0.5, ink, list);
            let mut right = r.right() - 10.0 * s;
            if !f.whole {
                let w = kit::text_width(ui, &hm(at.1), BOLD, 13.0) + 24.0 * s;
                let q = kit::chip(ui, &format!("f:t{k}"), right - w, r.y + 11.0 * s, &hm(at.1), f.picks == Some(t));
                hits.add(q, Hit::Pick(t));
                right = q.x - 6.0 * s;
            }
            let day = short(at.0);
            let w = kit::text_width(ui, &day, BOLD, 13.0) + 24.0 * s;
            let q = kit::chip(ui, &format!("f:d{k}"), right - w, r.y + 11.0 * s, &day, f.picks == Some(d));
            hits.add(q, Hit::Pick(d));
            y += 57.0 * s;
        }
        // The small calendar or the clock, under the dates.
        if let Some(p) = f.picks {
            let day = matches!(p, Picks::FromDay | Picks::ToDay);
            let h = if day { 316.0 } else { 296.0 } * s;
            let card = Rect::new(list.x, y + 6.0 * s, list.w, h);
            ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(22.0) * s), c.container_high);
            if day {
                let name = format!("{} {}", i18n::month(i18n::current(), f.month.1, false, true), f.month.0);
                ui::label_centered(ui, &name, BOLD, 15.0, Rect::new(card.x, card.y + 8.0 * s, card.w, 38.0 * s), c.on_surface);
                for (x, ch, n) in [(card.x + 10.0 * s, g::ARROW_BACK, -1), (card.right() - 48.0 * s, g::ARROW_FORWARD, 1)] {
                    let b = Rect::new(x, card.y + 8.0 * s, 38.0 * s, 38.0 * s);
                    ui::icon_button(ui, &format!("f:m{n}"), b, ch, false, true);
                    hits.add(b, Hit::PickMonth(n));
                }
                let r = Rect::new(card.x + 10.0 * s, card.y + 52.0 * s, card.w - 20.0 * s, card.h - 58.0 * s);
                Self::paint_month(ui, &mut hits, r, f.month, if p == Picks::FromDay { f.from.0 } else { f.to.0 }, None, "f:pick", Hit::PickDay);
            } else {
                let at = if p == Picks::FromTime { f.from.1 } else { f.to.1 };
                let w = (card.w - 24.0 * s - 5.0 * 5.0 * s) / 6.0;
                for h in 0..24 {
                    let r = Rect::new(card.x + 12.0 * s + (h % 6) as f32 * (w + 5.0 * s), card.y + 12.0 * s + (h / 6) as f32 * 41.0 * s, w, 36.0 * s);
                    key(ui, &format!("f:h{h}"), r, &h.to_string(), at / 60 == h);
                    hits.add(r, Hit::PickHour(h));
                }
                ui.scene.push_solid(Rect::new(card.x + 20.0 * s, card.y + 180.0 * s, card.w - 40.0 * s, 1.0), 0.0, c.outline.with_alpha(0.4));
                for m in 0..12 {
                    let r = Rect::new(card.x + 12.0 * s + (m % 6) as f32 * (w + 5.0 * s), card.y + 192.0 * s + (m / 6) as f32 * 41.0 * s, w, 36.0 * s);
                    key(ui, &format!("f:n{m}"), r, &format!(":{:02}", m * 5), at % 60 == m * 5);
                    hits.add(r, Hit::PickMinute(m * 5));
                }
            }
            y += h + 14.0 * s;
        }
        y += 12.0 * s;
        let r = Rect::new(list.x, y, list.w - if f.place.text().is_empty() { 0.0 } else { 60.0 * s }, 54.0 * s);
        f.place.paint(ui, "f:place", r);
        hits.add(r, Hit::Field);
        if !f.place.text().is_empty() {
            let b = Rect::new(list.right() - 52.0 * s, y + 1.0 * s, 52.0 * s, 52.0 * s);
            ui::icon_button(ui, "f:map", b, g::OPEN_IN_NEW, false, true);
            hits.add(b, Hit::Map);
        }
        y += 60.0 * s;
        let r = Rect::new(list.x, y, list.w, 54.0 * s);
        f.notes.paint(ui, "f:notes", r);
        hits.add(r, Hit::Field);
        y += 72.0 * s;
        let band = Rect::new(list.x, area.y, list.w, area.h);
        let rules = [l("Once", "Raz"), l("Daily", "Codziennie"), l("Weekly", "Co tydzień"), l("Monthly", "Co miesiąc"), l("Yearly", "Co rok")];
        let picked = RULES.iter().rposition(|r| if r.is_empty() { f.rule.is_empty() } else { f.rule.starts_with(r) });
        y = kit::chips(ui, &mut hits, "f:rule", band, y, l("Repeats", "Powtarzanie"), &rules, picked, Hit::Rule);
        let remind = [l("None", "Brak"), l("On time", "O czasie"), "10 min", "30 min", "1 h", l("A day", "Dzień")];
        y = kit::chips(ui, &mut hits, "f:remind", band, y, l("Reminder", "Przypomnienie"), &remind, REMIND.iter().position(|r| *r == f.remind), Hit::Remind);
        if f.id.is_empty() && self.cals.iter().filter(|c| c.writable).count() > 1 {
            let names: Vec<(usize, &str)> = self.cals.iter().enumerate().filter(|c| c.1.writable).map(|(i, c)| (i, c.name.as_str())).collect();
            let list: Vec<&str> = names.iter().map(|n| n.1).collect();
            y = kit::chips(ui, &mut hits, "f:cal", band, y, l("Calendar", "Kalendarz"), &list, names.iter().position(|n| n.0 == f.cal), |i| Hit::Cal(names[i].0));
        }
        ui::label(ui, l("Colour", "Kolor"), REGULAR, 12.0, list.x, y + 8.0 * s, c.on_surface_variant, area);
        for (i, t) in COLORS.iter().enumerate() {
            let r = Rect::new(list.x + i as f32 * 46.0 * s, y + 22.0 * s, 38.0 * s, 38.0 * s);
            let on = ui.fx.mix(&format!("f:c{i}"), (f.color == Some(*t)) as u8 as f32);
            ui.scene.push_solid(r, r.w * (0.5 - 0.2 * on), hex(*t));
            if on > 0.5 {
                ui::icon(ui, r, g::CHECK, 18.0, Color::WHITE);
            }
            hits.add(r, Hit::Color(i));
        }
        y += 80.0 * s;
        self.scroll.fit(area, y - top + 20.0 * s);
        ui::clip_page(ui, start, list);
        self.hits.extend_in(hits, area);
        self.scroll.bar(ui);
    }
}

fn key(ui: &mut Ui, id: &str, r: Rect, text: &str, on: bool) {
    let c = ui.theme.roles.clone();
    let m = ui.fx.mix(&format!("{id}:on"), on as u8 as f32);
    let hov = ui.hover_mix(id, r);
    ui::pane(ui.scene, ui.theme, r, Corners::uniform(r.h * (0.5 - 0.2 * m)), ui.theme.control().mix(c.container_highest, hov).mix(c.primary, m));
    ui::label_centered(ui, text, if on { BOLD } else { REGULAR }, 14.5, r, c.on_surface.mix(c.on_primary, m));
}

fn hex(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Text on an event of this colour.
fn on_tint(v: u32) -> Color {
    if hex(v).luminance() > 0.4 { Color::rgb(20, 20, 24) } else { Color::WHITE }
}

impl App for Calendar {
    fn app_id(&self) -> &'static str {
        "leafy-calendar"
    }
    fn title(&self) -> String {
        l("Calendar", "Kalendarz").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        let start = ui.scene.cmds.len();
        if !self.ready {
            let r = pocket::empty(ui, area, g::CALENDAR_MONTH, l("Your plans stay in this phone's calendar. Allow access to see them.", "Plany zostają w kalendarzu telefonu. Zezwól na dostęp, żeby je zobaczyć."), l("Allow", "Zezwól"));
            self.hits.add(r, Hit::Allow);
        } else if self.form.is_some() {
            self.paint_form(ui, area);
            self.slide.apply(ui, start);
        } else if self.choosing {
            self.paint_calendars(ui, area);
            self.slide.apply(ui, start);
        } else {
            let mut rest = area;
            let at = [View::Month, View::Week, View::List].iter().position(|v| *v == self.view).unwrap_or(0);
            for (i, r) in ui::nav_bar(ui, &mut rest, &[(l("Month", "Miesiąc"), g::CALENDAR_MONTH), (l("Week", "Tydzień"), g::EVENT), (l("Plan", "Plan"), g::SCHEDULE)], at).into_iter().enumerate() {
                self.hits.add(r, Hit::View(i));
            }
            self.paint_page(ui, rest);
        }
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, area: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => self.ask = None,
                Answer::This(t) => {
                    self.ask = None;
                    if let Some(f) = self.form.take() {
                        match t {
                            Act::Delete => sys::part("delete", &f.id),
                            Act::Skip => sys::part("skip", &format!("{} {}", f.id, f.at)),
                        };
                        self.slide.moved(false);
                        self.reload();
                    }
                }
            }
            return;
        }
        let page = self.form.is_none() && !self.choosing;
        if let (true, Some((from, _, _)), Ev::Move(x, _)) = (page && self.view != View::List, self.pulled, ev) {
            // Sideways: another month or week.
            self.pull = (x - from).clamp(-area.w * 0.6, area.w * 0.6);
            if self.pull.abs() < 10.0 * cx.scale {
                self.pull = 0.0;
            } else {
                return;
            }
        }
        if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                self.pulled = Some((*x, *y, 0.0));
                if let Some(f) = &mut self.form {
                    for e in [&mut f.title, &mut f.place, &mut f.notes] {
                        e.press(cx, *x, *y);
                    }
                }
                if self.pressed == Some(Hit::Field) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Move(x, y) if self.hits.at(*x, *y) == Some(Hit::Field) => cx.cursor = Cursor::Text,
            Ev::Up { x, y, button: BTN_LEFT } => {
                self.pulled = None;
                let pull = std::mem::take(&mut self.pull);
                if pull.abs() > area.w * 0.14 {
                    self.turn(if pull < 0.0 { 1 } else { -1 });
                    return;
                }
                let was = self.pressed.take();
                if pull != 0.0 || self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Leave => {
                self.pulled = None;
                self.pull = 0.0;
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) => {
                if let Some(f) = &mut self.form {
                    for e in [&mut f.title, &mut f.place, &mut f.notes] {
                        if e.key(cx, k) {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving)
    }
    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_secs(60))
    }
    fn poll(&mut self) -> bool {
        true
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        match verb {
            "allowed" => {
                self.ready = !sys::part("ready", "").is_empty();
                self.reload();
            }
            "changed" => {
                self.loaded = (0, 0);
                self.load();
            }
            "open" => {
                let mut lines = arg.split('\n');
                let f: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
                let num = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                match f[0] {
                    "event" => self.edit(f.get(1).copied().unwrap_or(""), num(2)),
                    "day" => self.go(pocket::day_of(num(1))),
                    "new" => {
                        let from = if num(1) > 0 { num(1) } else { pocket::now_ms() + 3_600_000 };
                        self.start(pocket::day_of(from), minute_of(from) / 5 * 5);
                        if let Some(form) = &mut self.form {
                            if num(2) > from {
                                form.to = (pocket::day_of(num(2)), minute_of(num(2)));
                            }
                            for (e, t) in [&mut form.title, &mut form.place, &mut form.notes].into_iter().zip(lines) {
                                e.edit.set(&t.replace('\u{2028}', " "));
                            }
                        }
                    }
                    _ => {}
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
    fn months_and_weeks() {
        assert_eq!(plus_months(2026, 12, 1), (2027, 1));
        assert_eq!(plus_months(2026, 1, -1), (2025, 12));
        // 28 December 2026 is a Monday.
        assert_eq!(weekday(days_from_civil(2026, 12, 28)), 0);
    }
}
