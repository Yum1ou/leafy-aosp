//! A `Scene` on the GPU: every command is one rectangle with its shape worked
//! out in the shader, by the formulas of `leafy_render::software` (which stays
//! for phones where this cannot start). Android blurs what is behind a window;
//! here only what lies under a menu of the window itself is (`push_frost`).

use crate::sys::Window;
use leafy_core::layout::Rect;
use leafy_render::atlas::Atlas;
use leafy_render::png::Image;
use leafy_render::scene::{Cmd, Corners};
use leafy_render::Scene;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::sync::{Arc, Weak};

type P = *mut c_void;

#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(native: P) -> P;
    fn eglInitialize(d: P, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(d: P, attribs: *const i32, configs: *mut P, size: i32, n: *mut i32) -> u32;
    fn eglCreateContext(d: P, config: P, share: P, attribs: *const i32) -> P;
    fn eglCreateWindowSurface(d: P, config: P, window: P, attribs: *const i32) -> P;
    fn eglDestroySurface(d: P, s: P) -> u32;
    fn eglDestroyContext(d: P, c: P) -> u32;
    fn eglMakeCurrent(d: P, draw: P, read: P, c: P) -> u32;
    fn eglSwapBuffers(d: P, s: P) -> u32;
    fn eglReleaseThread() -> u32;
}

#[link(name = "GLESv3")]
extern "C" {
    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(s: u32, n: i32, text: *const *const c_char, len: *const i32);
    fn glCompileShader(s: u32);
    fn glGetShaderiv(s: u32, what: u32, out: *mut i32);
    fn glGetShaderInfoLog(s: u32, max: i32, len: *mut i32, out: *mut c_char);
    fn glCreateProgram() -> u32;
    fn glAttachShader(p: u32, s: u32);
    fn glLinkProgram(p: u32);
    fn glGetProgramiv(p: u32, what: u32, out: *mut i32);
    fn glUseProgram(p: u32);
    fn glGetUniformLocation(p: u32, name: *const c_char) -> i32;
    fn glUniform1i(at: i32, v: i32);
    fn glUniform2f(at: i32, x: f32, y: f32);
    fn glUniform4f(at: i32, x: f32, y: f32, z: f32, w: f32);
    fn glUniform1f(at: i32, v: f32);
    fn glGenTextures(n: i32, out: *mut u32);
    fn glDeleteTextures(n: i32, t: *const u32);
    fn glBindTexture(target: u32, t: u32);
    fn glActiveTexture(unit: u32);
    fn glTexImage2D(target: u32, level: i32, inner: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, data: *const c_void);
    fn glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *const c_void);
    fn glTexParameteri(target: u32, name: u32, v: i32);
    fn glPixelStorei(name: u32, v: i32);
    fn glGenerateMipmap(target: u32);
    fn glGenBuffers(n: i32, out: *mut u32);
    fn glBindBuffer(target: u32, b: u32);
    fn glBufferData(target: u32, size: isize, data: *const c_void, usage: u32);
    fn glEnableVertexAttribArray(at: u32);
    fn glVertexAttribPointer(at: u32, n: i32, kind: u32, norm: u8, stride: i32, offset: *const c_void);
    fn glVertexAttribDivisor(at: u32, d: u32);
    fn glDrawArraysInstanced(mode: u32, first: i32, n: i32, instances: i32);
    fn glEnable(what: u32);
    fn glDisable(what: u32);
    fn glBlendFunc(s: u32, d: u32);
    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    fn glScissor(x: i32, y: i32, w: i32, h: i32);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glGenFramebuffers(n: i32, out: *mut u32);
    fn glBindFramebuffer(target: u32, f: u32);
    fn glFramebufferTexture2D(target: u32, at: u32, kind: u32, texture: u32, level: i32);
    fn glBlitFramebuffer(x0: i32, y0: i32, x1: i32, y1: i32, a0: i32, b0: i32, a1: i32, b1: i32, mask: u32, filter: u32);
    fn glBlendColor(r: f32, g: f32, b: f32, a: f32);
    fn glDrawArrays(mode: u32, first: i32, n: i32);
    fn glGetIntegerv(what: u32, out: *mut i32);
}

const TEX: u32 = 0x0DE1;
const FLOAT: u32 = 0x1406;
const BYTE: u32 = 0x1401;
const RGBA: u32 = 0x1908;
const ARRAY: u32 = 0x8892;

/// One rectangle, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Quad {
    /// Pixels it may touch: x0, y0, x1, y1 (already cut to its clip).
    area: [f32; 4],
    rect: [f32; 4],
    corners: [f32; 4],
    color: [f32; 4],
    /// Hole or cut-out; for text its place in the atlas.
    other: [f32; 4],
    other_corners: [f32; 4],
    /// What it is, blur or rim width, squircle exponent, has a hole.
    kind: [f32; 4],
}

