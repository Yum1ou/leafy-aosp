//! Weather, from Open-Meteo (CC BY 4.0): no key, no account.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Later, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::i18n;
use leafy_core::json::{self, J};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::Corners;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Default, PartialEq, Debug)]
struct Place {
    name: String,
    lat: f64,
    lon: f64,
    /// Follows the phone.
    here: bool,
    /// Region and country, in the search only.
    about: String,
}

#[derive(Clone, Default, Debug)]
struct Hour {
    at: i64,
    temp: f32,
    rain: f32,
    code: u32,
    day: bool,
}

#[derive(Clone, Default, Debug)]
struct Day {
    at: i64,
    code: u32,
    max: f32,
    min: f32,
    rain: f32,
    rise: i64,
    set: i64,
    uv: f32,
}

#[derive(Clone, Default, Debug)]
struct Sky {
    /// Seconds from UTC there.
    off: i64,
    temp: f32,
    feels: f32,
    damp: f32,
    day: bool,
    code: u32,
    wind: f32,
    from: f32,
    press: f32,
    hours: Vec<Hour>,
    days: Vec<Day>,
}

fn read(text: &str) -> Option<Sky> {
    let j = json::parse(text)?;
    let now = j.get("current")?;
    let n = |o: &J, k: &str| o.get(k).and_then(J::as_f32).unwrap_or(0.0);
    let col = |o: &J, k: &str| -> Vec<f64> { o.get(k).and_then(J::arr).map(|a| a.iter().map(|v| v.num().unwrap_or(0.0)).collect()).unwrap_or_default() };
    let h = j.get("hourly")?;
    let (ht, hr, hc, hd) = (col(h, "temperature_2m"), col(h, "precipitation_probability"), col(h, "weather_code"), col(h, "is_day"));
    let d = j.get("daily")?;
    let (dc, dx, dn, dr, ds, de, du) = (col(d, "weather_code"), col(d, "temperature_2m_max"), col(d, "temperature_2m_min"), col(d, "precipitation_probability_max"), col(d, "sunrise"), col(d, "sunset"), col(d, "uv_index_max"));
    let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
    Some(Sky {
        off: n(&j, "utc_offset_seconds") as i64,
        temp: n(now, "temperature_2m"),
        feels: n(now, "apparent_temperature"),
        damp: n(now, "relative_humidity_2m"),
        day: n(now, "is_day") > 0.5,
        code: n(now, "weather_code") as u32,
        wind: n(now, "wind_speed_10m"),
        from: n(now, "wind_direction_10m"),
        press: n(now, "surface_pressure"),
        hours: col(h, "time").iter().enumerate().map(|(i, t)| Hour { at: *t as i64, temp: at(&ht, i) as f32, rain: at(&hr, i) as f32, code: at(&hc, i) as u32, day: at(&hd, i) > 0.5 }).collect(),
        days: col(d, "time")
            .iter()
            .enumerate()
            .map(|(i, t)| Day { at: *t as i64, code: at(&dc, i) as u32, max: at(&dx, i) as f32, min: at(&dn, i) as f32, rain: at(&dr, i) as f32, rise: at(&ds, i) as i64, set: at(&de, i) as i64, uv: at(&du, i) as f32 })
            .collect(),
    })
}

