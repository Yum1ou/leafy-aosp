//! LeafyAOSP's root service. It sleeps until something happens: a setting
//! changes, another app comes to the front, the screen is locked.
//!
//! `leafyd` runs it, `leafyd early` is for before Android starts,
//! `leafyd fonts` only gets the fonts ready, `leafyd undo` puts back everything it changed.

mod glyph;
mod keep;
mod lamp;
mod apply;
mod auto;
mod block;
mod dac;
mod procs;
mod sys;
mod tidy;
mod touch;

use leafy_schema::Values;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use sys::{ask, is_package, log, read, run, Before, HOME};

/// Where the Settings app keeps the values, and leaves a word of what to do.
const FILES: &str = "/data/user_de/0/org.leafy.settings/files";

#[derive(Debug, PartialEq)]
enum Ev {
    /// Something was written in the Settings app's folder.
    Settings,
    Installed,
    /// An app's process: its number and its name.
    Born(u32, String),
    Front(String),
    Locked(bool),
    Screen(bool),
    Saver(bool),
    Swipe,
    Fetched,
    Plug(bool),
    Battery(u32),
    /// An automation's hour has come.
    Tick,
    Speed(String),
    /// Locked for as long as the user allows.
    Restart,
}

/// The settings, never through a link: the folder belongs to an app.
fn values() -> Option<Values> {
    let open = |name: &str| std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(format!("{FILES}/{name}"));
    let text = std::io::read_to_string(open("leafy.conf").ok()?).ok()?;
    let _ = sys::save(std::path::Path::new(&format!("{HOME}/leafy.conf")), &text);
    Some(Values::parse(&text))
}

/// The app and Android's own page of the battery read it there.
fn battery() {
    if let Some(h) = apply::battery_health() {
        tell_app("battery", &h.to_string());
    }
}

/// A file for the Settings app, whole or not at all.
fn tell_app(name: &str, text: &str) {
    let new = format!("{FILES}/{name}.new");
    if std::fs::write(&new, text).is_ok() {
        let _ = std::fs::rename(&new, format!("{FILES}/{name}"));
    }
}

fn lists() {
    tell_app("modules.tsv", &apply::module_list());
    tell_app("vector.tsv", &apply::vector_list());
}

/// The looks the user saved, for service.sh to bring back; the apps' things are in `keep`.
fn looks() {
    let to = std::path::Path::new(HOME).join("keep/settings");
    let _ = std::fs::create_dir_all(&to);
    let from = std::path::Path::new(FILES);
    let copy = |a: std::path::PathBuf, b: std::path::PathBuf| {
        // Never through a link: the folder belongs to an app.
        if let (Ok(mut a), Ok(mut b)) = (std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(a), std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(b)) {
            let _ = std::io::copy(&mut a, &mut b);
        }
    };
    // The picture under the wallpaper's effect, only when it is another one.
    let size = |d: &std::path::Path| std::fs::symlink_metadata(d.join("wall.img")).ok().map(|m| (m.len(), m.modified().ok()));
    let (new, old) = (size(from), size(&to));
    if new.is_some_and(|n| old.is_none_or(|o| o.0 != n.0 || o.1 < n.1)) {
        copy(from.join("wall.img"), to.join("wall.img"));
    }
    for f in ["looks.tsv", "look", "secrets"] {
        if from.join(f).is_file() {
            copy(from.join(f), to.join(f));
        }
    }
    for d in ["looks", "outputs"] {
        let _ = std::fs::create_dir_all(to.join(d));
        let Ok(all) = std::fs::read_dir(from.join(d)) else { continue };
        let names: Vec<_> = all.flatten().map(|f| f.file_name()).collect();
        for old in std::fs::read_dir(to.join(d)).into_iter().flatten().flatten().filter(|f| !names.contains(&f.file_name())) {
            let _ = std::fs::remove_file(old.path());
        }
        names.iter().for_each(|n| copy(from.join(d).join(n), to.join(d).join(n)));
    }
}

/// The copy from the last time, for before the user's storage is there.
fn last_values() -> Values {
    Values::parse(&read(&format!("{HOME}/leafy.conf")).unwrap_or_default())
}

