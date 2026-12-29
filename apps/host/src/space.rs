//! What takes the room: every folder as a square as large as it is, and what
//! can go without a loss.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{Hits, Scroll};
use crate::over;
use crate::pocket::{self, l, plural, Answer, Ask, Later, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::Corners;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
struct Node {
    name: String,
    size: u64,
    /// Empty for a file.
    inside: Vec<Node>,
    dir: bool,
}

/// One kind of what can go.
struct Junk {
    sign: char,
    name: &'static str,
    under: &'static str,
    files: Vec<PathBuf>,
    size: u64,
    on: bool,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Back,
    Tab(usize),
    Into(usize),
    Menu(usize),
    Kind(usize),
    Clean,
    Look(usize),
}

#[derive(Clone, Debug)]
enum Act {
    Bin(PathBuf),
    Open(PathBuf),
    Clean,
    Stay,
}

pub struct Space {
    read: Later<(Node, Vec<Junk>)>,
    root: Node,
    at: Vec<usize>,
    junk: Vec<Junk>,
    tab: usize,
    clean: Later<(usize, u64)>,
    free: (u64, u64),
    scroll: Scroll,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
    note: Option<(String, Instant)>,
}

fn walk(dir: &Path, depth: usize) -> Node {
    let mut n = Node { name: dir.file_name().unwrap_or_default().to_string_lossy().into_owned(), dir: true, ..Default::default() };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        let one = if m.is_dir() && depth < 40 { walk(&e.path(), depth + 1) } else { Node { name: e.file_name().to_string_lossy().into_owned(), size: m.len(), ..Default::default() } };
        n.size += one.size;
        n.inside.push(one);
    }
    n.inside.sort_by(|a, b| b.size.cmp(&a.size));
    n
}

/// Files with the same contents as another; the oldest of them stays.
fn twins(all: &[(PathBuf, u64, SystemTime)]) -> Vec<(PathBuf, u64)> {
    let mut by: HashMap<u64, Vec<&(PathBuf, u64, SystemTime)>> = HashMap::new();
    for f in all.iter().filter(|f| f.1 > 50_000) {
        by.entry(f.1).or_default().push(f);
    }
    let mut out = Vec::new();
    for (size, group) in by.into_iter().filter(|g| g.1.len() > 1) {
        let mut seen: Vec<&(PathBuf, u64, SystemTime)> = Vec::new();
        let mut group = group;
        group.sort_by_key(|f| (f.2, f.0.as_os_str().len()));
        for f in group {
            if seen.iter().any(|s| same(&s.0, &f.0)) {
                out.push((f.0.clone(), size));
            } else {
                seen.push(f);
            }
        }
    }
    out
}

