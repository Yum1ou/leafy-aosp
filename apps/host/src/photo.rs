//! Many frames into one picture, on the phone itself: laid over each other
//! tile by tile, what moved left out, then light and colour by parts of the
//! picture. The way of HDR+ (Hasinoff and others, 2016) in its simple form.

/// Brightness, one byte a point.
struct Plane {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Plane {
    fn half(&self) -> Plane {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = vec![0; w * h];
        rows(&mut px, w, |y, out| {
            let (a, b) = (&self.px[y * 2 * self.w..], &self.px[(y * 2 + 1) * self.w..]);
            for (x, o) in out.iter_mut().enumerate() {
                *o = ((a[x * 2] as u16 + a[x * 2 + 1] as u16 + b[x * 2] as u16 + b[x * 2 + 1] as u16 + 2) / 4) as u8;
            }
        });
        Plane { w, h, px }
    }
}

/// `f(y, row)` for every row, on all the processor's parts.
fn rows<T: Send>(px: &mut [T], w: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let h = px.len() / w.max(1);
    let each = h.div_ceil(n).max(1);
    std::thread::scope(|s| {
        for (i, band) in px.chunks_mut(each * w.max(1)).enumerate() {
            let f = &f;
            s.spawn(move || band.chunks_mut(w.max(1)).enumerate().for_each(|(y, r)| f(i * each + y, r)));
        }
    });
}

/// One plane of a camera's picture: `stride` bytes a row, `step` a point.
#[derive(Clone, Copy)]
pub struct Raw<'a> {
    pub px: &'a [u8],
    pub stride: usize,
    pub step: usize,
}

struct Frame {
    y: Plane,
    /// Two colours a point, half as wide and high.
    c: Vec<u8>,
}

impl Frame {
    fn new(w: usize, h: usize, y: Raw, u: Raw, v: Raw) -> Option<Frame> {
        let fits = |r: Raw, w: usize, h: usize| r.step > 0 && r.px.len() >= (h - 1) * r.stride + (w - 1) * r.step + 1;
        if !fits(y, w, h) || !fits(u, w / 2, h / 2) || !fits(v, w / 2, h / 2) {
            return None;
        }
        let mut p = vec![0; w * h];
        rows(&mut p, w, |i, out| {
            let r = &y.px[i * y.stride..];
            if y.step == 1 {
                out.copy_from_slice(&r[..w]);
            } else {
                out.iter_mut().enumerate().for_each(|(x, o)| *o = r[x * y.step]);
            }
        });
        let mut c = vec![0; w * h / 2];
        rows(&mut c, w, |i, out| {
            let (a, b) = (&u.px[i * u.stride..], &v.px[i * v.stride..]);
            for x in 0..w / 2 {
                out[x * 2] = a[x * u.step];
                out[x * 2 + 1] = b[x * v.step];
            }
        });
        Some(Frame { y: Plane { w, h, px: p }, c })
    }
}

/// A tile's side, at every size of the picture.
const TILE: usize = 16;

/// How far `b` lies from `a` in this tile, moved by `d`; every second row.
fn differ(a: &Plane, b: &Plane, x: usize, y: usize, side: usize, d: (i32, i32), most: u32) -> u32 {
    let (bx, by) = (x as i32 + d.0, y as i32 + d.1);
    if bx < 0 || by < 0 || bx as usize + side > b.w || by as usize + side > b.h {
        return u32::MAX;
    }
    let (bx, by) = (bx as usize, by as usize);
    let mut sum = 0;
    for r in (0..side).step_by(2) {
        let (p, q) = (&a.px[(y + r) * a.w + x..][..side], &b.px[(by + r) * b.w + bx..][..side]);
        sum += p.iter().zip(q).map(|(p, q)| p.abs_diff(*q) as u32).sum::<u32>();
        if sum > most {
            return sum;
        }
    }
    sum
}

/// Where each tile of the picture went, from the smallest size to the full one.
struct Moves {
    w: usize,
    side: usize,
    d: Vec<(i32, i32)>,
}

