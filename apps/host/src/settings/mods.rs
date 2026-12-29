//! Modules in one place: Xposed's, with the apps they work in and a way to
//! their own pages (their icons are kept off the home screen), and root's.

use super::*;

#[derive(Clone, PartialEq, Debug)]
pub enum ModHit {
    Xposed(usize),
    Root(usize),
    /// Into and out of what a module works in.
    Scope(String, String),
    Icon(String),
    Open(String),
    /// Take a root module out, or keep it after all.
    Drop(usize),
    Uninstall(String),
    Install,
    Tab(usize),
}

pub struct Module {
    id: String,
    name: String,
    by: String,
    on: bool,
    about: String,
    going: bool,
}

#[derive(Default)]
pub struct Xposed {
    id: String,
    name: String,
    about: String,
    version: String,
    /// The apps it asks for, and those it was given.
    wants: Vec<String>,
    scope: Vec<String>,
    icon: bool,
    page: bool,
    on: bool,
}

#[derive(Default)]
pub struct Mods {
    /// Root's modules, Xposed's, or root itself.
    pub tab: usize,
    pub root: Vec<Module>,
    pub xposed: Vec<Xposed>,
    /// What came of putting one in.
    said: String,
    stamps: Vec<Option<std::time::SystemTime>>,
}

impl Xposed {
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Mods {
    pub fn name(&self, id: &str) -> String {
        self.xposed.iter().find(|m| m.id == id).map(|m| &m.name).or_else(|| self.root.iter().find(|m| m.id == id).map(|m| &m.name)).cloned().unwrap_or_default()
    }
}

/// Parts of LeafyAOSP itself.
const OURS: [&str; 3] = ["zygisksu", "zygisk_vector", "hybrid_mount"];

impl Settings {
    pub(super) fn mods_enter(&mut self) {
        self.ask("do.modules");
        sys::call("listApps");
        self.mods_read();
    }

    pub(super) fn mods_poll(&mut self) -> bool {
        let stamps: Vec<_> = ["xposed.tsv", "vector.tsv", "modules.tsv", "module.log", "apps.tsv"].iter().map(|f| std::fs::metadata(self.files.join(f)).and_then(|m| m.modified()).ok()).collect();
        if stamps == self.mods.stamps {
            return false;
        }
        let log = self.mods.stamps.len() > 3 && self.mods.stamps[3] != stamps[3];
        self.mods.stamps = stamps;
        if log {
            let text = self.mods_file("module.log");
            let (ok, said) = text.split_once('\n').unwrap_or(("0", ""));
            let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty() && !l.contains("***")).unwrap_or("").to_string();
            self.mods.said = if ok == "1" { say(("Installed. It works after a restart.", "Zainstalowany. Zadziała po ponownym uruchomieniu.")).into() } else { format!("{} {last}", say(("Not installed:", "Nie zainstalowano:"))) };
        }
        self.mods_read();
        true
    }

    fn mods_file(&self, name: &str) -> String {
        std::fs::read_to_string(self.files.join(name)).unwrap_or_default()
    }

    pub(super) fn mods_read(&mut self) {
        self.read_apps();
        self.mods.root = self
            .mods_file("modules.tsv")
            .lines()
            .filter_map(|l| {
                let p: Vec<&str> = l.split('\t').collect();
                let &[id, name, by, on, about, going] = p.as_slice() else { return None };
                Some(Module { id: id.into(), name: name.into(), by: by.into(), on: on == "1", about: about.into(), going: going == "1" })
            })
            .collect();
        let vector = self.mods_file("vector.tsv");
        let words = |t: &str| t.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
        self.mods.xposed = self
            .mods_file("xposed.tsv")
            .lines()
            .filter_map(|l| {
                let p: Vec<&str> = l.split('\t').collect();
                let &[id, name, about, version, wants, icon, page] = p.as_slice() else { return None };
                let now: Option<Vec<&str>> = vector.lines().map(|l| l.split('\t').collect::<Vec<_>>()).find(|v| v.len() == 3 && v[0] == id);
                let (on, scope) = now.map_or((false, Vec::new()), |v| (v[1] == "1", words(v[2])));
                Some(Xposed { id: id.into(), name: name.into(), about: about.into(), version: version.into(), wants: words(wants), scope, icon: icon == "1", page: page == "1", on })
            })
            .collect();
        self.mods.xposed.sort_by_key(|m| plain(&m.name));
    }

