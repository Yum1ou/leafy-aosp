//! Pieces of the phone's own apps (calls, messages, calendar…), in LeafyUI's
//! look: a page's head, rows, round pictures, the big button, questions.

#![allow(dead_code)]

use crate::app::{sym, Cx, Ev, Ui, BTN_LEFT};
use crate::kit::Hits;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::sync::Arc;

/// These apps speak English and Polish; the pair stands where it is used.
pub fn l(en: &'static str, pl: &'static str) -> &'static str {
    if leafy_core::i18n::is_polish() { pl } else { en }
}

pub fn plural(n: usize, one: &str, few: &str, many: &str) -> String {
    let few_like = (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100));
    format!("{n} {}", if n == 1 { one } else if few_like { few } else { many })
}

/// The page's margins at the sides.
pub const PAD: f32 = 16.0;

/// Takes the head off `area`: Back (when `back`), the title, tools at the right.
pub fn head<T: Clone>(ui: &mut Ui, hits: &mut Hits<T>, area: &mut Rect, title: &str, back: Option<T>, tools: &[(char, T)]) {
    let s = ui.scale;
    let c = ui.theme.roles.clone();
    let h = if back.is_some() { 60.0 } else { 72.0 } * s;
    let mid = area.y + h * 0.5;
    let mut x = area.x + (PAD + 6.0) * s;
    if let Some(b) = back.clone() {
        let r = Rect::new(area.x + 10.0 * s, mid - 21.0 * s, 42.0 * s, 42.0 * s);
        ui::icon_button(ui, "head:back", r, crate::g::ARROW_BACK, false, true);
        hits.add(r, b);
        x = r.right() + 12.0 * s;
    }
    let mut right = area.right() - 12.0 * s;
    for (i, (ch, what)) in tools.iter().enumerate().rev() {
        let r = Rect::new(right - 42.0 * s, mid - 21.0 * s, 42.0 * s, 42.0 * s);
        ui::icon_button(ui, &format!("head:{i}"), r, *ch, false, true);
        hits.add(r, what.clone());
        right = r.x - 6.0 * s;
    }
    let px = if back.is_some() { 20.0 } else { 28.0 };
    let title = ui::fit(ui, title, BOLD, px, right - x - 8.0 * s);
    ui::label(ui, &title, BOLD, px, x, mid, c.on_surface, *area);
    area.y += h;
    area.h -= h;
}

/// Where the big button stands; draw it last.
pub fn fab(ui: &mut Ui, area: Rect, ch: char, text: &str) -> Rect {
    let s = ui.scale;
    let c = ui.theme.roles.clone();
    let w = if text.is_empty() { 60.0 * s } else { ui.text.measure(text, BOLD, 15.0 * s) + 66.0 * s };
    let r = Rect::new(area.right() - w - PAD * s, area.bottom() - 76.0 * s, w, 60.0 * s);
    let k = ui.press_scale("fab", r);
    let d = ui::scaled(r, k);
    ui.scene.push_shadow_off(d, 3.0 * s, 20.0 * s, Color::BLACK.with_alpha(0.22), 12.0 * s);
    ui::pane(ui.scene, ui.theme, d, Corners::uniform(ui.theme.r(20.0) * s), c.primary);
    ui::icon(ui, Rect::new(d.x + 18.0 * s, d.y, 24.0 * s, d.h), ch, 24.0, c.on_primary);
    if !text.is_empty() {
        ui::label(ui, text, BOLD, 15.0, d.x + 50.0 * s, d.y + d.h * 0.5, c.on_primary, d);
    }
    r
}

/// A person: the photo or the first letter on a colour of its own.
pub fn face(ui: &mut Ui, r: Rect, name: &str, photo: Option<Arc<Image>>) {
    if let Some(p) = photo {
        match crate::faces::photo(&p) {
            Some(cut) => drop(ui.scene.push_image(r, 0.0, cut)),
            None => drop(ui.scene.push_image(r, r.w * 0.5, p)),
        }
        return;
    }
    let (ground, tint, first) = face_look(ui, name);
    crate::faces::plate(ui, r, ground);
    face_sign(ui, r, first, tint);
}

/// Ground, ink and first letter of somebody without a photo.
pub fn face_look(ui: &Ui, name: &str) -> (Color, Color, Option<char>) {
    let first = name.trim().chars().next().filter(|c| c.is_alphabetic());
    let hash = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let tint = ui::tint(ui.theme, (hash % 7) as usize);
    (ui.theme.roles.container_highest.mix(tint, 0.35), tint, first)
}

pub fn face_sign(ui: &mut Ui, r: Rect, first: Option<char>, ink: Color) {
    match first {
        Some(c) => ui::label_centered(ui, &c.to_uppercase().to_string(), BOLD, r.h / ui.scale * 0.42, r, ink),
        None => ui::icon(ui, r, crate::g::PERSON, r.h / ui.scale * 0.5, ink),
    }
}

