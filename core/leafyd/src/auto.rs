//! Automations of the settings page: notices that something happened and does
//! what was asked for it, with Android's own commands.

use crate::sys::{ask, is_package, run};
use leafy_schema::rules::{self, Rule};

pub struct Auto {
    /// Tells the service which profile to keep.
    speed: Box<dyn Fn(String)>,
    rules: Vec<Rule>,
    plugged: Option<bool>,
    level: Option<u32>,
    wifi: Option<bool>,
    /// The minute whose rules were done, counted from 1970.
    done: i64,
}

fn local(at: i64) -> libc::tm {
    // SAFETY: both live through the call; zeroed is a valid `tm`.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        let at = at as libc::time_t;
        libc::localtime_r(&at, &mut t);
        t
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Is `word` this minute? Monday is the lowest bit.
fn is_time(word: &str, t: &libc::tm) -> bool {
    let (m, days) = rules::time(word);
    m as i32 == t.tm_hour * 60 + t.tm_min && days >> ((t.tm_wday + 6) % 7) & 1 == 1
}

impl Auto {
    pub fn new(speed: impl Fn(String) + 'static) -> Auto {
        Auto { speed: Box::new(speed), rules: Vec::new(), plugged: None, level: None, wifi: None, done: 0 }
    }

    pub fn set(&mut self, text: &str) {
        self.rules = rules::read(text);
        // What was set to this very minute waits for tomorrow.
        self.done = now() / 60;
    }

    /// Seconds to the next hour of a rule; 0 when there is none.
    pub fn next(&self) -> u64 {
        let words: Vec<&str> = self.rules.iter().filter(|r| r.on && r.when == "time").map(|r| r.word.as_str()).collect();
        if words.is_empty() {
            return 0;
        }
        let now = now();
        let minute = now / 60;
        // Minute by minute, so that days on which clocks change are right too.
        (1..=8 * 24 * 60).map(|i| (minute + i) * 60).find(|at| words.iter().any(|w| is_time(w, &local(*at)))).map_or(0, |at| (at - now).max(1) as u64)
    }

    pub fn tick(&mut self) {
        let minute = now() / 60;
        if minute <= self.done {
            return;
        }
        self.done = minute;
        let t = local(minute * 60);
        self.fire("time", |w| is_time(w, &t));
    }

    pub fn happened(&self, when: &str, word: &str) {
        self.fire(when, |w| w.is_empty() || w == word);
    }

    pub fn plug(&mut self, on: bool) {
        if self.plugged.replace(on).is_some_and(|was| was != on) {
            self.fire(if on { "plug" } else { "unplug" }, |_| true);
        }
    }

    pub fn battery(&mut self, now: u32) {
        let Some(was) = self.level.replace(now) else { return };
        let at = |w: &str| w.parse::<u32>().unwrap_or(0);
        self.fire("low", |w| was > at(w) && now <= at(w));
        self.fire("high", |w| was < at(w) && now >= at(w));
    }

    pub fn wifi(&mut self) {
        let name = ask("cmd", &["wifi", "status"]).and_then(|s| s.lines().find_map(|l| Some(l.strip_prefix("Wifi is connected to \"")?.strip_suffix('"')?.to_string())));
        let on = name.is_some();
        if self.wifi.replace(on).is_some_and(|was| was != on) {
            match name {
                Some(n) => self.happened("wifi", &n),
                None => self.fire("nowifi", |_| true),
            }
        }
    }

    fn fire(&self, when: &str, fits: impl Fn(&str) -> bool) {
        for r in self.rules.iter().filter(|r| r.on && r.when == when && fits(&r.word)) {
            for (_, w) in r.todo.iter().filter(|t| t.0 == "speed") {
                (self.speed)(w.clone());
            }
            let todo = r.todo.clone();
            // Some of it takes seconds; the rest of the service must not wait.
            std::thread::spawn(move || todo.iter().for_each(|(id, w)| act(id, w)));
        }
    }
}

fn act(id: &str, word: &str) {
    let on = word == "on";
    let switch = |yes, no| if on { yes } else { no };
    let part = word.parse::<f32>().unwrap_or(50.0).clamp(0.0, 100.0) / 100.0;
    match id {
        "dnd" => run("cmd", &["notification", "set_dnd", switch("priority", "off")]),
        "dark" => run("cmd", &["uimode", "night", switch("yes", "no")]),
        "wifi" => run("cmd", &["wifi", "set-wifi-enabled", switch("enabled", "disabled")]),
        "bt" => run("cmd", &["bluetooth_manager", switch("enable", "disable")]),
        "data" => run("svc", &["data", switch("enable", "disable")]),
        "saver" => run("cmd", &["power", "set-mode", switch("1", "0")]),
        "turn" => run("settings", &["put", "system", "accelerometer_rotation", switch("1", "0")]),
        "bright" => {
            run("settings", &["put", "system", "screen_brightness_mode", "0"]);
            // Eyes tell small lights apart better than great ones.
            run("cmd", &["display", "set-brightness", &format!("{:.4}", part.powf(2.2).max(0.004))])
        }
        "volume" => {
            let top = ask("cmd", &["media_session", "volume", "--stream", "3", "--get"]).and_then(|s| s.rsplit("..").next()?.trim_end_matches(']').trim().parse::<f32>().ok()).unwrap_or(15.0);
            run("cmd", &["media_session", "volume", "--stream", "3", "--set", &format!("{:.0}", part * top)])
        }
        "open" if is_package(word) => run("monkey", &["-p", word, "-c", "android.intent.category.LAUNCHER", "1"]),
        "play" => run("input", &["keyevent", "126"]),
        "stop" => run("input", &["keyevent", "127"]),
        // (`cmd` hands the words to a shell-like parser of its own, not to a shell.)
        "say" if !word.is_empty() => crate::sys::say("Leafy", word),
        _ => false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_and_days() {
        // SAFETY: a plain struct of numbers.
        let mut t: libc::tm = unsafe { std::mem::zeroed() };
        (t.tm_hour, t.tm_min, t.tm_wday) = (7, 30, 0);
        assert!(is_time("450/127", &t));
        assert!(is_time("450/64", &t), "Sunday is the seventh day");
        assert!(!is_time("450/31", &t));
        assert!(!is_time("451/127", &t));
    }

    #[test]
    fn the_next_hour_is_within_a_day() {
        let mut a = Auto::new(|_| {});
        a.set("1~time~450/127~dnd=on");
        assert!((1..=86400 + 3600).contains(&a.next()));
        a.set("0~time~450/127~dnd=on");
        assert_eq!(a.next(), 0);
    }
}