/// Every byte is compared: a file is deleted on the strength of this.
fn same(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let Ok(n) = a.read(&mut x) else { return false };
        if n == 0 {
            return b.read(&mut y).is_ok_and(|m| m == 0);
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

fn junk(home: &Path, installed: &[String]) -> Vec<Junk> {
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut empty: Vec<PathBuf> = Vec::new();
    // `true` when nothing at all is inside.
    fn go(dir: &Path, top: bool, files: &mut Vec<(PathBuf, u64, SystemTime)>, empty: &mut Vec<PathBuf>) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        let mut none = true;
        let at = empty.len();
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else {
                none = false;
                continue;
            };
            if m.is_dir() {
                // Apps' own places are theirs.
                let own = top && (e.file_name() == "Android" || e.file_name().to_string_lossy().starts_with(".Trash-"));
                none &= !own && go(&e.path(), false, files, empty);
            } else {
                none = false;
                files.push((e.path(), m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
        }
        if none && !top {
            // Only the outermost of empty ones in one another.
            empty.truncate(at);
            empty.push(dir.to_path_buf());
        }
        none
    }
    go(home, true, &mut files, &mut empty);
    // The usual ones of Android come back by themselves: left alone.
    let usual = ["DCIM", "Pictures", "Movies", "Music", "Download", "Documents", "Podcasts", "Ringtones", "Alarms", "Notifications", "Audiobooks", "Recordings"];
    empty.retain(|p| !(p.parent() == Some(home) && usual.iter().any(|u| p.file_name().is_some_and(|n| n == *u))));
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let within = |p: &Path, name: &str| p.components().any(|c| c.as_os_str() == name);
    let old = |t: &SystemTime, days: u64| t.elapsed().is_ok_and(|e| e > Duration::from_secs(days * 86_400));
    let bin = leafy_core::fsio::home_trash();
    let mut out = Vec::new();
    let mut taken: std::collections::HashSet<PathBuf> = Default::default();
    let mut add = |sign, name, under, all: Vec<(PathBuf, u64)>, on, taken: &mut std::collections::HashSet<PathBuf>| {
        let all: Vec<_> = all.into_iter().filter(|f| taken.insert(f.0.clone())).collect();
        if !all.is_empty() {
            out.push(Junk { sign, name, under, size: all.iter().map(|f| f.1).sum(), files: all.into_iter().map(|f| f.0).collect(), on });
        }
    };
    let pick = |f: &dyn Fn(&(PathBuf, u64, SystemTime)) -> bool| -> Vec<(PathBuf, u64)> { files.iter().filter(|x| f(x)).map(|x| (x.0.clone(), x.1)).collect() };
    add(g::DELETE, l("The bin", "Kosz"), l("What was deleted before", "To, co już usunięto"), trash_files(&bin), true, &mut taken);
    add(g::REFRESH, l("Leftovers of downloads and work", "Resztki po pobieraniu i pracy"), l("Unfinished, temporary and log files", "Pliki niedokończone, tymczasowe i dzienniki"), pick(&|f| matches!(ext(&f.0).as_str(), "tmp" | "temp" | "crdownload" | "part" | "partial" | "log" | "dmp") && old(&f.2, 2) || f.1 > 0 && within(&f.0, ".thumbnails") || within(&f.0, "LOST.DIR")), true, &mut taken);
    let mut left = Vec::new();
    for d in ["media", "data", "obb"] {
        for e in std::fs::read_dir(home.join("Android").join(d)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // A list that could not be had would make everything a leftover.
            if name.contains('.') && !name.starts_with('.') && installed.len() > 20 && !installed.contains(&name) {
                left.push((e.path(), leafy_core::fsio::size_of(&e.path())));
            }
        }
    }
    add(g::APPS, l("Left by removed apps", "Po usuniętych aplikacjach"), l("Folders of apps that are gone", "Foldery aplikacji, których już nie ma"), left, true, &mut taken);
    add(g::ANDROID, l("Installers", "Instalatory"), l("APK files; the apps themselves stay", "Pliki APK; same aplikacje zostają"), pick(&|f| matches!(ext(&f.0).as_str(), "apk" | "apks" | "xapk" | "apkm")), false, &mut taken);
    add(g::CONTENT_COPY, l("Copies", "Kopie"), l("The same file twice; the older one stays", "Ten sam plik dwa razy; starszy zostaje"), twins(&files.iter().filter(|f| !f.0.starts_with(&bin)).cloned().collect::<Vec<_>>()), false, &mut taken);
    add(g::DOWNLOAD, l("Old downloads", "Stare pobrane"), l("Untouched for three months", "Nieruszane od trzech miesięcy"), pick(&|f| f.0.starts_with(home.join("Download")) && old(&f.2, 90)), false, &mut taken);
    add(g::FOLDER, l("Empty folders", "Puste foldery"), l("Nothing is in them", "Nic w nich nie ma"), empty.into_iter().map(|p| (p, 0)).collect(), true, &mut taken);
    out
}

fn trash_files(bin: &Path) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(bin.join("files")).or_else(|_| std::fs::read_dir(bin)).into_iter().flatten().flatten().map(|e| (e.path(), leafy_core::fsio::size_of(&e.path()))).collect()
}

fn look() -> (Node, Vec<Junk>) {
    let home = leafy_core::paths::home();
    let installed: Vec<String> = sys::ask("installed", "").unwrap_or_default().lines().map(str::to_string).collect();
    (walk(&home, 0), junk(&home, &installed))
}

/// Squares as large as the sizes, in a rectangle, none of them too thin.
fn squares(sizes: &[u64], area: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().map(|s| *s as f64).sum();
    if total <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return Vec::new();
    }
    let k = area.w as f64 * area.h as f64 / total;
    let mut out = Vec::new();
    let mut room = area;
    let mut from = 0;
    while from < sizes.len() {
        let short = room.w.min(room.h) as f64;
        if short < 1.0 {
            break;
        }
        // As many in a row as make it better, not one more.
        let worst = |n: usize| {
            let sum: f64 = sizes[from..from + n].iter().map(|s| *s as f64 * k).sum();
            let (big, small) = (sizes[from] as f64 * k, (sizes[from + n - 1] as f64 * k).max(1e-9));
            (short * short * big / (sum * sum)).max(sum * sum / (short * short * small))
        };
        let mut n = 1;
        while from + n < sizes.len() && worst(n + 1) <= worst(n) {
            n += 1;
        }
        let sum: f64 = sizes[from..from + n].iter().map(|s| *s as f64 * k).sum();
        let thick = (sum / short) as f32;
        let mut at = 0.0f32;
        for s in &sizes[from..from + n] {
            let len = (*s as f64 * k / thick.max(1e-6) as f64) as f32;
            out.push(if room.w >= room.h { Rect::new(room.x, room.y + at, thick, len) } else { Rect::new(room.x + at, room.y, len, thick) });
            at += len;
        }
        if room.w >= room.h {
            (room.x, room.w) = (room.x + thick, room.w - thick);
        } else {
            (room.y, room.h) = (room.y + thick, room.h - thick);
        }
        from += n;
    }
    out
}

impl Space {
    pub fn new(tab: usize) -> Space {
        let mut s = Space { read: Later::default(), root: Node::default(), at: Vec::new(), junk: Vec::new(), tab, clean: Later::default(), free: (0, 0), scroll: Scroll::default(), hits: Hits::new(), pressed: None, ask: None, note: None };
        s.again();
        s
    }

    fn again(&mut self) {
        let v: Vec<u64> = sys::ask("room", "").unwrap_or_default().split(' ').filter_map(|n| n.parse().ok()).collect();
        if v.len() > 1 {
            self.free = (v[0], v[1]);
        }
        self.read.start(look);
    }

    fn node(&self) -> &Node {
        let mut n = &self.root;
        for i in &self.at {
            match n.inside.get(*i) {
                Some(x) => n = x,
                None => break,
            }
        }
        n
    }

    fn path(&self) -> PathBuf {
        let mut p = leafy_core::paths::home();
        let mut n = &self.root;
        for i in &self.at {
            let Some(x) = n.inside.get(*i) else { break };
            p.push(&x.name);
            n = x;
        }
        p
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Back => {
                if self.tab == 0 && self.at.pop().is_some() {
                    self.scroll = Scroll::default();
                } else {
                    over::go("");
                }
            }
            Hit::Tab(i) => {
                self.tab = i;
                self.scroll = Scroll::default();
            }
            Hit::Into(i) => {
                if self.node().inside.get(i).is_some_and(|n| n.dir && !n.inside.is_empty()) {
                    self.at.push(i);
                    self.scroll = Scroll::default();
                } else {
                    self.act(Hit::Menu(i));
                }
            }
            Hit::Menu(i) => {
                let Some(n) = self.node().inside.get(i) else { return };
                let p = self.path().join(&n.name);
                let mut rows = vec![(g::DELETE, l("Into the bin", "Do kosza").to_string(), Act::Bin(p.clone()))];
                if !n.dir {
                    rows.insert(0, (g::OPEN_IN_NEW, l("Open", "Otwórz").into(), Act::Open(p)));
                }
                self.ask = Some(Ask::new(n.name.clone(), pocket::size(n.size as i64), rows));
            }
            Hit::Kind(i) => self.junk[i].on = !self.junk[i].on,
            Hit::Look(i) => {
                let j = &self.junk[i];
                let home = leafy_core::paths::home();
                let mut t: Vec<String> = j.files.iter().take(7).map(|p| p.strip_prefix(&home).unwrap_or(p).to_string_lossy().into_owned()).collect();
                if j.files.len() > 7 {
                    t.push(format!("+ {}", j.files.len() - 7));
                }
                self.ask = Some(Ask::new(j.name, t.join("\n"), vec![(g::CHECK, "OK".into(), Act::Stay)]));
            }
            Hit::Clean => {
                let n: usize = self.junk.iter().filter(|j| j.on).map(|j| j.files.len()).sum();
                let size: u64 = self.junk.iter().filter(|j| j.on).map(|j| j.size).sum();
                if n > 0 && !self.clean.busy() {
                    self.ask = Some(Ask::new(l("Delete for good?", "Usunąć na zawsze?"), format!("{}, {}", plural(n, l("thing", "rzecz"), l("things", "rzeczy"), l("things", "rzeczy")), pocket::size(size as i64)), vec![(g::DELETE, l("Delete", "Usuń").into(), Act::Clean), (g::CLOSE, l("Leave it", "Zostaw").into(), Act::Stay)]));
                }
            }
        }
    }

    fn done(&mut self, a: Act) {
        match a {
            Act::Stay => {}
            Act::Open(p) => sys::call_text("openThis", &p.to_string_lossy()),
            Act::Bin(p) => {
                self.note = Some((match leafy_core::fsio::trash(&p) {
                    Ok(_) => l("In the bin", "W koszu").into(),
                    Err(e) => e.to_string(),
                }, Instant::now()));
                self.again();
            }
            Act::Clean => {
                let all: Vec<PathBuf> = self.junk.iter().filter(|j| j.on).flat_map(|j| j.files.clone()).collect();
                let bin = leafy_core::fsio::home_trash();
                self.clean.start(move || {
                    let (mut n, mut size) = (0, 0);
                    for p in all {
                        let s = leafy_core::fsio::size_of(&p);
                        let r = if p.starts_with(&bin) { leafy_core::fsio::erase_trashed(&p) } else { leafy_core::fsio::remove(&p) };
                        if r.is_ok() {
                            n += 1;
                            size += s;
                            sys::call_text("fresh", &p.to_string_lossy());
                        }
                    }
                    (n, size)
                });
            }
        }
    }

    fn paint_map(&mut self, ui: &mut Ui, list: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let map_h = (list.w * 0.92).min(list.h * 0.52);
        let rows: Vec<(usize, String, u64, bool)> = self.node().inside.iter().enumerate().filter(|(_, n)| n.size > 0).take(300).map(|(i, n)| (i, n.name.clone(), n.size, n.dir)).collect();
        let whole = self.node().size.max(1);
        let (row, gap) = (56.0 * s, 3.0 * s);
        self.scroll.fit(list, map_h + 14.0 * s + rows.len() as f32 * (row + gap) + 20.0 * s);
        let start = ui.scene.cmds.len();
        let map = Rect::new(list.x, list.y - self.scroll.at, list.w, map_h);
        let sizes: Vec<u64> = rows.iter().take(40).map(|r| r.2).collect();
        for (k, r) in squares(&sizes, map).into_iter().enumerate() {
            let r = Rect::new(r.x + 1.5 * s, r.y + 1.5 * s, r.w - 3.0 * s, r.h - 3.0 * s);
            if r.w < 2.0 * s || r.h < 2.0 * s {
                continue;
            }
            let tint = ui::tint(ui.theme, k % 7);
            let bg = c.container_high.with_alpha(1.0).mix(tint, if rows[k].3 { 0.34 } else { 0.16 });
            ui::pane(ui.scene, ui.theme, r, Corners::uniform((14.0 * s).min(r.w.min(r.h) * 0.3)), bg);
            if r.w > 54.0 * s && r.h > 34.0 * s {
                let t = ui::fit(ui, &rows[k].1, BOLD, 13.0, r.w - 18.0 * s);
                ui::label(ui, &t, BOLD, 13.0, r.x + 10.0 * s, r.y + 17.0 * s, c.on_surface, r);
                if r.h > 52.0 * s {
                    ui::label(ui, &pocket::size(rows[k].2 as i64), REGULAR, 12.0, r.x + 10.0 * s, r.y + 35.0 * s, c.on_surface_variant, r);
                }
            }
            self.hits.add_in(r, list, Hit::Into(rows[k].0));
        }
        let n = rows.len();
        for (k, (i, name, size, dir)) in rows.iter().enumerate() {
            let r = Rect::new(list.x, map.bottom() + 14.0 * s + k as f32 * (row + gap), list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let ink = pocket::plate(ui, &format!("s{i}"), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
            ui::icon(ui, Rect::new(r.x + 14.0 * s, r.y, 26.0 * s, r.h - 6.0 * s), if *dir { g::FOLDER } else { g::DESCRIPTION }, 21.0, c.primary);
            let t = pocket::size(*size as i64);
            let w = ui.text.measure(&t, BOLD, 14.0 * s);
            ui::label(ui, &t, BOLD, 14.0, r.right() - w - 16.0 * s, r.y + r.h * 0.5 - 4.0 * s, ink, list);
            let name = ui::fit(ui, name, REGULAR, 15.5, r.w - w - 88.0 * s);
            ui::label(ui, &name, REGULAR, 15.5, r.x + 52.0 * s, r.y + r.h * 0.5 - 4.0 * s, ink, list);
            crate::kit::bar(ui, Rect::new(r.x + 52.0 * s, r.bottom() - 11.0 * s, r.w - 68.0 * s, 4.0 * s), *size as f32 / whole as f32, c.primary);
            self.hits.add_in(r, list, Hit::Into(*i));
        }
        ui::clip_page(ui, start, list);
        self.scroll.bar(ui);
    }

    fn paint_junk(&mut self, ui: &mut Ui, list: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        if self.junk.is_empty() {
            pocket::empty(ui, list, g::CHECK, l("Nothing to clean", "Nie ma czego sprzątać"), "");
            return;
        }
        let list = Rect::new(list.x, list.y, list.w, list.h - 76.0 * s);
        let (row, gap, n) = (74.0 * s, 3.0 * s, self.junk.len());
        self.scroll.fit(list, n as f32 * (row + gap) + 10.0 * s);
        let start = ui.scene.cmds.len();
        for i in 0..n {
            let r = Rect::new(list.x, list.y + i as f32 * (row + gap) - self.scroll.at, list.w, row);
            let ink = pocket::plate(ui, &format!("j{i}"), r, ui::row_corners(i, n, ui.theme.r(22.0) * s, 5.0 * s), false);
            let j = &self.junk[i];
            ui::icon(ui, Rect::new(r.x + 16.0 * s, r.y, 26.0 * s, r.h), j.sign, 22.0, c.primary);
            let t = format!("{} · {}", if j.size > 0 { pocket::size(j.size as i64) } else { j.files.len().to_string() }, j.under);
            pocket::two(ui, r, r.x + 58.0 * s, r.right() - 62.0 * s, j.name, &t, ink, false, list);
            let b = Rect::new(r.right() - 46.0 * s, r.y + r.h * 0.5 - 13.0 * s, 26.0 * s, 26.0 * s);
            ui::checkbox(ui, &format!("jc{i}"), b, j.on);
            self.hits.add_in(r, list, Hit::Look(i));
            self.hits.add_in(Rect::new(r.right() - 66.0 * s, r.y, 66.0 * s, r.h), list, Hit::Kind(i));
        }
        ui::clip_page(ui, start, list);
        let size: u64 = self.junk.iter().filter(|j| j.on).map(|j| j.size).sum();
        let r = Rect::new(list.x, list.bottom() + 10.0 * s, list.w, 56.0 * s);
        ui::pill_button(ui, "clean", r, Some(g::DELETE), &if self.clean.busy() { l("Cleaning…", "Sprzątanie…").to_string() } else { format!("{} {}", l("Clean", "Wyczyść"), pocket::size(size as i64)) }, true);
        self.hits.add(r, Hit::Clean);
    }
}

impl App for Space {
    fn app_id(&self) -> &'static str {
        "leafy-files"
    }
    fn title(&self) -> String {
        l("Storage", "Pamięć").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let title = if self.at.is_empty() || self.tab == 1 { l("Storage", "Pamięć").to_string() } else { self.node().name.clone() };
        pocket::head(ui, &mut self.hits, &mut area, &title, Some(Hit::Back), &[]);
        if self.free.1 > 0 {
            let r = Rect::new(area.x + (PAD + 6.0) * s, area.y, area.w - 2.0 * (PAD + 6.0) * s, 30.0 * s);
            let t = format!("{} {} {}", pocket::size(self.free.0 as i64), l("free of", "wolne z"), pocket::size(self.free.1 as i64));
            ui::label(ui, &t, REGULAR, 13.5, r.x, r.y + 7.0 * s, c.on_surface_variant, area);
            crate::kit::bar(ui, Rect::new(r.x, r.y + 20.0 * s, r.w, 7.0 * s), 1.0 - self.free.0 as f32 / self.free.1 as f32, c.primary);
            area = Rect::new(area.x, area.y + 40.0 * s, area.w, area.h - 40.0 * s);
        }
        let tabs = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, 46.0 * s);
        for (i, r) in ui::segmented(ui, "tab", tabs, &[(l("What takes it", "Co zajmuje"), g::FOLDER), (l("Clean", "Sprzątanie"), g::DELETE)], self.tab).into_iter().enumerate() {
            self.hits.add(r, Hit::Tab(i));
        }
        let list = Rect::new(tabs.x, tabs.bottom() + 12.0 * s, tabs.w, area.bottom() - tabs.bottom() - 12.0 * s);
        if self.root.inside.is_empty() && self.read.busy() {
            pocket::empty(ui, list, g::SEARCH, l("Counting…", "Liczenie…"), "");
        } else if self.tab == 0 {
            self.paint_map(ui, list);
        } else {
            self.paint_junk(ui, list);
        }
        pocket::note(ui, area, &mut self.note);
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, _: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => self.ask = None,
                Answer::This(a) => {
                    self.ask = None;
                    self.done(a);
                }
            }
            return;
        }
        if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => self.pressed = self.hits.at(*x, *y),
            Ev::Down { x, y, .. } => {
                if let Some(Hit::Into(i)) = self.hits.at(*x, *y) {
                    self.act(Hit::Menu(i));
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.act(Hit::Back),
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.note.is_some() || self.ask.as_ref().is_some_and(Ask::moving)
    }
    fn holds_menu(&self) -> bool {
        true
    }
    fn wakeup(&self) -> Option<Duration> {
        (self.read.busy() || self.clean.busy()).then(|| Duration::from_millis(100))
    }
    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some((root, junk)) = self.read.take() {
            (self.root, self.junk) = (root, junk);
            new = true;
        }
        if let Some((n, size)) = self.clean.take() {
            self.note = Some((format!("{} {} ({})", l("Freed", "Zwolniono"), pocket::size(size as i64), n), Instant::now()));
            self.again();
            new = true;
        }
        new || self.animating()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_fill_the_room_by_size() {
        let r = squares(&[60, 30, 10], Rect::new(0.0, 0.0, 100.0, 100.0));
        let a: Vec<f32> = r.iter().map(|r| (r.w * r.h).round()).collect();
        assert_eq!(a, [6000.0, 3000.0, 1000.0]);
        assert!(r.iter().all(|r| r.right() <= 100.1 && r.bottom() <= 100.1));
    }

    #[test]
    fn only_true_copies_are_twins() {
        let d = std::env::temp_dir().join(format!("leafy-twins-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut b = vec![7u8; 60_000];
        std::fs::write(d.join("a"), &b).unwrap();
        std::fs::write(d.join("b"), &b).unwrap();
        b[59_999] = 1;
        std::fs::write(d.join("c"), &b).unwrap();
        let t = SystemTime::UNIX_EPOCH;
        let all: Vec<_> = ["a", "b", "c"].iter().enumerate().map(|(i, n)| (d.join(n), 60_000, t + Duration::from_secs(i as u64))).collect();
        assert_eq!(twins(&all), vec![(d.join("b"), 60_000)]);
        std::fs::remove_dir_all(d).unwrap();
    }
}
