//! Settings to the system: each function takes the values and does its part.

use crate::sys::{ask, is_package, log, read, run, Before, HOME};
use leafy_schema::Values;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// The hue each theme is known by; Android makes the palette from it.
const THEMES: [(&str, &str); 10] = [
    ("catppuccin_mocha", "#cba6f7"),
    ("catppuccin_latte", "#8839ef"),
    ("rose_pine", "#c4a7e7"),
    ("gruvbox", "#d79921"),
    ("nord", "#88c0d0"),
    ("dracula", "#bd93f9"),
    ("tokyo_night", "#7aa2f7"),
    ("everforest", "#a7c080"),
    ("kanagawa", "#7e9cd8"),
    ("solarized", "#268bd2"),
];

fn style(name: &str) -> &'static str {
    match name {
        "vibrant" => "VIBRANT",
        "expressive" => "EXPRESSIVE",
        "fruit_salad" => "FRUIT_SALAD",
        "rainbow" => "RAINBOW",
        "neutral" => "SPRITZ",
        "monochrome" => "MONOCHROMATIC",
        _ => "TONAL_SPOT",
    }
}

/// Android's own setting for the palette, or `None` when nothing was chosen.
pub fn palette(v: &Values) -> Option<String> {
    let seed = match v.get("color.source") {
        "own" => Some(v.get("color.own")),
        "theme" => THEMES.iter().find(|t| t.0 == v.get("color.theme")).map(|t| t.1),
        _ => None,
    };
    let style = style(v.get("color.style"));
    let seed = seed.map(|s| s.trim_start_matches('#').to_uppercase()).filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    match seed {
        Some(s) => Some(format!(
            r#"{{"android.theme.customization.system_palette":"{s}","android.theme.customization.accent_color":"{s}","android.theme.customization.color_source":"preset","android.theme.customization.theme_style":"{style}"}}"#
        )),
        None if style != "TONAL_SPOT" => Some(format!(r#"{{"android.theme.customization.color_source":"home_wallpaper","android.theme.customization.theme_style":"{style}"}}"#)),
        None => None,
    }
}

/// What Android itself is to do while it saves: its own policy, one line.
pub fn policy(v: &Values) -> String {
    let on = |k: &str| v.on(k);
    format!(
        "disable_aod={},enable_night_mode={},enable_brightness_adjustment={},adjust_brightness_factor=0.67,disable_vibration={},enable_datasaver={},enable_firewall={s},force_all_apps_standby={s},force_background_check={s},enable_quick_doze={s},location_mode={}",
        on("saver.aod"), on("saver.dark"), on("saver.dim"), on("saver.vibration"), on("saver.data"), if on("saver.place") { 3 } else { 0 }, s = on("saver.sleep"),
    )
}

fn saver(v: &Values, b: &mut Before, saving: bool) {
    b.setting("global", "battery_saver_constants", Some(&policy(v)));
    let on = |k: &str| (saving && v.on(k)).then_some("0");
    for k in ["wifi_scan_always_enabled", "ble_scan_always_enabled"] {
        b.setting("global", k, on("saver.scan"));
    }
    for k in ["doze_pulse_on_pick_up", "doze_pulse_on_double_tap", "doze_tap_gesture", "wake_gesture_enabled"] {
        b.setting("secure", k, on("saver.wake"));
    }
    radio(v, b, saving);
}

/// Which of the networks the phone was allowed stay so; `None`: all of them.
fn allowed(was: u32, lte: bool, no_nr: bool) -> Option<u32> {
    // Without LTE it would be left with nothing.
    match was & LTE != 0 {
        true if lte => Some(was & (LTE | LTE_CA)),
        true if no_nr && was & NR != 0 => Some(was & !NR),
        _ => None,
    }
}

pub fn radio(v: &Values, b: &mut Before, saving: bool) {
    let (lte, no_nr) = (v.on("net.lte"), saving && v.on("saver.nr"));
    for slot in ["0", "1"] {
        let what = format!("radio:{slot}");
        let was = b.was(&what).and_then(|w| u32::from_str_radix(w, 2).ok());
        if was.is_none() && !lte && !no_nr {
            continue;
        }
        let Some(now) = ask("cmd", &["phone", "get-allowed-network-types-for-users", "-s", slot]).map(|t| kinds(&t)).filter(|m| *m != 0) else { continue };
        let own = was.unwrap_or(now);
        let to = allowed(own, lte, no_nr);
        match to {
            Some(_) => b.note(&what, &format!("{own:b}")),
            None => drop(b.forget(&what)),
        }
        let to = to.unwrap_or(own);
        if to != now {
            run("cmd", &["phone", "set-allowed-network-types-for-users", "-s", slot, &format!("{to:b}")]);
        }
    }
}

const NR: u32 = 1 << 19;
const LTE: u32 = 1 << 12;
const LTE_CA: u32 = 1 << 18;

/// Android's names of networks as its mask of bits.
fn kinds(names: &str) -> u32 {
    const ALL: [&str; 20] = ["GPRS", "EDGE", "UMTS", "CDMA", "CDMA - EvDo rev. 0", "CDMA - EvDo rev. A", "CDMA - 1xRTT", "HSDPA", "HSUPA", "HSPA", "iDEN", "CDMA - EvDo rev. B", "LTE", "CDMA - eHRPD", "HSPA+", "GSM", "TD_SCDMA", "IWLAN", "LTE_CA", "NR"];
    names.trim().split('|').filter_map(|n| ALL.iter().position(|a| *a == n.trim())).fold(0, |m, i| m | 1 << i)
}

#[cfg(test)]
mod radio_tests {
    use super::*;

    #[test]
    fn never_left_without_a_network() {
        let all = kinds("GPRS|EDGE|UMTS|LTE|GSM|LTE_CA|NR");
        assert_eq!(allowed(all, true, true), Some(LTE | LTE_CA));
        assert_eq!(allowed(all, false, true), Some(all & !NR));
        assert_eq!(allowed(all, false, false), None);
        assert_eq!(allowed(kinds("GSM|UMTS"), true, true), None);
    }
}

#[cfg(test)]
mod saver_tests {
    #[test]
    fn networks() {
        assert_eq!(super::kinds("GPRS|LTE|NR\n"), 1 | super::LTE | super::NR);
        assert_eq!(super::kinds("Failed"), 0);
    }
}

pub fn look(v: &Values, b: &mut Before, saving: bool) {
    b.setting("secure", "theme_customization_overlay_packages", palette(v).as_deref());
    let night = match v.get("color.dark") {
        "dark" => Some("yes"),
        "light" => Some("no"),
        _ => None,
    };
    if let Some(n) = night {
        run("cmd", &["uimode", "night", n]);
    }
    let off = !v.on("anim.enabled") || saving && v.on("saver.anim");
    let scale = if off { 0.0 } else { 1.0 / v.number("anim.speed").clamp(0.25, 3.0) };
    let scale = ((scale - 1.0).abs() > 0.001).then(|| format!("{scale:.3}"));
    for k in ["window_animation_scale", "transition_animation_scale", "animator_duration_scale"] {
        b.setting("global", k, scale.as_deref());
    }
    b.setting("global", "disable_window_blurs", (saving && v.on("saver.blur")).then_some("1"));
    saver(v, b, saving);
    b.setting("secure", "clock_seconds", v.on("bar.seconds").then_some("1"));
    let percent = match v.get("bar.battery") {
        "percent" => "1",
        _ => "0",
    };
    b.setting("system", "status_bar_show_battery_percent", Some(percent));
    let hidden: Vec<&str> = v.list("bar.hide_icons").collect();
    b.setting("secure", "icon_blacklist", (!hidden.is_empty()).then(|| hidden.join(",")).as_deref());
}

pub fn dns_host(v: &Values) -> Option<&str> {
    let host = match v.get("net.dns") {
        "quad9" => "dns.quad9.net",
        "mullvad" => "adblock.dns.mullvad.net",
        "mullvad_all" => "all.dns.mullvad.net",
        "adguard" => "dns.adguard-dns.com",
        "adguard_family" => "family.adguard-dns.com",
        "cloudflare" => "one.one.one.one",
        "dns0" => "protective.joindns4.eu",
        "own" => v.get("net.dns_own"),
        _ => return None,
    };
    crate::block::is_host(host).then_some(host)
}

pub fn net(v: &Values, b: &mut Before) {
    let host = dns_host(v);
    // The name first: strict mode without one leaves the phone offline.
    if host.is_some() {
        b.setting("global", "private_dns_specifier", host);
    }
    b.setting("global", "private_dns_mode", host.map(|_| "hostname"));
    if host.is_none() {
        b.setting("global", "private_dns_specifier", None);
    }
    b.setting("global", "non_persistent_mac_randomization_force_enabled", v.on("net.mac").then_some("1"));
    let (web, safe) = match v.get("net.check") {
        "graphene" => (Some("http://connectivitycheck.grapheneos.network/generate_204"), Some("https://connectivitycheck.grapheneos.network/generate_204")),
        "kuketz" => (Some("http://captiveportal.kuketz.de"), Some("https://captiveportal.kuketz.de")),
        _ => (None, None),
    };
    b.setting("global", "captive_portal_http_url", web);
    b.setting("global", "captive_portal_https_url", safe);
    // The spare addresses are Google's too.
    b.setting("global", "captive_portal_fallback_url", web);
    b.setting("global", "captive_portal_other_fallback_urls", web);
    b.setting("global", "captive_portal_mode", (v.get("net.check") == "off").then_some("0"));
}

/// Apps the sensors keep silent for. Android forgets it when it restarts.
pub fn senses(old: &Values, v: &Values) {
    let now: Vec<&str> = v.list("fake.senses").filter(|a| is_package(a)).collect();
    for a in old.list("fake.senses").filter(|a| is_package(a) && !now.contains(a)) {
        run("cmd", &["sensorservice", "reset-uid-state", a]);
    }
    for a in now {
        run("cmd", &["sensorservice", "set-uid-state", a, "idle"]);
    }
}

/// How long copied text is kept.
pub fn copied(v: &Values, all: bool) {
    match v.get("apps.clip").parse::<u32>() {
        Ok(min) => {
            run("device_config", &["put", "clipboard", "auto_clear_enabled", "true"]);
            run("device_config", &["put", "clipboard", "auto_clear_timeout", &(min * 60_000).to_string()]);
        }
        Err(_) if !all => {
            run("device_config", &["delete", "clipboard", "auto_clear_enabled"]);
            run("device_config", &["delete", "clipboard", "auto_clear_timeout"]);
        }
        Err(_) => {}
    }
}

fn policies() -> Vec<String> {
    let dir = std::fs::read_dir("/sys/devices/system/cpu/cpufreq").into_iter().flatten().flatten();
    dir.map(|e| e.path().display().to_string()).filter(|p| p.contains("policy")).collect()
}

/// The processor's profile. Limits, not another governor: the phone's own
/// one knows its cores best.
pub fn cpu(mode: &str, b: &mut Before) {
    for p in policies() {
        let number = |f: &str| read(&format!("{p}/{f}")).and_then(|s| s.parse::<u64>().ok());
        let (Some(min), Some(max)) = (number("cpuinfo_min_freq"), number("cpuinfo_max_freq")) else { continue };
        let steps = read(&format!("{p}/scaling_available_frequencies")).unwrap_or_default();
        let near = |want: u64| steps.split_whitespace().filter_map(|s| s.parse::<u64>().ok()).filter(|f| *f >= want).min().unwrap_or(want).clamp(min, max);
        let (low, high) = match mode {
            "save" => (None, Some(near(max * 7 / 10).to_string())),
            "fast" => (Some(near(max / 2).to_string()), None),
            _ => (None, None),
        };
        b.file(&format!("{p}/scaling_max_freq"), high.as_deref());
        b.file(&format!("{p}/scaling_min_freq"), low.as_deref());
    }
    b.file("/dev/cpuctl/top-app/cpu.uclamp.min", (mode == "fast").then_some("40.00"));
}

/// Kernel settings that only take work away. None of them trades safety of
/// the data or of the phone's temperature for a number in a benchmark.
const TUNE: [(&str, &str); 9] = [
    // Statistics nobody reads, once in 10 s and not every second.
    ("/proc/sys/vm/stat_interval", "10"),
    // Compressed memory is quick: one page at a time, and used willingly.
    ("/proc/sys/vm/page-cluster", "0"),
    ("/proc/sys/vm/swappiness", "100"),
    ("/proc/sys/vm/vfs_cache_pressure", "80"),
    // Apps used now are not thrown out of memory for a second.
    ("/sys/kernel/mm/lru_gen/min_ttl_ms", "1000"),
    ("/proc/sys/kernel/sched_schedstats", "0"),
    ("/proc/sys/net/ipv4/tcp_fastopen", "3"),
    ("/proc/sys/net/ipv4/tcp_slow_start_after_idle", "0"),
    ("/proc/sys/kernel/printk_devkmsg", "off"),
];

pub fn kernel(v: &Values, b: &mut Before) {
    let on = v.on("perf.tune");
    for (path, value) in TUNE {
        b.file(path, on.then_some(value));
    }
    let bbr = read("/proc/sys/net/ipv4/tcp_available_congestion_control").is_some_and(|s| s.split(' ').any(|c| c == "bbr"));
    b.file("/proc/sys/net/ipv4/tcp_congestion_control", (on && bbr).then_some("bbr"));
    for e in std::fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("sd") || name.starts_with("mmcblk") || name.starts_with("vd") {
            b.file(&format!("/sys/block/{name}/queue/iostats"), on.then_some("0"));
        }
    }
}

/// Bytes of the kernel's `MemAvailable` or another line of meminfo.
fn memory(name: &str) -> u64 {
    let text = read("/proc/meminfo").unwrap_or_default();
    let line = text.lines().find(|l| l.starts_with(name)).unwrap_or("");
    line.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) * 1024
}

