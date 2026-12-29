//! The Glyph: the lights at the back of Nothing phones, each of its own and
//! never only on or off. What to show comes from Android's interface through
//! a socket; which light is which is known for each phone from its kernel's
//! driver, and where it sits from the zones of Better Nothing Music Visualizer.

use crate::sys::{log, read};
use leafy_schema::Values;
use std::io::{BufRead, BufReader, Write};
#[cfg(target_os = "android")]
use std::os::android::net::SocketAddrExt;
#[cfg(target_os = "linux")]
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Where a light is on the back, from the top left corner, 0..1.
type At = (f32, f32);

/// One kind of phone.
struct Kind {
    /// The folder below `leds`, the file for a whole frame, the one for all.
    dir: &'static str,
    frame: &'static str,
    all: &'static str,
    most: f32,
    lights: usize,
}

const KINDS: [Kind; 4] = [
    // Phone (1)
    Kind { dir: "aw210xx_led", frame: "frame_leds_effect", all: "all_white_leds_br", most: 4095.0, lights: 15 },
    // Phone (2)
    Kind { dir: "led_strips", frame: "frame_brightness", all: "all_white_brightness", most: 255.0, lights: 33 },
    // Phone (2a)
    Kind { dir: "aw20036_led", frame: "frame_brightness", all: "all_white_brightness", most: 255.0, lights: 26 },
    // Phone (3a) and (3a) Pro
    Kind { dir: "aw20036_led", frame: "frame_brightness", all: "all_brightness", most: 255.0, lights: 36 },
];

fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32, n: usize) -> Vec<At> {
    (0..n)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / (n - 1).max(1) as f32).to_radians();
            // The back is about twice as high as it is wide.
            (cx + r * a.cos(), cy + r * a.sin() * 0.48)
        })
        .collect()
}

fn line(from: At, to: At, n: usize) -> Vec<At> {
    (0..n).map(|i| i as f32 / (n - 1).max(1) as f32).map(|k| (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)).collect()
}

/// What the lights of a phone are good for.
pub struct Map {
    pub at: Vec<At>,
    /// The row that shows how much there is of something, from its empty end.
    pub charge: Vec<usize>,
    pub volume: Vec<usize>,
    /// The parts in the middle, once round: over the charging coil.
    pub centre: Vec<usize>,
    /// Lights that belong together: each is one band of the music.
    pub zones: Vec<Vec<usize>>,
}

pub fn map(lights: usize) -> Map {
    let one = |r: std::ops::Range<usize>| r.map(|i| vec![i]).collect::<Vec<_>>();
    match lights {
        15 => {
            let mut at = vec![(0.2, 0.12), (0.8, 0.15)];
            at.extend([(0.28, 0.6), (0.72, 0.6), (0.72, 0.38), (0.28, 0.38)]);
            at.extend([(0.5, 0.95)]);
            at.extend(line((0.5, 0.91), (0.5, 0.76), 8));
            let bar: Vec<usize> = (6..15).collect();
            Map { at, charge: bar.clone(), volume: bar, centre: vec![5, 4, 3, 2], zones: vec![(6..9).collect(), (9..12).collect(), (12..15).collect(), vec![2], vec![3], vec![4], vec![5], vec![0], vec![1]] }
        }
        33 => {
            let mut at = vec![(0.12, 0.08), (0.24, 0.2), (0.8, 0.14)];
            at.extend(arc(0.5, 0.48, 0.32, 225.0, 360.0, 16));
            at.extend([(0.18, 0.42), (0.2, 0.56), (0.36, 0.63), (0.64, 0.63), (0.82, 0.53)]);
            at.extend([(0.5, 0.95)]);
            at.extend(line((0.5, 0.91), (0.5, 0.76), 8));
            let mut zones = vec![(24..29).collect(), (29..33).collect(), vec![19], vec![20], vec![21], vec![22], vec![23]];
            zones.extend([(3..8).collect(), (8..14).collect(), (14..19).collect(), vec![2], vec![0, 1]]);
            Map { at, charge: (24..33).collect(), volume: (3..19).collect(), centre: (3..19).chain((19..24).rev()).collect(), zones }
        }
        26 => {
            let mut at = arc(0.5, 0.16, 0.38, 100.0, 190.0, 24);
            at.extend([(0.85, 0.12), (0.62, 0.3)]);
            let mut zones: Vec<Vec<usize>> = (0..6).map(|i| (i * 4..i * 4 + 4).collect()).collect();
            zones.extend([vec![24], vec![25]]);
            Map { at, charge: (0..24).collect(), volume: (0..24).collect(), centre: (0..24).collect(), zones }
        }
        36 => {
            let mut at = arc(0.5, 0.17, 0.4, 230.0, 130.0, 20);
            at.extend(arc(0.5, 0.17, 0.4, -40.0, 40.0, 11));
            at.extend(arc(0.5, 0.17, 0.4, 110.0, 70.0, 5));
            let mut zones: Vec<Vec<usize>> = vec![(31..36).collect()];
            zones.extend((0..5).map(|i| (i * 4..i * 4 + 4).collect::<Vec<_>>()).rev());
            zones.extend([(20..24).collect(), (24..28).collect(), (28..31).collect()]);
            Map { at, charge: (20..31).rev().collect(), volume: (0..20).collect(), centre: (0..36).collect(), zones }
        }
        n => Map { at: vec![(0.5, 0.5); n], charge: (0..n).collect(), volume: (0..n).collect(), centre: (0..n).collect(), zones: one(0..n) },
    }
}

