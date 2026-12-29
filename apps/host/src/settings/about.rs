//! One app: what it is, what it may do and what it takes; and the list of all.

use super::*;
use std::sync::mpsc::Receiver;

#[derive(Clone, PartialEq, Debug)]
pub enum AboutHit {
    Go(&'static str),
    /// A word to leafyd; the dangerous ones are asked twice.
    Root(&'static str),
    /// In or out of a setting's list of apps.
    List(&'static str),
}

/// The settings that are lists of apps, as switches of this one.
const LOOK: [(&str, char); 4] = [("apps.full_for", g::FIT_SCREEN), ("apps.font", g::TITLE), ("apps.dark", g::DARK_MODE), ("apps.glass", g::BLUR_ON)];
const TOLD: [(&str, char); 6] = [("fake.adb", g::USB), ("fake.dev", g::CODE), ("fake.adb_wifi", g::WIFI), ("fake.verifier", g::VERIFIED), ("fake.verifier_usb", g::PACKAGE_2), ("fake.access", g::PERSON)];
const LISTS: [(&str, char); 11] = [("apps.apart_not", g::SHIELD), ("apps.lock", g::LOCK), ("home.hidden", g::VISIBILITY_OFF), ("home.secret", g::PASSWORD), ("apps.veil", g::NOTIFICATIONS), ("net.blocked", g::PUBLIC), ("fake.clip", g::CONTENT_PASTE), ("fake.contacts", g::CONTACTS), ("fake.files", g::FOLDER), ("freeze.apps", g::AC_UNIT), ("root.hide", g::DOMINO_MASK)];

#[derive(Default)]
pub struct About {
    pub id: String,
    facts: HashMap<String, String>,
    icon: Option<leafy_render::png::Image>,
    coming: Option<Receiver<(String, Option<leafy_render::png::Image>)>>,
    at: Option<std::time::Instant>,
    sure: Option<&'static str>,
}

impl About {
    pub fn new(id: String) -> About {
        let mut a = About { id, ..About::default() };
        a.look();
        a
    }

    fn look(&mut self) {
        let (id, icon) = (self.id.clone(), self.icon.is_none());
        self.at = Some(std::time::Instant::now());
        self.coming = Some(kit::background(move || (sys::part("app", &id), icon.then(|| sys::part_image("icon", &id)).flatten())));
    }

    /// Something new came; asked again every second or two, for the buttons
    /// here change it and so do the system's pages.
    pub fn poll(&mut self) -> bool {
        if let Some(Ok((text, icon))) = self.coming.as_ref().map(|c| c.try_recv()) {
            self.coming = None;
            let facts: HashMap<String, String> = text.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.into(), v.into())).collect();
            let new = facts != self.facts || icon.is_some();
            self.facts = facts;
            self.icon = icon.or(self.icon.take());
            return new;
        }
        if self.coming.is_none() && self.at.is_none_or(|t| t.elapsed().as_millis() > 1500) {
            self.look();
        }
        false
    }

    fn fact(&self, k: &str) -> &str {
        self.facts.get(k).map_or("", String::as_str)
    }
    fn is(&self, k: &str) -> bool {
        self.fact(k) == "1"
    }
}

fn bytes(s: &str) -> String {
    let n = s.parse::<f64>().unwrap_or(0.0);
    let (v, unit) = match n {
        n if n >= 1e9 => (n / 1e9, "GB"),
        n if n >= 1e6 => (n / 1e6, "MB"),
        n => (n / 1e3, "kB"),
    };
    let t = if v >= 100.0 || unit == "kB" { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") };
    if polish() { t.replace('.', ",") } else { t }
}

fn minutes(ms: &str) -> String {
    let m = ms.parse::<u64>().unwrap_or(0) / 60_000;
    if m >= 60 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") }
}

impl Settings {
    pub fn about_press(&mut self, hit: AboutHit) {
        let id = self.about.id.clone();
        let sure = self.about.sure.take();
        match hit {
            AboutHit::Go(what) => drop(sys::part("go", &format!("{what} {id}"))),
            AboutHit::Root(what @ ("clear" | "off" | "gone")) if sure != Some(what) => self.about.sure = Some(what),
            AboutHit::Root(what) => {
                self.ask(&format!("app {what} {id}"));
                self.about.at = Some(std::time::Instant::now());
            }
            AboutHit::List(key) => {
                let mut all: Vec<String> = self.v.list(key).map(str::to_string).collect();
                match all.iter().position(|a| *a == id) {
                    Some(i) => drop(all.remove(i)),
                    None => all.push(id),
                }
                self.set(key, &all.join(","));
            }
        }
    }

    pub fn about_page(&mut self, ui: &mut Ui, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let a = &self.about;
        if a.is("gone") {
            ui::label_centered(ui, say(("This app is gone", "Tej aplikacji już nie ma")), REGULAR, 14.0, Rect::new(area.x, y, area.w, 60.0 * k), c.on_surface_variant);
            y += 60.0 * k;
            if a.is("back") {
                ui::label_centered(ui, say(("Leafy's store brings it back, on the page Yours", "Przywrócisz ją w sklepie Leafy, w zakładce Twoje")), REGULAR, 13.0, Rect::new(area.x, y - 24.0 * k, area.w, 24.0 * k), c.on_surface_variant);
            }
            return y;
        }
        // Who it is.
        let card = Rect::new(area.x, y, area.w, 104.0 * k);
        ui::pane(ui.scene, ui.theme, card, leafy_render::Corners::uniform(28.0 * k), ui.theme.card());
        let icon = Rect::new(card.x + 18.0 * k, card.y + 20.0 * k, 64.0 * k, 64.0 * k);
        if let Some(i) = &a.icon {
            ui.scene.push_image(icon, 0.0, i.clone());
        }
        let x = icon.right() + 16.0 * k;
        let room = card.right() - x - 16.0 * k;
        for (text, font, px, at, color) in [(a.fact("name"), BOLD, 20.0, 34.0, c.on_surface), (a.fact("version"), REGULAR, 13.0, 57.0, c.on_surface_variant), (a.id.as_str(), REGULAR, 12.0, 75.0, c.on_surface_variant)] {
            let text = ui::fit(ui, text, font, px, room);
            ui::label(ui, &text, font, px, x, card.y + at * k, color, card);
        }
        y = card.bottom() + 8.0 * k;
        // What can be done with it at once.
        let off = a.is("off");
        let mut buttons = vec![];
        if a.is("opens") && !off {
            buttons.push((g::OPEN_IN_NEW, say(("Open", "Otwórz")), true, AboutHit::Go("open")));
        }
        if !off {
            buttons.push((g::STOP, say(("Stop", "Zatrzymaj")), !a.is("stopped"), AboutHit::Root("stop")));
        }
        if a.is("system") && a.is("leaves") && !off {
            let sure = a.sure == Some("gone");
            buttons.push((g::DELETE, if sure { say(("Really?", "Na pewno?")) } else { say(("Uninstall", "Odinstaluj")) }, true, AboutHit::Root("gone")));
        } else if a.is("keep") {
            // Neither off nor away.
        } else if a.is("system") {
            let sure = a.sure == Some("off");
            buttons.push(if off { (g::CHECK, say(("Switch on", "Włącz")), true, AboutHit::Root("on")) } else { (g::BLOCK, if sure { say(("Really?", "Na pewno?")) } else { say(("Switch off", "Wyłącz")) }, true, AboutHit::Root("off")) });
        } else {
            buttons.push((g::DELETE, say(("Uninstall", "Odinstaluj")), true, AboutHit::Go("uninstall")));
        }
        let n = buttons.len();
        let w = (area.w - 3.0 * k * (n as f32 - 1.0)) / n as f32;
        for (i, (ch, text, on, hit)) in buttons.into_iter().enumerate() {
            let r = Rect::new(area.x + i as f32 * (w + 3.0 * k), y, w, 68.0 * k);
            let s = ui.press_scale(&format!("{hit:?}"), r);
            let d = ui::scaled(r, s);
            let (l, e) = (if i == 0 { 28.0 } else { 8.0 } * k, if i + 1 == n { 28.0 } else { 8.0 } * k);
            ui::pane(ui.scene, ui.theme, d, leafy_render::Corners { tl: l, bl: l, tr: e, br: e }, ui.theme.control());
            let fg = if on { c.on_surface } else { c.on_surface_variant.with_alpha(0.5) };
            ui::icon(ui, Rect::new(d.x, d.y + 10.0 * k, d.w, 26.0 * k), ch, 22.0, if on { c.primary } else { fg });
            ui::label_centered(ui, text, BOLD, 13.0, Rect::new(d.x, d.y + 38.0 * k, d.w, 20.0 * k), fg);
            if on {
                self.hits.add_in(r, clip, Hit::About(hit));
            }
        }
        y += 68.0 * k + 8.0 * k;

        let perms = if a.fact("perms").is_empty() { say(("None", "Żadne")).to_string() } else { a.fact("perms").to_string() };
        let mut rows = vec![
            (g::LOCK, say(("Permissions", "Uprawnienia")).to_string(), perms, Some(AboutHit::Root("perms"))),
            (g::NOTIFICATIONS, say(("Notifications", "Powiadomienia")).into(), String::new(), Some(AboutHit::Go("notes"))),
            (g::LINK, say(("Opening links", "Otwieranie linków")).into(), String::new(), Some(AboutHit::Go("links"))),
        ];
        y = self.facts(ui, say(("What it may do", "Co jej wolno")), std::mem::take(&mut rows), area, y, clip);
        // Every list of the settings as a switch.
        // What is set for all of them already is not asked of one.
        let mine = !self.about.is("system") && self.v.on("apps.apart");
        let lists: Vec<_> = LISTS.into_iter().filter(|l| (mine || l.0 != "apps.apart_not") && !(other_space() && ["apps.lock", "home.secret"].contains(&l.0))).collect();
        y = self.switches(ui, say(("Look", "Wygląd")), &LOOK[usize::from(self.v.on("apps.full"))..], area, y, clip);
        y = self.switches(ui, say(("Leafy's rules", "Zasady Leafy")), &lists, area, y, clip);
        y = self.switches(ui, say(("What it is told", "Co jej mówić")), &TOLD, area, y, clip);
        let a = &self.about;
        let mut rows = vec![];
        if a.is("counts") {
            let size = format!("{} {}  ·  {} {}", say(("app", "aplikacja")), bytes(a.fact("app")), say(("data", "dane")), bytes(a.fact("data")));
            rows.push((g::FOLDER, say(("Storage", "Pamięć")).to_string(), size, None));
            rows.push((g::AUTO_AWESOME, say(("Clear the cache", "Wyczyść pamięć podręczną")).into(), bytes(a.fact("cache")), Some(AboutHit::Root("cache"))));
            let sure = a.sure == Some("clear");
            rows.push((g::DELETE, if sure { say(("Really? Tap again", "Na pewno? Dotknij jeszcze raz")) } else { say(("Erase its data", "Usuń jej dane")) }.into(), say(("Accounts, settings and files kept inside it", "Konta, ustawienia i pliki trzymane w środku")).into(), Some(AboutHit::Root("clear"))));
            rows.push((g::TIMER, say(("Used today", "Używana dzisiaj")).into(), minutes(a.fact("today")), None));
            rows.push((g::SWAP_VERT, say(("Mobile data this month", "Dane komórkowe w tym miesiącu")).into(), bytes(a.fact("mobile")), None));
        }
        rows.push((g::BATTERY_FULL, say(("Battery", "Bateria")).into(), say(("Work in the background", "Działanie w tle")).into(), Some(AboutHit::Go("battery"))));
        y = self.facts(ui, say(("What it takes", "Ile zajmuje")), rows, area, y, clip);
        let a = &self.about;
        let mut from = format!("{} {}  ·  Android SDK {}", say(("Updated", "Aktualizacja")), a.fact("since"), a.fact("sdk"));
        if !a.fact("from").is_empty() {
            from = format!("{}: {}  ·  {from}", say(("Source", "Źródło")), a.fact("from"));
        }
        let rows = vec![(g::ANDROID, say(("Android's own page", "Strona Androida")).to_string(), from, Some(AboutHit::Go("android")))];
        self.facts(ui, say(("More", "Więcej")), rows, area, y, clip)
    }

    /// Lists of the settings, each as a switch of this one app.
    fn switches(&mut self, ui: &mut Ui, title: &str, lists: &[(&'static str, char)], area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        self.title_of(ui, title, area, &mut y, clip);
        for (i, (key, ch)) in lists.iter().copied().enumerate() {
            let Some(s) = leafy_schema::find(key) else { continue };
            let hint = wrap(ui, about_hint(key).unwrap_or(say(s.hint)), 12.5, area.w - 160.0 * k);
            let r = Rect::new(area.x, y, area.w, (46.0 + 18.0 * hint.len() as f32).max(62.0) * k);
            y += r.h + 3.0 * k;
            if r.bottom() < clip.y || r.y > clip.bottom() {
                continue;
            }
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, lists.len(), 24.0 * k, 6.0 * k), ui.theme.card());
            let (tx, mut ty) = (r.x + 60.0 * k, r.y + if hint.is_empty() { r.h * 0.5 } else { 22.0 * k });
            ui::icon(ui, Rect::new(r.x + 14.0 * k, r.y, 36.0 * k, r.h), ch, 22.0, c.primary);
            ui::label(ui, about_name(key).unwrap_or(say(s.name)), BOLD, 15.0, tx, ty, c.on_surface, r);
            for line in &hint {
                ty += 19.0 * k;
                ui::label(ui, line, REGULAR, 12.5, tx, ty, c.on_surface_variant, r);
            }
            // That list is of the exceptions.
            let on = self.v.list(key).any(|v| v == self.about.id) != (key == "apps.apart_not");
            switch(ui, &format!("about:{key}"), Rect::new(r.right() - 68.0 * k, r.y + (r.h - 32.0 * k) * 0.5, 52.0 * k, 32.0 * k), on);
            self.hits.add_in(r, clip, Hit::About(AboutHit::List(key)));
        }
        y
    }

    fn title_of(&self, ui: &mut Ui, text: &str, area: Rect, y: &mut f32, clip: Rect) {
        let k = ui.scale;
        *y += 12.0 * k;
        ui::label(ui, text, BOLD, 13.5, area.x + 20.0 * k, *y + 12.0 * k, ui.theme.roles.primary, clip);
        *y += 30.0 * k;
    }

    fn facts(&mut self, ui: &mut Ui, title: &str, rows: Vec<(char, String, String, Option<AboutHit>)>, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        self.title_of(ui, title, area, &mut y, clip);
        let n = rows.len();
        for (i, (ch, name, under, hit)) in rows.into_iter().enumerate() {
            let r = Rect::new(area.x, y, area.w, 62.0 * k);
            y += r.h + 3.0 * k;
            if r.bottom() < clip.y || r.y > clip.bottom() {
                continue;
            }
            let hov = if hit.is_some() { ui.hover_mix(&format!("fact{ch}"), r) } else { 0.0 };
            ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, n, 24.0 * k, 6.0 * k), ui.theme.card().mix(c.on_surface, 0.06 * hov));
            ui::icon(ui, Rect::new(r.x + 14.0 * k, r.y, 36.0 * k, r.h), ch, 22.0, c.primary);
            let x = r.x + 60.0 * k;
            let room = r.right() - x - if hit.is_some() { 44.0 } else { 16.0 } * k;
            let mid = if under.is_empty() { 31.0 } else { 22.0 } * k;
            let name = ui::fit(ui, &name, BOLD, 15.0, room);
            ui::label(ui, &name, BOLD, 15.0, x, r.y + mid, c.on_surface, r);
            let under = ui::fit(ui, &under, REGULAR, 12.5, room);
            ui::label(ui, &under, REGULAR, 12.5, x, r.y + 42.0 * k, c.on_surface_variant, r);
            if let Some(h) = hit {
                ui::icon(ui, Rect::new(r.right() - 42.0 * k, r.y, 30.0 * k, r.h), g::CHEVRON_RIGHT, 20.0, c.on_surface_variant);
                self.hits.add_in(r, clip, Hit::About(h));
            }
        }
        y
    }
}

