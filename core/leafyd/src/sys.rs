//! What touches the phone. Everything changed is noted first, so that turning
//! a setting off (or taking the module out) brings back what was there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const HOME: &str = "/data/adb/leafy";

pub fn log(text: &str) {
    println!("leafyd: {text}");
    let _ = Command::new("log").args(["-t", "leafyd", text]).status();
}

/// What a command printed; `None` when it failed.
pub fn ask(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn run(cmd: &str, args: &[&str]) -> bool {
    ask(cmd, args).is_some()
}

/// A notification. As the shell's user: Android shows none that root sends.
pub fn say(title: &str, text: &str) -> bool {
    use std::os::unix::process::CommandExt;
    Command::new("cmd").args(["notification", "post", "-t", title, "leafy", text]).uid(2000).gid(2000).stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Written whole or not at all.
pub fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, path)
}

/// Things changed and what they were before: `what<TAB>value` lines.
pub struct Before {
    path: PathBuf,
    was: BTreeMap<String, String>,
}

/// Stands for "there was nothing".
const NOTHING: &str = "\u{0}";

impl Before {
    pub fn load(path: impl Into<PathBuf>) -> Before {
        let path = path.into();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let was = text.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Before { path, was }
    }

    fn keep(&self) {
        let text: String = self.was.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        if let Err(e) = save(&self.path, &text) {
            log(&format!("{}: {e}", self.path.display()));
        }
    }

    pub fn note(&mut self, what: &str, value: &str) {
        if !self.was.contains_key(what) {
            self.was.insert(what.to_string(), value.replace(['\n', '\t'], " "));
            self.keep();
        }
    }

    pub fn was(&self, what: &str) -> Option<&str> {
        self.was.get(what).map(|s| s.as_str())
    }

    pub fn forget(&mut self, what: &str) -> Option<String> {
        let v = self.was.remove(what)?;
        self.keep();
        Some(v)
    }

    pub fn names(&self, prefix: &str) -> Vec<String> {
        self.was.keys().filter_map(|k| k.strip_prefix(prefix)).map(str::to_string).collect()
    }

    /// A value of Android's `settings`; `None` gives back the user's own.
    pub fn setting(&mut self, table: &str, key: &str, value: Option<&str>) {
        let what = format!("settings:{table}:{key}");
        let now = || ask("settings", &["get", table, key]).unwrap_or_default();
        match value {
            Some(v) => {
                let now = now();
                if now != v {
                    self.note(&what, if now == "null" { NOTHING } else { &now });
                    run("settings", &["put", table, key, v]);
                }
            }
            None => match self.forget(&what).as_deref() {
                Some(NOTHING) => {
                    run("settings", &["delete", table, key]);
                }
                Some(old) => {
                    run("settings", &["put", table, key, old]);
                }
                None => {}
            },
        }
    }

    /// A file of the kernel's. One that is not there is not a fault: phones differ.
    pub fn file(&mut self, path: &str, value: Option<&str>) {
        let what = format!("file:{path}");
        match value {
            Some(v) => {
                let Some(now) = read(path) else { return };
                if now != v {
                    self.note(&what, &now);
                    let _ = std::fs::write(path, v);
                }
            }
            None => {
                if let Some(old) = self.forget(&what) {
                    let _ = std::fs::write(path, old);
                }
            }
        }
    }

    /// Switch an app off, or back on when it was us who did it.
    pub fn app_off(&mut self, app: &str, off: bool) {
        let what = format!("app:{app}");
        if off && !self.was.contains_key(&what) {
            if run("pm", &["disable-user", "--user", "0", app]) {
                self.note(&what, "on");
            }
        } else if !off && self.forget(&what).is_some() {
            run("pm", &["enable", "--user", "0", app]);
        }
    }

    /// Put everything back.
    pub fn undo(&mut self) {
        for what in self.names("") {
            let p: Vec<&str> = what.splitn(3, ':').collect();
            match p[..] {
                ["settings", table, key] => self.setting(table, key, None),
                ["file", path] => self.file(path, None),
                ["app", app] => self.app_off(app, false),
                ["radio", slot] => {
                    if let Some(was) = self.forget(&what) {
                        run("cmd", &["phone", "set-allowed-network-types-for-users", "-s", slot, &was]);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Package names go to a shell's commands: only what a name can have.
pub fn is_package(name: &str) -> bool {
    name.contains('.') && !name.starts_with(['.', '-']) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_is_the_one_kept() {
        let path = std::env::temp_dir().join(format!("leafyd-before-{}", std::process::id()));
        let mut b = Before::load(&path);
        b.note("file:/x", "1");
        b.note("file:/x", "2");
        assert_eq!(Before::load(&path).forget("file:/x").as_deref(), Some("1"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn package_names() {
        assert!(is_package("org.leafy.calc") && !is_package("a.b;reboot") && !is_package("--user") && !is_package("plain"));
    }
}
