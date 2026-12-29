//! Map tiles: OpenMapTiles' vector tiles read and drawn here, in the theme's
//! colours. A tile becomes a picture without words; the words come apart, so
//! that they can stay upright and out of each other's way.

use leafy_core::theme::Theme;
use leafy_core::Color;
use leafy_render::png::Image;

/// The units a tile's lines are counted in.
const EXTENT: f32 = 4096.0;

#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    /// 0…1 in the tile.
    pub x: f32,
    pub y: f32,
    pub kind: Kind,
    /// The smaller, the sooner it gets its place.
    pub rank: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Land,
    City,
    Town,
    Water,
    Street,
    Spot,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Paint {
    pub land: Color,
    pub built: Color,
    pub green: Color,
    pub water: Color,
    pub house: Color,
    pub edge: Color,
    pub street: Color,
    pub road: Color,
    pub main: Color,
    pub rail: Color,
}

impl Paint {
    pub fn new(theme: &Theme) -> Paint {
        let r = &theme.roles;
        let dark = r.on_surface.luminance() > 0.5;
        let land = r.container.with_alpha(1.0);
        let up = |k: f32| land.mix(if dark { Color::WHITE } else { Color::BLACK }, k);
        Paint {
            land,
            built: up(if dark { 0.008 } else { 0.025 }),
            green: land.mix(Color::rgb(0x4c, 0xa8, 0x5c), if dark { 0.085 } else { 0.26 }),
            water: land.mix(Color::rgb(0x3f, 0x8f, 0xe0), if dark { 0.17 } else { 0.42 }),
            house: up(if dark { 0.018 } else { 0.06 }),
            edge: if dark { land.mix(Color::BLACK, 0.28) } else { up(0.12) },
            street: if dark { up(0.05) } else { Color::WHITE },
            road: if dark { up(0.085) } else { Color::WHITE },
            main: land.mix(r.primary, if dark { 0.28 } else { 0.6 }),
            rail: up(if dark { 0.07 } else { 0.25 }),
        }
    }
}

// ---------------------------------------------------------------- reading

struct Buf<'a>(&'a [u8]);

impl<'a> Buf<'a> {
    fn var(&mut self) -> Option<u64> {
        let (mut v, mut n) = (0u64, 0);
        loop {
            let (b, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= ((b & 127) as u64) << n;
            if *b < 128 {
                return Some(v);
            }
            n += 7;
            if n > 63 {
                return None;
            }
        }
    }
    /// Number of the field; its value or its bytes.
    fn field(&mut self) -> Option<(u64, u64, &'a [u8])> {
        let tag = self.var()?;
        let take = |b: &mut Buf<'a>, n: usize| {
            let (d, rest) = b.0.split_at_checked(n)?;
            b.0 = rest;
            Some(d)
        };
        Some(match tag & 7 {
            0 => (tag >> 3, self.var()?, &[]),
            1 => (tag >> 3, 0, take(self, 8)?),
            2 => {
                let n = self.var()? as usize;
                (tag >> 3, 0, take(self, n)?)
            }
            5 => (tag >> 3, 0, take(self, 4)?),
            _ => return None,
        })
    }
}

struct Layer<'a> {
    name: &'a str,
    keys: Vec<&'a str>,
    /// Texts only, numbers as texts would cost more than they are worth.
    values: Vec<(&'a str, i64)>,
    features: Vec<&'a [u8]>,
    extent: f32,
}

struct Feature<'a> {
    kind: u64,
    tags: Vec<(&'a str, &'a str, i64)>,
    paths: Vec<Vec<(f32, f32)>>,
}

impl<'a> Feature<'a> {
    fn get(&self, key: &str) -> &'a str {
        self.tags.iter().find(|t| t.0 == key).map_or("", |t| t.1)
    }
    fn num(&self, key: &str) -> i64 {
        self.tags.iter().find(|t| t.0 == key).map_or(0, |t| t.2)
    }
}