/// The files of the lights here.
pub struct Lights {
    dir: PathBuf,
    kind: Option<&'static Kind>,
    /// (3a) Lite: one lamp that only knows on and off.
    lone: Option<PathBuf>,
    last: Vec<u32>,
}

impl Lights {
    pub fn find(leds: &Path) -> Option<Lights> {
        let lone = leds.join("noth_leds/state");
        if lone.exists() {
            return Some(Lights { dir: leds.join("noth_leds"), kind: None, lone: Some(lone), last: vec![0] });
        }
        let kind = KINDS.iter().find(|k| leds.join(k.dir).join(k.frame).exists() && leds.join(k.dir).join(k.all).exists())?;
        Some(Lights { dir: leds.join(kind.dir), kind: Some(kind), lone: None, last: vec![u32::MAX; kind.lights] })
    }

    pub fn count(&self) -> usize {
        self.kind.map_or(1, |k| k.lights)
    }

    /// Each light 0..1 as the eye sees it.
    fn show(&mut self, frame: &[f32]) -> std::io::Result<()> {
        let most = self.kind.map_or(1.0, |k| k.most);
        let now: Vec<u32> = frame.iter().map(|v| if self.lone.is_some() { (*v > 0.3) as u32 } else { (v.clamp(0.0, 1.0).powf(2.2) * most).round() as u32 }).collect();
        if now == self.last {
            return Ok(());
        }
        let Some(kind) = self.kind else {
            std::fs::write(self.lone.as_ref().unwrap(), now[0].to_string())?;
            self.last = now;
            return Ok(());
        };
        // Its driver sleeps until told that somebody else lights them now.
        let mode = self.dir.join("operating_mode");
        if mode.exists() && read(mode.to_str().unwrap_or_default()).as_deref() != Some("1") {
            std::fs::write(&mode, "1")?;
        }
        let text: Vec<String> = now.iter().map(u32::to_string).collect();
        // One write: a frame that comes in two is none for the driver.
        std::fs::OpenOptions::new().write(true).open(self.dir.join(kind.frame))?.write_all((text.join(" ") + "\n").as_bytes())?;
        self.last = now;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feed {
    Nothing,
    Wire,
    /// By the coil under the lights in the middle.
    Air,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// The torch's step, 0..4.
    Torch(u32),
    Ring(bool),
    Note,
    /// A notification of a chosen app has not been looked at.
    Wait(bool),
    /// Something is under way: how far.
    Progress(Option<f32>),
    Volume(f32),
    /// How full, and what charges it.
    Charge(f32, Feed),
    /// The charging phone was moved: somebody may want to know.
    Moved,
    /// Loudness of the bands from the lowest; none: it is quiet now.
    Music(Vec<f32>),
    Look(Look),
}

/// What the settings say.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub on: bool,
    pub bright: f32,
    pub ring: String,
    pub note: String,
    pub volume: bool,
    pub charge: String,
    pub music: String,
}

impl Look {
    pub fn of(v: &Values) -> Look {
        Look {
            on: v.on("glyph.own"),
            bright: v.get("glyph.bright").parse().unwrap_or(0.8),
            ring: v.get("glyph.ring").into(),
            note: v.get("glyph.note").into(),
            volume: v.on("glyph.volume"),
            charge: v.get("glyph.charge").into(),
            music: v.get("glyph.vis").into(),
        }
    }
}

fn parse(line: &str) -> Option<Say> {
    let mut p = line.split_ascii_whitespace();
    let part = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
    Some(match p.next()? {
        "ring" => Say::Ring(p.next()? == "1"),
        "note" => Say::Note,
        "wait" => Say::Wait(p.next()? == "1"),
        "progress" => Say::Progress(p.next().and_then(part)),
        "volume" => Say::Volume(part(p.next()?)?),
        "charge" => Say::Charge(
            part(p.next()?)?,
            match p.next()? {
                "1" => Feed::Wire,
                "2" => Feed::Air,
                _ => Feed::Nothing,
            },
        ),
        "moved" => Say::Moved,
        "music" => Say::Music(p.take(32).filter_map(part).collect()),
        _ => return None,
    })
}

/// What Android's interface hears, line by line.
pub fn listen(tell: Sender<Say>) {
    std::thread::spawn(move || loop {
        let to = SocketAddr::from_abstract_name("leafy.glyph").and_then(|a| UnixStream::connect_addr(&a));
        if let Ok(s) = to {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                if let Some(say) = parse(&line) {
                    if tell.send(say).is_err() {
                        return;
                    }
                }
            }
            // The interface went away in the middle of something.
            let _ = tell.send(Say::Ring(false));
            let _ = tell.send(Say::Music(Vec::new()));
        }
        std::thread::sleep(Duration::from_secs(5));
    });
}

