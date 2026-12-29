//! Android throws away the data of a system app that is missing at a start, and
//! ours are missing whenever it starts without the module. So what the user made
//! in them is copied when the phone is locked, and given back to an app whose
//! folder is new.
//!
//! The copy lies in the storage that opens with the PIN, as the originals do.

use crate::sys::{ask, log, run, HOME};
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::Mutex;

const APPS: [&str; 17] = ["home", "keyboard", "phone", "messages", "camera", "gallery", "browser", "store", "calendar", "clock", "music", "files", "calc", "notes", "recorder", "weather", "monitor"];
const LOCKED: &str = "/data/misc_ce/0";
const USER: &str = "/data/user/0";
/// Programs and halves of files: made again by the app.
const NOT: [&str; 3] = ["bin", "leafy", "leafy.zip"];
/// From here on a second name for the same file, not a second file.
const BIG: u64 = 1 << 20;

static ONE: Mutex<()> = Mutex::new(());

/// A mark on the folder itself. Clearing an app's data leaves the folder and so
/// the mark; a folder made anew has none.
const MARK: &std::ffi::CStr = c"user.leafy";

fn marked(dir: &Path) -> bool {
    let Ok(path) = CString::new(dir.as_os_str().as_bytes()) else { return false };
    // SAFETY: with no room given it only tells the length.
    unsafe { libc::lgetxattr(path.as_ptr(), MARK.as_ptr(), std::ptr::null_mut(), 0) >= 0 }
}

fn mark(dir: &Path) -> io::Result<()> {
    let path = CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: one byte is there to be read.
    match unsafe { libc::lsetxattr(path.as_ptr(), MARK.as_ptr(), b"1".as_ptr().cast(), 1, 0) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Never through a link: the folders belong to apps.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut a = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(from)?;
    let part = to.with_extension("leafy-part");
    let mut b = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&part)?;
    io::copy(&mut a, &mut b)?;
    b.set_modified(a.metadata()?.modified()?)?;
    fs::rename(part, to)
}

fn drop_it(p: &Path) {
    let _ = if p.symlink_metadata().is_ok_and(|m| m.is_dir()) { fs::remove_dir_all(p) } else { fs::remove_file(p) };
}

/// Makes `to` the same as `from`.
fn mirror(from: &Path, to: &Path, top: bool) -> io::Result<()> {
    fs::create_dir_all(to)?;
    let mut names = Vec::new();
    for f in fs::read_dir(from)?.flatten() {
        let name = f.file_name();
        if top && NOT.iter().any(|n| name == *n) {
            continue;
        }
        let (a, b) = (f.path(), to.join(&name));
        let Ok(m) = a.symlink_metadata() else { continue };
        let old = b.symlink_metadata().ok();
        if m.is_dir() {
            if old.is_some_and(|o| !o.is_dir()) {
                drop_it(&b);
            }
            mirror(&a, &b, false)?;
        } else if m.is_file() {
            let same = old.as_ref().is_some_and(|o| o.ino() == m.ino() || (o.len() == m.len() && o.modified().ok() == m.modified().ok()));
            if !same {
                if old.is_some() {
                    drop_it(&b);
                }
                if m.len() < BIG || fs::hard_link(&a, &b).is_err() {
                    copy(&a, &b)?;
                }
            }
        } else {
            continue;
        }
        names.push(name);
    }
    for f in fs::read_dir(to)?.flatten().filter(|f| !names.contains(&f.file_name())) {
        drop_it(&f.path());
    }
    Ok(())
}

fn label_of(p: &Path) -> Option<Vec<u8>> {
    let path = CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut b = vec![0u8; 256];
    // SAFETY: the buffer is as long as said.
    let n = unsafe { libc::lgetxattr(path.as_ptr(), c"security.selinux".as_ptr(), b.as_mut_ptr().cast(), b.len()) };
    b.truncate(usize::try_from(n).ok()?);
    let text = String::from_utf8(b).ok()?;
    let text = text.trim_end_matches('\0');
    // Early in the start the folder may not have its categories yet.
    Some(format!("{text}{}\0", if text.ends_with(":s0") { ":c512,c768" } else { "" }).into_bytes())
}

/// Whose it is and its label, as if the app had made it.
fn own(p: &Path, uid: u32, label: &[u8], mode: u32) {
    let Ok(path) = CString::new(p.as_os_str().as_bytes()) else { return };
    // SAFETY: plain system calls on a path of our own.
    unsafe {
        libc::lchown(path.as_ptr(), uid, uid);
        libc::lsetxattr(path.as_ptr(), c"security.selinux".as_ptr(), label.as_ptr().cast(), label.len(), 0);
    }
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(mode));
}

fn give(from: &Path, to: &Path, uid: u32, label: &[u8]) -> io::Result<()> {
    if !to.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        drop_it(to);
        fs::create_dir(to)?;
    }
    own(to, uid, label, 0o771);
    for f in fs::read_dir(from)?.flatten() {
        let (a, b) = (f.path(), to.join(f.file_name()));
        if a.is_dir() {
            give(&a, &b, uid, label)?;
        } else {
            copy(&a, &b)?;
            own(&b, uid, label, 0o600);
        }
    }
    Ok(())
}

const PARTS: [&str; 2] = ["files", "shared_prefs"];

