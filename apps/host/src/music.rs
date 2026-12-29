//! Music: the songs on the phone, a player in the cover's colours, and the
//! desktop version's lyrics, word by word.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT, BTN_RIGHT};
use crate::g;
use crate::kit::{self, Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, Later, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::config::IconWeight;
use leafy_core::json::{self, J};
use leafy_core::layout::Rect;
use leafy_core::theme::Theme;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use leafy_shell::lyrics::{Lyrics, LyricsView};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Default, Debug)]
struct Song {
    id: i64,
    title: String,
    artist: String,
    album: String,
    ms: i64,
    track: i64,
    year: i64,
    path: String,
    added: i64,
    album_id: i64,
    /// Of those from the network (numbers below zero): the licence or how it
    /// sounds, its picture, and whether there is one without loss.
    note: String,
    art: String,
    whole: bool,
}

impl Song {
    fn read(l: &str) -> Option<Song> {
        let f: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| f[i].parse::<i64>().unwrap_or(0);
        let t = |i: usize| f.get(i).copied().unwrap_or("").to_string();
        (f.len() > 9).then(|| Song { id: n(0), title: t(1), artist: t(2), album: t(3), ms: n(4), track: n(5), year: n(6), path: t(7), added: n(8), album_id: n(9), note: t(10), art: t(11), whole: !t(13).is_empty() })
    }
    /// Radio: it has no end.
    fn live(&self) -> bool {
        self.id < 0 && self.ms == 0
    }
}

/// An album somewhere in the network.
#[derive(Clone, Debug)]
struct Far {
    key: String,
    name: String,
    who: String,
    note: String,
    art: String,
    id: i64,
}

/// What the network answered, or why it did not.
fn net(verb: &str, arg: &str) -> Result<String, String> {
    let t = sys::part(verb, arg);
    match t.split_once('\n') {
        Some(("ok", v)) => Ok(v.into()),
        Some((_, v)) => Err(v.trim().into()),
        None => Err(t),
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct State {
    id: i64,
    playing: bool,
    pos: i64,
    len: i64,
    mixed: bool,
    repeat: i64,
    at: usize,
}

/// Small covers, read one after another on a thread of their own.
struct Covers {
    have: HashMap<i64, Option<Arc<Image>>>,
    asked: HashSet<i64>,
    ask: Sender<(i64, String)>,
    got: Receiver<(i64, Option<Image>)>,
}

impl Covers {
    fn new() -> Covers {
        let (ask, todo) = channel::<(i64, String)>();
        let (tell, got) = channel();
        let own = sys::mine();
        std::thread::spawn(move || {
            sys::own(own);
            while let Ok(first) = todo.recv() {
                // The newest first: what is on the screen now.
                let mut all = vec![first];
                all.extend(todo.try_iter());
                while let Some((album, song)) = all.pop() {
                    if tell.send((album, sys::part_image("art", &song))).is_err() {
                        return;
                    }
                    all.extend(todo.try_iter());
                }
            }
        });
        Covers { have: HashMap::new(), asked: HashSet::new(), ask, got }
    }
    fn get(&mut self, s: &Song) -> Option<Arc<Image>> {
        self.of(s.album_id, || if s.id < 0 { s.art.clone() } else { s.id.to_string() })
    }
    fn of(&mut self, album: i64, from: impl Fn() -> String) -> Option<Arc<Image>> {
        if self.asked.insert(album) {
            let _ = self.ask.send((album, from()));
        }
        self.have.get(&album).cloned().flatten()
    }
    fn poll(&mut self) -> bool {
        let mut any = false;
        while let Ok((id, img)) = self.got.try_recv() {
            self.have.insert(id, img.map(Arc::new));
            any = true;
        }
        any
    }
    fn busy(&self) -> bool {
        self.have.len() < self.asked.len()
    }
}

#[derive(Clone, PartialEq, Debug)]
enum List {
    Album(i64, String),
    Artist(String),
    Loved,
    Own(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Full {
    Cover,
    Lyrics,
    Queue,
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Allow,
    Tab(usize),
    Sort,
    Field,
    Song(usize),
    Menu(usize),
    Open(List),
    Back,
    PlayAll(bool),
    // The player.
    Up,
    Down,
    Toggle,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Love,
    Page(Full),
    Seek(Rect),
    Words,
    Jump(usize),
    More,
    Named,
    // The network.
    Source(usize),
    Far(usize),
    Fetch,
    Join,
    Leave,
    Beat,
    Untap,
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Sort(u8),
    After(i64),
    Add(i64),
    Put(i64),
    PutIn(i64, String),
    NewList(i64),
    Take(i64, String),
    Share(i64),
    Delete(i64),
    Forget(String),
    Album(i64),
    Sleep,
    SleepFor(u32),
    Net,
    Glass,
    Scan,
    Online,
    Load(i64),
    Edit(i64),
    /// Title, artist, album.
    Field(i64, u8),
    NewCover(i64),
    FindCover(i64),
    /// The address of a found one.
    WebCover(i64, String),
    /// The picture's file; for the whole album?
    CoverTo(i64, String, bool),
    Paste(i64),
    Keep(i64, Timing),
}

/// What to do with the words before they go into the file.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Timing {
    Leave,
    Guess,
    Tap,
}

/// The words timed by hand: a tap for each as it is sung, or for each line.
struct Tapping {
    id: i64,
    by_line: bool,
    lines: Vec<Vec<String>>,
    at: Vec<f64>,
}

impl Tapping {
    fn new(id: i64, words: &str, by_line: bool) -> Option<Tapping> {
        let lines: Vec<Vec<String>> = Lyrics::parse(words).lines.iter().filter(|l| !l.text.trim().is_empty()).map(|l| if by_line { vec![l.text.trim().to_string()] } else { l.text.split_whitespace().map(str::to_string).collect() }).collect();
        (!lines.is_empty()).then_some(Tapping { id, by_line, lines, at: Vec::new() })
    }
    /// The line and the word that wait for a tap.
    fn next(&self) -> Option<(usize, usize)> {
        let mut n = self.at.len();
        for (i, l) in self.lines.iter().enumerate() {
            if n < l.len() {
                return Some((i, n));
            }
            n -= l.len();
        }
        None
    }
    fn lrc(&self) -> String {
        if self.by_line {
            // Inside a line the words are as long as they take to say.
            let text: String = self.lines.iter().zip(&self.at).map(|(l, t)| format!("[{}]{}\n", stamp(*t), l[0])).collect();
            return guessed(&text).unwrap_or(text);
        }
        let mut at = self.at.iter();
        self.lines.iter().map(|l| enhanced(l.iter().filter_map(|w| Some((w.as_str(), *at.next()?))), None)).collect()
    }
}

fn stamp(s: f64) -> String {
    let ms = (s.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// One line of LRC with a time at every word.
fn enhanced<'a>(words: impl Iterator<Item = (&'a str, f64)>, end: Option<f64>) -> String {
    let mut out = String::new();
    for (w, t) in words {
        if out.is_empty() {
            out = format!("[{}]", stamp(t));
        }
        out += &format!("<{}>{} ", stamp(t), w.trim());
    }
    let mut out = out.trim_end().to_string();
    if let Some(e) = end {
        out += &format!("<{}>", stamp(e));
    }
    out + "\n"
}

/// Times at the lines become times at the words, by how long each takes to say.
fn guessed(words: &str) -> Option<String> {
    let all = Lyrics::parse(words);
    if !all.synced || all.word_synced {
        return None;
    }
    Some(all.lines.iter().map(|l| if l.is_gap() { format!("[{}]\n", stamp(l.start)) } else { enhanced(leafy_shell::lyrics::guess_words(l).into_iter().map(|w| (w.0, w.1)), Some(l.end)) }).collect())
}

/// Writes one thing into a copy of the song: title, artist, album, words, cover.
#[cfg(feature = "music")]
fn write_tag(path: &str, what: u8, value: &str) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    let no = |e: lofty::error::LoftyError| e.to_string();
    let mut file = lofty::probe::Probe::open(path).map_err(no)?.guess_file_type().map_err(|e| e.to_string())?.read().map_err(no)?;
    if file.primary_tag().is_none() {
        file.insert_tag(lofty::tag::Tag::new(file.primary_tag_type()));
    }
    let tag = file.primary_tag_mut().ok_or("no place for tags")?;
    match what {
        0 => tag.set_title(value.into()),
        1 => tag.set_artist(value.into()),
        2 => tag.set_album(value.into()),
        3 => {
            tag.insert_text(ItemKey::Lyrics, value.into());
        }
        5 => match value.trim().parse() {
            Ok(y) => tag.set_year(y),
            Err(_) => tag.remove_year(),
        },
        _ => {
            let data = std::fs::read(value).map_err(|e| e.to_string())?;
            tag.remove_picture_type(PictureType::CoverFront);
            tag.remove_picture_type(PictureType::Other);
            tag.push_picture(Picture::new_unchecked(PictureType::CoverFront, Some(MimeType::Jpeg), None, data));
        }
    }
    tag.save_to_path(path, WriteOptions::default()).map_err(no)
}
#[cfg(not(feature = "music"))]
fn write_tag(_: &str, _: u8, _: &str) -> Result<(), String> {
    Err(String::new())
}

/// The words in the tags of what `lyrics_of` cannot read (MP3, Ogg and others).
#[cfg(feature = "music")]
fn tagged(path: &str) -> String {
    use lofty::file::TaggedFileExt;
    use lofty::prelude::*;
    let Ok(file) = lofty::read_from_path(path) else { return String::new() };
    file.tags().iter().find_map(|t| t.get_string(&ItemKey::Lyrics)).unwrap_or_default().into()
}
#[cfg(not(feature = "music"))]
fn tagged(_: &str) -> String {
    String::new()
}

pub struct Music {
    editing: Option<(i64, u8)>,
    tapping: Option<Tapping>,
    worded: Later<(i64, Timing, String)>,
    found_covers: Later<(i64, String)>,
    web_cover: Later<(i64, String)>,
    saving: Later<Result<(), String>>,
    ready: bool,
    songs: Vec<Song>,
    at: HashMap<i64, usize>,
    /// (album, a song of it), and the artists with how many songs.
    albums: Vec<(i64, usize)>,
    artists: Vec<(String, usize, usize)>,
    loved: HashSet<i64>,
    lists: Vec<(String, Vec<i64>)>,
    sort: u8,
    tab: usize,
    open: Option<List>,
    /// What the list on the page has, by index into `songs`.
    shown: Vec<usize>,
    search: Line,
    naming: Option<(i64, Line)>,
    /// The page for music from the network: whether it is there, where it
    /// looks (the archive, radio, one's own server), and what it found.
    online: bool,
    /// The player on the window's glass in the system's colours, not the cover's.
    glass: bool,
    source: usize,
    seek: Line,
    typed: Option<Instant>,
    far: Vec<Far>,
    heads: Vec<i64>,
    find: Later<(usize, Result<String, String>)>,
    fetch: Later<(i64, Result<String, String>)>,
    trouble: String,
    /// How far each download is; `!` and why it failed.
    loads: HashMap<i64, String>,
    server: String,
    join: [Line; 3],
    joining: Later<Result<String, String>>,
    covers: Covers,
    big: Option<(i64, Arc<Image>, Arc<Image>, Theme)>,
    /// The song before: its soft picture and colour, and when it went.
    before: Option<(Arc<Image>, Color, Instant)>,
    big_wanted: i64,
    big_later: Later<(i64, Option<(Image, Image, Theme)>)>,
    state: Option<State>,
    sound: String,
    heard: Instant,
    queue: Vec<i64>,
    full: bool,
    page: Full,
    /// 0 a bar, 1 the whole screen.
    raise: f32,
    words: LyricsView,
    words_of: i64,
    words_later: Later<(i64, String)>,
    net: bool,
    seeking: Option<f32>,
    pulled: Option<f32>,
    pull: f32,
    amp: f32,
    since: Instant,
    last: Instant,
    scroll: Scroll,
    queue_scroll: Scroll,
    slide: Slide,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    ask: Option<Ask<Act>>,
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default()).join(name)
}

fn count(n: usize) -> String {
    if leafy_core::i18n::is_polish() { pocket::plural(n, "utwór", "utwory", "utworów") } else { pocket::plural(n, "song", "songs", "songs") }
}

/// Words with their times out of TTML, as enhanced LRC.
fn from_ttml(t: &str) -> String {
    let secs = |v: &str| -> f64 { v.trim_end_matches('s').split(':').fold(0.0, |a, p| a * 60.0 + p.parse::<f64>().unwrap_or(0.0)) };
    let stamp = |s: f64| format!("{:02}:{:06.3}", (s / 60.0) as u32, s % 60.0);
    let attr = |tag: &str, name: &str| -> Option<String> {
        let i = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(tag[i..].split('"').next()?.to_string())
    };
    let plain = |s: &str| s.replace("&lt;", "‹").replace("&gt;", "›").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&");
    let mut out = String::new();
    let Some(body) = t.find("<body") else { return out };
    let mut rest = &t[body..];
    let (mut inside, mut line, mut end, mut skip) = (false, String::new(), 0.0, 0usize);
    while let Some(i) = rest.find('<') {
        if inside && skip == 0 {
            line += &plain(&rest[..i]);
        }
        let Some(j) = rest[i..].find('>') else { break };
        let tag = &rest[i + 1..i + j];
        rest = &rest[i + j + 1..];
        let role = attr(tag, "ttm:role").unwrap_or_default();
        if skip > 0 {
            // Inside a translation: nothing of it is sung.
            if tag.starts_with("span") && !tag.ends_with('/') {
                skip += 1;
            } else if tag == "/span" {
                skip -= 1;
            }
        } else if tag.starts_with("p ") {
            inside = true;
            line = format!("[{}]", stamp(secs(&attr(tag, "begin").unwrap_or_default())));
        } else if tag == "/p" {
            if end > 0.0 && line.contains('<') {
                line += &format!("<{}>", stamp(end));
            }
            out += line.replace('\n', " ").trim_end();
            out.push('\n');
            (inside, end) = (false, 0.0);
        } else if tag.starts_with("span") {
            if role == "x-translation" || role == "x-roman" {
                skip = 1;
            } else if role != "x-bg" {
                if let Some(b) = attr(tag, "begin") {
                    line += &format!("<{}>", stamp(secs(&b)));
                }
                if let Some(e) = attr(tag, "end") {
                    end = secs(&e);
                }
            }
        }
    }
    out
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn get(url: &str) -> Option<J> {
    json::parse(sys::part("get", url).strip_prefix("200\n")?)
}

/// The words for the always-on display, asked for without any window. `song`:
/// title, artist, album, milliseconds, and the number and path of our own file
/// if it is one. Lines `L FROM TO TEXT`,
/// `V 0|1` for each voice in it (1: behind) and its `W FROM TO TEXT`.
pub fn words_for(song: &str, get: &dyn Fn(&str) -> Option<J>) -> String {
    use std::hash::{Hash, Hasher};
    let p: Vec<&str> = song.split('\n').collect();
    let &[title, artist, album, ms, id, path] = &p[..] else { return String::new() };
    let mut h = std::hash::DefaultHasher::new();
    (title, artist).hash(&mut h);
    let s = Song {
        id: id.parse().unwrap_or(-((h.finish() >> 2) as i64)),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        ms: ms.parse().unwrap_or(0),
        track: 0,
        year: 0,
        path: path.into(),
        ..Song::default()
    };
    let net = !std::fs::read_to_string(file("music")).unwrap_or_default().lines().any(|l| l == "net 0");
    let all = Lyrics::parse(&find_words(&s, net, get));
    if !all.synced {
        return String::new();
    }
    let ms = |t: f64| (t * 1000.0) as i64;
    let mut out = String::new();
    for l in &all.lines {
        out += &format!("L\t{}\t{}\t{}\n", ms(l.start), ms(l.end), l.text);
        for (behind, words) in if l.is_gap() { Vec::new() } else { leafy_shell::lyrics::sung(l) } {
            out += &format!("V\t{}\t0\t\n", behind as u8);
            for (w, from, to) in words {
                out += &format!("W\t{}\t{}\t{w}\n", ms(from), ms(to));
            }
        }
    }
    out
}

/// The words with a time at every line, from the network.
fn lined(s: &Song) -> Option<String> {
    let first = s.artist.split([';', '/']).next().unwrap_or(&s.artist).trim();
    let at = format!("https://lrclib.net/api/get?track_name={}&artist_name={}", enc(&s.title), enc(first));
    let j = get(&format!("{at}&album_name={}&duration={}", enc(&s.album), s.ms / 1000)).or_else(|| get(&at))?;
    j.get("syncedLyrics").and_then(J::str).filter(|t| !t.is_empty()).map(str::to_string)
}

fn kept(id: i64) -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap_or_default()).join(format!("words_{id}"))
}

