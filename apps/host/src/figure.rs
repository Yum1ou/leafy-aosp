//! Finds the figure in a picture, on the phone itself: U²-Net-p run step by
//! step (`tools/figure.py` wrote them down). A second or two on a phone.

use std::collections::HashMap;

/// The steps and weights.
pub static NET: &[u8] = include_bytes!("../assets/figure.bin");

/// The side of the square the net looks at.
pub const SIDE: usize = 320;

struct Map {
    c: usize,
    h: usize,
    w: usize,
    v: Vec<f32>,
}

fn half(b: u16) -> f32 {
    let (s, e, m) = ((b as u32 & 0x8000) << 16, (b as u32 >> 10) & 31, b as u32 & 0x3ff);
    let v = match e {
        0 => m as f32 * f32::from_bits(0x3380_0000),
        _ => f32::from_bits((e + 112) << 23 | m << 13),
    };
    f32::from_bits(v.to_bits() | s)
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8)
}

fn conv(a: &Map, w: &[f32], bias: &[f32], out: usize, k: usize, gap: usize) -> Map {
    let (h, wide) = (a.h, a.w);
    let mut v = vec![0f32; out * h * wide];
    let r = (k / 2 * gap) as isize;
    let next = std::sync::Mutex::new(v.chunks_mut(h * wide).enumerate());
    std::thread::scope(|s| {
        for _ in 0..threads() {
            s.spawn(|| loop {
                let Some((o, plane)) = next.lock().unwrap().next() else { break };
                plane.fill(bias[o]);
                for y in 0..h {
                    let row = &mut plane[y * wide..(y + 1) * wide];
                    for i in 0..a.c {
                        for ky in 0..k {
                            let sy = y as isize + (ky * gap) as isize - r;
                            if sy < 0 || sy >= h as isize {
                                continue;
                            }
                            let from = &a.v[(i * h + sy as usize) * wide..][..wide];
                            for kx in 0..k {
                                let f = w[((o * a.c + i) * k + ky) * k + kx];
                                let dx = (kx * gap) as isize - r;
                                if dx.unsigned_abs() >= wide {
                                    continue;
                                }
                                let (to, from) = if dx < 0 { (&mut row[-dx as usize..], from) } else { (&mut row[..], &from[dx as usize..]) };
                                for (t, f2) in to.iter_mut().zip(from) {
                                    *t += f * f2;
                                }
                            }
                        }
                    }
                }
            });
        }
    });
    Map { c: out, h, w: wide, v }
}

fn pool(a: &Map) -> Map {
    let (h, w) = (a.h.div_ceil(2), a.w.div_ceil(2));
    let mut v = Vec::with_capacity(a.c * h * w);
    for c in 0..a.c {
        let p = &a.v[c * a.h * a.w..];
        for y in 0..h {
            for x in 0..w {
                let mut m = f32::MIN;
                for yy in 2 * y..(2 * y + 2).min(a.h) {
                    for xx in 2 * x..(2 * x + 2).min(a.w) {
                        m = m.max(p[yy * a.w + xx]);
                    }
                }
                v.push(m);
            }
        }
    }
    Map { c: a.c, h, w, v }
}

/// Between which two of `from` points stands each of `to`, and how far.
fn between(from: usize, to: usize) -> Vec<(usize, usize, f32)> {
    (0..to)
        .map(|i| {
            let p = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, (from - 1) as f32);
            (p as usize, (p as usize + 1).min(from - 1), p.fract())
        })
        .collect()
}

fn size(a: &Map, h: usize, w: usize) -> Map {
    let (ys, xs) = (between(a.h, h), between(a.w, w));
    let mut v = Vec::with_capacity(a.c * h * w);
    for c in 0..a.c {
        let p = &a.v[c * a.h * a.w..];
        for &(y0, y1, fy) in &ys {
            for &(x0, x1, fx) in &xs {
                let top = p[y0 * a.w + x0] * (1.0 - fx) + p[y0 * a.w + x1] * fx;
                let low = p[y1 * a.w + x0] * (1.0 - fx) + p[y1 * a.w + x1] * fx;
                v.push(top * (1.0 - fy) + low * fy);
            }
        }
    }
    Map { c: a.c, h, w, v }
}

