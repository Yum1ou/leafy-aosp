//! The small list over the panel: networks or Bluetooth devices to connect to.

use crate::app::Ui;
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::i18n::t;
use leafy_core::layout::Rect;
use leafy_core::spring::{tokens, Spring, SpringState};
use leafy_render::Corners;
use leafy_shell::cc::Kind;
use leafy_shell::iconfont;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
struct Row {
    /// What Java knows it by.
    n: u32,
    name: String,
    about: String,
    /// 0..=4 for a network, the battery for a device.
    level: i32,
    on: bool,
    locked: bool,
    /// Not known yet: comes after the known ones.
    new: bool,
    /// Headphones: the modes they have, those one can choose, and the one now.
    modes: Option<[u32; 3]>,
}

/// Bits of the modes, in the order they stand.
const MODES: [(u32, (&str, &str)); 4] = [(2, ("Quiet", "Cisza")), (8, ("Adaptive", "Adaptacyjny")), (4, ("Outside", "Otoczenie")), (1, ("Off", "Wyłączone"))];

#[derive(Default)]
pub struct Near {
    pub open: Option<Kind>,
    /// The last one, while it goes away.
    pub kind: Option<Kind>,
    spring: Option<SpringState>,
    rows: Vec<Row>,
    at: Option<Instant>,
    /// Touched a moment ago: it connects.
    busy: Option<(String, Instant)>,
    pub scroll: f32,
    max: f32,
    card: Rect,
    list: Rect,
    places: Vec<Rect>,
    /// The modes of headphones: where, whose and which.
    chips: Vec<(Rect, u32, u32)>,
    switch: Rect,
    more: Rect,
}

fn parse(text: &str) -> Vec<Row> {
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            let &[n, name, about, level, flags] = p.as_slice() else { return None };
            Some(Row { n: n.parse().ok()?, name: name.into(), about: about.into(), level: level.parse().unwrap_or(-1), on: flags.contains('c'), locked: flags.contains('l'), new: flags.contains('n'), modes: flags.split_once('m').and_then(|(_, m)| m.split('.').map(|v| v.parse().ok()).collect::<Option<Vec<u32>>>()).and_then(|v| v.try_into().ok()) })
        })
        .collect()
}

impl Near {
    pub fn begin(&mut self, k: Kind) {
        (self.open, self.kind, self.scroll, self.busy) = (Some(k), Some(k), 0.0, None);
        self.rows.clear();
        sys::call_text("act", &format!("scan {}", k.id()));
        self.look();
    }

    pub fn end(&mut self) {
        if self.open.take().is_some() {
            sys::call_text("act", "scan off");
        }
    }

    pub fn gone(&mut self) {
        self.end();
        self.spring = None;
    }

    fn look(&mut self) {
        let Some(k) = self.open else { return };
        self.at = Some(Instant::now());
        self.rows = parse(&sys::ask("near", k.id()).unwrap_or_default());
        if self.busy.as_ref().is_some_and(|b| b.1.elapsed() > Duration::from_secs(12) || self.rows.iter().any(|r| r.name == b.0 && r.on)) {
            self.busy = None;
        }
    }

    pub fn moving(&self) -> bool {
        self.spring.is_some_and(|s| s.is_moving())
    }