/// Icon, its colour and the words of a WMO code.
fn looks(code: u32, day: bool) -> (char, Color, &'static str) {
    let (sun, moon, grey, blue, white) = (Color::rgb(0xff, 0xc9, 0x4d), Color::rgb(0xc9, 0xcf, 0xff), Color::rgb(0xb4, 0xbe, 0xcf), Color::rgb(0x6c, 0xb2, 0xff), Color::rgb(0xd8, 0xec, 0xff));
    match code {
        0 => (if day { g::SUNNY } else { g::BEDTIME }, if day { sun } else { moon }, l("Clear", "Bezchmurnie")),
        1 | 2 => (if day { g::PARTLY_CLOUDY_DAY } else { g::PARTLY_CLOUDY_NIGHT }, if day { sun } else { moon }, l("Partly cloudy", "Częściowe zachmurzenie")),
        3 => (g::CLOUD, grey, l("Overcast", "Pochmurno")),
        45 | 48 => (g::FOGGY, grey, l("Fog", "Mgła")),
        51..=57 => (g::RAINY, blue, l("Drizzle", "Mżawka")),
        61..=67 => (g::RAINY, blue, l("Rain", "Deszcz")),
        71..=77 => (g::WEATHER_SNOWY, white, l("Snow", "Śnieg")),
        80..=82 => (g::RAINY, blue, l("Showers", "Przelotny deszcz")),
        85 | 86 => (g::WEATHER_SNOWY, white, l("Snow showers", "Przelotny śnieg")),
        _ => (g::THUNDERSTORM, sun, l("Thunderstorm", "Burza")),
    }
}

fn deg(t: f32) -> String {
    let t = t.round() as i32;
    format!("{}{}°", if t < 0 { "−" } else { "" }, t.abs())
}

/// "14:05" there, not here.
fn there(at: i64, off: i64) -> String {
    let t = (at + off).rem_euclid(86_400);
    format!("{:02}:{:02}", t / 3600, t / 60 % 60)
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Here,
    Places,
    Pick(usize),
    Add(usize),
    Field,
    Back,
    Again,
}

enum News {
    Here(Option<Place>),
    Sky(String, Option<String>),
    Found(String, Vec<Place>),
}

pub struct Weather {
    places: Vec<Place>,
    at: usize,
    sky: Option<Sky>,
    /// When it was fetched.
    when: i64,
    failed: bool,
    finding: bool,
    places_open: bool,
    search: Line,
    found: Vec<Place>,
    typed: Option<Instant>,
    asked: String,
    net: Later<News>,
    look: Later<News>,
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    slide: Slide,
    ask: Option<Ask<usize>>,
}

fn dir(var: &str, name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(name)
}

