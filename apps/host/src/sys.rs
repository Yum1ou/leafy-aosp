//! The little of Android an app needs: its surface and its activity.

use jni::objects::{GlobalRef, JObject, JValue};
use jni::JavaVM;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
struct Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn ANativeWindow_setBuffersGeometry(window: *mut c_void, w: i32, h: i32, format: i32) -> i32;
    fn ANativeWindow_lock(window: *mut c_void, out: *mut Buffer, dirty: *mut Rect) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
}

#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    w: u32,
    h: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[link(name = "jnigraphics")]
extern "C" {
    fn AndroidBitmap_getInfo(env: *mut c_void, bitmap: *mut c_void, info: *mut BitmapInfo) -> i32;
    fn AndroidBitmap_lockPixels(env: *mut c_void, bitmap: *mut c_void, at: *mut *mut c_void) -> i32;
    fn AndroidBitmap_unlockPixels(env: *mut c_void, bitmap: *mut c_void) -> i32;
}

/// The points of a Bitmap of 4 bytes each: with them, their stride, width and height.
pub fn bitmap(env: &jni::JNIEnv, b: &jni::objects::JObject, f: impl FnOnce(&mut [u8], usize, usize, usize) -> bool) -> bool {
    let (e, b) = (env.get_raw() as *mut c_void, b.as_raw() as *mut c_void);
    let mut i = BitmapInfo::default();
    let mut at = std::ptr::null_mut();
    // SAFETY: a live Bitmap; its points are ours between the two calls.
    unsafe {
        if AndroidBitmap_getInfo(e, b, &mut i) != 0 || i.format != 1 || AndroidBitmap_lockPixels(e, b, &mut at) != 0 || at.is_null() {
            return false;
        }
        let done = f(std::slice::from_raw_parts_mut(at.cast(), i.stride as usize * i.h as usize), i.stride as usize, i.w as usize, i.h as usize);
        AndroidBitmap_unlockPixels(e, b);
        done
    }
}

#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32;
}

pub fn log(text: &str) {
    if let Ok(text) = std::ffi::CString::new(text.replace('\0', " ")) {
        // SAFETY: two strings that end in a zero.
        unsafe { __android_log_write(5, c"leafy".as_ptr(), text.as_ptr()) };
    }
}

const RGBA_8888: i32 = 1;

/// A surface, held until it is dropped.
pub struct Window(*mut c_void);
// SAFETY: a counted reference; ANativeWindow may be used from any thread.
unsafe impl Send for Window {}

impl Window {
    pub fn new(env: &jni::JNIEnv, surface: &JObject) -> Option<Window> {
        // SAFETY: both are valid for the length of this call.
        let w = unsafe { ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast()) };
        (!w.is_null()).then_some(Window(w))
    }

    pub fn raw(&self) -> *mut c_void {
        self.0
    }

    pub fn lock(&self, w: i32, h: i32, dirty: &mut Rect) -> Option<Frame<'_>> {
        // SAFETY: the window is ours, `out` is filled when it returns 0.
        unsafe {
            ANativeWindow_setBuffersGeometry(self.0, w, h, RGBA_8888);
            let mut out = std::mem::zeroed::<Buffer>();
            if ANativeWindow_lock(self.0, &mut out, dirty) != 0 || out.bits.is_null() {
                return None;
            }
            Some(Frame { window: self, bits: out.bits.cast(), width: out.width, height: out.height, stride: out.stride })
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the reference taken in `new`.
        unsafe { ANativeWindow_release(self.0) }
    }
}

pub struct Frame<'a> {
    window: &'a Window,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
    /// In pixels.
    pub stride: i32,
}

impl Frame<'_> {
    pub fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: a locked buffer is `stride × height` pixels of 4 bytes.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.stride as usize * self.height as usize * 4) }
    }

    pub fn post(self) {}
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        // SAFETY: locked in `Window::lock`, once.
        unsafe { ANativeWindow_unlockAndPost(self.window.0) };
    }
}