    /// Asked again every second and a half; `true`: there is something new.
    pub fn poll(&mut self) -> bool {
        if self.open.is_none() || self.at.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return false;
        }
        let was = self.rows.clone();
        self.look();
        was != self.rows
    }

    pub fn tick(&mut self, dt: f32, animate: bool) {
        let to = self.open.is_some() as u8 as f32;
        let s = self.spring.get_or_insert(SpringState::at(0.0));
        s.set_target(to);
        if animate {
            s.update(Spring::token(tokens::SPATIAL_DEFAULT), dt);
        } else {
            s.reset_to(to);
        }
    }

    pub fn drag(&mut self, from: f32, dy: f32) {
        self.scroll = (from - dy).clamp(0.0, self.max);
    }

    /// `true`: the switch of the tile.
    pub fn tap(&mut self, x: f32, y: f32) -> bool {
        let Some(k) = self.open else { return false };
        if !self.card.contains(x, y) {
            self.end();
        } else if self.switch.contains(x, y) {
            self.at = Some(Instant::now() - Duration::from_millis(700));
            return true;
        } else if self.more.contains(x, y) {
            sys::call_text("act", &format!("more {}", k.id()));
        } else if self.list.contains(x, y) {
            if let Some((_, n, m)) = self.chips.iter().find(|c| c.0.contains(x, y)) {
                sys::call_text("act", &format!("buds {n} {m}"));
                self.at = Some(Instant::now() - Duration::from_millis(1100));
                return false;
            }
            if let Some(r) = self.places.iter().position(|r| r.contains(x, y)).and_then(|i| self.rows.get(i)) {
                self.busy = (!r.on && !matches!(k, Kind::Grid | Kind::Saver)).then(|| (r.name.clone(), Instant::now()));
                sys::call_text("act", &format!("join {} {}", k.id(), r.n));
                self.at = Some(Instant::now() - Duration::from_millis(1200));
            }
        }
        false
    }

    pub fn paint(&mut self, ui: &mut Ui, start: usize, screen: (f32, f32), on: bool) {
        let k = self.spring.map_or(0.0, |s| s.position);
        let Some(kind) = self.kind.filter(|_| k > 0.004) else { return };
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        ui.scene.fade_from(start, 1.0 - 0.45 * k.min(1.0));
        ui.scene.push_frost(k.min(1.0));
        let at = ui.scene.cmds.len();
        let (sw, sh) = screen;
        let w = (sw - 40.0 * s).min(420.0 * s);
        let (row, gap, head, foot) = (62.0 * s, 3.0 * s, 74.0 * s, 70.0 * s);
        let own = matches!(kind, Kind::Grid | Kind::Saver);
        let n = if on || own { self.rows.len() } else { 0 };
        let news = self.rows.iter().position(|r| r.new).filter(|_| on && kind == Kind::Bt);
        let strip = 50.0 * s;
        let extra = self.rows.iter().take(n).filter(|r| r.on && r.modes.is_some()).count() as f32 * strip;
        let all = n.max(1) as f32 * (row + gap) - gap + extra + if news.is_some() { 34.0 * s } else { 0.0 };
        let shown = all.min(sh * 0.62 - head - foot);
        self.max = (all - shown).max(0.0);
        self.scroll = self.scroll.min(self.max);
        let h = head + shown + foot;
        self.card = Rect::new((sw - w) * 0.5, (sh - h) * 0.5, w, h);
        let card = self.card;
        let pad = 14.0 * s;
        let glass = ui.theme.panel_glass(c.container, 0.9);
        ui.scene.push_glass(card, 32.0 * s, glass);
        leafy_shell::rim(ui.scene, ui.theme, card, Corners::uniform(32.0 * s), 1.0);
        ui::label(ui, t(kind.label()), BOLD, 20.0, card.x + 24.0 * s, card.y + head * 0.5, c.on_surface, card);
        self.switch = Rect::new(card.right() - 24.0 * s - 54.0 * s, card.y + (head - 32.0 * s) * 0.5, 54.0 * s, 32.0 * s);
        let turn = ui.fx.mix("near:on", on as u8 as f32);
        leafy_shell::settings::paint_switch(ui.scene, ui.theme, self.switch, turn, s);
        self.list = Rect::new(card.x + pad, card.y + head, w - 2.0 * pad, shown);
        let list = self.list;
        let from = ui.scene.cmds.len();
        self.places.clear();
        self.chips.clear();
        if n == 0 {
            let say = if !on { "Off" } else { "Looking…" };
            ui::label_centered(ui, t(say), REGULAR, 14.0, list, c.on_surface_variant);
        }
        let known = news.unwrap_or(n);
        let mut y = list.y - self.scroll;
        for i in 0..n {
            if Some(i) == news {
                ui::label(ui, t("Nearby"), BOLD, 13.0, list.x + 10.0 * s, y + 18.0 * s, c.primary, list);
                y += 34.0 * s;
            }
            let modes = self.rows[i].modes.filter(|_| self.rows[i].on);
            let whole = Rect::new(list.x, y, list.w, row + if modes.is_some() { strip } else { 0.0 });
            let r = Rect::new(list.x, y, list.w, row);
            y += whole.h + gap;
            self.places.push(whole);
            if whole.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let one = &self.rows[i];
            let busy = self.busy.as_ref().is_some_and(|b| b.0 == one.name);
            let (j, m) = if i < known { (i, known) } else { (i - known, n - known) };
            let turns = kind == Kind::Saver;
            let lit = one.on && on && !turns;
            let (bg, fg, dim) = if lit { (c.primary, c.on_primary, c.on_primary) } else { (ui.theme.control(), c.on_surface, c.on_surface_variant) };
            ui::pane(ui.scene, ui.theme, whole, ui::row_corners(j, m, 22.0 * s, 6.0 * s), bg);
            if let Some([have, can, now]) = modes {
                let all: Vec<_> = MODES.iter().filter(|(b, _)| have & b != 0).collect();
                let (inset, thin) = (8.0 * s, 3.0 * s);
                let wide = (r.w - 2.0 * inset - thin * (all.len().max(1) - 1) as f32) / all.len().max(1) as f32;
                for (k, (bit, name)) in all.iter().enumerate() {
                    let b = Rect::new(r.x + inset + k as f32 * (wide + thin), r.bottom() - 2.0 * s, wide, strip - 8.0 * s);
                    let lit = now == *bit;
                    let on = ui.fx.mix(&format!("near:mode{}:{bit}", one.n), lit as u8 as f32);
                    let (big, small) = (14.0 * s, 5.0 * s);
                    let (left, right) = (if k == 0 { big } else { small }, if k + 1 == all.len() { big } else { small });
                    let k4 = Corners { tl: left, bl: left, tr: right, br: right };
                    ui::pane(ui.scene, ui.theme, b, k4, fg.with_alpha(0.12 + 0.88 * on));
                    let ink = if lit { bg } else { fg.with_alpha(if can & bit != 0 { 1.0 } else { 0.6 }) };
                    ui::label_centered(ui, crate::pocket::l(name.0, name.1), BOLD, 12.0, b, ink);
                    if can & bit != 0 {
                        self.chips.push((b, one.n, *bit));
                    }
                }
            }
            let sign = Rect::new(r.x + if turns { -22.0 } else { 16.0 } * s, r.y + (row - 24.0 * s) * 0.5, 24.0 * s, 24.0 * s);
            let glyph = match kind {
                Kind::Bt => iconfont::glyph::BLUETOOTH,
                Kind::Grid => '\u{e8c4}',
                _ => ['\u{e4ec}', '\u{e4ec}', '\u{e4ee}', iconfont::glyph::WIFI_HIGH, iconfont::glyph::WIFI_HIGH][one.level.clamp(0, 4) as usize],
            };
            if turns {
                let k = ui.fx.mix(&format!("near:turn{}", one.n), one.on as u8 as f32);
                leafy_shell::settings::paint_switch(ui.scene, ui.theme, Rect::new(r.right() - 66.0 * s, r.y + (row - 30.0 * s) * 0.5, 50.0 * s, 30.0 * s), k, s);
            } else {
                iconfont::draw(ui.scene, ui.text, sign, glyph, leafy_core::config::IconWeight::Fill, fg);
            }
            let x = sign.right() + 14.0 * s;
            let room = r.right() - x - if turns { 76.0 * s } else if one.locked { 44.0 * s } else { 16.0 * s };
            let about = if busy { t("Connecting…").to_string() } else { one.about.clone() };
            let name = ui::fit(ui, &one.name, BOLD, 15.0, room);
            ui::label(ui, &name, BOLD, 15.0, x, r.y + if about.is_empty() { 31.0 } else { 23.0 } * s, fg, r);
            let about = ui::fit(ui, &about, REGULAR, 12.5, room);
            ui::label(ui, &about, REGULAR, 12.5, x, r.y + 42.0 * s, dim, r);
            if one.locked {
                iconfont::draw(ui.scene, ui.text, Rect::new(r.right() - 34.0 * s, r.y + (row - 16.0 * s) * 0.5, 16.0 * s, 16.0 * s), iconfont::glyph::LOCK, leafy_core::config::IconWeight::Fill, dim);
            }
        }
        ui.scene.clip_from(from, list);
        self.more = Rect::new(card.x + pad, card.bottom() - foot + 12.0 * s, w - 2.0 * pad, 46.0 * s);
        ui::pill_button(ui, "near:more", self.more, None, t("Settings"), false);
        let z = 0.9 + 0.1 * k;
        ui.scene.transform_from(at, (sw * 0.5, sh * 0.5), z, 0.0, 0.0);
        ui.scene.fade_from(at, k.min(1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_read() {
        let r = parse("0\tDom\tPołączono\t3\tcl\n1\tKawiarnia\t\t2\t\nzłe\n");
        assert_eq!(parse("2\tAirPods\tL 80%\t80\tcm15.15.2")[0].modes, Some([15, 15, 2]));
        assert!(parse("2\tAirPods\tL 80%\t80\tcm15.x.2")[0].modes.is_none());
        assert_eq!((r.len(), r[0].on, r[0].locked, r[1].on, r[1].level), (2, true, true, false, 2));
    }
}