/// The song's own words, those kept from before, or from the network.
fn find_words(s: &Song, net: bool, get: &dyn Fn(&str) -> Option<J>) -> String {
    let mut own = leafy_shell::music::lyrics_of(std::path::Path::new(&s.path));
    if own.is_empty() && s.id > 0 {
        own = tagged(&s.path);
    }
    if Lyrics::parse(&own).word_synced {
        return own;
    }
    let kept = kept(s.id);
    if let Ok(t) = std::fs::read_to_string(&kept) {
        return t;
    }
    if !net || s.title.is_empty() || s.artist.is_empty() {
        return own;
    }
    let first = s.artist.split([';', '/']).next().unwrap_or(&s.artist).trim();
    let len = s.ms / 1000;
    let timed = get(&format!("https://lyrics-api.boidu.dev/getLyrics?s={}&a={}&al={}&d={len}", enc(&s.title), enc(first), enc(&s.album)))
        .and_then(|j| j.get("ttml").and_then(J::str).map(from_ttml))
        .filter(|t| !Lyrics::parse(t).is_empty());
    let text = timed.or_else(|| {
        if !own.trim().is_empty() {
            return Some(own.clone());
        }
        let j = get(&format!("https://lrclib.net/api/get?track_name={}&artist_name={}&album_name={}&duration={len}", enc(&s.title), enc(first), enc(&s.album)))
            .or_else(|| get(&format!("https://lrclib.net/api/get?track_name={}&artist_name={}", enc(&s.title), enc(first))))?;
        let text = |k: &str| j.get(k).and_then(J::str).filter(|t| !t.is_empty()).map(str::to_string);
        text("syncedLyrics").or_else(|| text("plainLyrics"))
    });
    match text {
        Some(t) => {
            let _ = std::fs::write(kept, &t);
            t
        }
        None => own,
    }
}

/// The cover, a tiny soft one to fill the screen with, and colours from it.
fn dress(id: i64) -> Option<(Image, Image, Theme)> {
    let big = sys::part_image("big", &id.to_string())?;
    let (w, h) = (big.width as usize, big.height as usize);
    const N: usize = 14;
    let mut small = vec![[0f32; 3]; N * N];
    for (i, cell) in small.iter_mut().enumerate() {
        let (cx, cy) = (i % N, i / N);
        let (x0, x1, y0, y1) = (cx * w / N, (cx + 1) * w / N, cy * h / N, (cy + 1) * h / N);
        let mut n = 0f32;
        for y in (y0..y1).step_by(3) {
            for x in (x0..x1).step_by(3) {
                let p = (y * w + x) * 4;
                for k in 0..3 {
                    cell[k] += big.rgba[p + k] as f32;
                }
                n += 1.0;
            }
        }
        cell.iter_mut().for_each(|v| *v /= n.max(1.0));
    }
    // Softer still, then smooth all the way up to 96.
    for _ in 0..2 {
        let old = small.clone();
        for y in 0..N {
            for x in 0..N {
                let mut sum = [0f32; 3];
                let mut n = 0.0;
                for (dx, dy) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (a, b) = (x as i32 + dx, y as i32 + dy);
                    if (0..N as i32).contains(&a) && (0..N as i32).contains(&b) {
                        let c = old[b as usize * N + a as usize];
                        (0..3).for_each(|k| sum[k] += c[k]);
                        n += 1.0;
                    }
                }
                small[y * N + x] = sum.map(|v| v / n);
            }
        }
    }
    const M: usize = 96;
    let mut rgba = Vec::with_capacity(M * M * 4);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    for y in 0..M {
        for x in 0..M {
            let (fx, fy) = (x as f32 / (M - 1) as f32 * (N - 1) as f32, y as f32 / (M - 1) as f32 * (N - 1) as f32);
            let (x0, y0) = ((fx as usize).min(N - 2), (fy as usize).min(N - 2));
            let (tx, ty) = (ease(fx - x0 as f32), ease(fy - y0 as f32));
            for k in 0..3 {
                let at = |a: usize, b: usize| small[b * N + a][k];
                let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
                let low = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
                rgba.push((top + (low - top) * ty) as u8);
            }
            rgba.push(255);
        }
    }
    let pixels: Vec<[u8; 3]> = big.rgba.chunks_exact(4).step_by(37).map(|p| [p[0], p[1], p[2]]).collect();
    let seed = leafy_core::hct::accents(&pixels).first().copied().unwrap_or(Color::rgb(0x8a, 0x90, 0xa8));
    let theme = Theme::from_seed(seed, leafy_core::color::Mode::Dark, leafy_core::color::Variant::TonalSpot);
    Some((big, Image { width: M as u32, height: M as u32, rgba }, theme))
}

impl Music {
    pub fn new(at: Option<PathBuf>) -> Music {
        let mut m = Music {
            ready: !sys::part("may", "").is_empty(),
            songs: Vec::new(),
            at: HashMap::new(),
            albums: Vec::new(),
            artists: Vec::new(),
            loved: HashSet::new(),
            lists: Vec::new(),
            sort: 0,
            tab: 0,
            open: None,
            shown: Vec::new(),
            search: Line::new("", l("Search your music", "Szukaj w muzyce"), g::SEARCH),
            naming: None,
            editing: None,
            tapping: None,
            worded: Later::default(),
            found_covers: Later::default(),
            web_cover: Later::default(),
            saving: Later::default(),
            online: false,
            glass: false,
            source: 0,
            seek: Line::new("", l("Artist, album, kind of music", "Wykonawca, album, gatunek"), g::SEARCH),
            typed: None,
            far: Vec::new(),
            heads: Vec::new(),
            find: Later::default(),
            fetch: Later::default(),
            trouble: String::new(),
            loads: HashMap::new(),
            server: sys::part("netserver", "").trim().to_string(),
            join: [Line::new("", l("Address of the server", "Adres serwera"), g::LAN), Line::new("", l("User", "Użytkownik"), g::PERSON), Line::new("", l("Password", "Hasło"), g::PASSWORD)],
            joining: Later::default(),
            covers: Covers::new(),
            big: None,
            before: None,
            big_wanted: 0,
            big_later: Later::default(),
            state: None,
            sound: String::new(),
            heard: Instant::now(),
            queue: Vec::new(),
            full: at.is_some(),
            page: Full::Cover,
            raise: at.is_some() as u8 as f32,
            words: LyricsView::new(),
            words_of: 0,
            words_later: Later::default(),
            net: true,
            seeking: None,
            pulled: None,
            pull: 0.0,
            amp: 0.0,
            since: Instant::now(),
            last: Instant::now(),
            scroll: Scroll::default(),
            queue_scroll: Scroll::default(),
            slide: Slide::default(),
            hits: Hits::new(),
            pressed: None,
            ask: None,
        };
        m.join[2].secret = true;
        for line in std::fs::read_to_string(file("music")).unwrap_or_default().lines() {
            let Some((k, v)) = line.split_once(' ') else { continue };
            let ids = || v.split(' ').filter_map(|n| n.parse().ok());
            match k {
                "sort" => m.sort = v.parse().unwrap_or(0),
                "net" => m.net = v == "1",
                "online" => m.online = v == "1",
                "glass" => m.glass = v == "1",
                "loved" => m.loved = ids().collect(),
                "list" => {
                    let (name, ids) = v.split_once('\t').unwrap_or((v, ""));
                    m.lists.push((name.into(), ids.split(' ').filter_map(|n| n.parse().ok()).collect()));
                }
                _ => {}
            }
        }
        m.loves();
        m.load();
        m.sync();
        m
    }

    /// The panel's heart changes them too, also while this is closed.
    fn loves(&mut self) {
        match sys::part("loved", "") {
            t if t == "-" => self.tell_loved(),
            t => self.loved = t.split(' ').filter_map(|n| n.parse().ok()).collect(),
        }
    }

    fn tell_loved(&self) {
        let t = self.loved.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        sys::part("loved", if t.is_empty() { "0" } else { &t });
    }