/// Compressed memory of the size asked for. What is in it has to fit back
/// into memory while it changes; when it would not, the old one stays.
pub fn ram_plus(v: &Values) {
    let want = (v.number("perf.ram_plus").clamp(0.0, 16.0) as u64) << 30;
    let size = "/sys/block/zram0/disksize";
    let now: u64 = read(size).and_then(|s| s.parse().ok()).unwrap_or(0);
    if want == 0 || want == now || !Path::new(size).exists() {
        return;
    }
    let used = memory("SwapTotal:").saturating_sub(memory("SwapFree:"));
    if used * 2 > memory("MemAvailable:") {
        return log("RAM Plus waits for the next start: too much is in memory now");
    }
    let dev = "/dev/block/zram0";
    if now > 0 && !run("swapoff", &[dev]) {
        return log("RAM Plus: the old swap is busy");
    }
    let set = |bytes: u64| {
        let _ = std::fs::write("/sys/block/zram0/reset", "1");
        let _ = std::fs::write("/sys/block/zram0/comp_algorithm", "lz4");
        std::fs::write(size, bytes.to_string()).is_ok() && run("mkswap", &[dev]) && run("swapon", &[dev])
    };
    if !set(want) {
        log("RAM Plus: the kernel refused this size");
        set(now);
    }
}

