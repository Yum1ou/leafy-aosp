//! About the phone: itself with its own wallpaper and clock, and what is
//! inside it on tiles, the numbers large.

use super::*;
use leafy_render::{png::Image, Corners};
use std::sync::mpsc::Receiver;

#[derive(Clone, PartialEq, Debug)]
pub enum PhoneHit {
    /// The build number: seven taps open the options for developers.
    Build,
    Go(&'static str),
}

#[derive(Default)]
pub struct Device {
    facts: HashMap<String, String>,
    face: Option<Image>,
    coming: Option<Receiver<(String, Option<Image>)>>,
    at: Option<std::time::Instant>,
    taps: u8,
}

impl Device {
    /// Asked again now and then: the battery and the free space change.
    pub fn poll(&mut self, clock: &str) -> bool {
        if let Some(Ok((text, face))) = self.coming.as_ref().map(|c| c.try_recv()) {
            self.coming = None;
            let facts: HashMap<String, String> = text.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.into(), v.into())).collect();
            let new = facts != self.facts || face.is_some();
            self.facts = facts;
            self.face = face.or(self.face.take());
            return new;
        }
        if self.coming.is_none() && self.at.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.at = Some(std::time::Instant::now());
            let ask = self.face.is_none().then(|| format!("{} 360 780", if clock.is_empty() { "phone" } else { clock }));
            self.coming = Some(kit::background(move || (sys::part("phone", ""), ask.and_then(|a| sys::part_image("clock", &a)))));
        }
        false
    }

    pub fn again(&mut self) {
        (self.at, self.face, self.taps) = (None, None, 0);
    }

    fn fact(&self, k: &str) -> &str {
        self.facts.get(k).map_or("", String::as_str)
    }
}

/// "1 cykl", "3 cykle", "312 cykli".
fn cycles(n: u32) -> String {
    let few = matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14);
    format!("{n} {}", say(if n == 1 { ("cycle", "cykl") } else if few { ("cycles", "cykle") } else { ("cycles", "cykli") }))
}

/// One tile: what it is, the large figure, a line under it, how full (or not).
struct Tile<'a> {
    icon: char,
    name: &'a str,
    big: String,
    under: String,
    full: Option<f32>,
}

impl Settings {
    pub(super) fn device_enter(&mut self) {
        self.device.again();
        self.ask("do.battery");
    }

    pub(super) fn device_press(&mut self, h: PhoneHit) {
        match h {
            PhoneHit::Build => {
                self.device.taps += 1;
                if self.device.taps == 7 {
                    self.ask("do.developer");
                }
            }
            PhoneHit::Go(what) => drop(sys::part("phonego", what)),
        }
    }