    fn save(&self) {
        let ids = |v: &mut dyn Iterator<Item = &i64>| v.map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let mut t = format!("sort {}\nnet {}\nonline {}\nglass {}\nloved {}\n", self.sort, self.net as u8, self.online as u8, self.glass as u8, ids(&mut self.loved.iter()));
        for (name, v) in &self.lists {
            t += &format!("list {}\t{}\n", name.replace(['\t', '\n'], " "), ids(&mut v.iter()));
        }
        let _ = std::fs::write(file("music"), t);
    }

    fn load(&mut self) {
        if !self.ready {
            return;
        }
        let seen: Vec<Song> = std::mem::take(&mut self.songs).into_iter().filter(|s| s.id < 0).collect();
        self.songs = sys::part("songs", "").lines().filter_map(Song::read).collect();
        let have: HashSet<i64> = self.songs.iter().map(|s| s.id).collect();
        self.songs.extend(seen.into_iter().filter(|s| !have.contains(&s.id)));
        match self.sort {
            1 => self.songs.sort_by_key(|s| -s.added),
            2 => self.songs.sort_by_cached_key(|s| (pocket::plain(&s.artist), pocket::plain(&s.album), s.track)),
            _ => self.songs.sort_by_cached_key(|s| pocket::plain(&s.title)),
        }
        self.at = self.songs.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let mut albums: HashMap<i64, usize> = HashMap::new();
        let mut artists: HashMap<&str, (usize, usize)> = HashMap::new();
        for (i, s) in self.songs.iter().enumerate().filter(|x| x.1.id > 0) {
            albums.entry(s.album_id).or_insert(i);
            artists.entry(&s.artist).or_insert((i, 0)).1 += 1;
        }
        self.artists = artists.into_iter().filter(|a| !a.0.is_empty()).map(|(k, (i, n))| (k.to_string(), i, n)).collect();
        self.artists.sort_by_cached_key(|a| pocket::plain(&a.0));
        self.albums = albums.into_iter().collect();
        let songs = &self.songs;
        self.albums.sort_by_cached_key(|a| pocket::plain(&songs[a.1].album));
        self.filter();
    }

    fn filter(&mut self) {
        let of = |ids: &[i64], at: &HashMap<i64, usize>| ids.iter().filter_map(|id| at.get(id).copied()).collect::<Vec<_>>();
        self.shown = match &self.open {
            Some(List::Album(id, _)) => {
                let mut v: Vec<usize> = (0..self.songs.len()).filter(|i| self.songs[*i].album_id == *id).collect();
                v.sort_by_key(|i| self.songs[*i].track);
                v
            }
            Some(List::Artist(name)) => {
                let mut v: Vec<usize> = (0..self.songs.len()).filter(|i| self.songs[*i].id > 0 && self.songs[*i].artist == *name).collect();
                v.sort_by_key(|i| (-self.songs[*i].year, self.songs[*i].album_id, self.songs[*i].track));
                v
            }
            Some(List::Loved) => (0..self.songs.len()).filter(|i| self.loved.contains(&self.songs[*i].id)).collect(),
            Some(List::Own(name)) => self.lists.iter().find(|x| x.0 == *name).map(|x| of(&x.1, &self.at)).unwrap_or_default(),
            None if self.tab == 4 => of(&self.heads, &self.at),
            None => {
                let q = pocket::plain(self.search.text());
                let q: Vec<&str> = q.split_whitespace().collect();
                (0..self.songs.len())
                    .filter(|i| {
                        let s = &self.songs[*i];
                        s.id > 0 && (q.is_empty() || {
                            let all = pocket::plain(&format!("{} {} {}", s.title, s.artist, s.album));
                            q.iter().all(|w| all.contains(w))
                        })
                    })
                    .collect()
            }
        };
    }

    fn sync(&mut self) {
        let t = sys::part("state", "");
        let f: Vec<&str> = t.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        self.heard = Instant::now();
        let was = self.state;
        self.state = (f.len() > 7).then(|| State { id: n(0), playing: n(1) == 1, pos: n(2), len: n(3), mixed: n(4) == 1, repeat: n(5), at: n(6) as usize });
        self.sound = f.get(8).copied().unwrap_or("").to_string();
        if let Some(s) = self.state {
            if was.map(|w| (w.id, w.at, w.mixed)) != Some((s.id, s.at, s.mixed)) || self.queue.is_empty() {
                self.queue = sys::part("queue", "").split(' ').filter_map(|n| n.parse().ok()).collect();
            }
        }
    }

    fn now(&self) -> Option<&Song> {
        self.state.and_then(|s| self.at.get(&s.id)).map(|i| &self.songs[*i])
    }

    /// Seconds into the song, moved on by our own clock between answers.
    fn clock(&self) -> f64 {
        let Some(s) = self.state else { return 0.0 };
        let on = if s.playing { self.heard.elapsed().as_secs_f64() } else { 0.0 };
        s.pos as f64 / 1000.0 + on
    }

    /// The cover and words of what plays now.
    fn dress_up(&mut self) {
        let Some(song) = self.now().cloned() else { return };
        if self.big_wanted != song.id && !self.big_later.busy() {
            self.big_wanted = song.id;
            self.big_later.start(move || (song.id, dress(song.id)));
            return self.dress_up();
        }
        if self.words_of != song.id && self.full && !self.words_later.busy() {
            self.words_of = song.id;
            self.words.set(Lyrics::default());
            let net = self.net;
            self.words_later.start(move || (song.id, find_words(&song, net, &get)));
        }
    }

    fn play(&mut self, at: usize) {
        let ids: Vec<String> = self.shown.iter().map(|i| self.songs[*i].id.to_string()).collect();
        sys::part("play", &format!("{at} {}", ids.join(" ")));
        self.queue.clear();
    }

    /// Songs told by the network join those already known.
    fn absorb(&mut self, s: Song) -> i64 {
        let id = s.id;
        match self.at.get(&id) {
            Some(i) => self.songs[*i] = s,
            None => {
                self.at.insert(id, self.songs.len());
                self.songs.push(s);
            }
        }
        id
    }

    fn look(&mut self) {
        self.typed = None;
        if self.source == 2 && self.server.is_empty() {
            return;
        }
        self.trouble.clear();
        let (n, q) = (self.source, self.seek.text().to_string());
        self.find.start(move || (n, net("netfind", &format!("{}\t{q}", ["archive", "radio", "server"][n]))));
    }

    fn found(&mut self, t: &str) {
        self.far.clear();
        self.heads.clear();
        for line in t.lines() {
            if let Some(v) = line.strip_prefix("A\t") {
                let f: Vec<&str> = v.split('\t').collect();
                if let &[key, name, who, note, art, id] = &f[..] {
                    self.far.push(Far { key: key.into(), name: name.into(), who: who.into(), note: note.into(), art: art.into(), id: id.parse().unwrap_or(0) });
                }
            } else if let Some(s) = line.strip_prefix("S\t").and_then(Song::read) {
                let id = self.absorb(s);
                self.heads.push(id);
            }
        }
        self.scroll = Scroll::default();
        self.filter();
    }

