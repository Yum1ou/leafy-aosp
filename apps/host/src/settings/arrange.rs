//! The lock screen under one's fingers: one moves the clock, the date or the
//! song's title, two make the clock larger and turn it.

use super::*;
use crate::app::{Finger, Tip};
use leafy_render::png::Image;
use std::sync::{mpsc::Receiver, Arc};

#[derive(Clone, PartialEq, Debug)]
pub enum ArrangeHit {
    Step(i32),
    Date,
    Song,
    Glass,
    Depth,
    Reset,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Clock,
    Date,
    Song,
    /// A handle at its edge: the width, the height, or both.
    Edge(bool, bool),
}

#[derive(Default)]
pub struct Arrange {
    fingers: Vec<(i32, f32, f32)>,
    part: Option<Part>,
    /// Where the finger holds the date or the title, and where they are.
    at: (f32, f32),
    /// Size, sideways, up, turn when the fingers came, and since then.
    from: [f32; 6],
    since: (f32, f32),
    /// The middle of the fingers then.
    start: (f32, f32),
    wall: Option<Arc<Image>>,
    wall_coming: Option<Receiver<Option<Image>>>,
    clock: Option<Arc<Image>>,
    edges: [f32; 4],
    /// The one before it, fading away.
    old: Option<(Arc<Image>, std::time::Instant)>,
    clock_of: String,
    clock_coming: Option<Receiver<Option<(Image, [f32; 4])>>>,
    turned: Option<([i32; 3], Arc<Image>)>,
    /// The clock's middle, and the handles: right, below, corner.
    mid: (f32, f32),
    handles: [(f32, f32); 3],
    /// Where the edges are said to be ours.
    ours: String,
    screen: Rect,
    date: Rect,
    song: Rect,
    face: Rect,
}

/// The lock screen as SystemUI last measured it: the clock's view, the date.
struct Place0 {
    clock: Rect,
    date: Rect,
}

fn measured(text: &str, w: f32, h: f32) -> Place0 {
    let n: Vec<f32> = text.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    if n.len() < 10 || n[0] < 1.0 || n[1] < 1.0 || n[4] <= n[2] || n[5] <= n[3] {
        return Place0 { clock: Rect::new(0.0, h * 0.31, w, h * 0.36), date: Rect::new(w * 0.075, h * 0.05, w * 0.4, h * 0.026) };
    }
    let (kx, ky) = (w / n[0], h / n[1]);
    let r = |i: usize| Rect::new(n[i] * kx, n[i + 1] * ky, (n[i + 2] - n[i]) * kx, (n[i + 3] - n[i + 1]) * ky);
    Place0 { clock: r(2), date: r(6) }
}

/// The picture cut around its middle, so that turning keeps it in place.
/// Also where its digits really end, counted from there.
fn cut(i: &Image, mx: f32, my: f32) -> Option<(Image, [f32; 4])> {
    let (w, h) = (i.width as i32, i.height as i32);
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    let mut e = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (n, p) in i.rgba.chunks_exact(4).enumerate() {
        if p[3] > 8 {
            let (x, y) = ((n as i32 % w) as f32 - mx, (n as i32 / w) as f32 - my);
            e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
            dx = dx.max(((n as i32 % w) as f32 - mx).abs() + 2.0);
            dy = dy.max(((n as i32 / w) as f32 - my).abs() + 2.0);
        }
    }
    if dx == 0.0 {
        return None;
    }
    let (cw, ch) = ((dx * 2.0) as i32, (dy * 2.0) as i32);
    let (x0, y0) = ((mx - dx) as i32, (my - dy) as i32);
    let mut rgba = vec![0u8; (cw * ch * 4) as usize];
    for y in 0..ch {
        for x in 0..cw {
            let (sx, sy) = (x + x0, y + y0);
            if sx >= 0 && sy >= 0 && sx < w && sy < h {
                let (s, d) = (((sy * w + sx) * 4) as usize, ((y * cw + x) * 4) as usize);
                rgba[d..d + 4].copy_from_slice(&i.rgba[s..s + 4]);
            }
        }
    }
    Some((Image { width: cw as u32, height: ch as u32, rgba }, e))
}

