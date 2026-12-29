//! An app with others on top of it: the gallery's editor and its sorting, the
//! files' cleaning. `app::NEXT` says what is wanted, "" to go back.

use crate::app::{App, Cx, Ev, Finger, Ui, NEXT};
use leafy_core::layout::Rect;
use std::time::Duration;

pub struct Over {
    base: Box<dyn App>,
    top: Vec<Box<dyn App>>,
    open: fn(&str, &str) -> Option<Box<dyn App>>,
}

/// Opens `what` over the app, or goes back.
pub fn go(what: impl Into<String>) {
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(what.into());
}

impl Over {
    pub fn new(base: Box<dyn App>, open: fn(&str, &str) -> Option<Box<dyn App>>) -> Over {
        Over { base, top: Vec::new(), open }
    }
    fn now(&self) -> &dyn App {
        self.top.last().unwrap_or(&self.base).as_ref()
    }
    fn now_mut(&mut self) -> &mut dyn App {
        self.top.last_mut().unwrap_or(&mut self.base).as_mut()
    }
    fn turn(&mut self) -> bool {
        let Some(what) = NEXT.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
        if what.is_empty() {
            if let Some(mut a) = self.top.pop() {
                a.closing();
            }
            self.base.poll();
        } else {
            let (verb, arg) = what.split_once('\n').unwrap_or((&what, ""));
            self.top.extend((self.open)(verb, arg));
        }
        true
    }
}

impl App for Over {
    fn app_id(&self) -> &'static str {
        self.base.app_id()
    }
    fn title(&self) -> String {
        self.now().title()
    }
    fn size(&self) -> (u32, u32) {
        self.base.size()
    }
    fn takes_files(&self) -> bool {
        self.base.takes_files()
    }
    fn holds_menu(&self) -> bool {
        self.now().holds_menu()
    }
    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.turn();
        self.now_mut().paint(ui, area);
    }
    fn event(&mut self, cx: &mut Cx, area: Rect, ev: &Ev) {
        self.now_mut().event(cx, area, ev);
        if self.turn() {
            cx.redraw();
        }
    }
    fn animating(&self) -> bool {
        self.now().animating()
    }
    fn tick(&mut self, dt: f32) {
        self.now_mut().tick(dt);
    }
    fn wakeup(&self) -> Option<Duration> {
        self.now().wakeup()
    }
    fn poll(&mut self) -> bool {
        let n = self.now_mut().poll();
        self.turn() || n
    }
    fn touch_drags(&self) -> bool {
        self.now().touch_drags()
    }
    fn canvas(&self, x: f32, y: f32) -> bool {
        self.now().canvas(x, y)
    }
    fn finger(&mut self, cx: &mut Cx, f: &Finger) {
        self.now_mut().finger(cx, f);
    }
    fn full(&self) -> bool {
        self.now().full()
    }
    fn told(&mut self, what: &str) {
        if let Some(w) = what.strip_prefix("over\n") {
            go(w);
            self.turn();
            return;
        }
        self.now_mut().told(what);
    }
    fn closing(&mut self) {
        for a in &mut self.top {
            a.closing();
        }
        self.base.closing();
    }
}