fn align(a: &[&Plane], b: &[&Plane]) -> Moves {
    let mut last: Option<Moves> = None;
    for (i, (p, q)) in a.iter().zip(b).enumerate() {
        let full = i + 1 == a.len();
        // On the full picture a tile is a tile of the one before, only finer.
        let side = if full { TILE * 2 } else { TILE };
        let (w, h) = ((p.w / side).max(1), (p.h / side).max(1));
        let reach = if i == 0 { 4 } else { 1 };
        let mut d = vec![(0, 0); w * h];
        rows(&mut d, w, |ty, out| {
            for (tx, o) in out.iter_mut().enumerate() {
                let (x, y) = (tx * side, ty * side);
                if x + side > p.w || y + side > p.h {
                    continue;
                }
                let mut best = (u32::MAX, (0, 0));
                let mut from = [(0, 0); 5];
                let mut n = 1;
                if let Some(l) = &last {
                    let lh = l.d.len() / l.w;
                    let (cx, cy) = (x / 2 / l.side, y / 2 / l.side);
                    for (ax, ay) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let at = (cy as i32 + ay).clamp(0, lh as i32 - 1) as usize * l.w + (cx as i32 + ax).clamp(0, l.w as i32 - 1) as usize;
                        let m = (l.d[at].0 * 2, l.d[at].1 * 2);
                        if n == 1 && ax == 0 && ay == 0 {
                            from[0] = m;
                        } else if !from[..n].contains(&m) {
                            from[n] = m;
                            n += 1;
                        }
                    }
                }
                // Nothing tells one place from another on a bare wall: stay.
                let near = |v: u32, m: (i32, i32), c: (i32, i32)| v.saturating_add(((m.0 - c.0).abs() + (m.1 - c.1).abs()) as u32 * (side as u32 / 4));
                for m in &from[..n] {
                    let v = near(differ(p, q, x, y, side, *m, best.0), *m, from[0]);
                    if v < best.0 {
                        best = (v, *m);
                    }
                }
                let c = best.1;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let m = (c.0 + dx, c.1 + dy);
                        let v = near(differ(p, q, x, y, side, m, best.0), m, from[0]);
                        if v < best.0 {
                            best = (v, m);
                        }
                    }
                }
                *o = if best.0 == u32::MAX { (0, 0) } else { best.1 };
            }
        });
        last = Some(Moves { w, side, d });
    }
    last.unwrap_or(Moves { w: 1, side: 1 << 30, d: vec![(0, 0)] })
}

/// Frames laid over the first one.
pub struct Burst {
    w: usize,
    h: usize,
    first: Option<Frame>,
    small: Vec<Plane>,
    /// Sixteenths of every point's brightness and colour, and how many there are.
    y: Vec<u16>,
    c: Vec<u16>,
    n: Vec<u8>,
    frames: u32,
    /// The grain of one frame.
    noise: f32,
}

/// What a whole frame counts for: so many fit into the sums.
const ONE: u16 = 16;
/// Sums of 16 bits hold 255 × 16 this many times.
pub const MOST: u32 = 15;

/// Light by parts of the picture.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// How much darker than it should be it was taken.
    pub gain: f32,
    /// How much further it may be brightened: 1.5 by day, more at night.
    pub most: f32,
}