    pub(super) fn mods_press(&mut self, h: ModHit) {
        match h {
            ModHit::Xposed(i) => {
                let Some(m) = self.mods.xposed.get_mut(i) else { return };
                m.on = !m.on;
                // The first time it gets the apps it asks for.
                let word = if m.on && m.scope.is_empty() && !m.wants.is_empty() {
                    m.scope = m.wants.clone();
                    format!("scope {} {}", m.id, m.wants.join(","))
                } else {
                    format!("xposed {} {}", if m.on { "on" } else { "off" }, m.id)
                };
                self.ask(&word);
            }
            ModHit::Scope(id, app) => {
                let Some(m) = self.mods.xposed.iter_mut().find(|m| m.id == id) else { return };
                match m.scope.iter().position(|a| *a == app) {
                    Some(i) => drop(m.scope.remove(i)),
                    None => m.scope.push(app),
                }
                m.on = true;
                let word = format!("scope {id} {}", if m.scope.is_empty() { "-".into() } else { m.scope.join(",") });
                self.ask(&word);
            }
            ModHit::Icon(id) => {
                let mut all: Vec<String> = self.v.list("root.icons").map(str::to_string).collect();
                match all.iter().position(|a| *a == id) {
                    Some(i) => drop(all.remove(i)),
                    None => all.push(id),
                }
                self.set("root.icons", &all.join(","));
            }
            ModHit::Open(id) => sys::call_text("openModule", &id),
            ModHit::Uninstall(id) => sys::call_text("uninstall", &id),
            ModHit::Root(i) => {
                if let Some(m) = self.mods.root.get_mut(i) {
                    m.on = !m.on;
                    let word = format!("module {} {}", if m.on { "on" } else { "off" }, m.id);
                    self.ask(&word);
                }
            }
            ModHit::Drop(i) => {
                if let Some(m) = self.mods.root.get_mut(i) {
                    m.going = !m.going;
                    let word = format!("module {} {}", if m.going { "drop" } else { "keep" }, m.id);
                    self.ask(&word);
                }
            }
            ModHit::Tab(i) => self.mods.tab = i,
            ModHit::Install => {
                self.mods.said.clear();
                sys::call("module");
            }
        }
    }

    fn mods_title(ui: &mut Ui, area: Rect, y: f32, t: &str, clip: Rect) -> f32 {
        let k = ui.scale;
        let ink = ui.theme.roles.primary;
        ui::label(ui, t, BOLD, 14.0, area.x + 8.0 * k, y + 14.0 * k, ink, clip);
        y + 32.0 * k
    }

    fn mods_text(ui: &mut Ui, area: Rect, mut y: f32, t: &str, clip: Rect) -> f32 {
        let k = ui.scale;
        let ink = ui.theme.roles.on_surface_variant;
        for line in wrap(ui, t, 13.5, area.w - 16.0 * k) {
            ui::label(ui, &line, REGULAR, 13.5, area.x + 8.0 * k, y + 10.0 * k, ink, clip);
            y += 20.0 * k;
        }
        y
    }

    /// Rows that open a page, with a switch that does not.
    fn mods_rows(&mut self, ui: &mut Ui, rows: Vec<(String, String, bool, Hit, Hit)>, area: Rect, y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let turns: Vec<Hit> = rows.iter().map(|r| r.4.clone()).collect();
        let end = self.list(ui, rows.into_iter().map(|r| (r.0, r.1, r.2, r.3)).collect(), area, y, clip);
        for (i, h) in turns.into_iter().enumerate() {
            self.hits.add_in(Rect::new(area.right() - 88.0 * k, y + i as f32 * 69.0 * k, 88.0 * k, 66.0 * k), clip, h);
        }
        end
    }

