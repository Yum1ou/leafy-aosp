//! The Clock app: alarms, timers, pomodoro, a stopwatch and other cities.
//! It only changes `leafy_core::clock`'s file; the shell rings.

use crate::app::{sym, App, Cx, Ev, Finger, Tip, Ui, BTN_LEFT};
use crate::kit::{self, Drum, Hits, Line, Scroll};
use crate::ui::{self, glyph};
use leafy_core::clock::{self, digits, Alarm, Clock, Phase, What};
use leafy_core::i18n::{self, t};
use leafy_core::layout::Rect;
use leafy_render::Corners;
use std::time::{Duration, Instant};

const TIMER: char = '\u{e492}';
const ALARM: char = '\u{e006}';
const COFFEE: char = '\u{e1c2}';
const HOURGLASS: char = '\u{e2b2}';
const GLOBE: char = '\u{e288}';

pub const TABS: [&str; 5] = ["alarm", "timer", "pomodoro", "stopwatch", "world"];
const QUICK: [u32; 6] = [1, 3, 5, 10, 25, 60];
/// Monday first.
const DAYS: [u32; 7] = [1, 2, 3, 4, 5, 6, 0];

#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Tab(usize),
    /// A new alarm, or one that is there.
    Open(Option<usize>),
    Keep,
    Shut,
    DropAlarm,
    Alarm(usize),
    Day(u32),
    Days(u8),
    Quick(u32),
    StartTimer,
    Hold(usize),
    Again(usize),
    DropTimer(usize),
    Pomo,
    Skip,
    StopPomo,
    Plan(usize, i32),
    Watch,
    Lap,
    Reset,
    Zone(String),
    DropZone(usize),
}

/// The alarm being set.
struct Setting {
    /// Which one it is; none: a new one.
    of: Option<usize>,
    days: u8,
    name: Line,
}

/// Monday to Friday, Saturday and Sunday.
const WORK: u8 = 0b0111110;
const FREE: u8 = 0b1000001;

pub struct ClockWin {
    tab: usize,
    c: Clock,
    seen: Option<std::time::SystemTime>,
    /// The timer's name; a city.
    fields: Vec<Line>,
    setting: Option<Setting>,
    /// The alarm's hour and minute; the timer's h, min, s.
    time: Vec<Drum>,
    long: Vec<Drum>,
    zones: Vec<String>,
    /// Offsets of the chosen cities from UTC, in minutes.
    offsets: Vec<Option<i32>>,
    asked: Option<Instant>,
    hits: Hits<Hit>,
    scroll: Scroll,
}

fn stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(clock::file()).and_then(|m| m.modified()).ok()
}

/// What `date` says a zone's offset is now ("+0530").
fn offset(zone: &str) -> Option<i32> {
    #[cfg(target_os = "android")]
    return crate::sys::zone_minutes(zone);
    #[cfg(not(target_os = "android"))]
    offset_of_date(zone)
}

#[cfg(not(target_os = "android"))]
fn offset_of_date(zone: &str) -> Option<i32> {
    let out = std::process::Command::new("date").arg("+%z").env("TZ", zone).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?;
    let n: i32 = s.trim().parse().ok()?;
    Some(n / 100 * 60 + n % 100)
}

fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

/// When an alarm rings: "Once", "Every day", "Mon, Wed".
fn when(days: u8) -> String {
    match days {
        0 => t("Once").into(),
        127 => t("Every day").into(),
        WORK => t("Weekdays").into(),
        FREE => t("Weekends").into(),
        _ => DAYS.into_iter().filter(|d| days >> d & 1 == 1).map(|d| i18n::weekday(i18n::current(), d, true)).collect::<Vec<_>>().join(", "),
    }
}

/// Minutes from `minute` of weekday `day` to the alarm.
fn ahead(days: u8, at: u32, day: u32, minute: u32) -> u32 {
    let d = (0..=7u32).find(|d| (*d > 0 || at > minute) && (days == 0 || days >> ((day + d) % 7) & 1 == 1)).unwrap_or(0);
    (d * 1440 + at).saturating_sub(minute)
}