/// A row of a grouped list with its motion; returns its text colour.
pub fn plate(ui: &mut Ui, id: &str, r: Rect, corners: Corners, on: bool) -> Color {
    let c = ui.theme.roles.clone();
    let hov = ui.hover_mix(id, r);
    let held = ui.pressed && ui.hovered(r);
    let m = ui.fx.mix(&format!("{id}:h"), held as u8 as f32);
    let round = |v: f32| v + (r.h * 0.34 - v) * m.max(0.0);
    let corners = Corners { tl: round(corners.tl), tr: round(corners.tr), br: round(corners.br), bl: round(corners.bl) };
    let bg = if on { c.primary_container } else { ui.theme.card().mix(c.container_highest, hov * 0.8) };
    ui::pane(ui.scene, ui.theme, r, corners, bg);
    if on { c.on_primary_container } else { c.on_surface }
}

/// Title and a line under it, in the row `r` from `x` to `right`.
pub fn two(ui: &mut Ui, r: Rect, x: f32, right: f32, title: &str, under: &str, ink: Color, bold: bool, clip: Rect) {
    let s = ui.scale;
    let c = ui.theme.roles.on_surface_variant;
    let font = if bold { BOLD } else { REGULAR };
    let mid = r.y + r.h * 0.5;
    let title = ui::fit(ui, title, font, 16.0, right - x);
    if under.is_empty() {
        ui::label(ui, &title, font, 16.0, x, mid, ink, clip);
        return;
    }
    ui::label(ui, &title, font, 16.0, x, mid - 10.5 * s, ink, clip);
    let under = ui::fit(ui, under, font, 13.5, right - x);
    ui::label(ui, &under, font, 13.5, x, mid + 11.0 * s, if bold { ink } else { c }, clip);
}

/// Nothing here yet: a sign and why, maybe a button.
pub fn empty(ui: &mut Ui, area: Rect, ch: char, text: &str, button: &str) -> Rect {
    let s = ui.scale;
    let c = ui.theme.roles.clone();
    let y = area.y + area.h * 0.4;
    let d = Rect::new(area.x + area.w * 0.5 - 44.0 * s, y - 100.0 * s, 88.0 * s, 88.0 * s);
    ui.scene.push_solid(d, d.w * 0.32, c.primary_container);
    ui::icon(ui, d, ch, 40.0, c.on_primary_container);
    let lines = leafy_shell::notify::wrap_lines(ui.text, text, REGULAR, 15.0 * s, area.w - 80.0 * s, 4);
    let mut ty = y + 8.0 * s;
    for line in lines {
        ui::label_centered(ui, &line, REGULAR, 15.0, Rect::new(area.x, ty, area.w, 22.0 * s), c.on_surface_variant);
        ty += 22.0 * s;
    }
    if button.is_empty() {
        return Rect::default();
    }
    let w = ui.text.measure(button, BOLD, 14.0 * s) + 48.0 * s;
    let r = Rect::new(area.x + (area.w - w) * 0.5, ty + 16.0 * s, w, 46.0 * s);
    ui::pill_button(ui, "empty:do", r, None, button, true);
    r
}

/// The window's own ground, with a place left for a view of Android's (a page,
/// a film). For the apps `host` does not fill.
pub fn ground(ui: &mut Ui, view: Option<Rect>) {
    let (w, h) = ui.scene.size;
    let fill = ui.theme.roles.container.with_alpha(ui.theme.glass_coverage());
    match view {
        None => ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, fill),
        Some(v) => {
            for r in [Rect::new(0.0, 0.0, w, v.y), Rect::new(0.0, v.bottom(), w, h - v.bottom()), Rect::new(0.0, v.y, v.x, v.h), Rect::new(v.right(), v.y, w - v.right(), v.h)] {
                if r.w > 0.0 && r.h > 0.0 {
                    ui.scene.push_solid(r, 0.0, fill);
                }
            }
        }
    }
}

/// A word or two at the bottom, gone by itself; keep drawing while it is there.
pub fn note(ui: &mut Ui, area: Rect, what: &mut Option<(String, std::time::Instant)>) {
    let Some((text, since)) = what else { return };
    let age = since.elapsed().as_secs_f32();
    if age > 2.2 {
        *what = None;
        return;
    }
    let s = ui.scale;
    let k = (age / 0.15).min(1.0).min((2.2 - age) / 0.25);
    let c = ui.theme.roles.clone();
    let text = ui::fit(ui, text, BOLD, 14.0, area.w - 90.0 * s);
    let w = ui.text.measure(&text, BOLD, 14.0 * s) + 40.0 * s;
    let r = Rect::new(area.x + (area.w - w) * 0.5, area.bottom() - (96.0 + 34.0 * k) * s, w, 44.0 * s);
    ui.scene.push_solid(r, r.h * 0.5, c.on_surface.with_alpha(0.92 * k));
    ui::label_centered(ui, &text, BOLD, 14.0, r, c.surface.with_alpha(k));
}