fn run(net: &[u8], input: Map) -> Option<Map> {
    let n = u32::from_le_bytes(net.get(..4)?.try_into().ok()?) as usize;
    let steps: Vec<Vec<&str>> = std::str::from_utf8(net.get(4..4 + n)?).ok()?.lines().map(|l| l.split(' ').collect()).collect();
    let mut data = net[4 + n..].chunks_exact(2).map(|b| half(u16::from_le_bytes([b[0], b[1]])));
    let num = |s: &Vec<&str>, i: usize| s.get(i).and_then(|v| v.parse::<usize>().ok());
    // When each map is last wanted: then its memory goes.
    let mut last: HashMap<usize, usize> = HashMap::new();
    let ins = |s: &Vec<&str>| -> Vec<usize> { (2..if matches!(s[0], "conv" | "size") { 3 } else { s.len() }).filter_map(|i| num(s, i)).collect() };
    for (at, s) in steps.iter().enumerate() {
        for i in ins(s) {
            last.insert(i, at);
        }
    }
    let mut maps: HashMap<usize, Map> = HashMap::from([(0, input)]);
    let mut end = 0;
    for (at, s) in steps.iter().enumerate() {
        end = num(s, 1)?;
        let from = ins(s);
        let first = maps.get(from.first()?)?;
        let out = match s[0] {
            "conv" => {
                let (cin, cout, k, gap) = (num(s, 3)?, num(s, 4)?, num(s, 5)?, num(s, 6)?);
                let w: Vec<f32> = data.by_ref().take(cin * cout * k * k).collect();
                let b: Vec<f32> = data.by_ref().take(cout).collect();
                (first.c == cin && w.len() == cin * cout * k * k && b.len() == cout).then(|| conv(first, &w, &b, cout, k, gap))?
            }
            "relu" | "sigmoid" => {
                let v = if s[0] == "relu" { first.v.iter().map(|v| v.max(0.0)).collect() } else { first.v.iter().map(|v| 1.0 / (1.0 + (-v).exp())).collect() };
                Map { c: first.c, h: first.h, w: first.w, v }
            }
            "pool" => pool(first),
            "size" => size(first, num(s, 3)?, num(s, 4)?),
            "add" => Map { c: first.c, h: first.h, w: first.w, v: first.v.iter().zip(&maps.get(&from[1])?.v).map(|(a, b)| a + b).collect() },
            "join" => {
                let mut o = Map { c: 0, h: first.h, w: first.w, v: Vec::new() };
                for i in &from {
                    let m = maps.get(i)?;
                    o.c += m.c;
                    o.v.extend_from_slice(&m.v);
                }
                o
            }
            _ => return None,
        };
        maps.insert(end, out);
        for i in from {
            if last.get(&i) == Some(&at) {
                maps.remove(&i);
            }
        }
    }
    maps.remove(&end)
}

/// How much each point belongs to the figure, `w`×`h`, from RGBA points.
pub fn mask(net: &[u8], rgba: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let top = rgba.chunks_exact(4).flat_map(|p| &p[..3]).copied().max()?.max(1) as f32;
    let mut small = Map { c: 3, h: SIDE, w: SIDE, v: vec![0.0; 3 * SIDE * SIDE] };
    for y in 0..SIDE {
        let (y0, y1) = (y * h / SIDE, ((y + 1) * h / SIDE).max(y * h / SIDE + 1).min(h));
        for x in 0..SIDE {
            let (x0, x1) = (x * w / SIDE, ((x + 1) * w / SIDE).max(x * w / SIDE + 1).min(w));
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for yy in y0..y1 {
                for p in rgba[(yy * w + x0) * 4..(yy * w + x1) * 4].chunks_exact(4) {
                    (0..3).for_each(|c| sum[c] += p[c] as u32);
                    n += 1;
                }
            }
            for c in 0..3 {
                let (mean, spread) = ([0.485, 0.456, 0.406][c], [0.229, 0.224, 0.225][c]);
                small.v[(c * SIDE + y) * SIDE + x] = (sum[c] as f32 / n.max(1) as f32 / top - mean) / spread;
            }
        }
    }
    let m = run(net, small)?;
    let (low, high) = m.v.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    // Nothing stands out: no figure.
    if high < 0.4 {
        return Some(vec![0; w * h]);
    }
    let big: Vec<f32> = size(&m, h, w).v.iter().map(|v| ((v - low) / (high - low)).clamp(0.0, 1.0)).collect();
    let light: Vec<f32> = rgba.chunks_exact(4).take(w * h).map(|p| (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0).collect();
    let fine = snap(&light, &big, w, h, (w.min(h) / 60).max(2), 0.0004);
    Some(fine.iter().map(|v| {
        // The net's doubts become an edge, not a haze.
        let t = ((v - 0.2) / 0.6).clamp(0.0, 1.0);
        (t * t * (3.0 - 2.0 * t) * 255.0) as u8
    }).collect())
}

/// The mean of the square around each point.
fn soft(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |v: &[f32], w: usize, h: usize| {
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            let row = &v[y * w..(y + 1) * w];
            let (mut sum, mut n) = (row[..r.min(w)].iter().sum::<f32>(), r.min(w));
            for x in 0..w {
                if x + r < w {
                    sum += row[x + r];
                    n += 1;
                }
                if x > r {
                    sum -= row[x - r - 1];
                    n -= 1;
                }
                // Turned on its side for the next pass.
                out[x * h + y] = sum / n as f32;
            }
        }
        out
    };
    pass(&pass(v, w, h), h, w)
}

/// A rough mask drawn to the edges of the picture (He's guided filter).
fn snap(light: &[f32], mask: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Vec<f32> {
    let times = |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
    let (mi, mp) = (soft(light, w, h, r), soft(mask, w, h, r));
    let (ii, ip) = (soft(&times(light, light), w, h, r), soft(&times(light, mask), w, h, r));
    let a: Vec<f32> = (0..w * h).map(|i| (ip[i] - mi[i] * mp[i]) / (ii[i] - mi[i] * mi[i] + eps)).collect();
    let b: Vec<f32> = (0..w * h).map(|i| mp[i] - a[i] * mi[i]).collect();
    let (a, b) = (soft(&a, w, h, r), soft(&b, w, h, r));
    (0..w * h).map(|i| a[i] * light[i] + b[i]).collect()
}