fn layers(tile: &[u8]) -> Vec<Layer<'_>> {
    let mut out = Vec::new();
    let mut b = Buf(tile);
    while let Some((n, _, d)) = b.field() {
        if n != 3 {
            continue;
        }
        let mut l = Layer { name: "", keys: Vec::new(), values: Vec::new(), features: Vec::new(), extent: EXTENT };
        let mut b = Buf(d);
        while let Some((n, v, d)) = b.field() {
            match n {
                1 => l.name = std::str::from_utf8(d).unwrap_or(""),
                2 => l.features.push(d),
                3 => l.keys.push(std::str::from_utf8(d).unwrap_or("")),
                4 => {
                    let mut value = ("", 0);
                    let mut b = Buf(d);
                    while let Some((n, v, d)) = b.field() {
                        match n {
                            1 => value.0 = std::str::from_utf8(d).unwrap_or(""),
                            4 | 5 | 7 => value.1 = v as i64,
                            6 => value.1 = (v >> 1) as i64 ^ -((v & 1) as i64),
                            _ => {}
                        }
                    }
                    l.values.push(value);
                }
                5 if v > 0 => l.extent = v as f32,
                _ => {}
            }
        }
        out.push(l);
    }
    out
}

fn feature<'a>(l: &Layer<'a>, d: &'a [u8]) -> Feature<'a> {
    let mut f = Feature { kind: 0, tags: Vec::new(), paths: Vec::new() };
    let mut b = Buf(d);
    while let Some((n, v, d)) = b.field() {
        match n {
            2 => {
                let mut t = Buf(d);
                while let (Some(k), Some(v)) = (t.var(), t.var()) {
                    if let (Some(k), Some(v)) = (l.keys.get(k as usize), l.values.get(v as usize)) {
                        f.tags.push((k, v.0, v.1));
                    }
                }
            }
            3 => f.kind = v,
            4 => {
                let mut g = Buf(d);
                let (mut x, mut y) = (0i64, 0i64);
                while let Some(c) = g.var() {
                    let zig = |v: u64| (v >> 1) as i64 ^ -((v & 1) as i64);
                    match c & 7 {
                        k @ (1 | 2) => {
                            for _ in 0..c >> 3 {
                                let (Some(dx), Some(dy)) = (g.var(), g.var()) else { break };
                                (x, y) = (x.wrapping_add(zig(dx)), y.wrapping_add(zig(dy)));
                                let p = (x as f32 / l.extent, y as f32 / l.extent);
                                if k == 1 || f.paths.is_empty() {
                                    f.paths.push(vec![p]);
                                } else if let Some(last) = f.paths.last_mut() {
                                    last.push(p);
                                }
                            }
                        }
                        7 => {}
                        _ => break,
                    }
                }
            }
            _ => {}
        }
    }
    f
}

// ---------------------------------------------------------------- drawing

/// Covers pixels by adding up signed areas; one shape at a time.
struct Pen {
    n: usize,
    sum: Vec<f32>,
    px: Vec<[f32; 3]>,
    /// Rows touched.
    rows: (usize, usize),
}

impl Pen {
    fn new(n: usize, ground: Color) -> Pen {
        Pen { n, sum: vec![0.0; (n + 2) * n], px: vec![[ground.r as f32, ground.g as f32, ground.b as f32]; n * n], rows: (n, 0) }
    }

