//! Whole looks of the lock screen, side by side as cards: the wallpaper, its
//! clock and effect together. One touched is put on; the last card adds one.

use super::*;
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug)]
pub enum LookHit {
    /// The row of cards, dragged or touched.
    Row,
    Drop,
    Change,
}

/// What belongs to a look besides its picture.
const KEYS: [&str; 16] = ["lock.clock", "lock.clock_size", "lock.clock_wide", "lock.clock_high", "lock.clock_x", "lock.clock_y", "lock.clock_turn", "lock.depth", "lock.date", "lock.align", "lock.song", "lock.song_align", "lock.clock_glass", "wall.effect", "wall.amount", "wall.speed"];

#[derive(Clone, Debug, PartialEq)]
struct One {
    id: String,
    set: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Looks {
    all: Vec<One>,
    at: usize,
    shown: f32,
    step: f32,
    drag: Option<Strip>,
    sure: bool,
    /// The clock's page opens when the card is on.
    edit: bool,
    /// Being taken or put on; the settings follow the picture.
    busy: Option<(One, bool, std::sync::mpsc::Receiver<bool>)>,
    pics: std::collections::HashMap<String, Option<Arc<leafy_render::png::Image>>>,
    coming: Vec<(String, std::sync::mpsc::Receiver<Option<leafy_render::png::Image>>)>,
}

fn parse(text: &str) -> Vec<One> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let id = p.next().filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric()))?.to_string();
            let set = p.filter_map(|s| s.split_once('=')).filter(|s| KEYS.contains(&s.0)).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Some(One { id, set })
        })
        .collect()
}

fn write(all: &[One]) -> String {
    all.iter().map(|o| format!("{}{}\n", o.id, o.set.iter().map(|(k, v)| format!("\t{k}={v}")).collect::<String>())).collect()
}

impl Looks {
    pub fn busy(&self) -> bool {
        self.busy.is_some() || !self.coming.is_empty()
    }
    pub fn dragged(&self) -> bool {
        self.drag.is_some()
    }
}

impl Settings {
    fn looks_file(&self) -> std::path::PathBuf {
        self.files.join("looks.tsv")
    }

    fn look_now(&self, id: String) -> One {
        One { id, set: KEYS.iter().map(|k| (k.to_string(), self.v.get(k).to_string())).collect() }
    }

    pub fn looks_enter(&mut self) {
        let l = &mut self.looks;
        l.all = parse(&std::fs::read_to_string(self.files.join("looks.tsv")).unwrap_or_default());
        l.pics.clear();
        l.sure = false;
        // The one being worn is the first card of the very first time.
        if l.all.is_empty() {
            self.look_take();
        }
        let now = self.look_now(String::new()).set;
        let worn = std::fs::read_to_string(self.files.join("look")).unwrap_or_default();
        self.looks.at = self.looks.all.iter().position(|o| o.id == worn.trim()).or_else(|| self.looks.all.iter().position(|o| o.set == now)).unwrap_or(0);
    }

    /// The look of now becomes a card.
    fn look_take(&mut self) {
        if self.looks.busy.is_some() {
            return;
        }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let one = self.look_now(format!("l{ms}"));
        let (id, own) = (one.id.clone(), sys::mine());
        self.looks.busy = Some((one, true, kit::background(move || {
            sys::own(own);
            sys::part("walls", &format!("snap {id}")) == "ok"
        })));
    }

    fn look_wear(&mut self, i: usize) {
        if self.looks.busy.is_some() {
            return;
        }
        let Some(one) = self.looks.all.get(i).cloned() else { return self.look_take() };
        let (id, own) = (one.id.clone(), sys::mine());
        self.looks.busy = Some((one, false, kit::background(move || {
            sys::own(own);
            sys::part("walls", &format!("set 3 look:{id}")) == "ok"
        })));
    }