const VERT: &str = "#version 300 es
precision highp float;
layout(location=0) in vec4 a_area; layout(location=1) in vec4 a_rect; layout(location=2) in vec4 a_corners; layout(location=3) in vec4 a_color;
layout(location=4) in vec4 a_other; layout(location=5) in vec4 a_oc; layout(location=6) in vec4 a_kind;
uniform vec2 u_size; uniform vec4 u_pull;
out vec2 p; flat out vec4 rect, corners, color, other, oc, kind;
void main() {
  vec2 c = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
  p = mix(a_area.xy, a_area.zw, c);
  rect = a_rect; corners = a_corners; color = a_color; other = a_other; oc = a_oc; kind = a_kind;
  float y = p.y;
  if (u_pull.z > 0.0) y = u_pull.y - (u_pull.y - y) * (1.0 + u_pull.z);
  else if (u_pull.z < 0.0) y = u_pull.x + (y - u_pull.x) * (1.0 - u_pull.z);
  gl_Position = vec4(p.x / u_size.x * 2.0 - 1.0, 1.0 - y / u_size.y * 2.0, 0.0, 1.0);
}";

const FRAG: &str = "#version 300 es
precision highp float; precision highp int;
in vec2 p; flat in vec4 rect, corners, color, other, oc, kind;
uniform sampler2D u_atlas; uniform sampler2D u_image; uniform vec2 u_atlas_size;
uniform sampler2D u_ground, u_clear; uniform vec4 u_lens; uniform vec4 u_cover, u_fill, u_fx;
out vec4 frag;
// What lies behind the window, under its own tint.
vec3 clear(vec2 at) { return texture(u_clear, (at - u_cover.xy) / u_cover.zw).rgb; }
vec3 ground(vec2 at) { return mix(texture(u_ground, (at - u_cover.xy) / u_cover.zw).rgb, u_fill.rgb, u_fill.a); }
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 smooth_corner(float r, float room, float n) {
  r = clamp(r, 0.0, room);
  if (n <= 2.001 || r <= 0.0 || r >= room - 0.001) return vec2(r, 2.0);
  n = clamp(-1.0 / log2(1.0 - max(0.29289322 * r / room, 0.001)), 2.0, min(n, 6.0));
  return vec2(min(r * 0.29289322 / (1.0 - exp2(-1.0 / n)), room), n);
}
float sdf(vec2 at, vec4 r, vec4 c, float n) {
  vec2 h = r.zw * 0.5, l = at - r.xy - h;
  float raw = l.y < 0.0 ? (l.x < 0.0 ? c.x : c.y) : (l.x >= 0.0 ? c.z : c.w);
  vec2 e = abs(l) - h;
  float room = max(min(h.x, h.y), 0.001);
  float most = -min(raw * 2.7, room);
  if (e.x <= most || e.y <= most) return max(e.x, e.y);
  vec2 s = smooth_corner(raw, room, n);
  vec2 q = e + s.x;
  if (q.x <= 0.0 || q.y <= 0.0) return max(e.x, e.y);
  if (s.y <= 2.001) return length(q) - s.x;
  return pow(pow(q.x, s.y) + pow(q.y, s.y), 1.0 / s.y) - s.x;
}
float erf1(float x) {
  float s = sign(x); x = abs(x);
  float t = 1.0 / (1.0 + 0.3275911 * x);
  return s * (1.0 - (((((1.0614054 * t - 1.4531521) * t) + 1.4214138) * t - 0.28449674) * t + 0.2548296) * t * exp(-x * x));
}
void main() {
  int k = int(kind.x);
  if (k == 5) {
    frag = vec4(clamp(ground(p) + (hash(floor(p)) - 0.5) * max(u_fx.w, 0.004), 0.0, 1.0), 1.0);
    return;
  }
  if (k == 2) {
    vec2 f = (p - rect.xy) / rect.zw;
    vec2 uv = mix(other.xy, other.zw, f) * (u_atlas_size - 1.0) + 0.5;
    float a = texture(u_atlas, uv / u_atlas_size).r * color.a;
    frag = vec4(color.rgb * a, a);
    return;
  }
  if (k == 1) {
    float keep = 1.0;
    if (kind.w > 0.5) {
      float dc = sdf(p, other, oc, kind.z);
      if (dc < -1.0) discard;
      keep = clamp(dc + 0.5, 0.0, 1.0);
    }
    float d = sdf(p, rect, corners, 2.0);
    float a = color.a * 0.5 * (1.0 - erf1(d * 3.0 / (kind.y * 1.41421356))) * keep;
    if (d > kind.y || a <= 0.002) discard;
    frag = vec4(color.rgb * a, a);
    return;
  }
  float d = sdf(p, rect, corners, kind.z);
  float cov = clamp(0.5 - d, 0.0, 1.0);
  if (cov <= 0.0) discard;
  if (k == 3) {
    frag = texture(u_image, (p - rect.xy) / rect.zw, -0.5) * (cov * color.a);
    return;
  }
  if (k == 6) {
    vec3 c = mix(texture(u_ground, (p - u_cover.xy) / u_cover.zw).rgb, color.rgb, kind.y) + (hash(floor(p)) - 0.5) * max(u_fx.w, 0.004);
    float a = cov * color.a;
    frag = vec4(clamp(c, 0.0, 1.0) * a, a);
    return;
  }
  if (k == 4) {
    float b = kind.y;
    vec4 bent = vec4(0.0);
    float slab = kind.w > 0.0 ? min(u_fx.z, min(rect.z, rect.w) * 0.5) : 0.0;
    if (u_lens.x > 0.5 && kind.w > 0.0) {
      // Clear glass: what is behind shows nearly sharp in the rounded edge,
      // squeezed and turned as a thick pane turns it, with a thin glint.
      slab = min(u_fx.z * 1.3, min(rect.z, rect.w) * 0.42);
      if (slab > 1.0 && -d < slab && u_fx.x > 0.0) {
        vec2 e = vec2(1.0, 0.0);
        vec2 g = vec2(sdf(p + e.xy, rect, corners, kind.z) - sdf(p - e.xy, rect, corners, kind.z), sdf(p + e.yx, rect, corners, kind.z) - sdf(p - e.yx, rect, corners, kind.z));
        g /= max(length(g), 0.0001);
        float x = 1.0 - clamp(-d / slab, 0.0, 1.0), x4 = x * x * x * x;
        float steep = atan(x * x * x / pow(max(1.0 - x4, 0.0001), 0.75)), bend = tan(steep - asin(sin(steep) / 1.5));
        vec2 off = g * slab * bend * 2.6 * u_fx.x, side = off * (0.05 + 0.25 * u_fx.y);
        vec3 c = vec3(clear(p - off - side).r, clear(p - off).g, clear(p - off + side).b);
        // Only the difference it makes: the pane keeps its own colour, and over
        // an even ground there is nothing but the glint.
        vec3 d2 = (c - texture(u_ground, (p - u_cover.xy) / u_cover.zw).rgb) * smoothstep(0.0, 0.35, x) * min(u_fx.x, 1.0) * 0.85;
        // A hair of light where the edge faces it, in the colour of what is behind.
        float to = dot(g, vec2(-0.5547, -0.8321)), hair = smoothstep(1.6, 0.4, abs(-d - 0.9));
        vec3 glint = (c * 0.75 + 0.1) * hair * (0.12 + 0.88 * to * to) * (to > 0.0 ? 0.5 : 0.28);
        vec3 up = max(d2, 0.0) + glint * min(u_fx.x, 1.0), down = max(-d2, 0.0);
        float on = cov * color.a, dark = clamp(max(down.r, max(down.g, down.b)) * 1.3, 0.0, 0.7);
        bent = vec4(clamp(up, 0.0, 1.0), dark) * on;
      }
    } else if (slab > 1.0 && -d < slab) {
      vec2 e = vec2(1.0, 0.0);
      vec2 g = vec2(sdf(p + e.xy, rect, corners, kind.z) - sdf(p - e.xy, rect, corners, kind.z), sdf(p + e.yx, rect, corners, kind.z) - sdf(p - e.yx, rect, corners, kind.z));
      g /= max(length(g), 0.0001);
      float in_ = 1.0 - clamp(-d / slab, 0.0, 1.0), kk = in_ * in_;
      // A rounded pane as a real one: flat in the middle, steep at the very
      // edge, and the light turns there as glass (1.5) turns it.
      float u4 = in_ * in_ * in_ * in_, steep = atan(in_ * in_ * in_ / pow(max(1.0 - u4, 0.0001), 0.75));
      float lens = tan(steep - asin(sin(steep) / 1.5));
      // A blurred picture bends far before the eye sees it.
      vec2 off = g * u_fx.x * u_fx.z * lens * 5.0, side = g * u_fx.y * u_fx.z * lens * 2.5;
      vec3 c = ground(p - off);
      if (u_fx.y > 0.01) { c.r = ground(p - off - side).r; c.b = ground(p - off + side).b; }
      // Light gathers where the glass is thickest to the eye.
      c += c * kk * 0.12 * u_fx.x * (0.4 - 0.6 * dot(g, vec2(0.5547, 0.8321)));
      float a = min(kk * 1.1, 0.55) * min(u_fx.x * 2.0, 1.0) * cov * color.a;
      bent = vec4(clamp(c, 0.0, 1.0) * a, a);
    }
    if (-d >= b + 0.5 || b <= 0.0) { if (bent.a <= 0.0) discard; frag = bent; return; }
    vec2 n = (p - rect.xy - rect.zw * 0.5) / max(rect.zw * 0.5, vec2(1.0));
    n /= max(length(n), 0.0001);
    float s = abs(dot(n, vec2(-0.5547, -0.8321)));
    s = 0.18 + 0.82 * s * s;
    float edge = clamp(1.0 + d / b, 0.0, 1.0), line = clamp(1.0 + d / max(b * 0.35, 0.75), 0.0, 1.0);
    vec4 lit = vec4(min((line * 0.7 + edge * edge * 0.25) * s, 0.85) * cov * color.a);
    frag = lit + bent * (1.0 - lit.a);
    return;
  }
  if (kind.w > 0.5) cov *= 1.0 - clamp(0.5 - sdf(p, other, oc, kind.z), 0.0, 1.0);
  float a = color.a * cov;
  frag = vec4(color.rgb * a, a);
}";

