//! What the Task manager shows. An app sees only itself in /proc, so while
//! it is in front its file gets a copy; nothing is read for anybody else.

use crate::sys::{log, read, run};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const APP: &str = "org.leafy.monitor";
const DIR: &str = "/data/user/0/org.leafy.monitor/files/data/leafyui";
static SHOWN: AtomicBool = AtomicBool::new(false);
static RUNS: AtomicBool = AtomicBool::new(false);

/// Called whenever another app comes to the front or the screen changes.
pub fn shown(on: bool) {
    SHOWN.store(on, Ordering::Relaxed);
    if on && !RUNS.swap(true, Ordering::AcqRel) {
        std::thread::spawn(|| {
            while SHOWN.load(Ordering::Relaxed) {
                signals();
                tell();
                std::thread::sleep(Duration::from_millis(900));
            }
            RUNS.store(false, Ordering::Release);
        });
    }
}

fn tell() {
    let mut out = String::with_capacity(96 << 10);
    for f in ["/proc/stat", "/proc/meminfo", "/proc/net/dev", "/proc/diskstats"] {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        out += &format!("\n={f}\n{}", text.trim_end());
    }
    out += "\n=procs\n";
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let dir = e.path();
        if !e.file_name().as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(line) = std::fs::read(dir.join("cmdline")) else { continue };
        // Threads of the kernel have no command.
        if line.is_empty() {
            continue;
        }
        let one = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default().trim().replace(['\n', '\t'], " ");
        let line = String::from_utf8_lossy(&line).replace(['\0', '\n', '\t'], " ");
        let uid = std::fs::metadata(&dir).map_or(0, |m| m.uid());
        out += &format!("{uid}\t{}\t{}\t{}\n", one("stat"), one("statm"), line.trim_end().chars().take(200).collect::<String>());
    }
    out += "\n=end\n";
    // Its own file, never a link it could have put there.
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).truncate(true).custom_flags(libc::O_NOFOLLOW).open(format!("{DIR}/proc")) {
        let _ = f.write_all(out.as_bytes());
    }
}

/// `signal pid start`: only of apps, and only if the number still means the
/// same process.
fn wanted(line: &str) -> Option<(i32, i32, &str)> {
    let mut p = line.split(' ');
    let sig = p.next()?.parse().ok().filter(|s| [libc::SIGTERM, libc::SIGKILL, libc::SIGSTOP, libc::SIGCONT].contains(s))?;
    let pid = p.next()?.parse().ok().filter(|p| *p > 1)?;
    Some((sig, pid, p.next().filter(|s| !s.is_empty())?))
}

fn signals() {
    let path = format!("{DIR}/signal");
    let Ok(text) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&path).and_then(std::io::read_to_string) else { return };
    let _ = std::fs::remove_file(&path);
    for (sig, pid, start) in text.lines().take(200).filter_map(wanted) {
        let dir = format!("/proc/{pid}");
        let app = std::fs::metadata(&dir).is_ok_and(|m| m.uid() % 100_000 >= 10_000);
        let same = read(&format!("{dir}/stat")).and_then(|s| s.rsplit_once(") ")?.1.split(' ').nth(19).map(|v| v == start)).unwrap_or(false);
        if !app || !same {
            continue;
        }
        let name = read(&format!("{dir}/cmdline")).unwrap_or_default();
        let name = name.split(['\0', ':']).next().unwrap_or("");
        // Android would start a killed app again; stopping is for good.
        if matches!(sig, libc::SIGTERM | libc::SIGKILL) && crate::sys::is_package(name) && run("am", &["force-stop", name]) {
            continue;
        }
        // SAFETY: a plain system call.
        if unsafe { libc::kill(pid, sig) } != 0 {
            log(&format!("cannot signal {pid}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn only_real_signals() {
        assert_eq!(wanted("9 1234 555"), Some((9, 1234, "555")));
        assert!(wanted("9 1 555").is_none() && wanted("9 -1 555").is_none() && wanted("11 1234 555").is_none() && wanted("9 1234").is_none());
    }
}