const VOLUME_STAYS: f32 = 1.4;
const CHARGE_STAYS: f32 = 5.0;
const AIR_TAKES: f32 = 2.6;
const NOTE_TAKES: f32 = 2.4;

/// What is going on, and the light it asks for.
pub struct Stage {
    pub map: Map,
    look: Look,
    torch: u32,
    /// Seconds since each began.
    ring: Option<f32>,
    note: Option<f32>,
    wait: bool,
    progress: Option<f32>,
    volume: (f32, Option<f32>),
    charge: (f32, bool, Option<f32>),
    /// Seconds since it was laid on a wireless charger.
    air: Option<f32>,
    bands: Vec<f32>,
    /// The loudest lately, so that quiet music moves as well.
    peak: f32,
    slow: f32,
    beat: f32,
    spin: f32,
    sparks: Vec<f32>,
    seed: u32,
    /// Shown now, and the bars' drawn heights.
    pub now: Vec<f32>,
    bar: (f32, f32, f32),
}

/// `part` of a row: every light on its way in between, too.
fn row(out: &mut [f32], lights: &[usize], part: f32) {
    let k = part.clamp(0.0, 1.0) * lights.len() as f32;
    for (i, l) in lights.iter().enumerate() {
        out[*l] = out[*l].max((k - i as f32).clamp(0.0, 1.0));
    }
}

fn bump(d: f32, wide: f32) -> f32 {
    let k = (1.0 - (d / wide).abs()).max(0.0);
    k * k * (3.0 - 2.0 * k)
}

impl Stage {
    pub fn new(lights: usize, look: Look) -> Stage {
        Stage {
            map: map(lights),
            look,
            torch: 0,
            ring: None,
            note: None,
            wait: false,
            progress: None,
            volume: (0.0, None),
            charge: (0.0, false, None),
            air: None,
            bands: Vec::new(),
            peak: 0.3,
            slow: 0.0,
            beat: 0.0,
            spin: 0.0,
            sparks: vec![0.0; lights],
            seed: 0x9e37_79b9,
            now: vec![0.0; lights],
            bar: (0.0, 0.0, 0.0),
        }
    }