/// Our apps and the system's they stand in for.
const REPLACED: [(&str, &[&str]); 11] = [
    ("org.leafy.pdf", &["org.lineageos.camelot"]),
    ("org.leafy.settings", &["com.android.musicfx", "org.lineageos.audiofx"]),
    ("org.leafy.clock", &["com.android.deskclock"]),
    ("org.leafy.calc", &["com.android.calculator2", "org.lineageos.exactcalculator"]),
    ("org.leafy.gallery", &["com.android.gallery3d", "org.lineageos.glimpse"]),
    ("org.leafy.camera", &["com.android.camera2", "org.lineageos.aperture"]),
    ("org.leafy.calendar", &["com.android.calendar", "org.lineageos.etar"]),
    ("org.leafy.music", &["com.android.music", "org.lineageos.eleven", "org.lineageos.twelve"]),
    ("org.leafy.recorder", &["org.lineageos.recorder", "com.android.soundrecorder"]),
    ("org.leafy.messages", &["com.android.messaging"]),
    ("org.leafy.browser", &["org.lineageos.jelly", "org.chromium.webview_shell"]),
];

/// Those that must hold a role first: never a phone without messages.
const ROLES: [(&str, &str); 2] = [("org.leafy.messages", "android.app.role.SMS"), ("org.leafy.browser", "android.app.role.BROWSER")];

const PRINT: [&str; 3] = ["com.android.bips", "com.android.printspooler", "com.android.printservice.recommendation"];

/// Tracing, the Easter egg, trying out other systems and on-device advert services.
const TRIM: [&str; 9] = [
    "com.android.dynsystem",
    "com.android.quicksearchbox",
    "com.android.traceur",
    "com.android.egg",
    "com.android.bookmarkprovider",
    "com.android.providers.partnerbookmarks",
    "com.android.adservices.api",
    "com.android.federatedcompute.services",
    "com.android.ondevicepersonalization.services",
];

fn installed(args: &[&str]) -> Vec<String> {
    let all = [&["list", "packages", "--user", "0"], args].concat();
    ask("pm", &all).unwrap_or_default().lines().filter_map(|l| l.strip_prefix("package:")).map(|s| s.trim().to_string()).collect()
}

/// Google's own, and nothing that merely stands in for it.
fn is_google(app: &str) -> bool {
    let name = app.starts_with("com.google.") || matches!(app, "com.android.vending" | "com.android.chrome");
    name && ask("pm", &["path", app]).and_then(|t| t.lines().next()?.strip_prefix("package:").map(str::to_string)).and_then(|f| signers(Path::new(f.trim()))).is_some_and(|s| by_google(&s))
}

/// microG and Morphe may have Google's names, never its certificate.
fn by_google(signers: &[u8]) -> bool {
    [&b"Google Inc"[..], b"Google LLC"].iter().any(|g| signers.windows(g.len()).any(|w| w == *g))
}