impl ClockWin {
    pub fn new(tab: Option<&str>) -> ClockWin {
        let line = |v: &str, hint: &str| Line::new(v, hint, '\0');
        let c = Clock::load();
        let first = match c.shown(clock::now_ms()).map(|s| s.what) {
            Some(What::Timer) => 1,
            Some(What::Pomodoro(_)) => 2,
            Some(What::Watch) => 3,
            None => 0,
        };
        let mut w = ClockWin {
            tab: tab.and_then(|t| TABS.iter().position(|x| *x == t)).unwrap_or(first),
            c,
            seen: stamp(),
            fields: vec![line("", "Name"), Line::new("", "Add a city", glyph::MAGNIFYING_GLASS)],
            setting: None,
            time: Vec::new(),
            long: vec![Drum::new(24, 0), Drum::new(60, 5), Drum::new(60, 0)],
            zones: Vec::new(),
            offsets: Vec::new(),
            asked: None,
            hits: Hits::new(),
            scroll: Scroll::default(),
        };
        w.look_up();
        w
    }

    fn look_up(&mut self) {
        self.offsets = self.c.zones.iter().map(|z| offset(z)).collect();
        self.asked = Some(Instant::now());
    }

    fn edit(&mut self, f: impl FnOnce(&mut Clock)) {
        self.c = Clock::edit(f);
        self.seen = stamp();
        // There the app may be gone by then: the system wakes it.
        #[cfg(target_os = "android")]
        crate::sys::call("alarms");
    }