    fn tile(ui: &mut Ui, r: Rect, t: &Tile, clip: Rect) {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(24.0 * k), ui.theme.card());
        let x = r.x + 16.0 * k;
        let room = r.w - 32.0 * k;
        if t.icon == g::BATTERY_FULL {
            // As the large one on Android's page about it.
            let f = t.full.unwrap_or(1.0).clamp(0.0, 1.0);
            let on = if f <= 0.15 { c.error } else { c.primary };
            let cell = Rect::new(x, r.y + 19.0 * k, 19.0 * k, 12.0 * k);
            ui.scene.push_solid(cell, 4.0 * k, on.with_alpha(0.3));
            ui.scene.push_solid(Rect::new(cell.right() + 1.0 * k, cell.y + 3.5 * k, 2.0 * k, 5.0 * k), 1.0 * k, on.with_alpha(if f > 0.99 { 1.0 } else { 0.3 }));
            let start = ui.scene.cmds.len();
            ui.scene.push_solid(cell, 4.0 * k, on);
            ui.scene.clip_from(start, Rect::new(cell.x, cell.y, cell.w * f, cell.h));
        } else {
            ui::icon(ui, Rect::new(x, r.y + 14.0 * k, 22.0 * k, 22.0 * k), t.icon, 20.0, c.primary);
        }
        let name = ui::fit(ui, t.name, REGULAR, 13.0, room - 30.0 * k);
        ui::label(ui, &name, REGULAR, 13.0, x + 30.0 * k, r.y + 25.0 * k, c.on_surface_variant, clip);
        // As large as it fits: names of processors are long.
        let mut px = 25.0;
        while px > 15.0 && kit::text_width(ui, &t.big, BOLD, px) > room {
            px -= 1.0;
        }
        let big = ui::fit(ui, &t.big, BOLD, px, room);
        ui::label(ui, &big, BOLD, px, x, r.y + 62.0 * k, c.on_surface, clip);
        let under = ui::fit(ui, &t.under, REGULAR, 12.5, room);
        ui::label(ui, &under, REGULAR, 12.5, x, r.y + 87.0 * k, c.on_surface_variant, clip);
        let Some(f) = t.full.map(|f| f.clamp(0.0, 1.0)) else { return };
        let bar = Rect::new(x, r.bottom() - 18.0 * k, room, 6.0 * k);
        ui.scene.push_solid(bar, 3.0 * k, c.primary.with_alpha(0.22));
        ui.scene.push_solid(Rect::new(bar.x, bar.y, (room * f).max(bar.h), bar.h), 3.0 * k, if t.icon == g::BATTERY_FULL && f <= 0.15 { c.error } else { c.primary });
    }

    pub(super) fn device_page(&mut self, ui: &mut Ui, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let d = &self.device;
        let f = |key: &str| d.fact(key).to_string();
        let n = |key: &str| d.fact(key).parse::<f64>().unwrap_or(0.0);
        let gap = 8.0 * k;

        // The phone as it looks now, and whose it is.
        let card = Rect::new(area.x, y, area.w, 268.0 * k);
        ui::pane(ui.scene, ui.theme, card, Corners::uniform(32.0 * k), ui.theme.card());
        let body = Rect::new(card.x + 22.0 * k, card.y + 20.0 * k, 105.0 * k, 228.0 * k);
        ui.scene.push_solid(body, 19.0 * k, c.outline_variant);
        let glass = Rect::new(body.x + 3.5 * k, body.y + 3.5 * k, body.w - 7.0 * k, body.h - 7.0 * k);
        ui.scene.push_solid(glass, 15.5 * k, c.container_highest);
        if let Some(i) = &d.face {
            ui.scene.push_image(glass, 15.5 * k, i.clone());
        }
        let x = body.right() + 22.0 * k;
        let room = card.right() - x - 18.0 * k;
        let mut ty = card.y + 44.0 * k;
        for line in leafy_shell::notify::wrap_lines(ui.text, d.fact("name"), BOLD, 24.0 * k, room, 2) {
            ui::label(ui, &line, BOLD, 24.0, x, ty, c.on_surface, clip);
            ty += 29.0 * k;
        }
        for t in [f("maker"), f("model")] {
            let t = ui::fit(ui, &t, REGULAR, 13.5, room);
            ui::label(ui, &t, REGULAR, 13.5, x, ty, c.on_surface_variant, clip);
            ty += 19.0 * k;
        }
        let logo = ui::fit(ui, "LeafyAOSP", BOLD, 17.0, room);
        ui::label(ui, &logo, BOLD, 17.0, x, card.bottom() - 58.0 * k, c.primary, clip);
        let ver = ui::fit(ui, &format!("{} · Android {}", env!("LEAFY_VERSION"), f("android")), REGULAR, 13.5, room);
        ui::label(ui, &ver, REGULAR, 13.5, x, card.bottom() - 36.0 * k, c.on_surface_variant, clip);
        self.hits.add_in(card, clip, Hit::Phone(PhoneHit::Go("name")));
        y = card.bottom() + gap;

        let (used, total) = (n("used"), n("total"));
        let (ram_used, ram) = (n("ram_used"), n("ram"));
        let gb = |v: f64, by: f64, digits: usize| {
            let t = format!("{:.*}", digits, v / by);
            if polish() { t.replace('.', ",") } else { t }
        };
        let of = say(("of", "z"));
        // Memory is counted in twos, as makers sell it; storage in tens.
        let giga = 1024f64.powi(3);
        let level = f("level");
        let mut battery = vec![];
        if n("health") > 0.0 {
            // Worked out from how much is in it now, when the phone does not say.
            battery.push(format!("{} {}{}%", say(("health", "zdrowie")), if d.fact("health_guess").is_empty() { "" } else { "~" }, f("health")));
        }
        if n("cycles") > 0.0 {
            battery.push(cycles(n("cycles") as u32));
        }
        let mut called = say(("Battery", "Bateria")).to_string();
        if n("capacity") > 100.0 {
            called += &format!(" {} mAh", f("capacity"));
        }
        let tiles = [
            Tile { icon: g::HARD_DRIVE, name: say(("Storage", "Pamięć wewnętrzna")), big: format!("{} GB", gb(used, 1e9, 0)), under: format!("{of} {} GB", gb(total, 1e9, 0)), full: (total > 0.0).then(|| (used / total) as f32) },
            Tile { icon: g::MEMORY, name: say(("Memory", "Pamięć RAM")), big: format!("{} GB", gb(ram_used, giga, 1)), under: format!("{of} {} GB", gb(ram, giga, 0)), full: (ram > 0.0).then(|| (ram_used / ram) as f32) },
            Tile { icon: g::BOLT, name: say(("Processor", "Procesor")), big: f("soc"), under: f("cores"), full: None },
            Tile { icon: g::BATTERY_FULL, name: &called, big: format!("{level}%"), under: battery.join(" · "), full: Some(n("level") as f32 / 100.0) },
            Tile { icon: g::MOBILE, name: say(("Screen", "Ekran")), big: f("screen"), under: f("screen_more"), full: None },
            Tile { icon: g::VERIFIED, name: say(("Security", "Zabezpieczenia")), big: f("patch"), under: say(("Android's fixes", "Poprawki Androida")).into(), full: None },
        ];
        let w = (area.w - gap) * 0.5;
        for (i, t) in tiles.iter().enumerate() {
            let h = [122.0, 104.0, 104.0][i / 2] * k;
            let h = if i / 2 == 1 { 122.0 * k } else { h };
            Self::tile(ui, Rect::new(area.x + (i % 2) as f32 * (w + gap), y, w, h), t, clip);
            if i % 2 == 1 {
                y += h + gap;
            }
        }

        // The rest in rows.
        let left = 7u8.saturating_sub(self.device.taps);
        let build = match self.device.taps {
            0..=2 => f("build"),
            3..=6 => format!("{} {left}", say(("Developer options, taps left:", "Opcje programisty, jeszcze dotknięć:"))),
            _ => say(("Developer options are on, in System", "Opcje programisty są włączone, w System")).into(),
        };
        let rows: Vec<(&str, String, Option<PhoneHit>)> = vec![
            ("ROM", f("rom"), None),
            (say(("Build", "Kompilacja")), build, Some(PhoneHit::Build)),
            (say(("Kernel", "Jądro")), f("kernel"), None),
            (say(("Radio", "Radio")), f("radio"), None),
            (say(("Graphics", "Grafika")), f("gpu"), None),
            (say(("On for", "Działa od")), f("up"), None),
            (say(("SIM, IMEI, legal", "SIM, IMEI, informacje prawne")), String::new(), Some(PhoneHit::Go("android"))),
        ];
        let rows: Vec<_> = rows.into_iter().filter(|r| !r.1.is_empty() || r.2.is_some()).collect();
        let count = rows.len();
        for (i, (name, value, hit)) in rows.into_iter().enumerate() {
            let r = Rect::new(area.x, y, area.w, if value.is_empty() { 52.0 } else { 62.0 } * k);
            y += r.h + 3.0 * k;
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, count, 24.0 * k, 6.0 * k), ui.theme.card());
            let at = if value.is_empty() { r.h * 0.5 } else { 22.0 * k };
            ui::label(ui, name, BOLD, 15.0, r.x + 20.0 * k, r.y + at, c.on_surface, clip);
            let value = ui::fit(ui, &value, REGULAR, 12.5, r.w - 40.0 * k);
            ui::label(ui, &value, REGULAR, 12.5, r.x + 20.0 * k, r.y + 43.0 * k, c.on_surface_variant, clip);
            if matches!(hit, Some(PhoneHit::Go(_))) {
                ui::icon(ui, Rect::new(r.right() - 42.0 * k, r.y, 30.0 * k, r.h), g::CHEVRON_RIGHT, 20.0, c.on_surface_variant);
            }
            if let Some(h) = hit {
                self.hits.add_in(r, clip, Hit::Phone(h));
            }
        }
        y
    }
}