const SOFT_VERT: &str = "#version 300 es
out vec2 uv;
void main() { uv = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1)); gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0); }";

/// A bell of nine taps, read between pixels as five; no step: only copies.
const SOFT: &str = "#version 300 es
precision mediump float;
in vec2 uv; uniform sampler2D u_from; uniform vec2 u_step; out vec4 frag;
void main() {
  vec4 c = texture(u_from, uv) * 0.227027;
  c += (texture(u_from, uv + u_step * 1.384615) + texture(u_from, uv - u_step * 1.384615)) * 0.316216;
  c += (texture(u_from, uv + u_step * 3.230769) + texture(u_from, uv - u_step * 3.230769)) * 0.070270;
  frag = c;
}";

/// Three smaller pictures of the window: a half, and two quarters to blur
/// between.
#[derive(Default)]
struct Soft {
    program: u32,
    step: i32,
    size: (i32, i32),
    textures: [u32; 3],
    frames: [u32; 3],
}

struct Picture {
    of: Weak<Image>,
    texture: u32,
    used: u64,
}

/// What lies behind the whole window, and how its glass bends it.
pub struct Ground {
    pub image: Arc<Image>,
    pub fill: leafy_core::Color,
    /// Hardly blurred: clear glass is wanted.
    pub clear: Option<Arc<Image>>,
    pub refraction: f32,
    pub dispersion: f32,
    pub thickness: f32,
    pub noise: f32,
    /// Only behind panes of glass, the window itself being clear.
    pub panes: bool,
}

