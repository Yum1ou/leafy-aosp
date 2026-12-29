//! Home screens of another kind than the grid: a list with an alphabet at the
//! edge, tiles that scroll, bubbles in swaying rows. The icons, the drawer
//! and the icons' menu are the same ones.

use leafy_shell::homewidgets::{self, Ctx, Kind};
use crate::app::Ui;
use leafy_core::i18n::t;
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_shell::apps::AppIndex;
use leafy_shell::fonts::{BOLD, MEDIUM};
use leafy_shell::iconcache::IconCache;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Style {
    /// Pages, and the drawer from below.
    #[default]
    Grid,
    /// Pages, and the drawer after the last one.
    Pages,
    List,
    Tiles,
    Bubbles,
}

impl Style {
    pub fn parse(s: &str) -> Style {
        match s {
            "pages" => Style::Pages,
            "list" => Style::List,
            "tiles" => Style::Tiles,
            "bubbles" => Style::Bubbles,
            _ => Style::Grid,
        }
    }
    /// Is it painted here?
    pub fn own(self) -> bool {
        matches!(self, Style::List | Style::Tiles | Style::Bubbles)
    }
    /// The drawer stands at the right and not below.
    pub fn beside(self) -> bool {
        self != Style::Grid
    }
}

/// What lies under a finger.
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    App(String),
    /// Of a tile that is being changed.
    Size(usize),
    Remove(usize),
    Letters,
}

const HOLD: Duration = Duration::from_millis(420);
/// Side of a tile in cells: small, medium, wide.
const SIZES: [(usize, usize); 3] = [(1, 1), (2, 2), (4, 2)];

/// How high the clock is, in dp.
const CLOCK: f32 = 156.0;

#[derive(Default)]
pub struct Board {
    pub style: Style,
    pub scroll: f32,
    speed: f32,
    /// Where bubbles settle.
    to: Option<f32>,
    most: f32,
    page: f32,
    /// The finger on the alphabet, and how far it has bulged.
    pub finger: Option<f32>,
    bulge: f32,
    letters: Vec<(char, f32)>,
    strip: Rect,
    /// `(app, size)`.
    pub tiles: Vec<(String, usize)>,
    pub edit: Option<usize>,
    hits: Vec<(Rect, Hit)>,
    pub press: Option<(Option<Hit>, Instant)>,
}

/// The letter an app stands under.
fn letter(name: &str) -> char {
    name.chars().next().filter(|c| c.is_alphabetic()).and_then(|c| c.to_uppercase().next()).unwrap_or('#')
}

/// Tiles from the top left, each in the first place where it fits.
fn pack(sizes: impl Iterator<Item = usize>) -> (Vec<(usize, usize)>, usize) {
    let mut rows: Vec<[bool; 4]> = Vec::new();
    let mut out = Vec::new();
    for s in sizes {
        let (w, h) = SIZES[s.min(2)];
        let mut at = 0;
        let (x, y) = loop {
            let (x, y) = (at % 4, at / 4);
            while rows.len() < y + h {
                rows.push([false; 4]);
            }
            if x + w <= 4 && (y..y + h).all(|r| rows[r][x..x + w].iter().all(|b| !b)) {
                break (x, y);
            }
            at += 1;
        };
        for r in &mut rows[y..y + h] {
            r[x..x + w].fill(true);
        }
        out.push((x, y));
    }
    let used = rows.iter().rposition(|r| r.contains(&true)).map_or(0, |r| r + 1);
    (out, used)
}

fn say(ui: &mut Ui, text: &str, font: u8, px: f32, x: f32, y: f32, c: Color) -> f32 {
    ui.quads.clear();
    // Soft and dark behind it, or white is lost on a bright wallpaper.
    ui.text.layout_blurred(text, font, px, x, y + ui.scale, Color::BLACK.with_alpha(0.75 * c.a as f32 / 255.0), (4.0 * ui.scale) as u8, ui.quads);
    ui.scene.push_text(ui.quads, None);
    ui.quads.clear();
    let end = ui.text.layout(text, font, px, x, y, c, ui.quads);
    ui.scene.push_text(ui.quads, None);
    end
}

