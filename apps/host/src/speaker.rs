//! Sound out of a pipe straight to Android: 16 bits, stereo, 48000 Hz.

use std::ffi::c_void;
use std::io::Read;

#[link(name = "aaudio")]
extern "C" {
    fn AAudio_createStreamBuilder(b: *mut *mut c_void) -> i32;
    fn AAudioStreamBuilder_setSampleRate(b: *mut c_void, rate: i32);
    fn AAudioStreamBuilder_setChannelCount(b: *mut c_void, n: i32);
    fn AAudioStreamBuilder_setFormat(b: *mut c_void, f: i32);
    fn AAudioStreamBuilder_openStream(b: *mut c_void, s: *mut *mut c_void) -> i32;
    fn AAudioStreamBuilder_delete(b: *mut c_void) -> i32;
    fn AAudioStream_requestStart(s: *mut c_void) -> i32;
    fn AAudioStream_write(s: *mut c_void, data: *const c_void, frames: i32, wait: i64) -> i32;
    fn AAudioStream_close(s: *mut c_void) -> i32;
}

const SHORTS: i32 = 1;

fn open() -> Option<*mut c_void> {
    // SAFETY: the stream belongs to the one thread that asked for it.
    unsafe {
        let (mut b, mut s) = (std::ptr::null_mut(), std::ptr::null_mut());
        if AAudio_createStreamBuilder(&mut b) != 0 {
            return None;
        }
        AAudioStreamBuilder_setSampleRate(b, 48000);
        AAudioStreamBuilder_setChannelCount(b, 2);
        AAudioStreamBuilder_setFormat(b, SHORTS);
        let ok = AAudioStreamBuilder_openStream(b, &mut s) == 0;
        AAudioStreamBuilder_delete(b);
        if !ok || AAudioStream_requestStart(s) != 0 {
            return None;
        }
        Some(s)
    }
}

/// Until the other end closes. Whoever writes there is held to the sound's own pace.
pub fn play(mut from: impl Read) {
    let mut out = None;
    let mut block = [0u8; 4 * 960];
    while from.read_exact(&mut block).is_ok() {
        if out.is_none() {
            out = open();
        }
        // SAFETY: a whole block of 960 pairs of 16-bit numbers.
        let sent = out.is_some_and(|s| unsafe { AAudioStream_write(s, block.as_ptr().cast(), 960, 500_000_000) } == 960);
        if !sent {
            // Headphones pulled out, say: another stream next time.
            if let Some(s) = out.take() {
                unsafe { AAudioStream_close(s) };
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    if let Some(s) = out {
        unsafe { AAudioStream_close(s) };
    }
}