/// Drawn out and turned about its middle, as large as it then has to be, at
/// most `most` wide.
fn turn(i: &Image, deg: f32, by: (f32, f32), most: f32) -> Image {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (iw, ih) = (i.width as f32, i.height as f32);
    let (w, h) = (iw * by.0, ih * by.1);
    let (tw, th) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
    let k = (tw.max(th) / most).max(1.0);
    let (nw, nh) = ((tw / k).ceil() as i32, (th / k).ceil() as i32);
    let mut rgba = Vec::with_capacity((nw * nh * 4) as usize);
    let at = |x: i32, y: i32, c: usize| -> f32 {
        if x < 0 || y < 0 || x >= i.width as i32 || y >= i.height as i32 { 0.0 } else { i.rgba[((y * i.width as i32 + x) * 4) as usize + c] as f32 }
    };
    for y in 0..nh {
        for x in 0..nw {
            let (px, py) = ((x as f32 + 0.5) * k - tw * 0.5, (y as f32 + 0.5) * k - th * 0.5);
            let (sx, sy) = ((px * cos + py * sin) / by.0 + iw * 0.5 - 0.5, (-px * sin + py * cos) / by.1 + ih * 0.5 - 0.5);
            let (fx, fy) = (sx.floor(), sy.floor());
            let (x0, y0, u, v) = (fx as i32, fy as i32, sx - fx, sy - fy);
            let part = [(x0, y0, (1.0 - u) * (1.0 - v)), (x0 + 1, y0, u * (1.0 - v)), (x0, y0 + 1, (1.0 - u) * v), (x0 + 1, y0 + 1, u * v)];
            let a: f32 = part.iter().map(|p| at(p.0, p.1, 3) * p.2).sum();
            for c in 0..3 {
                // Weighed by how much of it there is, or the edges turn dark.
                let s: f32 = part.iter().map(|p| at(p.0, p.1, c) * at(p.0, p.1, 3) * p.2).sum();
                rgba.push(if a > 0.0 { (s / a) as u8 } else { 0 });
            }
            rgba.push(a as u8);
        }
    }
    Image { width: nw as u32, height: nh as u32, rgba }
}

/// Close to a straight angle it is straight.
fn straight(deg: f32) -> f32 {
    let d = (deg + 180.0).rem_euclid(360.0) - 180.0;
    let near = (d / 90.0).round() * 90.0;
    if (d - near).abs() < 4.0 { near } else { d }.round()
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + by * 2.0, r.h + by * 2.0)
}

fn side(x: f32, w: f32) -> &'static str {
    match x / w {
        t if t < 0.36 => "left",
        t if t > 0.64 => "right",
        _ => "center",
    }
}

impl Arrange {
    pub fn busy(&self) -> bool {
        self.wall_coming.is_some() || self.clock_coming.is_some() || self.old.is_some()
    }

    pub fn poll(&mut self) -> bool {
        let mut any = false;
        if let Some(Ok(p)) = self.wall_coming.as_ref().map(|c| c.try_recv()) {
            (self.wall, self.wall_coming, any) = (p.map(Arc::new), None, true);
        }
        if let Some(Ok(p)) = self.clock_coming.as_ref().map(|c| c.try_recv()) {
            self.old = self.clock.take().map(|c| (c, std::time::Instant::now()));
            (self.clock_coming, self.turned, any) = (None, None, true);
            if let Some((image, edges)) = p {
                (self.clock, self.edges) = (Some(Arc::new(image)), edges);
            }
        }
        any || self.old.is_some()
    }
}

impl Settings {
    fn place(&self) -> [f32; 6] {
        ["lock.clock_size", "lock.clock_x", "lock.clock_y", "lock.clock_turn", "lock.clock_wide", "lock.clock_high"].map(|k| self.v.number(k))
    }