    pub fn hear(&mut self, say: Say) {
        match say {
            Say::Torch(n) => self.torch = n.min(4),
            Say::Ring(on) => self.ring = on.then(|| self.ring.unwrap_or(0.0)),
            Say::Note => self.note = Some(0.0),
            Say::Wait(on) => self.wait = on,
            Say::Progress(p) => {
                if self.progress.is_none() {
                    self.bar.2 = p.unwrap_or(0.0);
                }
                self.progress = p;
            }
            Say::Volume(v) => {
                if self.volume.1.is_none() {
                    self.bar.0 = self.volume.0;
                }
                self.volume = (v, Some(0.0));
            }
            Say::Moved => self.charge.2 = Some(0.0).filter(|_| self.charge.1),
            Say::Charge(v, from) => {
                let on = from != Feed::Nothing;
                let began = on && !self.charge.1;
                if began && from == Feed::Air {
                    self.air = Some(0.0);
                }
                if began {
                    self.bar.1 = 0.0;
                }
                self.charge = (v, on, if began { Some(0.0) } else { self.charge.2.filter(|_| on) });
            }
            Say::Music(b) => {
                let loud = b.iter().sum::<f32>() / b.len().max(1) as f32;
                // A beat: much louder than a moment ago, at the bottom.
                let low = b.iter().take(3).sum::<f32>() / 3.0;
                if low > self.slow * 1.3 + 0.04 && low > self.peak * 0.45 {
                    self.beat = 1.0;
                }
                self.slow += (low - self.slow) * 0.15;
                // Follows the song, not the moment: a quiet ending stays
                // quiet instead of being blown up to flicker as the chorus did.
                self.peak = (self.peak * 0.9996).max(b.iter().copied().fold(loud, f32::max)).max(0.3);
                self.bands = b;
            }
            Say::Look(l) => self.look = l,
        }
    }

    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    /// Something that goes on by itself: `t` seconds in.
    fn play(&mut self, kind: &str, t: f32, dt: f32, out: &mut [f32]) {
        let n = out.len();
        match kind {
            // Feed the bottom to the top.
            "wave" => {
                let y = 1.25 - (t / 1.1).fract() * 1.5;
                (0..n).for_each(|i| out[i] = bump(self.map.at[i].1 - y, 0.28));
            }
            // A light going round.
            "spin" => {
                for i in 0..n {
                    let (x, y) = self.map.at[i];
                    let a = ((y - 0.5) * 2.0).atan2(x - 0.5) / std::f32::consts::TAU;
                    let d = (t * 0.8 - a).rem_euclid(1.0);
                    out[i] = (1.0 - d * 1.6).max(0.0);
                }
            }
            // Two beats and a rest.
            "heart" => {
                let k = (t / 1.15).fract();
                let v = bump(k - 0.12, 0.12).max(0.75 * bump(k - 0.36, 0.14));
                (0..n).for_each(|i| out[i] = v * (1.0 - 0.45 * (self.map.at[i].1 - 0.5).abs()));
            }
            "spark" => {
                for i in 0..n {
                    if self.chance() < dt * 3.2 {
                        self.sparks[i] = 1.0;
                    }
                    out[i] = self.sparks[i];
                }
            }
            "breath" => out.fill(0.5 - 0.5 * (t / 1.2 * std::f32::consts::TAU / 2.0 * 2.0).cos()),
            _ => {}
        }
    }