    pub(super) fn mods_page(&mut self, ui: &mut Ui, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        if self.mods.tab == 1 {
            if let Some(whole) = leafy_schema::find("root.xposed") {
                y += self.row(ui, whole, area, y, (0, 1), clip) + 14.0 * k;
            }
            if self.mods.xposed.is_empty() {
                return Self::mods_text(ui, area, y, say(("No modules yet. Install one like any app, it will appear here.", "Nie ma jeszcze modułów. Zainstaluj je jak zwykłą aplikację, a pojawią się tutaj.")), clip);
            }
            let rows = self.mods.xposed.iter().enumerate().map(|(i, m)| (m.name.clone(), if m.about.is_empty() { m.id.clone() } else { m.about.clone() }, m.on, Hit::Open(Place::Xposed(m.id.clone())), Hit::Mod(ModHit::Xposed(i)))).collect();
            y = self.mods_rows(ui, rows, area, y, clip) + 8.0 * k;
            return Self::mods_text(ui, area, y, say(("A change works once the apps of the module start anew.", "Zmiana zadziała po ponownym otwarciu aplikacji, w których działa moduł.")), clip) + 12.0 * k;
        }
        let rows = self.mods.root.iter().enumerate().map(|(i, m)| (m.name.clone(), if m.going { say(("Goes away at the restart", "Zniknie po ponownym uruchomieniu")).into() } else { m.by.clone() }, m.on && !m.going, Hit::Open(Place::Root(m.id.clone())), Hit::Mod(ModHit::Root(i)))).collect();
        y = self.mods_rows(ui, rows, area, y, clip) + 8.0 * k;
        let b = Rect::new(area.x, y, area.w, 52.0 * k);
        ui::pill_button(ui, "modinstall", b, Some(g::ADD), say(("Install from a zip", "Zainstaluj z pliku zip")), false);
        self.hits.add_in(b, clip, Hit::Mod(ModHit::Install));
        y = b.bottom() + 12.0 * k;
        if !self.mods.said.is_empty() {
            let t = self.mods.said.clone();
            y = Self::mods_text(ui, area, y, &t, clip) + 6.0 * k;
        }
        Self::mods_text(ui, area, y, say(("Changes work after a restart.", "Zmiany działają po ponownym uruchomieniu.")), clip) + 12.0 * k
    }

    pub(super) fn root_page(&mut self, ui: &mut Ui, id: &str, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let Some(i) = self.mods.root.iter().position(|m| m.id == id) else { return y };
        let m = &self.mods.root[i];
        let (about, by, on, going) = (m.about.clone(), m.by.clone(), m.on, m.going);
        y = Self::mods_text(ui, area, y, &about, clip) + 6.0 * k;
        y = Self::mods_text(ui, area, y, &by, clip) + 12.0 * k;
        y = self.list(ui, vec![(say(("On", "Włączony")).into(), say(("After a restart", "Po ponownym uruchomieniu")).into(), on, Hit::Mod(ModHit::Root(i)))], area, y, clip) + 8.0 * k;
        if OURS.contains(&id) {
            return Self::mods_text(ui, area, y, say(("Part of LeafyAOSP", "Część LeafyAOSP")), clip);
        }
        let b = Rect::new(area.x, y, area.w, 52.0 * k);
        ui::pill_button(ui, "moddrop", b, Some(glyph::TRASH), if going { say(("Keep it after all", "Jednak zostaw")) } else { say(("Remove", "Usuń")) }, false);
        self.hits.add_in(b, clip, Hit::Mod(ModHit::Drop(i)));
        y = b.bottom() + 10.0 * k;
        if going {
            y = Self::mods_text(ui, area, y, say(("Goes away at the restart", "Zniknie po ponownym uruchomieniu")), clip);
        }
        y
    }