fn key(p: &Place) -> String {
    format!("{:.2}_{:.2}", p.lat, p.lon)
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The body of a page that came well.
fn get(url: &str) -> Option<String> {
    let t = sys::part("get", url);
    t.strip_prefix("200\n").map(str::to_string)
}

impl Weather {
    pub fn new() -> Weather {
        let mut w = Weather {
            places: Vec::new(),
            at: 0,
            sky: None,
            when: 0,
            failed: false,
            finding: false,
            places_open: false,
            search: Line::new("", l("Search for a place", "Szukaj miejsca"), g::SEARCH),
            found: Vec::new(),
            typed: None,
            asked: String::new(),
            net: Later::default(),
            look: Later::default(),
            scroll: Scroll::default(),
            hits: Hits::new(),
            pressed: None,
            slide: Slide::default(),
            ask: None,
        };
        let text = std::fs::read_to_string(dir("XDG_CONFIG_HOME", "places")).unwrap_or_default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if let [lat, lon, here, name] = f[..] {
                w.places.push(Place { name: name.into(), lat: lat.parse().unwrap_or(0.0), lon: lon.parse().unwrap_or(0.0), here: here == "1", about: String::new() });
            } else if let Some(n) = line.strip_prefix("at ") {
                w.at = n.parse().unwrap_or(0);
            }
        }
        w.at = w.at.min(w.places.len().saturating_sub(1));
        w.show();
        w
    }

    fn save(&self) {
        let mut t = format!("at {}\n", self.at);
        for p in &self.places {
            t += &format!("{}\t{}\t{}\t{}\n", p.lat, p.lon, p.here as u8, p.name.replace('\t', " "));
        }
        let _ = std::fs::write(dir("XDG_CONFIG_HOME", "places"), t);
    }

    /// The chosen place: what is known at once, then fresh.
    fn show(&mut self) {
        self.sky = None;
        self.failed = false;
        self.scroll = Scroll::default();
        let Some(p) = self.places.get(self.at).cloned() else { return };
        let file = dir("XDG_CACHE_HOME", &format!("sky_{}", key(&p)));
        if let Ok(t) = std::fs::read_to_string(&file) {
            self.sky = read(&t);
            self.when = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        }
        if p.here && !sys::part("may", "").is_empty() {
            self.locate();
        }
        if self.sky.is_none() || pocket::now_ms() - self.when > 15 * 60_000 {
            self.fetch();
        }
    }

    fn fetch(&mut self) {
        let Some(p) = self.places.get(self.at).cloned() else { return };
        self.failed = false;
        self.net.start(move || {
            let url = format!(
                "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m,wind_direction_10m,surface_pressure&hourly=temperature_2m,precipitation_probability,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset,uv_index_max&timezone=auto&timeformat=unixtime&forecast_days=10&forecast_hours=30",
                p.lat, p.lon
            );
            News::Sky(key(&p), get(&url))
        });
    }

    fn locate(&mut self) {
        self.finding = true;
        self.look.start(|| {
            let t = sys::part("where", "");
            let f: Vec<&str> = t.split('\t').collect();
            News::Here((f.len() > 2).then(|| Place { lat: f[0].parse().unwrap_or(0.0), lon: f[1].parse().unwrap_or(0.0), name: if f[2].is_empty() { l("Here", "Tutaj").into() } else { f[2].into() }, here: true, about: String::new() }))
        });
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Here => {
                if sys::part("may", "ask").is_empty() {
                    self.finding = true;
                } else {
                    self.locate();
                }
            }
            Hit::Places => {
                self.places_open = true;
                self.scroll = Scroll::default();
                self.slide.moved(true);
            }
            Hit::Pick(i) => {
                self.at = i;
                self.save();
                self.back();
                self.show();
            }
            Hit::Add(i) => {
                let p = self.found[i].clone();
                self.at = self.places.iter().position(|q| !q.here && key(q) == key(&p)).unwrap_or_else(|| {
                    self.places.push(p);
                    self.places.len() - 1
                });
                self.save();
                self.back();
                self.show();
            }
            Hit::Back => self.back(),
            Hit::Again => self.fetch(),
            Hit::Field => {}
        }
    }

    fn back(&mut self) {
        if self.places_open {
            self.places_open = false;
            self.search.edit.set("");
            self.search.focused = false;
            self.found.clear();
            self.asked.clear();
            self.scroll = Scroll::default();
            self.slide.moved(false);
            sys::call_bool("setKeyboard", false);
        }
    }

    fn paint_places(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        pocket::head(ui, &mut self.hits, &mut area, l("Places", "Miejsca"), Some(Hit::Back), &[]);
        let f = Rect::new(area.x + PAD * s, area.y + 2.0 * s, area.w - 2.0 * PAD * s, 52.0 * s);
        self.search.paint(ui, "search", f);
        self.hits.add(f, Hit::Field);
        let list = Rect::new(f.x, f.bottom() + 10.0 * s, f.w, area.bottom() - f.bottom() - 10.0 * s);
        let searching = !self.search.text().trim().is_empty();
        let mut rows: Vec<(char, String, String, Hit, bool)> = Vec::new();
        if searching {
            for (i, p) in self.found.iter().enumerate() {
                rows.push((g::MAP, p.name.clone(), p.about.clone(), Hit::Add(i), false));
            }
        } else {
            if !self.places.iter().any(|p| p.here) {
                rows.push((g::MY_LOCATION, l("Where I am", "Tam, gdzie jestem").into(), if self.finding { l("Looking…", "Szukam…").into() } else { String::new() }, Hit::Here, false));
            }
            for (i, p) in self.places.iter().enumerate() {
                rows.push((if p.here { g::MY_LOCATION } else { g::MAP }, p.name.clone(), if p.here { l("Where I am", "Tam, gdzie jestem").into() } else { String::new() }, Hit::Pick(i), i == self.at));
            }
        }
        let (row, gap) = (62.0 * s, 3.0 * s);
        self.scroll.fit(list, rows.len() as f32 * (row + gap) + 20.0 * s);
        if searching && rows.is_empty() && !self.look.busy() && self.typed.is_none() {
            ui::label(ui, l("Nothing found", "Nic nie znaleziono"), REGULAR, 15.0, list.x + 8.0 * s, list.y + 20.0 * s, ui.theme.roles.on_surface_variant, list);
        }
        let at = ui.scene.cmds.len();
        let n = rows.len();
        for (i, (ch, name, about, hit, on)) in rows.into_iter().enumerate() {
            let r = Rect::new(list.x, list.y + i as f32 * (row + gap) - self.scroll.at, list.w, row);
            let ink = pocket::plate(ui, &format!("p{i}{searching}"), r, ui::row_corners(i, n, ui.theme.r(20.0) * s, 5.0 * s), on);
            ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y, 40.0 * s, r.h), ch, 22.0, ink);
            pocket::two(ui, r, r.x + 60.0 * s, r.right() - 14.0 * s, &name, &about, ink, on, list);
            self.hits.add_in(r, list, hit);
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn paint_sky(&mut self, ui: &mut Ui, area: Rect, k: &Sky) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let mut y = top + 4.0 * s;
        let (ch, tint, words) = looks(k.code, k.day);
        ui::icon(ui, Rect::new(list.right() - 150.0 * s, y, 140.0 * s, 140.0 * s), ch, 118.0, tint);
        ui::label(ui, &deg(k.temp), BOLD, 86.0, list.x + 6.0 * s, y + 54.0 * s, c.on_surface, area);
        ui::label(ui, words, BOLD, 19.0, list.x + 8.0 * s, y + 118.0 * s, c.on_surface, area);
        let today = k.days.first().cloned().unwrap_or_default();
        let line = format!("{} {} · {} / {}", l("Feels like", "Odczuwalna"), deg(k.feels), deg(today.max), deg(today.min));
        ui::label(ui, &line, REGULAR, 14.5, list.x + 8.0 * s, y + 144.0 * s, c.on_surface_variant, area);
        y += 170.0 * s;
        let card = |ui: &mut Ui, r: Rect| ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(24.0) * s), ui.theme.card());

        // The next day, hour by hour, as a line.
        let r = Rect::new(list.x, y, list.w, 176.0 * s);
        card(ui, r);
        let hours: Vec<&Hour> = k.hours.iter().step_by(3).take(9).collect();
        if hours.len() > 1 {
            let (lo, hi) = hours.iter().fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h.temp), a.1.max(h.temp)));
            let w = (r.w - 16.0 * s) / hours.len() as f32;
            let px = |i: f32| r.x + 8.0 * s + (i + 0.5) * w;
            let py = |t: f32| r.y + 110.0 * s - (t - lo) / (hi - lo).max(1.0) * 34.0 * s;
            // Every hour in between is known too: that is the line.
            let fine: Vec<(f32, f32)> = k.hours.iter().take((hours.len() - 1) * 3 + 1).enumerate().map(|(i, h)| (px(i as f32 / 3.0), py(h.temp))).collect();
            for p in fine.windows(2) {
                let n = (((p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)) / (1.0 * s)).ceil().max(1.0) as usize;
                for j in 0..n {
                    let t = j as f32 / n as f32;
                    let (x, y) = (p[0].0 + (p[1].0 - p[0].0) * t, p[0].1 + (p[1].1 - p[0].1) * t);
                    ui.scene.push_solid(Rect::new(x - 1.5 * s, y - 1.5 * s, 3.0 * s, 3.0 * s), 1.5 * s, c.primary);
                }
            }
            for (i, h) in hours.iter().enumerate() {
                let x = px(i as f32) - w * 0.5;
                let (ch, tint, _) = looks(h.code, h.day);
                ui::icon(ui, Rect::new(x, r.y + 10.0 * s, w, 28.0 * s), ch, 21.0, tint);
                ui::label_centered(ui, &deg(h.temp), BOLD, 13.0, Rect::new(x, py(h.temp) - 26.0 * s, w, 18.0 * s), c.on_surface);
                if h.rain >= 10.0 {
                    ui::label_centered(ui, &format!("{:.0}%", h.rain), BOLD, 11.0, Rect::new(x, r.y + 122.0 * s, w, 16.0 * s), Color::rgb(0x6c, 0xb2, 0xff));
                }
                ui::label_centered(ui, &there(h.at, k.off)[..2], REGULAR, 12.5, Rect::new(x, r.y + 144.0 * s, w, 20.0 * s), c.on_surface_variant);
            }
        }
        y += r.h + 8.0 * s;

        // Ten days: low and high on one common measure.
        let row = 44.0 * s;
        let r = Rect::new(list.x, y, list.w, k.days.len() as f32 * row + 12.0 * s);
        card(ui, r);
        let (lo, hi) = k.days.iter().fold((f32::MAX, f32::MIN), |a, d| (a.0.min(d.min), a.1.max(d.max)));
        for (i, d) in k.days.iter().enumerate() {
            let q = Rect::new(r.x + 16.0 * s, r.y + 6.0 * s + i as f32 * row, r.w - 32.0 * s, row);
            let mid = q.y + row * 0.5;
            let wd = ((d.at + k.off).div_euclid(86_400) + 4).rem_euclid(7) as u32;
            let name = if i == 0 { l("Today", "Dziś").to_string() } else { pocket::capital(i18n::weekday(i18n::current(), wd, true).trim_end_matches('.')) };
            ui::label(ui, &name, if i == 0 { BOLD } else { REGULAR }, 15.0, q.x, mid, c.on_surface, area);
            let (ch, tint, _) = looks(d.code, true);
            ui::icon(ui, Rect::new(q.x + 48.0 * s, q.y, 34.0 * s, row), ch, 22.0, tint);
            if d.rain >= 10.0 {
                ui::label(ui, &format!("{:.0}%", d.rain), BOLD, 11.5, q.x + 86.0 * s, mid, Color::rgb(0x6c, 0xb2, 0xff), area);
            }
            let (a, b) = (q.x + 162.0 * s, q.right() - 40.0 * s);
            let low = deg(d.min);
            let lw = ui.text.measure(&low, REGULAR, 14.0 * s);
            ui::label(ui, &low, REGULAR, 14.0, a - 8.0 * s - lw, mid, c.on_surface_variant, area);
            let high = deg(d.max);
            let hw = ui.text.measure(&high, BOLD, 14.0 * s);
            ui::label(ui, &high, BOLD, 14.0, q.right() - hw, mid, c.on_surface, area);
            let track = Rect::new(a, mid - 3.0 * s, b - a, 6.0 * s);
            ui.scene.push_solid(track, 3.0 * s, c.on_surface.with_alpha(0.1));
            let span = (hi - lo).max(1.0);
            let (f, t) = ((d.min - lo) / span, (d.max - lo) / span);
            ui.scene.push_solid(Rect::new(a + f * track.w, track.y, ((t - f) * track.w).max(6.0 * s), track.h), 3.0 * s, warmth((d.min + d.max) * 0.5));
        }
        y += r.h + 8.0 * s;

        // The rest, two by two.
        let tiles = [
            (g::AIR, l("Wind", "Wiatr"), format!("{:.0} km/h {}", k.wind, blows(k.from))),
            (g::HUMIDITY_PERCENTAGE, l("Humidity", "Wilgotność"), format!("{:.0}%", k.damp)),
            (g::LIGHT_MODE, l("UV index", "Indeks UV"), format!("{:.0} · {}", today.uv, match today.uv.round() as i32 { 0..=2 => l("low", "niski"), 3..=5 => l("moderate", "umiarkowany"), 6..=7 => l("high", "wysoki"), _ => l("very high", "bardzo wysoki") })),
            (g::COMPRESS, l("Pressure", "Ciśnienie"), format!("{:.0} hPa", k.press)),
            (g::SUNNY, l("Sunrise", "Wschód słońca"), there(today.rise, k.off)),
            (g::WB_TWILIGHT, l("Sunset", "Zachód słońca"), there(today.set, k.off)),
        ];
        let w = (list.w - 8.0 * s) * 0.5;
        for (i, (ch, name, value)) in tiles.iter().enumerate() {
            let r = Rect::new(list.x + (i % 2) as f32 * (w + 8.0 * s), y + (i / 2) as f32 * 84.0 * s, w, 76.0 * s);
            card(ui, r);
            ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y + 10.0 * s, 26.0 * s, 24.0 * s), *ch, 18.0, c.primary);
            ui::label(ui, name, REGULAR, 13.0, r.x + 40.0 * s, r.y + 22.0 * s, c.on_surface_variant, area);
            let v = ui::fit(ui, value, BOLD, 17.0, r.w - 28.0 * s);
            ui::label(ui, &v, BOLD, 17.0, r.x + 14.0 * s, r.y + 52.0 * s, c.on_surface, area);
        }
        y += 3.0 * 84.0 * s;
        let credit = format!("Open-Meteo · {}", pocket::hm(self.when));
        ui::label_centered(ui, &credit, REGULAR, 12.0, Rect::new(list.x, y + 6.0 * s, list.w, 20.0 * s), c.on_surface_variant);
        y += 44.0 * s;
        self.scroll.fit(area, y - top);
        ui::clip_page(ui, at, area);
    }
}