impl Burst {
    pub fn new(w: usize, h: usize) -> Burst {
        let (w, h) = (w & !1, h & !1);
        Burst { w, h, first: None, small: Vec::new(), y: Vec::new(), c: Vec::new(), n: Vec::new(), frames: 0, noise: 1.0 }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn sizes(p: &Plane) -> Vec<Plane> {
        let mut out: Vec<Plane> = Vec::new();
        for _ in 0..4 {
            let l = out.last().unwrap_or(p);
            if l.w < TILE * 4 || l.h < TILE * 4 {
                break;
            }
            let n = l.half();
            out.push(n);
        }
        out
    }

    pub fn add(&mut self, y: Raw, u: Raw, v: Raw) -> bool {
        if self.frames >= MOST || self.w < 64 || self.h < 64 {
            return false;
        }
        let Some(f) = Frame::new(self.w, self.h, y, u, v) else { return false };
        self.frames += 1;
        let Some(first) = &self.first else {
            self.small = Self::sizes(&f.y);
            self.y = f.y.px.iter().map(|v| *v as u16 * ONE).collect();
            self.c = f.c.iter().map(|v| *v as u16 * ONE).collect();
            self.n = vec![ONE as u8; self.w * self.h / 4];
            self.noise = grain(&f.y);
            self.first = Some(f);
            return true;
        };
        let small = Self::sizes(&f.y);
        let a: Vec<&Plane> = self.small.iter().rev().chain([&first.y]).collect();
        let b: Vec<&Plane> = small.iter().rev().chain([&f.y]).collect();
        let moves = align(&a, &b);
        let (w, h) = (self.w, self.h);
        let to = |x: usize, y: usize| {
            let at = (y / moves.side).min(moves.d.len() / moves.w - 1) * moves.w + (x / moves.side).min(moves.w - 1);
            // Whole points of colour: two of brightness.
            let (dx, dy) = moves.d[at];
            (dx, dy)
        };
        // How sure each little block of 8 × 8 is of being the same thing.
        let (bw, bh) = (w.div_ceil(8), h.div_ceil(8));
        let mut unlike = vec![(0f32, 0f32); bw * bh];
        rows(&mut unlike, bw, |by, out| {
            for (bx, o) in out.iter_mut().enumerate() {
                let (x, y) = ((bx * 8).min(w - 8), (by * 8).min(h - 8));
                let (dx, dy) = to(x, y);
                let (sx, sy) = (x as i32 + dx, y as i32 + dy);
                if sx < 0 || sy < 0 || sx as usize + 8 > w || sy as usize + 8 > h {
                    *o = (1e9, 1e9);
                    continue;
                }
                let (mut far, mut lean) = (0u32, 0i32);
                for r in 0..8 {
                    let p = &first.y.px[(y + r) * w + x..][..8];
                    let q = &f.y.px[(sy as usize + r) * w + sx as usize..][..8];
                    for (p, q) in p.iter().zip(q) {
                        far += p.abs_diff(*q) as u32;
                        lean += *p as i32 - *q as i32;
                    }
                }
                // Another colour of the same brightness is another thing too.
                let mut hue = [0i32; 2];
                for r in 0..4 {
                    let p = &first.c[(y / 2 + r) * w + x..][..8];
                    let q = &f.c[((sy as usize / 2 + r).min(h / 2 - 1)) * w + (sx as usize / 2 * 2)..][..8];
                    for (i, (p, q)) in p.iter().zip(q).enumerate() {
                        hue[i & 1] += *p as i32 - *q as i32;
                    }
                }
                let hue = (hue[0].abs() + hue[1].abs()) as f32 / 16.0;
                *o = (far as f32 / 64.0, lean.unsigned_abs() as f32 / 64.0 + (hue - 1.5).max(0.0) * 0.5);
            }
        });
        // What two frames of still things differ by; most of the picture is still.
        let mut all: Vec<f32> = unlike.iter().step_by(7).map(|u| u.0).filter(|v| *v < 1e8).collect();
        all.sort_by(f32::total_cmp);
        let usual = all.get(all.len() * 2 / 5).copied().unwrap_or(1.0).clamp(0.6, 1.0f32.max(self.noise * 2.2));
        let sure: Vec<f32> = unlike.iter().map(|(far, lean)| (1.0 - (far / usual - 1.7) / 1.8).clamp(0.0, 1.0) * (1.0 - (lean / usual - 0.6) / 0.9).clamp(0.0, 1.0)).collect();
        let weight = |cx: usize, cy: usize| {
            // Between the blocks' middles, so that no edge of a block shows.
            let (fx, fy) = ((cx as f32 + 0.5) / 4.0 - 0.5, (cy as f32 + 0.5) / 4.0 - 0.5);
            let (x0, y0) = (fx.max(0.0) as usize, fy.max(0.0) as usize);
            let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
            let (kx, ky) = ((fx - x0 as f32).clamp(0.0, 1.0), (fy - y0 as f32).clamp(0.0, 1.0));
            let (a, b) = (sure[y0 * bw + x0] * (1.0 - kx) + sure[y0 * bw + x1] * kx, sure[y1 * bw + x0] * (1.0 - kx) + sure[y1 * bw + x1] * kx);
            // Never more than the block itself allows.
            let own = sure[(cy / 4).min(bh - 1) * bw + (cx / 4).min(bw - 1)];
            ((a * (1.0 - ky) + b * ky).min(own) * ONE as f32 + 0.5) as u16
        };
        let mut ws = vec![0u8; w * h / 4];
        rows(&mut ws, w / 2, |cy, out| out.iter_mut().enumerate().for_each(|(cx, o)| *o = weight(cx, cy) as u8));
        let source = |x: usize, y: usize, ty: usize, tx: usize| {
            let (dx, dy) = to(tx, ty);
            ((x as i32 + dx).clamp(0, w as i32 - 1) as usize, (y as i32 + dy).clamp(0, h as i32 - 1) as usize)
        };
        rows(&mut self.y, w, |y, out| {
            for cx in 0..w / 2 {
                let k = ws[y / 2 * (w / 2) + cx] as u16;
                if k > 0 {
                    let (sx, sy) = source(cx * 2, y, y & !1, cx * 2);
                    let r = &f.y.px[sy * w..][..w];
                    out[cx * 2] += r[sx] as u16 * k;
                    out[cx * 2 + 1] += r[(sx + 1).min(w - 1)] as u16 * k;
                }
            }
        });
        rows(&mut self.c, w, |cy, out| {
            for cx in 0..w / 2 {
                let k = ws[cy * (w / 2) + cx] as u16;
                if k > 0 {
                    let (sx, sy) = source(cx * 2, cy * 2, cy * 2, cx * 2);
                    let at = (sy / 2).min(h / 2 - 1) * w + (sx / 2).min(w / 2 - 1) * 2;
                    out[cx * 2] += f.c[at] as u16 * k;
                    out[cx * 2 + 1] += f.c[at + 1] as u16 * k;
                }
            }
        });
        self.n.iter_mut().zip(&ws).for_each(|(n, k)| *n += k);
        true
    }

    /// The picture, 4 bytes a point, `stride` bytes a row.
    pub fn finish(mut self, light: Light, out: &mut [u8], stride: usize) -> bool {
        let (w, h) = (self.w, self.h);
        if self.first.take().is_none() || stride < w * 4 || out.len() < (h - 1) * stride + w * 4 {
            return false;
        }
        self.small.clear();
        let n = &self.n;
        // Brightness in 256ths of a step.
        let sums = std::mem::take(&mut self.y);
        let mut y = sums;
        rows(&mut y, w, |r, out| out.iter_mut().enumerate().for_each(|(x, v)| *v = (*v as u32 * 256 / n[r / 2 * (w / 2) + x / 2] as u32).min(65535) as u16));
        let sums = std::mem::take(&mut self.c);
        let mut c: Vec<i16> = vec![0; sums.len()];
        rows(&mut c, w, |r, out| {
            for cx in 0..w / 2 {
                let k = n[r * (w / 2) + cx] as i32;
                for i in 0..2 {
                    out[cx * 2 + i] = (sums[r * w + cx * 2 + i] as i32 * 64 / k - 128 * 64) as i16;
                }
            }
        });
        drop(sums);
        let kept = self.n.iter().step_by(31).map(|v| *v as f32).sum::<f32>() / self.n.iter().step_by(31).count() as f32 / ONE as f32;
        let grid = Tones::new(&y, w, h, light);
        // The grain that is left, as bright as it is going to be shown.
        let grainy = self.noise / kept.sqrt() * grid.gain.powf(1.0 / 2.2);
        if grainy > 0.5 {
            c = calm(&c, w, h / 2, (grainy * 6.0).min(26.0) * 64.0);
        }
        let smooth = ((grainy - 0.9) / 2.5).clamp(0.0, 0.85);
        let keen = 0.55 * (1.0 - smooth) + 0.12;
        let core = self.noise / kept.sqrt() * 256.0;
        rows(out, stride, |r, out| {
            if r >= h {
                return;
            }
            let at = |x: usize, y0: usize| y[y0 * w + x] as f32;
            let (up, down) = (r.saturating_sub(1), (r + 1).min(h - 1));
            let (up2, down2) = (r.saturating_sub(2), (r + 2).min(h - 1));
            for x in 0..w {
                let (l, t) = (x.saturating_sub(1), (x + 1).min(w - 1));
                let v = at(x, r);
                let near = [at(l, r), at(t, r), at(x, up), at(x, down), at(l, up), at(t, up), at(l, down), at(t, down)];
                let soft = (v * 4.0 + 2.0 * (near[0] + near[1] + near[2] + near[3]) + near[4] + near[5] + near[6] + near[7]) / 16.0;
                let mut b = v;
                if smooth > 0.0 {
                    // Only what is as bright as this point, give or take the grain.
                    let far = [at(x.saturating_sub(2), r), at((x + 2).min(w - 1), r), at(x, up2), at(x, down2)];
                    let (mut s, mut k) = (v, 1.0);
                    for q in near.iter().chain(&far) {
                        let d = (q - v) / (core * 2.6 + 1.0);
                        let e = (1.0 - d * d).max(0.0);
                        s += q * e;
                        k += e;
                    }
                    b += (s / k - v) * smooth;
                }
                let d = v - soft;
                let past = (d.abs() - core * 0.8).max(0.0).min(256.0 * 14.0);
                b += past.copysign(d) * keen * 2.0;
                let b = (b / 65280.0).clamp(0.0, 1.0);
                let g = grid.at(x, r, b);
                // Colour between its own points.
                let (fx, fy) = ((x as f32 - 0.5) * 0.5, (r as f32 - 0.5) * 0.5);
                let (x0, y0) = (fx.max(0.0) as usize, fy.max(0.0) as usize);
                let (x1, y1) = ((x0 + 1).min(w / 2 - 1), (y0 + 1).min(h / 2 - 1));
                let (kx, ky) = ((fx - x0 as f32).max(0.0), (fy - y0 as f32).max(0.0));
                let uv = |i: usize| {
                    let q = |x: usize, y: usize| c[y * w + x * 2 + i] as f32;
                    ((q(x0, y0) * (1.0 - kx) + q(x1, y0) * kx) * (1.0 - ky) + (q(x0, y1) * (1.0 - kx) + q(x1, y1) * kx) * ky) / (64.0 * 255.0)
                };
                let (u, v) = (uv(0) * 1.06 * g, uv(1) * 1.06 * g);
                let b0 = b;
                let b = b * g;
                let rgb = [b + 1.402 * v, b - 0.344136 * u - 0.714136 * v, b + 1.772 * u];
                // One colour at its end pulls the point towards white, not into another hue.
                let top = rgb[0].max(rgb[1]).max(rgb[2]);
                let o = &mut out[x * 4..x * 4 + 4];
                // White is only what was white already; a bright wall keeps its last steps.
                let burnt = ((b0 - 0.95) / 0.045).clamp(0.0, 1.0);
                let soft_top = if top > 0.92 { 0.92 + 0.08 * (1.0 - (-(top - 0.92) / 0.08).exp()) } else { top };
                let fall = soft_top + (top.min(1.0) - soft_top) * burnt;
                let (k, lift) = if top > 0.92 { (fall / top, ((top - 1.0) * 0.7).clamp(0.0, 0.5)) } else { (1.0, 0.0) };
                for i in 0..3 {
                    let q = rgb[i].max(0.0) * k;
                    o[i] = ((q + (fall - q) * lift) * 255.0 + 0.5) as u8;
                }
                o[3] = 255;
            }
        });
        true
    }
}

/// Straight up to `k`, then bent so that `top` becomes white and no more.
fn bend(x: f32, k: f32, top: f32) -> f32 {
    if x <= k || top <= 1.0 {
        return x.min(1.0);
    }
    let t = ((x - k) / (top - k)).min(1.0);
    k + (1.0 - k) * (1.0 - (1.0 - t).powf((top - k) / (1.0 - k)))
}

/// The grain: how a point differs from what its neighbours say, where little happens.
fn grain(p: &Plane) -> f32 {
    let mut count = [0u32; 256];
    let mut all = 0;
    for y in (1..p.h - 1).step_by(5) {
        for x in (1..p.w - 1).step_by(3) {
            let at = |x: usize, y: usize| p.px[y * p.w + x] as i32;
            let v = at(x, y);
            if (6..250).contains(&v) {
                // Weights 1 −2 1 both ways: 6 times the grain's spread.
                let d = (at(x - 1, y - 1) + at(x + 1, y - 1) + at(x - 1, y + 1) + at(x + 1, y + 1) - 2 * (at(x, y - 1) + at(x, y + 1) + at(x - 1, y) + at(x + 1, y)) + 4 * v).unsigned_abs();
                count[(d / 2).min(255) as usize] += 1;
                all += 1;
            }
        }
    }
    let mut seen = 0;
    let mid = count.iter().position(|c| { seen += c; seen * 5 >= all * 2 }).unwrap_or(0) as f32 * 2.0 + 0.5;
    // Two fifths of a normal spread lie within 0.52 of it.
    (mid / 0.52 / 6.0).clamp(0.2, 20.0)
}

/// Colour specks out, the edges of colours left.
fn calm(c: &[i16], w: usize, h: usize, most: f32) -> Vec<i16> {
    let mut out = vec![0; c.len()];
    rows(&mut out, w, |y, out| {
        for x in 0..w / 2 {
            let (u, v) = (c[y * w + x * 2] as f32, c[y * w + x * 2 + 1] as f32);
            let (mut su, mut sv, mut k) = (u, v, 1.0);
            for dy in [-3i32, -1, 0, 1, 3] {
                for dx in [-3i32, -1, 0, 1, 3] {
                    let at = (y as i32 + dy).clamp(0, h as i32 - 1) as usize * w + (x as i32 + dx).clamp(0, w as i32 / 2 - 1) as usize * 2;
                    let (a, b) = (c[at] as f32, c[at + 1] as f32);
                    let e = (1.0 - ((a - u).abs() + (b - v).abs()) / most).max(0.0);
                    su += a * e;
                    sv += b * e;
                    k += e;
                }
            }
            out[x * 2] = (su / k) as i16;
            out[x * 2 + 1] = (sv / k) as i16;
        }
    });
    out
}

/// How much brighter each part of the picture becomes: by its surroundings,
/// so a dark room and the window in it are both seen and nothing glows at the edges.
struct Tones {
    /// Grid of places and of brightness.
    n: (usize, usize),
    step: f32,
    g: Vec<f32>,
    gain: f32,
}

const LEVELS: usize = 12;

impl Tones {
    fn new(y: &[u16], w: usize, h: usize, light: Light) -> Tones {
        let step = (w.max(h) as f32 / 40.0).max(8.0);
        let n = ((w as f32 / step) as usize + 2, (h as f32 / step) as usize + 2);
        let mut sum = vec![(0f32, 0f32); n.0 * n.1 * LEVELS];
        let mut seen = [0u32; 256];
        for r in (0..h).step_by(4) {
            for x in (0..w).step_by(4) {
                let b = y[r * w + x] as f32 / 65280.0;
                seen[(b * 255.0) as usize & 255] += 1;
                let at = ((r as f32 / step + 0.5) as usize * n.0 + (x as f32 / step + 0.5) as usize) * LEVELS + (b * (LEVELS - 1) as f32 + 0.5) as usize;
                sum[at].0 += b;
                sum[at].1 += 1.0;
            }
        }
        for (stride, len) in [(1, LEVELS), (LEVELS, n.0), (LEVELS * n.0, n.1)] {
            for _ in 0..if stride == 1 { 1 } else { 2 } {
                let was = sum.clone();
                for (i, s) in sum.iter_mut().enumerate() {
                    let at = i / stride % len;
                    let (a, b) = (if at > 0 { was[i - stride] } else { was[i] }, if at + 1 < len { was[i + stride] } else { was[i] });
                    *s = ((a.0 + 2.0 * was[i].0 + b.0) / 4.0, (a.1 + 2.0 * was[i].1 + b.1) / 4.0);
                }
            }
        }
        // The brightness that makes the middle of the picture a middle one.
        let all: u32 = seen.iter().sum::<u32>().max(1);
        let lin = |v: f32| v.powf(2.2);
        let mean = (seen.iter().enumerate().map(|(i, c)| *c as f32 * (lin(i as f32 / 255.0) + 0.002).ln()).sum::<f32>() / all as f32).exp();
        // A little towards the middle, not all the way: a night stays a night.
        let asked = (0.14 / (mean * light.gain)).powf(0.45).clamp(0.85, light.most.max(1.0));
        let gain = light.gain * asked;
        let e = gain.powf(1.0 / 2.2);
        let mut g = vec![1.0; sum.len()];
        for (i, (s, k)) in sum.iter().enumerate() {
            let own = (i % LEVELS) as f32 / (LEVELS - 1) as f32;
            let base = if *k > 0.01 { s / k } else { own }.clamp(0.004, 1.0);
            let x = base * e;
            // Shadows a little up, lights bent under white.
            let lifted = x * (1.0 + 0.22 * (1.0 - (x / 0.42).min(1.0)).powi(2) * (e.min(1.6)));
            g[i] = bend(lifted, 0.6, e) / base;
        }
        Tones { n, step, g, gain }
    }