    pub(super) fn xposed_page(&mut self, ui: &mut Ui, id: &str, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let Some(i) = self.mods.xposed.iter().position(|m| m.id == id) else { return y };
        let m = &self.mods.xposed[i];
        let (about, version, page, icon, on, wants, scope) = (m.about.clone(), format!("{} · {id}", m.version), m.page, m.icon, m.on, m.wants.clone(), m.scope.clone());
        if !about.is_empty() {
            y = Self::mods_text(ui, area, y, &about, clip) + 4.0 * k;
        }
        y = Self::mods_text(ui, area, y, &version, clip) + 12.0 * k;
        let bin = Rect::new(area.right() - 52.0 * k, y, 52.0 * k, 52.0 * k);
        if page {
            let b = Rect::new(area.x, y, area.w - 60.0 * k, 52.0 * k);
            ui::pill_button(ui, "modopen", b, Some(g::OPEN_IN_NEW), say(("Open", "Otwórz")), true);
            self.hits.add_in(b, clip, Hit::Mod(ModHit::Open(id.into())));
        }
        let bin = if page { bin } else { Rect::new(area.x, y, area.w, 52.0 * k) };
        if page {
            ui::icon_button(ui, "modremove", bin, glyph::TRASH, false, true);
        } else {
            ui::pill_button(ui, "modremove", bin, Some(glyph::TRASH), say(("Remove", "Usuń")), false);
        }
        self.hits.add_in(bin, clip, Hit::Mod(ModHit::Uninstall(id.into())));
        y += 64.0 * k;
        let mut rows = vec![(say(("On", "Włączony")).to_string(), say(("Works in the apps chosen below", "Działa w aplikacjach wybranych niżej")).to_string(), on, Hit::Mod(ModHit::Xposed(i)))];
        if icon {
            let shown = self.v.list("root.icons").any(|a| a == id);
            rows.push((say(("Icon on the home screen", "Ikona na ekranie głównym")).into(), say(("Without it, it opens from here", "Bez niej otworzysz go stąd")).into(), shown, Hit::Mod(ModHit::Icon(id.into()))));
        }
        y = self.list(ui, rows, area, y, clip) + 18.0 * k;
        y = Self::mods_title(ui, area, y, say(("Works in", "Działa w")), clip);
        let bar = Rect::new(area.x, y, area.w, 52.0 * k);
        self.search.paint(ui, "apps", bar);
        self.hits.add_in(bar, clip, Hit::Search);
        y += 62.0 * k;
        let q = plain(self.search.text());
        // Those it asks for first, then the chosen, then all when looked for.
        let mut ids: Vec<(u8, String, String)> = Vec::new();
        let name = |a: &str| if a == "system" { "Android".to_string() } else { self.apps.iter().find(|x| x.id == a).map_or(a.to_string(), |x| x.name.clone()) };
        for a in wants.iter().chain(&scope).map(String::as_str).chain(self.apps.iter().filter(|a| !a.system || !q.is_empty()).map(|a| a.id.as_str())).chain(["system"]) {
            let there = a == "system" || self.apps.iter().any(|x| x.id == a);
            if !there || a == id || ids.iter().any(|x| x.2 == a) {
                continue;
            }
            let n = name(a);
            if q.is_empty() || plain(&format!("{n} {a}")).contains(&q) {
                ids.push((if wants.iter().any(|w| w == a) { 0 } else if scope.iter().any(|w| w == a) { 1 } else { 2 }, n, a.to_string()));
            }
        }
        ids.sort_by_key(|x| (x.0, plain(&x.1)));
        let rows = ids.into_iter().map(|(k, n, a)| {
            let on = scope.contains(&a);
            let under = if k == 0 { format!("{} · {a}", say(("Suggested", "Zalecana"))) } else { a.clone() };
            (n, under, on, Hit::Mod(ModHit::Scope(id.into(), a)))
        });
        let rows = rows.collect();
        self.list(ui, rows, area, y, clip)
    }
}