pub struct Gpu {
    display: P,
    config: P,
    context: P,
    surface: P,
    window: Option<Window>,
    uniforms: [i32; 7],
    atlas: u32,
    atlas_size: (u32, u32),
    max: i32,
    pictures: HashMap<usize, Picture>,
    quads: Vec<Quad>,
    /// First quad, how many, which image.
    draws: Vec<(usize, usize, u32)>,
    /// Before which draw all that is there goes out of focus, and how far.
    frosts: Vec<(usize, f32)>,
    soft: Soft,
    program: u32,
    frame: u64,
}

fn shader(kind: u32, text: &str) -> Option<u32> {
    // SAFETY: a current context; the string outlives the calls.
    unsafe {
        let s = glCreateShader(kind);
        let c = CString::new(text).ok()?;
        glShaderSource(s, 1, &c.as_ptr(), std::ptr::null());
        glCompileShader(s);
        let mut ok = 0;
        glGetShaderiv(s, 0x8B81, &mut ok);
        if ok == 0 {
            let mut log = [0u8; 1024];
            glGetShaderInfoLog(s, 1024, std::ptr::null_mut(), log.as_mut_ptr().cast());
            crate::sys::log(&format!("shader: {}", String::from_utf8_lossy(&log)));
            return None;
        }
        Some(s)
    }
}

fn of(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.w, r.h]
}

fn round(c: Corners, r: Rect) -> [f32; 4] {
    let most = (r.w.min(r.h) * 0.5).max(0.0);
    [c.tl, c.tr, c.br, c.bl].map(|v| v.clamp(0.0, most))
}

fn rgba(c: leafy_core::Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a].map(|v| v as f32 / 255.0)
}

impl Gpu {
    /// On the thread that will paint; the window is given back when it fails.
    pub fn new(window: Window) -> Result<Gpu, Window> {
        // SAFETY: plain EGL; every result is checked before it is used.
        let made = unsafe {
            let display = eglGetDisplay(std::ptr::null_mut());
            if display.is_null() || eglInitialize(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                return Err(window);
            }
            // RGBA 8888, a window, ES 3.
            let want = [0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3033, 4, 0x3040, 0x40, 0x3038];
            let (mut config, mut n) = (std::ptr::null_mut(), 0);
            if eglChooseConfig(display, want.as_ptr(), &mut config, 1, &mut n) == 0 || n == 0 {
                return Err(window);
            }
            let context = eglCreateContext(display, config, std::ptr::null_mut(), [0x3098, 3, 0x3038].as_ptr());
            if context.is_null() {
                return Err(window);
            }
            (display, config, context)
        };
        let mut gpu = Gpu {
            display: made.0,
            config: made.1,
            context: made.2,
            surface: std::ptr::null_mut(),
            window: None,
            uniforms: [-1; 7],
            atlas: 0,
            atlas_size: (0, 0),
            max: 4096,
            pictures: HashMap::new(),
            quads: Vec::new(),
            draws: Vec::new(),
            frosts: Vec::new(),
            soft: Soft::default(),
            program: 0,
            frame: 0,
        };
        gpu.set_window(Some(window));
        if gpu.surface.is_null() || gpu.prepare().is_none() {
            let w = gpu.window.take();
            gpu.set_window(None);
            return Err(w.expect("given above"));
        }
        Ok(gpu)
    }