/// One app: its things given back when its folder is new, else copied.
fn one(user: &Path, all: &Path, app: &str) -> io::Result<bool> {
    let (dir, kept) = (user.join(format!("org.leafy.{app}")), all.join(app));
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(false);
    }
    let back = !marked(&dir) && kept.is_dir();
    if back {
        let label = label_of(&dir).unwrap_or_default();
        let uid = dir.metadata()?.uid();
        for p in PARTS.iter().filter(|p| kept.join(p).is_dir()) {
            give(&kept.join(p), &dir.join(p), uid, &label)?;
        }
    } else {
        for p in PARTS {
            if dir.join(p).symlink_metadata().is_ok_and(|m| m.is_dir()) {
                mirror(&dir.join(p), &kept.join(p), p == "files")?;
            }
        }
    }
    mark(&dir)?;
    Ok(back)
}

/// What the user allowed an app, from Android's long description of it.
fn allowed(about: &str) -> Vec<&str> {
    let mut l: Vec<&str> = about
        .lines()
        .skip_while(|l| l.trim() != "runtime permissions:")
        .skip(1)
        .take_while(|l| l.contains(": granted="))
        .filter_map(|l| l.trim().split_once(": granted=true").map(|(name, _)| name))
        .collect();
    l.sort_unstable();
    l
}

/// Asking takes a while: once a day is enough.
fn permissions(kept: &Path, id: &str) {
    let list = kept.join("allowed");
    if list.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 86_400)) {
        return;
    }
    if let Some(about) = ask("dumpsys", &["package", id]) {
        let _ = fs::write(list, allowed(&about).join("\n"));
    }
}

/// `start`: only what is to be given back matters, and an app may not be there yet.
pub fn round(start: bool) {
    let _one = ONE.lock();
    if ask("getprop", &["sys.user.0.ce_available"]).as_deref() != Some("true") {
        return;
    }
    let all = Path::new(LOCKED).join("leafy");
    if fs::create_dir_all(&all).and_then(|()| fs::set_permissions(&all, fs::Permissions::from_mode(0o700))).is_err() {
        return;
    }
    // Its name cannot be read while the phone is locked, its number can.
    if let Ok(m) = all.metadata() {
        let _ = fs::write(format!("{HOME}/keep-number"), m.ino().to_string());
    }
    for app in APPS {
        let id = format!("org.leafy.{app}");
        if !start && !Path::new(USER).join(&id).exists() {
            // Uninstalled by the user: nothing of it stays.
            let _ = fs::remove_dir_all(all.join(app));
            continue;
        }
        match one(Path::new(USER), &all, app) {
            Ok(true) => {
                log(&format!("{id}: its data given back"));
                // Not force-stop: Android would take its old home screen, and alarms would go.
                run("pkill", &["-f", &format!("^{id}")]);
                for p in fs::read_to_string(all.join(app).join("allowed")).unwrap_or_default().lines() {
                    run("pm", &["grant", &id, p]);
                }
                if app == "clock" {
                    run("am", &["broadcast", "-a", "android.intent.action.BOOT_COMPLETED", "-p", &id]);
                }
            }
            Ok(false) if !start => permissions(&all.join(app), &id),
            Ok(false) => {}
            Err(e) => log(&format!("{id}: not kept: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_allowed() {
        let about = "  install permissions:\n    a.INTERNET: granted=true\n    User 0:\n      runtime permissions:\n        a.CAMERA: granted=false, flags=[ X]\n        a.AUDIO: granted=true, flags=[ USER_SET]\n    other\n        b.C: granted=true\n";
        assert_eq!(allowed(about), ["a.AUDIO"]);
        assert!(allowed("").is_empty());
    }

    #[test]
    fn a_new_folder_gets_the_old_things() {
        let t = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (user, all) = (t.join("user"), t.join("all"));
        let app = user.join("org.leafy.notes");
        fs::create_dir_all(app.join("files/home")).unwrap();
        fs::create_dir_all(app.join("files/bin")).unwrap();
        fs::write(app.join("files/home/a"), "first").unwrap();
        fs::write(app.join("files/bin/tool"), "x").unwrap();
        fs::write(app.join("files/big"), vec![7u8; BIG as usize]).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", app.join("files/link")).unwrap();
        assert!(!one(&user, &all, "notes").unwrap());
        assert!(!all.join("notes/files/bin").exists() && all.join("notes/files/link").symlink_metadata().is_err());
        // Changed and removed things follow.
        fs::write(app.join("files/home/a"), "second!").unwrap();
        fs::write(app.join("files/home/b"), "b").unwrap();
        one(&user, &all, "notes").unwrap();
        fs::remove_file(app.join("files/home/b")).unwrap();
        one(&user, &all, "notes").unwrap();
        assert!(!all.join("notes/files/home/b").exists());
        fs::remove_dir_all(&app).unwrap();
        fs::create_dir_all(&app).unwrap();
        assert!(one(&user, &all, "notes").unwrap());
        assert_eq!(fs::read_to_string(app.join("files/home/a")).unwrap(), "second!");
        assert_eq!(fs::read(app.join("files/big")).unwrap().len(), BIG as usize);
        assert!(!one(&user, &all, "notes").unwrap());
        fs::remove_dir_all(t).unwrap();
    }
}