    /// Laid on a charger: a light runs round the middle, part by part and
    /// ever faster, until all of it is lit; the rest answers softly.
    fn laid(&self, t: f32, out: &mut [f32]) {
        let ring = &self.map.centre;
        let n = ring.len() as f32;
        let k = (t / 1.7).min(1.0);
        let turn = (k * 0.6 + k * k * 2.0) * n;
        let end = ((t - AIR_TAKES + 0.4) / 0.4).clamp(0.0, 1.0);
        for (i, l) in ring.iter().enumerate() {
            // The way behind the light, back to it.
            let back = (turn - i as f32).rem_euclid(n) / n;
            let lit = if turn < i as f32 { 0.0 } else { (1.0 - back * 1.25).max(k * k) };
            out[*l] = lit * (1.0 - end);
        }
        let swell = bump(t - 1.75, 0.5) * 0.55;
        for (i, v) in out.iter_mut().enumerate() {
            if !ring.contains(&i) {
                *v = swell;
            }
        }
    }

    fn music(&mut self, style: &str, dt: f32, out: &mut [f32]) {
        let n = self.bands.len();
        if n == 0 {
            return;
        }
        let peak = self.peak;
        let band = |b: &[f32], k: usize, of: usize| {
            let (a, z) = (k * n / of, ((k + 1) * n / of).max(k * n / of + 1).min(n));
            (b[a..z].iter().sum::<f32>() / (z - a).max(1) as f32 / peak).clamp(0.0, 1.0)
        };
        let loud = (self.bands.iter().sum::<f32>() / n as f32 / peak * 1.5).clamp(0.0, 1.0);
        match style {
            "bands" => {
                let of = self.map.zones.len();
                for (k, z) in self.map.zones.iter().enumerate() {
                    row(out, z, band(&self.bands, k, of).powf(0.8) * 1.15);
                }
            }
            "bar" => {
                row(out, &self.map.volume, loud);
                let beat = self.beat * 0.8;
                (0..out.len()).filter(|i| !self.map.volume.contains(i)).for_each(|i| out[i] = beat);
            }
            "pulse" => {
                let v = band(&self.bands, 0, 6).max(self.beat);
                out.fill(v);
            }
            // Loudness running from the bottom to the top.
            "wave" => {
                self.spin += dt * (0.25 + loud * 0.9);
                for (i, v) in out.iter_mut().enumerate() {
                    let y = self.map.at[i].1;
                    *v = (0.5 + 0.5 * ((y * 1.6 + self.spin) * std::f32::consts::TAU).sin()).powi(2) * loud.max(self.beat * 0.6);
                }
            }
            "spark" => {
                if self.beat > 0.85 {
                    for i in 0..out.len() {
                        if self.chance() < 0.35 {
                            self.sparks[i] = 1.0;
                        }
                    }
                }
                out.copy_from_slice(&self.sparks);
            }
            _ => {}
        }
    }