/// The part of an APK's signing block that says who signed it (schemes 2 and 3).
fn signers(apk: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(apk).ok()?;
    let len = f.metadata().ok()?.len();
    let mut end = vec![0; len.min(65_557) as usize];
    f.seek(SeekFrom::Start(len - end.len() as u64)).ok()?;
    f.read_exact(&mut end).ok()?;
    let at = end.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let list = u32::from_le_bytes(end.get(at + 16..at + 20)?.try_into().ok()?) as u64;
    let mut foot = [0; 24];
    f.seek(SeekFrom::Start(list.checked_sub(24)?)).ok()?;
    f.read_exact(&mut foot).ok()?;
    if &foot[8..] != b"APK Sig Block 42" {
        return None;
    }
    let size = u64::from_le_bytes(foot[..8].try_into().ok()?);
    if !(24..32 << 20).contains(&size) {
        return None;
    }
    let mut block = vec![0; size as usize - 24];
    f.seek(SeekFrom::Start(list.checked_sub(size)?)).ok()?;
    f.read_exact(&mut block).ok()?;
    let (mut out, mut rest) = (Vec::new(), &block[..]);
    while rest.len() >= 12 {
        let n = u64::from_le_bytes(rest[..8].try_into().ok()?) as usize;
        let body = rest.get(8..8usize.checked_add(n)?)?;
        let id = u32::from_le_bytes(body.get(..4)?.try_into().ok()?);
        // (Google also stamps what others signed: that part does not count.)
        if matches!(id, 0x7109_871a | 0xf053_68c0 | 0x1b93_ad61) {
            out.extend_from_slice(&body[4..]);
        }
        rest = &rest[8 + n..];
    }
    (!out.is_empty()).then_some(out)
}

pub fn apps(v: &Values, b: &mut Before) {
    // Sizes and hours on the page about an app.
    run("appops", &["set", "org.leafy.settings", "GET_USAGE_STATS", "allow"]);
    let have = installed(&[]);
    for app in TRIM.iter().filter(|a| have.iter().any(|h| h == *a)) {
        b.app_off(app, v.on("apps.trim"));
    }
    for app in PRINT.iter().filter(|a| have.iter().any(|h| h == *a)) {
        b.app_off(app, !v.on("apps.print"));
    }
    for (own, old) in REPLACED {
        let ready = ROLES.iter().find(|r| r.0 == own).is_none_or(|r| ask("cmd", &["role", "get-role-holders", r.1]).is_some_and(|h| h.contains(own)));
        let here = ready && have.iter().any(|h| h == own);
        for app in old.iter().filter(|a| have.iter().any(|h| h == *a)) {
            b.app_off(app, here && v.on("apps.replace"));
        }
    }
    if v.on("apps.google") {
        for app in b.names("app:").iter().filter(|a| !TRIM.contains(&a.as_str()) && !PRINT.contains(&a.as_str()) && !REPLACED.iter().any(|r| r.1.contains(&a.as_str()))) {
            b.app_off(app, false);
        }
    } else {
        // Never the keyboard in use or the parts Android itself stands on.
        let keyboard = ask("settings", &["get", "secure", "default_input_method"]).unwrap_or_default();
        let shop = ["com.android.vending", "com.google.android.gms", "com.google.android.gsf", "com.google.android.googlequicksearchbox"];
        let own = installed(&["-3"]);
        for app in own.iter().map(String::as_str).chain(shop.into_iter().filter(|s| have.iter().any(|h| h == s))) {
            if !keyboard.starts_with(&format!("{app}/")) && is_google(app) {
                b.app_off(app, true);
            }
        }
    }
    let old = if v.on("apps.old") { "false" } else { "true" };
    run("device_config", &["put", "package_manager_service", "MinInstallableTargetSdk__install_block_enabled", old]);
    b.setting("global", "cached_apps_freezer", Some(if v.on("freeze.cached") { "enabled" } else { "disabled" }));
}

const MODULES: &str = "/data/adb/modules";

/// `id<TAB>name<TAB>version, author<TAB>1 when on` for every module but our own.
/// A new LeafyAOSP the Settings app brought. Copied where only root writes
/// before it is looked at, so that nobody swaps it in between.
pub fn update(files: &str, hash: &str) {
    let own = format!("{HOME}/update.zip");
    let from = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(format!("{files}/update.zip"));
    let copied = from.and_then(|mut f| std::io::copy(&mut f, &mut std::fs::File::create(&own)?));
    let _ = std::fs::remove_file(format!("{files}/update.zip"));
    let good = copied.is_ok() && hash.len() == 64 && ask("sha256sum", &[&own]).is_some_and(|s| s.split(' ').next() == Some(hash));
    let tool = ["/data/adb/apd", "/data/adb/ksud"].into_iter().find(|t| Path::new(t).exists());
    let done = good && match tool {
        Some(t) => run(t, &["module", "install", &own]),
        None => run("magisk", &["--install-module", &own]),
    };
    let _ = std::fs::remove_file(&own);
    log(&format!("update: {}", if done { "installed" } else if good { "refused" } else { "damaged" }));
    let was = read(&format!("{files}/update")).unwrap_or_default();
    let new: String = was.lines().filter(|l| !l.starts_with("state")).map(|l| format!("{l}\n")).collect();
    let _ = crate::sys::save(Path::new(&format!("{files}/update")), &format!("state = {}\n{new}", if done { "done" } else { "failed" }));
}

/// Shizuku's service, for apps that ask it for more than Android gives.
pub fn shizuku(v: &Values) {
    if !v.on("root.shizuku") || ask("pidof", &["shizuku_server"]).is_some_and(|p| !p.trim().is_empty()) {
        return;
    }
    let Some(path) = ask("pm", &["path", "moe.shizuku.privileged.api"]) else { return };
    let Some(apk) = path.lines().find_map(|l| l.strip_prefix("package:")).filter(|p| p.ends_with("/base.apk")) else { return };
    let libs = std::path::Path::new(apk).with_file_name("lib");
    let start = std::fs::read_dir(libs).into_iter().flatten().flatten().map(|d| d.path().join("libshizuku.so")).find(|p| p.exists());
    if let Some(p) = start.as_ref().and_then(|p| p.to_str()) {
        log("starting Shizuku");
        run(p, &[&format!("--apk={apk}")]);
    }
}

pub fn module_list() -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(MODULES).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        let Some(prop) = read(&format!("{MODULES}/{id}/module.prop")) else { continue };
        let get = |k: &str| prop.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").replace('\t', " ");
        if id != "leafyaosp" {
            let has = |f: &str| e.path().join(f).exists();
            out += &format!("{id}\t{}\t{}, {}\t{}\t{}\t{}\n", get("name"), get("version"), get("author"), !has("disable") as u8, get("description"), has("remove") as u8);
        }
    }
    out
}

fn mark(id: &str, what: &str, there: bool) {
    let name = !id.is_empty() && !id.starts_with('.') && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let dir = Path::new(MODULES).join(id);
    if name && dir.is_dir() {
        let file = dir.join(what);
        let _ = if there { std::fs::write(file, "") } else { std::fs::remove_file(file) };
    }
}