static VM: OnceLock<JavaVM> = OnceLock::new();
/// The newest one: for the threads an app starts.
static ACTIVITY: Mutex<Option<GlobalRef>> = Mutex::new(None);
thread_local! {
    /// The one this app belongs to; several may live in one process.
    static OWN: std::cell::RefCell<Option<GlobalRef>> = const { std::cell::RefCell::new(None) };
}

/// On the app's own thread, before anything else.
pub fn own(activity: Option<GlobalRef>) {
    OWN.with(|o| *o.borrow_mut() = activity);
}

/// This thread's activity, for a thread it starts.
pub fn mine() -> Option<GlobalRef> {
    OWN.with(|o| o.borrow().clone())
}

pub fn attach(env: &jni::JNIEnv, activity: &JObject) -> Option<GlobalRef> {
    if let Ok(vm) = env.get_java_vm() {
        let _ = VM.set(vm);
    }
    let activity = env.new_global_ref(activity).ok();
    *ACTIVITY.lock().unwrap() = activity.clone();
    activity
}

fn with_activity(f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<()>) {
    let Some(vm) = VM.get() else { return };
    let own = OWN.with(|o| o.borrow().clone());
    let Some(activity) = own.or_else(|| ACTIVITY.lock().unwrap().clone()) else { return };
    let Ok(mut env) = vm.attach_current_thread_permanently() else { return };
    // The thread never goes back to Java: nothing else would free what is made.
    if env.with_local_frame(8, |env| f(env, activity.as_obj())).is_err() {
        let _ = env.exception_clear();
    }
}

/// Call `void name()` of the activity (it moves to the UI thread by itself).
pub fn call(name: &str) {
    with_activity(|env, a| env.call_method(a, name, "()V", &[]).map(drop));
}

pub fn call_bool(name: &str, on: bool) {
    with_activity(|env, a| env.call_method(a, name, "(Z)V", &[JValue::Bool(on as u8)]).map(drop));
}

pub fn call_text(name: &str, text: &str) {
    with_activity(|env, a| {
        let s = env.new_string(text)?;
        env.call_method(a, name, "(Ljava/lang/String;)V", &[JValue::Object(&s)]).map(drop)
    });
}

