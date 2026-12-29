//! A picture's editor: crop, turn, light and colour, drawing, blurring out.
//! What was done is a list; the file is touched only when it is saved.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::Hits;
use crate::over;
use crate::pocket::{self, l, Answer, Ask, Later};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Brush {
    Pen,
    Marker,
    Arrow,
    Frame,
    Blur,
}

#[derive(Clone, PartialEq, Debug)]
struct Mark {
    brush: Brush,
    color: Color,
    /// Of the picture's longer side.
    wide: f32,
    /// 0…1 of the picture as it was.
    at: Vec<(f32, f32)>,
}

#[derive(Clone, PartialEq, Debug)]
struct Work {
    /// Quarter turns to the right, then mirrored.
    turn: u8,
    flip: bool,
    /// left, top, right, bottom of the turned picture.
    crop: [f32; 4],
    /// Light, contrast, colour, warmth, shadows, corners: -1…1.
    tone: [f32; 6],
    marks: Vec<Mark>,
}

impl Default for Work {
    fn default() -> Work {
        Work { turn: 0, flip: false, crop: [0.0, 0.0, 1.0, 1.0], tone: [0.0; 6], marks: Vec::new() }
    }
}

impl Work {
    /// From the picture as it was to how it stands now, and back.
    fn turned(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (x, y) = match self.turn {
            1 => (1.0 - y, x),
            2 => (1.0 - x, 1.0 - y),
            3 => (y, 1.0 - x),
            _ => (x, y),
        };
        (if self.flip { 1.0 - x } else { x }, y)
    }
    fn back(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let x = if self.flip { 1.0 - x } else { x };
        match self.turn {
            1 => (y, 1.0 - x),
            2 => (1.0 - x, 1.0 - y),
            3 => (1.0 - y, x),
            _ => (x, y),
        }
    }
}

fn blend(px: &mut [u8], c: Color, k: f32) {
    for (p, v) in px.iter_mut().zip([c.r, c.g, c.b]) {
        *p = (*p as f32 + (v as f32 - *p as f32) * k + 0.5) as u8;
    }
    px[3] = px[3].max((k * 255.0) as u8);
}