pub fn module(id: &str, on: bool) {
    mark(id, "disable", !on);
}

/// Taken out at the next start; until then it can be kept after all.
pub fn module_drop(id: &str, gone: bool) {
    if !["leafyaosp", "zygisksu", "zygisk_vector", "hybrid_mount"].contains(&id) {
        mark(id, "remove", gone);
    }
}

/// Whatever gives root here puts the module in; returns what it said.
pub fn module_install(zip: &str) -> String {
    // A copy no app can change while it is read.
    let own = format!("{HOME}/module.zip");
    let copied = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(zip).and_then(|mut from| std::io::copy(&mut from, &mut std::fs::File::create(&own)?));
    if copied.is_err() {
        return "0\n".into();
    }
    let tools: [(&str, &[&str]); 3] = [("/data/adb/apd", &["module", "install"]), ("/data/adb/ksud", &["module", "install"]), ("magisk", &["--install-module"])];
    let out = tools
        .iter()
        .filter(|(tool, _)| !tool.starts_with('/') || Path::new(tool).exists())
        .find_map(|(tool, args)| std::process::Command::new(tool).args(*args).arg(&own).stdin(std::process::Stdio::null()).output().ok());
    let _ = std::fs::remove_file(&own);
    match out {
        Some(o) => format!("{}\n{}{}", o.status.success() as u8, String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        None => "0\nno root manager's tool here\n".into(),
    }
}

/// Per cent of the charge it held when new; None where the phone does not tell.
pub fn battery_health() -> Option<u32> {
    let of = |f: &str| ["battery", "bms", "fg"].iter().find_map(|d| read(&format!("/sys/class/power_supply/{d}/{f}"))?.parse::<f64>().ok()).filter(|v| *v > 0.0);
    let k = of("charge_full")? / of("charge_full_design")? * 100.0;
    (30.0..=130.0).contains(&k).then(|| k.min(100.0).round() as u32)
}

/// A word to Vector, the part that runs Xposed modules.
pub fn vector(args: &[&str]) -> Option<String> {
    let id = args.get(2).copied().unwrap_or("a.b");
    // Leafy's own hooks stay on.
    if !is_package(id) || id == "org.leafy.settings" {
        return None;
    }
    ask(&xposed_cli(), args)
}

/// Vector is inside LeafyAOSP; one that was there as a module goes first.
fn xposed_cli() -> String {
    let other = Path::new(MODULES).join("zygisk_vector");
    let at = if other.is_dir() && !other.join("disable").exists() { "zygisk_vector" } else { "leafyaosp/xps" };
    format!("{MODULES}/{at}/cli")
}

/// Its answers are tables with a head and a line under it.
fn rows(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table.lines().skip_while(|l| !l.starts_with("---")).skip(1).map(|l| l.split_whitespace().collect())
}

/// `id, on, apps` for each Xposed module.
pub fn vector_list() -> String {
    let all = vector(&["modules", "ls"]).unwrap_or_default();
    let mut out = String::new();
    for m in rows(&all) {
        let &[id, _, state] = m.as_slice() else { continue };
        if id == "org.leafy.settings" {
            continue;
        }
        let apps = vector(&["scope", "ls", id]).unwrap_or_default();
        let apps: Vec<&str> = rows(&apps).filter(|a| a.get(1) == Some(&"0")).map(|a| a[0]).collect();
        out += &format!("{id}\t{}\t{}\n", (state == "enabled") as u8, apps.join(" "));
    }
    out
}

pub fn scope(id: &str, apps: &str) {
    let all: Vec<String> = apps.split(',').filter(|a| is_package(a) || *a == "system").map(|a| format!("{a}/0")).collect();
    let mut args = vec!["scope", "set", id];
    args.extend(all.iter().map(String::as_str));
    vector(&["modules", "enable", id]);
    vector(&args);
}

/// Where our own hooks work: always here, and in the apps put on glass.
const OURS: [&str; 10] = ["system", "com.android.systemui", "com.android.launcher3", "com.android.settings", "com.android.permissioncontroller", "com.android.packageinstaller", "com.android.intentresolver", "com.android.providers.contacts", "com.android.providers.media.module", "com.google.android.providers.media.module"];

pub fn guests(v: &Values, old: &Values, start: bool) {
    let some = |v: &Values| -> Vec<String> {
        let mut all: Vec<String> = v.list("apps.glass").chain(v.list("apps.font")).filter(|a| is_package(a)).map(String::from).collect();
        all.sort();
        all.dedup();
        all
    };
    let now = some(v);
    if start && now.is_empty() {
        return;
    }
    let all: Vec<String> = OURS.iter().copied().chain(now.iter().map(String::as_str)).map(|a| format!("{a}/0")).collect();
    let mut args = vec!["scope", "set", "org.leafy.settings"];
    args.extend(all.iter().map(String::as_str));
    // Not through `vector`: that one keeps the user's choices away from our own hooks.
    ask(&xposed_cli(), &args);
    if !start {
        for key in ["apps.glass", "apps.font"] {
            let (now, was): (Vec<&str>, Vec<&str>) = (v.list(key).collect(), old.list(key).collect());
            for a in now.iter().filter(|a| !was.contains(a)).chain(was.iter().filter(|a| !now.contains(a))) {
                app("stop", a);
            }
        }
    }
}

/// Without these there is no way back.
const KEEP: [&str; 5] = ["android", "com.android.settings", "com.android.systemui", "org.leafy.settings", "org.leafy.store"];

/// Never the settings, the store, or the only home screen and keyboard there is.
fn may_go(id: &str) -> bool {
    if KEEP.contains(&id) {
        return false;
    }
    let keyboard = ask("settings", &["get", "secure", "default_input_method"]).unwrap_or_default();
    let home = ask("cmd", &["role", "get-role-holders", "android.app.role.HOME"]).unwrap_or_default();
    !keyboard.starts_with(&format!("{id}/")) && home.trim() != id
}

/// What the page about an app asks for.
pub fn app(what: &str, id: &str) {
    if !is_package(id) || id == "android" {
        return;
    }
    match what {
        "stop" => run("am", &["force-stop", id]),
        "clear" => run("pm", &["clear", id]),
        "cache" => run("pm", &["clear", "--cache-only", id]),
        "off" => !KEEP.contains(&id) && run("pm", &["disable-user", "--user", "0", id]),
        "on" => run("pm", &["enable", id]),
        // Also the system's own: its file stays, and Leafy's store brings it back.
        "gone" => may_go(id) && run("pm", &["uninstall", "--user", "0", id]),
        "perms" => run("am", &["start", "-a", "android.intent.action.MANAGE_APP_PERMISSIONS", "--es", "android.intent.extra.PACKAGE_NAME", id]),
        _ => false,
    };
}

/// The system's own firewall; it forgets after a restart.
pub fn offline<'a>(old: impl Iterator<Item = &'a str>, v: &Values) {
    let now: Vec<&str> = v.list("net.blocked").filter(|a| is_package(a)).collect();
    let set = |id: &str, on: &str| run("cmd", &["connectivity", "set-package-networking-enabled", on, id]);
    old.filter(|a| is_package(a) && !now.contains(a)).for_each(|a| drop(set(a, "true")));
    if !now.is_empty() {
        run("cmd", &["connectivity", "set-chain3-enabled", "true"]);
        now.iter().for_each(|a| drop(set(a, "false")));
    }
}

