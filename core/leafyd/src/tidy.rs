//! What sits in memory for nothing goes, and what is hardly used sleeps deeper.
//! Android starts any of it again the moment it is needed.

use crate::sys::{ask, is_package, log, run};
use leafy_schema::Values;

/// The dark screen lasts this long first: a glance at the clock is no reason.
pub const AFTER: std::time::Duration = std::time::Duration::from_secs(180);

/// Processes kept only in case, with no window of theirs among the last apps.
fn spare(lru: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for l in lru.lines().skip_while(|l| l.trim() != "Other:") {
        let mut words = l.split_whitespace().skip(1);
        if words.next() != Some("cch") {
            continue;
        }
        // `2646:com.android.permissioncontroller/u0a153`, a second process after a colon.
        let name = words.find_map(|w| w.split_once(':').filter(|(pid, _)| pid.parse::<u32>().is_ok())).map(|(_, n)| n.split(['/', ':']).next().unwrap_or(""));
        if let Some(n) = name.filter(|n| is_package(n) && !out.contains(n)) {
            out.push(n);
        }
    }
    out
}

/// Apps Android found rarely used (40: over a week without being opened).
fn rare(buckets: &str) -> impl Iterator<Item = &str> {
    buckets.lines().filter_map(|l| l.trim().strip_suffix(": 40"))
}

pub fn tidy(v: &Values, now: bool) {
    if now || v.on("idle.spare") {
        let lru = ask("dumpsys", &["activity", "lru"]).unwrap_or_default();
        let list = spare(&lru);
        for app in &list {
            // Only what is safe to stop: nothing that plays, counts or is on the screen.
            run("am", &["kill", "--user", "0", app]);
        }
        log(&format!("{} processes kept for nothing are gone", list.len()));
    }
    if v.on("idle.rare") {
        let own = ask("pm", &["list", "packages", "-3", "--user", "0"]).unwrap_or_default();
        let own: Vec<&str> = own.lines().filter_map(|l| l.strip_prefix("package:")).map(str::trim).collect();
        let buckets = ask("am", &["get-standby-bucket", "--user", "0"]).unwrap_or_default();
        for app in rare(&buckets).filter(|a| own.contains(a) && !v.list("idle.keep").any(|k| k == *a)) {
            run("am", &["set-standby-bucket", "--user", "0", app, "restricted"]);
        }
    }
}

/// Those that shall not sleep any more.
pub fn wake(v: &Values) {
    let all = !v.on("idle.rare");
    let buckets = ask("am", &["get-standby-bucket", "--user", "0"]).unwrap_or_default();
    for app in buckets.lines().filter_map(|l| l.trim().strip_suffix(": 45")).filter(|a| all || v.list("idle.keep").any(|k| k == *a)) {
        run("am", &["set-standby-bucket", "--user", "0", app, "rare"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_spare_processes_without_windows() {
        let lru = "ACTIVITY MANAGER LRU PROCESSES (dumpsys activity lru)\n  Activities:\n  #40: cch  + 5 CEM  --------- 11:org.old.app/u0a158 act:activities\n  Other:\n  #38: vis      BFGS LCMNFUATI 2466:org.leafy.settings/u0a156\n  #37: cch  + 5 CEM  --------- 2646:com.android.permissioncontroller/u0a153\n  #22: cch  +35 CEM  --------- 3675:com.android.dynsystem:dynsystem/1000\n  #21: cch  +35 CEM  --------- 3662:com.android.dynsystem/1000\n";
        assert_eq!(spare(lru), ["com.android.permissioncontroller", "com.android.dynsystem"]);
        assert_eq!(rare("a.b: 10\nc.d: 40\ne.f: 45\n").collect::<Vec<_>>(), ["c.d"]);
    }
}