/// Blue for frost, green for mild, orange for hot.
fn warmth(t: f32) -> Color {
    const AT: [(f32, u32); 5] = [(-10.0, 0x7aa8ff), (3.0, 0x6cc6e8), (13.0, 0x74cf9a), (22.0, 0xf2c14e), (32.0, 0xf0764a)];
    let hex = |v: u32| Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    for p in AT.windows(2) {
        if t < p[1].0 {
            return hex(p[0].1).mix(hex(p[1].1), ((t - p[0].0) / (p[1].0 - p[0].0)).clamp(0.0, 1.0));
        }
    }
    hex(AT[4].1)
}

fn blows(from: f32) -> &'static str {
    let i = ((from + 22.5) / 45.0) as usize % 8;
    if i18n::is_polish() { ["pn.", "pn.-wsch.", "wsch.", "pd.-wsch.", "pd.", "pd.-zach.", "zach.", "pn.-zach."][i] } else { ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][i] }
}

impl App for Weather {
    fn app_id(&self) -> &'static str {
        "leafy-weather"
    }
    fn title(&self) -> String {
        l("Weather", "Pogoda").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        let s = ui.scale;
        let start = ui.scene.cmds.len();
        if self.places_open {
            self.paint_places(ui, area);
        } else if self.places.is_empty() {
            let r = pocket::empty(ui, area, g::PARTLY_CLOUDY_DAY, l("Choose a place, or let the phone find it", "Wybierz miejsce albo pozwól je znaleźć telefonowi"), if self.finding { l("Looking…", "Szukam…") } else { l("Where I am", "Tam, gdzie jestem") });
            self.hits.add(r, Hit::Here);
            let q = Rect::new(r.x, r.bottom() + 10.0 * s, r.w, r.h);
            ui::pill_button(ui, "search", q, Some(g::SEARCH), l("Search", "Szukaj"), false);
            self.hits.add(q, Hit::Places);
        } else {
            let mut page = area;
            let name = self.places[self.at].name.clone();
            pocket::head(ui, &mut self.hits, &mut page, &name, None, &[(g::MAP, Hit::Places)]);
            if let Some(k) = self.sky.clone() {
                self.paint_sky(ui, page, &k);
            } else if self.failed {
                let r = pocket::empty(ui, page, g::CLOUD, l("No connection to the forecast", "Brak połączenia z prognozą"), l("Try again", "Spróbuj ponownie"));
                self.hits.add(r, Hit::Again);
            }
        }
        self.slide.apply(ui, start);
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
                Answer::This(i) => {
                    self.ask = None;
                    self.places.remove(i);
                    if self.at > i || self.at >= self.places.len() {
                        self.at = self.at.saturating_sub(1);
                    }
                    self.save();
                    self.show();
                }
            }
            return;
        }
        if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => {
                if let Some(Hit::Pick(i)) = self.hits.at(*x, *y) {
                    self.ask = Some(Ask::new(self.places[i].name.clone(), "", vec![(g::DELETE, l("Remove", "Usuń").into(), i)]));
                }
            }
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.places_open {
                    self.search.press(cx, *x, *y);
                }
                if self.pressed == Some(Hit::Field) {
                    cx.cursor = Cursor::Text;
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
            Ev::Key(k) if self.places_open => {
                if k.sym == sym::RETURN && !self.found.is_empty() {
                    self.act(Hit::Add(0));
                } else if self.search.key(cx, k) {
                    self.typed = Some(Instant::now());
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.ask.as_ref().is_some_and(Ask::moving)
    }
    fn wakeup(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.net.busy() || self.look.busy() || self.typed.is_some() { 80 } else { 60_000 }))
    }
    fn poll(&mut self) -> bool {
        if self.typed.is_some_and(|t| t.elapsed().as_millis() > 350) && !self.look.busy() {
            self.typed = None;
            let q = self.search.text().trim().to_string();
            if q.len() > 1 && q != self.asked {
                self.asked = q.clone();
                self.look.start(move || {
                    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=12&language={}&name={}", l("en", "pl"), enc(&q));
                    let found = get(&url).and_then(|t| json::parse(&t)).and_then(|j| j.get("results").and_then(J::arr).cloned()).unwrap_or_default();
                    let text = |j: &J, k: &str| j.get(k).and_then(J::str).unwrap_or("").to_string();
                    let list = found
                        .iter()
                        .map(|j| {
                            let about: Vec<String> = [text(j, "admin1"), text(j, "country")].into_iter().filter(|t| !t.is_empty()).collect();
                            Place { name: text(j, "name"), lat: j.get("latitude").and_then(J::num).unwrap_or(0.0), lon: j.get("longitude").and_then(J::num).unwrap_or(0.0), here: false, about: about.join(", ") }
                        })
                        .collect();
                    News::Found(q, list)
                });
            }
        }
        if self.net.busy() || self.look.busy() {
            for news in [self.net.take(), self.look.take()].into_iter().flatten() {
                match news {
                    News::Sky(k, text) => {
                        let mine = self.places.get(self.at).is_some_and(|p| key(p) == k);
                        match text.as_deref().and_then(|t| Some((t, read(t)?))) {
                            Some((t, sky)) => {
                                let _ = std::fs::write(dir("XDG_CACHE_HOME", &format!("sky_{k}")), t);
                                if mine {
                                    self.sky = Some(sky);
                                    self.when = pocket::now_ms();
                                }
                            }
                            None => self.failed = mine,
                        }
                    }
                    News::Here(p) => {
                        self.finding = false;
                        let Some(p) = p else {
                            if self.places.is_empty() {
                                // Nothing found: by name, then.
                                self.act(Hit::Places);
                            }
                            continue;
                        };
                        let old = self.places.iter().position(|q| q.here);
                        let same = old.is_some_and(|i| key(&self.places[i]) == key(&p));
                        match old {
                            Some(i) => self.places[i] = p,
                            None => {
                                self.places.insert(0, p);
                                self.at = 0;
                                self.back();
                            }
                        }
                        self.save();
                        if !same && self.at == old.unwrap_or(0) {
                            self.sky = None;
                            self.fetch();
                        }
                    }
                    News::Found(_, list) => self.found = list,
                }
            }
            return true;
        }
        if self.sky.is_some() && pocket::now_ms() - self.when > 30 * 60_000 && !self.failed {
            self.fetch();
        }
        true
    }
    fn told(&mut self, what: &str) {
        if what.starts_with("allowed") && self.finding {
            self.finding = false;
            if sys::part("may", "").is_empty() {
                self.act(Hit::Places);
            } else {
                self.locate();
            }
        }
    }
}