    /// Fields on this tab.
    fn shown(&self) -> &'static [usize] {
        match self.tab {
            1 => &[0],
            4 => &[1],
            _ => &[],
        }
    }

    fn act(&mut self, h: Hit) {
        let now = clock::now_ms();
        match h {
            Hit::Tab(i) => (self.tab, self.scroll.at) = (i, 0.0),
            Hit::Open(of) => {
                let there = of.and_then(|i| self.c.alarms.get(i));
                let minute = there.map_or(7 * 60, |a| a.minute) as usize;
                self.time = vec![Drum::new(24, minute / 60), Drum::new(60, minute % 60)];
                self.setting = Some(Setting { of, days: there.map_or(0, |a| a.days), name: Line::new(there.map_or("", |a| &a.name), "Name", '\0') });
                self.scroll.at = 0.0;
            }
            Hit::Shut => (self.setting, self.scroll.at) = (None, 0.0),
            Hit::Keep => {
                let Some(x) = self.setting.take() else { return };
                let new = Alarm { minute: (self.time[0].value() * 60 + self.time[1].value()) as u16, days: x.days, on: true, name: x.name.text().to_string() };
                self.edit(|c| {
                    match x.of.and_then(|i| c.alarms.get_mut(i)) {
                        Some(a) => *a = new,
                        None => c.alarms.push(new),
                    }
                    c.alarms.sort_by_key(|a| a.minute);
                });
                self.scroll.at = 0.0;
            }
            Hit::DropAlarm => {
                if let Some(i) = self.setting.take().and_then(|x| x.of) {
                    self.edit(|c| if i < c.alarms.len() { drop(c.alarms.remove(i)) });
                }
            }
            Hit::Alarm(i) => self.edit(|c| c.alarms.get_mut(i).into_iter().for_each(|a| a.on = !a.on)),
            Hit::Day(d) => self.setting.iter_mut().for_each(|x| x.days ^= 1 << d),
            Hit::Days(days) => self.setting.iter_mut().for_each(|x| x.days = days),
            Hit::Quick(m) => self.edit(|c| c.start_timer(m * 60, "", now)),
            Hit::StartTimer => {
                let secs = self.long.iter().fold(0, |all, d| all * 60 + d.value() as u32);
                let name = self.fields[0].text().to_string();
                if secs > 0 {
                    self.edit(|c| c.start_timer(secs, &name, now));
                }
            }
            Hit::Hold(i) => self.edit(|c| c.timers.get_mut(i).into_iter().for_each(|x| x.run = x.run.toggled(now))),
            Hit::Again(i) => self.edit(|c| c.timers.get_mut(i).into_iter().for_each(|x| x.run = clock::Run::Until(now + x.total))),
            Hit::DropTimer(i) => self.edit(|c| if i < c.timers.len() { drop(c.timers.remove(i)) }),
            Hit::Pomo => self.edit(|c| match c.pomo {
                Some((p, run)) => c.pomo = Some((p, run.toggled(now))),
                None => c.start_pomodoro(now),
            }),
            Hit::Skip => self.edit(|c| {
                c.next_phase(now);
            }),
            Hit::StopPomo => self.edit(|c| (c.pomo, c.rounds) = (None, 0)),
            Hit::Plan(i, by) => self.edit(|c| {
                let step = if i == 0 || i == 2 { 5 } else { 1 };
                c.plan[i] = (c.plan[i] as i32 + by * step).clamp(step, if i == 3 { 12 } else { 180 }) as u32;
            }),
            Hit::Watch => self.edit(|c| c.toggle_watch(now)),
            Hit::Lap => self.edit(|c| c.laps.push(c.watch(now))),
            Hit::Reset => self.edit(|c| (c.since, c.kept, c.laps) = (None, 0, Vec::new())),
            Hit::Zone(z) => {
                self.edit(|c| c.zones.push(z));
                self.fields[1].edit.set("");
                self.look_up();
            }
            Hit::DropZone(i) => {
                self.edit(|c| if i < c.zones.len() { drop(c.zones.remove(i)) });
                self.look_up();
            }
        }
    }

    /// The page an alarm is set on; returns where it ends.
    fn paint_setting(&mut self, ui: &mut Ui, a: Rect, mut y: f32) -> f32 {
        let Some(x) = self.setting.as_mut() else { return y };
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let gap = 8.0 * s;
        let card = Rect::new(a.x, y, a.w, Drum::height(s));
        kit::drums(ui, card, &mut self.time, None);
        y = card.bottom() + 4.0 * s;
        let now = leafy_shell::datetime::DateTime::now();
        let at = (self.time[0].value() * 60 + self.time[1].value()) as u32;
        let left = ahead(x.days, at, now.weekday, now.hour * 60 + now.minute);
        let (d, h, m) = (left / 1440, left / 60 % 24, left % 60);
        let parts = [(d, "d"), (h, "h"), (m, "min")];
        let tell = parts.iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", p.0, t(p.1))).collect::<Vec<_>>().join(" ");
        ui::label_centered(ui, &format!("{} {tell}", t("Rings in")), ui::REGULAR, 14.0, Rect::new(a.x, y, a.w, 32.0 * s), c.on_surface_variant);
        y += 38.0 * s;
        let r = Rect::new(a.x, y, a.w, 108.0 * s);
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(24.0 * s), ui.theme.card());
        // Seven round letters fill the row, three usual choices are under it.
        let step = ((a.w - 24.0 * s) / 7.0).min(56.0 * s);
        let x0 = r.x + (r.w - step * 7.0) * 0.5;
        for (k, d) in DAYS.into_iter().enumerate() {
            let on = x.days >> d & 1 == 1;
            let b = Rect::new(x0 + k as f32 * step + (step - 38.0 * s) * 0.5, y + 12.0 * s, 38.0 * s, 38.0 * s);
            let mix = ui.fx.mix(&format!("day{d}"), if on { 1.0 } else { 0.0 });
            let k = ui.press_scale(&format!("dayp{d}"), b);
            let shape = ui::scaled(b, k);
            ui::pane(ui.scene, ui.theme, shape, Corners::uniform((19.0 - 7.0 * mix) * s), ui.theme.control().mix(c.primary, mix));
            let short: String = i18n::weekday(i18n::current(), d, true).trim_end_matches('.').chars().take(2).collect();
            ui::label_centered(ui, &short, ui::BOLD, 13.0, shape, c.on_surface.mix(c.on_primary, mix));
            self.hits.add_in(Rect::new(x0 + step * (b.x - x0).div_euclid(step), b.y - 6.0 * s, step, 50.0 * s), a, Hit::Day(d));
        }
        let sets = [("Once", 0), ("Every day", 127), ("Weekdays", WORK), ("Weekends", FREE)];
        let widths: Vec<f32> = sets.iter().map(|v| kit::text_width(ui, t(v.0), ui::BOLD, 13.0) + 24.0 * s).collect();
        let mut bx = r.x + ((r.w - widths.iter().sum::<f32>() - 18.0 * s) * 0.5).max(12.0 * s);
        for (v, w) in sets.iter().zip(widths) {
            if bx + w > r.right() - 8.0 * s {
                break;
            }
            let b = kit::chip(ui, v.0, bx, y + 62.0 * s, t(v.0), x.days == v.1);
            self.hits.add_in(b, a, Hit::Days(v.1));
            bx += w + 6.0 * s;
        }
        y = r.bottom() + gap;
        x.name.paint(ui, "name", Rect::new(a.x, y, a.w, 48.0 * s));
        y += 60.0 * s;
        let mut buttons = vec![("Cancel", None, false, Hit::Shut), ("Save", None, true, Hit::Keep)];
        if x.of.is_some() {
            buttons.insert(0, ("Delete", Some(glyph::TRASH), false, Hit::DropAlarm));
        }
        let w = (a.w - gap * (buttons.len() as f32 - 1.0)) / buttons.len() as f32;
        for (i, (text, ch, main, hit)) in buttons.into_iter().enumerate() {
            let b = Rect::new(a.x + i as f32 * (w + gap), y, w, 50.0 * s);
            ui::pill_button(ui, text, b, ch, t(text), main);
            self.hits.add_in(b, a, hit);
        }
        y + 62.0 * s
    }

    /// The drums on the page now.
    fn drums(&mut self) -> &mut [Drum] {
        match self.tab {
            0 if self.setting.is_some() => &mut self.time,
            1 => &mut self.long,
            _ => &mut [],
        }
    }

    /// Cities whose name has what was typed.
    fn found(&mut self) -> Vec<String> {
        let q = self.fields[1].text().to_lowercase().replace(' ', "_");
        if q.chars().count() < 2 {
            return Vec::new();
        }
        if self.zones.is_empty() {
            let text = ["tzdata.zi", "zone1970.tab", "zone.tab"].iter().find_map(|f| std::fs::read_to_string(format!("/usr/share/zoneinfo/{f}")).ok()).unwrap_or_default();
            // "Z Europe/Warsaw …", "L Europe/Berlin Europe/Oslo", or tab columns.
            let mut all: Vec<String> = text
                .lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| match l.split(' ').next() {
                    Some("Z") => l.split(' ').nth(1),
                    Some("L") => l.split(' ').nth(2),
                    _ => l.split('\t').nth(2),
                })
                .filter(|z| z.contains('/') && !z.starts_with("Etc/"))
                .map(str::to_string)
                .collect();
            #[cfg(target_os = "android")]
            all.extend(crate::sys::zones().into_iter().filter(|z| z.contains('/') && !z.starts_with("Etc/")));
            all.sort();
            all.dedup();
            self.zones = all;
        }
        self.zones.iter().filter(|z| z.to_lowercase().contains(&q) && !self.c.zones.contains(z)).take(8).cloned().collect()
    }
}