    /// One edge, in pixels.
    fn edge(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) {
        if y0 == y1 {
            return;
        }
        let (dir, x0, y0, x1, y1) = if y0 < y1 { (1.0, x0, y0, x1, y1) } else { (-1.0, x1, y1, x0, y0) };
        let n = self.n as f32;
        if y1 <= 0.0 || y0 >= n {
            return;
        }
        let slope = (x1 - x0) / (y1 - y0);
        let from = y0.max(0.0);
        let mut x = x0 + (from - y0) * slope;
        let (top, end) = (from as usize, (y1.min(n).ceil() as usize).min(self.n));
        self.rows = (self.rows.0.min(top), self.rows.1.max(end));
        let w = self.n + 2;
        for row in top..end {
            let a = (row as f32).max(y0);
            let b = ((row + 1) as f32).min(y1);
            let dy = b - a;
            let next = x + slope * dy;
            let line = &mut self.sum[row * w..(row + 1) * w];
            let (l, r) = if x < next { (x, next) } else { (next, x) };
            let (l, r) = (l.clamp(0.0, n), r.clamp(0.0, n));
            let d = dir * dy;
            let first = l as usize;
            if r as usize == first || r <= l + 1e-4 {
                // Inside one pixel.
                let mid = (l + r) * 0.5 - first as f32;
                line[first] += d * (1.0 - mid);
                line[first + 1] += d * mid;
            } else {
                let per = d / (r - l);
                let mut done = 0.0;
                let mut at = l;
                for px in first..=(r.ceil() as usize - 1).min(self.n) {
                    let to = ((px + 1) as f32).min(r);
                    let part = per * (to - at);
                    let mid = (at + to) * 0.5 - px as f32;
                    line[px] += part * (1.0 - mid);
                    line[px + 1] += part * mid;
                    done += part;
                    at = to;
                }
                let _ = done;
            }
            x = next;
        }
    }

    fn fill(&mut self, c: Color) {
        let w = self.n + 2;
        let ink = [c.r as f32, c.g as f32, c.b as f32];
        for row in self.rows.0..self.rows.1 {
            let line = &mut self.sum[row * w..(row + 1) * w];
            let mut acc = 0.0;
            for (v, p) in line[..self.n].iter_mut().zip(&mut self.px[row * self.n..(row + 1) * self.n]) {
                acc += *v;
                *v = 0.0;
                let k = acc.abs().min(1.0) * c.a as f32 / 255.0;
                if k > 0.004 {
                    for i in 0..3 {
                        p[i] += (ink[i] - p[i]) * k;
                    }
                }
            }
            line[self.n] = 0.0;
            line[self.n + 1] = 0.0;
        }
        self.rows = (self.n, 0);
    }

    fn area(&mut self, path: &[(f32, f32)]) {
        for i in 0..path.len() {
            self.edge(path[i], path[(i + 1) % path.len()]);
        }
    }

    /// A line as wide as `w`, its pieces all wound one way so that they add up.
    fn line(&mut self, path: &[(f32, f32)], w: f32) {
        let h = w * 0.5;
        let far = self.n as f32 + w;
        for p in path.windows(2) {
            let ((x0, y0), (x1, y1)) = (p[0], p[1]);
            if x0.max(x1) < -w || x0.min(x1) > far || y0.max(y1) < -w || y0.min(y1) > far {
                continue;
            }
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-3 {
                continue;
            }
            let (nx, ny) = (-dy / len * h, dx / len * h);
            self.area(&[(x0 + nx, y0 + ny), (x0 - nx, y0 - ny), (x1 - nx, y1 - ny), (x1 + nx, y1 + ny)]);
            if w > 2.5 {
                self.dot((x1, y1), h);
            }
        }
        if let Some(p) = path.first().filter(|_| w > 2.5) {
            self.dot(*p, h);
        }
    }

    fn dot(&mut self, (x, y): (f32, f32), r: f32) {
        if x < -r || y < -r || x > self.n as f32 + r || y > self.n as f32 + r {
            return;
        }
        let n = 10;
        let at = |i: usize| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (x + r * a.cos(), y + r * a.sin())
        };
        for i in 0..n {
            self.edge(at(i), at(i + 1));
        }
    }
}