    fn enter(&mut self, l: Option<List>) {
        self.slide.moved(l.is_some());
        self.open = l;
        self.scroll = Scroll::default();
        self.filter();
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Allow => drop(sys::part("may", "ask")),
            Hit::Tab(i) => {
                self.slide.moved(i > self.tab);
                self.tab = i;
                self.open = None;
                self.search.focused = false;
                self.seek.focused = false;
                self.scroll = Scroll::default();
                self.filter();
                if i == 4 && self.far.is_empty() && self.heads.is_empty() && !self.find.busy() {
                    self.look();
                }
            }
            Hit::Sort => {
                let mark = |i: u8, t: &str| if self.sort == i { format!("{t}  ✓") } else { t.to_string() };
                self.ask = Some(Ask::new(
                    l("Music", "Muzyka"),
                    "",
                    vec![
                        (g::TITLE, mark(0, l("By name", "Według nazwy")), Act::Sort(0)),
                        (g::HISTORY, mark(1, l("Newest first", "Od najnowszych")), Act::Sort(1)),
                        (g::ARTIST, mark(2, l("By artist and album", "Według wykonawcy i albumu")), Act::Sort(2)),
                        (g::LYRICS, l(if self.net { "Don't look for lyrics online" } else { "Look for lyrics online" }, if self.net { "Nie szukaj tekstów w internecie" } else { "Szukaj tekstów w internecie" }).into(), Act::Net),
                        (g::PUBLIC, l(if self.online { "Without music from the internet" } else { "Music from the internet" }, if self.online { "Bez muzyki z internetu" } else { "Muzyka z internetu" }).into(), Act::Online),
                        (g::REFRESH, l("Look for new songs", "Poszukaj nowych utworów").into(), Act::Scan),
                    ],
                ));
            }
            Hit::Song(i) => self.play(i),
            Hit::Menu(i) => {
                let s = self.songs[self.shown[i]].clone();
                self.menu(&s);
            }
            Hit::Open(l) => self.enter(Some(l)),
            Hit::Back => self.back(),
            Hit::PlayAll(mix) => {
                if self.shown.is_empty() {
                    return;
                }
                if mix != self.state.is_some_and(|s| s.mixed) {
                    sys::part("shuffle", "");
                }
                let at = if mix { (pocket::now_ms() / 7) as usize % self.shown.len() } else { 0 };
                self.play(at);
            }
            Hit::Up => {
                self.full = true;
                self.page = Full::Cover;
                self.search.focused = false;
                sys::call_bool("setKeyboard", false);
            }
            Hit::Down => self.full = false,
            Hit::Toggle => {
                sys::part("toggle", "");
                // At once, not when the player answers.
                if let Some(s) = &mut self.state {
                    s.pos += if s.playing { self.heard.elapsed().as_millis() as i64 } else { 0 };
                    s.playing = !s.playing;
                    self.heard = Instant::now();
                }
            }
            Hit::Next => drop(sys::part("next", "")),
            Hit::Prev => drop(sys::part("prev", "")),
            Hit::Shuffle => drop(sys::part("shuffle", "")),
            Hit::Repeat => drop(sys::part("repeat", "")),
            Hit::Love => {
                if let Some(id) = self.state.map(|s| s.id) {
                    if !self.loved.remove(&id) {
                        self.loved.insert(id);
                    }
                    self.save();
                    self.tell_loved();
                    self.filter();
                }
            }
            Hit::Page(p) => {
                self.page = if self.page == p { Full::Cover } else { p };
                if self.page == Full::Queue {
                    self.queue_scroll.at = self.state.map_or(0.0, |s| s.at as f32 - 2.0).max(0.0) * -1.0;
                }
                if self.page != Full::Lyrics {
                    self.words.sleep();
                }
            }
            Hit::Jump(i) => drop(sys::part("jump", &i.to_string())),
            Hit::More => {
                if let Some(s) = self.now().cloned() {
                    self.menu(&s);
                    if let Some(a) = &mut self.ask {
                        a.push(g::BEDTIME, l("Stop after…", "Wyłącz po…"), Act::Sleep);
                        a.push(g::PALETTE, if self.glass { l("Colours of the cover", "Kolory z okładki") } else { l("Glass and the system's colours", "Szkło i kolory systemu") }, Act::Glass);
                    }
                }
            }
            Hit::Named => {
                if let Some((id, line)) = self.naming.take() {
                    let name = line.text().trim().to_string();
                    if let Some((id, what)) = self.editing.take() {
                        self.change(id, what, name);
                    } else if !name.is_empty() {
                        match self.lists.iter_mut().find(|x| x.0 == name) {
                            Some(x) => x.1.push(id),
                            None => self.lists.push((name, if id > 0 { vec![id] } else { Vec::new() })),
                        }
                        self.save();
                    }
                    sys::call_bool("setKeyboard", false);
                }
            }
            Hit::Source(i) => {
                if self.source != i {
                    self.source = i;
                    self.found("");
                }
                self.look();
            }
            Hit::Far(i) => {
                let a = self.far[i].clone();
                self.seek.focused = false;
                sys::call_bool("setKeyboard", false);
                if !self.songs.iter().any(|s| s.album_id == a.id) || a.key.starts_with("su:") {
                    self.trouble.clear();
                    let (id, key) = (a.id, a.key.clone());
                    self.fetch.start(move || (id, net("netalbum", &key)));
                }
                self.enter(Some(List::Album(a.id, a.name)));
            }
            Hit::Fetch => {
                for id in self.shown.iter().map(|i| self.songs[*i].id).filter(|i| *i < 0).collect::<Vec<_>>() {
                    self.bring(id);
                }
            }
            Hit::Join => {
                let [a, b, c] = [0, 1, 2].map(|i| self.join[i].edit.text.replace(['\t', '\n'], " "));
                if !a.trim().is_empty() && !self.joining.busy() {
                    self.trouble.clear();
                    self.joining.start(move || net("netserver", &format!("{a}\t{b}\t{c}")));
                }
                sys::call_bool("setKeyboard", false);
            }
            Hit::Leave => {
                sys::part("netserver", "\t\t");
                self.server.clear();
                self.found("");
            }
            Hit::Untap => {
                let to = (self.clock() - 5.0).max(0.0);
                if let Some(t) = &mut self.tapping {
                    t.at.retain(|a| *a < to);
                }
                sys::part("seek", &((to * 1000.0) as i64).to_string());
            }
            // At the touch itself, not when the finger goes up.
            Hit::Beat => {}
            Hit::Seek(_) | Hit::Field | Hit::Words => {}
        }
    }

    fn bring(&mut self, id: i64) {
        if !self.loads.get(&id).is_some_and(|t| !t.starts_with('!')) {
            self.loads.insert(id, "…".into());
            sys::part("netload", &id.to_string());
        }
    }

    fn menu(&mut self, s: &Song) {
        let mut rows = vec![
            (g::QUEUE_MUSIC, l("Play next", "Odtwórz jako następny").to_string(), Act::After(s.id)),
            (g::ADD, l("Add to the queue", "Dodaj do kolejki").into(), Act::Add(s.id)),
            (g::LIBRARY_MUSIC, l("Add to a playlist", "Dodaj do listy").into(), Act::Put(s.id)),
            (g::ALBUM, l("Go to the album", "Przejdź do albumu").into(), Act::Album(s.id)),
            (g::EDIT, l("Edit", "Edytuj").into(), Act::Edit(s.id)),
            (g::SHARE, l("Share", "Udostępnij").into(), Act::Share(s.id)),
            (g::DELETE, l("Delete from the phone", "Usuń z telefonu").into(), Act::Delete(s.id)),
        ];
        if s.id < 0 {
            rows.truncate(3);
            if !s.live() {
                rows.push((g::CLOUD_DOWNLOAD, format!("{}{}", l("Download", "Pobierz"), if s.whole { " (FLAC)" } else { "" }), Act::Load(s.id)));
            }
        }
        if let Some(List::Own(name)) = &self.open {
            rows.insert(3, (g::CLOSE, l("Remove from this playlist", "Usuń z tej listy").into(), Act::Take(s.id, name.clone())));
        }
        self.ask = Some(Ask::new(s.title.clone(), if s.id < 0 { s.note.replacen("radio · ", "", 1) } else { s.artist.clone() }, rows));
    }

    fn say(&mut self, title: &str, text: &str) {
        self.ask = Some(Ask::new(title, text, Vec::new()));
    }

    /// Into a copy of the file first; Android then asks whether we may change the real one.
    fn change(&mut self, id: i64, what: u8, value: String) {
        self.change_all(vec![id], what, value);
    }

    /// A cover may be meant for all of its album.
    fn new_cover(&mut self, id: i64, path: String) {
        let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) else { return };
        let n = self.songs.iter().filter(|o| o.id > 0 && o.album_id == s.album_id).count();
        if n < 2 {
            return self.change(id, 4, path);
        }
        let rows = vec![
            (g::MUSIC_NOTE, l("This song", "Ten utwór").to_string(), Act::CoverTo(id, path.clone(), false)),
            (g::ALBUM, format!("{} ({})", l("The whole album", "Cały album"), count(n)), Act::CoverTo(id, path, true)),
        ];
        self.ask = Some(Ask::new(l("Set the cover for", "Ustaw okładkę dla"), s.album, rows));
    }

    fn change_all(&mut self, ids: Vec<i64>, what: u8, value: String) {
        if what == 3 {
            let _ = std::fs::write(kept(ids[0]), &value);
            self.words_of = 0;
        }
        self.saving.start(move || {
            for id in &ids {
                let copy = sys::part("edit", &id.to_string());
                if copy.is_empty() {
                    return Err(l("The file cannot be read", "Nie da się odczytać pliku").into());
                }
                write_tag(&copy, what, &value)?;
            }
            sys::part("edited", &ids.iter().map(i64::to_string).collect::<Vec<_>>().join(" "));
            Ok(())
        });
    }

    fn worded(&mut self, id: i64, how: Timing, words: String) {
        if words.trim().is_empty() {
            return self.say(l("No lyrics found", "Nie ma tekstu"), l("Copy them and choose “Lyrics from the clipboard”", "Skopiuj go i wybierz „Tekst ze schowka”"));
        }
        match how {
            Timing::Leave => self.change(id, 3, words),
            Timing::Guess if Lyrics::parse(&words).word_synced => self.change(id, 3, words),
            Timing::Guess => match guessed(&words) {
                Some(t) => self.change(id, 3, t),
                None => self.tap_along(id, &words, true),
            },
            Timing::Tap => self.tap_along(id, &words, false),
        }
    }

    fn tap_along(&mut self, id: i64, words: &str, by_line: bool) {
        self.tapping = Tapping::new(id, words, by_line);
        sys::part("play", &format!("0 {id}"));
        sys::part("seek", "0");
        (self.full, self.page) = (true, Full::Lyrics);
        self.sync();
    }

    /// How far one song's colours have become the next one's.
    fn turned(&self) -> f32 {
        let t = self.before.as_ref().map_or(1.0, |b| (b.2.elapsed().as_secs_f32() / 0.7).min(1.0));
        t * t * (3.0 - 2.0 * t)
    }

    fn beat(&mut self) {
        let now = self.clock();
        let Some(t) = &mut self.tapping else { return };
        if t.next().is_some() {
            t.at.push(now.max(t.at.last().copied().unwrap_or(0.0)));
        }
        if t.next().is_none() {
            let (id, words) = (t.id, t.lrc());
            self.tapping = None;
            self.change(id, 3, words);
        }
    }

    fn paint_tapping(&mut self, ui: &mut Ui, page: Rect) {
        let Some(t) = &self.tapping else { return };
        let Some((line, word)) = t.next() else { return };
        let (s, c) = (ui.scale, ui.theme.roles.clone());
        self.hits.add(page, Hit::Beat);
        let row = |y: f32, h: f32| Rect::new(page.x + PAD * s, page.y + page.h * y, page.w - 2.0 * PAD * s, h * s);
        ui::label_centered(ui, if t.by_line { l("Tap when this line starts", "Stuknij, gdy zaczyna się ta linia") } else { l("Tap when you hear the word", "Stuknij, gdy usłyszysz słowo") }, REGULAR, 14.0, row(0.08, 24.0), c.on_surface_variant);
        ui::label_centered(ui, &t.lines[line][word], BOLD, if t.by_line { 22.0 } else { 40.0 }, row(0.32, 60.0), c.primary);
        ui::label_centered(ui, &t.lines[line][word + 1..].join(" "), BOLD, 18.0, row(0.32, 150.0), c.on_surface);
        if let Some(n) = t.lines.get(line + 1) {
            ui::label_centered(ui, &n.join(" "), REGULAR, 16.0, row(0.32, 230.0), c.on_surface_variant);
        }
        let b = Rect::new(page.x + page.w * 0.5 - 70.0 * s, page.bottom() - 60.0 * s, 140.0 * s, 44.0 * s);
        ui::pill_button(ui, "untap", b, None, l("Back 5 s", "Cofnij 5 s"), false);
        self.hits.add(b, Hit::Untap);
    }

    fn answer(&mut self, a: Act) {
        match a {
            Act::Sort(i) => {
                self.sort = i;
                self.save();
                self.load();
            }
            Act::After(id) => drop(sys::part("after", &id.to_string())),
            Act::Add(id) => drop(sys::part("add", &id.to_string())),
            Act::Put(id) => {
                let mut rows: Vec<(char, String, Act)> = self.lists.iter().map(|x| (g::QUEUE_MUSIC, x.0.clone(), Act::PutIn(id, x.0.clone()))).collect();
                rows.push((g::ADD, l("A new one", "Nowa lista").into(), Act::NewList(id)));
                self.ask = Some(Ask::new(l("Add to a playlist", "Dodaj do listy"), "", rows));
            }
            Act::PutIn(id, name) => {
                sys::part("netkeep", &id.to_string());
                if let Some(x) = self.lists.iter_mut().find(|x| x.0 == name) {
                    if !x.1.contains(&id) {
                        x.1.push(id);
                    }
                }
                self.save();
            }
            Act::NewList(id) => {
                sys::part("netkeep", &id.to_string());
                let mut line = Line::new("", l("Name", "Nazwa"), g::EDIT);
                line.focused = true;
                self.naming = Some((id, line));
                sys::call_bool("setKeyboard", true);
            }
            Act::Take(id, name) => {
                if let Some(x) = self.lists.iter_mut().find(|x| x.0 == name) {
                    x.1.retain(|i| *i != id);
                }
                self.save();
                self.filter();
            }
            Act::Share(id) => drop(sys::part("share", &id.to_string())),
            Act::Delete(id) => drop(sys::part("delete", &id.to_string())),
            Act::Forget(name) => {
                self.lists.retain(|x| x.0 != name);
                self.save();
            }
            Act::Album(id) => {
                if let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) {
                    self.full = false;
                    self.tab = 1;
                    self.enter(Some(List::Album(s.album_id, s.album)));
                }
            }
            Act::Sleep => {
                let rows = [0u32, 15, 30, 45, 60, 90].iter().map(|m| (g::BEDTIME, if *m == 0 { l("Don't stop", "Nie wyłączaj").to_string() } else { format!("{m} min") }, Act::SleepFor(*m))).collect();
                self.ask = Some(Ask::new(l("Stop after…", "Wyłącz po…"), "", rows));
            }
            Act::SleepFor(m) => drop(sys::part("sleep", &m.to_string())),
            Act::Net => {
                self.net = !self.net;
                self.words_of = 0;
                self.save();
            }
            Act::Glass => {
                self.glass = !self.glass;
                self.save();
            }
            Act::Online => {
                self.online = !self.online;
                self.save();
                self.act(Hit::Tab(if self.online { 4 } else { 0 }));
            }
            Act::Load(id) => self.bring(id),
            Act::Edit(id) => {
                let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) else { return };
                let rows = vec![
                    (g::EDIT, format!("{}: {}", l("Title", "Tytuł"), s.title), Act::Field(id, 0)),
                    (g::PERSON, format!("{}: {}", l("Artist", "Wykonawca"), s.artist), Act::Field(id, 1)),
                    (g::ALBUM, format!("{}: {}", l("Album", "Album"), s.album), Act::Field(id, 2)),
                    (g::CALENDAR_MONTH, format!("{}: {}", l("Year", "Rok"), if s.year > 0 { s.year.to_string() } else { String::new() }), Act::Field(id, 5)),
                    (g::IMAGE, l("Cover from the phone", "Okładka z telefonu").into(), Act::NewCover(id)),
                    (g::IMAGE, l("Cover from the internet", "Okładka z internetu").into(), Act::FindCover(id)),
                    (g::CONTENT_COPY, l("Lyrics from the clipboard", "Tekst ze schowka").into(), Act::Paste(id)),
                    (g::LYRICS, l("Save the lyrics in the file", "Zapisz tekst w pliku").into(), Act::Keep(id, Timing::Leave)),
                    (g::LYRICS, l("Word by word", "Słowo po słowie").into(), Act::Keep(id, Timing::Guess)),
                    (g::LYRICS, l("Word by word: tap every word", "Słowo po słowie: stukaj co słowo").into(), Act::Keep(id, Timing::Tap)),
                ];
                self.ask = Some(Ask::new(l("Edit", "Edytuj"), s.path.rsplit('/').next().unwrap_or_default(), rows));
            }
            Act::Field(id, what) => {
                let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) else { return };
                let (now, name) = match what {
                    0 => (s.title, l("Title", "Tytuł")),
                    1 => (s.artist, l("Artist", "Wykonawca")),
                    5 => (if s.year > 0 { s.year.to_string() } else { String::new() }, l("Year", "Rok")),
                    _ => (s.album, l("Album", "Album")),
                };
                let mut line = Line::new("", name, g::EDIT);
                line.edit.set(&now);
                line.focused = true;
                self.editing = Some((id, what));
                self.naming = Some((id, line));
                sys::call_bool("setKeyboard", true);
            }
            Act::NewCover(id) => drop(sys::part("cover", &id.to_string())),
            Act::CoverTo(id, path, all) => {
                let album = self.at.get(&id).map(|i| self.songs[*i].album_id);
                let ids = if all { self.songs.iter().filter(|s| s.id > 0 && Some(s.album_id) == album).map(|s| s.id).collect() } else { vec![id] };
                self.change_all(ids, 4, path);
            }
            Act::FindCover(id) => {
                let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) else { return };
                self.say(l("Looking for covers…", "Szukam okładek…"), "");
                self.found_covers.start(move || (id, sys::part("covers", &format!("{}\n{}", s.title, s.artist))));
            }
            Act::WebCover(id, url) => {
                self.say(l("Fetching…", "Pobieram…"), "");
                self.web_cover.start(move || (id, sys::part("webcover", &url)));
            }
            Act::Paste(id) => {
                let t = sys::part("clip", "");
                if t.trim().is_empty() {
                    self.say(l("Nothing is copied", "Schowek jest pusty"), "");
                } else {
                    self.change(id, 3, t);
                }
            }
            Act::Keep(id, how) => {
                let Some(s) = self.at.get(&id).map(|i| self.songs[*i].clone()) else { return };
                // The words may have to come from the network.
                let net = self.net;
                self.say(l("Looking for the lyrics…", "Szukam tekstu…"), "");
                self.worded.start(move || {
                    let words = find_words(&s, net, &get);
                    // Plain words: perhaps somebody has already timed them.
                    let timed = if how == Timing::Guess && net && !Lyrics::parse(&words).synced { lined(&s) } else { None };
                    (id, how, timed.unwrap_or(words))
                });
            }
            Act::Scan => drop(sys::part("scan", "")),
        }
    }

    fn back(&mut self) {
        if self.naming.take().is_some() {
            self.editing = None;
        } else if self.tapping.take().is_some() {
        } else if self.full {
            if self.page != Full::Cover {
                self.act(Hit::Page(self.page));
            } else {
                self.full = false;
            }
        } else if self.open.is_some() {
            self.enter(None);
        } else if !self.search.text().is_empty() || self.search.focused {
            self.search.edit.set("");
            self.search.focused = false;
            self.filter();
        } else if self.tab == 4 && (self.seek.focused || !self.seek.text().is_empty()) {
            self.seek.focused = false;
            self.seek.edit.set("");
            self.look();
        } else if self.tab != 0 {
            self.act(Hit::Tab(0));
        }
    }

    // -------------------------------------------------------------- paint

    fn cover(&mut self, ui: &mut Ui, r: Rect, radius: f32, i: Option<usize>) {
        let img = i.and_then(|i| self.covers.get(&self.songs[i]));
        match img {
            Some(p) => {
                ui.scene.push_image(r, radius, p);
            }
            None => {
                let c = ui.theme.roles.clone();
                ui.scene.push_solid(r, radius, c.primary_container);
                ui::icon(ui, r, g::MUSIC_NOTE, r.w / ui.scale * 0.42, c.on_primary_container);
            }
        }
    }

    fn paint_songs(&mut self, ui: &mut Ui, list: Rect, top: f32, foot: f32) {
        let s = ui.scale;
        let (row, gap) = (62.0 * s, 3.0 * s);
        let n = self.shown.len();
        self.scroll.fit(list, top + n as f32 * (row + gap) + foot);
        let y0 = list.y + top - self.scroll.at;
        let first = (((list.y - y0) / (row + gap)).floor().max(0.0) as usize).min(n);
        let last = (first + (list.h / (row + gap)) as usize + 2).min(n);
        let playing = self.state.map_or(0, |s| s.id);
        let numbers = matches!(self.open, Some(List::Album(..)));
        for k in first..last {
            let i = self.shown[k];
            let so = self.songs[i].clone();
            let on = so.id == playing;
            let r = Rect::new(list.x, y0 + k as f32 * (row + gap), list.w, row);
            let ink = pocket::plate(ui, &format!("s{}", so.id), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), on);
            let art = Rect::new(r.x + 9.0 * s, r.y + 9.0 * s, 44.0 * s, 44.0 * s);
            if numbers {
                ui::label_centered(ui, &(so.track % 1000).max(1).to_string(), REGULAR, 14.0, art, ink);
            } else {
                self.cover(ui, art, 11.0 * s, Some(i));
            }
            let load = self.loads.get(&so.id).cloned();
            let bad = load.as_ref().and_then(|t| t.strip_prefix('!')).map(str::to_string);
            let len = match &load {
                Some(t) if bad.is_none() => t.clone(),
                _ if so.ms < 1000 => String::new(),
                _ => kit::clock(so.ms as f64 / 1000.0),
            };
            let w = kit::text_width(ui, &len, REGULAR, 12.0);
            let under = bad.unwrap_or_else(|| if numbers || so.album.is_empty() { so.artist.clone() } else if so.artist.is_empty() { so.album.clone() } else { format!("{} · {}", so.artist, so.album) });
            pocket::two(ui, r, art.right() + 12.0 * s, r.right() - 58.0 * s - w, &so.title, &under, ink, on, list);
            ui::label(ui, &len, REGULAR, 12.0, r.right() - 46.0 * s - w, r.y + r.h * 0.5, ink.with_alpha(0.65), list);
            self.hits.add_in(r, list, Hit::Song(k));
            let m = Rect::new(r.right() - 42.0 * s, r.y + 10.0 * s, 38.0 * s, 42.0 * s);
            ui::icon(ui, m, g::MORE_VERT, 19.0, ink.with_alpha(0.7));
            self.hits.add_in(m, list, Hit::Menu(k));
        }
    }

    fn paint_open(&mut self, ui: &mut Ui, mut area: Rect, what: List, foot: f32) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (name, under) = match &what {
            List::Album(_, n) => {
                let a = self.shown.first().map(|i| &self.songs[*i]);
                (n.clone(), a.map(|a| if a.year > 0 { format!("{} · {}", a.artist, a.year) } else { a.artist.clone() }).unwrap_or_default())
            }
            List::Artist(n) => (n.clone(), String::new()),
            List::Loved => (l("Favourites", "Ulubione").into(), String::new()),
            List::Own(n) => (n.clone(), String::new()),
        };
        let away = self.shown.iter().any(|i| self.songs[*i].id < 0 && !self.songs[*i].live());
        pocket::head(ui, &mut self.hits, &mut area, "", Some(Hit::Back), if away { &[(g::CLOUD_DOWNLOAD, Hit::Fetch)] } else { &[] });
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let at = ui.scene.cmds.len();
        let top = 190.0 * s;
        self.scroll.fit(list, 1e6);
        let y = list.y - self.scroll.at;
        let art = Rect::new(list.x, y, 112.0 * s, 112.0 * s);
        let first = self.shown.first().copied();
        if let (None, List::Album(id, _)) = (first, &what) {
            // Its songs are still on their way.
            let i = self.far.iter().position(|f| f.id == *id);
            self.far_cover(ui, art, 24.0 * s, i);
        } else {
            self.cover(ui, art, 24.0 * s, first);
        }
        let x = art.right() + 16.0 * s;
        // One line more of those from the network: whose leave they come with.
        let (px, step) = if away { (19.0, 24.0) } else { (22.0, 28.0) };
        let mut ty = y + if away { 12.0 } else { 22.0 } * s;
        for line in leafy_shell::notify::wrap_lines(ui.text, &name, BOLD, px * s, list.right() - x, 2) {
            ui::label(ui, &line, BOLD, px, x, ty, c.on_surface, area);
            ty += step * s;
        }
        let min: i64 = self.shown.iter().map(|i| self.songs[*i].ms).sum::<i64>() / 60_000;
        let note = first.map(|i| self.songs[i].note.clone()).filter(|n| away && !n.starts_with("radio")).unwrap_or_default();
        let sum = if self.shown.is_empty() { if self.fetch.busy() { l("One moment…", "Chwilka…").to_string() } else { self.trouble.clone() } } else { format!("{} · {min} min", count(self.shown.len())) };
        for t in [under, sum, note] {
            if !t.is_empty() {
                let t = ui::fit(ui, &t, REGULAR, 14.0, list.right() - x);
                ui::label(ui, &t, REGULAR, 14.0, x, ty, c.on_surface_variant, area);
                ty += 21.0 * s;
            }
        }
        let w = (list.w - 8.0 * s) * 0.5;
        for (i, (ch, t, mix)) in [(g::PLAY_ARROW, l("Play", "Odtwórz"), false), (g::SHUFFLE, l("Shuffle", "Losowo"), true)].into_iter().enumerate() {
            let r = Rect::new(list.x + i as f32 * (w + 8.0 * s), y + 126.0 * s, w, 48.0 * s);
            ui::pill_button(ui, &format!("all{i}"), r, Some(ch), t, i == 0);
            self.hits.add_in(r, list, Hit::PlayAll(mix));
        }
        self.paint_songs(ui, list, top, foot);
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn far_cover(&mut self, ui: &mut Ui, r: Rect, radius: f32, i: Option<usize>) {
        let img = i.and_then(|i| { let f = &self.far[i]; self.covers.of(f.id, || f.art.clone()) });
        match img {
            Some(p) => drop(ui.scene.push_image(r, radius, p)),
            None => {
                let c = ui.theme.roles.clone();
                ui.scene.push_solid(r, radius, c.primary_container);
                ui::icon(ui, r, g::ALBUM, r.w / ui.scale * 0.42, c.on_primary_container);
            }
        }
    }

    /// Music from the network.
    fn paint_online(&mut self, ui: &mut Ui, list: Rect, foot: f32) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let y0 = list.y - self.scroll.at;
        let picks = [(l("Free albums", "Wolne albumy"), g::ALBUM), (l("Radio", "Radio"), g::RADIO), (l("My server", "Mój serwer"), g::LAN)];
        for (i, r) in ui::segmented(ui, "source", Rect::new(list.x, y0, list.w, 44.0 * s), &picks, self.source).into_iter().enumerate() {
            self.hits.add_in(r, list, Hit::Source(i));
        }
        let mut y = y0 + 54.0 * s;
        if self.source == 2 && self.server.is_empty() {
            for line in leafy_shell::notify::wrap_lines(ui.text, l("Navidrome, or another server that speaks Subsonic: your own music from home, anywhere.", "Navidrome albo inny serwer zgodny z Subsonic: twoja muzyka z domu, wszędzie."), REGULAR, 14.0 * s, list.w - 12.0 * s, 4) {
                ui::label(ui, &line, REGULAR, 14.0, list.x + 6.0 * s, y + 10.0 * s, c.on_surface_variant, list);
                y += 20.0 * s;
            }
            y += 12.0 * s;
            for (i, f) in self.join.iter_mut().enumerate() {
                let r = Rect::new(list.x, y, list.w, 52.0 * s);
                f.paint(ui, &format!("join{i}"), r);
                self.hits.add_in(r, list, Hit::Field);
                y += 60.0 * s;
            }
            if !self.trouble.is_empty() {
                for line in leafy_shell::notify::wrap_lines(ui.text, &self.trouble, REGULAR, 13.0 * s, list.w - 12.0 * s, 3) {
                    ui::label(ui, &line, REGULAR, 13.0, list.x + 6.0 * s, y + 6.0 * s, c.error, list);
                    y += 19.0 * s;
                }
                y += 6.0 * s;
            }
            let r = Rect::new(list.x, y, list.w, 50.0 * s);
            ui::pill_button(ui, "join", r, None, if self.joining.busy() { "…" } else { l("Connect", "Połącz") }, true);
            self.hits.add_in(r, list, Hit::Join);
            self.scroll.fit(list, y + 60.0 * s - y0 + foot);
            return;
        }
        let gone = if self.source == 2 { 58.0 * s } else { 0.0 };
        let f = Rect::new(list.x, y, list.w - gone, 50.0 * s);
        self.seek.hint = if self.source == 1 { l("Station, kind of music", "Stacja, gatunek muzyki") } else { l("Artist, album, kind of music", "Wykonawca, album, gatunek") }.into();
        self.seek.paint(ui, "seek", f);
        self.hits.add_in(f, list, Hit::Field);
        if self.source == 2 {
            let r = Rect::new(list.right() - 50.0 * s, y, 50.0 * s, 50.0 * s);
            ui::icon_button(ui, "leave", r, g::CLOSE, false, true);
            self.hits.add_in(r, list, Hit::Leave);
        }
        y += 60.0 * s;
        let under = if self.find.busy() { l("Looking…", "Szukam…").to_string() } else if !self.trouble.is_empty() { self.trouble.clone() } else if self.far.is_empty() && self.heads.is_empty() { l("Nothing found", "Nic nie znaleziono").into() } else { String::new() };
        if !under.is_empty() {
            ui::label(ui, &under, REGULAR, 14.0, list.x + 6.0 * s, y + 10.0 * s, c.on_surface_variant, list);
            y += 30.0 * s;
        }
        let (row, gap, n) = (66.0 * s, 3.0 * s, self.far.len());
        for k in 0..n {
            let r = Rect::new(list.x, y + k as f32 * (row + gap), list.w, row);
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let a = self.far[k].clone();
            let ink = pocket::plate(ui, &format!("far{}", a.id), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
            let art = Rect::new(r.x + 9.0 * s, r.y + 9.0 * s, 48.0 * s, 48.0 * s);
            self.far_cover(ui, art, 13.0 * s, Some(k));
            let w = kit::text_width(ui, &a.note, REGULAR, 11.5);
            pocket::two(ui, r, art.right() + 13.0 * s, r.right() - 26.0 * s - w, &a.name, &a.who, ink, false, list);
            ui::label(ui, &a.note, REGULAR, 11.5, r.right() - 14.0 * s - w, r.y + r.h * 0.5, c.on_surface_variant, list);
            self.hits.add_in(r, list, Hit::Far(k));
        }
        y += n as f32 * (row + gap) + if n > 0 && !self.heads.is_empty() { 12.0 * s } else { 0.0 };
        self.paint_songs(ui, list, y - y0, foot);
    }

    fn paint_library(&mut self, ui: &mut Ui, mut area: Rect, foot: f32) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        if let Some(o) = self.open.clone() {
            return self.paint_open(ui, area, o, foot);
        }
        let title = [l("Music", "Muzyka"), l("Albums", "Albumy"), l("Artists", "Wykonawcy"), l("Playlists", "Listy"), "Online"][self.tab];
        pocket::head(ui, &mut self.hits, &mut area, title, None, &[(g::TUNE, Hit::Sort)]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        if self.tab == 4 {
            let at = ui.scene.cmds.len();
            self.paint_online(ui, list, foot);
            ui::clip_page(ui, at, list);
            self.scroll.bar(ui);
            return;
        }
        if self.songs.is_empty() {
            pocket::empty(ui, list, g::LIBRARY_MUSIC, l("Songs in the Music folder will be here", "Tu będą utwory z folderu Muzyka"), "");
            return;
        }
        let at = ui.scene.cmds.len();
        match self.tab {
            0 => {
                let y = list.y - self.scroll.at;
                let f = Rect::new(list.x, y, list.w - 60.0 * s, 50.0 * s);
                self.search.paint(ui, "search", f);
                self.hits.add_in(f, list, Hit::Field);
                let r = Rect::new(list.right() - 50.0 * s, y, 50.0 * s, 50.0 * s);
                ui::icon_button(ui, "mix", r, g::SHUFFLE, true, true);
                self.hits.add_in(r, list, Hit::PlayAll(true));
                self.paint_songs(ui, list, 60.0 * s, foot);
            }
            1 => {
                let n = ((list.w / (170.0 * s)).round() as usize).max(2);
                let w = (list.w - 10.0 * s * (n - 1) as f32) / n as f32;
                let h = w + 52.0 * s;
                self.scroll.fit(list, self.albums.len().div_ceil(n) as f32 * h + foot);
                for k in 0..self.albums.len() {
                    let r = Rect::new(list.x + (k % n) as f32 * (w + 10.0 * s), list.y + (k / n) as f32 * h - self.scroll.at, w, h);
                    if r.bottom() < list.y || r.y > list.bottom() {
                        continue;
                    }
                    let (id, i) = self.albums[k];
                    let key = format!("al{id}");
                    let art = ui::scaled(Rect::new(r.x, r.y, w, w), ui.press_scale(&key, r));
                    self.cover(ui, art, 22.0 * s, Some(i));
                    let so = self.songs[i].clone();
                    let t = ui::fit(ui, &so.album, BOLD, 14.0, w - 8.0 * s);
                    ui::label(ui, &t, BOLD, 14.0, r.x + 4.0 * s, r.y + w + 14.0 * s, c.on_surface, list);
                    let t = ui::fit(ui, &so.artist, REGULAR, 12.5, w - 8.0 * s);
                    ui::label(ui, &t, REGULAR, 12.5, r.x + 4.0 * s, r.y + w + 32.0 * s, c.on_surface_variant, list);
                    self.hits.add_in(r, list, Hit::Open(List::Album(id, so.album)));
                }
            }
            _ => {
                let mut rows: Vec<(char, Option<usize>, String, String, List)> = Vec::new();
                if self.tab == 2 {
                    rows.extend(self.artists.iter().map(|(n, i, k)| (g::ARTIST, Some(*i), n.clone(), count(*k), List::Artist(n.clone()))));
                } else {
                    let n = self.loved.iter().filter(|i| self.at.contains_key(i)).count();
                    rows.push((g::FAVORITE, None, l("Favourites", "Ulubione").into(), count(n), List::Loved));
                    rows.extend(self.lists.iter().map(|(n, v)| (g::QUEUE_MUSIC, v.first().and_then(|i| self.at.get(i)).copied(), n.clone(), count(v.len()), List::Own(n.clone()))));
                }
                let (row, gap, n) = (66.0 * s, 3.0 * s, rows.len());
                self.scroll.fit(list, n as f32 * (row + gap) + foot);
                for (k, (ch, i, name, under, to)) in rows.into_iter().enumerate() {
                    let r = Rect::new(list.x, list.y + k as f32 * (row + gap) - self.scroll.at, list.w, row);
                    if r.bottom() < list.y || r.y > list.bottom() {
                        continue;
                    }
                    let ink = pocket::plate(ui, &format!("l{k}{}", self.tab), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
                    let art = Rect::new(r.x + 10.0 * s, r.y + 9.0 * s, 48.0 * s, 48.0 * s);
                    if i.is_some() {
                        self.cover(ui, art, if self.tab == 2 { 24.0 * s } else { 13.0 * s }, i);
                    } else {
                        ui.scene.push_solid(art, 13.0 * s, c.primary_container);
                        ui::icon(ui, art, ch, 22.0, c.on_primary_container);
                    }
                    pocket::two(ui, r, art.right() + 14.0 * s, r.right() - 14.0 * s, &name, &under, ink, false, list);
                    self.hits.add_in(r, list, Hit::Open(to));
                }
            }
        }
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn paint_bar(&mut self, ui: &mut Ui, r: Rect) {
        let s = ui.scale;
        let Some(song) = self.now().cloned() else { return };
        let Some(st) = self.state else { return };
        let c = ui.theme.roles.clone();
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(22.0 * s), c.container_high.with_alpha(0.97));
        let art = Rect::new(r.x + 8.0 * s, r.y + 8.0 * s, 46.0 * s, 46.0 * s);
        let i = self.at.get(&song.id).copied();
        self.cover(ui, art, 14.0 * s, i);
        self.hits.add(r, Hit::Up);
        pocket::two(ui, r, art.right() + 12.0 * s, r.right() - 108.0 * s, &song.title, &song.artist, c.on_surface, true, r);
        let b = Rect::new(r.right() - 102.0 * s, r.y + 9.0 * s, 44.0 * s, 44.0 * s);
        ui::icon_button(ui, "bar:play", b, if st.playing { g::PAUSE } else { g::PLAY_ARROW }, true, true);
        self.hits.add(b, Hit::Toggle);
        let b = Rect::new(r.right() - 52.0 * s, r.y + 9.0 * s, 44.0 * s, 44.0 * s);
        ui::icon_button(ui, "bar:next", b, g::SKIP_NEXT, false, true);
        self.hits.add(b, Hit::Next);
        let done = (self.clock() as f32 * 1000.0 / st.len.max(song.ms).max(1) as f32).clamp(0.0, 1.0);
        let t = Rect::new(r.x + 20.0 * s, r.bottom() - 3.5 * s, r.w - 40.0 * s, 2.5 * s);
        ui.scene.push_solid(t, t.h * 0.5, c.on_surface.with_alpha(0.12));
        ui.scene.push_solid(Rect::new(t.x, t.y, t.w * done, t.h), t.h * 0.5, c.primary);
    }

    fn paint_full(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let Some(song) = self.now().cloned() else { return };
        let Some(st) = self.state else { return };
        let dark = Color::rgb(12, 12, 16);
        // The cover's colours over the whole screen.
        let whole = Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1);
        if !self.glass {
            ui.scene.push_solid(whole, 0.0, dark);
        }
        if let Some((_, _, soft, _)) = self.big.as_ref().filter(|_| !self.glass) {
            let k = self.turned();
            if let Some((old, _, _)) = self.before.as_ref().filter(|_| k < 1.0) {
                ui.scene.push_image(whole, 0.0, old.clone());
            }
            let start = ui.scene.cmds.len();
            ui.scene.push_image(whole, 0.0, soft.clone());
            if k < 1.0 {
                ui.scene.fade_from(start, k);
            }
            ui.scene.push_solid(whole, 0.0, dark.with_alpha(0.52));
        }
        self.hits.clear();
        self.hits.add(whole, Hit::Words);
        let head = Rect::new(area.x, area.y, area.w, 58.0 * s);
        for (x, ch, hit) in [(area.x + 12.0 * s, g::EXPAND_MORE, Hit::Down), (area.right() - 54.0 * s, g::MORE_VERT, Hit::More)] {
            let b = Rect::new(x, head.y + 8.0 * s, 42.0 * s, 42.0 * s);
            ui::icon_button(ui, &format!("f{x}"), b, ch, false, true);
            self.hits.add(b, hit);
        }
        // From the bottom up: pages, buttons, progress.
        let row = Rect::new(area.x + 24.0 * s, area.bottom() - 62.0 * s, area.w - 48.0 * s, 48.0 * s);
        let loved = self.loved.contains(&song.id);
        // What belongs together is one group: how it plays, and what is shown.
        let size = 48.0 * s;
        let repeat = if st.repeat == 2 { g::REPEAT_ONE } else { g::REPEAT };
        for (id, right, pair) in [
            ("fmode", false, [(g::SHUFFLE, st.mixed, Hit::Shuffle), (repeat, st.repeat > 0, Hit::Repeat)]),
            ("fpage", true, [(g::LYRICS, self.page == Full::Lyrics, Hit::Page(Full::Lyrics)), (g::QUEUE_MUSIC, self.page == Full::Queue, Hit::Page(Full::Queue))]),
        ] {
            let x = if right { row.right() - ui::tools_w(ui, size, 2) } else { row.x };
            let shown = pair.each_ref().map(|t| (t.0, "", t.1, true));
            for (r, (_, _, hit)) in ui::tools(ui, id, x, row.y, size, &shown).into_iter().zip(pair) {
                self.hits.add(r, hit);
            }
        }
        let keys = Rect::new(row.x, row.y - 96.0 * s, row.w, 76.0 * s);
        // The one in the middle grows while it is held; its neighbours give way.
        let hold: Vec<f32> = ["kprev", "kplay", "knext"].iter().enumerate().map(|(i, id)| {
            let w = (keys.w - 16.0 * s) / 3.6;
            let r = [Rect::new(keys.x, keys.y, w, keys.h), Rect::new(keys.x + w + 8.0 * s, keys.y, w * 1.6, keys.h), Rect::new(keys.right() - w, keys.y, w, keys.h)][i];
            let down = ui.pressed && ui.hovered(r);
            ui.fx.mix(id, down as u8 as f32)
        }).collect();
        let part = [1.0 + 0.25 * hold[0], 1.6 + 0.3 * hold[1], 1.0 + 0.25 * hold[2]];
        let unit = (keys.w - 16.0 * s) / part.iter().sum::<f32>();
        let mut x = keys.x;
        for (i, (ch, hit)) in [(g::SKIP_PREVIOUS, Hit::Prev), (if st.playing { g::PAUSE } else { g::PLAY_ARROW }, Hit::Toggle), (g::SKIP_NEXT, Hit::Next)].into_iter().enumerate() {
            let r = Rect::new(x, keys.y, unit * part[i], keys.h);
            x = r.right() + 8.0 * s;
            let mid = i == 1;
            let round = if mid { ui.fx.mix("kround", if st.playing { 0.3 } else { 0.5 }) } else { 0.5 };
            ui.scene.push_solid(r, r.h * (round - 0.18 * hold[i]), if mid { c.primary } else { c.secondary_container.with_alpha(0.85) });
            ui::icon(ui, r, ch, if mid { 38.0 } else { 30.0 }, if mid { c.on_primary } else { c.on_secondary_container });
            self.hits.add(r, hit);
        }
        let len = st.len.max(song.ms).max(1) as f32 / 1000.0;
        let live = song.live();
        let pos = if live { self.clock() as f32 } else { self.seeking.map_or(self.clock() as f32, |k| k * len).min(len) };
        let len = if live { pos.max(1.0) } else { len };
        let bar = Rect::new(row.x, keys.y - 66.0 * s, row.w, 30.0 * s);
        let time = self.since.elapsed().as_secs_f32();
        leafy_shell::music::paint_wave(ui.scene, bar, pos / len, time, ui.theme, s, self.amp, self.seeking.is_some());
        if !live {
            self.hits.add(Rect::new(bar.x - 10.0 * s, bar.y - 8.0 * s, bar.w + 20.0 * s, bar.h + 16.0 * s), Hit::Seek(bar));
        }
        let (a, b) = (kit::clock(pos as f64), if live { l("live", "na żywo").to_string() } else { kit::clock(len as f64) });
        ui::label(ui, &a, REGULAR, 12.5, bar.x, bar.bottom() + 10.0 * s, c.on_surface_variant, area);
        let w = kit::text_width(ui, &b, REGULAR, 12.5);
        ui::label(ui, &b, REGULAR, 12.5, bar.right() - w, bar.bottom() + 10.0 * s, c.on_surface_variant, area);
        // The desktop player's tags: the quality, and that nothing changes the sound on its way.
        let (how, exact) = match self.sound.strip_suffix(" · bit-perfect") {
            Some(t) => (t, true),
            None => (self.sound.as_str(), false),
        };
        let how = ui::fit(ui, &how.replace(" · ", "  "), BOLD, 12.0, row.w - 18.0 * s);
        let how_w = if how.is_empty() { 0.0 } else { kit::text_width(ui, &how, BOLD, 12.0) + 18.0 * s };
        let pure = "Bit-perfect";
        let pure_w = if exact { kit::text_width(ui, pure, BOLD, 12.0) + 36.0 * s } else { 0.0 };
        let beside = how_w + 6.0 * s + pure_w <= row.w;
        let tags_h = if how.is_empty() { 0.0 } else if exact && !beside { 58.0 * s } else { 28.0 * s };

        // The cover flies between its two places.
        let small = ui.fx.mix("fsmall", (self.page != Full::Cover) as u8 as f32);
        let ease = small * small * (3.0 - 2.0 * small);
        let room = bar.y - head.bottom();
        let side = (area.w - 48.0 * s).min(room - 92.0 * s - tags_h).max(60.0 * s);
        let to = Rect::new(head.x + 66.0 * s, head.y + 7.0 * s, 44.0 * s, 44.0 * s);
        // The title stands right over the progress; the cover in the middle of what is left.
        let title = bar.y - 56.0 * s - tags_h;
        let from = Rect::new(area.x + (area.w - side) * 0.5, head.bottom() + (title - 18.0 * s - head.bottom() - side).max(0.0) * 0.5, side, side);
        let mix = |a: f32, b: f32| a + (b - a) * ease;
        let k = 1.0 - 0.06 * ui.fx.mix("fplay", !st.playing as u8 as f32) * (1.0 - ease);
        let art = ui::scaled(Rect::new(mix(from.x, to.x), mix(from.y, to.y), mix(from.w, to.w), mix(from.h, to.h)), k);
        let round = mix(28.0, 13.0) * s;
        match &self.big {
            Some((id, big, _, _)) if *id == song.id => {
                let big = big.clone();
                ui.scene.push_shadow(art, round, Color::BLACK.with_alpha(0.35 * (1.0 - ease)), 30.0 * s);
                ui.scene.push_image(art, round, big);
            }
            _ => {
                let i = self.at.get(&song.id).copied();
                self.cover(ui, art, round, i);
            }
        }
        if small < 0.99 {
            let at = ui.scene.cmds.len();
            let y = title;
            // The heart stands across from the title.
            let heart = Rect::new(row.right() - size, y + 14.0 * s - size * 0.5, size, size);
            let wide = row.w - size - 14.0 * s;
            let t = ui::fit(ui, &song.title, BOLD, 24.0, wide);
            ui::label(ui, &t, BOLD, 24.0, row.x, y, c.on_surface, area);
            ui::icon_button(ui, "flove", heart, g::FAVORITE, loved, true);
            if small < 0.5 {
                self.hits.add(heart, Hit::Love);
            }
            let t = ui::fit(ui, &song.artist, REGULAR, 16.0, wide);
            ui::label(ui, &t, REGULAR, 16.0, row.x, y + 28.0 * s, c.on_surface_variant, area);
            if !how.is_empty() {
                let tag = Rect::new(row.x, y + 46.0 * s, how_w, 24.0 * s);
                ui.scene.push_solid(tag, tag.h * 0.3, c.primary.with_alpha(0.16));
                ui::label_centered(ui, &how, BOLD, 12.0, tag, c.primary);
                if exact {
                    let (x, y) = if beside { (tag.right() + 6.0 * s, tag.y) } else { (tag.x, tag.bottom() + 6.0 * s) };
                    let tag = Rect::new(x, y, pure_w, tag.h);
                    ui.scene.push_solid(tag, tag.h * 0.3, c.primary);
                    ui::icon(ui, Rect::new(x + 7.0 * s, y, 16.0 * s, tag.h), g::CHECK, 14.0, c.on_primary);
                    ui::label(ui, pure, BOLD, 12.0, x + 27.0 * s, y + tag.h * 0.5, c.on_primary, area);
                }
            }
            ui.scene.fade_from(at, (1.0 - small * 2.0).max(0.0));
        }
        if small > 0.01 {
            let at = ui.scene.cmds.len();
            let r = Rect::new(to.right(), head.y, area.right() - 60.0 * s - to.right(), head.h);
            pocket::two(ui, r, r.x + 12.0 * s, r.right(), &song.title, &song.artist, c.on_surface, true, area);
            let page = Rect::new(area.x, head.bottom(), area.w, room - 10.0 * s);
            match self.page {
                Full::Lyrics => {
                    if self.tapping.is_some() {
                        self.paint_tapping(ui, page);
                    } else if self.words_later.busy() && !self.words.has_lyrics() {
                        ui::label_centered(ui, l("Looking for the lyrics…", "Szukam tekstu…"), REGULAR, 16.0, page, c.on_surface_variant);
                    } else {
                        self.words.paint(ui.scene, ui.text, page, s, 1.0, ui.theme, IconWeight::Fill);
                    }
                }
                Full::Queue => {
                    let list = Rect::new(page.x + PAD * s, page.y + 6.0 * s, page.w - 2.0 * PAD * s, page.h - 6.0 * s);
                    let (rh, gap, n) = (58.0 * s, 3.0 * s, self.queue.len());
                    // Opened: at the song that plays.
                    if self.queue_scroll.at < 0.0 {
                        self.queue_scroll.at = -self.queue_scroll.at * (rh + gap);
                    }
                    self.queue_scroll.fit(list, n as f32 * (rh + gap));
                    let start = ui.scene.cmds.len();
                    let y0 = list.y - self.queue_scroll.at;
                    let first = (((list.y - y0) / (rh + gap)) as usize).min(n);
                    for k in first..(first + (list.h / (rh + gap)) as usize + 2).min(n) {
                        let Some(i) = self.at.get(&self.queue[k]).copied() else { continue };
                        let so = self.songs[i].clone();
                        let on = k == st.at;
                        let r = Rect::new(list.x, y0 + k as f32 * (rh + gap), list.w, rh);
                        let ink = pocket::plate(ui, &format!("q{k}"), r, ui::row_corners(k, n, 20.0 * s, 5.0 * s), on);
                        let a = Rect::new(r.x + 8.0 * s, r.y + 8.0 * s, 42.0 * s, 42.0 * s);
                        self.cover(ui, a, 11.0 * s, Some(i));
                        pocket::two(ui, r, a.right() + 12.0 * s, r.right() - 14.0 * s, &so.title, &so.artist, ink, on, list);
                        self.hits.add_in(r, list, Hit::Jump(k));
                    }
                    ui::clip_page(ui, start, list);
                }
                Full::Cover => {}
            }
            ui.scene.fade_from(at, (small * 2.0 - 1.0).max(0.0));
        }
    }
}