fn icon(ui: &mut Ui, icons: &mut IconCache, name: &str, r: Rect) {
    if let Some((_, id)) = name.split_once(';') {
        // With an icon pack: `all:pack/id`.
        let id = id.strip_prefix("all:").and_then(|i| i.split_once('/')).map_or(id, |i| i.1);
        leafy_shell::shell::ICONS.with(|i| i.borrow_mut().push((id.into(), r)));
    }
    match icons.get(name) {
        Some(img) => drop(ui.scene.push_image(r, 0.0, img)),
        None => ui.scene.push_solid(r, r.w * 0.5, Color::WHITE.with_alpha(0.12)),
    }
}

impl Board {
    pub fn moving(&self) -> bool {
        self.speed.abs() > 1.0 || self.to.is_some() || self.scroll < -0.5 || self.scroll > self.most + 0.5 || (self.bulge > 0.001 && self.finger.is_none()) || (self.finger.is_some() && self.bulge < 0.999) || self.press.is_some()
    }

    /// How deep in the list it is: the wallpaper blurs with it.
    pub fn depth(&self) -> f32 {
        if self.style == Style::List { (self.scroll / (self.page * 0.4).max(1.0)).clamp(0.0, 1.0).max(self.bulge) } else { 0.0 }
    }

    pub fn home(&mut self) {
        (self.edit, self.finger, self.press, self.speed) = (None, None, None, 0.0);
        self.to = Some(0.0).filter(|_| self.scroll != 0.0);
    }