    pub fn set_window(&mut self, window: Option<Window>) {
        // SAFETY: the surface goes before the window it draws into.
        unsafe {
            if !self.surface.is_null() {
                eglMakeCurrent(self.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
                eglDestroySurface(self.display, self.surface);
                self.surface = std::ptr::null_mut();
            }
            self.window = window;
            if let Some(w) = &self.window {
                self.surface = eglCreateWindowSurface(self.display, self.config, w.raw(), [0x3038].as_ptr());
                if !self.surface.is_null() && eglMakeCurrent(self.display, self.surface, self.surface, self.context) == 0 {
                    eglDestroySurface(self.display, self.surface);
                    self.surface = std::ptr::null_mut();
                }
            }
        }
    }

    pub fn ready(&self) -> bool {
        !self.surface.is_null()
    }

    fn prepare(&mut self) -> Option<()> {
        // SAFETY: a current context, and pointers that are only offsets.
        unsafe {
            let program = glCreateProgram();
            glAttachShader(program, shader(0x8B31, VERT)?);
            glAttachShader(program, shader(0x8B30, FRAG)?);
            glLinkProgram(program);
            let mut ok = 0;
            glGetProgramiv(program, 0x8B82, &mut ok);
            if ok == 0 {
                return None;
            }
            glUseProgram(program);
            self.program = program;
            let soft = glCreateProgram();
            glAttachShader(soft, shader(0x8B31, SOFT_VERT)?);
            glAttachShader(soft, shader(0x8B30, SOFT)?);
            glLinkProgram(soft);
            glGetProgramiv(soft, 0x8B82, &mut ok);
            self.soft.program = if ok == 0 { 0 } else { soft };
            self.soft.step = glGetUniformLocation(soft, c"u_step".as_ptr());
            let at = |n: &std::ffi::CStr| glGetUniformLocation(program, n.as_ptr());
            self.uniforms = [at(c"u_size"), at(c"u_pull"), at(c"u_atlas_size"), at(c"u_cover"), at(c"u_fill"), at(c"u_fx"), at(c"u_lens")];
            glUniform1i(at(c"u_clear"), 3);
            glUniform1i(at(c"u_ground"), 2);
            glUniform1i(at(c"u_atlas"), 0);
            glUniform1i(at(c"u_image"), 1);
            glGetIntegerv(0x0D33, &mut self.max);
            glPixelStorei(0x0CF5, 1);
            let mut buffer = 0;
            glGenBuffers(1, &mut buffer);
            glBindBuffer(ARRAY, buffer);
            for i in 0..7 {
                glEnableVertexAttribArray(i);
                glVertexAttribDivisor(i, 1);
            }
            glEnable(0x0BE2);
            glBlendFunc(1, 0x0303);
            glGenTextures(1, &mut self.atlas);
        }
        Some(())
    }

    /// Letters that are new since the last frame.
    fn letters(&mut self, atlas: &mut Atlas) {
        let upload = atlas.take_upload();
        let size = (atlas.width(), atlas.height());
        let fresh = size != self.atlas_size;
        if upload.is_none() && !fresh || atlas.pixels().is_empty() {
            return;
        }
        // SAFETY: the rows read lie inside `pixels`, `size` bytes a row.
        unsafe {
            glActiveTexture(0x84C0);
            glBindTexture(TEX, self.atlas);
            if fresh {
                self.atlas_size = size;
                glTexImage2D(TEX, 0, 0x8229, size.0 as i32, size.1 as i32, 0, 0x1903, BYTE, atlas.pixels().as_ptr().cast());
                for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                    glTexParameteri(TEX, k, v);
                }
                return;
            }
            let (y0, y1) = match upload {
                Some((false, (_, y, _, h))) => (y.min(size.1), (y + h).min(size.1)),
                _ => (0, size.1),
            };
            if y0 == y1 {
                return;
            }
            let from = &atlas.pixels()[(y0 * size.0) as usize..(y1 * size.0) as usize];
            glTexSubImage2D(TEX, 0, 0, y0 as i32, size.0 as i32, (y1 - y0) as i32, 0x1903, BYTE, from.as_ptr().cast());
        }
    }

