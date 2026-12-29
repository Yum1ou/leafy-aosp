//! What changed between two frames. Taken as it is from LeafyUI's Wayland
//! host (`leafy-appwin/src/host.rs`).

use leafy_core::layout::Rect;
use leafy_core::theme::Theme;
use leafy_render::Scene;

/// One command of a frame, for comparing it with the next.
#[derive(Clone, Copy)]
pub(crate) struct Sig {
    /// Everything about it, and the pixels it can touch.
    full: u64,
    bounds: [i32; 4],
    /// The same without how far down it is; none: it cannot be moved.
    look: Option<u64>,
    top: f32,
    clip: Option<[i32; 4]>,
    /// One colour all over: where, and its roundest corner.
    flat: Option<(Rect, f32)>,
}

/// A part of the window that only moved since the last frame.
pub(crate) struct Shift {
    pub(crate) region: [i32; 4],
    /// Pixels down (up: below zero).
    pub(crate) by: i32,
    /// What has to be painted after moving it, in it and outside.
    pub(crate) boxes: Vec<[i32; 4]>,
}

/// Did a list scroll? Its picture is then moved, and only what came into view
/// (and what stands still over it) is painted: a tenth of the window instead
/// of all of it.
pub(crate) fn shifted(prev: &[Sig], next: &[Sig], w: i32, h: i32) -> Option<Shift> {
    use std::collections::HashMap;
    // How far each thing that looks the same went, by the area it is cut to.
    let mut was: HashMap<(u64, Option<[i32; 4]>), Vec<f32>> = HashMap::new();
    for s in prev {
        if let Some(look) = s.look {
            was.entry((look, s.clip)).or_default().push(s.top);
        }
    }
    let mut votes: HashMap<(Option<[i32; 4]>, i32), u32> = HashMap::new();
    for s in next {
        let Some(tops) = s.look.and_then(|l| was.get(&(l, s.clip))) else { continue };
        for t in tops {
            let d = s.top - t;
            if d.abs() >= 0.9 && (d - d.round()).abs() < 0.03 {
                *votes.entry((s.clip, d.round() as i32)).or_default() += 1;
            }
        }
    }
    let ((clip, by), n) = votes.into_iter().max_by_key(|((_, d), n)| (*n, -d.abs()))?;
    if n < 4 {
        return None;
    }
    let meet = |a: [i32; 4], b: [i32; 4]| [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    let some = |b: &[i32; 4]| b[2] > b[0] && b[3] > b[1];
    let went = |s: &Sig, t: &Sig| s.look.is_some() && s.look == t.look && s.clip == clip && t.clip == clip && (t.top - s.top - by as f32).abs() < 0.03;
    // Pair what moved, in order (a list keeps its order).
    let (mut gone, mut come) = (vec![false; prev.len()], vec![false; next.len()]);
    let mut by_look: HashMap<u64, std::collections::VecDeque<usize>> = HashMap::new();
    for (i, s) in prev.iter().enumerate().filter(|(_, s)| s.clip == clip) {
        if let Some(l) = s.look {
            by_look.entry(l).or_default().push_back(i);
        }
    }
    let mut order = 0;
    for (j, t) in next.iter().enumerate().filter(|(_, t)| t.clip == clip) {
        let Some(q) = t.look.and_then(|l| by_look.get_mut(&l)) else { continue };
        if let Some(at) = q.iter().position(|i| *i >= order && went(&prev[*i], t)) {
            let i = q.remove(at)?;
            (gone[i], come[j], order) = (true, true, i);
        }
    }
    // Cut to an area, that is what moves; else as wide as what does.
    let window = [0, 0, w, h];
    let region = match clip {
        Some(c) => meet(c, window),
        None => {
            let all = prev.iter().zip(&gone).chain(next.iter().zip(&come)).filter(|(_, m)| **m).map(|(s, _)| s.bounds);
            let x = all.fold((w, 0), |x, b| (x.0.min(b[0]), x.1.max(b[2])));
            meet([x.0, 0, x.1, h], window)
        }
    };
    if !some(&region) || by.abs() * 2 > region[3] - region[1] {
        return None;
    }
    // One colour under all of it stays as it is wherever it is moved from.
    let even = |s: &Sig| {
        s.flat.is_some_and(|(r, k)| {
            let (x0, y0, x1, y1) = (region[0] as f32, region[1] as f32, region[2] as f32, region[3] as f32);
            let inside = x0 >= r.x && x1 <= r.right() && y0 >= r.y && y1 <= r.bottom();
            inside && (y0 >= r.y + k && y1 <= r.bottom() - k || x0 >= r.x + k && x1 <= r.right() - k)
        }) && s.clip.is_none_or(|c| meet(c, region) == region)
    };
    let mut boxes = Vec::new();
    // What came into view.
    boxes.push(if by > 0 { [region[0], region[1], region[2], region[1] + by] } else { [region[0], region[3] + by, region[2], region[3]] });
    let mut count: HashMap<(u64, [i32; 4]), i32> = HashMap::new();
    for s in prev.iter().zip(&gone).filter(|(_, m)| !**m).map(|(s, _)| s) {
        *count.entry((s.full, s.bounds)).or_default() += 1;
        if !even(s) {
            // Its picture went along: gone from there.
            let b = meet(s.bounds, region);
            boxes.push(meet([b[0], b[1] + by, b[2], b[3] + by], region));
        }
    }
    for s in next.iter().zip(&come).filter(|(_, m)| !**m).map(|(s, _)| s) {
        *count.entry((s.full, s.bounds)).or_default() -= 1;
        if !even(s) {
            boxes.push(meet(s.bounds, region));
        }
    }
    // Changes anywhere, as in `damage`.
    boxes.extend(count.into_iter().filter(|(_, n)| *n != 0).map(|((_, b), _)| meet(b, window)));
    boxes.retain(some);
    let boxes = merged(boxes);
    let area = |b: &[i32; 4]| (b[2] - b[0]) as i64 * (b[3] - b[1]) as i64;
    (boxes.iter().map(area).sum::<i64>() * 2 <= w as i64 * h as i64).then_some(Shift { region, by, boxes })
}

/// A quick hash of a few numbers (the standard one resists attackers, which
/// nobody needs here, and took most of the time of a small change).
pub(crate) struct Quick(u64);

impl std::hash::Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u32(*b as u32));
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u32(v as u32);
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(5) ^ v as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u32(v as u32);
        self.write_u32((v as u64 >> 32) as u32);
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}