/// Ask the activity: `String name(String)`.
pub fn ask(name: &str, arg: &str) -> Option<String> {
    let mut out = None;
    with_activity(|env, a| {
        let s = env.new_string(arg)?;
        let r = env.call_method(a, name, "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&s)])?.l()?;
        if !r.is_null() {
            out = Some(env.get_string(&r.into())?.into());
        }
        Ok(())
    });
    out
}

/// Ask the app's Java half (`Part`) to do or tell `verb`.
pub fn part(verb: &str, arg: &str) -> String {
    ask("part", &format!("{verb}\n{arg}")).unwrap_or_default()
}

/// A picture the Java half has.
pub fn part_image(verb: &str, arg: &str) -> Option<leafy_render::png::Image> {
    leafy_render::droid::bytes(&bytes("partBytes", &format!("{verb}\n{arg}")), |w, h| (w, h)).map(|i| i.0)
}

/// Bytes the Java half has.
pub fn part_bytes(verb: &str, arg: &str) -> Vec<u8> {
    bytes("partBytes", &format!("{verb}\n{arg}"))
}

/// A picture out of a film, about `side` wide.
pub fn film(path: &std::path::Path, side: u32) -> Option<leafy_render::png::Image> {
    let mut data = Vec::new();
    with_activity(|env, a| {
        let s = env.new_string(path.to_string_lossy())?;
        let r = env.call_method(a, "film", "(Ljava/lang/String;I)[B", &[JValue::Object(&s), JValue::Int(side as i32)])?.l()?;
        if !r.is_null() {
            data = env.convert_byte_array(jni::objects::JByteArray::from(r))?;
        }
        Ok(())
    });
    leafy_render::droid::bytes(&data, |w, h| (w, h)).map(|i| i.0)
}

/// Minutes a time zone is ahead of UTC now.
pub fn zone_minutes(zone: &str) -> Option<i32> {
    ask("zoneMinutes", zone)?.parse().ok()
}

pub fn zones() -> Vec<String> {
    ask("zones", "").unwrap_or_default().lines().map(str::to_string).collect()
}

/// An emoji as Android draws it, with whatever font it uses now.
pub fn emoji(ch: char) -> Option<leafy_render::png::Image> {
    let mut data = Vec::new();
    with_activity(|env, a| {
        let s = env.new_string(ch.to_string())?;
        let r = env.call_method(a, "emoji", "(Ljava/lang/String;)[B", &[JValue::Object(&s)])?.l()?;
        if !r.is_null() {
            data = env.convert_byte_array(jni::objects::JByteArray::from(r))?;
        }
        Ok(())
    });
    leafy_render::droid::bytes(&data, |w, h| (w, h)).map(|i| i.0)
}

/// A small picture (premultiplied RGBA) over the window at (x, y); an empty
/// one takes it away.
pub fn pop(rgba: &[u8], w: i32, h: i32, x: i32, y: i32) {
    with_activity(|env, a| {
        let data = env.byte_array_from_slice(rgba)?;
        env.call_method(a, "pop", "([BIIII)V", &[JValue::Object(&data), JValue::Int(w), JValue::Int(h), JValue::Int(x), JValue::Int(y)])?;
        Ok(())
    });
}

fn bytes(name: &str, arg: &str) -> Vec<u8> {
    let mut data = Vec::new();
    with_activity(|env, a| {
        let s = env.new_string(arg)?;
        let r = env.call_method(a, name, "(Ljava/lang/String;)[B", &[JValue::Object(&s)])?.l()?;
        if !r.is_null() {
            data = env.convert_byte_array(jni::objects::JByteArray::from(r))?;
        }
        Ok(())
    });
    data
}

/// An app's icon in the shape and colours the home screen asks for.
pub fn app_icon(name: &str) -> Option<leafy_render::png::Image> {
    square(bytes("icon", name))
}

/// The picture of what plays.
pub fn song_cover() -> Option<leafy_render::png::Image> {
    square(bytes("cover", ""))
}

pub fn note_icon(id: u32) -> Option<leafy_render::png::Image> {
    square(bytes("noteIcon", &id.to_string()))
}

/// Premultiplied RGBA of a square picture.
fn square(mut rgba: Vec<u8>) -> Option<leafy_render::png::Image> {
    let side = ((rgba.len() / 4) as f64).sqrt() as u32;
    if side == 0 || (side * side * 4) as usize != rgba.len() {
        return None;
    }
    for p in rgba.chunks_exact_mut(4).filter(|p| p[3] != 0 && p[3] != 255) {
        for i in 0..3 {
            p[i] = (p[i] as u32 * 255 / p[3] as u32).min(255) as u8;
        }
    }
    Some(leafy_render::png::Image { width: side, height: side, rgba })
}

/// A PNG or JPEG the activity gives.
pub fn picture(name: &str, arg: &str) -> Option<leafy_render::png::Image> {
    leafy_render::droid::bytes(&bytes(name, arg), |w, h| (w, h)).map(|i| i.0)
}

/// The cover of what plays now.
pub fn cover() -> Option<leafy_render::png::Image> {
    leafy_render::droid::bytes(&bytes("cover", ""), |w, h| (w, h)).map(|i| i.0)
}

/// A wallpaper that was, small, cut to a phone's shape.
#[cfg(feature = "home")]
pub fn wall(name: &str) -> Option<leafy_render::png::Image> {
    leafy_render::droid::bytes(&bytes("wall", name), |w, h| (w, h)).map(|i| i.0)
}

pub fn settings() -> Vec<(String, String)> {
    ask("settings", "").unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.into(), v.into())).collect()
}
