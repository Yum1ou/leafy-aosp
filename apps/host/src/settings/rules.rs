//! Automations: the list of them and the page on which one is put together.

use super::*;
use leafy_schema::rules::{self, Rule, What, Word};

/// Which word of a rule: 0 is the trigger's, then the actions' in order.
type Slot = usize;

#[derive(Clone, PartialEq, Debug)]
pub enum RuleHit {
    New,
    Toggle(usize),
    When(&'static str),
    Todo(&'static str),
    /// Minutes more or less.
    Hour(i32),
    Day(u8),
    Slide(Slot),
    Field(Slot),
    Set(Slot, &'static str),
    Chosen(String),
    Drop,
}

fn days(mask: u8) -> String {
    let names = if polish() { ["pn", "wt", "śr", "cz", "pt", "sb", "nd"] } else { ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] };
    match mask {
        127 => say(("every day", "codziennie")).into(),
        31 => say(("on working days", "w dni robocze")).into(),
        96 => say(("at weekends", "w weekendy")).into(),
        _ => (0..7).filter(|d| mask >> d & 1 == 1).map(|d| names[d]).collect::<Vec<_>>().join(", "),
    }
}

impl Settings {
    pub fn all_rules(&self) -> Vec<Rule> {
        rules::read(self.v.get("auto.rules"))
    }

    fn keep(&mut self, all: &[Rule]) {
        self.set("auto.rules", &rules::write(all));
    }

    /// Change the rule whose page is open.
    fn change(&mut self, save: bool, f: impl FnOnce(&mut Rule)) {
        let mut all = self.all_rules();
        if let Some(r) = self.rule_at().and_then(|i| all.get_mut(i)) {
            f(r);
            self.v.set("auto.rules", &rules::write(&all));
            if save {
                self.save();
            }
        }
    }

    fn rule_at(&self) -> Option<usize> {
        self.stack.iter().rev().find_map(|p| if let Place::Rule(i) = p { Some(*i) } else { None })
    }

    fn app_name(&self, id: &str) -> String {
        self.apps.iter().find(|a| a.id == id).map_or(id, |a| &a.name).to_string()
    }

    fn word_said(&self, what: &What, word: &str) -> String {
        match what.word {
            Word::Time => {
                let (m, d) = rules::time(word);
                format!("{}:{:02}, {}", m / 60, m % 60, days(d))
            }
            Word::App => if word.is_empty() { "…".into() } else { self.app_name(word) },
            Word::Part(..) => format!("{word}%"),
            Word::Switch => say(if word == "on" { ("on", "wł.") } else { ("off", "wył.") }).into(),
            Word::Speed => say(match word { "save" => ("saving", "oszczędny"), "fast" => ("fast", "szybki"), _ => ("balanced", "zrównoważony") }).into(),
            Word::Text(_) => word.into(),
            Word::None => String::new(),
        }
    }

    pub fn rule_said(&self, r: &Rule) -> (String, String) {
        let one = |what: &What, word: &str| {
            let w = self.word_said(what, word);
            if w.is_empty() { say(what.name).to_string() } else { format!("{}: {w}", say(what.name)) }
        };
        let top = rules::trigger(r.when).map_or(String::new(), |t| if t.word == Word::Time { let s = self.word_said(t, &r.word); s[..1].to_uppercase() + &s[1..] } else { one(t, &r.word) });
        let todo: Vec<String> = r.todo.iter().filter_map(|(id, w)| Some(one(rules::action(id)?, w))).collect();
        (top, if todo.is_empty() { say(("Does nothing yet", "Jeszcze nic nie robi")).into() } else { todo.join(" · ") })
    }

    pub fn rule_press(&mut self, cx: &mut Cx, h: RuleHit, x: f32, y: f32) {
        match h {
            RuleHit::New => {
                let mut all = self.all_rules();
                all.push(Rule { on: true, when: "time", word: Word::Time.first(), todo: Vec::new() });
                self.keep(&all);
                self.enter(Place::Rule(all.len() - 1));
            }
            RuleHit::Toggle(i) => {
                let mut all = self.all_rules();
                if let Some(r) = all.get_mut(i) {
                    r.on = !r.on;
                }
                self.keep(&all);
            }
            RuleHit::When(id) => {
                self.words.clear();
                self.change(true, |r| {
                    if r.when != id {
                        (r.when, r.word) = (id, rules::trigger(id).map_or(String::new(), |t| t.word.first()));
                    }
                });
            }
            RuleHit::Todo(id) => {
                self.words.clear();
                self.change(true, |r| match r.todo.iter().position(|t| t.0 == id) {
                    Some(i) => drop(r.todo.remove(i)),
                    None => r.todo.push((id, rules::action(id).map_or(String::new(), |t| t.word.first()))),
                });
            }
            RuleHit::Hour(by) => self.change(true, |r| {
                let (m, d) = rules::time(&r.word);
                r.word = format!("{}/{d}", (m as i32 + by).rem_euclid(1440));
            }),
            RuleHit::Day(bit) => self.change(true, |r| {
                let (m, d) = rules::time(&r.word);
                // A time without a day would never come.
                let d = d ^ 1 << bit;
                r.word = format!("{m}/{}", if d == 0 { 1 << bit } else { d });
            }),
            RuleHit::Slide(_) => {
                let hit = Hit::Rule(h);
                self.held = self.hits.rect(|x| *x == hit).map(|r| (hit, r));
                self.drag(x, y);
            }
            RuleHit::Field(slot) => {
                if let Some(l) = self.words.get_mut(&slot) {
                    l.press(cx, x, y);
                    cx.cursor = Cursor::Text;
                }
            }
            RuleHit::Set(slot, v) => self.change(true, |r| word(r, slot, v.into())),
            RuleHit::Chosen(id) => {
                if let Some(Place::RuleApp(slot)) = self.stack.last().cloned() {
                    self.change(true, |r| word(r, slot, id));
                    self.stack.pop();
                }
            }
            RuleHit::Drop => {
                let mut all = self.all_rules();
                if let Some(i) = self.rule_at().filter(|i| *i < all.len()) {
                    all.remove(i);
                }
                self.stack.pop();
                self.keep(&all);
            }
        }
    }

    pub fn rule_drag(&mut self, slot: Slot, f: f32) {
        self.change(false, |r| {
            let kind = if slot == 0 { rules::trigger(r.when) } else { r.todo.get(slot - 1).and_then(|t| rules::action(t.0)) };
            match kind.map(|k| k.word) {
                Some(Word::Part(from, to, _)) => word(r, slot, format!("{:.0}", from as f32 + (to - from) as f32 * f)),
                Some(Word::Time) => {
                    let (_, d) = rules::time(&r.word);
                    r.word = format!("{}/{d}", ((f * 1435.0 / 5.0).round() * 5.0) as u32);
                }
                _ => {}
            }
        });
    }

    /// Typed words count when their field is left.
    pub fn rule_blur(&mut self) {
        let typed: Vec<(Slot, String)> = self.words.iter_mut().filter(|(_, l)| l.focused).map(|(s, l)| { l.focused = false; (*s, l.text().to_string()) }).collect();
        for (slot, text) in typed {
            self.change(true, |r| word(r, slot, rules::clean(&text)));
        }
    }

    pub fn rules_page(&mut self, ui: &mut Ui, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let all = self.all_rules();
        if all.is_empty() {
            for line in wrap(ui, say(("For example: headphones in, then play music. Or: at 22:00, then dark theme and do not disturb.", "Na przykład: podłączasz słuchawki, gra muzyka. Albo: o 22:00 ciemny motyw i nie przeszkadzać.")), 14.0, area.w - 24.0 * k) {
                ui::label(ui, &line, REGULAR, 14.0, area.x + 12.0 * k, y + 12.0 * k, ui.theme.roles.on_surface_variant, clip);
                y += 21.0 * k;
            }
            y += 14.0 * k;
        }
        let n = all.len();
        let mut inner = Hits::new();
        let rows = all.iter().map(|r| { let (a, b) = self.rule_said(r); (a, b, r.on, Hit::Back) }).collect();
        let top = y;
        std::mem::swap(&mut self.hits, &mut inner);
        y = self.list(ui, rows, area, y, clip);
        std::mem::swap(&mut self.hits, &mut inner);
        for i in 0..n {
            let r = Rect::new(area.x, top + i as f32 * 69.0 * k, area.w, 66.0 * k);
            // The row opens it, its switch only switches.
            self.hits.add_in(Rect::new(r.x, r.y, r.w - 84.0 * k, r.h), clip, Hit::Open(Place::Rule(i)));
            self.hits.add_in(Rect::new(r.right() - 84.0 * k, r.y, 84.0 * k, r.h), clip, Hit::Rule(RuleHit::Toggle(i)));
        }
        let b = Rect::new(area.x, y + 8.0 * k, area.w, 50.0 * k);
        ui::pill_button(ui, "newrule", b, Some(glyph::PLUS), say(("New automation", "Nowa automatyzacja")), true);
        self.hits.add_in(b, clip, Hit::Rule(RuleHit::New));
        b.bottom() + 8.0 * k
    }

    /// What the thing in `slot` has to know; how tall it came out.
    fn word_row(&mut self, ui: &mut Ui, slot: Slot, what: &What, value: &str, area: Rect, y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let title = if slot == 0 { String::new() } else { say(what.name).to_string() };
        let lead = if slot == 0 { 0.0 } else { 26.0 * k };
        if slot > 0 && what.word != Word::None {
            ui::label(ui, &title, BOLD, 14.0, area.x, y + 12.0 * k, c.on_surface, clip);
        }
        let y = y + lead;
        let mut inner = Hits::new();
        let chips_at = Rect::new(area.x, clip.y, area.w, clip.h);
        let end = match what.word {
            Word::None => y - lead,
            Word::Time => {
                let (m, d) = rules::time(value);
                let text = format!("{}:{:02}", m / 60, m % 60);
                let w = kit::text_width(ui, &text, BOLD, 34.0);
                ui::label(ui, &text, BOLD, 34.0, area.x + (area.w - w) * 0.5, y + 24.0 * k, c.on_surface, clip);
                for (i, (sign, by, x)) in [(glyph::MINUS, -1, area.x), (glyph::PLUS, 1, area.right() - 44.0 * k)].into_iter().enumerate() {
                    let b = Rect::new(x, y + 2.0 * k, 44.0 * k, 44.0 * k);
                    ui::icon_button(ui, &format!("hour{i}"), b, sign, false, true);
                    self.hits.add_in(b, clip, Hit::Rule(RuleHit::Hour(by)));
                }
                let track = Rect::new(area.x, y + 58.0 * k, area.w, 18.0 * k);
                leafy_shell::widgets::slider(ui.scene, track, m as f32 / 1435.0, ui.theme, k);
                self.hits.add_in(Rect::new(track.x, track.y - 10.0 * k, track.w, track.h + 20.0 * k), clip, Hit::Rule(RuleHit::Slide(slot)));
                let names = if polish() { ["P", "W", "Ś", "C", "P", "S", "N"] } else { ["M", "T", "W", "T", "F", "S", "S"] };
                let step = area.w / 7.0;
                for (i, n) in names.iter().enumerate() {
                    let on = ui.fx.mix(&format!("day{i}"), (d >> i & 1) as f32);
                    let b = Rect::new(area.x + step * i as f32 + (step - 36.0 * k) * 0.5, y + 92.0 * k, 36.0 * k, 36.0 * k);
                    ui::pane(ui.scene, ui.theme, b, Corners::uniform(b.w * (0.5 - 0.18 * on)), c.container_highest.mix(c.primary, on));
                    ui::label_centered(ui, n, BOLD, 14.0, b, c.on_surface.mix(c.on_primary, on));
                    self.hits.add_in(b, clip, Hit::Rule(RuleHit::Day(i as u8)));
                }
                y + 140.0 * k
            }
            Word::App => {
                let b = Rect::new(area.x, y, area.w, 46.0 * k);
                let name = if value.is_empty() { say(("Choose an app", "Wybierz aplikację")).to_string() } else { self.app_name(value) };
                ui::pill_button(ui, &format!("app{slot}"), b, None, &name, value.is_empty());
                self.hits.add_in(b, clip, Hit::Open(Place::RuleApp(slot)));
                y + 56.0 * k
            }
            Word::Part(from, to, _) => {
                let v = value.parse().unwrap_or(from as f32);
                let text = format!("{v:.0}%");
                let w = kit::text_width(ui, &text, BOLD, 14.0);
                let at = if slot == 0 { y + 10.0 * k } else { y - 14.0 * k };
                ui::label(ui, &text, BOLD, 14.0, area.right() - w, at, c.primary, clip);
                let track = Rect::new(area.x, at + 16.0 * k, area.w, 18.0 * k);
                leafy_shell::widgets::slider(ui.scene, track, (v - from as f32) / (to - from) as f32, ui.theme, k);
                self.hits.add_in(Rect::new(track.x, track.y - 6.0 * k, track.w, track.h + 16.0 * k), clip, Hit::Rule(RuleHit::Slide(slot)));
                track.bottom() + 16.0 * k
            }
            Word::Text(hint) => {
                let l = self.words.entry(slot).or_insert_with(|| Line::new(value, say(hint), glyph::PENCIL));
                let r = Rect::new(area.x, y, area.w, 46.0 * k);
                l.paint(ui, &format!("word{slot}"), r);
                self.hits.add_in(r, clip, Hit::Rule(RuleHit::Field(slot)));
                y + 56.0 * k
            }
            Word::Switch | Word::Speed => {
                let all: &[(&'static str, Both)] = if what.word == Word::Switch { &[("on", ("Turn on", "Włącz")), ("off", ("Turn off", "Wyłącz"))] } else { &[("save", ("Saving", "Oszczędny")), ("normal", ("Balanced", "Zrównoważony")), ("fast", ("Fast", "Szybki"))] };
                let names: Vec<&str> = all.iter().map(|a| say(a.1)).collect();
                let end = kit::chips(ui, &mut inner, &format!("w{slot}"), chips_at, y, "", &names, all.iter().position(|a| a.0 == value), |i| Hit::Rule(RuleHit::Set(slot, all[i].0)));
                end
            }
        };
        self.hits.extend_in(inner, clip);
        end
    }

    pub fn rule_page(&mut self, ui: &mut Ui, i: usize, area: Rect, mut y: f32, clip: Rect) -> f32 {
        let k = ui.scale;
        let Some(rule) = self.all_rules().into_iter().nth(i) else { return y };
        let c = ui.theme.roles.clone();
        let inner = Rect::new(area.x + 18.0 * k, area.y, area.w - 36.0 * k, area.h);
        for part in 0..2 {
            ui::label(ui, say([("When", "Kiedy"), ("Do", "Zrób")][part]), BOLD, 13.5, area.x + 20.0 * k, y + 12.0 * k, c.primary, clip);
            y += 30.0 * k;
            // The card goes behind what is painted later: its height is known from the last time.
            let tall = ui.fx.mix(&format!("rule{part}"), self.rule_tall[part]);
            if tall > 0.0 {
                ui::pane(ui.scene, ui.theme, Rect::new(area.x, y, area.w, tall * k), Corners::uniform(24.0 * k), ui.theme.card());
            }
            let top = y;
            y += 16.0 * k;
            let list: &'static [What] = if part == 0 { &rules::WHEN } else { &rules::DO };
            // Many at once may be done, one thing starts it.
            let (mut x, right) = (inner.x, inner.right());
            for (j, w) in list.iter().enumerate() {
                let name = say(w.name);
                let wide = kit::text_width(ui, name, BOLD, 13.0) + 24.0 * k;
                if x > inner.x && x + wide > right {
                    (x, y) = (inner.x, y + 38.0 * k);
                }
                let on = if part == 0 { rule.when == w.id } else { rule.todo.iter().any(|t| t.0 == w.id) };
                if y + 32.0 * k > clip.y && y < clip.bottom() {
                    let r = kit::chip(ui, &format!("rule{part}:{j}"), x, y, name, on);
                    self.hits.add_in(r, clip, Hit::Rule(if part == 0 { RuleHit::When(w.id) } else { RuleHit::Todo(w.id) }));
                }
                x += wide + 6.0 * k;
            }
            y += 46.0 * k;
            if part == 0 {
                if let Some(w) = rules::trigger(rule.when) {
                    y = self.word_row(ui, 0, w, &rule.word, inner, y + 4.0 * k, clip);
                }
            } else {
                for (j, (id, v)) in rule.todo.iter().enumerate() {
                    if let Some(w) = rules::action(id) {
                        y = self.word_row(ui, j + 1, w, v, inner, y + 4.0 * k, clip);
                    }
                }
            }
            y += 4.0 * k;
            self.rule_tall[part] = (y - top) / k;
            y += 14.0 * k;
        }
        let b = Rect::new(area.x, y, area.w, 50.0 * k);
        ui::pill_button(ui, "droprule", b, Some(glyph::TRASH), say(("Delete this automation", "Usuń automatyzację")), false);
        self.hits.add_in(b, clip, Hit::Rule(RuleHit::Drop));
        b.bottom() + 8.0 * k
    }
}

fn word(r: &mut Rule, slot: Slot, v: String) {
    if slot == 0 {
        r.word = v;
    } else if let Some(t) = r.todo.get_mut(slot - 1) {
        t.1 = v;
    }
}