    /// One step; true while there is anything left to show.
    pub fn tick(&mut self, dt: f32) -> bool {
        let n = self.now.len();
        let mut want = vec![0.0; n];
        let fade = |v: &mut f32, rate: f32| *v = if *v < 0.01 { 0.0 } else { *v * (-dt * rate).exp() };
        fade(&mut self.beat, 7.0);
        self.sparks.iter_mut().for_each(|s| fade(s, 4.0));
        for (t, most) in [(&mut self.note, NOTE_TAKES), (&mut self.volume.1, VOLUME_STAYS), (&mut self.charge.2, CHARGE_STAYS)] {
            *t = t.map(|t| t + dt).filter(|t| *t < most);
        }
        self.air = self.air.map(|t| t + dt).filter(|t| *t < AIR_TAKES && self.charge.1);
        if self.air.is_some() {
            // The bar comes after it, from nothing.
            (self.charge.2, self.bar.1) = (Some(0.0), 0.0);
        }
        self.ring = self.ring.map(|t| t + dt);
        let near = |v: &mut f32, to: f32| *v += (to - *v) * (1.0 - (-dt * 9.0).exp());
        near(&mut self.bar.0, self.volume.0);
        near(&mut self.bar.1, self.charge.0);
        near(&mut self.bar.2, self.progress.unwrap_or(0.0));
        let look = self.look.clone();
        // How bright, and how quickly the light follows.
        let (mut most, mut rise, mut fall) = (look.bright, 30.0, 10.0);
        let mut lit = true;
        if self.torch > 0 {
            want.fill(1.0);
            most = self.torch as f32 / 4.0;
            // The eye's curve is put on later: a quarter shall be a quarter.
            most = most.powf(1.0 / 2.2);
            (rise, fall) = (12.0, 12.0);
        } else if !look.on {
            lit = false;
        } else if let (Some(t), true) = (self.ring, look.ring != "none") {
            // With the ringtone; a silent phone has its wave.
            if look.ring != "sound" {
                self.play(&look.ring, t, dt, &mut want);
            } else if self.bands.is_empty() {
                self.play("wave", t, dt, &mut want);
            } else {
                self.music("bands", dt, &mut want);
                (rise, fall) = (28.0, 7.0);
            }
        } else if let (Some(_), true) = (self.volume.1, look.volume) {
            let part = self.bar.0;
            row(&mut want, &self.map.volume.clone(), part);
            rise = 60.0;
        } else if let (Some(t), true) = (self.note, look.note != "none") {
            self.play(&look.note, t, dt, &mut want);
            // Out before the end, never cut off.
            let out = ((NOTE_TAKES - t) / 0.5).clamp(0.0, 1.0);
            want.iter_mut().for_each(|v| *v *= out);
        } else if let (Some(t), true) = (self.air, look.charge != "none") {
            self.laid(t, &mut want);
            (rise, fall) = (30.0, 14.0);
        } else if self.progress.is_some() {
            let part = self.bar.2.max(0.03);
            row(&mut want, &self.map.charge.clone(), part);
            most *= 0.6;
            rise = 14.0;
        } else if self.charge.1 && (self.charge.2.is_some() && matches!(look.charge.as_str(), "start" | "move") || look.charge == "always") {
            let part = self.bar.1;
            row(&mut want, &self.map.charge.clone(), part);
            if look.charge == "always" && self.charge.2.is_none() {
                most *= 0.45;
            }
            rise = 14.0;
        } else if !self.bands.is_empty() && look.music != "none" {
            self.music(&look.music, dt, &mut want);
            (rise, fall) = (28.0, 7.0);
        } else {
            lit = false;
        }
        if self.wait && look.on && self.torch == 0 {
            for i in self.map.zones.last().into_iter().flatten() {
                want[*i] = want[*i].max(0.4 / most.max(0.4));
            }
        }
        let mut moving = false;
        for (v, w) in self.now.iter_mut().zip(&want) {
            let to = w * most;
            *v += (to - *v) * (1.0 - (-dt * if to > *v { rise } else { fall }).exp());
            if (to - *v).abs() < 0.004 {
                *v = to;
            } else {
                moving = true;
            }
        }
        // A bar that stands still needs nobody to draw it.
        let bar = if self.progress.is_some() { self.bar.2 - self.progress.unwrap_or(0.0) } else { self.bar.1 - self.charge.0 };
        let stands = self.torch > 0 || (self.progress.is_some() || self.charge.1 && look.charge == "always") && self.ring.is_none() && self.volume.1.is_none() && self.note.is_none() && self.bands.is_empty() && bar.abs() < 0.002;
        moving || lit && !stands
    }
}