    pub fn arrange_press(&mut self, hit: ArrangeHit) {
        crate::feel::tap();
        let flip = |s: &mut Settings, key: &str| {
            let on = !s.v.on(key);
            s.set(key, if on { "true" } else { "false" });
        };
        match hit {
            ArrangeHit::Step(by) => {
                if let Some(Kind::Pick(o)) = leafy_schema::find("lock.clock").map(|s| &s.kind) {
                    let now = o.iter().position(|o| o.0 == self.v.get("lock.clock")).unwrap_or(0) as i32;
                    let to = (now + by).rem_euclid(o.len() as i32) as usize;
                    self.set("lock.clock", o[to].0);
                }
            }
            ArrangeHit::Date => self.set("lock.date", if self.v.get("lock.date") == "hidden" { "phone" } else { "hidden" }),
            ArrangeHit::Song => self.set("lock.song", if self.v.get("lock.song") == "hidden" { "below" } else { "hidden" }),
            ArrangeHit::Glass => flip(self, "lock.clock_glass"),
            ArrangeHit::Depth => flip(self, "lock.depth"),
            ArrangeHit::Reset => {
                for k in ["lock.clock_size", "lock.clock_x", "lock.clock_y", "lock.clock_turn", "lock.clock_wide", "lock.clock_high", "lock.date", "lock.align", "lock.song_align"] {
                    if let Some(s) = leafy_schema::find(k) {
                        self.v.set(k, s.default);
                    }
                }
                self.save();
                self.look_keep();
            }
        }
    }

