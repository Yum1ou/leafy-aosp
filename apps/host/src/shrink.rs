//! Films and pictures made small enough to be sent.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{self, Hits, Line};
use crate::pocket::{self, l, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::sync::Arc;
use std::time::Instant;

struct Source {
    name: String,
    size: i64,
    film: bool,
    w: i64,
    h: i64,
    ms: i64,
    face: Option<Arc<Image>>,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Pick,
    Size(usize),
    Own,
    Tall(usize),
    Quiet,
    Go,
    Stop,
    Share,
    Keep,
    Again,
}

enum State {
    Ready,
    /// Percent, and which try it is.
    Going(i32, i32),
    Done(i64),
    Trouble,
}

const SIZES: [i64; 5] = [8, 10, 25, 50, 100];
const TALL: [i32; 4] = [0, 1080, 720, 480];

pub struct Shrink {
    from: Option<Source>,
    size: usize,
    own: Line,
    tall: usize,
    quiet: bool,
    state: State,
    kept: bool,
    note: Option<(String, Instant)>,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
}

impl Shrink {
    pub fn new() -> Shrink {
        Shrink { from: None, size: 1, own: Line::new("", l("Other size", "Inny rozmiar"), g::EDIT), tall: 0, quiet: false, state: State::Ready, kept: false, note: None, hits: Hits::new(), pressed: None }
    }

    fn load(&mut self) {
        let about = sys::part("about", "");
        let f: Vec<&str> = about.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v: &&str| v.parse().ok()).unwrap_or(0i64);
        self.state = State::Ready;
        self.from = (f.len() > 4).then(|| Source { name: f[0].into(), size: n(1), film: n(2) == 1, w: n(3), h: n(4), ms: n(5), face: sys::part_image("face", "").map(Arc::new) });
        if self.from.is_none() {
            self.state = State::Trouble;
        }
    }

    /// Megabytes it may take.
    fn most(&self) -> f64 {
        let own: f64 = self.own.text().replace(',', ".").parse().unwrap_or(0.0);
        if self.size < SIZES.len() { SIZES[self.size] as f64 } else { own }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Pick => drop(sys::part("pick", "")),
            Hit::Size(i) => {
                self.size = i;
                self.own.focused = false;
                sys::call_bool("setKeyboard", false);
            }
            Hit::Own => {
                self.size = SIZES.len();
                sys::call_bool("setKeyboard", true);
            }
            Hit::Tall(i) => self.tall = i,
            Hit::Quiet => self.quiet = !self.quiet,
            Hit::Go => {
                let most = self.most();
                if most < 0.05 {
                    return self.note = Some((l("Give the size in MB", "Podaj rozmiar w MB").into(), Instant::now()));
                }
                sys::call_bool("setKeyboard", false);
                self.own.focused = false;
                self.kept = false;
                self.state = State::Going(0, 0);
                sys::part("go", &format!("{} {} {}", (most * 1e6) as i64, TALL[self.tall], self.quiet as i32));
            }
            Hit::Stop => {
                sys::part("stop", "");
                self.state = State::Ready;
            }
            Hit::Share => drop(sys::part("share", "")),
            Hit::Keep => {
                self.kept = !sys::part("keep", "").is_empty();
                self.note = Some((if self.kept { l("In the gallery", "W galerii") } else { l("Could not be saved", "Nie udało się zapisać") }.into(), Instant::now()));
            }
            Hit::Again => self.state = State::Ready,
        }
    }
}

