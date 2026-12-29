//! Adverts, trackers and unwanted pages, through the hosts file. Lists are
//! Steven Black's (MIT); the file goes over the system's with a bind mount,
//! nothing on the system partition changes.

use crate::sys::{log, read, run, save, HOME};
use leafy_schema::Values;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime};

const BASE: &str = "https://raw.githubusercontent.com/StevenBlack/hosts/master";
const LISTS: [(&str, &str); 4] = [
    ("block.on", "hosts"),
    ("block.fake", "alternates/fakenews-only/hosts"),
    ("block.gambling", "alternates/gambling-only/hosts"),
    ("block.adult", "alternates/porn-only/hosts"),
];
const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
const SYSTEM: &str = "/system/etc/hosts";

pub fn is_host(h: &str) -> bool {
    h.contains('.') && h.len() < 254 && !h.starts_with(['.', '-']) && !h.ends_with('.') && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Lists in use. Without the main switch nothing is blocked but own addresses.
fn wanted(v: &Values) -> Vec<&'static str> {
    LISTS.iter().filter(|(k, _)| v.on("block.on") && v.on(k)).map(|l| l.1).collect()
}

fn file(list: &str) -> String {
    format!("{HOME}/lists/{}", list.replace('/', "_"))
}

fn fetch(list: &str) -> Result<(), String> {
    let r = ureq::get(&format!("{BASE}/{list}")).timeout(Duration::from_secs(60)).call().map_err(|e| e.to_string())?;
    let mut text = String::new();
    r.into_reader().take(32 << 20).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if names(&text).next().is_none() {
        return Err("this is not a list".into());
    }
    save(Path::new(&file(list)), &text).map_err(|e| e.to_string())
}

fn names(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|l| {
        let mut w = l.split('#').next()?.split_whitespace();
        (w.next()? == "0.0.0.0").then(|| w.next()).flatten().filter(|h| is_host(h) && *h != "0.0.0.0")
    })
}

/// The hosts file from the lists and the user's own addresses. Several names
/// share a line: the file is a third smaller, and it is read at every lookup.
fn compose(lists: &[String], allow: &[&str], deny: &[&str]) -> String {
    let mut all: BTreeSet<&str> = lists.iter().flat_map(|l| names(l)).collect();
    all.extend(deny.iter().filter(|h| is_host(h)));
    all.retain(|h| !allow.iter().any(|a| h == a || h.strip_suffix(a).is_some_and(|r| r.ends_with('.'))));
    let mut out = String::from("127.0.0.1 localhost\n::1 ip6-localhost\n");
    for part in all.into_iter().collect::<Vec<_>>().chunks(8) {
        out += "0.0.0.0";
        for h in part {
            out.push(' ');
            out += h;
        }
        out.push('\n');
    }
    out
}

/// Whether a list is missing or older than a week.
pub fn due(v: &Values) -> bool {
    wanted(v).iter().any(|l| {
        let at = std::fs::metadata(file(l)).and_then(|m| m.modified());
        !at.is_ok_and(|t| SystemTime::now().duration_since(t).map_or(true, |a| a < WEEK))
    })
}

/// Fetch what is due. True when something new came.
pub fn refresh(v: &Values) -> bool {
    let _ = std::fs::create_dir_all(format!("{HOME}/lists"));
    let mut new = false;
    for l in wanted(v) {
        let at = std::fs::metadata(file(l)).and_then(|m| m.modified()).ok();
        if at.is_none_or(|t| SystemTime::now().duration_since(t).is_ok_and(|a| a >= WEEK)) {
            match fetch(l) {
                Ok(()) => new = true,
                Err(e) => log(&format!("{l}: {e}")),
            }
        }
    }
    new
}

pub fn apply(v: &Values) {
    let lists: Vec<String> = wanted(v).iter().filter_map(|l| std::fs::read_to_string(file(l)).ok()).collect();
    let (allow, deny): (Vec<_>, Vec<_>) = (v.list("block.allow").collect(), v.list("block.deny").collect());
    let mounted = read("/proc/self/mountinfo").is_some_and(|m| m.lines().any(|l| l.split(' ').nth(4) == Some(SYSTEM)));
    if lists.is_empty() && deny.is_empty() {
        if mounted {
            run("umount", &[SYSTEM]);
        }
        return;
    }
    let ours = format!("{HOME}/hosts");
    // Written in place: the mount holds on to this very file.
    if let Err(e) = std::fs::write(&ours, compose(&lists, &allow, &deny)) {
        return log(&format!("hosts: {e}"));
    }
    if !mounted {
        run("chcon", &["u:object_r:system_file:s0", &ours]);
        run("chmod", &["644", &ours]);
        if !run("mount", &["--bind", &ours, SYSTEM]) {
            log("hosts: could not mount");
        }
    }
    run("ndc", &["resolver", "flushdefaultif"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hosts_file() {
        let l = "# note\n127.0.0.1 localhost\n0.0.0.0 0.0.0.0\n0.0.0.0 ads.x.com # why\n0.0.0.0 t.good.org\n0.0.0.0 notgood.org\n".to_string();
        let h = compose(&[l.clone(), l], &["good.org"], &["bad.net", "no spaces;"]);
        assert_eq!(h, "127.0.0.1 localhost\n::1 ip6-localhost\n0.0.0.0 ads.x.com bad.net notgood.org\n");
    }
}