/// Goes over every pixel near the line with how much it is covered.
fn along(w: usize, h: usize, at: &[(f32, f32)], r: f32, mut f: impl FnMut(usize, f32)) {
    let one = [at[0], at[0]];
    let at = if at.len() == 1 { &one[..] } else { at };
    let (mut a, mut b, mut c, mut d) = (f32::MAX, f32::MAX, 0f32, 0f32);
    for p in at {
        (a, b, c, d) = (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1));
    }
    let (x0, y0) = ((a - r - 1.0).max(0.0) as usize, (b - r - 1.0).max(0.0) as usize);
    let (x1, y1) = (((c + r + 2.0).max(0.0) as usize).min(w), ((d + r + 2.0).max(0.0) as usize).min(h));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    // The nearest piece wins, so that a line over itself is not darker.
    let mut near = vec![f32::MAX; bw * bh];
    for p in at.windows(2) {
        let ((ax, ay), (bx, by)) = (p[0], p[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len = (dx * dx + dy * dy).max(1e-6);
        let lo = |a: f32, b: f32, o: usize| ((a.min(b) - r - 1.0).max(o as f32) as usize).max(o);
        let hi = |a: f32, b: f32, m: usize| ((a.max(b) + r + 2.0).max(0.0) as usize).min(m);
        for y in lo(ay, by, y0)..hi(ay, by, y1) {
            for x in lo(ax, bx, x0)..hi(ax, bx, x1) {
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let t = ((px * dx + py * dy) / len).clamp(0.0, 1.0);
                let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
                let n = &mut near[(y - y0) * bw + x - x0];
                *n = n.min(d);
            }
        }
    }
    for y in 0..bh {
        for x in 0..bw {
            let k = (r + 0.5 - near[y * bw + x]).clamp(0.0, 1.0);
            if k > 0.0 {
                f((y + y0) * w + x + x0, k);
            }
        }
    }
}

/// The lines a mark is made of, in pixels.
fn lines(m: &Mark, w: f32, h: f32) -> Vec<Vec<(f32, f32)>> {
    let p: Vec<(f32, f32)> = m.at.iter().map(|p| (p.0 * w, p.1 * h)).collect();
    let (a, b) = (p[0], p[p.len() - 1]);
    match m.brush {
        Brush::Arrow => {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let head = (m.wide * w.max(h) * 4.5).min(len * 0.6);
            let (ux, uy) = (dx / len, dy / len);
            let side = |k: f32| (b.0 - ux * head + uy * head * k, b.1 - uy * head - ux * head * k);
            vec![vec![a, b], vec![side(0.62), b, side(-0.62)]]
        }
        Brush::Frame => vec![vec![a, (b.0, a.1), b, (a.0, b.1), a]],
        _ => vec![p],
    }
}

fn render(src: &Image, work: &Work, whole: bool) -> Image {
    let (w, h) = (src.width as usize, src.height as usize);
    let mut px = src.rgba.clone();
    // Hidden places first: they are of the photo, colours come after.
    for m in work.marks.iter().filter(|m| m.brush == Brush::Blur) {
        // Squares of one colour: unlike a soft blur, nothing can be read back.
        let cell = (w.max(h) / 42).max(6);
        let mut mean: std::collections::HashMap<usize, [u32; 3]> = Default::default();
        let cols = w.div_ceil(cell);
        for line in lines(m, w as f32, h as f32) {
            let mut hit: Vec<(usize, f32)> = Vec::new();
            along(w, h, &line, m.wide * w.max(h) as f32 * 0.5, |i, k| hit.push((i, k)));
            for (i, k) in hit {
                let c = i / w / cell * cols + i % w / cell;
                let v = *mean.entry(c).or_insert_with(|| {
                    let (x0, y0) = (c % cols * cell, c / cols * cell);
                    let (mut sum, mut n) = ([0u32; 3], 0);
                    for y in y0..(y0 + cell).min(h) {
                        for x in x0..(x0 + cell).min(w) {
                            let p = &src.rgba[(y * w + x) * 4..];
                            for j in 0..3 {
                                sum[j] += p[j] as u32;
                            }
                            n += 1;
                        }
                    }
                    sum.map(|v| v / n.max(1))
                });
                blend(&mut px[i * 4..i * 4 + 4], Color::rgb(v[0] as u8, v[1] as u8, v[2] as u8), k);
            }
        }
    }
    let [light, contrast, colour, warm, shadow, corners] = work.tone;
    if work.tone != [0.0; 6] {
        let curve = |v: f32| {
            let v = v + light * 0.35 * (1.0 - (2.0 * v - 1.0).abs() * 0.4);
            let v = v + shadow * 0.45 * (1.0 - v).max(0.0).powi(2) * v.max(0.02).powf(0.5);
            ((v - 0.5) * if contrast >= 0.0 { 1.0 + contrast * 0.9 } else { 1.0 + contrast * 0.6 } + 0.5).clamp(0.0, 1.0)
        };
        let table = |gain: f32| -> Vec<f32> { (0..256).map(|i| curve(i as f32 / 255.0) * 255.0 * gain).collect() };
        let t = [table(1.0 + warm * 0.16), table(1.0 + warm * 0.02), table(1.0 - warm * 0.18)];
        let sat = 1.0 + if colour > 0.0 { colour * 0.9 } else { colour };
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(6);
        let rows = h.div_ceil(threads);
        let t = &t;
        std::thread::scope(|sc| {
            for (n, part) in px.chunks_mut(rows * w * 4).enumerate() {
                sc.spawn(move || {
                    for (i, p) in part.chunks_exact_mut(4).enumerate() {
                        let v = [t[0][p[0] as usize], t[1][p[1] as usize], t[2][p[2] as usize]];
                        let grey = v[0] * 0.299 + v[1] * 0.587 + v[2] * 0.114;
                        let k = if corners == 0.0 {
                            1.0
                        } else {
                            let (dx, dy) = (((i % w) as f32 - cx) / cx, ((i / w + n * rows) as f32 - cy) / cy);
                            let d = ((dx * dx + dy * dy) * 0.5 - 0.15).max(0.0);
                            1.0 - corners * d * 0.9
                        };
                        for j in 0..3 {
                            p[j] = ((grey + (v[j] - grey) * sat) * k + 0.5).clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            }
        });
    }
    for m in work.marks.iter().filter(|m| m.brush != Brush::Blur) {
        let ink = if m.brush == Brush::Marker { 0.42 } else { 1.0 };
        for line in lines(m, w as f32, h as f32) {
            along(w, h, &line, m.wide * w.max(h) as f32 * 0.5, |i, k| blend(&mut px[i * 4..i * 4 + 4], m.color, k * ink));
        }
    }
    // Turned and cut.
    let (tw, th) = if work.turn % 2 == 1 { (h, w) } else { (w, h) };
    let c = if whole { [0.0, 0.0, 1.0, 1.0] } else { work.crop };
    let (x0, y0) = ((c[0] * tw as f32).round() as usize, (c[1] * th as f32).round() as usize);
    let (x1, y1) = (((c[2] * tw as f32).round() as usize).clamp(x0 + 1, tw.max(x0 + 1)), ((c[3] * th as f32).round() as usize).clamp(y0 + 1, th.max(y0 + 1)));
    if (x0, y0, x1, y1) == (0, 0, w, h) && work.turn == 0 && !work.flip {
        return Image { width: src.width, height: src.height, rgba: px };
    }
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for x in x0..x1 {
            let x = if work.flip { tw - 1 - x.min(tw - 1) } else { x.min(tw - 1) };
            let y = y.min(th - 1);
            let (sx, sy) = match work.turn {
                1 => (y, h - 1 - x),
                2 => (w - 1 - x, h - 1 - y),
                3 => (w - 1 - y, x),
                _ => (x, y),
            };
            let i = (sy * w + sx) * 4;
            out.extend_from_slice(&px[i..i + 4]);
        }
    }
    Image { width: (x1 - x0) as u32, height: (y1 - y0) as u32, rgba: out }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Crop,
    Light,
    Draw,
    Hide,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Back,
    Undo,
    Save,
    Share,
    Tab(Tab),
    Turn,
    Flip,
    Shape(usize),
    Tone(usize),
    Slide,
    Look(usize),
    Brush(Brush),
    Color(usize),
    Picture,
}

#[derive(Clone, Debug)]
enum Act {
    Copy,
    Over,
    Leave,
    Stay,
}

const INKS: [(u8, u8, u8); 7] = [(0xf4, 0x43, 0x36), (0xff, 0xc1, 0x07), (0x4c, 0xaf, 0x50), (0x21, 0x96, 0xf3), (0xab, 0x47, 0xbc), (0xff, 0xff, 0xff), (0x11, 0x11, 0x11)];
/// Ready-made looks: names and what they set.
const LOOKS: [(&str, &str, [f32; 6]); 6] = [
    ("As it was", "Bez zmian", [0.0; 6]),
    ("Vivid", "Żywy", [0.05, 0.25, 0.4, 0.05, 0.15, 0.0]),
    ("Warm", "Ciepły", [0.05, 0.1, 0.1, 0.5, 0.1, 0.1]),
    ("Cold", "Zimny", [0.0, 0.15, -0.1, -0.5, 0.05, 0.1]),
    ("Faded", "Wyblakły", [0.12, -0.35, -0.3, 0.12, 0.2, 0.0]),
    ("Grey", "Szary", [0.0, 0.3, -1.0, 0.0, 0.1, 0.25]),
];

pub struct Retouch {
    path: PathBuf,
    /// Close the app after it, not only this page.
    alone: bool,
    src: Later<Option<Image>>,
    small: Option<Arc<Image>>,
    shown: Option<Arc<Image>>,
    /// What `shown` was made of.
    of: Option<(Work, bool)>,
    make: Later<(Work, bool, Image)>,
    work: Work,
    past: Vec<Work>,
    tab: Tab,
    tone: usize,
    brush: Brush,
    ink: usize,
    wide: f32,
    /// Where the picture stands on the screen.
    place: Rect,
    /// The part of the frame held: a mask of its sides, 15 for all of it.
    held: Option<(u8, f32, f32, [f32; 4])>,
    line: Option<Mark>,
    track: Rect,
    sliding: bool,
    shape: usize,
    saving: Later<Result<PathBuf, String>>,
    share: bool,
    note: Option<(String, Instant)>,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

impl Retouch {
    pub fn new(path: &Path, alone: bool) -> Retouch {
        let mut r = Retouch {
            path: path.into(),
            alone,
            src: Later::default(),
            small: None,
            shown: None,
            of: None,
            make: Later::default(),
            work: Work::default(),
            past: Vec::new(),
            tab: Tab::Crop,
            tone: 0,
            brush: Brush::Pen,
            ink: 0,
            wide: 0.012,
            place: Rect::default(),
            held: None,
            line: None,
            track: Rect::default(),
            sliding: false,
            shape: 0,
            saving: Later::default(),
            share: false,
            note: None,
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        let p = r.path.clone();
        r.src.start(move || leafy_render::droid::file(&p, leafy_render::droid::within(1800)).map(|i| i.0));
        r
    }

    fn step(&mut self) {
        if self.past.last() != Some(&self.work) {
            self.past.push(self.work.clone());
        }
    }

    fn whole(&self) -> bool {
        self.tab == Tab::Crop
    }

    /// The size of the turned picture, uncut.
    fn size(&self) -> (f32, f32) {
        let (w, h) = self.small.as_ref().map_or((1.0, 1.0), |i| (i.width as f32, i.height as f32));
        if self.work.turn % 2 == 1 { (h, w) } else { (w, h) }
    }

    fn save(&mut self, over_: bool) {
        if self.saving.busy() {
            return;
        }
        let (path, work) = (self.path.clone(), self.work.clone());
        self.saving.start(move || {
            let src = leafy_render::droid::file(&path, leafy_render::droid::within(7000)).ok_or("read")?.0;
            let out = render(&src, &work, false);
            drop(src);
            let png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
            let dir = path.parent().unwrap_or(Path::new("/"));
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let ext = if png { "png" } else { "jpg" };
            let to = if over_ && path.extension().is_some_and(|e| ["png", "jpg", "jpeg"].iter().any(|x| e.eq_ignore_ascii_case(x))) { path.clone() } else { leafy_core::fsio::free_copy_path(dir, &format!("{name}.{ext}")) };
            let data = leafy_render::droid::write(&out, png, 94).ok_or("write")?;
            leafy_core::fsio::save(&to, &data).map_err(|e| e.to_string())?;
            sys::call_text("fresh", &to.to_string_lossy());
            Ok(to)
        });
    }

    fn leave(&mut self) {
        if self.alone {
            sys::call("leave");
        } else {
            over::go("");
        }
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Back => {
                if self.past.is_empty() || self.saving.busy() {
                    self.leave();
                } else {
                    self.ask = Some(Ask::new(l("Leave without saving?", "Wyjść bez zapisu?"), "", vec![(g::CLOSE, l("Leave", "Wyjdź").into(), Act::Leave), (g::EDIT, l("Stay", "Zostań").into(), Act::Stay)]));
                }
            }
            Hit::Undo => {
                if let Some(w) = self.past.pop() {
                    self.work = w;
                }
            }
            Hit::Save if !self.past.is_empty() => self.ask = Some(Ask::new(l("Save", "Zapisz"), "", vec![(g::CONTENT_COPY, l("As a new picture", "Jako nowy obraz").into(), Act::Copy), (g::SAVE, l("In place of the old one", "W miejsce starego").into(), Act::Over)])),
            Hit::Save => {}
            Hit::Share => {
                if self.past.is_empty() {
                    sys::call_text("shareThis", &self.path.to_string_lossy());
                } else {
                    self.share = true;
                    self.save(false);
                }
            }
            Hit::Tab(t) => {
                self.tab = t;
                self.brush = if t == Tab::Hide { Brush::Blur } else if self.brush == Brush::Blur { Brush::Pen } else { self.brush };
            }
            Hit::Turn => {
                self.step();
                let c = self.work.crop;
                self.work.crop = [1.0 - c[3], c[0], 1.0 - c[1], c[2]];
                // Mirrored ones turn the other way round.
                self.work.turn = (self.work.turn + if self.work.flip { 3 } else { 1 }) % 4;
            }
            Hit::Flip => {
                self.step();
                let c = self.work.crop;
                self.work.crop = [1.0 - c[2], c[1], 1.0 - c[0], c[3]];
                self.work.flip = !self.work.flip;
            }
            Hit::Shape(i) => {
                self.step();
                self.shape = i;
                let (w, h) = self.size();
                if let Some(k) = SHAPES[i].1 {
                    // The largest of that shape in the middle.
                    let k = if k == 0.0 { w / h } else { k };
                    let (cw, ch) = if w / h > k { (h * k / w, 1.0) } else { (1.0, w / k / h) };
                    self.work.crop = [0.5 - cw * 0.5, 0.5 - ch * 0.5, 0.5 + cw * 0.5, 0.5 + ch * 0.5];
                }
            }
            Hit::Tone(i) => self.tone = i,
            Hit::Look(i) => {
                self.step();
                self.work.tone = LOOKS[i].2;
            }
            Hit::Brush(b) => self.brush = b,
            Hit::Color(i) => self.ink = i,
            Hit::Slide | Hit::Picture => {}
        }
    }

    fn in_picture(&self, x: f32, y: f32) -> (f32, f32) {
        let r = self.place;
        let c = if self.whole() { [0.0, 0.0, 1.0, 1.0] } else { self.work.crop };
        (c[0] + (x - r.x) / r.w.max(1.0) * (c[2] - c[0]), c[1] + (y - r.y) / r.h.max(1.0) * (c[3] - c[1]))
    }

    fn slide_to(&mut self, x: f32) {
        let k = ((x - self.track.x) / self.track.w.max(1.0)).clamp(0.0, 1.0);
        if self.tab == Tab::Light {
            let v = k * 2.0 - 1.0;
            self.work.tone[self.tone] = if v.abs() < 0.04 { 0.0 } else { v };
        } else {
            self.wide = 0.003 + k * k * 0.12;
        }
    }

    fn row(&mut self, ui: &mut Ui, area: Rect, id: &str, items: Vec<(String, char, bool, Hit)>) {
        // As many as there are, evenly; words under the signs.
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let w = area.w / items.len() as f32;
        for (i, (text, ch, on, hit)) in items.into_iter().enumerate() {
            let r = Rect::new(area.x + i as f32 * w, area.y, w, area.h);
            let b = Rect::new(r.x + r.w * 0.5 - 26.0 * s, r.y + 2.0 * s, 52.0 * s, 32.0 * s);
            let k = ui.fx.mix(&format!("{id}{i}"), on as u8 as f32);
            ui.scene.push_solid(b, 16.0 * s, c.primary_container.with_alpha(k));
            ui::icon(ui, b, ch, 21.0, if on { c.on_primary_container } else { c.on_surface });
            let t = ui::fit(ui, &text, REGULAR, 11.0, w - 2.0 * s);
            ui::label_centered(ui, &t, if on { BOLD } else { REGULAR }, 11.0, Rect::new(r.x, r.y + 35.0 * s, r.w, 16.0 * s), if on { c.on_surface } else { c.on_surface_variant });
            self.hits.add(r, hit);
        }
    }
}

/// Name, width by height (0: as it was, None: any).
const SHAPES: [(&str, Option<f32>); 6] = [("", None), ("=", Some(0.0)), ("1:1", Some(1.0)), ("4:3", Some(4.0 / 3.0)), ("16:9", Some(16.0 / 9.0)), ("9:16", Some(9.0 / 16.0))];

impl App for Retouch {
    fn app_id(&self) -> &'static str {
        "leafy-gallery"
    }
    fn title(&self) -> String {
        l("Edit", "Edycja").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }
    fn touch_drags(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let undo = !self.past.is_empty();
        let mut tools = vec![(g::SHARE, Hit::Share), (g::CHECK, Hit::Save)];
        if undo {
            tools.insert(0, (g::UNDO, Hit::Undo));
        }
        pocket::head(ui, &mut self.hits, &mut area, if self.saving.busy() { l("Saving…", "Zapisywanie…") } else { l("Edit", "Edycja") }, Some(Hit::Back), &tools);
        let foot = Rect::new(area.x + 8.0 * s, area.bottom() - 60.0 * s, area.w - 16.0 * s, 56.0 * s);
        let more = Rect::new(foot.x, foot.y - 122.0 * s, foot.w, 114.0 * s);
        let room = Rect::new(area.x + 16.0 * s, area.y + 6.0 * s, area.w - 32.0 * s, more.y - area.y - 16.0 * s);
        if let Some(p) = self.shown.clone() {
            // As it will be: the shape of what was asked for last.
            let (mut w, mut h) = self.size();
            if !self.whole() {
                w *= self.work.crop[2] - self.work.crop[0];
                h *= self.work.crop[3] - self.work.crop[1];
            }
            let k = (room.w / w).min(room.h / h);
            let r = Rect::new(room.x + (room.w - w * k) * 0.5, room.y + (room.h - h * k) * 0.5, w * k, h * k);
            self.place = r;
            ui.scene.push_image(r, if self.whole() { 0.0 } else { 6.0 * s }, p);
            self.hits.add(Rect::new(area.x, room.y - 6.0 * s, area.w, room.h + 12.0 * s), Hit::Picture);
            if self.whole() {
                let v = self.work.crop;
                let f = Rect::new(r.x + v[0] * r.w, r.y + v[1] * r.h, (v[2] - v[0]) * r.w, (v[3] - v[1]) * r.h);
                let dark = Color::BLACK.with_alpha(0.55);
                for q in [Rect::new(r.x, r.y, r.w, f.y - r.y), Rect::new(r.x, f.bottom(), r.w, r.bottom() - f.bottom()), Rect::new(r.x, f.y, f.x - r.x, f.h), Rect::new(f.right(), f.y, r.right() - f.right(), f.h)] {
                    if q.w > 0.0 && q.h > 0.0 {
                        ui.scene.push_solid(q, 0.0, dark);
                    }
                }
                let thin = Color::WHITE.with_alpha(if self.held.is_some() { 0.6 } else { 0.25 });
                for i in 1..3 {
                    let k = i as f32 / 3.0;
                    ui.scene.push_solid(Rect::new(f.x + f.w * k, f.y, 1.0 * s, f.h), 0.0, thin);
                    ui.scene.push_solid(Rect::new(f.x, f.y + f.h * k, f.w, 1.0 * s), 0.0, thin);
                }
                let (t, len) = (4.0 * s, 26.0 * s);
                for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let (cx, cy) = (f.x + f.w * x, f.y + f.h * y);
                    let at = |w: f32, h: f32| Rect::new(if x == 0.0 { cx - t * 0.5 } else { cx - w + t * 0.5 }, if y == 0.0 { cy - t * 0.5 } else { cy - h + t * 0.5 }, w, h);
                    ui.scene.push_solid(at(len, t), t * 0.5, Color::WHITE);
                    ui.scene.push_solid(at(t, len), t * 0.5, Color::WHITE);
                }
            }
            // The line being drawn, until it is baked in.
            if let Some(m) = &self.line {
                let cr = self.work.crop;
                let d = m.wide * w.max(h) / if self.whole() { 1.0 } else { 1.0 } * k * self.small.as_ref().map_or(1.0, |i| i.width.max(i.height) as f32) / w.max(h);
                let ink = match m.brush {
                    Brush::Marker => m.color.with_alpha(0.42),
                    Brush::Blur => c.on_surface.with_alpha(0.3),
                    _ => m.color,
                };
                let to = |p: (f32, f32)| {
                    let q = self.work.turned(p);
                    (r.x + (q.0 - cr[0]) / (cr[2] - cr[0]) * r.w, r.y + (q.1 - cr[1]) / (cr[3] - cr[1]) * r.h)
                };
                let start = ui.scene.cmds.len();
                for line in lines(m, 1.0, 1.0) {
                    // (Heads of arrows are made in pixels: here only the shaft.)
                    let pts: Vec<(f32, f32)> = line.into_iter().map(to).collect();
                    let one = [pts[0], pts[0]];
                    for p in if pts.len() == 1 { &one[..] } else { &pts[..] }.windows(2) {
                        let len = ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt();
                        let n = (len / (d * 0.25).max(1.0)).ceil().max(1.0) as usize;
                        for i in 0..=n {
                            let t = i as f32 / n as f32;
                            ui.scene.push_solid(Rect::new(p[0].0 + (p[1].0 - p[0].0) * t - d * 0.5, p[0].1 + (p[1].1 - p[0].1) * t - d * 0.5, d, d), d * 0.5, if ink.a < 255 { ink.with_alpha(ink.a as f32 / 255.0 * 0.25) } else { ink });
                        }
                    }
                    if m.brush == Brush::Arrow {
                        break;
                    }
                }
                ui.scene.clip_from(start, r);
            }
        } else {
            ui::label_centered(ui, if self.src.busy() { l("Opening…", "Otwieranie…") } else { l("This picture cannot be read", "Nie da się odczytać tego obrazu") }, REGULAR, 15.0, room, c.on_surface_variant);
        }
        let one = Rect::new(more.x, more.y, more.w, 54.0 * s);
        let two = Rect::new(more.x + 14.0 * s, more.y + 60.0 * s, more.w - 28.0 * s, 46.0 * s);
        match self.tab {
            Tab::Crop => {
                self.row(ui, one, "c", vec![(l("Turn", "Obróć").into(), g::ROTATE_RIGHT, false, Hit::Turn), (l("Mirror", "Odbij").into(), g::FLIP, false, Hit::Flip)]);
                let names: Vec<(&str, char)> = SHAPES.iter().map(|x| (match x.0 { "" => l("Free", "Wolny"), "=" => l("Same", "Oryg."), n => n }, '\0')).collect();
                for (i, r) in ui::segmented(ui, "shape", two, &names, self.shape).into_iter().enumerate() {
                    self.hits.add(r, Hit::Shape(i));
                }
            }
            Tab::Light => {
                // The looks, then what is behind them.
                let w = (one.w - 5.0 * 6.0 * s) / 6.0;
                for (i, look) in LOOKS.iter().enumerate() {
                    let r = Rect::new(one.x + i as f32 * (w + 6.0 * s), one.y, w, 24.0 * s);
                    let on = self.work.tone == look.2;
                    ui.scene.push_solid(r, 12.0 * s, if on { c.primary } else { c.container_high.with_alpha(0.7) });
                    let t = ui::fit(ui, l(look.0, look.1), REGULAR, 10.5, w - 8.0 * s);
                    ui::label_centered(ui, &t, REGULAR, 10.5, r, if on { c.on_primary } else { c.on_surface });
                    self.hits.add(r, Hit::Look(i));
                }
                let names = [(l("Light", "Światło"), g::LIGHT_MODE), (l("Contrast", "Kontrast"), g::CONTRAST), (l("Colour", "Kolor"), g::PALETTE), (l("Warmth", "Ciepło"), g::THERMOSTAT), (l("Shadows", "Cienie"), g::DARK_MODE), (l("Corners", "Rogi"), g::VIGNETTE)];
                let line = Rect::new(one.x, one.y + 27.0 * s, one.w, 52.0 * s);
                self.row(ui, line, "t", names.iter().enumerate().map(|(i, n)| (n.0.to_string(), n.1, i == self.tone, Hit::Tone(i))).collect());
                let v = self.work.tone[self.tone];
                self.track = Rect::new(two.x, line.bottom() + 6.0 * s, two.w, 24.0 * s);
                leafy_shell::widgets::slider(ui.scene, self.track, v * 0.5 + 0.5, ui.theme, s);
                self.hits.add(Rect::new(self.track.x - 12.0 * s, self.track.y - 6.0 * s, self.track.w + 24.0 * s, 36.0 * s), Hit::Slide);
            }
            Tab::Draw => {
                let b = [(l("Pen", "Pisak"), g::DRAW, Brush::Pen), (l("Marker", "Marker"), g::BRUSH, Brush::Marker), (l("Arrow", "Strzałka"), g::ARROW_FORWARD, Brush::Arrow), (l("Frame", "Ramka"), g::CROP, Brush::Frame)];
                self.row(ui, one, "b", b.iter().map(|x| (x.0.to_string(), x.1, x.2 == self.brush, Hit::Brush(x.2))).collect());
                let d = 30.0 * s;
                for (i, k) in INKS.iter().enumerate() {
                    let r = Rect::new(two.x + i as f32 * (d + 6.0 * s), two.y + 8.0 * s, d, d);
                    if i == self.ink {
                        ui.scene.push_solid(Rect::new(r.x - 3.0 * s, r.y - 3.0 * s, d + 6.0 * s, d + 6.0 * s), d, c.primary);
                    }
                    ui.scene.push_solid(r, d * 0.5, Color::rgb(k.0, k.1, k.2));
                    self.hits.add(Rect::new(r.x - 3.0 * s, two.y, d + 6.0 * s, two.h), Hit::Color(i));
                }
                let x = two.x + 7.0 * (d + 6.0 * s) + 12.0 * s;
                self.track = Rect::new(x, two.y + 11.0 * s, two.right() - x, 24.0 * s);
            }
            Tab::Hide => {
                ui::label_centered(ui, l("Draw over what nobody should see", "Zamaluj to, czego nikt nie ma widzieć"), REGULAR, 14.0, Rect::new(one.x, one.y + 10.0 * s, one.w, 24.0 * s), c.on_surface_variant);
                self.track = Rect::new(two.x + 30.0 * s, two.y + 11.0 * s, two.w - 60.0 * s, 24.0 * s);
            }
        }
        if matches!(self.tab, Tab::Draw | Tab::Hide) {
            leafy_shell::widgets::slider(ui.scene, self.track, ((self.wide - 0.003) / 0.12).max(0.0).sqrt(), ui.theme, s);
            self.hits.add(Rect::new(self.track.x - 8.0 * s, self.track.y - 10.0 * s, self.track.w + 16.0 * s, 44.0 * s), Hit::Slide);
        }
        let tabs = [(l("Crop", "Kadr"), g::CROP, Tab::Crop), (l("Light", "Światło"), g::TUNE, Tab::Light), (l("Draw", "Rysuj"), g::DRAW, Tab::Draw), (l("Hide", "Ukryj"), g::BLUR_ON, Tab::Hide)];
        ui::pane(ui.scene, ui.theme, foot, leafy_render::Corners::uniform(ui.theme.r(24.0) * s), ui.theme.card());
        self.row(ui, Rect::new(foot.x, foot.y + 2.0 * s, foot.w, foot.h - 4.0 * s), "tab", tabs.iter().map(|t| (t.0.to_string(), t.1, t.2 == self.tab, Hit::Tab(t.2))).collect());
        pocket::note(ui, area, &mut self.note);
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
                Answer::This(a) => {
                    self.ask = None;
                    match a {
                        Act::Copy => self.save(false),
                        Act::Over => self.save(true),
                        Act::Leave => self.leave(),
                        Act::Stay => {}
                    }
                }
            }
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                match self.pressed {
                    Some(Hit::Slide) => {
                        if self.tab == Tab::Light {
                            self.step();
                        }
                        self.sliding = true;
                        self.slide_to(*x);
                    }
                    Some(Hit::Picture) if self.tab == Tab::Crop => {
                        let (r, v) = (self.place, self.work.crop);
                        let near = 34.0 * cx.scale;
                        let mut side = 0u8;
                        let (l, t, rr, b) = (r.x + v[0] * r.w, r.y + v[1] * r.h, r.x + v[2] * r.w, r.y + v[3] * r.h);
                        if (x - l).abs() < near && (x - l).abs() <= (x - rr).abs() { side |= 1 } else if (x - rr).abs() < near { side |= 4 }
                        if (y - t).abs() < near && (y - t).abs() <= (y - b).abs() { side |= 2 } else if (y - b).abs() < near { side |= 8 }
                        self.step();
                        self.held = Some((if side == 0 { 15 } else { side }, *x, *y, v));
                    }
                    Some(Hit::Picture) if matches!(self.tab, Tab::Draw | Tab::Hide) && self.small.is_some() => {
                        let p = self.work.back(self.in_picture(*x, *y));
                        let k = INKS[self.ink];
                        self.line = Some(Mark { brush: self.brush, color: Color::rgb(k.0, k.1, k.2), wide: self.wide * match self.brush { Brush::Marker => 2.2, Brush::Blur => 4.5, _ => 1.0 }, at: vec![p] });
                    }
                    _ => {}
                }
            }
            Ev::Move(x, y) => {
                if self.sliding {
                    self.slide_to(*x);
                } else if let Some((side, fx, fy, was)) = self.held {
                    let r = self.place;
                    let (dx, dy) = ((x - fx) / r.w.max(1.0), (y - fy) / r.h.max(1.0));
                    let mut v = was;
                    if side == 15 {
                        let (dx, dy) = (dx.clamp(-v[0], 1.0 - v[2]), dy.clamp(-v[1], 1.0 - v[3]));
                        v = [v[0] + dx, v[1] + dy, v[2] + dx, v[3] + dy];
                    } else {
                        let least = 0.06;
                        if side & 1 != 0 { v[0] = (v[0] + dx).clamp(0.0, v[2] - least) }
                        if side & 4 != 0 { v[2] = (v[2] + dx).clamp(v[0] + least, 1.0) }
                        if side & 2 != 0 { v[1] = (v[1] + dy).clamp(0.0, v[3] - least) }
                        if side & 8 != 0 { v[3] = (v[3] + dy).clamp(v[1] + least, 1.0) }
                        if let Some(k) = SHAPES[self.shape].1 {
                            // The other way follows, from the corner that is not held.
                            let (w, h) = self.size();
                            let k = if k == 0.0 { w / h } else { k } * h / w;
                            let (mut cw, mut ch) = (v[2] - v[0], v[3] - v[1]);
                            if side & 5 != 0 { ch = cw / k } else { cw = ch * k }
                            let fit = (if side & 1 != 0 { v[2] } else { 1.0 - v[0] } / cw).min(if side & 2 != 0 { v[3] } else { 1.0 - v[1] } / ch).min(1.0);
                            (cw, ch) = (cw * fit, ch * fit);
                            if side & 1 != 0 { v[0] = v[2] - cw } else { v[2] = v[0] + cw }
                            if side & 2 != 0 { v[1] = v[3] - ch } else { v[3] = v[1] + ch }
                        }
                    }
                    self.work.crop = v;
                } else if self.line.is_some() {
                    let p = self.work.back(self.in_picture(*x, *y));
                    if let Some(m) = &mut self.line {
                        if matches!(m.brush, Brush::Arrow | Brush::Frame) {
                            m.at.truncate(1);
                        }
                        m.at.push(p);
                    }
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                self.sliding = false;
                if self.held.take().is_some() && self.past.last() == Some(&self.work) {
                    self.past.pop();
                }
                if let Some(m) = self.line.take() {
                    self.step();
                    self.work.marks.push(m);
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Leave => (self.line, self.held, self.sliding) = (None, None, false),
            Ev::Key(k) if k.sym == sym::ESCAPE => self.act(Hit::Back),
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.note.is_some() || self.ask.as_ref().is_some_and(Ask::moving)
    }

    fn wakeup(&self) -> Option<Duration> {
        (self.src.busy() || self.make.busy() || self.saving.busy()).then(|| Duration::from_millis(12))
    }

    fn poll(&mut self) -> bool {
        let mut new = false;
        if let Some(i) = self.src.take() {
            self.small = i.map(Arc::new);
            new = true;
        }
        if let Some((w, whole, i)) = self.make.take() {
            self.shown = Some(Arc::new(i));
            self.of = Some((w, whole));
            new = true;
        }
        // The frame itself does not change the picture under it.
        let mut want = self.work.clone();
        if self.whole() {
            want.crop = Work::default().crop;
        }
        if let (Some(src), false) = (&self.small, self.make.busy()) {
            if self.of.as_ref() != Some(&(want.clone(), self.whole())) {
                let (src, whole) = (src.clone(), self.whole());
                self.make.start(move || {
                    let i = render(&src, &want, whole);
                    (want, whole, i)
                });
            }
        }
        if let Some(r) = self.saving.take() {
            new = true;
            match r {
                Ok(p) if self.share => {
                    self.share = false;
                    sys::call_text("shareThis", &p.to_string_lossy());
                }
                Ok(_) => self.leave(),
                Err(e) => self.note = Some((format!("{}: {e}", l("Not saved", "Nie zapisano")), Instant::now())),
            }
        }
        new || self.animating()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Image {
        // 3 × 2, every pixel its number.
        Image { width: 3, height: 2, rgba: (0..6u8).flat_map(|i| [i * 10, i * 10, i * 10, 255]).collect() }
    }

    #[test]
    fn turning_and_mirroring_move_every_pixel_where_marks_go() {
        for turn in 0..4 {
            for flip in [false, true] {
                let w = Work { turn, flip, ..Default::default() };
                let out = render(&grid(), &w, false);
                for i in 0..6 {
                    let p = ((i % 3) as f32 / 3.0 + 1.0 / 6.0, (i / 3) as f32 / 2.0 + 0.25);
                    let q = w.turned(p);
                    let at = (q.1 * out.height as f32) as usize * out.width as usize + (q.0 * out.width as f32) as usize;
                    assert_eq!(out.rgba[at * 4], i as u8 * 10, "turn {turn} flip {flip}");
                    let b = w.back(q);
                    assert!((b.0 - p.0).abs() < 1e-5 && (b.1 - p.1).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn a_crop_keeps_its_part() {
        let w = Work { crop: [1.0 / 3.0, 0.5, 1.0, 1.0], ..Default::default() };
        let o = render(&grid(), &w, false);
        assert_eq!((o.width, o.height, o.rgba[0], o.rgba[4]), (2, 1, 40, 50));
    }
}