/// The lists' names, said of one app.
fn about_name(key: &str) -> Option<&'static str> {
    Some(say(match key {
        "net.blocked" => ("No internet", "Bez internetu"),
        "fake.clip" => ("Cannot read what I copy", "Nie czyta schowka"),
        "fake.contacts" => ("Empty contacts", "Puste kontakty"),
        "fake.files" => ("Its own empty storage", "Własna pusta pamięć"),
        "freeze.apps" => ("Frozen until opened", "Zamrożona do otwarcia"),
        "apps.apart_not" => ("Isolate from other apps", "Odizoluj od innych aplikacji"),
        "apps.lock" => ("Locked", "Zablokowana"),
        "home.hidden" => ("Hidden", "Ukryta"),
        "home.secret" => ("Hidden behind the lock", "Ukryta za blokadą"),
        "apps.full_for" => ("No black bars", "Bez czarnych pasków"),
        "root.hide" => ("Root hidden from it", "Ukryty przed nią root"),
        _ => return None,
    }))
}

/// Hints that speak of many, said of one.
fn about_hint(key: &str) -> Option<&'static str> {
    Some(say(match key {
        "apps.apart_not" => ("It does not learn which other apps you have", "Nie dowie się, jakie masz inne aplikacje"),
        "apps.veil" => ("They say only whose they are; a tap and your finger, face or PIN shows them for a moment", "Mówią tylko, czyje są; dotknięcie i palec, twarz lub PIN pokazuje je na chwilę"),
        "fake.clip" => ("You still paste into it from the row above Leafy's keyboard", "Nadal wkleisz do niej tekst z paska nad klawiaturą Leafy"),
        "apps.lock" => ("Opens to your finger, face or the phone's PIN", "Otwiera ją palec, twarz lub PIN telefonu"),
        "home.hidden" => ("Not in the drawer, to keep it tidy", "Nie ma jej w szufladzie, żeby było czysto"),
        "home.secret" => ("Gone from the home screen, search and recent apps; two fingers spread there show it", "Znika z ekranu głównego, wyszukiwania i ostatnich; pokaże ją rozsunięcie dwóch palców"),
        "apps.full_for" => ("Fills the whole screen when opened anew", "Wypełni cały ekran po ponownym otwarciu"),
        "apps.font" => ("In place of its own. Not for a bank or games", "Zamiast jej własnej. Nie dla banku i gier"),
        "apps.dark" => ("While the phone is dark", "Gdy telefon jest ciemny"),
        "apps.glass" => ("See-through, in the system's colours. Not for a bank", "Przezroczysta, w kolorach systemu. Nie dla banku"),
        _ => return None,
    }))
}