/// A fingerprint of each command (what it draws, not where it sits in the
/// list) and the pixels it can touch.
pub(crate) fn signatures(scene: &Scene) -> Vec<Sig> {
    use leafy_render::{Cmd, Corners};
    use std::hash::{Hash, Hasher};
    // Fields hashed as bits, not through `Debug` text: this runs for every
    // command of every frame (a `format!` each was ~1 ms a frame).
    fn rect(h: &mut Quick, r: Rect) {
        [r.x, r.y, r.w, r.h].iter().for_each(|v| h.write_u32(v.to_bits()));
    }
    fn corners(h: &mut Quick, c: Corners) {
        [c.tl, c.tr, c.br, c.bl].iter().for_each(|v| h.write_u32(v.to_bits()));
    }
    fn color(h: &mut Quick, c: leafy_core::Color) {
        h.write_u32(u32::from_le_bytes([c.r, c.g, c.b, c.a]));
    }
    let mut out = Vec::with_capacity(scene.cmds.len());
    for cmd in &scene.cmds {
        let mut h = Quick(0);
        let mut grow = 2.0;
        // The same look wherever down the window it is: sizes and what is
        // inside, from the command's own top. Rounded, as moving a number
        // changes its last digits.
        let mut look = Quick(0);
        let top = cmd.rect().y;
        let mut loose = true;
        let mut flat = None;
        let near = |v: f32| (v * 32.0).round() as i32 as u32;
        match cmd {
            Cmd::Glass(c) => {
                // A rim looks the same anywhere, frosted glass has its grain.
                loose = c.glass.opacity <= 0.0 && c.glass.blur_radius <= 0.0 && c.goo.is_none();
                corners(&mut look, c.corners);
                look.write_u32(c.glass.border.to_bits());
                look.write_u32(c.glass.fade.to_bits());
                grow += c.glass.border.max(0.0);
                rect(&mut h, c.rect);
                h.write_u32(c.radius.to_bits());
                corners(&mut h, c.corners);
                // Every field by name: a new one must not be forgotten here.
                let leafy_core::glass::Glass { blur_radius, blur_passes, refraction, dispersion, thickness, tint, tint_strength, opacity, fade, saturation, brightness, contrast, noise, edge_softness, squircle, gpu_backdrop, border } = c.glass;
                for v in [blur_radius, refraction, dispersion, thickness, tint_strength, opacity, fade, saturation, brightness, contrast, noise, edge_softness, squircle, border] {
                    h.write_u32(v.to_bits());
                }
                h.write_u32(u32::from_le_bytes([tint[0], tint[1], tint[2], blur_passes]) ^ (gpu_backdrop as u32) << 31);
                if let Some(g) = &c.goo {
                    rect(&mut h, g.rect);
                    corners(&mut h, g.corners);
                    h.write_u32(g.k.to_bits());
                }
            }
            Cmd::Solid(c) => {
                1u8.hash(&mut h);
                1u8.hash(&mut look);
                corners(&mut look, c.corners);
                color(&mut look, c.color);
                if let Some((r, k)) = c.hole {
                    [r.x, r.y - top, r.w, r.h].iter().for_each(|v| look.write_u32(near(*v)));
                    corners(&mut look, k);
                } else {
                    flat = Some(c.corners.max());
                }
                rect(&mut h, c.rect);
                corners(&mut h, c.corners);
                color(&mut h, c.color);
                if let Some((r, k)) = c.hole {
                    rect(&mut h, r);
                    corners(&mut h, k);
                }
            }
            Cmd::Shadow(c) => {
                2u8.hash(&mut h);
                2u8.hash(&mut look);
                corners(&mut look, c.corners);
                color(&mut look, c.color);
                look.write_u32(c.blur.to_bits());
                if let Some((r, k)) = c.cut {
                    [r.x, r.y - top, r.w, r.h].iter().for_each(|v| look.write_u32(near(*v)));
                    corners(&mut look, k);
                }
                grow += c.blur.max(0.0);
                rect(&mut h, c.rect);
                corners(&mut h, c.corners);
                color(&mut h, c.color);
                c.blur.to_bits().hash(&mut h);
                if let Some((r, k)) = c.cut {
                    rect(&mut h, r);
                    corners(&mut h, k);
                }
            }
            Cmd::Image(c) => {
                3u8.hash(&mut h);
                if let Some(img) = scene.images.get(c.image as usize) {
                    (std::sync::Arc::as_ptr(img) as usize).hash(&mut h);
                    (std::sync::Arc::as_ptr(img) as usize).hash(&mut look);
                }
                3u8.hash(&mut look);
                corners(&mut look, c.corners);
                look.write_u32(c.alpha.to_bits());
                rect(&mut h, c.rect);
                corners(&mut h, c.corners);
                c.alpha.to_bits().hash(&mut h);
            }
            Cmd::Text(c) => {
                4u8.hash(&mut h);
                4u8.hash(&mut look);
                color(&mut look, c.color);
                rect(&mut h, c.rect);
                color(&mut h, c.color);
                let end = (c.first + c.vertices) as usize;
                // A glyph is a rectangle: two corners and one colour say it all.
                for q in scene.vertices[(c.first as usize).min(end)..end.min(scene.vertices.len())].chunks_exact(4) {
                    for f in q[0].pos.iter().chain(&q[3].pos).chain(&q[0].uv).chain(&q[3].uv).chain(&q[0].color) {
                        h.write_u32(f.to_bits());
                    }
                    for f in [q[0].pos[0], q[0].pos[1] - top, q[3].pos[0], q[3].pos[1] - top] {
                        look.write_u32(near(f));
                    }
                    q[0].uv.iter().chain(&q[3].uv).chain(&q[0].color).for_each(|f| look.write_u32(f.to_bits()));
                }
            }
        }
        let r = cmd.rect();
        let mut b = [(r.x - grow).floor() as i32, (r.y - grow).floor() as i32, (r.right() + grow).ceil() as i32, (r.bottom() + grow).ceil() as i32];
        [r.x, r.w, r.h].iter().for_each(|v| look.write_u32(near(*v)));
        let clip = cmd.clip().map(|c| [c.x.round() as i32, c.y.round() as i32, c.right().round() as i32, c.bottom().round() as i32]);
        if let Some(c) = cmd.clip() {
            rect(&mut h, c);
            b = [b[0].max(c.x.floor() as i32), b[1].max(c.y.floor() as i32), b[2].min(c.right().ceil() as i32), b[3].min(c.bottom().ceil() as i32)];
        }
        out.push(Sig { full: h.finish(), bounds: b, look: loose.then(|| look.finish()), top, clip, flat: flat.map(|k| (r, k)) });
    }
    out
}