/// An app that has just started finds an empty folder of its own where the
/// shared storage was. It stands still for the moment that takes.
pub fn own_files(pid: u32, id: &str) {
    if !is_package(id) {
        return;
    }
    let real = format!("/data/media/0/Android/media/{id}");
    // The way apps see it, so that nobody remembers it was not there.
    let _ = std::fs::create_dir_all(format!("/storage/emulated/0/Android/media/{id}"));
    if !Path::new(&real).is_dir() && std::fs::create_dir_all(&real).is_ok() {
        run("chown", &["media_rw:media_rw", &real]);
        run("chmod", &["2770", &real]);
    }
    let from = std::ffi::CString::new(format!("/storage/emulated/0/Android/media/{id}")).unwrap_or_default();
    let done = std::thread::spawn(move || {
        let ns_of = |p: &str| std::fs::read_link(format!("/proc/{p}/ns/mnt")).ok();
        let parent = read(&format!("/proc/{pid}/status")).and_then(|t| t.lines().find_map(|l| Some(l.strip_prefix("PPid:")?.trim().to_string()))).unwrap_or_default();
        // Until it has a view of its own, ours would change everybody's.
        let own = || ns_of(&pid.to_string()).is_some_and(|n| Some(n) != ns_of(&parent)) && read(&format!("/proc/{pid}/mountinfo")).is_some_and(|m| m.contains(" /storage"));
        let until = std::time::Instant::now() + std::time::Duration::from_millis(400);
        while !own() {
            if std::time::Instant::now() > until {
                return Err(std::io::Error::other("no view of its own"));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let ns = std::fs::File::open(format!("/proc/{pid}/ns/mnt"))?;
        // SAFETY: plain system calls; this thread alone goes into the app's
        // view of the files, and ends there.
        unsafe {
            libc::kill(pid as i32, libc::SIGSTOP);
            let ok = libc::unshare(libc::CLONE_FS) == 0
                && libc::setns(std::os::fd::AsRawFd::as_raw_fd(&ns), libc::CLONE_NEWNS) == 0
                && libc::mount(from.as_ptr(), c"/storage/emulated/0".as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null()) == 0;
            let why = std::io::Error::last_os_error();
            libc::kill(pid as i32, libc::SIGCONT);
            if ok { Ok(()) } else { Err(why) }
        }
    })
    .join()
    .unwrap_or_else(|_| Err(std::io::Error::other("thread")));
    if let Err(e) = done {
        log(&format!("{id} would see the shared storage, so it was stopped: {e}"));
        run("am", &["force-stop", id]);
    }
}

/// Modules that can be switched off without taking them out.
pub fn modules(v: &Values) {
    for (key, id, own) in [("root.zygisk", "zygisksu", "no-zygisk"), ("root.xposed", "zygisk_vector", "no-xposed")] {
        // Read by the module's scripts at the next start.
        let own = Path::new(HOME).join(own);
        let _ = if v.on(key) { std::fs::remove_file(own) } else { std::fs::write(own, "") };
        // Switched off by hand: the next "on" is meant, whatever fell before.
        if key == "root.xposed" && !v.on(key) {
            for f in ["calm", "calm-told"] {
                let _ = std::fs::remove_file(Path::new(HOME).join(f));
            }
        }
        let dir = Path::new("/data/adb/modules").join(id);
        if dir.is_dir() {
            let off = dir.join("disable");
            let _ = if v.on(key) { std::fs::remove_file(off) } else { std::fs::write(off, "") };
        }
    }
    let table = "/data/adb/ap/package_config";
    if let Some(old) = read(table) {
        let uids = ask("pm", &["list", "packages", "-U", "--user", "0"]).unwrap_or_default();
        let picked = |key| v.list(key).filter(|a| is_package(a)).collect::<Vec<&str>>();
        let (hide, give) = (picked("root.hide"), picked("root.allow"));
        let was = |name: &str| read(&format!("{HOME}/{name}")).unwrap_or_default();
        let (hidden, given) = (was("hidden"), was("given"));
        let new = rights(&old, &uids, (&hide, &hidden.split(',').collect::<Vec<_>>()), (&give, &given.split(',').collect::<Vec<_>>()));
        if new.trim() != old && crate::sys::save(Path::new(table), &new).is_ok() {
            let _ = std::fs::write(format!("{HOME}/hidden"), hide.join(","));
            let _ = std::fs::write(format!("{HOME}/given"), give.join(","));
            // The kernel reads the table at the start; now it is told as well.
            let kernel = |args: &[&str]| run("/system/bin/truncate", &[&["su"], args].concat());
            kernel(&["reload-cfg"]);
            for app in given.split(',').filter(|a| !give.contains(a)) {
                if let Some(uid) = uid_of(&uids, app) {
                    kernel(&["sumgr", "revoke", uid]);
                }
            }
        }
    }
}

fn uid_of<'a>(uids: &'a str, app: &str) -> Option<&'a str> {
    uids.lines().find_map(|l| l.strip_prefix("package:")?.split_once(" uid:").filter(|p| p.0 == app)).map(|p| p.1.trim())
}

