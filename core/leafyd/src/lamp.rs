//! Lights at the back: the torch in steps where Android itself knows only on
//! and off, and the Glyph of Nothing phones.

use crate::sys::{log, read};
use std::path::{Path, PathBuf};

pub struct Lamp {
    leds: PathBuf,
    /// The lights of the Glyph listen here, where there are any.
    pub glyph: Option<std::sync::mpsc::Sender<crate::glyph::Say>>,
    /// What the camera's own service gives each diode.
    usual: Vec<(PathBuf, u32)>,
}

impl Lamp {
    pub fn new(leds: &str) -> Lamp {
        Lamp { leds: leds.into(), glyph: None, usual: Vec::new() }
    }

    fn diodes(&self, starts: &str) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.leds)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(starts))
            .map(|e| e.path().join("brightness"))
            .collect();
        v.sort();
        v
    }

    /// For the panel and the Settings app: which lights are here.
    pub fn has(&self) -> String {
        let steps = !self.diodes("led:torch_").is_empty() && !self.diodes("led:switch_").is_empty();
        format!("glyph={}\ntorch={}\n", crate::glyph::Lights::find(&self.leds).is_some() as u8, steps as u8)
    }

    pub fn say(&self, what: crate::glyph::Say) {
        if let Some(g) = &self.glyph {
            let _ = g.send(what);
        }
    }

    /// Wakes the Glyph, where the phone has one.
    pub fn start(&mut self, v: &leafy_schema::Values) {
        if let Some(l) = crate::glyph::Lights::find(&self.leds) {
            let (tell, says) = std::sync::mpsc::channel();
            crate::glyph::run(l, crate::glyph::Look::of(v), says);
            crate::glyph::listen(tell.clone());
            self.glyph = Some(tell);
        }
    }

    /// The torch is on already. Never brighter than the phone lights it
    /// itself: more would overheat it.
    pub fn torch(&mut self, step: u32) {
        let now: Vec<(PathBuf, u32)> = self.diodes("led:torch_").into_iter().filter_map(|p| read(p.to_str()?)?.trim().parse().ok().map(|n| (p, n))).collect();
        if self.usual.is_empty() {
            self.usual = now.into_iter().filter(|(_, n)| *n > 0).collect();
        }
        if self.usual.is_empty() || !(1..=4).contains(&step) {
            return;
        }
        let switches: Vec<PathBuf> = self.diodes("led:switch_").into_iter().filter(|p| p.to_str().and_then(read).is_some_and(|v| v.trim() != "0")).collect();
        switches.iter().for_each(|p| put(p, 0));
        for (p, n) in &self.usual {
            put(p, (n * step).div_ceil(4));
        }
        switches.iter().for_each(|p| put(p, 1));
    }
}

fn put(p: &Path, n: u32) {
    if let Err(e) = std::fs::write(p, n.to_string()) {
        log(&format!("{}: {e}", p.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_reach_the_lights() {
        let dir = std::env::temp_dir().join(format!("leafy-lamp-{}", std::process::id()));
        let file = |p: &str, v: &str| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        let at = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        file("led:torch_0/brightness", "90");
        file("led:torch_1/brightness", "0");
        file("led:switch_0/brightness", "1");
        file("led:switch_1/brightness", "0");
        let mut l = Lamp::new(dir.to_str().unwrap());
        assert_eq!(l.has(), "glyph=0\ntorch=1\n");
        l.torch(1);
        assert_eq!((at("led:torch_0/brightness"), at("led:torch_1/brightness"), at("led:switch_0/brightness"), at("led:switch_1/brightness")), ("23".into(), "0".into(), "1".into(), "0".into()));
        l.torch(4);
        assert_eq!(at("led:torch_0/brightness"), "90");
        file("aw210xx_led/all_white_leds_br", "0");
        file("aw210xx_led/frame_leds_effect", "0");
        assert_eq!(l.has(), "glyph=1\ntorch=1\n");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
