//! Three fingers moved down, read from the touch screen itself. The thread
//! exists only while the gesture is switched on.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;

const EV_SYN: u16 = 0;
const EV_ABS: u16 = 3;
const SLOT: u16 = 0x2f;
const POS_X: u16 = 0x35;
const POS_Y: u16 = 0x36;
const TRACKING: u16 = 0x39;

/// Fingers on the glass.
#[derive(Default)]
pub struct Fingers {
    slot: usize,
    /// Start and current place of each finger; `None` when it is up.
    down: [Option<(Option<(i32, i32)>, i32, i32)>; 10],
    done: bool,
}

impl Fingers {
    /// One event; true when three fingers have just come down by `far`.
    pub fn event(&mut self, kind: u16, code: u16, value: i32, far: i32) -> bool {
        if kind == EV_ABS {
            if code == SLOT {
                self.slot = value.clamp(0, 9) as usize;
            }
            let f = &mut self.down[self.slot];
            match code {
                TRACKING if value < 0 => *f = None,
                TRACKING => *f = Some((None, 0, 0)),
                POS_X => if let Some(f) = f { f.1 = value },
                POS_Y => if let Some(f) = f { f.2 = value },
                _ => {}
            }
            return false;
        }
        if kind != EV_SYN || code != 0 {
            return false;
        }
        for f in self.down.iter_mut().flatten() {
            if f.0.is_none() {
                f.0 = Some((f.1, f.2));
            }
        }
        let moved: Vec<(i32, i32)> = self.down.iter().flatten().filter_map(|f| f.0.map(|s| (f.1 - s.0, f.2 - s.1))).collect();
        if moved.is_empty() {
            self.done = false;
        }
        if self.done || moved.len() != 3 || !moved.iter().all(|m| m.1 > far && m.1 > m.0.abs() * 2) {
            // A fourth finger is some other gesture.
            self.done |= moved.len() > 3;
            return false;
        }
        self.done = true;
        true
    }
}

/// `EVIOCG…(size)` of an input device.
fn ask(f: &File, nr: u32, buf: &mut [u8]) -> bool {
    let req = (2u32 << 30) | ((buf.len() as u32) << 16) | (0x45 << 8) | nr;
    // SAFETY: the kernel writes at most `buf.len()` bytes, the size in `req`.
    unsafe { libc::ioctl(f.as_raw_fd(), req as _, buf.as_mut_ptr()) >= 0 }
}

/// The touch screen and how tall it is in its own units.
fn screen() -> Option<(File, i32)> {
    for e in std::fs::read_dir("/dev/input").ok()?.flatten() {
        let Ok(f) = File::open(e.path()) else { continue };
        // INPUT_PROP_DIRECT: a screen, not a touch pad.
        let mut props = [0u8; 4];
        let mut y = [0u8; 24];
        if ask(&f, 0x09, &mut props) && props[0] & 2 != 0 && ask(&f, 0x40 + POS_Y as u32, &mut y) {
            let max = i32::from_ne_bytes(y[8..12].try_into().unwrap());
            if max > 0 {
                return Some((f, max));
            }
        }
    }
    None
}

static TURN: AtomicU32 = AtomicU32::new(0);

/// Start, or stop with `false`. The old thread leaves at its next event.
pub fn watch<T: Send + 'static>(on: bool, tell: Sender<T>, what: fn() -> T) {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    if !on {
        return;
    }
    std::thread::spawn(move || {
        let Some((mut f, tall)) = screen() else { return crate::sys::log("no touch screen found") };
        const ONE: usize = std::mem::size_of::<libc::input_event>();
        let mut buf = [0u8; ONE * 64];
        let mut fingers = Fingers::default();
        while let Ok(n) = f.read(&mut buf) {
            if TURN.load(Ordering::SeqCst) != turn || n == 0 {
                return;
            }
            for e in buf[..n].chunks_exact(ONE) {
                let e = &e[ONE - 8..];
                let (k, c) = (u16::from_ne_bytes([e[0], e[1]]), u16::from_ne_bytes([e[2], e[3]]));
                if fingers.event(k, c, i32::from_ne_bytes([e[4], e[5], e[6], e[7]]), tall / 8) && tell.send(what()).is_err() {
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swipe(n: i32, dy: i32) -> usize {
        let mut f = Fingers::default();
        let mut hits = 0;
        for step in 0..=10 {
            for i in 0..n {
                f.event(EV_ABS, SLOT, i, 100);
                if step == 0 {
                    f.event(EV_ABS, TRACKING, i + 1, 100);
                }
                f.event(EV_ABS, POS_X, 100 * i, 100);
                f.event(EV_ABS, POS_Y, 500 + dy * step / 10, 100);
            }
            hits += f.event(EV_SYN, 0, 0, 100) as usize;
        }
        hits
    }

    #[test]
    fn only_three_fingers_down() {
        assert_eq!((swipe(3, 400), swipe(2, 400), swipe(4, 400), swipe(3, -400), swipe(3, 50)), (1, 0, 0, 0, 0));
    }
}