/// Lights them until the phone is off; sleeps while there is nothing to do.
pub fn run(mut lights: Lights, look: Look, says: Receiver<Say>) {
    std::thread::spawn(move || {
        let mut stage = Stage::new(lights.count(), look);
        let step = Duration::from_micros(16_667);
        let (mut at, mut busy, mut failed) = (Instant::now(), false, false);
        loop {
            let first = if busy {
                match says.recv_timeout(step.saturating_sub(at.elapsed())) {
                    Ok(s) => Some(s),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(s) = says.recv() else { return };
                at = Instant::now() - step;
                Some(s)
            };
            first.into_iter().for_each(|s| stage.hear(s));
            says.try_iter().for_each(|s| stage.hear(s));
            if at.elapsed() < step {
                continue;
            }
            let dt = at.elapsed().as_secs_f32().min(0.05);
            at = Instant::now();
            busy = stage.tick(dt);
            if let Err(e) = lights.show(&stage.now) {
                if !std::mem::replace(&mut failed, true) {
                    log(&format!("glyph: {e}"));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> Look {
        Look { on: true, bright: 1.0, ring: "wave".into(), note: "breath".into(), volume: true, charge: "start".into(), music: "bands".into() }
    }

    fn run(s: &mut Stage, secs: f32) -> bool {
        (0..(secs * 60.0) as u32).fold(true, |_, _| s.tick(1.0 / 60.0))
    }

    #[test]
    fn every_light_of_every_phone_has_a_place() {
        for k in &KINDS {
            let m = map(k.lights);
            assert_eq!(m.at.len(), k.lights);
            let mut all: Vec<usize> = m.zones.concat();
            all.sort();
            assert_eq!(all, (0..k.lights).collect::<Vec<_>>());
            assert!(m.charge.iter().chain(&m.volume).all(|i| *i < k.lights));
            assert!(m.at.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)));
        }
    }

    #[test]
    fn lines_from_the_interface() {
        assert_eq!(parse("volume 0.5"), Some(Say::Volume(0.5)));
        assert_eq!(parse("charge 2 1"), Some(Say::Charge(1.0, Feed::Wire)));
        assert_eq!(parse("charge .5 2"), Some(Say::Charge(0.5, Feed::Air)));
        assert_eq!(parse("music 0 .5 nan 1"), Some(Say::Music(vec![0.0, 0.5, 1.0])));
        assert_eq!(parse("volume x"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_bar_stops_between_two_lights_and_goes_out() {
        let mut s = Stage::new(15, look());
        s.hear(Say::Volume(0.5));
        run(&mut s, 1.0);
        // 4.5 of nine.
        assert!(s.now[9] > 0.99 && (s.now[10] - 0.5).abs() < 0.03 && s.now[11] < 0.01, "{:?}", s.now);
        assert!(s.now[0] < 0.01);
        assert!(!run(&mut s, 3.0));
        assert!(s.now.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn the_torch_stands_still_and_wins() {
        let mut s = Stage::new(33, look());
        s.hear(Say::Torch(2));
        s.hear(Say::Ring(true));
        assert!(!run(&mut s, 2.0));
        assert!(s.now.iter().all(|v| (v.powf(2.2) - 0.5).abs() < 0.02));
        s.hear(Say::Torch(0));
        assert!(run(&mut s, 0.5));
        s.hear(Say::Ring(false));
        assert!(!run(&mut s, 2.0));
    }

    #[test]
    fn a_quiet_ending_is_dim_and_nothing_jumps() {
        for style in ["bands", "bar", "pulse", "wave", "spark"] {
            let mut s = Stage::new(33, Look { music: style.into(), ..look() });
            let mut jump = 0.0f32;
            let mut mean = [0.0f32; 2];
            // Ten seconds of a chorus, then twenty of its fading echo.
            for i in 0..1800 {
                let k = if i < 600 { 0.9 } else { 0.12 };
                let kick = if i % 30 < 5 { 1.0 } else { 0.45 };
                s.hear(Say::Music((0..16).map(|b| k * kick * (1.0 - b as f32 * 0.03)).collect()));
                let was = s.now.clone();
                s.tick(1.0 / 60.0);
                jump = s.now.iter().zip(&was).map(|(a, b)| (a - b).abs()).fold(jump, f32::max);
                mean[(i >= 700) as usize] += s.now.iter().map(|v| v.powf(2.2)).sum::<f32>() / 33.0 / if i < 600 { 600.0 } else { 1100.0 };
            }
            assert!(mean[1] < mean[0] * 0.2, "{style} {mean:?}");
            assert!(jump < 0.45, "{style} {jump}");
        }
    }

    #[test]
    fn a_wireless_charger_runs_round_the_parts_of_the_middle() {
        let mut s = Stage::new(15, look());
        s.hear(Say::Charge(0.6, Feed::Air));
        let (mut one, mut all) = (0, false);
        for _ in 0..150 {
            s.tick(1.0 / 60.0);
            let lit: Vec<usize> = (2..6).filter(|i| s.now[*i] > 0.7).collect();
            one += (lit.len() == 1) as u32;
            all |= lit.len() == 4;
        }
        assert!(one > 5 && all, "{one} {all}");
        // Then how full it is, and dark.
        run(&mut s, 2.0);
        assert!(s.now[2] < 0.01 && s.now[6] > 0.99 && s.now[11] < 0.5);
        run(&mut s, 4.0);
        assert!(!run(&mut s, 1.0));
        assert!(s.now.iter().all(|v| *v == 0.0));
        // Moved: once more, and only the bar.
        s.hear(Say::Moved);
        run(&mut s, 1.0);
        assert!(s.now[6] > 0.99 && s.now[2] == 0.0);
    }

    #[test]
    fn always_means_steadily() {
        let mut s = Stage::new(15, Look { charge: "always".into(), ..look() });
        s.hear(Say::Charge(0.5, Feed::Wire));
        run(&mut s, 8.0);
        let was = s.now.clone();
        assert!(!run(&mut s, 5.0));
        assert_eq!(s.now, was);
        assert!(was[6] > 0.4);
    }

    #[test]
    fn what_waits_glows_and_needs_nobody() {
        let mut s = Stage::new(15, look());
        s.hear(Say::Wait(true));
        s.hear(Say::Progress(Some(1.0 / 3.0)));
        assert!(!run(&mut s, 2.0));
        assert!(s.now[1] > 0.39 && s.now[0] == 0.0 && s.now[8] > 0.59 && s.now[9] < 0.02, "{:?}", s.now);
        s.hear(Say::Progress(None));
        s.hear(Say::Wait(false));
        assert!(!run(&mut s, 2.0));
        assert!(s.now.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn everything_ends_dark_and_never_too_bright() {
        for n in [15, 33, 26, 36, 1] {
            for style in ["wave", "spin", "heart", "spark", "breath"] {
                let mut s = Stage::new(n, Look { ring: style.into(), ..look() });
                s.hear(Say::Ring(true));
                let mut seen = 0.0f32;
                for _ in 0..240 {
                    s.tick(1.0 / 60.0);
                    seen = s.now.iter().copied().fold(seen, f32::max);
                    assert!(s.now.iter().all(|v| (0.0..=1.0).contains(v)));
                }
                assert!(seen > 0.5, "{n} {style} {seen}");
                s.hear(Say::Ring(false));
                assert!(!run(&mut s, 2.0));
            }
            for style in ["bands", "bar", "pulse", "wave", "spark"] {
                let mut s = Stage::new(n, Look { music: style.into(), ..look() });
                let mut seen = 0.0f32;
                for i in 0..240 {
                    s.hear(Say::Music((0..16).map(|b| if i % 30 < 4 { 0.6 } else { 0.05 + b as f32 * 0.002 }).collect()));
                    s.tick(1.0 / 60.0);
                    seen = s.now.iter().copied().fold(seen, f32::max);
                }
                assert!(seen > 0.3 && seen <= 1.0, "{n} {style} {seen}");
                s.hear(Say::Music(vec![]));
                assert!(!run(&mut s, 2.0));
            }
        }
    }

    #[test]
    fn frames_are_written_whole_and_only_when_changed() {
        let dir = std::env::temp_dir().join(format!("leafy-glyph-{}", std::process::id()));
        let d = dir.join("aw210xx_led");
        std::fs::create_dir_all(&d).unwrap();
        assert!(Lights::find(&dir).is_none());
        for f in ["frame_leds_effect", "all_white_leds_br"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let mut l = Lights::find(&dir).unwrap();
        assert_eq!(l.count(), 15);
        l.show(&[1.0; 15]).unwrap();
        let got = std::fs::read_to_string(d.join("frame_leds_effect")).unwrap();
        assert_eq!(got.split_whitespace().filter(|v| *v == "4095").count(), 15);
        std::fs::write(d.join("frame_leds_effect"), "").unwrap();
        l.show(&[1.0; 15]).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("frame_leds_effect")).unwrap(), "");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