/// APatch's table (`pkg,exclude,allow,uid,to_uid,sctx`) with the choices from
/// Settings in it, each with what it was before. Rows of others stay as they are.
fn rights(table: &str, uids: &str, (hide, hidden): (&[&str], &[&str]), (give, given): (&[&str], &[&str])) -> String {
    let mut out = String::from("pkg,exclude,allow,uid,to_uid,sctx\n");
    let mut seen = Vec::new();
    for row in table.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let c: Vec<&str> = row.split(',').collect();
        if c.len() == 6 {
            let (app, root) = (c[0], c[2] == "1");
            if root && !give.contains(&app) && given.contains(&app) || !root && (give.contains(&app) || !hide.contains(&app) && hidden.contains(&app)) {
                // Written anew below, or not at all.
                continue;
            }
            seen.push(app);
            if !root && hide.contains(&app) {
                out += &format!("{app},1,0,{},{},{}\n", c[3], c[4], c[5]);
                continue;
            }
        }
        out += &format!("{row}\n");
    }
    for app in give.iter().filter(|a| !seen.contains(a)) {
        if let Some(uid) = uid_of(uids, app) {
            out += &format!("{app},0,1,{uid},0,u:r:magisk:s0\n");
        }
    }
    for app in hide.iter().filter(|a| !seen.contains(a) && !give.contains(a)) {
        if let Some(uid) = uid_of(uids, app) {
            out += &format!("{app},1,0,{uid},0,u:r:untrusted_app:s0\n");
        }
    }
    out
}

/// The app that looks after root: ours, or whichever is there.
pub fn manager() {
    for app in ["org.leafy.root/org.leafy.app.MainActivity", "me.bmax.apatch/.ui.MainActivity", "me.weishu.kernelsu/.ui.MainActivity", "com.rifsxd.ksunext/.ui.MainActivity", "com.topjohnwu.magisk/.ui.MainActivity"] {
        if ask("am", &["start", "-n", app]).is_some_and(|o| !o.contains("Error")) && run("pm", &["path", app.split('/').next().unwrap_or("")]) {
            return;
        }
    }
    log("no app for root");
}

/// Where the system's fonts are named.
const FONT_LISTS: [&str; 2] = ["/system/etc/font_fallback.xml", "/system/etc/fonts.xml"];
/// What the user put on the phone for it.
const OWN_FONTS: &str = "/data/media/0/Leafy";

/// The list with the plain font's families given another one (Android slants
/// it itself). What that one cannot write still comes from the old font, so it
/// follows as a family without a name; names some apps ask for lead here too.
fn font_list(list: &str, file: &str) -> Option<String> {
    let fonts: String = [400, 500, 600, 700]
        .iter()
        .map(|w| format!("    <font weight=\"{w}\" style=\"normal\">{file}<axis tag=\"wght\" stylevalue=\"{w}\"/></font>\n"))
        .collect();
    let mut out = list.to_string();
    for name in ["sans-serif", "roboto", "roboto-flex"] {
        let Some(start) = out.find(&format!("<family name=\"{name}\"")) else {
            // Without the first there is nothing to lean on.
            if name == "sans-serif" {
                return None;
            }
            continue;
        };
        let body = start + out[start..].find('>')? + 1;
        let end = body + out[body..].find("</family>")?;
        let after = end + "</family>".len();
        let old = if name == "sans-serif" { format!("\n  <family>{}</family>", &out[body..end]) } else { String::new() };
        out = format!("{}\n{fonts}  </family>{old}{}", &out[..body], &out[after..]);
    }
    let more: String = ["google-sans", "google-sans-text", "google-sans-flex", "product-sans"]
        .iter()
        .flat_map(|n| [(n.to_string(), 400), (format!("{n}-medium"), 500), (format!("{n}-bold"), 700)])
        .filter(|(n, _)| !list.contains(&format!("\"{n}\"")))
        .map(|(n, w)| if w == 400 { format!("  <alias name=\"{n}\" to=\"sans-serif\"/>\n") } else { format!("  <alias name=\"{n}\" to=\"sans-serif\" weight=\"{w}\"/>\n") })
        .collect();
    let end = out.rfind("</familyset>")?;
    out.insert_str(end, &more);
    Some(out)
}

/// The pictures of the start, over the phone's own ones. `make`: a chance to
/// have Leafy's drawn anew, in the colours of now.
pub fn boot(v: &Values, make: bool) {
    let Some(module) = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.parent()?.to_path_buf())) else { return };
    let dir = module.join("system/product/media");
    let from = match v.get("look.boot") {
        "leafy" => {
            if make {
                run("content", &["call", "--uri", "content://org.leafy.settings", "--method", "boot"]);
            }
            Some(format!("{}/boot-leafy.zip", crate::FILES))
        }
        "own" => Some(format!("{}/boot-own.zip", crate::FILES)),
        _ => None,
    };
    // (The second one is for phones that tell the start they are dark.)
    for name in ["bootanimation.zip", "bootanimation-dark.zip"] {
        let to = dir.join(name);
        match from.as_deref().filter(|f| Path::new(f).exists()) {
            Some(f) => {
                let size = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
                if !make && size(Path::new(f)) == size(&to) {
                    continue;
                }
                let _ = std::fs::create_dir_all(&dir);
                let part = dir.join("new");
                if std::fs::copy(f, &part).and_then(|_| std::fs::rename(&part, &to)).is_ok() {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o644));
                    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
                }
            }
            None => drop(std::fs::remove_file(&to)),
        }
    }
}