    pub fn reset(&mut self) {
        self.home();
        (self.scroll, self.to, self.bulge) = (0.0, None, 0.0);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        (self.speed, self.to) = (0.0, None);
        let hit = self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|h| h.1.clone());
        if hit == Some(Hit::Letters) {
            self.press = None;
            return self.slide(y);
        }
        self.press = Some((hit, Instant::now()));
    }

    /// The finger on the alphabet: to what begins with its letter.
    pub fn slide(&mut self, y: f32) {
        self.finger = Some(y);
        let n = self.letters.len();
        if n > 0 {
            let k = (((y - self.strip.y) / self.strip.h.max(1.0) * n as f32).max(0.0) as usize).min(n - 1);
            self.scroll = self.letters[k].1.clamp(0.0, self.most);
        }
    }

    pub fn drag(&mut self, dy: f32) {
        self.press = None;
        let out = self.scroll < 0.0 || self.scroll > self.most;
        self.scroll -= if out { dy * 0.4 } else { dy };
    }

    /// Let go with this speed.
    pub fn fling(&mut self, v: f32) {
        self.speed = -v;
        if self.style == Style::Bubbles && self.page > 0.0 {
            let p = self.scroll / self.page;
            let k = if v.abs() > 500.0 { if v < 0.0 { p.ceil() } else { p.floor() } } else { p.round() };
            self.to = Some((k * self.page).clamp(0.0, self.most));
            self.speed = 0.0;
        }
    }

    /// Held long enough: what for.
    pub fn held(&mut self) -> Option<Option<Hit>> {
        let (_, at) = self.press.as_ref()?;
        if at.elapsed() < HOLD {
            return None;
        }
        self.press.take().map(|p| p.0)
    }

    pub fn tick(&mut self, dt: f32, anim: bool) {
        let ease = |rate: f32| if anim { 1.0 - (-rate * dt).exp() } else { 1.0 };
        if self.finger.is_none() {
            if let Some(to) = self.to {
                self.scroll += (to - self.scroll) * ease(13.0);
                if (to - self.scroll).abs() < 0.5 {
                    (self.scroll, self.to) = (to, None);
                }
            } else if self.speed.abs() > 1.0 {
                self.scroll += self.speed * dt;
                self.speed *= (-2.6 * dt).exp();
                if self.speed.abs() < 12.0 || self.scroll < -90.0 || self.scroll > self.most + 90.0 {
                    self.speed = 0.0;
                }
            } else {
                let to = self.scroll.clamp(0.0, self.most.max(0.0));
                self.scroll += (to - self.scroll) * ease(14.0);
                if (to - self.scroll).abs() < 0.5 {
                    self.scroll = to;
                }
            }
        }
        let to = if self.finger.is_some() { 1.0 } else { 0.0 };
        self.bulge += (to - self.bulge) * ease(16.0);
        if (to - self.bulge).abs() < 0.002 {
            self.bulge = to;
        }
    }

    /// Tiles for a new screen: the dock's big, the most needed small.
    pub fn seed(&mut self, dock: &[String], apps: &AppIndex) {
        self.tiles = dock.iter().map(|d| (d.clone(), 1)).collect();
        for (_, e) in apps.shown().filter(|(_, e)| !dock.contains(&e.id)).take(8) {
            self.tiles.push((e.id.clone(), 0));
        }
    }

    pub fn paint(&mut self, ui: &mut Ui, area: Rect, apps: &AppIndex, icons: &mut IconCache, dock: &[String], size: f32, labels: bool, clock: &Ctx, weight: leafy_core::config::IconWeight) {
        self.hits.clear();
        let screen = Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1);
        match self.style {
            Style::List => self.list(ui, area, screen, apps, icons, dock, size, clock, weight),
            Style::Tiles => self.tiled(ui, area, apps, icons, size, labels, clock, weight),
            Style::Bubbles => self.bubbles(ui, area, apps, icons, size, labels),
            _ => {}
        }
        self.scroll = self.scroll.min(self.most + 200.0);
    }

    fn head(&self, ui: &mut Ui, x: f32, y: f32, clock: &Ctx, weight: leafy_core::config::IconWeight) {
        let s = ui.scale;
        // The very widget of the other home screens, with the lock screen's face.
        let r = Rect::new(x, y, ui.scene.size.0 - 2.0 * x, CLOCK * s);
        homewidgets::paint(Kind::Clock, r, clock, ui.theme, ui.text, ui.quads, ui.scene, s, weight);
    }

    #[allow(clippy::too_many_arguments)]
    fn list(&mut self, ui: &mut Ui, area: Rect, screen: Rect, apps: &AppIndex, icons: &mut IconCache, dock: &[String], size: f32, clock: &Ctx, weight: leafy_core::config::IconWeight) {
        let s = ui.scale;
        let deep = self.depth();
        ui.scene.push_solid(screen, 0.0, Color::BLACK.with_alpha(0.35 * deep));
        let (x, row, d) = (area.x + 28.0 * s, 62.0 * s * size.max(0.8), 44.0 * s * size);
        let at = |y: f32, scroll: f32| area.y + y - scroll;
        let favs: Vec<_> = dock.iter().filter_map(|id| apps.entries.iter().find(|e| e.id == *id)).collect();
        // The clock and the chosen few fill the first screen.
        let h = (CLOCK + 24.0) * s + favs.len() as f32 * row;
        let top = ((area.h - h) * 0.42).max(24.0 * s);
        if at(top + CLOCK * s, self.scroll) > 0.0 {
            self.head(ui, x, at(top, self.scroll), clock, weight);
        }
        let mut y = top + (CLOCK + 24.0) * s;
        let mut line = |ui: &mut Ui, hits: &mut Vec<(Rect, Hit)>, y: f32, e: &leafy_shell::apps::AppEntry, scroll: f32| {
            let r = Rect::new(area.x, at(y, scroll), area.w - 56.0 * s, row);
            if r.bottom() < 0.0 || r.y > screen.h {
                return;
            }
            icon(ui, icons, &e.icon, Rect::new(x, r.y + (row - d) * 0.5, d, d));
            let name = ui.text.fit(&e.name, MEDIUM, 20.0 * s, area.w - 160.0 * s);
            say(ui, &name, MEDIUM, 20.0 * s, x + d + 18.0 * s, r.y + row * 0.5 + 7.0 * s, Color::WHITE);
            hits.push((r, Hit::App(e.id.clone())));
        };
        for e in favs {
            line(ui, &mut self.hits, y, e, self.scroll);
            y += row;
        }
        y = y.max(area.h);
        let mut all: Vec<_> = apps.shown().map(|(_, e)| e).collect();
        all.sort_by_cached_key(|e| (letter(&e.name) == '#', e.name.to_lowercase()));
        self.letters.clear();
        for e in all {
            let c = letter(&e.name);
            if self.letters.last().is_none_or(|l| l.0 != c) {
                y += 14.0 * s;
                self.letters.push((c, y - 72.0 * s));
                let ly = at(y, self.scroll);
                if (0.0..screen.h).contains(&(ly + 20.0 * s)) {
                    say(ui, &c.to_string(), BOLD, 17.0 * s, x + 4.0 * s, ly + 26.0 * s, ui.theme.roles.primary);
                }
                y += 38.0 * s;
            }
            line(ui, &mut self.hits, y, e, self.scroll);
            y += row;
        }
        self.page = area.h;
        self.most = (y + 32.0 * s - area.h).max(0.0);
        // The alphabet, leaning out to the finger.
        let n = self.letters.len() as f32;
        let step = (area.h * 0.72 / n.max(1.0)).min(24.0 * s);
        self.strip = Rect::new(area.right() - 44.0 * s, area.y + (area.h - step * n) * 0.5, 44.0 * s, step * n);
        self.hits.push((Rect { y: self.strip.y - 12.0 * s, h: self.strip.h + 24.0 * s, ..self.strip }, Hit::Letters));
        for (i, (c, _)) in self.letters.iter().enumerate() {
            let cy = self.strip.y + (i as f32 + 0.5) * step;
            let near = self.finger.map_or(0.0, |f| (-((f - cy) / (52.0 * s)).powi(2)).exp()) * self.bulge;
            let px = (12.0 + 12.0 * near) * s;
            let c = c.to_string();
            let w = ui.text.measure(&c, MEDIUM, px);
            say(ui, &c, MEDIUM, px, area.right() - 20.0 * s - w * 0.5 - 64.0 * s * near, cy + px * 0.36, Color::WHITE.with_alpha(0.6 + 0.4 * near));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tiled(&mut self, ui: &mut Ui, area: Rect, apps: &AppIndex, icons: &mut IconCache, size: f32, labels: bool, clock: &Ctx, weight: leafy_core::config::IconWeight) {
        let s = ui.scale;
        let (pad, gap, top) = (16.0 * s, 8.0 * s, (CLOCK + 20.0) * s);
        let cell = (area.w - 2.0 * pad - 3.0 * gap) / 4.0;
        self.head(ui, area.x + pad, area.y + 12.0 * s - self.scroll, clock, weight);
        let (at, rows) = pack(self.tiles.iter().map(|t| t.1));
        let glass = ui.theme.panel_glass(ui.theme.roles.container, 0.85);
        for (i, (id, kind)) in self.tiles.iter().enumerate() {
            let Some(e) = apps.entries.iter().find(|e| e.id == *id) else { continue };
            let (w, h) = SIZES[(*kind).min(2)];
            let side = |n: usize| n as f32 * (cell + gap) - gap;
            let r = Rect::new(area.x + pad + at[i].0 as f32 * (cell + gap), area.y + top + at[i].1 as f32 * (cell + gap) - self.scroll, side(w), side(h));
            if r.bottom() < 0.0 || r.y > ui.scene.size.1 {
                continue;
            }
            let from = ui.scene.cmds.len();
            // Big ones of those that have something to say, say it.
            let live = match id.split('/').next() {
                Some("org.leafy.calendar") if *kind > 0 => Some(Kind::Date),
                Some("org.leafy.clock") if *kind > 0 => Some(Kind::Analog),
                Some("org.leafy.music") if *kind > 0 && clock.media.is_some() => Some(Kind::Media),
                _ => None,
            };
            if let Some(k) = live {
                homewidgets::paint(k, r, clock, ui.theme, ui.text, ui.quads, ui.scene, s, weight);
            } else {
            ui.scene.push_glass(r, (if *kind == 0 { 20.0 } else { 26.0 }) * s, glass);
            let d = (if *kind == 0 { cell * 0.62 } else { 58.0 * s }) * size.min(1.3);
            icon(ui, icons, &e.icon, Rect::new(r.x + (r.w - d) * 0.5, r.y + (r.h - d) * 0.5, d, d));
            if *kind > 0 && labels {
                let name = ui.text.fit(&e.name, MEDIUM, 13.0 * s, r.w - 28.0 * s);
                say(ui, &name, MEDIUM, 13.0 * s, r.x + 14.0 * s, r.bottom() - 13.0 * s, ui.theme.roles.on_surface);
            }
            }
            self.hits.push((r, Hit::App(id.clone())));
            if self.edit == Some(i) {
                ui.scene.transform_from(from, (r.x + r.w * 0.5, r.y + r.h * 0.5), 0.94, 0.0, 0.0);
                let b = 34.0 * s;
                use leafy_shell::iconfont::{self, glyph};
                for (x, y, g, hit) in [(r.right() - b * 0.7, r.y - b * 0.3, glyph::X, Hit::Remove(i)), (r.right() - b * 0.7, r.bottom() - b * 0.7, glyph::SQUARES, Hit::Size(i))] {
                    let c = Rect::new(x.min(area.right() - b - 2.0 * s), y, b, b);
                    ui.scene.push_solid(c, b * 0.5, ui.theme.roles.primary);
                    let p = b * 0.24;
                    iconfont::draw_material(ui.scene, ui.text, Rect::new(c.x + p, c.y + p, b - 2.0 * p, b - 2.0 * p), g, false, ui.theme.roles.on_primary);
                    self.hits.push((Rect::new(c.x - 6.0 * s, c.y - 6.0 * s, b + 12.0 * s, b + 12.0 * s), hit));
                }
            } else if self.edit.is_some() {
                ui.scene.fade_from(from, 0.6);
            }
        }
        // The buttons of a changed tile lie over its neighbours.
        self.hits.sort_by_key(|h| !matches!(h.1, Hit::App(_)));
        if self.tiles.is_empty() {
            say(ui, t("Apps"), MEDIUM, 16.0 * s, area.x + pad + 8.0 * s, area.y + top + 20.0 * s, Color::WHITE.with_alpha(0.8));
        }
        self.page = area.h;
        self.most = (top + rows as f32 * (cell + gap) + pad - area.h).max(0.0);
    }

    fn bubbles(&mut self, ui: &mut Ui, area: Rect, apps: &AppIndex, icons: &mut IconCache, size: f32, labels: bool) {
        let s = ui.scale;
        let all: Vec<_> = apps.shown().map(|(_, e)| e).collect();
        let col = area.w / 4.35;
        // Three and four by turns, as many rows as fit loosely.
        let rows = (((area.h - 40.0 * s) / (col * 1.3)) as usize).max(3);
        let full = rows / 2 * 7 + rows % 2 * 3;
        let pages = all.len().div_ceil(full).max(1);
        self.page = area.h;
        self.most = (pages - 1) as f32 * area.h;
        let d = (col * 0.7 * size).min(col * 0.92);
        let row = (area.h - 40.0 * s) / rows as f32;
        // Between pages the rows come one after another, like on a string.
        let p = self.scroll / area.h.max(1.0);
        let turn = p - p.round();
        for (i, e) in all.iter().enumerate() {
            let (k, page) = (i % full, i / full);
            let (r, c, n) = if k % 7 < 3 { (k / 7 * 2, k % 7, 3) } else { (k / 7 * 2 + 1, k % 7 - 3, 4) };
            let sway = turn * 26.0 * s * if (r + c) % 2 == 0 { 1.0 } else { -1.0 };
            let x = area.x + area.w * 0.5 + (c as f32 - (n as f32 - 1.0) * 0.5) * col + sway;
            let y = area.y + 20.0 * s + (r as f32 + 0.5) * row + page as f32 * area.h - self.scroll + turn.abs() * 18.0 * s * (c as f32 - 1.0);
            if y + d < 0.0 || y - d > ui.scene.size.1 {
                continue;
            }
            let b = Rect::new(x - d * 0.5, y - d * 0.5 - 10.0 * s, d, d);
            ui.scene.push_shadow_off(b, 4.0 * s, d * 0.5, Color::BLACK.with_alpha(0.3), 12.0 * s);
            icon(ui, icons, &e.icon, b);
            if labels {
                let name = ui.text.fit(&e.name, MEDIUM, 13.0 * s, col - 4.0 * s);
                let w = ui.text.measure(&name, MEDIUM, 13.0 * s);
                say(ui, &name, MEDIUM, 13.0 * s, x - w * 0.5, b.bottom() + 22.0 * s, Color::WHITE);
            }
            self.hits.push((Rect::new(b.x - 6.0 * s, b.y - 6.0 * s, d + 12.0 * s, d + 38.0 * s), Hit::App(e.id.clone())));
        }
        if pages > 1 {
            let (q, gap) = (6.0 * s, 8.0 * s);
            let y0 = area.y + (area.h - pages as f32 * (q + gap)) * 0.5;
            for i in 0..pages {
                let near = (1.0 - (i as f32 - p).abs()).clamp(0.0, 1.0);
                ui.scene.push_solid(Rect::new(area.x + 7.0 * s, y0 + i as f32 * (q + gap), q, q), q * 0.5, Color::WHITE.with_alpha(0.35 + 0.6 * near));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_gaps() {
        let (at, rows) = pack([1, 0, 0, 0, 0, 2, 0].into_iter());
        assert_eq!(at, [(0, 0), (2, 0), (3, 0), (2, 1), (3, 1), (0, 2), (0, 4)]);
        assert_eq!(rows, 5);
    }

    #[test]
    fn a_sign_goes_under_the_hash() {
        assert_eq!((letter("żaba"), letter("7zip"), letter("")), ('Ż', '#', '#'));
    }
}
