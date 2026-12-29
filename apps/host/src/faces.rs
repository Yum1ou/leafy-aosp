//! Pictures of people in the shape icons have on the home screen.

use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

const SIDE: u32 = 256;

#[derive(Default)]
struct Shapes {
    name: String,
    at: Option<Instant>,
    /// How much of each point is inside; empty for a circle, which needs none.
    mask: Vec<u8>,
    plates: HashMap<u32, Arc<Image>>,
    /// By the photo's place in memory; the photo stays here so that the place is its own.
    photos: HashMap<usize, (Arc<Image>, Arc<Image>)>,
}

thread_local!(static SHAPES: RefCell<Shapes> = RefCell::default());

impl Shapes {
    /// The setting may change while the app is open; it is looked at now and then.
    fn look(&mut self) {
        if self.at.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        self.at = Some(Instant::now());
        let name = crate::sys::ask("iconShape", "").filter(|s| !s.is_empty()).unwrap_or("circle".into());
        if name == self.name {
            return;
        }
        self.plates.clear();
        self.photos.clear();
        self.mask = match name.as_str() {
            "circle" => Vec::new(),
            n => crate::sys::picture("shape", &format!("{n} {SIDE}")).filter(|i| (i.width, i.height) == (SIDE, SIDE)).map(|i| i.rgba.chunks_exact(4).map(|p| p[3]).collect()).unwrap_or_default(),
        };
        self.name = name;
    }
}

/// `p` cut to the shape; None when a circle will do.
pub fn photo(p: &Arc<Image>) -> Option<Arc<Image>> {
    SHAPES.with_borrow_mut(|s| {
        s.look();
        if s.mask.is_empty() || p.width == 0 || p.height == 0 {
            return None;
        }
        let key = Arc::as_ptr(p) as usize;
        if let Some((_, cut)) = s.photos.get(&key) {
            return Some(cut.clone());
        }
        if s.photos.len() > 150 {
            s.photos.clear();
        }
        let mut cut = Image { width: p.width, height: p.height, rgba: p.rgba.clone() };
        for (i, px) in cut.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % p.width, i as u32 / p.width);
            let m = s.mask[((y * SIDE / p.height) * SIDE + x * SIDE / p.width) as usize];
            px[3] = (px[3] as u32 * m as u32 / 255) as u8;
        }
        let cut = Arc::new(cut);
        s.photos.insert(key, (p.clone(), cut.clone()));
        Some(cut)
    })
}

/// The ground under a letter.
pub fn plate(ui: &mut crate::app::Ui, r: Rect, c: Color) {
    let shaped = SHAPES.with_borrow_mut(|s| {
        s.look();
        if s.mask.is_empty() {
            return None;
        }
        if s.plates.len() > 60 {
            s.plates.clear();
        }
        let key = u32::from_be_bytes([c.r, c.g, c.b, 255]);
        let mask = &s.mask;
        Some(s.plates.entry(key).or_insert_with(|| Arc::new(Image { width: SIDE, height: SIDE, rgba: mask.iter().flat_map(|m| [c.r, c.g, c.b, *m]).collect() })).clone())
    });
    match shaped {
        Some(p) => drop(ui.scene.push_image(r, 0.0, p)),
        None => drop(ui.scene.push_solid(r, r.w * 0.5, c)),
    }
}

const TILT: usize = 7;

struct Tilted {
    of: (String, usize, u32, String, Color),
    /// The whole picture, drawn straight, on a ground a little larger than itself.
    flat: Image,
    turned: [Option<Arc<Image>>; 2 * TILT + 1],
}

thread_local!(static TILTED: RefCell<Option<Tilted>> = const { RefCell::new(None) });

/// How much larger the ground is, so that no corner is cut off while turning.
const ROOM: f32 = 1.3;

fn sample(i: &Image, x: f32, y: f32) -> [f32; 4] {
    let (x0, y0) = (x.floor(), y.floor());
    let mut out = [0.0; 4];
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let (px, py) = (x0 as i32 + dx, y0 as i32 + dy);
        if px < 0 || py < 0 || px >= i.width as i32 || py >= i.height as i32 {
            continue;
        }
        let part = (if dx == 0 { 1.0 - (x - x0) } else { x - x0 }) * (if dy == 0 { 1.0 - (y - y0) } else { y - y0 });
        let at = (py as usize * i.width as usize + px as usize) * 4;
        let a = i.rgba[at + 3] as f32 / 255.0 * part;
        for k in 0..3 {
            out[k] += i.rgba[at + k] as f32 * a;
        }
        out[3] += a;
    }
    if out[3] > 0.0 {
        for k in 0..3 {
            out[k] /= out[3];
        }
    }
    out
}

