//! The last wallpapers, a tap away: the sheet the home screen's menu opens.

use crate::app::Ui;
use crate::sys;
use leafy_core::i18n::t;
use leafy_core::layout::Rect;
use leafy_render::png::Image;
use leafy_shell::fonts::MEDIUM;
use std::sync::Arc;

pub struct Walls {
    all: Vec<(String, Option<Arc<Image>>)>,
    hits: Vec<(Rect, usize)>,
    more: Rect,
    panel: Rect,
}

pub enum Tap {
    Set(String),
    More,
    Close,
    None,
}

impl Walls {
    /// None yet: nothing to choose from.
    pub fn open() -> Option<Walls> {
        let all: Vec<_> = sys::ask("walls", "")?.lines().take(8).map(|n| (n.to_string(), sys::wall(n).map(Arc::new))).collect();
        (all.len() > 1).then_some(Walls { all, hits: Vec::new(), more: Rect::default(), panel: Rect::default() })
    }

    pub fn tap(&self, x: f32, y: f32) -> Tap {
        if self.more.contains(x, y) {
            Tap::More
        } else if let Some((_, i)) = self.hits.iter().find(|h| h.0.contains(x, y)) {
            Tap::Set(self.all[*i].0.clone())
        } else if self.panel.contains(x, y) {
            Tap::None
        } else {
            Tap::Close
        }
    }

    pub fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let r = ui.theme.roles.clone();
        let (pad, gap) = (18.0 * s, 10.0 * s);
        let w = area.w - 24.0 * s;
        let one = (w - 2.0 * pad - 3.0 * gap) / 4.0;
        let high = one * 1.9;
        let rows = self.all.len().div_ceil(4) as f32;
        let h = 58.0 * s + rows * (high + gap) - gap + pad;
        let p = Rect::new(area.x + 12.0 * s, area.bottom() - h - 12.0 * s, w, h);
        ui.scene.push_shadow_off(p, 4.0 * s, 28.0 * s, leafy_core::Color::BLACK.with_alpha(0.3), 16.0 * s);
        ui.scene.push_glass(p, 28.0 * s, ui.theme.panel_glass(r.container, 0.97));
        let mut say = |text: &str, x: f32, c| {
            ui.quads.clear();
            ui.text.layout(text, MEDIUM, 16.0 * s, x, p.y + 37.0 * s, c, ui.quads);
            ui.scene.push_text(ui.quads, None);
        };
        say(t("Wallpaper"), p.x + pad + 4.0 * s, r.on_surface);
        let more = t("More");
        let mw = ui.text.measure(more, MEDIUM, 16.0 * s);
        let mut say = |text: &str, x: f32, c| {
            ui.quads.clear();
            ui.text.layout(text, MEDIUM, 16.0 * s, x, p.y + 37.0 * s, c, ui.quads);
            ui.scene.push_text(ui.quads, None);
        };
        say(more, p.right() - pad - 4.0 * s - mw, r.primary);
        self.more = Rect::new(p.right() - pad - mw - 20.0 * s, p.y, mw + 20.0 * s + pad, 56.0 * s);
        self.hits.clear();
        for (i, (_, img)) in self.all.iter().enumerate() {
            let c = Rect::new(p.x + pad + (i % 4) as f32 * (one + gap), p.y + 58.0 * s + (i / 4) as f32 * (high + gap), one, high);
            match img {
                Some(img) => drop(ui.scene.push_image(c, 16.0 * s, img.clone())),
                None => ui.scene.push_solid(c, 16.0 * s, r.container_high),
            }
            self.hits.push((c, i));
        }
        self.panel = p;
    }
}
