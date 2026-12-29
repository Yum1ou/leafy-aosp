//! What a finger feels. The host notices most of it by itself: buttons that
//! were hit, switches that flipped, sliders and drums that passed a mark.
use crate::sys;

pub fn play(what: &str) {
    sys::call_text("feel", what);
}

/// A light click: something was pressed.
pub fn tap() {
    play("tap");
}

/// One mark further: a page, a place in a row.
pub fn step() {
    play("step");
}

/// A slider under a finger: teeth on its way, a stop at either end.
pub fn along(from: f32, to: f32) {
    const TEETH: f32 = 20.0;
    if from == to {
        return;
    }
    if to <= 0.0 || to >= 1.0 {
        play("edge");
    } else if (from * TEETH).floor() != (to * TEETH).floor() {
        step();
    }
}

/// It was held long enough, or it is in the hand now.
pub fn hold() {
    play("hold");
}