/// Fonts of the whole system; Android reads them once, when it starts.
pub fn fonts(v: &Values) {
    let Some(module) = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.parent()?.to_path_buf())) else { return };
    let (own, etc, dir) = (Path::new(OWN_FONTS), module.join("system/etc"), module.join("system/fonts"));
    let copy = |from: &Path, name: &str| {
        let to = dir.join(name);
        let size = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
        if size(from).is_some() && size(from) != size(&to) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::copy(from, &to);
        }
        to.exists()
    };
    let font = match v.get("font.system") {
        "google" => copy(&module.join("fonts/GoogleSans.ttf"), "LeafySans.ttf").then_some("LeafySans.ttf"),
        "own" => copy(&own.join("font.ttf"), "LeafyOwn.ttf").then_some("LeafyOwn.ttf"),
        _ => None,
    };
    let build = ask("getprop", &["ro.build.version.incremental"]).unwrap_or_default().trim().replace('/', "_");
    for list in FONT_LISTS {
        let Some(name) = Path::new(list).file_name() else { continue };
        // The phone's own list is kept: later ours is mounted over it. With
        // another Android the mounted one goes and the next start keeps the new.
        let (mine, kept) = (etc.join(name), Path::new(HOME).join(format!("{build}-{}", name.to_string_lossy())));
        if !kept.exists() {
            match std::fs::read_to_string(list) {
                Ok(l) if !l.contains("LeafySans") && !l.contains("LeafyOwn") => drop(std::fs::write(&kept, l)),
                _ => {
                    let _ = std::fs::remove_file(&mine);
                    continue;
                }
            }
        }
        match font.and_then(|f| font_list(&std::fs::read_to_string(&kept).ok()?, f)) {
            Some(l) => {
                if std::fs::read_to_string(&mine).ok().as_deref() != Some(&l) {
                    let _ = std::fs::create_dir_all(&etc);
                    let _ = std::fs::write(&mine, l);
                }
            }
            None => drop(std::fs::remove_file(&mine)),
        }
    }
    let emoji = "NotoColorEmoji.ttf";
    if v.get("font.emoji") != "own" || !copy(&own.join("emoji.ttf"), emoji) {
        let _ = std::fs::remove_file(dir.join(emoji));
    }
    for d in [&etc, &dir] {
        if d.exists() {
            let d = d.to_string_lossy();
            run("chcon", &["-R", "u:object_r:system_file:s0", &d]);
            run("chmod", &["-R", "u=rwX,go=rX", &d]);
        }
    }
}

/// Before Android starts: what it reads only once.
pub fn early(v: &Values) {
    let steps = v.number("sound.steps").clamp(15.0, 60.0) as u32;
    run("resetprop", &["-n", "ro.config.media_vol_steps", &steps.to_string()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_signed_it() {
        let block = |id: u32, body: &[u8]| {
            let mut b = ((body.len() + 4) as u64).to_le_bytes().to_vec();
            b.extend(id.to_le_bytes());
            b.extend(body);
            b
        };
        let apk = |blocks: Vec<u8>| {
            let size = ((blocks.len() + 24) as u64).to_le_bytes();
            let mut f = b"files".to_vec();
            f.extend(size);
            f.extend(blocks);
            f.extend(size);
            f.extend(b"APK Sig Block 42");
            let list = f.len() as u32;
            f.extend(b"PK\x05\x06");
            f.extend([0; 12]);
            f.extend(list.to_le_bytes());
            f.extend([0; 2]);
            let p = std::env::temp_dir().join(format!("leafy-apk-{}", list));
            std::fs::write(&p, f).unwrap();
            let r = signers(&p);
            let _ = std::fs::remove_file(p);
            r
        };
        assert!(by_google(&apk(block(0x7109_871a, b"..O=Google Inc.")).unwrap()));
        // Signed by somebody else, with Google's stamp on it.
        let mut two = block(0xf053_68c0, b"CN=NOGAPPS Project!");
        two.extend(block(0x6dff_800d, b"O=Google Inc."));
        assert!(!by_google(&apk(two).unwrap()));
        assert!(signers(Path::new("/nowhere")).is_none());
    }

    #[test]
    fn a_font_takes_the_place_of_roboto_and_leaves_it_behind() {
        let l = "<familyset>\n  <family name=\"sans-serif\">\n    <font supportedAxes=\"wght,ital\">Roboto-Regular.ttf</font>\n  </family>\n  <family name=\"serif\"><font>S.ttf</font></family>\n</familyset>";
        let n = font_list(l, "A.ttf").unwrap();
        assert!(n.contains("weight=\"700\" style=\"normal\">A.ttf"), "{n}");
        assert!(n.contains("<family>\n    <font supportedAxes=\"wght,ital\">Roboto-Regular.ttf"), "{n}");
        assert_eq!(n.matches("<family").count() - 1, n.matches("</family>").count());
        assert!(font_list("<familyset/>", "A.ttf").is_none());
    }

    #[test]
    fn palettes() {
        assert!(palette(&Values::default()).unwrap().contains("EXPRESSIVE"));
        assert_eq!(palette(&Values::parse("color.style = tonal_spot")), None);
        let p = palette(&Values::parse("color.style = tonal_spot\ncolor.source = theme\ncolor.theme = nord")).unwrap();
        assert!(p.contains(r#"system_palette":"88C0D0""#) && p.contains("TONAL_SPOT"));
        assert_eq!(palette(&Values::parse("color.style = tonal_spot\ncolor.source = own\ncolor.own = \"x")), None);
        for s in leafy_schema::find("color.theme").unwrap().kind_values() {
            assert!(THEMES.iter().any(|t| t.0 == s), "{s} has no colour");
        }
    }

    #[test]
    fn own_dns_must_be_a_name() {
        assert_eq!(dns_host(&Values::parse("net.dns = own")), None);
        assert_eq!(dns_host(&Values::parse("net.dns = own\nnet.dns_own = dns.sb")), Some("dns.sb"));
        for s in leafy_schema::find("net.dns").unwrap().kind_values() {
            assert!(matches!(s, "auto" | "own") || dns_host(&Values::parse(&format!("net.dns = {s}"))).is_some(), "{s}");
        }
    }

    #[test]
    fn hiding_leaves_root_of_others_alone() {
        let t = "pkg,exclude,allow,uid,to_uid,sctx\na.root,0,1,10001,0,u:r:magisk:s0\nb.old,1,0,10002,0,x";
        let u = "package:c.bank uid:10003\npackage:a.root uid:10001\npackage:d.tool uid:10004";
        let n = rights(t, u, (&["c.bank", "a.root"], &["b.old"]), (&[], &[]));
        assert_eq!(n, "pkg,exclude,allow,uid,to_uid,sctx\na.root,0,1,10001,0,u:r:magisk:s0\nc.bank,1,0,10003,0,u:r:untrusted_app:s0\n");
        // Given root, then not any more.
        let m = rights(&n, u, (&["c.bank"], &["c.bank"]), (&["d.tool", "c.bank"], &[]));
        assert_eq!(m, "pkg,exclude,allow,uid,to_uid,sctx\na.root,0,1,10001,0,u:r:magisk:s0\nd.tool,0,1,10004,0,u:r:magisk:s0\nc.bank,0,1,10003,0,u:r:magisk:s0\n");
        let o = rights(&m, u, (&["c.bank"], &["c.bank"]), (&[], &["d.tool", "c.bank"]));
        assert_eq!(o, n);
    }
}