/// A question over the page, or a list to choose from.
pub struct Ask<T> {
    title: String,
    text: String,
    rows: Vec<(char, String, T)>,
    since: std::time::Instant,
    hits: Hits<Option<T>>,
    scroll: crate::kit::Scroll,
}

pub enum Answer<T> {
    Wait,
    Close,
    This(T),
}

impl<T: Clone> Ask<T> {
    pub fn new(title: impl Into<String>, text: impl Into<String>, rows: Vec<(char, String, T)>) -> Ask<T> {
        Ask { title: title.into(), text: text.into(), rows, since: std::time::Instant::now(), hits: Hits::new(), scroll: Default::default() }
    }
    pub fn push(&mut self, ch: char, text: &str, what: T) {
        self.rows.push((ch, text.into(), what));
    }
    pub fn moving(&self) -> bool {
        self.since.elapsed().as_millis() < 260
    }
    /// Up from the bottom, as a sheet.
    pub fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let k = 1.0 - (1.0 - (self.since.elapsed().as_secs_f32() / 0.24).min(1.0)).powi(3);
        let (w, h) = ui.scene.size;
        self.hits.clear();
        self.hits.add(Rect::new(0.0, 0.0, w, h), None);
        ui.scene.push_frost(k);
        ui.scene.push_solid(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.with_alpha(0.28 * k));
        let wide = (area.w - 20.0 * s).min(460.0 * s);
        let lines = if self.text.is_empty() { Vec::new() } else { leafy_shell::notify::wrap_lines(ui.text, &self.text, REGULAR, 14.5 * s, wide - 48.0 * s, 8) };
        let row = 54.0 * s;
        let top = if self.title.is_empty() { 12.0 * s } else { 58.0 * s } + lines.len() as f32 * 21.0 * s + if lines.is_empty() { 0.0 } else { 10.0 * s };
        let list = self.rows.len() as f32 * (row + 3.0 * s) + 12.0 * s;
        // More than fits: the rows scroll under the title.
        let high = (top + list).min(area.h - 30.0 * s);
        let card = Rect::new(area.x + (area.w - wide) * 0.5, area.bottom() - (high + 10.0 * s) * k, wide, high);
        ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(28.0) * s), c.container.with_alpha(0.98));
        self.hits.add(card, None);
        let title = ui::fit(ui, &self.title, BOLD, 19.0, wide - 48.0 * s);
        ui::label(ui, &title, BOLD, 19.0, card.x + 24.0 * s, card.y + 33.0 * s, c.on_surface, card);
        for (i, line) in lines.iter().enumerate() {
            ui::label(ui, line, REGULAR, 14.5, card.x + 24.0 * s, card.y + 66.0 * s + i as f32 * 21.0 * s, c.on_surface_variant, card);
        }
        let n = self.rows.len();
        let room = Rect::new(card.x, card.y + top, card.w, high - top);
        self.scroll.fit(room, list);
        let start = ui.scene.cmds.len();
        for (i, (ch, text, what)) in self.rows.iter().enumerate() {
            let r = Rect::new(card.x + 12.0 * s, card.y + top + i as f32 * (row + 3.0 * s) - self.scroll.at, wide - 24.0 * s, row);
            if r.bottom() < room.y || r.y > room.bottom() {
                continue;
            }
            let hov = ui.hover_mix(&format!("ask{i}"), r);
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, n, 20.0 * s, 5.0 * s), ui.theme.control().mix(c.container_highest, hov));
            ui::icon(ui, Rect::new(r.x + 14.0 * s, r.y, 26.0 * s, r.h), *ch, 21.0, c.primary);
            let text = ui::fit(ui, text, REGULAR, 16.0, r.w - 70.0 * s);
            ui::label(ui, &text, REGULAR, 16.0, r.x + 54.0 * s, r.y + r.h * 0.5, c.on_surface, r);
            self.hits.add_in(r, room, Some(what.clone()));
        }
        if top + list > high {
            ui::clip_page(ui, start, room);
        }
    }
    pub fn event(&mut self, cx: &mut Cx, ev: &Ev) -> Answer<T> {
        cx.redraw();
        if self.scroll.event(cx, ev) || (matches!(ev, Ev::Up { .. }) && self.scroll.dragged()) {
            return Answer::Wait;
        }
        match ev {
            Ev::Up { x, y, button: BTN_LEFT } if self.since.elapsed().as_millis() > 150 => match self.hits.at(*x, *y) {
                Some(Some(t)) => Answer::This(t),
                // The dark around it; the card itself is the second one.
                _ if self.outside(*x, *y) => Answer::Close,
                _ => Answer::Wait,
            },
            Ev::Key(k) if k.sym == sym::ESCAPE => Answer::Close,
            _ => Answer::Wait,
        }
    }
    fn outside(&self, x: f32, y: f32) -> bool {
        self.hits.nth(1).is_none_or(|r| !r.contains(x, y))
    }
}