/// What a line of the event log means.
fn event(line: &str) -> Option<Ev> {
    let (tag, rest) = line.split_once('(')?;
    let body = rest.split_once("): ")?.1.trim();
    let p: Vec<&str> = body.trim_matches(['[', ']']).split(',').collect();
    match tag.strip_prefix("I/")?.trim() {
        "wm_set_resumed_activity" => Some(Ev::Front(p.get(1)?.split('/').next()?.to_string())),
        "am_proc_start" => Some(Ev::Born(p.get(1)?.parse().ok()?, p.get(3)?.split(':').next()?.to_string())),
        "wm_set_keyguard_shown" if p.first() == Some(&"0") => Some(Ev::Locked(p.get(1)? == &"1" && p.get(3)? != &"1")),
        "screen_toggled" => Some(Ev::Screen(p.first()? == &"1")),
        "battery_status" => Some(Ev::Plug(p.get(3)? != &"0")),
        "battery_level" => Some(Ev::Battery(p.first()?.parse().ok()?)),
        "battery_saver_mode" => Some(Ev::Saver(p.get(2)? == &"1" || p.get(3)? == &"1")),
        _ => None,
    }
}

fn watch_log(tell: Sender<Ev>) {
    std::thread::spawn(move || loop {
        let tags = ["wm_set_resumed_activity:I", "wm_set_keyguard_shown:I", "screen_toggled:I", "battery_saver_mode:I", "battery_status:I", "battery_level:I", "am_proc_start:I", "*:S"];
        // From now on: `-T 1` starts at the newest line.
        let child = Command::new("logcat").args(["-b", "events", "-v", "brief", "-T", "1"]).args(tags).stdin(Stdio::null()).stdout(Stdio::piped()).spawn();
        if let Ok(mut c) = child {
            for line in BufReader::new(c.stdout.take().unwrap()).lines().map_while(Result::ok) {
                if let Some(ev) = event(&line) {
                    if tell.send(ev).is_err() {
                        return;
                    }
                }
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        std::thread::sleep(Duration::from_secs(5));
    });
}

/// Tell when files are written in the two folders.
fn watch_files(tell: Sender<Ev>) {
    std::thread::spawn(move || loop {
        // SAFETY: plain system calls with strings that end with a zero.
        let (fd, own) = unsafe {
            let fd = libc::inotify_init1(libc::IN_CLOEXEC);
            let own = libc::inotify_add_watch(fd, c"/data/user_de/0/org.leafy.settings/files".as_ptr(), libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_DELETE_SELF);
            libc::inotify_add_watch(fd, c"/data/app".as_ptr(), libc::IN_CREATE | libc::IN_MOVED_TO);
            // The system's own apps come and go without a file there, only with their data.
            libc::inotify_add_watch(fd, c"/data/user_de/0".as_ptr(), libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_TO);
            (fd, own)
        };
        if own >= 0 {
            let _ = tell.send(Ev::Settings);
        }
        let mut buf = [0u8; 4096];
        loop {
            // SAFETY: at most `buf.len()` bytes are written to `buf`.
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n < 16 {
                break;
            }
            let wd = i32::from_ne_bytes(buf[..4].try_into().unwrap());
            let mask = u32::from_ne_bytes(buf[4..8].try_into().unwrap());
            if tell.send(if wd == own { Ev::Settings } else { Ev::Installed }).is_err() {
                return;
            }
            // The app was taken out, or was not there yet: look again.
            if own < 0 || mask & (libc::IN_DELETE_SELF | libc::IN_IGNORED) != 0 {
                break;
            }
        }
        // SAFETY: `fd` is ours and is not used again.
        unsafe { libc::close(fd) };
        std::thread::sleep(Duration::from_secs(3));
    });
}

/// A clock that goes on, and wakes the phone, while it sleeps.
struct Alarm(i32);

impl Alarm {
    fn new(tell: Sender<Ev>, make: fn() -> Ev) -> Alarm {
        // SAFETY: a plain system call.
        let fd = unsafe { libc::timerfd_create(libc::CLOCK_BOOTTIME_ALARM, libc::TFD_CLOEXEC) };
        std::thread::spawn(move || {
            let mut n = [0u8; 8];
            // SAFETY: eight bytes are read into eight.
            while unsafe { libc::read(fd, n.as_mut_ptr().cast(), 8) } == 8 {
                if tell.send(make()).is_err() {
                    return;
                }
            }
        });
        Alarm(fd)
    }

    /// In so many seconds; 0 switches it off.
    fn set(&self, secs: u64) {
        // SAFETY: zeroed is a valid value, the pointers live through the call.
        unsafe {
            let mut t: libc::itimerspec = std::mem::zeroed();
            t.it_value.tv_sec = secs as _;
            libc::timerfd_settime(self.0, 0, &t, std::ptr::null_mut());
        }
    }
}

struct Daemon {
    v: Values,
    /// Kept through restarts, and until the next one.
    lasting: Before,
    until_boot: Before,
    tell: Sender<Ev>,
    alarm: Alarm,
    clock: Alarm,
    auto: auto::Auto,
    /// The profile an automation chose, until the settings or another one say otherwise.
    asked: Option<String>,
    front: String,
    saving: bool,
    locked: bool,
    games: HashMap<String, bool>,
    /// Apps to stop, and when.
    leaving: BTreeMap<String, Instant>,
    /// When the dark screen has lasted long enough to tidy up.
    tidy: Option<Instant>,
    dac: Option<Sender<dac::Wish>>,
    fetching: bool,
    lamp: lamp::Lamp,
}

/// An app that was left gets this long: a glance at a message is no reason
/// to start it all over.
const LEAVE: Duration = Duration::from_secs(60);

impl Daemon {
    fn frozen(&self, app: &str) -> bool {
        is_package(app) && self.v.list("freeze.apps").any(|a| a == app)
    }

    /// The app declares itself a game.
    fn is_game(&mut self, app: &str) -> bool {
        if !is_package(app) {
            return false;
        }
        *self.games.entry(app.to_string()).or_insert_with(|| ask("cmd", &["game", "list-modes", app]).is_some_and(|s| s.contains("available modes") || s.contains("current mode")))
    }

    fn speed(&mut self) {
        let front = self.front.clone();
        let mode = if self.saving && self.v.on("saver.slow") {
            "save"
        } else if self.v.on("perf.game") && self.is_game(&front) {
            "fast"
        } else {
            self.asked.as_deref().unwrap_or(self.v.get("perf.mode"))
        }
        .to_string();
        apply::cpu(&mode, &mut self.until_boot);
    }

    fn arm(&self) {
        let hours: u64 = self.v.get("lock.auto_restart").parse().unwrap_or(0);
        self.alarm.set(if self.locked { hours * 3600 } else { 0 });
    }

    fn block(&mut self) {
        block::apply(&self.v);
        if !self.fetching && block::due(&self.v) {
            self.fetching = true;
            let (v, tell) = (self.v.clone(), self.tell.clone());
            std::thread::spawn(move || {
                block::refresh(&v);
                let _ = tell.send(Ev::Fetched);
            });
        }
    }

    /// Do what the changed settings ask for; everything when it starts.
    fn settings(&mut self, new: Values, all: bool) {
        let old = std::mem::replace(&mut self.v, new);
        let v = self.v.clone();
        let changed = |starts: &[&str]| all || leafy_schema::pages().iter().flat_map(|p| p.settings()).any(|s| starts.iter().any(|p| s.key.starts_with(p)) && old.get(s.key) != v.get(s.key));
        if changed(&["color.", "anim.", "bar.", "saver."]) {
            apply::look(&v, &mut self.lasting, self.saving);
        }
        if changed(&["font."]) {
            apply::fonts(&v);
        }
        if changed(&["look.boot"]) {
            apply::boot(&v, !all);
        }
        if changed(&["net.blocked"]) {
            apply::offline(old.list("net.blocked"), &v);
        }
        if changed(&["fake.files"]) {
            // What runs now still sees everything.
            let was: Vec<&str> = old.list("fake.files").collect();
            for a in v.list("fake.files").filter(|a| !was.contains(a)).chain(was.iter().copied().filter(|a| !v.list("fake.files").any(|b| b == *a))) {
                apply::app("stop", a);
            }
        }
        if changed(&["net."]) {
            apply::net(&v, &mut self.lasting);
            if !all {
                apply::radio(&v, &mut self.lasting, self.saving);
            }
        }
        if changed(&["fake.senses"]) {
            apply::senses(&old, &v);
        }
        if changed(&["apps.clip"]) {
            apply::copied(&v, all);
        }
        if changed(&["perf.tune"]) {
            apply::kernel(&v, &mut self.until_boot);
        }
        if changed(&["perf.ram_plus"]) {
            apply::ram_plus(&v);
        }
        if changed(&["perf.", "saver.slow"]) {
            self.asked = None;
            self.speed();
        }
        if changed(&["root.shizuku"]) {
            apply::shizuku(&v);
        }
        if !all && changed(&["idle.rare", "idle.keep"]) {
            tidy::wake(&v);
        }
        if changed(&["sound."]) {
            use dac::Wish;
            let want = v.on("sound.eq") && v.on("sound.dac");
            // Never touched unless it was asked for once.
            if want || self.dac.is_some() || std::path::Path::new(&format!("{HOME}/dac-before")).exists() {
                let to = self.dac.get_or_insert_with(|| {
                    dac::serve(|now| {
                        tell_app("dac", now);
                        run("content", &["call", "--uri", "content://org.leafy.settings", "--method", "changed"]);
                    })
                });
                let _ = to.send(if want { Wish::Curve(dac::curve(v.get("sound.bands"), v.number("sound.bass"), v.number("sound.clear"))) } else { Wish::Off });
            }
        }
        if changed(&["idle.doze"]) {
            // Off in Androids built without Google, though all of it is there.
            run("dumpsys", &["deviceidle", if v.on("idle.doze") { "enable" } else { "disable" }]);
        }
        if changed(&["apps.glass", "apps.font"]) {
            apply::guests(&v, &old, all);
        }
        if changed(&["apps.", "freeze.cached"]) {
            apply::apps(&v, &mut self.lasting);
        }
        if changed(&["root."]) {
            apply::modules(&v);
        }
        if changed(&["block."]) {
            self.block();
        }
        if changed(&["gesture.three"]) {
            touch::watch(v.get("gesture.three") != "none", self.tell.clone(), || Ev::Swipe);
        }
        if changed(&["glyph."]) && self.lamp.glyph.is_some() {
            // The ROM's own rests; other apps still reach the lights through it.
            self.lasting.setting("secure", "glyph_enable", v.on("glyph.own").then_some("0"));
            self.lamp.say(glyph::Say::Look(glyph::Look::of(&v)));
        }
        if changed(&["auto."]) {
            self.auto.set(v.get("auto.rules"));
            self.clock.set(self.auto.next());
            self.auto.wifi();
        }
        if changed(&["lock.auto_restart"]) {
            self.arm();
        }
        if changed(&["freeze.apps"]) {
            let now = Instant::now();
            self.leaving = v.list("freeze.apps").filter(|a| is_package(a) && *a != self.front).map(|a| (a.to_string(), now)).collect();
        }
    }

    /// What Android's interface heard: the file `heard`.
    fn heard(&mut self) {
        let path = format!("{FILES}/heard");
        let Ok(text) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&path).and_then(std::io::read_to_string) else { return };
        let _ = std::fs::remove_file(&path);
        match text.trim() {
            "wifi" => self.auto.wifi(),
            w @ ("buds" | "nobuds") => self.auto.happened(w, ""),
            other => match other.split_once(' ').map(|(w, n)| (w, n.parse())) {
                Some(("glyph", Ok(n))) => self.lamp.say(glyph::Say::Torch(n)),
                Some(("torch", Ok(n))) => self.lamp.torch(n),
                _ => {}
            },
        }
    }

    /// A button pressed in the Settings app: its name in the file `do`.
    fn button(&self) {
        let path = format!("{FILES}/do");
        let Ok(text) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&path).and_then(std::io::read_to_string) else { return };
        let _ = std::fs::remove_file(&path);
        match text.trim() {
            "do.restart_ui" => {
                run("pkill", &["-f", "com.android.systemui"]);
            }
            "do.reboot" => {
                run("svc", &["power", "reboot"]);
            }
            "do.root" => apply::manager(),
            "do.developer" => {
                run("settings", &["put", "global", "development_settings_enabled", "1"]);
            }
            "do.battery" => {
                battery();
            }
            "do.tidy" => {
                let v = self.v.clone();
                std::thread::spawn(move || tidy::tidy(&v, true));
            }
            "do.modules" => {
                lists();
            }
            "do.module_install" => {
                std::thread::spawn(|| {
                    tell_app("module.log", &apply::module_install(&format!("{FILES}/module.zip")));
                    let _ = std::fs::remove_file(format!("{FILES}/module.zip"));
                    lists();
                });
            }
            other => match other.split(' ').collect::<Vec<_>>()[..] {
                ["update", hash] => {
                    let hash = hash.to_string();
                    std::thread::spawn(move || apply::update(FILES, &hash));
                }
                ["app", what, id] => apply::app(what, id),
                ["module", on @ ("on" | "off"), id] => apply::module(id, on == "on"),
                ["module", drop @ ("drop" | "keep"), id] => {
                    apply::module_drop(id, drop == "drop");
                    lists();
                }
                ["xposed", on @ ("on" | "off"), id] => {
                    apply::vector(&["modules", if on == "on" { "enable" } else { "disable" }, id]);
                    lists();
                }
                // The module on, for these apps.
                ["scope", id, apps] => {
                    apply::scope(id, apps);
                    lists();
                }
                _ => log(&format!("unknown button: {other}")),
            },
        }
    }

    fn event(&mut self, ev: Ev) {
        match ev {
            Ev::Settings => {
                self.button();
                self.heard();
                if let Some(new) = values().filter(|n| *n != self.v) {
                    self.settings(new, false);
                }
            }
            Ev::Installed => {
                self.games.clear();
                // The files come first, the package is known a moment later.
                std::thread::sleep(Duration::from_secs(2));
                apply::apps(&self.v, &mut self.lasting);
                apply::shizuku(&self.v);
            }
            Ev::Born(pid, app) => {
                if self.v.list("fake.files").any(|a| a == app) {
                    apply::own_files(pid, &app);
                }
            }
            Ev::Front(app) if app != self.front => {
                self.auto.happened("close", &self.front);
                self.auto.happened("open", &app);
                self.leaving.remove(&app);
                let left = std::mem::replace(&mut self.front, app);
                if self.frozen(&left) {
                    self.leaving.insert(left, Instant::now() + LEAVE);
                }
                self.speed();
                procs::shown(self.front == procs::APP);
            }
            Ev::Front(_) => {}
            Ev::Locked(on) => {
                if on != self.locked {
                    self.locked = on;
                    if on {
                        std::thread::spawn(|| {
                            looks();
                            keep::round(false);
                        });
                    }
                    self.auto.happened(if on { "lock" } else { "unlock" }, "");
                    self.arm();
                }
            }
            Ev::Screen(on) => {
                procs::shown(on && self.front == procs::APP);
                // The clock may have been set, or the time zone changed.
                self.clock.set(self.auto.next());
                self.tidy = (!on).then(|| Instant::now() + tidy::AFTER);
                if !on {
                    if block::due(&self.v) {
                        self.block();
                    }
                }
            }
            Ev::Saver(on) => {
                if on && !self.saving {
                    self.auto.happened("saver", "");
                }
                self.saving = on;
                apply::look(&self.v, &mut self.lasting, on);
                self.speed();
            }
            Ev::Swipe => {
                let _ = match self.v.get("gesture.three") {
                    "shot" => run("input", &["keyevent", "120"]),
                    "shade" => run("cmd", &["statusbar", "expand-notifications"]),
                    _ => false,
                };
            }
            Ev::Plug(on) => self.auto.plug(on),
            Ev::Battery(n) => self.auto.battery(n),
            Ev::Speed(s) => {
                self.asked = Some(s);
                self.speed();
            }
            Ev::Tick => {
                self.auto.tick();
                self.clock.set(self.auto.next());
            }
            Ev::Fetched => {
                self.fetching = false;
                block::apply(&self.v);
            }
            Ev::Restart => {
                // Never unlocked since the start: it is in that state already,
                // and restarting again would never end.
                let open = ask("getprop", &["sys.user.0.ce_available"]).as_deref() == Some("true");
                let calling = ask("dumpsys", &["telephony.registry"]).is_some_and(|d| d.lines().any(|l| matches!(l.trim(), "mCallState=1" | "mCallState=2")));
                if self.locked && open && !calling {
                    log("not unlocked for long: restarting");
                    run("svc", &["power", "reboot"]);
                } else if self.locked && open {
                    self.alarm.set(600);
                }
            }
        }
    }

    /// Stop what was left long enough ago.
    fn stop_left(&mut self) {
        let now = Instant::now();
        if self.tidy.is_some_and(|at| at <= now) {
            self.tidy = None;
            tidy::tidy(&self.v, false);
        }
        let due: Vec<String> = self.leaving.iter().filter(|(_, at)| **at <= now).map(|(a, _)| a.clone()).collect();
        for app in due {
            self.leaving.remove(&app);
            if app != self.front {
                run("am", &["force-stop", "--user", "0", &app]);
            }
        }
    }
}