/// How wide a road is, in dp, and how much it matters; None: not shown yet.
fn road(class: &str, z: f32) -> Option<(f32, u8)> {
    let (from, base, rank) = match class {
        "motorway" => (5.0, 1.25, 5),
        "trunk" => (6.0, 1.1, 4),
        "primary" => (8.0, 1.0, 3),
        "secondary" => (9.5, 0.85, 2),
        "tertiary" => (11.0, 0.72, 2),
        "minor" | "raceway" | "busway" => (12.8, 0.55, 1),
        "service" | "track" => (14.5, 0.32, 1),
        "path" | "pedestrian" => (15.0, 0.18, 0),
        _ => return None,
    };
    if z < from {
        return None;
    }
    // Twice as wide with every step when near, slower from afar.
    let w = if z > 13.0 { 5.0 * 1.62f32.powf(z - 13.0) } else { 5.0 * 1.28f32.powf(z - 13.0) };
    Some(((w * base).max(0.7), rank))
}

fn named<'a>(f: &Feature<'a>) -> &'a str {
    let pl = leafy_core::i18n::is_polish();
    let own = f.get(if pl { "name:pl" } else { "name:en" });
    if own.is_empty() { f.get("name") } else { own }
}

/// The tile `data` (of zoom `z0`) as the part of it that tile `z`, `x`, `y`
/// is, `side` pixels wide. `dp`: pixels in one.
pub fn draw(data: &[u8], z0: u32, (z, x, y): (u32, u32, u32), side: usize, dp: f32, paint: &Paint) -> (Image, Vec<Word>) {
    let deep = z.saturating_sub(z0);
    let k = (1u32 << deep) as f32;
    let (ox, oy) = ((x % (1 << deep)) as f32, (y % (1 << deep)) as f32);
    let n = side as f32;
    let to = |p: &(f32, f32)| ((p.0 * k - ox) * n, (p.1 * k - oy) * n);
    let zoom = z as f32;
    let all = layers(data);
    let of = |name: &'static str| all.iter().filter(move |l| l.name == name).flat_map(|l| l.features.iter().map(move |f| feature(l, f)));
    let mut pen = Pen::new(side, paint.land);
    // Far outside of this piece: nothing to draw.
    let near = |path: &Vec<(f32, f32)>, w: f32| {
        let (mut a, mut b, mut c, mut d) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in path {
            let (x, y) = to(p);
            (a, b, c, d) = (a.min(x), b.min(y), c.max(x), d.max(y));
        }
        c > -w && d > -w && a < n + w && b < n + w
    };
    let shape = |pen: &mut Pen, f: &Feature, c: Color| {
        for p in f.paths.iter().filter(|p| near(p, 1.0)) {
            pen.area(&p.iter().map(to).collect::<Vec<_>>());
        }
        pen.fill(c);
    };
    for f in of("landcover").filter(|f| f.kind == 3) {
        match f.get("class") {
            "wood" | "grass" | "farmland" | "wetland" => shape(&mut pen, &f, paint.green.with_alpha(if f.get("class") == "wood" { 0.8 } else { 0.45 })),
            "ice" => shape(&mut pen, &f, paint.land.mix(Color::WHITE, 0.5)),
            "sand" | "rock" => shape(&mut pen, &f, paint.land.mix(Color::rgb(0xd8, 0xb8, 0x70), 0.2)),
            _ => {}
        }
    }
    for f in of("landuse").filter(|f| f.kind == 3) {
        match f.get("class") {
            "cemetery" | "pitch" | "stadium" | "zoo" | "theme_park" | "garden" => shape(&mut pen, &f, paint.green.with_alpha(0.6)),
            "residential" | "suburb" | "neighbourhood" | "commercial" | "industrial" | "retail" => shape(&mut pen, &f, paint.built),
            "hospital" | "school" | "university" | "college" => shape(&mut pen, &f, paint.built.mix(paint.main, 0.1)),
            _ => {}
        }
    }
    for f in of("park").filter(|f| f.kind == 3) {
        shape(&mut pen, &f, paint.green.with_alpha(if zoom < 9.0 { 0.3 } else { 0.55 }));
    }
    for f in of("waterway").filter(|f| f.kind == 2 && f.get("brunnel") != "tunnel") {
        let w = if f.get("class") == "river" { 1.6 } else { 0.8 } * 1.25f32.powf((zoom - 11.0).max(-2.0)) * dp;
        for p in f.paths.iter().filter(|p| near(p, w)) {
            pen.line(&p.iter().map(to).collect::<Vec<_>>(), w);
        }
        pen.fill(paint.water);
    }
    for f in of("water").filter(|f| f.kind == 3) {
        shape(&mut pen, &f, paint.water);
    }
    for f in of("aeroway") {
        if f.kind == 3 {
            shape(&mut pen, &f, paint.street.with_alpha(0.4));
        } else if f.kind == 2 && zoom >= 11.0 {
            let w = if f.get("class") == "runway" { 5.0 } else { 1.6 } * 1.7f32.powf(zoom - 13.0) * dp;
            for p in f.paths.iter().filter(|p| near(p, w)) {
                pen.line(&p.iter().map(to).collect::<Vec<_>>(), w);
            }
            pen.fill(paint.road);
        }
    }
    if zoom >= 13.0 {
        for f in of("building").filter(|f| f.kind == 3) {
            shape(&mut pen, &f, paint.house.with_alpha(((zoom - 12.5) / 2.0).clamp(0.3, 1.0)));
        }
    }
    let roads: Vec<Feature> = of("transportation").filter(|f| f.kind == 2).collect();
    for f in roads.iter().filter(|f| matches!(f.get("class"), "rail" | "transit") && zoom >= 11.0) {
        let w = (0.9 * 1.2f32.powf(zoom - 13.0)).max(0.7) * dp;
        for p in f.paths.iter().filter(|p| near(p, w)) {
            pen.line(&p.iter().map(to).collect::<Vec<_>>(), w);
        }
        pen.fill(paint.rail.with_alpha(if f.get("brunnel") == "tunnel" { 0.35 } else { 0.9 }));
    }
    // First every road's edge, then the roads, so that crossings are open;
    // the lesser below, bridges over all of them.
    let mut list: Vec<(i64, u8, f32, &Feature)> = roads.iter().filter_map(|f| road(f.get("class"), zoom).map(|(w, r)| (if f.get("brunnel") == "bridge" { 1 + f.num("layer").max(0) } else { 0 }, r, w * dp * if f.num("ramp") != 0 { 0.6 } else { 1.0 }, f))).collect();
    list.sort_by_key(|x| (x.0, x.1));
    let mut from = 0;
    while from < list.len() {
        let level = list[from].0;
        let to_ = from + list[from..].iter().take_while(|x| x.0 == level).count();
        let group = &list[from..to_];
        for edge in [true, false] {
            for (_, rank, w, f) in group {
                if edge && (*w < 3.0 * dp || *rank == 0) {
                    continue;
                }
                let tunnel = f.get("brunnel") == "tunnel";
                let w = if edge { w + 1.4 * dp } else { *w };
                for p in f.paths.iter().filter(|p| near(p, w)) {
                    pen.line(&p.iter().map(to).collect::<Vec<_>>(), w);
                }
                let c = match (edge, rank) {
                    (true, _) => paint.edge,
                    (_, 4..) => paint.main,
                    (_, 2 | 3) => paint.road,
                    _ => paint.street,
                };
                pen.fill(c.with_alpha(if tunnel { 0.4 } else { 1.0 }));
            }
        }
        from = to_;
    }
    for f in of("boundary").filter(|f| f.kind == 2 && f.num("admin_level") <= if zoom < 7.0 { 2 } else { 4 } && f.num("maritime") == 0) {
        for p in f.paths.iter().filter(|p| near(p, 2.0)) {
            pen.line(&p.iter().map(to).collect::<Vec<_>>(), if f.num("admin_level") <= 2 { 1.3 } else { 0.7 } * dp);
        }
        pen.fill(paint.rail.with_alpha(0.8));
    }
    let mut rgba = Vec::with_capacity(side * side * 4);
    for p in &pen.px {
        rgba.extend_from_slice(&[p[0].round() as u8, p[1].round() as u8, p[2].round() as u8, 255]);
    }
    // The words.
    let mut words = Vec::new();
    let mut say = |f: &Feature, p: (f32, f32), kind: Kind, rank: i32| {
        let text = named(f);
        let (x, y) = (p.0 * k - ox, p.1 * k - oy);
        if !text.is_empty() && (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
            words.push(Word { text: text.into(), x, y, kind, rank });
        }
    };
    for f in of("place") {
        let Some(p) = f.paths.first().and_then(|p| p.first()) else { continue };
        let rank = f.num("rank") as i32;
        let (kind, from, to, add) = match f.get("class") {
            "continent" => (Kind::Land, 0.0, 2.0, 0),
            "country" => (Kind::Land, 2.0, 7.0, 0),
            "state" | "province" => (Kind::Land, 6.0, 8.0, 20),
            "city" => (Kind::City, 4.0, 15.0, 10),
            "town" => (Kind::Town, 8.0, 16.0, 40),
            "village" => (Kind::Town, 11.0, 17.0, 60),
            "suburb" | "quarter" => (Kind::Town, 12.0, 17.0, 70),
            "hamlet" | "neighbourhood" | "isolated_dwelling" => (Kind::Town, 14.0, 18.0, 80),
            _ => continue,
        };
        if zoom >= from && zoom <= to && (kind != Kind::City || rank as f32 <= zoom * 1.6 + 1.0) {
            say(&f, *p, kind, add + rank);
        }
    }
    for f in of("water_name") {
        // A lake's line or a sea's point: its middle.
        if let Some(p) = f.paths.first().and_then(|p| p.get(p.len() / 2)) {
            say(&f, *p, Kind::Water, 90);
        }
    }
    if zoom >= 14.0 {
        for f in of("transportation_name").filter(|f| f.kind == 2) {
            let rank = road(f.get("class"), 20.0).map_or(0, |r| r.1) as i32;
            if zoom < 15.0 && rank < 3 || zoom < 16.0 && rank < 2 {
                continue;
            }
            for p in &f.paths {
                if let Some(at) = p.get(p.len() / 2) {
                    let at = if p.len() == 2 { ((p[0].0 + p[1].0) * 0.5, (p[0].1 + p[1].1) * 0.5) } else { *at };
                    say(&f, at, Kind::Street, 110 - rank);
                }
            }
        }
    }
    if zoom >= 15.0 {
        for f in of("poi") {
            let rank = f.num("rank") as i32;
            if let Some(p) = f.paths.first().and_then(|p| p.first()).filter(|_| rank < [6, 14, 30, 999][(z - 15).min(3) as usize]) {
                say(&f, *p, Kind::Spot, 120 + rank);
            }
        }
    }
    (Image { width: side as u32, height: side as u32, rgba }, words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_covers_its_pixels() {
        let mut p = Pen::new(10, Color::BLACK);
        p.area(&[(2.0, 2.0), (6.5, 2.0), (6.5, 5.0), (2.0, 5.0)]);
        p.fill(Color::WHITE);
        let at = |x: usize, y: usize| p.px[y * 10 + x][0];
        assert_eq!((at(1, 3), at(3, 3), at(5, 4), at(8, 3), at(3, 6)), (0.0, 255.0, 255.0, 0.0, 0.0));
        assert!((at(6, 3) - 127.5).abs() < 1.0);
    }

    #[test]
    fn a_line_out_of_the_tile_does_no_harm() {
        let mut p = Pen::new(8, Color::BLACK);
        p.line(&[(-50.0, 4.0), (60.0, 4.0), (60.0, -90.0)], 3.0);
        p.fill(Color::WHITE);
        assert_eq!(p.px[4 * 8 + 3][0], 255.0);
        assert_eq!(p.px[0][0], 0.0);
    }
}