impl App for Shrink {
    fn app_id(&self) -> &'static str {
        "leafy-shrink"
    }
    fn title(&self) -> String {
        l("Shrinker", "Zmniejszacz").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let mut page = area;
        let tools: &[(char, Hit)] = if self.from.is_some() { &[(g::FOLDER, Hit::Pick)] } else { &[] };
        pocket::head(ui, &mut self.hits, &mut page, l("Shrinker", "Zmniejszacz"), None, tools);
        let page = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h);
        let Some(from) = &self.from else {
            let t = if matches!(self.state, State::Trouble) { l("This file cannot be opened", "Nie da się otworzyć tego pliku") } else { l("Films and pictures small enough to send", "Filmy i zdjęcia na tyle małe, by je wysłać") };
            let r = pocket::empty(ui, page, g::COMPRESS, t, l("Choose a file", "Wybierz plik"));
            self.hits.add(r, Hit::Pick);
            return;
        };
        let card = Rect::new(page.x, page.y, page.w, (page.h * 0.42).min(340.0 * s));
        let round = ui.theme.r(26.0) * s;
        ui::pane(ui.scene, ui.theme, card, Corners::uniform(round), ui.theme.card());
        if let Some(p) = &from.face {
            let room = Rect::new(card.x + 8.0 * s, card.y + 8.0 * s, card.w - 16.0 * s, card.h - 76.0 * s);
            let k = (room.w / p.width as f32).min(room.h / p.height as f32);
            let (w, h) = (p.width as f32 * k, p.height as f32 * k);
            ui.scene.push_image(Rect::new(room.x + (room.w - w) * 0.5, room.y + (room.h - h) * 0.5, w, h), (round - 8.0 * s).max(0.0), p.clone());
        }
        let line = Rect::new(card.x, card.bottom() - 64.0 * s, card.w, 60.0 * s);
        let mut under = format!("{} · {}×{}", pocket::size(from.size), from.w, from.h);
        if from.film {
            under += &format!(" · {}", kit::clock(from.ms as f64 / 1000.0));
        }
        pocket::two(ui, line, card.x + 20.0 * s, card.right() - 20.0 * s, &from.name, &under, c.on_surface, true, card);
        let film = from.film;
        let was = from.size;
        let mut y = card.bottom() + 20.0 * s;
        let button = Rect::new(page.x, area.bottom() - 74.0 * s, page.w, 56.0 * s);
        match self.state {
            State::Ready | State::Trouble => {
                let names: Vec<String> = SIZES.iter().map(|m| format!("{m} MB")).collect();
                let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
                y = kit::chips(ui, &mut self.hits, "size", page, y, l("At most", "Najwyżej"), &names, Some(self.size), Hit::Size);
                let r = Rect::new(page.x, y, 210.0 * s, 48.0 * s);
                self.own.paint(ui, "own", r);
                ui::label(ui, "MB", BOLD, 15.0, r.right() + 12.0 * s, r.y + r.h * 0.5, c.on_surface_variant, page);
                self.hits.add(r, Hit::Own);
                y = r.bottom() + 18.0 * s;
                y = kit::chips(ui, &mut self.hits, "tall", page, y, l("Shorter side", "Krótszy bok"), &[l("By itself", "Sam dobierze"), "1080", "720", "480"], Some(self.tall), Hit::Tall);
                if film {
                    let r = kit::chip(ui, "quiet", page.x, y, l("Without sound", "Bez dźwięku"), self.quiet);
                    self.hits.add(r, Hit::Quiet);
                    y = r.bottom() + 14.0 * s;
                }
                if matches!(self.state, State::Trouble) {
                    ui::label(ui, l("It did not work with this file", "Z tym plikiem się nie udało"), BOLD, 14.0, page.x + 4.0 * s, y + 8.0 * s, c.error, page);
                }
                ui::pill_button(ui, "go", button, Some(g::COMPRESS), l("Shrink", "Zmniejsz"), true);
                self.hits.add(button, Hit::Go);
            }
            State::Going(p, round) => {
                let t = if round > 0 { l("Once more, a little smaller", "Jeszcze raz, trochę mniejszy") } else { l("Shrinking", "Zmniejszanie") };
                ui::label_centered(ui, &format!("{p}%"), BOLD, 46.0, Rect::new(page.x, y + 10.0 * s, page.w, 60.0 * s), c.on_surface);
                ui::label_centered(ui, t, REGULAR, 15.0, Rect::new(page.x, y + 74.0 * s, page.w, 22.0 * s), c.on_surface_variant);
                let f = ui.fx.mix("bar", p as f32 / 100.0);
                kit::bar(ui, Rect::new(page.x, y + 116.0 * s, page.w, 10.0 * s), f, c.primary);
                ui::pill_button(ui, "stop", button, None, l("Stop", "Przerwij"), false);
                self.hits.add(button, Hit::Stop);
            }
            State::Done(size) => {
                ui::label_centered(ui, &pocket::size(size), BOLD, 46.0, Rect::new(page.x, y + 10.0 * s, page.w, 60.0 * s), c.primary);
                let t = if size < was { format!("{} {}%", l("Smaller by", "Mniejsze o"), 100 - size * 100 / was.max(1)) } else { l("It was small already", "Było już małe").into() };
                ui::label_centered(ui, &t, REGULAR, 15.0, Rect::new(page.x, y + 74.0 * s, page.w, 22.0 * s), c.on_surface_variant);
                let r = Rect::new(page.x + page.w * 0.5 - 90.0 * s, y + 112.0 * s, 180.0 * s, 44.0 * s);
                ui::pill_button(ui, "again", r, None, l("Another size", "Inny rozmiar"), false);
                self.hits.add(r, Hit::Again);
                let w = (button.w - 8.0 * s) * 0.5;
                let (a, b) = (Rect::new(button.x, button.y, w, button.h), Rect::new(button.x + w + 8.0 * s, button.y, w, button.h));
                if !self.kept {
                    ui::pill_button(ui, "keep", a, Some(g::DOWNLOAD), l("Save", "Zapisz"), false);
                    self.hits.add(a, Hit::Keep);
                }
                let b = if self.kept { button } else { b };
                ui::pill_button(ui, "share", b, Some(g::SHARE), l("Share", "Udostępnij"), true);
                self.hits.add(b, Hit::Share);
            }
        }
        pocket::note(ui, area, &mut self.note);
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.pressed == Some(Hit::Own) {
                    self.own.press(cx, *x, *y);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if was.is_some() && was == self.hits.at(*x, *y) {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => match self.state {
                State::Going(..) => self.act(Hit::Stop),
                State::Done(_) => self.state = State::Ready,
                _ => {}
            },
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) => self.act(Hit::Go),
            Ev::Key(k) => drop(self.own.key(cx, k)),
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.note.is_some()
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        let going = matches!(self.state, State::Going(..));
        match verb {
            "open" => self.load(),
            "at" if going => {
                let f: Vec<i32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
                if f.len() > 1 {
                    self.state = State::Going(f[0], f[1]);
                }
            }
            "done" if going => self.state = State::Done(arg.parse().unwrap_or(0)),
            "trouble" => self.state = State::Trouble,
            _ => {}
        }
    }
}
