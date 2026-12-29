//! Pictures read by Android itself (AImageDecoder): JPEG, PNG, WebP, GIF,
//! HEIF, AVIF, turned the way the camera was held.

use crate::png::Image;
use std::ffi::c_void;
use std::os::fd::AsRawFd;

#[link(name = "jnigraphics")]
extern "C" {
    fn AImageDecoder_createFromFd(fd: i32, out: *mut *mut c_void) -> i32;
    fn AImageDecoder_createFromBuffer(data: *const c_void, len: usize, out: *mut *mut c_void) -> i32;
    fn AImageDecoder_delete(d: *mut c_void);
    fn AImageDecoder_getHeaderInfo(d: *const c_void) -> *const c_void;
    fn AImageDecoderHeaderInfo_getWidth(h: *const c_void) -> i32;
    fn AImageDecoderHeaderInfo_getHeight(h: *const c_void) -> i32;
    fn AImageDecoder_setAndroidBitmapFormat(d: *mut c_void, format: i32) -> i32;
    fn AImageDecoder_setUnpremultipliedRequired(d: *mut c_void, on: bool) -> i32;
    fn AImageDecoder_setDataSpace(d: *mut c_void, space: i32) -> i32;
    fn AImageDecoder_setTargetSize(d: *mut c_void, w: i32, h: i32) -> i32;
    fn AImageDecoder_getMinimumStride(d: *mut c_void) -> usize;
    fn AImageDecoder_decodeImage(d: *mut c_void, px: *mut c_void, stride: usize, len: usize) -> i32;
}

#[repr(C)]
struct Info {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[link(name = "jnigraphics")]
extern "C" {
    fn AndroidBitmap_compress(info: *const Info, space: i32, px: *const c_void, format: i32, quality: i32, to: *mut c_void, write: extern "C" fn(*mut c_void, *const c_void, usize) -> bool) -> i32;
}

/// A picture as a PNG or JPEG file.
pub fn write(i: &Image, png: bool, quality: i32) -> Option<Vec<u8>> {
    extern "C" fn more(to: *mut c_void, data: *const c_void, n: usize) -> bool {
        // SAFETY: `to` is the vector below; `data` holds `n` bytes.
        unsafe { (*to.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(data.cast(), n)) };
        true
    }
    if i.rgba.len() < i.width as usize * i.height as usize * 4 {
        return None;
    }
    let mut out: Vec<u8> = Vec::new();
    // Not premultiplied (2); a JPEG has no holes (1).
    let info = Info { width: i.width, height: i.height, stride: i.width * 4, format: RGBA_8888, flags: if png { 2 } else { 1 } };
    // SAFETY: the pixels are as many as `info` says.
    let r = unsafe { AndroidBitmap_compress(&info, SRGB, i.rgba.as_ptr().cast(), png as i32, quality, (&raw mut out).cast(), more) };
    (r == 0 && !out.is_empty()).then_some(out)
}

const RGBA_8888: i32 = 1;
const SRGB: i32 = 142_671_872;
/// More than any phone's camera makes in one piece.
const MOST: u64 = 60_000_000;

struct Decoder(*mut c_void);

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: made by one of the two `create…`.
        unsafe { AImageDecoder_delete(self.0) }
    }
}

/// Decode to the size `want` makes of the picture's own; also gives that.
fn decode(d: Decoder, want: impl FnOnce(u32, u32) -> (u32, u32)) -> Option<(Image, (u32, u32))> {
    // SAFETY: the decoder lives until the end; the buffer is as large as
    // the decoder says it must be.
    unsafe {
        let head = AImageDecoder_getHeaderInfo(d.0);
        let own = (AImageDecoderHeaderInfo_getWidth(head).max(0) as u32, AImageDecoderHeaderInfo_getHeight(head).max(0) as u32);
        let (w, h) = want(own.0, own.1);
        let (w, h) = (w.max(1), h.max(1));
        if own.0 == 0 || own.1 == 0 || w as u64 * h as u64 > MOST {
            return None;
        }
        AImageDecoder_setAndroidBitmapFormat(d.0, RGBA_8888);
        AImageDecoder_setUnpremultipliedRequired(d.0, true);
        AImageDecoder_setDataSpace(d.0, SRGB);
        if (w, h) != own && AImageDecoder_setTargetSize(d.0, w as i32, h as i32) != 0 {
            return None;
        }
        let stride = AImageDecoder_getMinimumStride(d.0);
        if stride != w as usize * 4 {
            return None;
        }
        let mut rgba = vec![0u8; stride * h as usize];
        // -1, -2: cut short or damaged further on: what there is, is shown.
        let got = AImageDecoder_decodeImage(d.0, rgba.as_mut_ptr().cast(), stride, rgba.len());
        matches!(got, 0 | -1 | -2).then_some((Image { width: w, height: h, rgba }, own))
    }
}

pub fn file(path: &std::path::Path, want: impl FnOnce(u32, u32) -> (u32, u32)) -> Option<(Image, (u32, u32))> {
    let f = std::fs::File::open(path).ok()?;
    let mut d = std::ptr::null_mut();
    // SAFETY: the file stays open until the decoder is gone.
    let ok = unsafe { AImageDecoder_createFromFd(f.as_raw_fd(), &mut d) } == 0;
    if ok { decode(Decoder(d), want) } else { None }
}

pub fn bytes(data: &[u8], want: impl FnOnce(u32, u32) -> (u32, u32)) -> Option<(Image, (u32, u32))> {
    let mut d = std::ptr::null_mut();
    // SAFETY: `data` outlives the decoder.
    let ok = unsafe { AImageDecoder_createFromBuffer(data.as_ptr().cast(), data.len(), &mut d) } == 0;
    if ok { decode(Decoder(d), want) } else { None }
}

/// The size that just covers `w` × `h`.
pub fn cover(w: u32, h: u32) -> impl FnOnce(u32, u32) -> (u32, u32) {
    move |iw, ih| {
        let k = (w as f32 / iw as f32).max(h as f32 / ih as f32).min(1.0);
        ((iw as f32 * k).ceil() as u32, (ih as f32 * k).ceil() as u32)
    }
}

/// The size that fits in a square of `side`.
pub fn within(side: u32) -> impl FnOnce(u32, u32) -> (u32, u32) {
    move |iw, ih| {
        let k = (side as f32 / iw.max(ih) as f32).min(1.0);
        ((iw as f32 * k).round() as u32, (ih as f32 * k).round() as u32)
    }
}