    pub fn looks_poll(&mut self) -> bool {
        let mut any = false;
        let l = &mut self.looks;
        l.coming.retain(|(k, c)| match c.try_recv() {
            Ok(p) => {
                l.pics.insert(k.clone(), p.map(Arc::new));
                any = true;
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        if let Some(Ok(ok)) = l.busy.as_ref().map(|b| b.2.try_recv()) {
            let (one, new, _) = l.busy.take().unwrap();
            any = true;
            if ok {
                crate::feel::tap();
                let _ = std::fs::write(self.files.join("look"), &one.id);
                if new {
                    l.all.push(one);
                    l.at = l.all.len() - 1;
                    let _ = std::fs::write(self.looks_file(), write(&self.looks.all));
                } else {
                    for (k, v) in &one.set {
                        self.v.set(k, v);
                    }
                    self.save();
                }
            }
            if std::mem::take(&mut self.looks.edit) && ok {
                self.look_edit();
            }
        }
        any
    }

    pub fn look_press(&mut self, hit: LookHit, x: f32) {
        let sure = std::mem::take(&mut self.looks.sure);
        match hit {
            LookHit::Row => self.looks.drag = Some(Strip { start: x, x, from: self.looks.shown, speed: 0.0, at: std::time::Instant::now() }),
            LookHit::Change => {
                // What is changed there is kept in the card that is worn, so this one first.
                let worn = std::fs::read_to_string(self.files.join("look")).unwrap_or_default();
                if self.looks.all.get(self.looks.at).is_some_and(|o| o.id == worn.trim()) {
                    self.look_edit();
                } else if self.looks.busy.is_none() {
                    self.look_wear(self.looks.at);
                    self.looks.edit = true;
                }
            }
            LookHit::Drop if !sure => self.looks.sure = true,
            LookHit::Drop => {
                let i = self.looks.at;
                if i < self.looks.all.len() {
                    let one = self.looks.all.remove(i);
                    sys::part("walls", &format!("drop look:{}", one.id));
                    let _ = std::fs::write(self.looks_file(), write(&self.looks.all));
                    self.looks.at = i.saturating_sub(1);
                }
            }
        }
    }

    fn look_edit(&mut self) {
        self.looks.pics.clear();
        self.enter(Place::Arrange);
    }

    pub fn look_move(&mut self, x: f32) {
        let step = self.looks.step;
        if let Some(d) = &mut self.looks.drag {
            let was = (d.from - (d.x - d.start) / step).round();
            let dt = d.at.elapsed().as_secs_f32().max(0.004);
            d.speed = d.speed * 0.5 + (x - d.x) / dt * 0.5;
            (d.x, d.at) = (x, std::time::Instant::now());
            if (d.from - (d.x - d.start) / step).round() != was {
                crate::feel::step();
            }
        }
    }

    pub fn look_up(&mut self, x: f32, wide: f32) {
        let l = &mut self.looks;
        let Some(d) = l.drag.take() else { return };
        let moved = (x - d.start).abs() > 6.0;
        if !moved {
            let to = (l.shown + (x - wide * 0.5) / l.step).round().max(0.0) as usize;
            if to == l.at {
                return self.look_wear(to);
            }
            l.at = to.min(l.all.len());
            return;
        }
        let speed = if d.at.elapsed().as_millis() < 80 { d.speed } else { 0.0 };
        let to = (d.from - (x - d.start + speed * 0.12) / l.step).round();
        // One card a swipe.
        let from = d.from.round();
        l.at = to.clamp((from - 1.0).max(0.0), (from + 1.0).min(l.all.len() as f32)) as usize;
    }

    pub fn looks_page(&mut self, ui: &mut Ui, area: Rect) {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let full = crate::host::surface();
        let h = full.h * 0.62;
        let w = h * full.w / full.h;
        let top = area.y + (area.h - h) * 0.40;
        let step = w + 22.0 * k;
        let n = self.looks.all.len();
        let at = match self.looks.drag {
            Some(d) => {
                let at = (d.from - (d.x - d.start) / step).clamp(-0.25, n as f32 + 0.25);
                ui.fx.place("looks", at);
                at
            }
            None => ui.fx.mix("looks", self.looks.at as f32),
        };
        (self.looks.shown, self.looks.step) = (at, step);
        self.hits.add(Rect::new(0.0, top - 10.0 * k, full.w, h + 20.0 * k), Hit::Look(LookHit::Row));
        for i in 0..=n {
            let off = i as f32 - at;
            let near = 1.0 - off.abs().min(1.0);
            let z = 0.94 + 0.06 * near;
            let r = ui::scaled(Rect::new(full.w * 0.5 + off * step - w * 0.5, top, w, h), z);
            if r.right() < 0.0 || r.x > full.w {
                continue;
            }
            if i == n {
                ui::pane(ui.scene, ui.theme, r, Corners::uniform(34.0 * k), ui.theme.card());
                ui::icon(ui, Rect::new(r.x, r.y + r.h * 0.5 - 40.0 * k, r.w, 40.0 * k), g::ADD, 34.0, c.primary);
                ui::label_centered(ui, say(("Add the look of now", "Dodaj obecny wygląd")), BOLD, 14.0, Rect::new(r.x, r.y + r.h * 0.5 + 8.0 * k, r.w, 24.0 * k), c.on_surface);
                continue;
            }
            let one = &self.looks.all[i];
            let style = one.set.iter().find(|s| s.0 == "lock.clock").map_or("phone", |s| s.1.as_str());
            let (pw, ph) = (w as u32, h as u32);
            let want = [("wallpic", format!("{pw} {ph} look:{}", one.id)), ("clock", format!("{style} {pw} {} bare", (w * 0.92) as u32))];
            for (part, (verb, arg)) in want.into_iter().enumerate() {
                let key = format!("{verb} {arg}");
                if !self.looks.pics.contains_key(&key) {
                    self.looks.pics.insert(key.clone(), None);
                    let own = sys::mine();
                    self.looks.coming.push((key.clone(), kit::background(move || {
                        sys::own(own);
                        sys::part_image(verb, &arg)
                    })));
                }
                let r = if part == 0 { r } else { Rect::new(r.x, r.y + r.h * 0.04, r.w, r.w * 0.92) };
                match self.looks.pics[&key].clone() {
                    Some(p) => drop(ui.scene.push_image(r, if part == 0 { 34.0 * k } else { 0.0 }, p)),
                    None if part == 0 => ui.scene.push_solid(r, 34.0 * k, ui.theme.card()),
                    None => {}
                }
            }
            leafy_shell::rim(ui.scene, ui.theme, r, Corners::uniform(34.0 * k), 1.0);
        }
        let mid = self.looks.at;
        let effect = self.looks.all.get(mid).and_then(|o| o.set.iter().find(|s| s.0 == "wall.effect")).map(|s| s.1.clone());
        let text = if self.looks.busy.is_some() {
            say(("Just a moment…", "Chwileczkę…")).to_string()
        } else if mid == n {
            String::new()
        } else {
            let name = leafy_schema::find("wall.effect").and_then(|s| if let Kind::Pick(o) = &s.kind { o.iter().find(|o| Some(o.0) == effect.as_deref()).map(|o| say((o.1, o.2))) } else { None });
            let tap = say(("Touch to put it on", "Dotknij, aby założyć"));
            if effect.as_deref().is_none_or(|e| e == "none") { tap.to_string() } else { format!("{}  ·  {tap}", name.unwrap_or("")) }
        };
        ui::label_centered(ui, &text, REGULAR, 14.0, Rect::new(0.0, top + h + 12.0 * k, full.w, 26.0 * k), c.on_surface_variant);
        if mid < n {
            let bw = 150.0 * k;
            let y = top + h + 50.0 * k;
            let (a, b) = (Rect::new(full.w * 0.5 - bw - 4.0 * k, y, bw, 48.0 * k), Rect::new(full.w * 0.5 + 4.0 * k, y, bw, 48.0 * k));
            ui::pill_button(ui, "lookedit", a, None, say(("Edit", "Edytuj")), true);
            ui::pill_button(ui, "lookdrop", b, None, if self.looks.sure { say(("Really?", "Na pewno?")) } else { say(("Remove", "Usuń")) }, false);
            self.hits.add(a, Hit::Look(LookHit::Change));
            self.hits.add(b, Hit::Look(LookHit::Drop));
        }
    }

    /// The worn card gets the new wallpaper.
    pub fn look_snap(&mut self) {
        let worn = std::fs::read_to_string(self.files.join("look")).unwrap_or_default().trim().to_string();
        if parse(&std::fs::read_to_string(self.looks_file()).unwrap_or_default()).iter().any(|o| o.id == worn) {
            let own = sys::mine();
            std::thread::spawn(move || {
                sys::own(own);
                sys::part("walls", &format!("snap {worn}"));
            });
        }
    }

    /// What was changed on the pages belongs to the card that is worn.
    pub fn look_keep(&mut self) {
        let worn = std::fs::read_to_string(self.files.join("look")).unwrap_or_default();
        let now = self.look_now(worn.trim().to_string());
        let mut all = parse(&std::fs::read_to_string(self.looks_file()).unwrap_or_default());
        if let Some(o) = all.iter_mut().find(|o| o.id == now.id) {
            if o.set != now.set {
                *o = now;
                let _ = std::fs::write(self.looks_file(), write(&all));
            }
        }
        self.looks.all = all;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_come_back_as_written() {
        let all = vec![One { id: "l1".into(), set: vec![("lock.clock".into(), "single".into()), ("wall.effect".into(), "snow".into())] }];
        assert_eq!(parse(&write(&all)), all);
        assert!(parse("../x\tlock.clock=ios\n").is_empty());
        assert_eq!(parse("a\troot.hide=x\n")[0].set.len(), 0);
    }
}