fn main() {
    // SAFETY: a plain system call. Root's files are for others to read at most.
    unsafe { libc::umask(0o022) };
    let _ = std::fs::create_dir_all(HOME);
    let lasting = format!("{HOME}/before");
    // /dev is empty after every start, as are the things this one is for.
    let until_boot = "/dev/.leafyd-before";
    match std::env::args().nth(1).as_deref() {
        Some("say") => {
            let text: Vec<String> = std::env::args().skip(2).collect();
            sys::say("LeafyAOSP", &text.join(" "));
            return;
        }
        Some("early") => return apply::early(&last_values()),
        // While it is being installed: then they are there at the first start.
        Some("fonts") => {
            let v = last_values();
            apply::boot(&v, false);
            return apply::fonts(&v);
        }
        Some("undo") => {
            Before::load(&lasting).undo();
            tidy::wake(&Values::parse("idle.rare = false"));
            apply::copied(&Values::parse("apps.clip = phone"), false);
            run("device_config", &["delete", "package_manager_service", "MinInstallableTargetSdk__install_block_enabled"]);
            return Before::load(until_boot).undo();
        }
        Some(other) => {
            eprintln!("leafyd [early|fonts|undo], not {other}");
            std::process::exit(2);
        }
        None => {}
    }
    while ask("getprop", &["sys.boot_completed"]).as_deref() != Some("1") {
        std::thread::sleep(Duration::from_secs(1));
    }
    // One at a time: the last one may still be leaving.
    let alone = std::fs::File::create("/dev/.leafyd-lock");
    let free = alone.as_ref().map_or(true, |f| {
        use std::os::fd::AsRawFd;
        // SAFETY: a plain system call on a file that stays open.
        (0..20).any(|_| unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 || { std::thread::sleep(Duration::from_millis(500)); false })
    });
    if !free {
        return log("already here");
    }
    // Whatever Android threw away comes back with the first unlocking.
    std::thread::spawn(|| {
        while ask("getprop", &["sys.user.0.ce_available"]).as_deref() != Some("true") {
            std::thread::sleep(Duration::from_secs(5));
        }
        std::thread::sleep(Duration::from_secs(2));
        keep::round(true);
    });
    let (tell, events) = channel();
    let mut d = Daemon {
        v: Values::default(),
        lasting: Before::load(lasting),
        until_boot: Before::load(until_boot),
        alarm: Alarm::new(tell.clone(), || Ev::Restart),
        clock: Alarm::new(tell.clone(), || Ev::Tick),
        auto: auto::Auto::new({
            let tell = tell.clone();
            move |s| drop(tell.send(Ev::Speed(s)))
        }),
        asked: None,
        tell: tell.clone(),
        front: String::new(),
        saving: ask("settings", &["get", "global", "low_power"]).as_deref() == Some("1"),
        locked: true,
        games: HashMap::new(),
        leaving: BTreeMap::new(),
        tidy: None,
        dac: None,
        fetching: false,
        lamp: lamp::Lamp::new(&std::env::var("LEAFY_LEDS").unwrap_or("/sys/class/leds".into())),
    };
    let _ = sys::save(std::path::Path::new(&format!("{FILES}/lamps")), &d.lamp.has());
    let first = values().unwrap_or_else(last_values);
    d.lamp.start(&first);
    d.settings(first, true);
    watch_log(tell.clone());
    watch_files(tell);
    battery();
    log("ready");
    loop {
        let ev = match d.leaving.values().chain(&d.tidy).min() {
            Some(at) => events.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match ev {
            Ok(ev) => d.event(ev),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        d.stop_left();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_the_event_log() {
        let e = |tag: &str, body: &str| event(&format!("I/{tag}( 4354): {body}"));
        assert_eq!(e("wm_set_resumed_activity", "[0,org.leafy.calc/org.leafy.app.MainActivity,resume - x]"), Some(Ev::Front("org.leafy.calc".into())));
        assert_eq!(e("screen_toggled", "0"), Some(Ev::Screen(false)));
        assert_eq!(e("battery_saver_mode", "[0,0,1,0,1,AB1,8]"), Some(Ev::Saver(true)));
        assert_eq!(e("wm_set_keyguard_shown", "[0,1,0,0,0,setKeyguardShown]"), Some(Ev::Locked(true)));
        assert_eq!(e("wm_set_keyguard_shown", "[0,1,0,1,0,keyguardGoingAway]"), Some(Ev::Locked(false)));
        assert_eq!(e("battery_status", "[3,2,1,0,Li-ion]"), Some(Ev::Plug(false)));
        assert_eq!(e("battery_level", "[42,3900,250]"), Some(Ev::Battery(42)));
        assert_eq!(e("other", "[1]"), None);
    }
}