/// The picture of a person as `pocket::face` draws it, turned by `degrees`
/// (as a phone lying on a table does when it rings).
pub fn tilted(ui: &mut crate::app::Ui, r: Rect, name: &str, photo: Option<Arc<Image>>, degrees: f32) {
    let (ground, tint, first) = crate::pocket::face_look(ui, name);
    let shape = SHAPES.with_borrow_mut(|s| {
        s.look();
        s.name.clone()
    });
    let d = r.w.round().max(8.0) as u32;
    let of = (name.to_string(), photo.as_ref().map_or(0, |p| Arc::as_ptr(p) as usize), d, shape, ground);
    if TILTED.with_borrow(|t| t.as_ref().is_none_or(|t| t.of != of)) {
        // The letter or the sign is laid out as ever, unseen; its pixels are in the atlas.
        if photo.is_none() {
            crate::pocket::face_sign(ui, r, first, tint.with_alpha(0.004));
        }
        let atlas = ui.text.atlas();
        let (aw, ah) = (atlas.width() as f32, atlas.height() as f32);
        let mut flat = Image { width: d, height: d, rgba: vec![0; (d * d * 4) as usize] };
        SHAPES.with_borrow(|s| {
            for (i, px) in flat.rgba.chunks_exact_mut(4).enumerate() {
                let (x, y) = ((i as u32 % d) as f32 + 0.5, (i as u32 / d) as f32 + 0.5);
                let half = d as f32 * 0.5;
                let inside = if s.mask.is_empty() {
                    (half - (x - half).hypot(y - half) + 0.5).clamp(0.0, 1.0)
                } else {
                    let k = SIDE as f32 / d as f32;
                    s.mask[(((y * k) as u32).min(SIDE - 1) * SIDE + ((x * k) as u32).min(SIDE - 1)) as usize] as f32 / 255.0
                };
                let mut c = [ground.r as f32, ground.g as f32, ground.b as f32];
                if let Some(p) = &photo {
                    let v = sample(p, x * p.width as f32 / d as f32 - 0.5, y * p.height as f32 / d as f32 - 0.5);
                    c = [v[0], v[1], v[2]];
                } else {
                    for q in ui.quads.iter().filter(|q| q.uv[0] >= 0.0) {
                        let (u, v) = ((r.x + x - 0.5 - q.x) / q.w, (r.y + y - 0.5 - q.y) / q.h);
                        if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                            let ax = ((q.uv[0] + (q.uv[2] - q.uv[0]) * u) * aw) as usize;
                            let ay = ((q.uv[1] + (q.uv[3] - q.uv[1]) * v) * ah) as usize;
                            let m = atlas.pixels().get(ay * atlas.width() as usize + ax).copied().unwrap_or(0) as f32 / 255.0;
                            c = [c[0] + (tint.r as f32 - c[0]) * m, c[1] + (tint.g as f32 - c[1]) * m, c[2] + (tint.b as f32 - c[2]) * m];
                        }
                    }
                }
                px.copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, (inside * 255.0) as u8]);
            }
        });
        TILTED.set(Some(Tilted { of, flat, turned: Default::default() }));
    }
    let step = (degrees / 2.0).round().clamp(-(TILT as f32), TILT as f32);
    let image = TILTED.with_borrow_mut(|t| {
        let t = t.as_mut()?;
        let flat = &t.flat;
        Some(t.turned[(step + TILT as f32) as usize]
            .get_or_insert_with(|| {
                let side = (d as f32 * ROOM).round() as u32;
                let (sin, cos) = (step * 2.0).to_radians().sin_cos();
                let (mid, half) = (side as f32 * 0.5, d as f32 * 0.5);
                let mut rgba = Vec::with_capacity((side * side * 4) as usize);
                for y in 0..side {
                    for x in 0..side {
                        let (dx, dy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
                        let v = sample(flat, dx * cos + dy * sin + half - 0.5, dy * cos - dx * sin + half - 0.5);
                        rgba.extend([v[0] as u8, v[1] as u8, v[2] as u8, (v[3] * 255.0) as u8]);
                    }
                }
                Arc::new(Image { width: side, height: side, rgba })
            })
            .clone())
    });
    if let Some(i) = image {
        let side = r.w * ROOM;
        ui.scene.push_image(Rect::new(r.x + (r.w - side) * 0.5, r.y + (r.h - side) * 0.5, side, side), 0.0, i);
    }
}