/// Large digits in the middle of a card, with how much is left as a bar.
fn dial(ui: &mut Ui, a: Rect, y: f32, text: &str, over: &str, part: f32) -> f32 {
    let s = ui.scale;
    let c = ui.theme.roles.clone();
    let r = Rect::new(a.x, y, a.w, 176.0 * s);
    ui::pane(ui.scene, ui.theme, r, Corners::uniform(28.0 * s), ui.theme.card());
    ui::label_centered(ui, over, ui::REGULAR, 14.0, Rect::new(r.x, r.y + 14.0 * s, r.w, 24.0 * s), c.on_surface_variant);
    ui::label_centered(ui, text, ui::BOLD, 64.0, Rect::new(r.x, r.y + 38.0 * s, r.w, 92.0 * s), c.primary);
    let track = Rect::new(r.x + 28.0 * s, r.bottom() - 32.0 * s, r.w - 56.0 * s, 10.0 * s);
    kit::bar(ui, track, part, c.primary);
    r.bottom() + 12.0 * s
}

impl App for ClockWin {
    fn app_id(&self) -> &'static str {
        "leafy-clock"
    }
    fn title(&self) -> String {
        t("Clock").into()
    }
    fn size(&self) -> (u32, u32) {
        (560, 660)
    }

    fn paint(&mut self, ui: &mut Ui, mut area: Rect) {
        self.hits.clear();
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let now = clock::now_ms();
        let pad = 16.0 * s;
        let names = [(t("Alarms"), ALARM), (t("Timer"), HOURGLASS), (t("Pomodoro"), COFFEE), (t("Stopwatch"), TIMER), (t("World"), GLOBE)];
        for (i, r) in ui::nav_bar(ui, &mut area, &names, self.tab).into_iter().enumerate() {
            self.hits.add(r, Hit::Tab(i));
        }
        let a = Rect::new(area.x + pad, area.y + pad, area.w - 2.0 * pad, area.h - pad);
        let start = ui.scene.cmds.len();
        let mut y = a.y - self.scroll.at;
        let gap = 8.0 * s;
        let wide = |ui: &mut Ui, hits: &mut Hits<Hit>, y: f32, buttons: &[(&str, char, bool, Hit)]| {
            let w = (a.w - gap * (buttons.len() as f32 - 1.0)) / buttons.len() as f32;
            for (i, (text, ch, main, hit)) in buttons.iter().enumerate() {
                let r = Rect::new(a.x + i as f32 * (w + gap), y, w, 50.0 * s);
                ui::pill_button(ui, &format!("{hit:?}"), r, Some(*ch), t(text), *main);
                hits.add_in(r, a, hit.clone());
            }
            y + 62.0 * s
        };
        // A row of a list: big text, small text under it, buttons at its end.
        let row = |ui: &mut Ui, hits: &mut Hits<Hit>, y: f32, h: f32, at: (usize, usize), big: &str, small: &str, lit: bool, buttons: &[(char, bool, Hit)]| {
            let r = Rect::new(a.x, y, a.w, h);
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(at.0, at.1, 22.0 * s, 6.0 * s), ui.theme.card());
            let mut right = r.right() - 12.0 * s;
            for (ch, on, hit) in buttons.iter().rev() {
                let b = Rect::new(right - 40.0 * s, r.y + 13.0 * s, 40.0 * s, 40.0 * s);
                ui::icon_button(ui, &format!("{hit:?}"), b, *ch, *on, true);
                hits.add_in(b, a, hit.clone());
                right = b.x - 6.0 * s;
            }
            let fg = if lit { c.on_surface } else { c.on_surface_variant };
            let mid = r.y + if small.is_empty() { 33.0 } else { 25.0 } * s;
            ui::label(ui, big, ui::BOLD, 24.0, r.x + 20.0 * s, mid, fg, a);
            let small = ui::fit(ui, small, ui::REGULAR, 13.0, right - r.x - 28.0 * s);
            ui::label(ui, &small, ui::REGULAR, 13.0, r.x + 20.0 * s, r.y + 48.0 * s, c.on_surface_variant, a);
        };
        match self.tab {
            0 if self.setting.is_some() => y = self.paint_setting(ui, a, y),
            0 => {
                let n = self.c.alarms.len();
                for (i, al) in self.c.alarms.iter().enumerate() {
                    let h = 78.0 * s;
                    let r = Rect::new(a.x, y, a.w, h);
                    self.hits.add_in(r, a, Hit::Open(Some(i)));
                    let days = when(al.days);
                    let small = [al.name.as_str(), &days].iter().filter(|v| !v.is_empty()).copied().collect::<Vec<_>>().join("  ·  ");
                    row(ui, &mut self.hits, y, h, (i, n), &format!("{:02}:{:02}", al.minute / 60, al.minute % 60), &small, al.on, &[(ALARM, al.on, Hit::Alarm(i))]);
                    y += h + 3.0 * s;
                }
                if n == 0 {
                    ui::label_centered(ui, t("No alarms yet"), ui::REGULAR, 15.0, Rect::new(a.x, y + 60.0 * s, a.w, 30.0 * s), c.on_surface_variant);
                    y += 120.0 * s;
                }
                // Room for the round button.
                y += 84.0 * s;
                #[cfg(not(target_os = "android"))]
                {
                    y = crate::video::lines(ui, t("Alarms ring in the LeafyUI session while the computer is awake."), Rect::new(a.x + 4.0 * s, y + 10.0 * s, a.w - 8.0 * s, 60.0 * s), 13.0);
                }
            }
            1 => {
                y = kit::chips(ui, &mut self.hits, "quick", a, y, t("Start at once"), &QUICK.map(|m| format!("{m} min")).iter().map(String::as_str).collect::<Vec<_>>(), None, |i| Hit::Quick(QUICK[i]));
                let card = Rect::new(a.x, y, a.w, Drum::height(s));
                kit::drums(ui, card, &mut self.long, Some(&["h", "min", "s"]));
                y = card.bottom() + gap;
                self.fields[0].paint(ui, "tname", Rect::new(a.x, y, a.w, 48.0 * s));
                y += 4.0 * s;
                y = wide(ui, &mut self.hits, y + 54.0 * s, &[("Start", glyph::PLAY, true, Hit::StartTimer)]);
                let n = self.c.timers.len();
                for (i, x) in self.c.timers.iter().enumerate() {
                    let left = x.run.left(now);
                    let of = digits((x.total / 1000) as u32);
                    let small = if x.name.is_empty() { of } else { format!("{}  ·  {of}", x.name) };
                    row(ui, &mut self.hits, y, 78.0 * s, (i, n), &digits(((left + 999) / 1000) as u32), &small, !x.run.paused(), &[(if x.run.paused() { glyph::PLAY } else { glyph::PAUSE }, !x.run.paused(), Hit::Hold(i)), (glyph::ROTATE, false, Hit::Again(i)), (glyph::TRASH, false, Hit::DropTimer(i))]);
                    kit::bar(ui, Rect::new(a.x + 20.0 * s, y + 66.0 * s, a.w - 40.0 * s, 4.0 * s), left as f32 / x.total as f32, c.primary);
                    y += 81.0 * s;
                }
            }
            2 => {
                let (phase, left, paused) = self.c.pomo.map_or((Phase::Work, self.c.length(Phase::Work), true), |(p, r)| (p, r.left(now), r.paused()));
                let round = format!("{}  ·  {} {}", t(phase.label()), t("round"), self.c.rounds + (phase == Phase::Work) as u32);
                y = dial(ui, a, y, &digits(((left + 999) / 1000) as u32), &round, left as f32 / self.c.length(phase) as f32);
                let go = (if paused { "Start" } else { "Pause" }, if paused { glyph::PLAY } else { glyph::PAUSE }, true, Hit::Pomo);
                y = if self.c.pomo.is_some() {
                    wide(ui, &mut self.hits, y, &[go, ("Skip", glyph::SKIP_FORWARD, false, Hit::Skip), ("Stop", '\u{e46c}', false, Hit::StopPomo)])
                } else {
                    wide(ui, &mut self.hits, y, &[go])
                };
                for (i, name) in ["Work", "Break", "Long break", "Rounds before the long break"].iter().enumerate() {
                    let r = Rect::new(a.x, y, a.w, 54.0 * s);
                    ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, 4, 22.0 * s, 6.0 * s), ui.theme.card());
                    let mid = r.y + r.h * 0.5;
                    ui::label(ui, t(name), ui::REGULAR, 15.0, r.x + 20.0 * s, mid, c.on_surface, a);
                    let more = Rect::new(r.right() - 48.0 * s, r.y + 8.0 * s, 38.0 * s, 38.0 * s);
                    let less = Rect::new(more.x - 118.0 * s, more.y, more.w, more.h);
                    let v = if i == 3 { self.c.plan[i].to_string() } else { format!("{} min", self.c.plan[i]) };
                    ui::label_centered(ui, &v, ui::BOLD, 14.0, Rect::new(less.right(), r.y, more.x - less.right(), r.h), c.on_surface);
                    for (b, ch, by) in [(less, glyph::MINUS, -1), (more, glyph::PLUS, 1)] {
                        ui::icon_button(ui, &format!("plan{i}{by}"), b, ch, false, true);
                        self.hits.add_in(b, a, Hit::Plan(i, by));
                    }
                    y += 57.0 * s;
                }
            }
            3 => {
                let ms = self.c.watch(now);
                let on = self.c.since.is_some();
                y = dial(ui, a, y, &format!("{}.{}", digits((ms / 1000) as u32), ms / 100 % 10), t(if on { "Running" } else { "Stopwatch" }), (ms % 60_000) as f32 / 60_000.0);
                let go = (if on { "Pause" } else { "Start" }, if on { glyph::PAUSE } else { glyph::PLAY }, true, Hit::Watch);
                y = if on {
                    wide(ui, &mut self.hits, y, &[go, ("Lap", glyph::FLAG, false, Hit::Lap)])
                } else if ms > 0 {
                    wide(ui, &mut self.hits, y, &[go, ("Reset", glyph::ROTATE, false, Hit::Reset)])
                } else {
                    wide(ui, &mut self.hits, y, &[go])
                };
                let n = self.c.laps.len();
                let tell = |ms: i64| format!("{}.{:02}", digits((ms / 1000) as u32), ms / 10 % 100);
                for (k, i) in (0..n).rev().enumerate() {
                    let before = if i > 0 { self.c.laps[i - 1] } else { 0 };
                    let r = Rect::new(a.x, y, a.w, 46.0 * s);
                    ui::pane(ui.scene, ui.theme, r, ui::row_corners(k, n, 22.0 * s, 6.0 * s), ui.theme.card());
                    let mid = r.y + r.h * 0.5;
                    ui::label(ui, &format!("{}", i + 1), ui::REGULAR, 14.0, r.x + 20.0 * s, mid, c.on_surface_variant, a);
                    ui::label(ui, &tell(self.c.laps[i] - before), ui::BOLD, 15.0, r.x + 64.0 * s, mid, c.on_surface, a);
                    let all = tell(self.c.laps[i]);
                    let w = kit::text_width(ui, &all, ui::REGULAR, 14.0);
                    ui::label(ui, &all, ui::REGULAR, 14.0, r.right() - w - 20.0 * s, mid, c.on_surface_variant, a);
                    y += 49.0 * s;
                }
            }
            _ => {
                self.fields[1].paint(ui, "city", Rect::new(a.x, y, a.w, 44.0 * s));
                y += 54.0 * s;
                let found = self.found();
                if !found.is_empty() {
                    y = kit::chips(ui, &mut self.hits, "zone", a, y, "", &found.iter().map(|z| city(z)).collect::<Vec<_>>().iter().map(String::as_str).collect::<Vec<_>>(), None, |i| Hit::Zone(found[i].clone()));
                }
                let n = self.c.zones.len();
                let here = leafy_shell::datetime::DateTime::now().utc_offset / 60;
                for (i, z) in self.c.zones.iter().enumerate() {
                    let off = self.offsets.get(i).copied().flatten();
                    let time = off.map_or("–:–".into(), |o| {
                        let m = (now / 60_000 + o as i64).rem_euclid(1440);
                        format!("{:02}:{:02}", m / 60, m % 60)
                    });
                    let than = off.map_or(String::new(), |o| {
                        let d = o - here;
                        let m = if d % 60 == 0 { String::new() } else { format!(":{:02}", d.abs() % 60) };
                        if d == 0 { t("Same time as here").into() } else { format!("{}{}{m} h", if d > 0 { "+" } else { "−" }, d.abs() / 60) }
                    });
                    row(ui, &mut self.hits, y, 66.0 * s, (i, n), &time, &format!("{}  ·  {than}", city(z)), true, &[(glyph::TRASH, false, Hit::DropZone(i))]);
                    y += 69.0 * s;
                }
            }
        }
        let height = y + self.scroll.at - a.y;
        ui::clip_page(ui, start, a);
        self.scroll.fit(a, height);
        self.scroll.bar(ui);
        if self.tab == 0 && self.setting.is_none() {
            let r = Rect::new(area.right() - 80.0 * s, area.bottom() - 80.0 * s, 64.0 * s, 64.0 * s);
            let k = ui.press_scale("new", r);
            let d = ui::scaled(r, k);
            ui::pane(ui.scene, ui.theme, d, Corners::uniform(22.0 * s), c.primary);
            ui::icon(ui, d, glyph::PLUS, 26.0, c.on_primary);
            self.hits.add(r, Hit::Open(None));
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        match ev {
            Ev::Scroll { x, y, dy, .. } => {
                if let Some(d) = self.drums().iter_mut().find(|d| d.contains(*x, *y)) {
                    d.turn(if *dy > 0.0 { 1.0 } else { -1.0 });
                    return cx.redraw();
                }
            }
            // A mouse holds it like a finger.
            Ev::Down { x, y, button } if *button == BTN_LEFT && self.canvas(*x, *y) => return self.finger(cx, &Finger { id: -1, tip: Tip::Down, x: *x, y: *y }),
            Ev::Move(x, y) if self.drums().iter().any(Drum::held) => return self.finger(cx, &Finger { id: -1, tip: Tip::Move, x: *x, y: *y }),
            Ev::Up { x, y, .. } if self.drums().iter().any(Drum::held) => return self.finger(cx, &Finger { id: -1, tip: Tip::Up, x: *x, y: *y }),
            _ => {}
        }
        if self.scroll.event(cx, ev) {
            return;
        }
        let shown = self.shown();
        match ev {
            Ev::Down { x, y, button } if *button == BTN_LEFT => {
                for (i, f) in self.fields.iter_mut().enumerate() {
                    if shown.contains(&i) {
                        f.press(cx, *x, *y);
                    } else {
                        f.focused = false;
                    }
                }
                self.setting.iter_mut().for_each(|e| drop(e.name.press(cx, *x, *y)));
            }
            Ev::Up { x, y, .. } if !self.scroll.dragged() => {
                if let Some(h) = self.hits.at(*x, *y) {
                    self.act(h);
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE && self.setting.is_some() => self.act(Hit::Shut),
            Ev::Key(k) if k.sym == sym::TAB && !shown.is_empty() => {
                let at = shown.iter().position(|i| self.fields[*i].focused).map_or(0, |p| (p + 1) % shown.len());
                self.fields.iter_mut().for_each(|f| f.focused = false);
                self.fields[shown[at]].focused = true;
            }
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) => match self.tab {
                0 => self.act(if self.setting.is_some() { Hit::Keep } else { Hit::Open(None) }),
                1 => self.act(Hit::StartTimer),
                2 => self.act(Hit::Pomo),
                3 => self.act(Hit::Watch),
                _ => {
                    if let Some(z) = self.found().into_iter().next() {
                        self.act(Hit::Zone(z));
                    }
                }
            },
            Ev::Key(k) => {
                if self.setting.as_mut().is_some_and(|e| e.name.key(cx, k)) {
                    return;
                }
                if let Some(i) = self.fields.iter().position(|f| f.focused) {
                    self.fields[i].key(cx, k);
                }
            }
            _ => {}
        }
        cx.redraw();
    }

    fn canvas(&self, x: f32, y: f32) -> bool {
        match self.tab {
            0 if self.setting.is_some() => &self.time[..],
            1 => &self.long[..],
            _ => &[],
        }
        .iter()
        .any(|d| d.contains(x, y))
    }

    fn finger(&mut self, cx: &mut Cx, f: &Finger) {
        if f.tip == Tip::Down {
            self.fields.iter_mut().for_each(|l| l.focused = false);
            self.setting.iter_mut().for_each(|e| e.name.focused = false);
        }
        self.drums().iter_mut().for_each(|d| d.finger(f.id, f.tip, f.x, f.y));
        cx.redraw();
    }

    fn animating(&self) -> bool {
        self.time.iter().chain(&self.long).any(Drum::moving)
    }

    fn tick(&mut self, dt: f32) {
        self.time.iter_mut().chain(&mut self.long).for_each(|d| d.tick(dt));
    }

    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(match self.tab {
            3 if self.c.since.is_some() => 100,
            1 | 2 => 250,
            _ => 1000,
        }))
    }

    fn poll(&mut self) -> bool {
        let at = stamp();
        let fresh = at != self.seen;
        if fresh {
            (self.c, self.seen) = (Clock::load(), at);
            self.look_up();
        }
        // Daylight saving time comes and goes.
        if self.tab == 4 && self.asked.is_some_and(|a| a.elapsed() > Duration::from_secs(600)) {
            self.look_up();
        }
        let runs = match self.tab {
            1 => self.c.timers.iter().any(|x| !x.run.paused()),
            2 => self.c.pomo.is_some_and(|p| !p.1.paused()),
            3 => self.c.since.is_some(),
            4 => clock::now_ms() / 1000 % 60 < 2,
            _ => false,
        };
        fresh || runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_until_it_rings() {
        // Monday, 22:00.
        assert_eq!(ahead(0, 7 * 60, 1, 22 * 60), 9 * 60);
        assert_eq!(ahead(0, 23 * 60, 1, 22 * 60), 60);
        assert_eq!(ahead(FREE, 7 * 60, 1, 22 * 60), 4 * 1440 + 9 * 60);
        // This minute again: in a week.
        assert_eq!(ahead(1 << 1, 22 * 60, 1, 22 * 60), 7 * 1440);
    }
}