/// `v × a / 255`, rounded, without dividing: many pixels at once.
#[inline(always)]
pub(crate) fn by_alpha(v: u8, a: u32) -> u8 {
    let x = v as u32 * a + 128;
    ((x + (x >> 8)) >> 8) as u8
}

/// The box around everything that differs between two frames, `None` when
/// nothing does.
/// Add `boxes` to what a buffer still lacks; many boxes become one.
pub(crate) fn owe(debt: &mut Vec<[i32; 4]>, boxes: &[[i32; 4]], full: [i32; 4]) {
    if debt.contains(&full) {
        return;
    }
    debt.extend_from_slice(boxes);
    if debt.contains(&full) {
        *debt = vec![full];
    } else if debt.len() > 8 {
        let all = debt.iter().fold(debt[0], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        *debt = vec![all];
    }
}

/// What changed between two frames, as at most `MAX_BOXES` boxes: changes
/// near each other are merged, far ones kept apart. Empty: nothing changed.
pub(crate) fn damage(prev: &[Sig], next: &[Sig], w: i32, h: i32) -> Vec<[i32; 4]> {
    // Most frames begin and end like the one before.
    let same = prev.iter().zip(next).take_while(|(a, b)| a.full == b.full && a.bounds == b.bounds).count();
    let (prev, next) = (&prev[same..], &next[same..]);
    let same = prev.iter().rev().zip(next.iter().rev()).take_while(|(a, b)| a.full == b.full && a.bounds == b.bounds).count();
    let (prev, next) = (&prev[..prev.len() - same], &next[..next.len() - same]);
    let mut count: std::collections::HashMap<(u64, [i32; 4]), i32> = std::collections::HashMap::new();
    for s in prev {
        *count.entry((s.full, s.bounds)).or_default() += 1;
    }
    for s in next {
        *count.entry((s.full, s.bounds)).or_default() -= 1;
    }
    let boxes: Vec<[i32; 4]> = count
        .into_iter()
        .filter(|(_, n)| *n != 0)
        .map(|((_, b), _)| [b[0].max(0), b[1].max(0), b[2].min(w), b[3].min(h)])
        .filter(|b| b[2] > b[0] && b[3] > b[1])
        .collect();
    merged(boxes)
}

/// Few boxes that cover all of `boxes`.
pub(crate) fn merged(boxes: Vec<[i32; 4]>) -> Vec<[i32; 4]> {
    const MAX_BOXES: usize = 4;
    // Closer than this, two boxes are cheaper painted as one.
    const NEAR: i32 = 24;
    let union = |a: [i32; 4], b: [i32; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let area = |b: [i32; 4]| (b[2] - b[0]) as i64 * (b[3] - b[1]) as i64;
    let near = |a: [i32; 4], b: [i32; 4]| a[0] - NEAR < b[2] && b[0] - NEAR < a[2] && a[1] - NEAR < b[3] && b[1] - NEAR < a[3];
    // One pass: each change joins the first group it touches (a moving
    // wave is hundreds of dots, so no pairwise search over all of them).
    let mut groups: Vec<[i32; 4]> = Vec::new();
    for b in boxes {
        match groups.iter_mut().find(|g| near(**g, b)) {
            Some(g) => *g = union(*g, b),
            None => groups.push(b),
        }
    }
    // Grown groups can touch each other now; few are left, so pairs are fine.
    loop {
        let mut best: Option<(usize, usize, i64)> = None;
        for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let (a, b) = (groups[i], groups[j]);
                let waste = if near(a, b) { i64::MIN } else { area(union(a, b)) - area(a) - area(b) };
                if (waste == i64::MIN || groups.len() > MAX_BOXES) && best.is_none_or(|(_, _, w)| waste < w) {
                    best = Some((i, j, waste));
                }
            }
        }
        let Some((i, j, _)) = best else { break };
        let merged = union(groups[i], groups[j]);
        groups.swap_remove(j);
        groups[i] = merged;
    }
    groups
}

/// The window background: what the compositor's frame lays over the same
/// blur (`decor::window_backdrop` → `panel_glass(container)`), so title bar,
/// border and content read as one sheet. Inactive windows follow the
/// frame's fade and dimming.
pub fn window_fill(theme: &Theme, decor: &leafy_core::config::DecorConfig, active: bool) -> leafy_core::Color {
    let mut c = theme.roles.container;
    let mut a = theme.glass_coverage();
    if !active {
        if decor.dim_inactive {
            let k = 1.0 - decor.dim_strength;
            c = leafy_core::Color::rgba((c.r as f32 * k) as u8, (c.g as f32 * k) as u8, (c.b as f32 * k) as u8, 255);
        }
        a *= decor.inact_opacity;
    }
    c.with_alpha(a.clamp(0.0, 1.0))
}

/// Everything a frame shows, as one number.
pub(crate) fn digest(sigs: &[Sig]) -> u64 {
    sigs.iter().fold(0xcbf2_9ce4_8422_2325, |h, s| (h ^ s.full).wrapping_mul(0x0100_0000_01b3))
}