/// "3 min", "wczoraj", "12 gru": a date for a list, from milliseconds.
pub fn when(ms: i64) -> String {
    ui::short_date(std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms.max(0) as u64))
}

pub fn hm(ms: i64) -> String {
    let d = leafy_shell::datetime::DateTime::from_unix(ms / 1000);
    format!("{:02}:{:02}", d.hour, d.minute)
}

/// Days since 1970 of a moment, by the local clock.
pub fn day_of(ms: i64) -> i64 {
    let d = leafy_shell::datetime::DateTime::from_unix(ms.div_euclid(1000));
    leafy_shell::datetime::days_from_civil(d.year, d.month, d.day)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// "Dziś", "Wczoraj", "wtorek, 12 grudnia".
pub fn day_name(ms: i64) -> String {
    let d = leafy_shell::datetime::DateTime::from_unix(ms.div_euclid(1000));
    match day_of(now_ms()) - day_of(ms) {
        0 => l("Today", "Dziś").into(),
        1 => l("Yesterday", "Wczoraj").into(),
        -1 => l("Tomorrow", "Jutro").into(),
        n if (0..7).contains(&n) => capital(d.weekday_name(false)),
        _ => {
            let year = if d.year == leafy_shell::datetime::DateTime::now().year { String::new() } else { format!(" {}", d.year) };
            format!("{} {}{year}", d.day, d.month_name(false))
        }
    }
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Without the marks and in small letters, for searching.
pub fn plain(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ą' | 'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'ć' | 'č' | 'ç' => 'c',
            'ď' => 'd',
            'ę' | 'é' | 'è' | 'ë' | 'ê' | 'ě' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ł' => 'l',
            'ń' | 'ñ' | 'ň' => 'n',
            'ó' | 'ö' | 'ò' | 'ô' | 'õ' | 'ő' => 'o',
            'ř' => 'r',
            'ś' | 'š' => 's',
            'ť' => 't',
            'ú' | 'ü' | 'ù' | 'û' | 'ů' | 'ű' => 'u',
            'ý' => 'y',
            'ż' | 'ź' | 'ž' => 'z',
            c => c,
        })
        .collect()
}

/// A page coming in: call `moved` when it changes, wrap its painting.
pub struct Slide {
    since: std::time::Instant,
    from: f32,
}

impl Default for Slide {
    fn default() -> Self {
        Slide { since: std::time::Instant::now() - std::time::Duration::from_secs(1), from: 0.0 }
    }
}

impl Slide {
    /// `deeper`: from the right; going back: from the left.
    pub fn moved(&mut self, deeper: bool) {
        *self = Slide { since: std::time::Instant::now(), from: if deeper { 1.0 } else { -1.0 } };
    }
    pub fn moving(&self) -> bool {
        self.since.elapsed().as_millis() < 280
    }
    pub fn apply(&self, ui: &mut Ui, start: usize) {
        let k = (self.since.elapsed().as_secs_f32() / 0.26).min(1.0);
        if k < 1.0 {
            let k = 1.0 - (1.0 - k).powi(3);
            ui.scene.transform_from(start, (0.0, 0.0), 1.0, self.from * (1.0 - k) * 56.0 * ui.scale, 0.0);
            ui.scene.fade_from(start, k);
        }
    }
}

/// 1.4 MB.
pub fn size(n: i64) -> String {
    let n = n.max(0) as f64;
    match n {
        n if n >= 1e9 => format!("{:.1} GB", n / 1e9),
        n if n >= 1e6 => format!("{:.1} MB", n / 1e6),
        n => format!("{:.0} kB", (n / 1e3).ceil()),
    }
}

/// Work done on another thread, its answer picked up in `poll`.
pub struct Later<T>(Option<std::sync::mpsc::Receiver<T>>);

impl<T> Default for Later<T> {
    fn default() -> Self {
        Later(None)
    }
}

impl<T: Send + 'static> Later<T> {
    pub fn start(&mut self, f: impl FnOnce() -> T + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        let own = crate::sys::mine();
        std::thread::spawn(move || {
            crate::sys::own(own);
            let _ = tx.send(f());
        });
        self.0 = Some(rx);
    }
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub fn take(&mut self) -> Option<T> {
        match self.0.as_ref()?.try_recv() {
            Ok(v) => {
                self.0 = None;
                Some(v)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => {
                self.0 = None;
                None
            }
        }
    }
}