    fn picture(&mut self, image: &Arc<Image>) -> u32 {
        let key = Arc::as_ptr(image) as usize;
        if let Some(p) = self.pictures.get_mut(&key) {
            // (Another one may live at the address of one that is gone.)
            if p.of.upgrade().is_some_and(|i| Arc::ptr_eq(&i, image)) {
                p.used = self.frame;
                return p.texture;
            }
        }
        let (mut w, mut h) = (image.width as usize, image.height as usize);
        if image.rgba.len() < w * h * 4 {
            return 0;
        }
        let mut px: Vec<u8> = Vec::with_capacity(w * h * 4);
        for p in image.rgba[..w * h * 4].chunks_exact(4) {
            let a = p[3] as u32;
            let m = |v: u8| if a == 255 { v } else { ((v as u32 * a + 127) / 255) as u8 };
            px.extend_from_slice(&[m(p[0]), m(p[1]), m(p[2]), p[3]]);
        }
        while w.max(h) > self.max as usize {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut half = Vec::with_capacity(nw * nh * 4);
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let at = |dx: usize, dy: usize| px[((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4 + c] as u32;
                        half.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                    }
                }
            }
            (px, w, h) = (half, nw, nh);
        }
        let mut texture = self.pictures.remove(&key).map_or(0, |p| p.texture);
        // SAFETY: `px` is w × h pixels of four bytes.
        unsafe {
            if texture == 0 {
                glGenTextures(1, &mut texture);
            }
            glActiveTexture(0x84C1);
            glBindTexture(TEX, texture);
            glTexImage2D(TEX, 0, 0x8058, w as i32, h as i32, 0, RGBA, BYTE, px.as_ptr().cast());
            glGenerateMipmap(TEX);
            for (k, v) in [(0x2801, 0x2703), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                glTexParameteri(TEX, k, v);
            }
        }
        self.pictures.insert(key, Picture { of: Arc::downgrade(image), texture, used: self.frame });
        texture
    }

    fn put(&mut self, q: Quad, clip: Option<Rect>, image: u32) {
        let mut q = q;
        if let Some(c) = clip {
            q.area = [q.area[0].max(c.x.round()), q.area[1].max(c.y.round()), q.area[2].min(c.right().round()), q.area[3].min(c.bottom().round())];
        }
        if q.area[0] >= q.area[2] || q.area[1] >= q.area[3] {
            return;
        }
        self.quads.push(q);
        match self.draws.last_mut() {
            Some(d) if image == 0 || d.2 == image || d.2 == 0 => {
                d.1 += 1;
                d.2 = d.2.max(image);
            }
            _ => self.draws.push((self.quads.len() - 1, 1, image)),
        }
    }

    /// `pull`: a list drawn out from its end (region, by how much).
    pub fn paint(&mut self, scene: &Scene, atlas: &mut Atlas, pull: Option<([i32; 4], f32)>, ground: Option<&Ground>) -> bool {
        if self.surface.is_null() {
            return false;
        }
        self.frame += 1;
        self.letters(atlas);
        self.quads.clear();
        self.draws.clear();
        self.frosts.clear();
        let n = scene.squircle.max(2.0);
        let whole = |r: Rect, by: f32| [(r.x - by).floor(), (r.y - by).floor(), (r.right() + by).ceil(), (r.bottom() + by).ceil()];
        let none = [0.0; 4];
        // The window's own fill comes first; with a ground it is one with it.
        let behind = ground.map(|g| self.picture(&g.image)).filter(|t| *t != 0);
        let clear = ground.and_then(|g| g.clear.as_ref()).map(|i| self.picture(i)).filter(|t| *t != 0);
        let mut skip = 0;
        let panes = ground.is_some_and(|g| g.panes);
        if behind.is_some() && !panes {
            let all = Rect::new(0.0, 0.0, scene.size.0, scene.size.1);
            self.put(Quad { area: whole(all, 0.0), rect: of(all), corners: none, color: none, other: none, other_corners: none, kind: [5.0, 0.0, 2.0, 0.0] }, None, 0);
            skip = 1;
        }
        for cmd in scene.cmds.iter().skip(skip) {
            match cmd {
                Cmd::Solid(s) => {
                    let (other, oc) = s.hole.map_or((none, none), |(h, c)| (of(h), round(c, h)));
                    let hole = s.hole.is_some() as u8 as f32;
                    self.put(Quad { area: whole(s.rect, 0.0), rect: of(s.rect), corners: round(s.corners, s.rect), color: rgba(s.color), other, other_corners: oc, kind: [0.0, 0.0, n, hole] }, s.clip, 0);
                }
                Cmd::Shadow(s) => {
                    let (other, oc) = s.cut.map_or((none, none), |(h, c)| (of(h), round(c, h)));
                    let cut = s.cut.is_some() as u8 as f32;
                    let blur = s.blur.clamp(1.0, 96.0);
                    self.put(Quad { area: whole(s.rect, blur), rect: of(s.rect), corners: round(s.corners, s.rect), color: rgba(s.color), other, other_corners: oc, kind: [1.0, blur, n, cut] }, s.clip, 0);
                }
                Cmd::Text(t) => {
                    let end = ((t.first + t.vertices) as usize).min(scene.vertices.len());
                    for v in scene.vertices[(t.first as usize).min(end)..end].chunks_exact(4) {
                        let r = Rect::new(v[0].pos[0], v[0].pos[1], v[3].pos[0] - v[0].pos[0], v[3].pos[1] - v[0].pos[1]);
                        if r.w > 0.0 && r.h > 0.0 {
                            let area = [r.x, r.y, r.right(), r.bottom()];
                            self.put(Quad { area, rect: of(r), corners: none, color: v[0].color, other: [v[0].uv[0], v[0].uv[1], v[3].uv[0], v[3].uv[1]], other_corners: none, kind: [2.0, 0.0, 2.0, 0.0] }, t.clip, 0);
                        }
                    }
                }
                Cmd::Image(i) => {
                    let Some(image) = scene.images.get(i.image as usize).cloned() else { continue };
                    if i.rect.is_empty() || i.alpha <= 0.002 {
                        continue;
                    }
                    let texture = self.picture(&image);
                    if texture != 0 {
                        self.put(Quad { area: whole(i.rect, 0.0), rect: of(i.rect), corners: round(i.corners, i.rect), color: [1.0, 1.0, 1.0, i.alpha.min(1.0)], other: none, other_corners: none, kind: [3.0, 0.0, n, 0.0] }, i.clip, texture);
                    }
                }
                Cmd::Glass(g) if g.glass.blur_radius < 0.0 => {
                    if self.soft.program != 0 {
                        self.frosts.push((self.draws.len(), g.glass.fade.clamp(0.0, 1.0)));
                        self.draws.push((self.quads.len(), 0, 0));
                    }
                }
                Cmd::Glass(g) if panes && g.glass.opacity > 0.0 => {
                    let t = g.glass.tint.map(|v| v as f32 / 255.0);
                    let fade = g.glass.fade.clamp(0.0, 1.0);
                    let quad = Quad { area: whole(g.rect, 0.0), rect: of(g.rect), corners: round(g.corners, g.rect), color: [t[0], t[1], t[2], fade], other: none, other_corners: none, kind: [6.0, g.glass.opacity, g.glass.squircle.max(2.0), 0.0] };
                    self.put(quad, g.clip, 0);
                    if g.glass.border > 0.0 || g.glass.refraction > 0.0 {
                        self.put(Quad { color: [1.0, 1.0, 1.0, fade], kind: [4.0, g.glass.border, g.glass.squircle.max(2.0), 1.0], ..quad }, g.clip, 0);
                    }
                }
                // (`Scene::flat_glass` left only rims.)
                Cmd::Glass(g) if g.glass.border > 0.0 || behind.is_some() && g.glass.refraction > 0.0 => {
                    let kind = [4.0, g.glass.border, g.glass.squircle.max(2.0), behind.is_some() as u8 as f32];
                    self.put(Quad { area: whole(g.rect, 0.0), rect: of(g.rect), corners: round(g.corners, g.rect), color: [1.0, 1.0, 1.0, g.glass.fade.clamp(0.0, 1.0)], other: none, other_corners: none, kind }, g.clip, 0);
                }
                Cmd::Glass(_) => {}
            }
        }
        let (w, h) = scene.size;
        // SAFETY: a current context; the buffer is read before `quads` changes.
        unsafe {
            glViewport(0, 0, w as i32, h as i32);
            glDisable(0x0C11);
            glClearColor(0.0, 0.0, 0.0, 0.0);
            glClear(0x4000);
            glUniform2f(self.uniforms[0], w, h);
            glUniform4f(self.uniforms[1], 0.0, 0.0, 0.0, 0.0);
            glUniform2f(self.uniforms[2], self.atlas_size.0.max(1) as f32, self.atlas_size.1.max(1) as f32);
            if let (Some(t), Some(g)) = (behind, ground) {
                glActiveTexture(0x84C2);
                glBindTexture(TEX, t);
                // (Seen as large as the screen, not smaller: no mipmaps.)
                glTexParameteri(TEX, 0x2801, 0x2601);
                let (iw, ih) = (g.image.width as f32, g.image.height as f32);
                let k = (w / iw).max(h / ih);
                glUniform4f(self.uniforms[3], (w - iw * k) * 0.5, (h - ih * k) * 0.5, iw * k, ih * k);
                let f = rgba(g.fill);
                glUniform4f(self.uniforms[4], f[0], f[1], f[2], f[3]);
                glUniform4f(self.uniforms[6], clear.is_some() as u8 as f32, 0.0, 0.0, 0.0);
                if let Some(t) = clear {
                    glActiveTexture(0x84C3);
                    glBindTexture(TEX, t);
                    glTexParameteri(TEX, 0x2801, 0x2601);
                }
                glUniform4f(self.uniforms[5], g.refraction, g.dispersion, g.thickness, g.noise);
            }
            glActiveTexture(0x84C0);
            glBindTexture(TEX, self.atlas);
            glActiveTexture(0x84C1);
            glBufferData(ARRAY, std::mem::size_of_val(&self.quads[..]) as isize, self.quads.as_ptr().cast(), 0x88E0);
            let mut from = 0;
            for (at, k) in std::mem::take(&mut self.frosts) {
                self.play(from..at);
                self.frost(w as i32, h as i32, k);
                from = at;
            }
            self.play(from..self.draws.len());
            if let Some((r, k)) = pull {
                glEnable(0x0C11);
                glScissor(r[0], h as i32 - r[3], r[2] - r[0], r[3] - r[1]);
                glClear(0x4000);
                glUniform4f(self.uniforms[1], r[1] as f32, r[3] as f32, k, 0.0);
                self.play(0..self.draws.len());
            }
            if eglSwapBuffers(self.display, self.surface) == 0 {
                return false;
            }
        }
        // What was not seen for a while makes room.
        let now = self.frame;
        self.pictures.retain(|_, p| {
            let keep = p.of.strong_count() > 0 && now - p.used < 600;
            if !keep {
                // SAFETY: made by glGenTextures, used no more.
                unsafe { glDeleteTextures(1, &p.texture) };
            }
            keep
        });
        true
    }

    /// What is drawn so far, blurred; `k` of the way.
    ///
    /// # Safety
    /// With a current context; leaves the main program, blending and texture
    /// units as `paint` set them.
    unsafe fn frost(&mut self, w: i32, h: i32, k: f32) {
        const BUFFER: u32 = 0x8D40;
        let small = [(w / 2, h / 2), (w / 4, h / 4), (w / 4, h / 4)].map(|(w, h)| (w.max(1), h.max(1)));
        glActiveTexture(0x84C1);
        if self.soft.size != (w, h) {
            if self.soft.frames[0] == 0 {
                glGenTextures(3, self.soft.textures.as_mut_ptr());
                glGenFramebuffers(3, self.soft.frames.as_mut_ptr());
            }
            for (i, (w, h)) in small.into_iter().enumerate() {
                glBindTexture(TEX, self.soft.textures[i]);
                glTexImage2D(TEX, 0, 0x8058, w, h, 0, RGBA, BYTE, std::ptr::null());
                for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                    glTexParameteri(TEX, k, v);
                }
                glBindFramebuffer(BUFFER, self.soft.frames[i]);
                glFramebufferTexture2D(BUFFER, 0x8CE0, TEX, self.soft.textures[i], 0);
            }
            self.soft.size = (w, h);
        }
        // Halved twice: one step down to a quarter would leave out pixels.
        let mut last = (0, (w, h));
        for i in 0..2 {
            glBindFramebuffer(0x8CA8, last.0);
            glBindFramebuffer(0x8CA9, self.soft.frames[i]);
            glBlitFramebuffer(0, 0, last.1 .0, last.1 .1, 0, 0, small[i].0, small[i].1, 0x4000, 0x2601);
            last = (self.soft.frames[i], small[i]);
        }
        glUseProgram(self.soft.program);
        // Its picture is looked for in the unit of pictures.
        glUniform1i(glGetUniformLocation(self.soft.program, c"u_from".as_ptr()), 1);
        glDisable(0x0BE2);
        let (qw, qh) = small[1];
        glViewport(0, 0, qw, qh);
        for reach in [0.8 * k, 1.6 * k, 2.4 * k] {
            for (from, to, step) in [(1, 2, (reach / qw as f32, 0.0)), (2, 1, (0.0, reach / qh as f32))] {
                glBindFramebuffer(BUFFER, self.soft.frames[to]);
                glBindTexture(TEX, self.soft.textures[from]);
                glUniform2f(self.soft.step, step.0, step.1);
                glDrawArrays(5, 0, 4);
            }
        }
        glBindFramebuffer(BUFFER, 0);
        glViewport(0, 0, w, h);
        glBindTexture(TEX, self.soft.textures[1]);
        glUniform2f(self.soft.step, 0.0, 0.0);
        glEnable(0x0BE2);
        glBlendColor(0.0, 0.0, 0.0, (k * 3.0).min(1.0));
        glBlendFunc(0x8003, 0x8004);
        glDrawArrays(5, 0, 4);
        glBlendFunc(1, 0x0303);
        glUseProgram(self.program);
    }

    /// Every batch, in order.
    ///
    /// # Safety
    /// With a current context and `quads` in the bound buffer.
    unsafe fn play(&self, which: std::ops::Range<usize>) {
        let size = std::mem::size_of::<Quad>();
        for &(first, n, image) in &self.draws[which] {
            if image != 0 {
                glBindTexture(TEX, image);
            }
            for i in 0..7usize {
                glVertexAttribPointer(i as u32, 4, FLOAT, 0, size as i32, (first * size + i * 16) as *const c_void);
            }
            glDrawArraysInstanced(5, 0, 4, n as i32);
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.set_window(None);
        // SAFETY: nothing of it is used after this. (The display belongs to
        // the whole process.)
        unsafe {
            eglDestroyContext(self.display, self.context);
            eglReleaseThread();
        }
    }
}