    pub fn arrange_finger(&mut self, scale: f32, f: &Finger) {
        let a = &mut self.arrange;
        match f.tip {
            Tip::Down => {
                if a.fingers.is_empty() {
                    let near = |r: Rect| grown(r, 14.0 * scale).contains(f.x, f.y);
                    let hold = a.handles.iter().map(|p| (p.0 - f.x).hypot(p.1 - f.y)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
                    let edge = hold.filter(|h| h.1 < 26.0 * scale).map(|h| [Part::Edge(true, false), Part::Edge(false, true), Part::Edge(true, true)][h.0]);
                    a.part = Some(if let Some(e) = edge { e } else if near(a.date) { Part::Date } else if near(a.song) { Part::Song } else { Part::Clock });
                } else {
                    a.part = Some(Part::Clock);
                }
                a.fingers.push((f.id, f.x, f.y));
                a.at = (f.x, f.y);
            }
            Tip::Move => {
                if let Some(q) = a.fingers.iter_mut().find(|q| q.0 == f.id) {
                    (q.1, q.2) = (f.x, f.y);
                }
                a.at = (f.x, f.y);
                return self.arrange_moved();
            }
            Tip::Up | Tip::Cancel => {
                a.fingers.retain(|q| q.0 != f.id);
                if a.fingers.is_empty() {
                    let part = a.part.take();
                    self.arrange_drop(part);
                    return;
                }
            }
        }
        // Count from here: a finger more or less must not make it jump.
        self.arrange.from = self.place();
        self.arrange.since = self.arrange.hold();
        let p = &self.arrange.fingers;
        let n = p.len() as f32;
        self.arrange.start = (p.iter().map(|q| q.1).sum::<f32>() / n, p.iter().map(|q| q.2).sum::<f32>() / n);
    }

    fn arrange_moved(&mut self) {
        if let Some(Part::Edge(wide, high)) = self.arrange.part {
            return self.arrange_drawn(wide, high);
        }
        let a = &self.arrange;
        if a.part != Some(Part::Clock) || a.screen.w < 1.0 {
            return;
        }
        let (now, was) = (a.hold(), a.since);
        let (w, h) = (a.screen.w, a.screen.h);
        let [size, x, y, deg, ..] = a.from;
        let mid = |p: &[(i32, f32, f32)]| (p.iter().map(|q| q.1).sum::<f32>() / p.len() as f32, p.iter().map(|q| q.2).sum::<f32>() / p.len() as f32);
        let m = mid(&a.fingers);
        let start = self.arrange.start;
        if a.fingers.len() >= 2 && was.0 > 20.0 {
            let s = (size * now.0 / was.0).clamp(0.4, 2.0);
            let t = straight(deg + (now.1 - was.1).to_degrees());
            if t != self.v.number("lock.clock_turn") && t % 90.0 == 0.0 {
                crate::feel::tap();
            }
            self.v.set("lock.clock_size", &format!("{:.2}", s));
            self.v.set("lock.clock_turn", &format!("{t}"));
        }
        let mut to = x + (m.0 - start.0) / w * 100.0;
        if to.abs() < 2.0 {
            if self.v.number("lock.clock_x") != 0.0 {
                crate::feel::tap();
            }
            to = 0.0;
        }
        self.v.set("lock.clock_x", &format!("{:.1}", to.clamp(-50.0, 50.0)));
        self.v.set("lock.clock_y", &format!("{:.1}", (y + (m.1 - start.1) / h * 100.0).clamp(-10.0, 70.0)));
    }

    /// The edge follows the finger; the middle stays.
    fn arrange_drawn(&mut self, wide: bool, high: bool) {
        let a = &self.arrange;
        let (sin, cos) = a.from[3].to_radians().sin_cos();
        let along = |p: (f32, f32)| {
            let (x, y) = (p.0 - a.mid.0, p.1 - a.mid.1);
            (x * cos + y * sin, -x * sin + y * cos)
        };
        let (was, now) = (along(a.start), along(a.at));
        for (key, on, from, was, now, most) in [("lock.clock_wide", wide, a.from[4], was.0, now.0, 2.5), ("lock.clock_high", high, a.from[5], was.1, now.1, 3.0)] {
            if !on || was.abs() < 1.0 {
                continue;
            }
            let mut to = (from * now / was).clamp(0.4, most);
            if (to - 1.0).abs() < 0.03 {
                to = 1.0;
                if self.v.number(key) != 1.0 {
                    crate::feel::tap();
                }
            }
            self.v.set(key, &format!("{to:.3}"));
        }
    }

    fn arrange_drop(&mut self, part: Option<Part>) {
        let a = &self.arrange;
        let (x, y, screen, face) = (a.at.0, a.at.1, a.screen, a.face);
        let over = y < face.y + face.h * 0.5;
        match part {
            Some(Part::Date) => {
                // At the very top it is where the phone puts it.
                let to = if over && y < face.y - screen.h * 0.1 { "phone" } else if over { "above" } else { "below" };
                self.v.set("lock.date", to);
                self.v.set("lock.align", side(x, screen.w));
            }
            Some(Part::Song) => {
                let to = if over { "above" } else if y > face.bottom() + screen.h * 0.1 { "bottom" } else { "below" };
                self.v.set("lock.song", to);
                self.v.set("lock.song_align", side(x, screen.w));
            }
            _ => {}
        }
        crate::feel::tap();
        self.save();
        self.look_keep();
    }

    pub fn arrange_page(&mut self, ui: &mut Ui, area: Rect) {
        let k = ui.scale;
        let c = ui.theme.roles.clone();
        let full = crate::host::surface();
        let (w, h) = (full.w, full.h);
        self.arrange.screen = full;
        let at = measured(&std::fs::read_to_string(self.files.join("where")).unwrap_or_default(), w, h);
        let (pw, ph) = (w as u32, h as u32);
        if self.arrange.wall.is_none() && self.arrange.wall_coming.is_none() {
            let own = sys::mine();
            self.arrange.wall_coming = Some(kit::background(move || {
                sys::own(own);
                sys::part_image("clock", &format!("none {pw} {ph}"))
            }));
        }
        let style = self.v.get("lock.clock").to_string();
        let view = at.clock;
        let own_face = !style.starts_with("phone");
        let place = if own_face { Rect::new(0.0, view.y, w, view.h) } else { view };
        let (mx, my) = (view.x + view.w * 0.5, view.y + view.h * 0.5);
        let want = format!("{style} {pw} {ph} bare {} {} {} {} {} {}", place.x as i32, place.y as i32, place.right() as i32, place.bottom() as i32, self.v.on("lock.clock_glass"), leafy_shell::datetime::DateTime::now().minute);
        if self.arrange.clock_of != want && self.arrange.clock_coming.is_none() {
            self.arrange.clock_of = want.clone();
            let own = sys::mine();
            self.arrange.clock_coming = Some(kit::background(move || {
                sys::own(own);
                sys::part_image("clock", &want).and_then(|i| cut(&i, mx, my))
            }));
        }
        match self.arrange.wall.clone() {
            Some(m) => drop(ui.scene.push_image(full, 0.0, m)),
            None => ui.scene.push_solid(full, 0.0, Color::BLACK),
        }
        let [size, dx, dy, deg, wide, high] = self.place();
        let (dx, dy) = (dx / 100.0 * w, dy / 100.0 * h);
        // The same as SystemUI does: turned about its middle, grown from its top.
        let px = if (mx - w * 0.5).abs() < w * 0.06 { mx } else { view.x };
        let (cx, cy) = (px + size * (mx - px) + dx, view.y + size * view.h * 0.5 + dy);
        let mut face = Rect::new(cx - view.w * 0.3 * size, cy - view.h * 0.4 * size, view.w * 0.6 * size, view.h * 0.8 * size);
        if let Some(clock) = self.arrange.clock.clone() {
            let (iw, ih) = (clock.width as f32 * wide, clock.height as f32 * high);
            let (sin, cos) = deg.to_radians().sin_cos();
            let (tw, th) = ((iw * cos.abs() + ih * sin.abs()) * size, (iw * sin.abs() + ih * cos.abs()) * size);
            let e = self.arrange.edges;
            let corner = |x: f32, y: f32| {
                let (x, y) = (x * wide * size, y * high * size);
                (cx + x * cos - y * sin, cy + x * sin + y * cos)
            };
            let off = 13.0 * k / size;
            self.arrange.mid = (cx, cy);
            // Where no words are in the way.
            let under = ["lock.date", "lock.song"].iter().any(|k| self.v.get(k) == "below");
            let (edge, out) = if under { (e[1], -off / high) } else { (e[3], off / high) };
            self.arrange.handles = [corner(e[2] + off / wide, (e[1] + e[3]) * 0.5), corner((e[0] + e[2]) * 0.5, edge + out), corner(e[2] + off / wide, edge + out)];
            let four = [corner(e[0], e[1]), corner(e[2], e[1]), corner(e[0], e[3]), corner(e[2], e[3])];
            let (l, r) = four.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let (t, b) = four.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            face = Rect::new(l, t, r - l, b - t);
            let mut seen = 1.0;
            if let Some((old, since)) = &self.arrange.old {
                let t = (since.elapsed().as_secs_f32() / 0.28).min(1.0);
                seen = t * t * (3.0 - 2.0 * t);
                if t >= 1.0 {
                    self.arrange.old = None;
                } else if deg == 0.0 {
                    let z = size * (1.0 + 0.06 * seen);
                    let (ow, oh) = (old.width as f32 * z * wide, old.height as f32 * z * high);
                    let old = old.clone();
                    let start = ui.scene.cmds.len();
                    ui.scene.push_image(Rect::new(cx - ow * 0.5, cy - oh * 0.5, ow, oh), 0.0, old);
                    ui.scene.fade_from(start, 1.0 - seen);
                }
            }
            let grow = 0.94 + 0.06 * seen;
            let start = ui.scene.cmds.len();
            let image = if deg == 0.0 {
                clock
            } else {
                let key = [deg, wide * 50.0, high * 50.0].map(|v| v.round() as i32);
                if self.arrange.turned.as_ref().is_none_or(|t| t.0 != key) {
                    // Coarser while the fingers turn it.
                    let most = if self.arrange.fingers.is_empty() { 1400.0 } else { 520.0 };
                    self.arrange.turned = Some((key, Arc::new(turn(&clock, deg, (wide, high), most))));
                }
                self.arrange.turned.as_ref().unwrap().1.clone()
            };
            ui.scene.push_image(Rect::new(cx - tw * grow * 0.5, cy - th * grow * 0.5, tw * grow, th * grow), 0.0, image);
            ui.scene.fade_from(start, seen);
        }
        self.arrange.face = face;
        let calm = ui.fx.mix("arr:calm", self.arrange.fingers.is_empty() as u8 as f32);
        let cw = (w - 32.0 * k).min(440.0 * k);
        let card = Rect::new((w - cw) * 0.5, area.bottom() - 156.0 * k + 220.0 * k * (1.0 - calm), cw, 144.0 * k);
        // The handles: a bar at the side, one below, an arc of dots at the corner.
        let (sin, cos) = deg.to_radians().sin_cos();
        for (i, at) in self.arrange.handles.into_iter().enumerate() {
            let mine = [Part::Edge(true, false), Part::Edge(false, true), Part::Edge(true, true)][i];
            let held = self.arrange.part == Some(mine);
            let lit = ui.fx.mix(&format!("arr:h{i}"), held as u8 as f32);
            let seen = calm.max(lit) * if at.1 > card.y - 8.0 * k && !held { 0.0 } else { 1.0 };
            if self.arrange.clock.is_none() || seen <= 0.01 {
                continue;
            }
            // Dots in a row, as a turned bar cannot be drawn.
            let (dx, dy) = [(-sin, cos), (cos, sin), (0.0, 0.0)][i];
            let r = (if i == 2 { 6.5 } else { 2.6 } + 1.4 * lit) * k;
            let n = if i == 2 { 0 } else { 6 };
            for j in -n..=n {
                let t = j as f32 * 1.6 * k;
                let c = Rect::new(at.0 + dx * t - r, at.1 + dy * t - r, r * 2.0, r * 2.0);
                ui.scene.push_solid(c, r, Color::WHITE.mix(ui.theme.roles.primary, lit).with_alpha(seen));
            }
        }
        let edge = self.arrange.handles.map(|p| p.1);
        if self.arrange.fingers.is_empty() {
            let (a, b) = (edge[0].min(edge[2]) - 26.0 * k, edge[0].max(edge[2]) + 26.0 * k);
            let ours = format!("{} {}", a as i32, b as i32);
            if ours != self.arrange.ours {
                sys::call_text("edges", &ours);
                self.arrange.ours = ours;
            }
        }
        // The date and the title in their places, or under the finger.
        let now = leafy_shell::datetime::DateTime::now();
        let gap = 10.0 * k;
        let (mut over, mut under) = (face.y - gap, face.bottom() + gap);
        let edge = 28.0 * k;
        let date = format!("{}, {} {}", now.weekday_name(true), now.day, now.month_name(true));
        let song = say(("Title of the song · Artist", "Tytuł piosenki · Wykonawca"));
        let mut put = |s: &mut Settings, ui: &mut Ui, part: Part, text: &str, where_: &str, align: &str, own: Option<Rect>| {
            let px = 17.0;
            let tw = kit::text_width(ui, text, BOLD, px);
            let th = 24.0 * k;
            let x = match align {
                "left" => own.map_or(edge, |o| o.x),
                "right" => w - edge - tw,
                _ => (w - tw) * 0.5,
            };
            let y = match where_ {
                "above" => { let y = over - th; over = y - gap * 1.9; y }
                "below" => { let y = under; under += th + gap * 1.9; y }
                "bottom" => h * 0.8,
                _ => own.map_or(h * 0.05, |o| o.y + (o.h - th) * 0.5),
            };
            let id = if part == Part::Date { "arr:date" } else { "arr:song" };
            let held = s.arrange.part == Some(part);
            let (x, y) = if held {
                let p = (s.arrange.at.0 - tw * 0.5, s.arrange.at.1 - th * 1.6);
                ui.fx.place(&format!("{id}x"), p.0);
                ui.fx.place(&format!("{id}y"), p.1);
                p
            } else {
                (ui.fx.spring(&format!("{id}x"), x), ui.fx.spring(&format!("{id}y"), y))
            };
            let r = Rect::new(x, y, tw, th);
            let lit = ui.fx.mix(&format!("{id}lit"), held as u8 as f32);
            // What lies under the card would only be read through it.
            let hid = ui.fx.mix(&format!("{id}hid"), (!held && calm > 0.5 && r.bottom() > card.y && r.y < card.bottom()) as u8 as f32);
            let start = ui.scene.cmds.len();
            ui.scene.push_solid(grown(r, 9.0 * k), 17.0 * k, Color::WHITE.with_alpha(0.12 + 0.16 * lit));
            ui::label(ui, text, BOLD, px, x, y + th * 0.5, Color::WHITE, full);
            ui.scene.fade_from(start, 1.0 - hid);
            r
        };
        let (place_d, side_d) = (self.v.get("lock.date").to_string(), self.v.get("lock.align").to_string());
        let (place_s, side_s) = (self.v.get("lock.song").to_string(), self.v.get("lock.song_align").to_string());
        let away = Rect::new(-9e3, -9e3, 0.0, 0.0);
        let r = if place_d == "hidden" { away } else { put(self, ui, Part::Date, &date, &place_d, &side_d, Some(at.date)) };
        self.arrange.date = r;
        let r = if place_s == "hidden" { away } else { put(self, ui, Part::Song, song, &place_s, &side_s, None) };
        self.arrange.song = r;

        // What the fingers do: the middle, the angle.
        if matches!(self.arrange.part, Some(Part::Clock | Part::Edge(..))) {
            if dx == 0.0 {
                ui.scene.push_solid(Rect::new(w * 0.5 - 0.75 * k, 0.0, 1.5 * k, h), 0.0, c.primary.with_alpha(0.7));
            }
            let text = if let Some(Part::Edge(..)) = self.arrange.part { format!("{wide:.2} × {high:.2}") } else { format!("{size:.2}×  ·  {}°", deg.round()) };
            let tw = kit::text_width(ui, &text, BOLD, 14.0) + 28.0 * k;
            let r = Rect::new((w - tw) * 0.5, area.y + 16.0 * k, tw, 36.0 * k);
            let glass = ui.theme.panel_glass(c.container, 0.7);
            ui.scene.push_glass(r, 18.0 * k, glass);
            ui::label_centered(ui, &text, BOLD, 14.0, r, c.on_surface);
        }
        // Everything else steps aside while a finger works.
        let glass = ui.theme.panel_glass(c.container, 0.7);
        ui.scene.push_glass(card, 30.0 * k, glass.clone());
        self.hits.add(card, Hit::None);
        let name = leafy_schema::find("lock.clock").and_then(|s| if let Kind::Pick(o) = &s.kind { o.iter().find(|o| o.0 == style).map(|o| say((o.1, o.2))) } else { None }).unwrap_or("");
        let row = Rect::new(card.x + 12.0 * k, card.y + 12.0 * k, card.w - 24.0 * k, 48.0 * k);
        let b = 44.0 * k;
        for (id, ch, x, hit) in [
            ("arr<", glyph::CARET_LEFT, row.x + b, Hit::Arrange(ArrangeHit::Step(-1))),
            ("arr>", glyph::CARET_RIGHT, row.right() - 2.0 * b, Hit::Arrange(ArrangeHit::Step(1))),
            ("arrx", g::CLOSE, row.x, Hit::Back),
            ("arr0", g::UNDO, row.right() - b, Hit::Arrange(ArrangeHit::Reset)),
        ] {
            let r = Rect::new(x, row.y + 2.0 * k, b, b);
            ui::icon_button(ui, id, r, ch, false, true);
            self.hits.add(r, hit);
        }
        ui::label_centered(ui, name, BOLD, 15.0, Rect::new(row.x + 88.0 * k, row.y, row.w - 176.0 * k, 28.0 * k), c.on_surface);
        ui::label_centered(ui, say(("Two fingers: size, turn", "Dwa palce: rozmiar, obrót")), REGULAR, 12.0, Rect::new(row.x + 88.0 * k, row.y + 25.0 * k, row.w - 176.0 * k, 20.0 * k), c.on_surface_variant);
        let four = [
            (("Date", "Data"), self.v.get("lock.date") != "hidden", ArrangeHit::Date),
            (("Song", "Piosenka"), self.v.get("lock.song") != "hidden", ArrangeHit::Song),
            (("Glass", "Szkło"), self.v.on("lock.clock_glass"), ArrangeHit::Glass),
            (("Behind", "Za postacią"), self.v.on("lock.depth"), ArrangeHit::Depth),
        ];
        let bw = (row.w - 18.0 * k) / 4.0;
        for (i, (name, on, hit)) in four.into_iter().enumerate() {
            let r = Rect::new(row.x + i as f32 * (bw + 6.0 * k), row.bottom() + 14.0 * k, bw, 46.0 * k);
            let m = ui.fx.mix(&format!("arr:on{i}"), on as u8 as f32);
            ui.scene.push_solid(r, r.h * (0.5 - 0.18 * m), c.surface_variant.with_alpha(0.6).mix(c.primary, m));
            ui::label_centered(ui, say(name), BOLD, 12.5, r, c.on_surface.mix(c.on_primary, m));
            self.hits.add(r, Hit::Arrange(hit));
        }
    }
}

impl Arrange {
    /// How far apart the two fingers are, and at what angle.
    fn hold(&self) -> (f32, f32) {
        match self.fingers.as_slice() {
            [a, b, ..] => ((b.1 - a.1).hypot(b.2 - a.2), (b.2 - a.2).atan2(b.1 - a.1)),
            _ => (0.0, 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearly_straight_is_straight() {
        assert_eq!((straight(3.0), straight(-87.0), straight(40.4), straight(358.0)), (0.0, -90.0, 40.0, 0.0));
    }

    #[test]
    fn a_quarter_turn_swaps_the_sides() {
        let i = Image { width: 40, height: 20, rgba: vec![255; 3200] };
        let t = turn(&i, 90.0, (1.0, 1.0), 1000.0);
        assert!((t.width as i32 - 20).abs() <= 1 && (t.height as i32 - 40).abs() <= 1);
        assert_eq!(t.rgba[(20 * t.width as usize + 10) * 4 + 3], 255);
    }
}