impl App for Music {
    fn app_id(&self) -> &'static str {
        "leafy-music"
    }
    fn title(&self) -> String {
        l("Music", "Muzyka").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }
    fn holds_menu(&self) -> bool {
        true
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        let going = self.state.is_some_and(|s| s.playing);
        self.amp += ((going && self.seeking.is_none()) as u8 as f32 - self.amp) * (1.0 - (-dt * 9.0).exp());
        let to = (self.full && self.now().is_some()) as u8 as f32;
        self.raise += (to - self.raise) * (1.0 - (-dt * 16.0).exp());
        if (to - self.raise).abs() < 0.002 {
            self.raise = to;
        }
        if self.full && self.page == Full::Lyrics {
            self.words.tick(dt, going, self.clock());
        }
        self.dress_up();
        self.hits.clear();
        if !self.ready {
            let r = pocket::empty(ui, area, g::LIBRARY_MUSIC, l("Allow access to the music on this phone", "Zezwól na dostęp do muzyki w telefonie"), l("Allow", "Zezwól"));
            self.hits.add(r, Hit::Allow);
            return;
        }
        if self.raise < 1.0 {
            let mut rest = area;
            let items = [(l("Songs", "Utwory"), g::MUSIC_NOTE), (l("Albums", "Albumy"), g::ALBUM), (l("Artists", "Wykonawcy"), g::ARTIST), (l("Playlists", "Listy"), g::QUEUE_MUSIC), ("Online", g::PUBLIC)];
            let tabs = ui::nav_bar(ui, &mut rest, &items[..4 + self.online as usize], self.tab);
            let bar = self.now().is_some();
            let start = ui.scene.cmds.len();
            self.paint_library(ui, rest, if bar { 84.0 } else { 14.0 } * s);
            self.slide.apply(ui, start);
            if self.glass && self.raise > 0.0 {
                // The player has no ground of its own: this one makes way.
                ui.scene.fade_from(start, (1.0 - self.raise * 1.6).max(0.0));
            }
            for (i, r) in tabs.into_iter().enumerate() {
                self.hits.add(r, Hit::Tab(i));
            }
            if bar {
                self.paint_bar(ui, Rect::new(rest.x + 10.0 * s, rest.bottom() - 70.0 * s, rest.w - 20.0 * s, 62.0 * s));
            }
        }
        if self.raise > 0.0 {
            let mut mine = self.big.as_ref().filter(|_| !self.glass).map(|b| b.3.clone()).unwrap_or_else(|| ui.theme.clone());
            if let (k @ ..1.0, Some((_, old, _)), false, true) = (self.turned(), &self.before, self.glass, self.big.is_some()) {
                mine = Theme::from_seed(old.mix(mine.roles.primary, k), leafy_core::color::Mode::Dark, leafy_core::color::Variant::TonalSpot);
            }
            mine.glass_alpha = ui.theme.glass_alpha;
            let start = ui.scene.cmds.len();
            {
                let mut ui = Ui { theme: &mine, text: &mut *ui.text, quads: &mut *ui.quads, scene: &mut *ui.scene, scale: ui.scale, hover: ui.hover, pressed: ui.pressed, fx: &mut *ui.fx };
                self.paint_full(&mut ui, area);
            }
            let h = ui.scene.size.1;
            let down = (1.0 - self.raise) * h + self.pull;
            if down > 0.5 {
                ui.scene.transform_from(start, (0.0, 0.0), 1.0, 0.0, down);
            }
        }
        if let Some((_, line)) = &mut self.naming {
            let whole = Rect::new(0.0, 0.0, ui.scene.size.0, ui.scene.size.1);
            ui.scene.push_frost(1.0);
            ui.scene.push_solid(whole, 0.0, Color::BLACK.with_alpha(0.28));
            self.hits.clear();
            self.hits.add(whole, Hit::Back);
            let card = Rect::new(area.x + 16.0 * s, area.bottom() - 150.0 * s, area.w - 32.0 * s, 134.0 * s);
            let c = ui.theme.roles.container;
            ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(26.0) * s), c);
            let f = Rect::new(card.x + 14.0 * s, card.y + 14.0 * s, card.w - 28.0 * s, 52.0 * s);
            line.paint(ui, "name", f);
            self.hits.add(f, Hit::Field);
            let b = Rect::new(card.right() - 134.0 * s, card.bottom() - 56.0 * s, 120.0 * s, 44.0 * s);
            ui::pill_button(ui, "named", b, None, l("Save", "Zapisz"), true);
            self.hits.add(b, Hit::Named);
        }
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, area: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => self.ask = None,
                Answer::This(t) => {
                    self.ask = None;
                    self.answer(t);
                }
            }
            return;
        }
        if let (Some(Hit::Seek(r)), Ev::Move(x, _)) = (self.pressed.clone(), ev) {
            self.seeking = Some(leafy_shell::music::progress_pick(r, *x));
            return;
        }
        if let (true, Ev::Down { x, y, .. }) = (self.tapping.is_some() && self.ask.is_none(), ev) {
            if self.hits.at(*x, *y) == Some(Hit::Beat) {
                return self.beat();
            }
        }
        if self.full && self.naming.is_none() {
            if self.page == Full::Queue && self.queue_scroll.event(cx, ev) {
                return;
            }
            if let (Some(from), Ev::Move(_, y)) = (self.pulled, ev) {
                if self.page == Full::Lyrics {
                    self.words.scroll(from - y);
                    if (from - y).abs() > 2.0 {
                        self.pressed = None;
                    }
                    self.pulled = Some(*y);
                } else if self.page == Full::Cover {
                    self.pull = (y - from - 12.0 * cx.scale).max(0.0);
                }
                return;
            }
        } else if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button } if *button == BTN_RIGHT => match self.hits.at(*x, *y) {
                Some(Hit::Song(i)) => self.act(Hit::Menu(i)),
                Some(Hit::Jump(i)) => {
                    sys::part("drop", &i.to_string());
                    self.queue.clear();
                }
                Some(Hit::Open(List::Own(n))) => self.ask = Some(Ask::new(n.clone(), "", vec![(g::DELETE, l("Delete the playlist", "Usuń listę").into(), Act::Forget(n))])),
                _ => {}
            },
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                self.pulled = self.full.then_some(*y);
                if !self.full && self.open.is_none() && self.tab == 0 {
                    self.search.press(cx, *x, *y);
                }
                if !self.full && self.open.is_none() && self.tab == 4 {
                    if self.source == 2 && self.server.is_empty() {
                        self.join.iter_mut().for_each(|f| drop(f.press(cx, *x, *y)));
                    } else {
                        self.seek.press(cx, *x, *y);
                    }
                }
                if let Some((_, line)) = &mut self.naming {
                    line.press(cx, *x, *y);
                }
                match self.pressed.clone() {
                    Some(Hit::Field) => cx.cursor = Cursor::Text,
                    Some(Hit::Seek(r)) => self.seeking = Some(leafy_shell::music::progress_pick(r, *x)),
                    _ => {}
                }
            }
            Ev::Move(x, y) if self.hits.at(*x, *y) == Some(Hit::Field) => cx.cursor = Cursor::Text,
            Ev::Up { x, y, button: BTN_LEFT } => {
                self.pulled = None;
                let was = self.pressed.take();
                if let Some(k) = self.seeking.take() {
                    if let Some(st) = &mut self.state {
                        let len = st.len.max(1);
                        st.pos = (k * len as f32) as i64;
                        self.heard = Instant::now();
                        sys::part("seek", &st.pos.to_string());
                    }
                    return;
                }
                let pull = std::mem::take(&mut self.pull);
                if pull > 0.0 {
                    if pull > area.h * 0.14 {
                        self.raise = 1.0 - pull / area.h;
                        self.full = false;
                    }
                    return;
                }
                if !self.full && self.scroll.dragged() || self.full && self.page == Full::Queue && self.queue_scroll.dragged() {
                    return;
                }
                if was == Some(Hit::Words) && self.page == Full::Lyrics {
                    if let Some(t) = self.words.line_at(*x, *y).and_then(|i| self.words.start_of(i)) {
                        sys::part("seek", &((t * 1000.0) as i64).to_string());
                    }
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Leave => {
                self.pulled = None;
                self.pull = 0.0;
                self.seeking = None;
            }
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if k.sym == sym::RETURN && self.naming.is_some() => self.act(Hit::Named),
            Ev::Key(k) if self.tab == 4 && self.open.is_none() && self.naming.is_none() && !self.full => {
                let enter = matches!(k.sym, sym::RETURN | sym::KP_ENTER);
                if self.source == 2 && self.server.is_empty() {
                    let Some(i) = self.join.iter().position(|f| f.focused) else { return };
                    if enter && i == 2 {
                        self.act(Hit::Join);
                    } else if enter {
                        self.join[i].focused = false;
                        self.join[i + 1].focused = true;
                    } else {
                        self.join[i].key(cx, k);
                    }
                } else if enter {
                    self.look();
                    self.seek.focused = false;
                    sys::call_bool("setKeyboard", false);
                } else if self.seek.key(cx, k) {
                    self.typed = Some(Instant::now());
                }
            }
            Ev::Key(k) => {
                if let Some((_, line)) = &mut self.naming {
                    line.key(cx, k);
                } else if self.tab == 0 && self.open.is_none() && self.search.key(cx, k) {
                    self.scroll.at = 0.0;
                    self.filter();
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        let going = self.state.is_some_and(|s| s.playing);
        self.slide.moving()
            || self.full && self.turned() < 1.0
            || self.ask.as_ref().is_some_and(Ask::moving)
            || self.raise != self.full as u8 as f32 && self.now().is_some()
            || self.full && (going || self.amp > 0.01 || self.words.is_moving())
    }
    fn wakeup(&self) -> Option<Duration> {
        let busy = self.covers.busy() || self.big_later.busy() || self.words_later.busy() || self.find.busy() || self.fetch.busy() || self.joining.busy() || self.typed.is_some();
        Some(Duration::from_millis(if busy { 50 } else if self.state.is_some_and(|s| s.playing) { 500 } else { 30_000 }))
    }
    fn poll(&mut self) -> bool {
        let mut any = self.covers.poll();
        if self.typed.is_some_and(|t| t.elapsed().as_millis() > 700) && !self.find.busy() {
            self.look();
            any = true;
        }
        if let Some((n, v)) = self.find.take() {
            if n == self.source {
                match v {
                    Ok(t) => self.found(&t),
                    Err(e) => {
                        self.found("");
                        self.trouble = e;
                    }
                }
            } else {
                self.look();
            }
            any = true;
        }
        if let Some((_, v)) = self.fetch.take() {
            match v {
                Ok(t) => {
                    t.lines().filter_map(Song::read).collect::<Vec<_>>().into_iter().for_each(|s| drop(self.absorb(s)));
                    self.filter();
                }
                Err(e) => self.trouble = e,
            }
            any = true;
        }
        if let Some(v) = self.joining.take() {
            match v {
                Ok(t) => {
                    self.server = t.trim().into();
                    self.join[2].edit.set("");
                    self.look();
                }
                Err(e) => self.trouble = e,
            }
            any = true;
        }
        if let Some((id, d)) = self.big_later.take() {
            self.before = self.big.take().map(|o| (o.2, o.3.roles.primary, Instant::now()));
            self.big = d.map(|(big, soft, theme)| (id, Arc::new(big), Arc::new(soft), theme));
            any = true;
        }
        if let Some((id, t)) = self.words_later.take() {
            if id == self.words_of {
                self.words.set(Lyrics::parse(&t));
            }
            any = true;
        }
        if let Some((id, how, words)) = self.worded.take() {
            self.ask = None;
            self.worded(id, how, words);
            any = true;
        }
        if let Some((id, t)) = self.found_covers.take() {
            let rows: Vec<(char, String, Act)> = t.lines().filter_map(|l| l.split_once('\t')).map(|(url, name)| (g::ALBUM, name.to_string(), Act::WebCover(id, url.into()))).collect();
            if rows.is_empty() {
                self.say(l("No covers found", "Nie ma okładek"), "");
            } else {
                self.ask = Some(Ask::new(l("Cover from the internet", "Okładka z internetu"), l("From which album?", "Z którego albumu?"), rows));
            }
            any = true;
        }
        if let Some((id, path)) = self.web_cover.take() {
            self.ask = None;
            if path.is_empty() {
                self.say(l("Not saved", "Nie zapisano"), "");
            } else {
                self.new_cover(id, path);
            }
            any = true;
        }
        if let Some(v) = self.saving.take() {
            if let Err(e) = v {
                self.say(l("Not saved", "Nie zapisano"), &e);
            }
            any = true;
        }
        let going = self.state.is_some_and(|s| s.playing);
        if going && self.seeking.is_none() && self.heard.elapsed().as_millis() > 900 {
            self.sync();
            any = true;
        }
        any || going
    }
    fn told(&mut self, what: &str) {
        match what.split('\n').next().unwrap_or("") {
            "allowed" => {
                self.ready = !sys::part("may", "").is_empty();
                self.load();
                self.sync();
            }
            "library" => self.load(),
            // The file has a new cover or names now.
            "changed" => {
                self.covers = Covers::new();
                self.big_wanted = 0;
                self.words_of = 0;
                self.load();
            }
            "refused" => self.say(l("Not saved", "Nie zapisano"), what.split_once('\n').map_or("", |x| x.1)),
            "cover" => {
                let mut f = what.split('\n').skip(1);
                if let (Some(id), Some(path)) = (f.next().and_then(|v| v.parse().ok()), f.next()) {
                    self.new_cover(id, path.into());
                }
            }
            "loved" => {
                self.loves();
                self.save();
                self.filter();
            }
            "net" => {
                let f: Vec<&str> = what.split('\n').nth(1).unwrap_or("").split('\t').collect();
                if let (Some(id), Some(t)) = (f.first().and_then(|v| v.parse().ok()), f.get(1)) {
                    match *t {
                        "done" => drop(self.loads.insert(id, l("saved", "zapisane").into())),
                        t if t.starts_with('!') => drop(self.loads.insert(id, t.into())),
                        t => drop(self.loads.insert(id, format!("{t}%"))),
                    }
                }
            }
            "open" => self.full = true,
            _ => {
                self.queue.clear();
                self.sync();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_at_lines_become_times_at_words() {
        let t = guessed("[00:01.00]Hello my world\n[00:03.00]Again\n").unwrap();
        let l = Lyrics::parse(&t);
        assert!(l.word_synced);
        assert_eq!(l.lines[0].words.len(), 3);
        assert!(guessed("only text").is_none());
    }

    #[test]
    fn every_word_waits_for_its_tap() {
        let mut t = Tapping::new(1, "one two\n\nthree", false).unwrap();
        for (i, at) in [(0, 1.0), (1, 1.5), (2, 4.0)] {
            assert_eq!(t.next(), [Some((0, 0)), Some((0, 1)), Some((1, 0))][i]);
            t.at.push(at);
        }
        assert_eq!(t.next(), None);
        assert_eq!(t.lrc(), "[00:01.000]<00:01.000>one <00:01.500>two\n[00:04.000]<00:04.000>three\n");
    }

    #[test]
    fn words_out_of_ttml() {
        let t = r#"<tt><body dur="1"><p begin="27.395" end="28.960"><span begin="27.395" end="27.549">I</span> <span begin="1:07.5" end="1:08.000">be</span><span begin="1:08" end="1:09">en</span></p></body></tt>"#;
        let l = from_ttml(t);
        assert_eq!(l, "[00:27.395]<00:27.395>I <01:07.500>be<01:08.000>en<01:09.000>\n");
        assert!(Lyrics::parse(&l).word_synced);
    }
}