    fn at(&self, x: usize, y: usize, b: f32) -> f32 {
        let (fx, fy, fb) = (x as f32 / self.step, y as f32 / self.step, b * (LEVELS - 1) as f32);
        let (x0, y0, b0) = (fx as usize, fy as usize, (fb as usize).min(LEVELS - 2));
        let (kx, ky, kb) = (fx - x0 as f32, fy - y0 as f32, fb - b0 as f32);
        let q = |x: usize, y: usize| {
            let i = (y.min(self.n.1 - 1) * self.n.0 + x.min(self.n.0 - 1)) * LEVELS + b0;
            self.g[i] * (1.0 - kb) + self.g[i + 1] * kb
        };
        (q(x0, y0) * (1.0 - kx) + q(x0 + 1, y0) * kx) * (1.0 - ky) + (q(x0, y0 + 1) * (1.0 - kx) + q(x0 + 1, y0 + 1) * kx) * ky
    }
}

/// What is not the figure, out of focus as behind a wide lens. `mask` is
/// `mw`×`mh`, 255 on the figure; `strength` 0…1.
pub fn blur_behind(px: &mut [u8], stride: usize, w: usize, h: usize, mask: &[u8], mw: usize, mh: usize, strength: f32) {
    if mask.len() < mw * mh || mw < 2 || mh < 2 || px.len() < (h - 1) * stride + w * 4 {
        return;
    }
    let of = |x: f32, y: f32| {
        let (fx, fy) = ((x * mw as f32 - 0.5).clamp(0.0, mw as f32 - 1.001), (y * mh as f32 - 0.5).clamp(0.0, mh as f32 - 1.001));
        let (x0, y0) = (fx as usize, fy as usize);
        let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
        let q = |x: usize, y: usize| mask[y.min(mh - 1) * mw + x.min(mw - 1)] as f32 / 255.0;
        (q(x0, y0) * (1.0 - kx) + q(x0 + 1, y0) * kx) * (1.0 - ky) + (q(x0, y0 + 1) * (1.0 - kx) + q(x0 + 1, y0 + 1) * kx) * ky
    };
    // Small, in true light so that lamps become discs, without the figure's own colours.
    let k = (w.max(h) / 720).max(1);
    let (sw, sh) = (w / k, h / k);
    let mut small = vec![[0f32; 4]; sw * sh];
    {
        let px = &*px;
        rows(&mut small, sw, |y, out| {
            for (x, o) in out.iter_mut().enumerate() {
                let mut s = [0f32; 3];
                for r in 0..k {
                    for q in 0..k {
                        let p = &px[(y * k + r) * stride + (x * k + q) * 4..];
                        (0..3).for_each(|i| s[i] += (p[i] as f32 / 255.0).powi(2));
                    }
                }
                let free = (1.0 - of((x as f32 + 0.5) / sw as f32, (y as f32 + 0.5) / sh as f32) * 1.15).clamp(0.002, 1.0);
                let m = (s[0] + s[1] + s[2]) / (3 * k * k) as f32;
                // What is almost white was brighter than the picture can say.
                let glow = 1.0 + ((m - 0.72) / 0.28).max(0.0).powi(2) * 5.0;
                *o = [s[0] / (k * k) as f32 * glow * free, s[1] / (k * k) as f32 * glow * free, s[2] / (k * k) as f32 * glow * free, free];
            }
        });
    }
    let radius = (sw.max(sh) as f32 / 34.0 * strength.clamp(0.1, 1.0)).max(1.0) as i32;
    // A disc by its rows, each a difference of two sums.
    let mut sums = vec![[0f64; 4]; (sw + 1) * sh];
    rows(&mut sums, sw + 1, |y, out| {
        for x in 0..sw {
            for i in 0..4 {
                out[x + 1][i] = out[x][i] + small[y * sw + x][i] as f64;
            }
        }
    });
    let mut soft = vec![[0f32; 3]; sw * sh];
    rows(&mut soft, sw, |y, out| {
        for (x, o) in out.iter_mut().enumerate() {
            let mut s = [0f64; 4];
            for dy in -radius..=radius {
                let yy = y as i32 + dy;
                if yy < 0 || yy >= sh as i32 {
                    continue;
                }
                let half = ((radius * radius - dy * dy) as f32).sqrt() as i32;
                let (a, b) = ((x as i32 - half).max(0) as usize, (x as i32 + half + 1).min(sw as i32) as usize);
                let r = &sums[yy as usize * (sw + 1)..];
                (0..4).for_each(|i| s[i] += r[b][i] - r[a][i]);
            }
            (0..3).for_each(|i| o[i] = ((s[i] / s[3].max(1e-6)) as f32).min(1.0).sqrt());
        }
    });
    drop((sums, small));
    rows(px, stride, |y, out| {
        if y >= h {
            return;
        }
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let m = of(u, v);
            let m = m * m * (3.0 - 2.0 * m);
            if m > 0.995 {
                continue;
            }
            let (fx, fy) = ((u * sw as f32 - 0.5).clamp(0.0, sw as f32 - 1.0), (v * sh as f32 - 0.5).clamp(0.0, sh as f32 - 1.0));
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
            for i in 0..3 {
                let q = |x: usize, y: usize| soft[y * sw + x][i];
                let b = (q(x0, y0) * (1.0 - kx) + q(x1, y0) * kx) * (1.0 - ky) + (q(x0, y1) * (1.0 - kx) + q(x1, y1) * kx) * ky;
                let p = &mut out[x * 4 + i];
                *p = (*p as f32 * m + b * 255.0 * (1.0 - m) + 0.5) as u8;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 640;
    const H: usize = 480;

    struct Dice(u32);
    impl Dice {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32
        }
        /// About normal, spread 1.
        fn noise(&mut self) -> f32 {
            (0..6).map(|_| self.next()).sum::<f32>() * 1.414 - 4.243
        }
    }

    /// Something with edges everywhere; darker on the left, a white window on the right.
    fn scene(x: f32, y: f32) -> f32 {
        let base = if x > 480.0 { 205.0 } else { 40.0 + x * 0.12 };
        base + 14.0 * (x * 0.21).sin() * (y * 0.17).cos() + 9.0 * ((x * 0.05 + y * 0.08).sin() > 0.0) as u8 as f32
    }

    fn frame(shift: (f32, f32), ball: Option<f32>, spread: f32, seed: u32) -> Vec<u8> {
        let mut d = Dice(seed * 7919 + 1);
        let mut out = vec![128; W * H * 3 / 2];
        for y in 0..H {
            for x in 0..W {
                let mut v = scene(x as f32 + shift.0, y as f32 + shift.1);
                if ball.is_some_and(|b| (x as f32 - b).powi(2) + (y as f32 - 240.0).powi(2) < 900.0) {
                    v = 230.0;
                }
                out[y * W + x] = (v + d.noise() * spread).round().clamp(0.0, 255.0) as u8;
            }
        }
        out
    }

    fn add(b: &mut Burst, f: &[u8]) -> bool {
        let c = &f[W * H..];
        b.add(Raw { px: f, stride: W, step: 1 }, Raw { px: c, stride: W, step: 2 }, Raw { px: &c[1..], stride: W, step: 2 })
    }

    /// Spread around what is true, away from the borders and the ball's way.
    fn error(b: &Burst, x0: usize, x1: usize) -> f32 {
        let (mut s, mut n) = (0.0, 0.0);
        for y in 40..H - 40 {
            for x in x0..x1 {
                let v = b.y[y * W + x] as f32 / b.n[y / 2 * (W / 2) + x / 2] as f32;
                s += (v - scene(x as f32, y as f32)).powi(2);
                n += 1.0;
            }
        }
        (s / n as f32).sqrt()
    }

    #[test]
    fn a_shaking_hand_and_grain() {
        let mut b = Burst::new(W, H);
        assert!(add(&mut b, &frame((0.0, 0.0), None, 6.0, 1)));
        let one = error(&b, 40, 600);
        for (i, s) in [(5.0, -3.0), (11.0, 7.0), (-9.0, 14.0), (22.0, -18.0), (3.0, 3.0), (-30.0, 6.0), (1.0, 0.0)].into_iter().enumerate() {
            assert!(add(&mut b, &frame(s, None, 6.0, i as u32 + 2)));
        }
        let all = error(&b, 40, 600);
        // Eight frames could at best take it down to 0.35 of what it was.
        assert!(all < one * 0.5, "{one} → {all}");
    }

    #[test]
    fn what_moves_leaves_no_ghost() {
        let mut b = Burst::new(W, H);
        for i in 0..6 {
            add(&mut b, &frame((i as f32, 0.0), Some(120.0 + 45.0 * i as f32), 4.0, i + 1));
        }
        let at = |x: usize| b.y[240 * W + x] as f32 / b.n[120 * (W / 2) + x / 2] as f32;
        assert!(at(120) > 215.0, "the ball stays whole: {}", at(120));
        for x in [200, 255, 300, 345] {
            assert!((at(x) - scene(x as f32, 240.0)).abs() < 16.0, "a ghost at {x}: {} for {}", at(x), scene(x as f32, 240.0));
        }
    }

    #[test]
    fn shadows_come_up_and_the_window_stays() {
        let mut b = Burst::new(W, H);
        for i in 0..4 {
            add(&mut b, &frame((0.0, 0.0), None, 3.0, i + 1));
        }
        let mut out = vec![0; W * H * 4];
        assert!(b.finish(Light { gain: 2.0, most: 1.6 }, &mut out, W * 4));
        let mean = |x0: usize, x1: usize| {
            let v: Vec<f32> = (100..380).flat_map(|y| (x0..x1).map(move |x| (y * W + x) * 4)).map(|i| out[i + 1] as f32).collect();
            v.iter().sum::<f32>() / v.len() as f32
        };
        let (dark, window) = (mean(60, 200), mean(520, 620));
        assert!(dark > 75.0, "dark {dark}");
        assert!((205.0..252.0).contains(&window), "window {window}");
        let white = (0..W * H).filter(|i| out[i * 4 + 1] == 255).count();
        assert!(white < W * H / 100, "{white} points burnt out");
        // No glow of the window on the wall next to it.
        assert!(mean(440, 470) < mean(300, 330) * 1.35);
    }

    #[test]
    fn only_what_is_behind_is_blurred() {
        let mut px: Vec<u8> = (0..W * H).flat_map(|i| if (i % W / 8 + i / W / 8) % 2 == 0 { [20, 20, 20, 255] } else { [220, 220, 220, 255] }).collect();
        let was = px.clone();
        let mask: Vec<u8> = (0..64 * 48).map(|i| if (20..44).contains(&(i % 64)) { 255 } else { 0 }).collect();
        blur_behind(&mut px, W * 4, W, H, &mask, 64, 48, 1.0);
        let i = (200 * W + 320) * 4;
        assert_eq!(px[i..i + 32], was[i..i + 32]);
        let row = &px[(200 * W + 40) * 4..(200 * W + 120) * 4];
        let (lo, hi) = row.chunks(4).fold((255, 0), |(l, h), p| (p[0].min(l), p[0].max(h)));
        assert!(hi - lo < 40, "{lo}…{hi}");
    }

    #[test]
    fn a_colour_as_bright_as_what_is_behind_leaves_no_smear() {
        let mut b = Burst::new(W, H);
        for i in 0..5usize {
            let mut f = frame((0.0, 0.0), None, 3.0, i as u32 + 1);
            for y in 100..160 {
                for x in 0..30 {
                    let at = W * H + y * W + (60 + i * 30 + x) * 2;
                    (f[at], f[at + 1]) = (90, 190);
                }
            }
            add(&mut b, &f);
        }
        let at = |x: usize| b.c[130 * W + x * 2 + 1] as f32 / b.n[130 * (W / 2) + x] as f32;
        assert!(at(75) > 180.0, "{}", at(75));
        for x in [105, 135, 165, 195] {
            assert!((at(x) - 128.0).abs() < 8.0, "at {x}: {}", at(x));
        }
    }

    #[test]
    fn burnt_out_stays_white() {
        let mut b = Burst::new(W, H);
        let mut f = frame((0.0, 0.0), None, 2.0, 1);
        (0..H).for_each(|y| f[y * W + 400..(y + 1) * W].fill(255));
        add(&mut b, &f);
        let mut out = vec![0; W * H * 4];
        assert!(b.finish(Light { gain: 2.0, most: 1.5 }, &mut out, W * 4));
        assert!(out[(240 * W + 560) * 4 + 1] > 250, "{}", out[(240 * W + 560) * 4 + 1]);
    }

    #[test]
    fn a_frame_that_is_too_short_is_refused() {
        let mut b = Burst::new(W, H);
        assert!(!b.add(Raw { px: &[0; 100], stride: W, step: 1 }, Raw { px: &[], stride: W, step: 2 }, Raw { px: &[], stride: W, step: 2 }));
        assert!(!b.finish(Light { gain: 1.0, most: 1.0 }, &mut [], 0));
    }
}
