//! The store: F-Droid, IzzyOnDroid, Google Play without an account and Leafy's own apps in one place, each
//! with what it may do said plainly. It also installs files.

use crate::app::{sym, App, Cursor, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{self, Hits, Line, Scroll};
use crate::pocket::{self, l, Later, Slide, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::json::{self, J};
use leafy_core::layout::Rect;
use leafy_core::Color;
use leafy_render::png::Image;
use leafy_render::Corners;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Default, Debug, PartialEq)]
struct Item {
    id: String,
    name: String,
    about: String,
    icon: String,
    cats: Vec<String>,
    version: String,
    code: i64,
    size: i64,
    file: String,
    hash: String,
    target: i32,
    perms: Vec<String>,
    anti: Vec<String>,
    changed: i64,
    licence: String,
    source: String,
    repo: usize,
    at: (u64, usize),
    /// Name and summary, without accents, for the search.
    plain: String,
    /// Its page, when it came with the rest: text, news, pictures, author.
    page: Vec<String>,
}

impl Item {
    fn read(line: &str) -> Option<Item> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 19 {
            return None;
        }
        let words = |t: &str, c: char| t.split(c).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
        Some(Item {
            id: f[0].into(),
            name: f[1].into(),
            about: f[2].into(),
            icon: f[3].into(),
            cats: words(f[4], '|'),
            version: f[5].into(),
            code: f[6].parse().unwrap_or(0),
            size: f[7].parse().unwrap_or(0),
            file: f[8].into(),
            hash: f[9].into(),
            target: f[10].parse().unwrap_or(1),
            perms: words(f[11], ' '),
            anti: words(f[12], ' '),
            changed: f[13].parse().unwrap_or(0),
            licence: f[14].into(),
            source: f[15].into(),
            repo: f[16].parse().unwrap_or(0),
            at: (f[17].parse().unwrap_or(0), f[18].parse().unwrap_or(0)),
            plain: pocket::plain(&format!("{} {} {}", f[1], f[0], f[2])),
            page: f[19..].iter().map(|t| t.replace('\u{2028}', "\n")).collect(),
        })
    }
    fn url(&self) -> String {
        if self.file.starts_with("https://") { self.file.clone() } else { format!("{}{}", ["https://f-droid.org/repo", "https://apt.izzysoft.de/fdroid/repo", "https://repo.microg.org/fdroid/repo"][self.repo.min(2)], self.file) }
    }
}

/// What a permission means, how much it can do (1 a little … 3 a lot).
fn power(p: &str) -> Option<(u8, &'static str)> {
    Some(match p {
        "BIND_ACCESSIBILITY_SERVICE" => (3, l("Sees and taps everything on the screen", "Widzi i klika wszystko na ekranie")),
        "SYSTEM_ALERT_WINDOW" => (2, l("Draws over other apps", "Rysuje na innych aplikacjach")),
        "READ_SMS" | "RECEIVE_SMS" => (3, l("Reads your messages and codes", "Czyta wiadomości i kody")),
        "SEND_SMS" => (3, l("Sends messages", "Wysyła wiadomości")),
        "READ_CONTACTS" | "WRITE_CONTACTS" => (2, l("Your contacts", "Kontakty")),
        "READ_CALL_LOG" | "WRITE_CALL_LOG" => (2, l("Who you call", "Historia połączeń")),
        "CALL_PHONE" => (2, l("Makes calls", "Dzwoni")),
        "RECORD_AUDIO" => (2, l("Microphone", "Mikrofon")),
        "CAMERA" => (2, l("Camera", "Aparat")),
        "ACCESS_BACKGROUND_LOCATION" => (3, l("Where you are, always", "Położenie, cały czas")),
        "ACCESS_FINE_LOCATION" | "ACCESS_COARSE_LOCATION" => (2, l("Where you are", "Położenie")),
        "MANAGE_EXTERNAL_STORAGE" => (3, l("All your files", "Wszystkie pliki")),
        "WRITE_EXTERNAL_STORAGE" | "READ_EXTERNAL_STORAGE" => (1, l("Shared files", "Wspólne pliki")),
        "READ_MEDIA_IMAGES" | "READ_MEDIA_VIDEO" => (1, l("Photos and videos", "Zdjęcia i filmy")),
        "READ_CALENDAR" | "WRITE_CALENDAR" => (2, l("Your calendar", "Kalendarz")),
        "REQUEST_INSTALL_PACKAGES" => (2, l("Installs other apps", "Instaluje inne aplikacje")),
        "QUERY_ALL_PACKAGES" => (1, l("Sees what else is installed", "Widzi, co jest zainstalowane")),
        "BODY_SENSORS" => (2, l("Body sensors", "Czujniki ciała")),
        "PACKAGE_USAGE_STATS" => (2, l("Sees which apps you use", "Widzi, jakich aplikacji używasz")),
        "com.google.android.gms.permission.AD_ID" | "ACCESS_ADSERVICES_AD_ID" => (2, l("Uses your advertising number", "Używa twojego numeru reklamowego")),
        "com.google.android.c2dm.permission.RECEIVE" => (1, l("Its notifications go through Google (or microG)", "Powiadomienia idą przez Google (albo microG)")),
        "com.android.vending.CHECK_LICENSE" => (1, l("May ask Google Play whether you bought it", "Może pytać Google Play, czy jest kupiona")),
        "INTERNET" => (1, l("Internet", "Internet")),
        _ => return None,
    })
}

fn warning(a: &str) -> (u8, &'static str) {
    match a {
        "Ads" => (2, l("Shows ads", "Pokazuje reklamy")),
        "Closed" => (1, l("The shop does not say whether its code is open", "Sklep nie mówi, czy kod jest otwarty")),
        "Buys" => (1, l("Sells things inside; paying needs Google Play", "Ma zakupy w środku; płacenie wymaga Google Play")),
        "Google" => (2, l("Made by Google: the phone turns it away unless you allow it", "Od Google: telefon ją odrzuci, chyba że na to pozwolisz")),
        "Paid" => (1, l("Paid: it can only be bought with an account in Google Play", "Płatna: kupić ją można tylko z kontem w Google Play")),
        "Unchecked" => (2, l("Nobody checks files there; what it may do you will see before it is installed", "Nikt nie sprawdza tam plików; jej uprawnienia zobaczysz przed instalacją")),
        "Root" => (3, l("Runs as root: it can change and read everything in the phone", "Działa jako root: może zmienić i odczytać wszystko w telefonie")),
        "Hooks" => (2, l("Changes how the apps and the system you choose for it work", "Zmienia działanie aplikacji i systemu, które mu wskażesz")),
        "Unseen" => (2, l("Nobody checked this file; trust it as much as you trust its author", "Nikt nie sprawdził tego pliku; ufaj mu tak, jak ufasz autorowi")),
        "Barred" => (1, l("Google says it is not for this phone", "Google twierdzi, że nie jest na ten telefon")),
        "Tracking" => (3, l("Tracks you or reports what you do", "Śledzi albo zgłasza, co robisz")),
        "NonFreeNet" => (1, l("Stands on a closed service", "Opiera się na zamkniętej usłudze")),
        "NonFreeAdd" => (1, l("Offers closed add-ons", "Proponuje zamknięte dodatki")),
        "NonFreeDep" => (1, l("Needs other closed apps", "Potrzebuje zamkniętych aplikacji")),
        "NonFreeComp" => (2, l("Has closed parts inside", "Ma w środku zamknięte części")),
        "UpstreamNonFree" => (1, l("The original is not fully open", "Oryginał nie jest w pełni otwarty")),
        "KnownVuln" => (3, l("Has a known security hole", "Ma znaną lukę bezpieczeństwa")),
        "NSFW" => (1, l("For adults", "Dla dorosłych")),
        "NoSourceSince" => (2, l("Its code is not published any more", "Kod nie jest już publikowany")),
        "TetheredNet" => (1, l("Works with one service only", "Działa tylko z jedną usługą")),
        _ => (1, l("Has a drawback its authors point out", "Ma wadę, którą zgłaszają opiekunowie")),
    }
}

/// What the look inside a file found (`Virus.java`): points and why.
fn signs(t: &str) -> (u32, Vec<&'static str>) {
    let mut w = t.split(' ');
    let n = w.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let why = w.filter_map(|s| {
        Some(match s {
            "eyes_sms" => l("It can see the screen, tap for you and read codes from messages: that is how accounts are emptied", "Może widzieć ekran, klikać za ciebie i czytać kody z SMS-ów: tak opróżnia się konta"),
            "eyes_install" => l("It can see the screen, tap for you and install other apps", "Może widzieć ekran, klikać za ciebie i instalować inne aplikacje"),
            "eyes_admin" => l("It can make itself hard to remove", "Może utrudnić swoje usunięcie"),
            "sms_net" => l("It reads messages though it is no app for messages, and it has the internet", "Czyta SMS-y, choć nie jest aplikacją do wiadomości, i ma internet"),
            "no_icon" => l("It will have no icon, so it is easy to forget it is there", "Nie będzie mieć ikony, więc łatwo zapomnieć, że jest"),
            "old_way" => l("It pretends to be very old, to get its permissions without asking", "Udaje bardzo starą, żeby dostać uprawnienia bez pytania"),
            "two_ends" => l("The file's name pretends it is a document or a picture", "Nazwa pliku udaje dokument albo zdjęcie"),
            "pretends" => l("It bears the name of a known app or an update, but it is not that", "Nazywa się jak znana aplikacja albo aktualizacja, ale nią nie jest"),
            "packed" => l("Its real code is hidden", "Jej prawdziwy kod jest ukryty"),
            "carries" => l("It carries another app or code inside", "Ma w środku drugą aplikację albo kod"),
            "broken" => l("The file is built so that it is hard to check", "Plik jest zbudowany tak, by trudno go było sprawdzić"),
            _ => return None,
        })
    }).collect();
    (n, why)
}

/// 0 safe, 1 fair, 2 careful, 3 risky — and why, the worst first.
fn risk(perms: &[String], anti: &[String], target: i32) -> (u8, Vec<(u8, &'static str)>) {
    let mut why: Vec<(u8, &'static str)> = anti.iter().map(|a| warning(a)).collect();
    why.extend(perms.iter().filter_map(|p| power(p)));
    if target < 28 {
        why.push((2, l("Made for an old Android: fewer limits on what it does", "Zrobiona dla starego Androida: ma mniej ograniczeń")));
    }
    why.sort_by_key(|w| (std::cmp::Reverse(w.0), w.1));
    why.dedup_by_key(|w| w.1);
    let net = perms.iter().any(|p| p == "INTERNET");
    let sum: u32 = why.iter().map(|w| match w.0 { 3 => 5, 2 => 2, _ => 0 }).sum();
    // What never leaves the phone does less harm.
    let sum = if net { sum } else { sum / 2 };
    (match sum { 0 => 0, 1..=4 => 1, 5..=9 => 2, _ => 3 }, why)
}

fn verdict(n: u8) -> (&'static str, Color) {
    match n {
        0 => (l("Low risk", "Małe ryzyko"), Color::rgb(0x5f, 0xc9, 0x8a)),
        1 => (l("Moderate risk", "Umiarkowane ryzyko"), Color::rgb(0xc9, 0xc8, 0x5a)),
        2 => (l("Raised risk", "Podwyższone ryzyko"), Color::rgb(0xf0, 0xa0, 0x4b)),
        _ => (l("High risk", "Duże ryzyko"), Color::rgb(0xf0, 0x6a, 0x5e)),
    }
}

struct Pics {
    have: HashMap<String, Option<Arc<Image>>>,
    asked: HashSet<String>,
    ask: Sender<(String, String)>,
    got: Receiver<(String, Option<Image>)>,
}

impl Pics {
    fn new() -> Pics {
        let (ask, todo) = channel::<(String, String)>();
        let (tell, got) = channel();
        let todo = Arc::new(std::sync::Mutex::new(todo));
        for _ in 0..4 {
            let (todo, tell, own) = (todo.clone(), tell.clone(), sys::mine());
            std::thread::spawn(move || {
                sys::own(own);
                loop {
                    let Ok((verb, arg)) = todo.lock().unwrap().recv() else { return };
                    if tell.send((format!("{verb}{arg}"), sys::part_image(&verb, &arg))).is_err() {
                        return;
                    }
                }
            });
        }
        Pics { have: HashMap::new(), asked: HashSet::new(), ask, got }
    }
    fn get(&mut self, verb: &str, arg: &str) -> Option<Arc<Image>> {
        let k = format!("{verb}{arg}");
        if !self.asked.contains(&k) {
            self.asked.insert(k.clone());
            let _ = self.ask.send((verb.into(), arg.into()));
        }
        self.have.get(&k).cloned().flatten()
    }
    fn poll(&mut self) -> bool {
        let mut any = false;
        while let Ok((k, p)) = self.got.try_recv() {
            self.have.insert(k, p.map(Arc::new));
            any = true;
        }
        any
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Tab(usize),
    Cat(usize),
    App(usize),
    Get(usize),
    Run(String),
    Remove(String),
    /// One of the system's own, uninstalled before.
    Return(String),
    All,
    Sync,
    /// Everything of microG that is not here yet.
    Google,
    Field,
    Back,
    More,
    Source,
    /// Look for the words in Google Play; the page that tells what that means; its switch.
    Play,
    PlayPage,
    PlayTurn,
    /// Games from itch.io and Game Jolt; the page of sources and what is on it.
    Wild,
    Sources,
    Address,
    Add(String),
    AddThis,
    Drop(String),
    Privacy,
    /// The filters' panel; a group of it and what was chosen there.
    /// Modules of one of the two kinds.
    Mods(usize),
    Sift,
    Pick(usize, usize),
    Install,
    Leave,
}

/// The sources by name, with their numbers in `Item::repo`.
const SOURCES: [(&str, usize); 10] = [("F-Droid", 0), ("IzzyOnDroid", 1), ("Google Play", 3), ("itch.io", ITCH), ("Game Jolt", JOLT), ("microG", 2), ("GitHub", 9), ("+", OWN), ("Root", ROOT), ("Xposed", XPOSED)];
/// Places where anyone puts files, and projects one follows.
const ITCH: usize = 4;
const JOLT: usize = 5;
const GIT: usize = 6;
/// Modules: shown only when they are what one looks for.
const ROOT: usize = 7;
const XPOSED: usize = 8;
/// Repositories one added, and all numbers after.
const OWN: usize = 10;
/// Google Play among the source filters.
const PLAY: usize = 3;

const MICROG: [&str; 2] = ["com.google.android.gms", "com.android.vending"];

#[derive(Clone, PartialEq, Debug)]
enum Doing {
    Waits,
    Loads(i32),
    Installs,
}

#[derive(Clone, Default, Debug)]
struct Given {
    id: String,
    name: String,
    version: String,
    code: i64,
    size: i64,
    target: i32,
    perms: Vec<String>,
    old: String,
    old_code: i64,
    same: bool,
    /// A module for root: who made it and what it says.
    author: String,
    about: String,
    signs: String,
}

pub struct Store {
    items: Vec<Item>,
    /// How the page looks up an app.
    by: HashMap<String, usize>,
    cats: Vec<(String, usize)>,
    have: HashMap<String, (i64, String, bool, bool)>,
    /// Of the system's own, those uninstalled: id and name.
    gone: Vec<(String, String)>,
    tab: usize,
    cat: Option<usize>,
    open: Option<usize>,
    more: Vec<String>,
    whole: bool,
    search: Line,
    shown: Vec<usize>,
    /// Filters: source, risk, without ads, without a network, order.
    sift: [usize; 5],
    sifting: bool,
    updates: Vec<usize>,
    doing: HashMap<String, Doing>,
    queue: Vec<String>,
    note: String,
    want: Option<usize>,
    /// A file from elsewhere: `Some(None)` while it is read.
    given: Option<Option<Given>>,
    given_done: bool,
    /// It came from where nobody checks files.
    given_wild: bool,
    find: Option<String>,
    sync: Option<(usize, i32)>,
    list: Later<Vec<Item>>,
    leafy: Later<Vec<Item>>,
    own: Vec<Item>,
    /// From Google Play: whether it is on, its page is open, what was sought.
    play_on: bool,
    play_page: bool,
    play: Vec<Item>,
    found: Vec<String>,
    sought: String,
    play_note: String,
    wild: Vec<Item>,
    mods: Vec<Item>,
    mods_seek: Later<(usize, Result<Vec<Item>, String>)>,
    mods_note: String,
    wild_found: Vec<String>,
    wild_sought: String,
    wild_note: String,
    wild_seek: Later<(String, Result<Vec<Item>, String>)>,
    /// The page of sources: kind, key, name, about it.
    sources: Option<Vec<[String; 4]>>,
    names: HashMap<usize, String>,
    address: Line,
    adding: Later<Result<String, String>>,
    seek: Later<(String, Result<Vec<Item>, String>)>,
    info: Later<Result<Vec<Item>, String>>,
    pics: Pics,
    scroll: Scroll,
    kept: f32,
    slide: Slide,
    /// Whether a wave was painted, and since when they travel.
    waves: bool,
    born: std::time::Instant,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
}

fn cat_name(c: &str) -> &str {
    if !leafy_core::i18n::is_polish() {
        return c;
    }
    match c {
        "Connectivity" => "Łączność",
        "Development" => "Programowanie",
        "Games" => "Gry",
        "Graphics" => "Grafika",
        "Internet" => "Internet",
        "Money" => "Pieniądze",
        "Multimedia" => "Multimedia",
        "Navigation" => "Nawigacja",
        "Phone & SMS" => "Telefon i SMS",
        "Reading" => "Czytanie",
        "Science & Education" => "Nauka",
        "Security" => "Bezpieczeństwo",
        "Sports & Health" => "Sport i zdrowie",
        "System" => "System",
        "Theming" => "Wygląd",
        "Time" => "Czas",
        "Writing" => "Pisanie",
        "Browser" => "Przeglądarki",
        "Calculator" => "Kalkulatory",
        "Calendar & Agenda" => "Kalendarze",
        "Messaging" | "Messenger" => "Komunikatory",
        "Email" => "Poczta",
        "Music Player" => "Odtwarzacze",
        "Launcher" => "Ekrany główne",
        "Wallpaper" => "Tapety",
        "Weather" => "Pogoda",
        "Note" => "Notatki",
        "VPN & Proxy" => "VPN",
        "Password & 2FA" => "Hasła",
        "File Manager" => "Pliki",
        "Podcast" => "Podcasty",
        "Keyboard & IME" => "Klawiatury",
        "Camera" => "Aparaty",
        "Gallery" => "Galerie",
        "App Store & Updater" => "Sklepy",
        "Translation & Dictionary" => "Tłumacze",
        "Task" => "Zadania",
        "Ebook Reader" => "Czytniki",
        "News" => "Wiadomości",
        "Social Network" => "Społeczności",
        "Online Media Player" => "Media z sieci",
        "Local Media Player" => "Odtwarzacze plików",
        "Workout" => "Ćwiczenia",
        "Forum" => "Fora",
        "Emulator" => "Emulatory",
        "Puzzle Game" => "Łamigłówki",
        "Timer" => "Minutniki",
        "Finance Manager" => "Finanse",
        "Game Helper" => "Pomoc w grach",
        "Health Manager" => "Zdrowie",
        "Remote Controller" => "Piloty",
        "Casual Game" => "Gry na chwilę",
        "Religion" => "Religia",
        "Music Practice Tool" => "Dla muzyków",
        "Habit Tracker" => "Nawyki",
        "Board Game" => "Planszówki",
        "Market & Price" => "Ceny i rynek",
        "File Transfer" => "Przesyłanie plików",
        "Time Tracker" => "Pomiar czasu",
        "App Manager" => "Zarządzanie aplikacjami",
        "Office" => "Biuro",
        "Alarm Clock" => "Budziki",
        "Educational Game" => "Gry edukacyjne",
        "Download" => "Pobieranie",
        "Clock" => "Zegary",
        "Notification" => "Powiadomienia",
        "Schedule" => "Rozkłady",
        "Location Tracker & Sharer" => "Udostępnianie położenia",
        "File Encryption & Vault" => "Szyfrowanie",
        "Recorder" => "Nagrywanie",
        "AI Chat" => "Rozmowy z AI",
        "Wallet" => "Portfele",
        "Network Analyzer" => "Analiza sieci",
        "Public Transport" => "Komunikacja miejska",
        "Cloud Storage & File Sync" => "Chmura",
        _ => c,
    }
}

/// Leafy's own apps, out of the newest release.
fn leafy() -> Vec<Item> {
    let t = sys::part("leafy", "");
    let Some(j) = t.strip_prefix("200\n").and_then(json::parse) else { return Vec::new() };
    let text = |j: &J, k: &str| j.get(k).and_then(J::str).unwrap_or("").to_string();
    let version = text(&j, "tag_name");
    // v0.1.2 → 102: the way tools/build.py counts them.
    let code = version.trim_start_matches('v').split('.').filter_map(|p| p.parse::<i64>().ok()).fold(0, |a, p| a * 100 + p);
    j.get("assets")
        .and_then(J::arr)
        .map(|v| {
            v.iter()
                .filter_map(|a| {
                    let file = text(a, "name");
                    let name = file.strip_prefix("leafy-")?.strip_suffix(".apk")?.to_string();
                    let hash = text(a, "digest").strip_prefix("sha256:")?.to_string();
                    let title = pocket::capital(&name);
                    Some(Item {
                        id: format!("org.leafy.{name}"),
                        plain: pocket::plain(&format!("leafy {title}")),
                        name: title,
                        about: l("An app of LeafyUI", "Aplikacja LeafyUI").into(),
                        version: version.clone(),
                        code,
                        size: a.get("size").and_then(J::num).unwrap_or(0.0) as i64,
                        file: text(a, "browser_download_url"),
                        hash,
                        target: 36,
                        source: "https://github.com/Yum1ou/leafy-aosp".into(),
                        licence: "GPL-3.0".into(),
                        repo: 9,
                        ..Item::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Apps their authors give out on GitHub alone: place, package, name, what
/// it is, licence, and the maker of the phones it is for.
const GITHUB: [(&str, &str, &str, (&str, &str), &str, &str); 3] = [
    (
        "MorpheApp/morphe-manager",
        "app.morphe.manager",
        "Morphe Manager",
        ("Changes YouTube, YouTube Music, TikTok and others: no ads, more options", "Przerabia YouTube, YouTube Music, TikTok i inne: bez reklam, z dodatkami"),
        "GPL-3.0",
        "",
    ),
    (
        "rukamori/ArchiveTune",
        "moe.rukamori.archivetune",
        "ArchiveTune",
        ("Plays YouTube Music and your own files", "Odtwarza YouTube Music i twoje pliki"),
        "GPL-3.0",
        "",
    ),
    (
        "Aleks-Levet/better-nothing-music-visualizer",
        "com.better.nothing.music.vizualizer",
        "Better Nothing Music Visualizer",
        ("The Glyph dances to the music", "Glyph tańczy do muzyki"),
        "BNMV Source-Available 1.3",
        "nothing",
    ),
];

/// What Google Play answered: apps, or why there are none.
fn play(verb: &str, arg: &str) -> Result<Vec<Item>, String> {
    let t = sys::part(verb, arg);
    let Some(t) = t.strip_prefix("ok\n") else { return Err(t.strip_prefix("no\n").unwrap_or(&t).to_string()) };
    let mut all: Vec<Item> = t.lines().filter_map(Item::read).collect();
    for a in &mut all {
        if a.repo != 3 {
            a.anti.push(if a.repo == ROOT { "Unseen" } else { "Unchecked" }.into());
            if a.repo == ROOT || a.repo == XPOSED {
                a.anti.push(if a.repo == ROOT { "Root" } else { "Hooks" }.into());
            }
            continue;
        }
        a.anti.push("Closed".into());
        if a.id.starts_with("com.google.") || a.id.starts_with("com.android.") {
            a.anti.push("Google".into());
        }
    }
    Ok(all)
}

/// Leafy's own, GitHub's, and the projects one follows.
fn theirs() -> Vec<Item> {
    let mut gits: Vec<Item> = sys::part("gits", "").lines().filter_map(Item::read).collect();
    gits.iter_mut().for_each(|a| a.anti.push("Unchecked".into()));
    leafy().into_iter().chain(vanadium()).chain(github()).chain(gits).collect()
}

/// GrapheneOS's WebView, for Settings, Apps.
fn vanadium() -> Option<Item> {
    let t = sys::part("vanadium", "");
    let f: Vec<&str> = t.split('\t').collect();
    let [code, version, size, hash] = f[..] else { return None };
    let id = "app.vanadium.webview";
    Some(Item {
        id: id.into(),
        name: "Vanadium WebView".into(),
        about: l("Draws pages inside apps, hardened by GrapheneOS; choose it in Settings, Apps", "Rysuje strony w aplikacjach, wzmocniony przez GrapheneOS; wybierz go w Ustawieniach, Aplikacje").into(),
        plain: pocket::plain("vanadium webview grapheneos chromium"),
        version: version.into(),
        code: code.parse().ok()?,
        size: size.parse().ok()?,
        file: format!("https://apps.grapheneos.org/packages/{id}/{code}/base.apk.gz"),
        hash: hash.into(),
        target: 36,
        source: "https://github.com/GrapheneOS/Vanadium".into(),
        licence: "GPL-2.0".into(),
        repo: 9,
        ..Item::default()
    })
}

fn github() -> Vec<Item> {
    let maker = sys::part("maker", "").to_lowercase();
    GITHUB
        .iter()
        .filter(|a| a.5.is_empty() || a.5 == maker)
        .filter_map(|(place, id, name, about, licence, _)| {
            let t = sys::part("github", place);
            let j = t.strip_prefix("200\n").and_then(json::parse)?;
            let text = |j: &J, k: &str| j.get(k).and_then(J::str).unwrap_or("").to_string();
            let file = j.get("assets").and_then(J::arr)?.iter().filter(|a| text(a, "name").ends_with(".apk")).min_by_key(|a| {
                // The one without Google's parts, for every processor.
                let n = text(a, "name");
                (!n.contains("foss"), !n.contains("universal"))
            })?;
            Some(Item {
                id: id.to_string(),
                name: name.to_string(),
                about: l(about.0, about.1).into(),
                plain: pocket::plain(&format!("{name} {id} {} {}", about.0, about.1)),
                version: text(&j, "tag_name").trim_start_matches(['v', 'V']).into(),
                size: file.get("size").and_then(J::num).unwrap_or(0.0) as i64,
                file: text(file, "browser_download_url"),
                hash: text(file, "digest").strip_prefix("sha256:")?.into(),
                target: 36,
                source: format!("https://github.com/{place}"),
                licence: licence.to_string(),
                repo: 9,
                ..Item::default()
            })
        })
        .collect()
}

/// `2.13.0` is later than `2.9`.
fn later(new: &str, old: &str) -> bool {
    let n = |v: &str| v.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse::<u64>().ok()).collect::<Vec<_>>();
    n(new) > n(old)
}

/// A button with corners like the cards around it; held, they draw in.
fn key(ui: &mut Ui, id: &str, r: Rect, text: &str, filled: bool) {
    let t = ui.theme.roles.clone();
    let (hov, k) = (ui.hover_mix(id, r), ui.press_scale(id, r));
    let (w, h) = (r.w * k, r.h * k);
    let d = Rect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - h) * 0.5, w, h);
    let (bg, fg) = if filled { (t.primary, t.on_primary) } else { (ui.theme.control(), t.on_surface) };
    let lit = if filled { t.primary.mix(t.on_primary, 0.12) } else { t.container_highest };
    let held = ui.pressed && ui.hovered(r);
    let round = ui.fx.mix(&format!("key{id}"), if held { 0.62 } else { 1.0 }) * if filled { (r.h * 0.3).min(ui.theme.r(15.0) * ui.scale) } else { ui.theme.r(r.h * 0.5).min(r.h * 0.5) };
    ui::pane(ui.scene, ui.theme, d, Corners::uniform(round), bg.mix(lit, hov));
    ui::label_centered(ui, text, BOLD, if r.h > 44.0 * ui.scale { 15.0 } else { 13.0 }, d, fg);
}

impl Store {
    pub fn new(at: Option<PathBuf>) -> Store {
        let mut s = Store {
            items: Vec::new(),
            by: HashMap::new(),
            cats: Vec::new(),
            have: HashMap::new(),
            gone: Vec::new(),
            tab: 0,
            cat: None,
            open: None,
            more: Vec::new(),
            whole: false,
            search: Line::new("", l("Search the apps", "Szukaj aplikacji"), g::SEARCH),
            shown: Vec::new(),
            sift: [0; 5],
            sifting: false,
            updates: Vec::new(),
            doing: HashMap::new(),
            queue: Vec::new(),
            note: String::new(),
            want: None,
            given: None,
            given_done: false,
            given_wild: false,
            find: None,
            sync: None,
            list: Later::default(),
            leafy: Later::default(),
            own: Vec::new(),
            play_on: !sys::part("play", "").is_empty(),
            play_page: false,
            play: Vec::new(),
            found: Vec::new(),
            sought: String::new(),
            play_note: String::new(),
            wild: Vec::new(),
            mods: Vec::new(),
            mods_seek: Later::default(),
            mods_note: String::new(),
            wild_found: Vec::new(),
            wild_sought: String::new(),
            wild_note: String::new(),
            wild_seek: Later::default(),
            sources: None,
            names: HashMap::new(),
            address: Line::new("", l("Address of a repository or project", "Adres repozytorium albo projektu"), g::LINK),
            adding: Later::default(),
            seek: Later::default(),
            info: Later::default(),
            pics: Pics::new(),
            scroll: Scroll::default(),
            kept: 0.0,
            slide: Slide::default(),
            waves: false,
            born: std::time::Instant::now(),
            hits: Hits::new(),
            pressed: None,
        };
        s.look();
        s.read();
        s.read_sources();
        s.leafy.start(theirs);
        sys::part("sync", "");
        if s.play_on {
            s.info.start(|| play("playmine", ""));
        }
        if let Some(at) = at.and_then(|a| a.to_str().map(str::to_string)) {
            s.told(&format!("open\n{at}"));
        }
        s
    }

    fn read(&mut self) {
        self.list.start(|| {
            let mut seen = HashSet::new();
            // The first list wins: F-Droid builds the apps itself.
            sys::part("list", "").lines().filter_map(Item::read).filter(|i| seen.insert(i.id.clone())).collect()
        });
    }

    fn look(&mut self) {
        self.have = sys::part("installed", "")
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() > 5).then(|| (f[0].to_string(), (f[1].parse().unwrap_or(0), f[2].to_string(), f[3] == "1", f[4] == "1")))
            })
            .collect();
        self.gone = sys::part("gone", "").lines().filter_map(|l| l.split_once('\t')).map(|(i, n)| (i.into(), n.into())).collect();
        self.gone.sort_by_cached_key(|a: &(String, String)| pocket::plain(&a.1));
        self.count();
    }

    fn count(&mut self) {
        // GitHub tells names of versions, no numbers.
        for a in self.items.iter_mut().filter(|a| a.repo == GIT || GITHUB.iter().any(|g| g.1 == a.id)) {
            a.code = self.have.get(&a.id).map_or(1, |h| h.0 + later(&a.version, &h.1) as i64);
        }
        self.updates = (0..self.items.len()).filter(|i| self.have.get(&self.items[*i].id).is_some_and(|h| !h.2 && h.0 < self.items[*i].code)).collect();
    }

    fn settle(&mut self) {
        let open = self.open.map(|i| self.items[i].id.clone());
        self.items.retain(|i| !matches!(i.repo, 9 | 3 | ITCH | JOLT | GIT | ROOT | XPOSED));
        self.items.extend(self.own.iter().cloned());
        // An open one of the same name goes first.
        let open_: HashSet<&str> = self.items.iter().map(|i| i.id.as_str()).collect();
        let theirs: Vec<Item> = self.play.iter().chain(&self.wild).chain(&self.mods).filter(|i| !open_.contains(i.id.as_str())).cloned().collect();
        self.items.extend(theirs);
        self.by = self.items.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
        let mut cats: HashMap<&str, usize> = HashMap::new();
        for c in self.items.iter().flat_map(|i| &i.cats) {
            *cats.entry(c).or_default() += 1;
        }
        self.cats = cats.into_iter().filter(|c| c.1 > 30).map(|(c, n)| (c.to_string(), n)).collect();
        self.cats.sort_by_cached_key(|c| pocket::plain(cat_name(&c.0)));
        self.open = open.and_then(|o| self.by.get(&o).copied());
        self.count();
        self.filter();
        if let Some(id) = self.find.take() {
            match self.by.get(&id) {
                Some(i) => self.enter(*i),
                // An address of an app: Google Play knows it, if it may be asked.
                None if self.play_on && id.contains('.') && !id.contains(' ') => {
                    self.tab = 1;
                    self.search.edit.set(&id);
                    self.filter();
                    let q = id.clone();
                    self.sought = id.clone();
                    self.seek.start(move || (q.clone(), play("playinfo", &q)));
                }
                None => {
                    self.tab = 1;
                    self.search.edit.set(&id);
                    self.filter();
                }
            }
        }
    }

    /// Whether the filters let it through. What Google Play has not told yet
    /// (permissions come with the page) does not pass as harmless.
    fn passes(&self, a: &Item) -> bool {
        let [from, risky, ads, net, _] = self.sift;
        let told = !matches!(a.repo, 3 | ITCH | JOLT | GIT) || a.repo == 3 && !a.page.is_empty();
        (from == 0 || a.repo == SOURCES[from - 1].1 || SOURCES[from - 1].1 == OWN && (a.repo > OWN || a.repo == GIT))
            && (risky == 0 || told && risk(&a.perms, &a.anti, a.target).0 < risky as u8)
            && (ads == 0 || told && !a.anti.iter().any(|x| x == "Ads" || x == "Tracking"))
            && (net == 0 || told && !a.perms.iter().any(|p| p == "INTERNET"))
    }

    /// How many Google Play gave, and how many of them the filters hide.
    fn tally(&self) -> String {
        let hidden = self.found.iter().filter_map(|i| self.by.get(i)).filter(|i| !self.passes(&self.items[**i])).count();
        let all = format!("{}: {}", l("Found", "Znaleziono"), self.found.len());
        if hidden > 0 { format!("{all}, {}: {hidden}", l("hidden by filters", "ukryte przez filtry")) } else { all }
    }

    /// The filters as chips; returns where the page goes on.
    fn paint_sift(&mut self, ui: &mut Ui, list: Rect, mut y: f32) -> f32 {
        let mut from = vec![l("All", "Wszystkie")];
        from.extend(SOURCES.iter().map(|x| if x.1 == OWN { l("Added by you", "Dodane przez ciebie") } else { x.0 }));
        let groups: [(&str, Vec<&str>); 5] = [
            (l("Source", "Źródło"), from),
            (l("Risk", "Ryzyko"), vec![l("Any", "Każde"), l("Low", "Małe"), l("Moderate at most", "Najwyżej umiarkowane")]),
            (l("Ads and tracking", "Reklamy i śledzenie"), vec![l("Any", "Dowolnie"), l("Without", "Bez nich")]),
            (l("Network", "Internet"), vec![l("Any", "Dowolnie"), l("Never uses it", "Nie używa")]),
            (l("Order", "Kolejność"), vec![l("Best match", "Trafność"), l("Changed lately", "Ostatnio zmienione"), l("Name", "Nazwa"), l("Smallest", "Najmniejsze")]),
        ];
        for (i, (title, names)) in groups.iter().enumerate() {
            y = kit::chips(ui, &mut self.hits, &format!("sift{i}"), list, y, title, names, Some(self.sift[i]), |k| Hit::Pick(i, k));
        }
        y
    }

    fn filter(&mut self) {
        let q = pocket::plain(self.search.text().trim());
        let cat = self.cat.and_then(|c| self.cats.get(c)).map(|c| c.0.clone());
        let words: Vec<&str> = q.split_whitespace().collect();
        self.shown = match self.tab {
            1 => {
                let mut v: Vec<(u8, i64, usize)> = (0..self.items.len())
                    .filter_map(|i| {
                        let a = &self.items[i];
                        let mods = matches!(a.repo, ROOT | XPOSED);
                        if matches!(a.repo, 3 | ITCH | JOLT) || mods && (self.sift[0] == 0 || SOURCES[self.sift[0] - 1].1 != a.repo) || !self.passes(a) {
                            return None;
                        }
                        if cat.as_ref().is_some_and(|c| !a.cats.contains(c)) || !words.iter().all(|w| a.plain.contains(w)) {
                            return None;
                        }
                        let name = pocket::plain(&a.name);
                        let rank = if q.is_empty() || name == q { 0 } else if name.starts_with(&q) { 1 } else if name.contains(&q) { 2 } else { 3 };
                        Some((rank, -a.changed, i))
                    })
                    .collect();
                match self.sift[4] {
                    1 => v.sort_by_key(|v| v.1),
                    2 => v.sort_by_cached_key(|v| pocket::plain(&self.items[v.2].name)),
                    3 => v.sort_by_key(|v| match self.items[v.2].size { 0 => i64::MAX, n => n }),
                    _ => v.sort(),
                }
                v.into_iter().map(|v| v.2).collect()
            }
            2 => {
                let mut v: Vec<usize> = (0..self.items.len()).filter(|i| self.have.contains_key(&self.items[*i].id) && !self.updates.contains(i)).collect();
                v.sort_by_cached_key(|i| pocket::plain(&self.items[*i].name));
                v
            }
            _ => Vec::new(),
        };
    }

    fn enter(&mut self, i: usize) {
        self.kept = self.scroll.at;
        self.scroll = Scroll::default();
        self.open = Some(i);
        self.whole = false;
        self.note.clear();
        self.search.focused = false;
        let a = &self.items[i];
        if matches!(a.repo, 3 | ITCH | JOLT) && a.page.is_empty() {
            let (id, verb) = (a.id.clone(), if a.repo == 3 { "playinfo" } else { "wildinfo" });
            self.info.start(move || play(verb, &id));
        }
        self.more = if matches!(a.repo, 3 | ITCH | JOLT | GIT | ROOT | XPOSED) { a.page.clone() } else if a.at.1 > 0 { sys::part("more", &format!("{} {} {}", a.repo, a.at.0, a.at.1)).split('\t').map(|t| t.replace('\u{2028}', "\n")).collect() } else { Vec::new() };
        self.slide.moved(true);
        sys::call_bool("setKeyboard", false);
    }

    fn get(&mut self, i: usize) {
        if sys::part("may", "ask").is_empty() {
            self.want = Some(i);
            return;
        }
        let a = &self.items[i];
        if self.doing.contains_key(&a.id) {
            return;
        }
        self.note.clear();
        sys::part("called", &format!("{}\t{}", a.id, a.name));
        self.doing.insert(a.id.clone(), Doing::Waits);
        self.queue.push(a.id.clone());
        self.next();
    }

    /// One at a time: Android may ask about each.
    fn next(&mut self) {
        if self.doing.values().any(|d| *d != Doing::Waits) || self.queue.is_empty() || self.given.is_some() {
            return;
        }
        let id = self.queue.remove(0);
        let Some(a) = self.by.get(&id).map(|i| &self.items[*i]) else { return };
        self.doing.insert(id, Doing::Loads(0));
        if a.repo == 3 {
            sys::part("playget", &format!("{}\t{}\t{}", a.id, a.code, a.hash));
            return;
        }
        if matches!(a.repo, ITCH | JOLT | GIT | ROOT | XPOSED) {
            sys::part("wildget", &format!("{}\t{}", a.id, a.file));
            return;
        }
        sys::part("get", &format!("{}\t{}\t{}\t{}", a.id, a.url(), a.hash, a.size));
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Tab(i) => {
                self.slide.moved(i > self.tab);
                self.tab = i;
                self.open = None;
                self.scroll = Scroll::default();
                self.search.focused = false;
                self.filter();
            }
            Hit::Cat(i) => {
                self.cat = if self.cat == Some(i) { None } else { Some(i) };
                self.tab = 1;
                self.scroll = Scroll::default();
                // The modules have no categories.
                if self.sift[0] > 0 && matches!(SOURCES[self.sift[0] - 1].1, ROOT | XPOSED) {
                    self.sift[0] = 0;
                }
                self.filter();
            }
            Hit::App(i) => self.enter(i),
            Hit::Get(i) => self.get(i),
            Hit::Run(id) => drop(sys::part("run", &id)),
            Hit::Remove(id) => drop(sys::part("remove", &id)),
            Hit::Return(id) => {
                self.doing.insert(id.clone(), Doing::Installs);
                sys::part("back", &id);
            }
            Hit::All => {
                for i in self.updates.clone() {
                    self.get(i);
                }
            }
            Hit::Sync => {
                self.sync = Some((0, 0));
                sys::part("sync", "now");
            }
            Hit::Play => self.ask_play(),
            Hit::Wild => {
                let q = self.search.text().trim().to_string();
                if !q.is_empty() && !self.wild_seek.busy() {
                    self.wild_sought = q.clone();
                    self.wild_note.clear();
                    self.wild_found.clear();
                    self.wild_seek.start(move || (q.clone(), play("wildfind", &q)));
                }
            }
            Hit::Sources => {
                self.read_sources();
                self.sources = Some(sys::part("sources", "").lines().filter_map(|l| <[String; 4]>::try_from(l.split('\t').map(str::to_string).collect::<Vec<_>>()).ok()).collect());
                self.kept = self.scroll.at;
                self.scroll = Scroll::default();
                self.search.focused = false;
                self.note.clear();
                self.slide.moved(true);
                sys::call_bool("setKeyboard", false);
            }
            Hit::Address => drop(sys::call_bool("setKeyboard", true)),
            Hit::AddThis => {
                let t = self.address.text().trim().to_string();
                if !t.is_empty() {
                    self.act(Hit::Add(t));
                }
            }
            Hit::Add(what) => {
                if !self.adding.busy() {
                    self.note.clear();
                    self.address.focused = false;
                    sys::call_bool("setKeyboard", false);
                    self.adding.start(move || {
                        let t = sys::part("add", &what);
                        t.strip_prefix("ok\n").map(|t| t.split('\t').nth(1).unwrap_or("").to_string()).ok_or_else(|| t.strip_prefix("no\n").unwrap_or(&t).to_string())
                    });
                }
            }
            Hit::Drop(what) => {
                sys::part("drop", &what);
                let at = self.scroll.at;
                let kept = self.kept;
                self.act(Hit::Sources);
                (self.scroll.at, self.kept) = (at, kept);
                self.read();
                self.leafy.start(theirs);
            }
            Hit::Mods(repo) => {
                self.act(Hit::Tab(1));
                self.search.edit.set("");
                self.cat = None;
                self.sift = [SOURCES.iter().position(|x| x.1 == repo).map_or(0, |k| k + 1), 0, 0, 0, 1];
                self.mods_ask();
                self.filter();
            }
            Hit::Sift => self.sifting = !self.sifting,
            Hit::Pick(i, k) => {
                self.sift[i] = k;
                self.mods_ask();
                self.filter();
            }
            Hit::PlayPage => {
                self.play_page = true;
                self.kept = self.scroll.at;
                self.scroll = Scroll::default();
                self.search.focused = false;
                self.slide.moved(true);
                sys::call_bool("setKeyboard", false);
            }
            Hit::PlayTurn => {
                self.play_on = !self.play_on;
                sys::part("play", if self.play_on { "on" } else { "off" });
                if self.play_on {
                    self.back();
                    if !self.search.text().trim().is_empty() {
                        self.ask_play();
                    }
                } else {
                    self.play.clear();
                    self.found.clear();
                    self.sought.clear();
                    self.settle();
                }
            }
            Hit::Privacy => drop(sys::part("run", "org.leafy.settings")),
            Hit::Back => self.back(),
            Hit::More => self.whole = !self.whole,
            Hit::Source => {
                if let Some(i) = self.open {
                    sys::part("web", &self.items[i].source);
                }
            }
            Hit::Google => {
                let all: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].repo == 2 && MICROG.contains(&self.items[*i].id.as_str()) && !self.have.contains_key(&self.items[*i].id)).collect();
                all.into_iter().for_each(|i| self.get(i));
            }
            Hit::Install => {
                if sys::part("may", "ask").is_empty() {
                    self.want = Some(usize::MAX);
                } else {
                    self.note.clear();
                    self.doing.insert("given".into(), Doing::Installs);
                    sys::part("install", "");
                }
            }
            Hit::Leave => {
                self.given = None;
                self.slide.moved(false);
                self.next();
            }
            Hit::Field => {}
        }
    }

    /// Their lists are fetched when somebody looks at them, not before.
    fn mods_ask(&mut self) {
        let repo = self.sift[0].checked_sub(1).map_or(0, |k| SOURCES[k].1);
        if matches!(repo, ROOT | XPOSED) && !self.mods.iter().any(|a| a.repo == repo) && !self.mods_seek.busy() {
            self.mods_note = l("Fetching the list…", "Pobieram listę…").into();
            self.mods_seek.start(move || (repo, play("modules", &repo.to_string())));
        }
    }

    fn ask_play(&mut self) {
        let q = self.search.text().trim().to_string();
        if !self.play_on || q.is_empty() || self.seek.busy() {
            return;
        }
        self.sought = q.clone();
        self.play_note.clear();
        self.found.clear();
        self.seek.start(move || (q.clone(), play("playfind", &q)));
    }

    /// Newer tidings of apps from Google Play go over the older.
    fn learn(&mut self, new: Vec<Item>) {
        for a in new {
            let known = if a.repo == 3 { &mut self.play } else { &mut self.wild };
            match known.iter_mut().find(|o| o.id == a.id) {
                Some(o) if a.page.is_empty() && !o.page.is_empty() => {}
                Some(o) => {
                    let about = if o.about.is_empty() || o.page.is_empty() && !a.page.is_empty() && !o.about.is_empty() { o.about.clone() } else { a.about.clone() };
                    *o = Item { about: if about.is_empty() { a.about.clone() } else { about }, ..a };
                }
                None => known.push(a),
            }
        }
        self.settle();
    }

    fn back(&mut self) {
        if self.given.is_some() {
            self.act(Hit::Leave);
        } else if self.play_page || self.sources.is_some() {
            self.play_page = false;
            self.sources = None;
            self.note.clear();
            self.scroll = Scroll::default();
            self.scroll.at = self.kept;
            self.slide.moved(false);
        } else if self.open.take().is_some() {
            self.scroll = Scroll::default();
            self.scroll.at = self.kept;
            self.slide.moved(false);
        } else if self.search.focused || !self.search.text().is_empty() {
            self.search.edit.set("");
            self.search.focused = false;
            self.filter();
        } else if self.cat.take().is_some() {
            self.filter();
        } else if self.tab != 0 {
            self.act(Hit::Tab(0));
        }
    }

    // -------------------------------------------------------------- paint

    fn icon(&mut self, ui: &mut Ui, r: Rect, a: &Item) {
        let p = if a.icon.is_empty() {
            if self.have.contains_key(&a.id) { self.pics.get("app", &a.id) } else { None }
        } else {
            self.pics.get("pic", &format!("{} {} 192", a.repo, a.icon))
        };
        match p {
            Some(p) => drop(ui.scene.push_image(r, r.w * 0.24, p)),
            None => {
                let c = ui.theme.roles.clone();
                ui.scene.push_solid(r, r.w * 0.24, c.secondary_container);
                let first: String = a.name.chars().take(1).flat_map(char::to_uppercase).collect();
                ui::label_centered(ui, &first, BOLD, r.w / ui.scale * 0.42, r, c.on_secondary_container);
            }
        }
    }

    /// Get, Update, Open, or how far it is.
    /// How far it has come: a travelling wave up to there, a flat line after
    /// it. Without a measure a stretch of the wave runs from end to end.
    fn wavy(&mut self, ui: &mut Ui, r: Rect, k: Option<f32>, text: &str) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.waves = true;
        let time = self.born.elapsed().as_secs_f32();
        let big = r.h > 44.0 * s;
        ui::label_centered(ui, text, BOLD, if big { 14.0 } else { 12.0 }, Rect::new(r.x, r.y, r.w, r.h * 0.56), c.on_surface);
        let thick = if big { 5.0 } else { 3.6 } * s;
        let (x0, x1) = (r.x + thick * 0.5 + 2.0 * s, r.right() - thick * 0.5 - 2.0 * s);
        let y = r.y + r.h * 0.78;
        let w = x1 - x0;
        let gap = thick + 4.0 * s;
        let flat = |ui: &mut Ui, a: f32, b: f32| {
            if b > a {
                ui.scene.push_solid(Rect::new(a - thick * 0.5, y - thick * 0.5, b - a + thick, thick), thick * 0.5, c.primary.with_alpha(0.26));
            }
        };
        let (from, to) = match k {
            Some(k) => (x0, x0 + w * k.clamp(0.0, 1.0)),
            None => {
                // Both ends ease on their own, so the stretch grows and shrinks.
                let t = (time / 1.7).fract();
                let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
                (x0 + w * ease(t * 1.45 - 0.45), x0 + w * ease(t * 1.45))
            }
        };
        if from - gap > x0 {
            flat(ui, x0, from - gap);
        }
        if to + gap < x1 {
            flat(ui, to + gap, x1);
            if k.is_some() {
                ui.scene.push_solid(Rect::new(x1 - 1.6 * s, y - 1.6 * s, 3.2 * s, 3.2 * s), 1.6 * s, c.primary);
            }
        }
        let (high, long) = if big { (3.6 * s, 30.0 * s) } else { (2.3 * s, 17.0 * s) };
        let turn = std::f32::consts::TAU;
        let mut x = from;
        loop {
            // Flat at both ends, and calm while there is little of it.
            let e = ((x - from).min(to - x) / (long * 0.45)).clamp(0.0, 1.0);
            let dy = high * e * e * (3.0 - 2.0 * e) * (turn * (x - x0) / long - turn * time / 1.3).sin();
            ui.scene.push_solid(Rect::new(x - thick * 0.5, y + dy - thick * 0.5, thick, thick), thick * 0.5, c.primary);
            if x >= to {
                break;
            }
            x = (x + thick * 0.22).min(to);
        }
    }

    fn button(&mut self, ui: &mut Ui, r: Rect, i: usize, clip: Rect) {
        let a = self.items[i].clone();
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        if let Some(d) = self.doing.get(&a.id) {
            let (k, t) = match d {
                Doing::Waits => (0.0, l("Waiting", "Czeka").to_string()),
                Doing::Loads(n) => (*n as f32 / 100.0, format!("{n}%")),
                Doing::Installs => (1.0, l("Installing", "Instaluję").into()),
            };
            let k = if *d == Doing::Installs { None } else { Some(ui.fx.mix(&format!("dl{}", a.id), k)) };
            self.wavy(ui, r, k, &t);
            return;
        }
        let (t, on, hit) = match self.have.get(&a.id) {
            Some(h) if h.0 < a.code && !h.2 => (l("Update", "Aktualizuj"), true, Hit::Get(i)),
            Some(h) if h.3 => (l("Open", "Otwórz"), false, Hit::Run(a.id.clone())),
            Some(_) => return,
            None if a.anti.iter().any(|x| x == "Paid") => {
                let t = if r.w > 200.0 * s { l("Paid: only with an account in Google Play", "Płatna: tylko z kontem w Google Play") } else { l("Paid", "Płatna") };
                ui::label_centered(ui, t, BOLD, 13.0, r, c.on_surface_variant);
                return;
            }
            // Its number of version comes with its page.
            None if a.repo == 3 && a.code == 0 => (l("See", "Zobacz"), false, Hit::App(i)),
            None => (l("Get", "Pobierz"), true, Hit::Get(i)),
        };
        key(ui, &format!("get{}", a.id), r, t, on);
        self.hits.add_in(r, clip, hit);
    }

    fn row(&mut self, ui: &mut Ui, r: Rect, i: usize, k: usize, n: usize, clip: Rect) {
        let s = ui.scale;
        let a = self.items[i].clone();
        let ink = pocket::plate(ui, &format!("a{}", a.id), r, ui::row_corners(k, n, ui.theme.r(20.0) * s, 5.0 * s), false);
        let d = Rect::new(r.x + 11.0 * s, r.y + 10.0 * s, 50.0 * s, 50.0 * s);
        self.icon(ui, d, &a);
        let w = 92.0 * s;
        pocket::two(ui, r, d.right() + 13.0 * s, r.right() - w - 18.0 * s, &a.name, &a.about, ink, true, clip);
        self.hits.add_in(r, clip, Hit::App(i));
        self.button(ui, Rect::new(r.right() - w - 10.0 * s, r.y + 18.0 * s, w, 34.0 * s), i, clip);
    }

    fn rows(&mut self, ui: &mut Ui, list: Rect, y: f32, all: &[usize]) -> f32 {
        let s = ui.scale;
        let (row, gap, n) = (70.0 * s, 3.0 * s, all.len());
        let first = (((list.y - y) / (row + gap)).floor().max(0.0) as usize).min(n);
        for k in first..n {
            let r = Rect::new(list.x, y + k as f32 * (row + gap), list.w, row);
            if r.y > list.bottom() {
                break;
            }
            self.row(ui, r, all[k], k, n, list);
        }
        y + n as f32 * (row + gap)
    }

    fn title(ui: &mut Ui, list: Rect, y: f32, t: &str) -> f32 {
        let c = ui.theme.roles.primary;
        ui::label(ui, t, BOLD, 15.0, list.x + 6.0 * ui.scale, y + 20.0 * ui.scale, c, list);
        y + 38.0 * ui.scale
    }

    fn paint_risk(ui: &mut Ui, r: Rect, y: f32, level: u8, why: &[(u8, &'static str)], clip: Rect) -> f32 {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let (t, tint) = verdict(level);
        let lines: Vec<(u8, Vec<String>)> = why.iter().map(|(n, t)| (*n, leafy_shell::notify::wrap_lines(ui.text, t, REGULAR, 13.5 * s, r.w - 54.0 * s, 3))).collect();
        let h = 60.0 * s + if why.is_empty() { 25.0 * s } else { lines.iter().map(|v| v.1.len() as f32 * 18.0 * s + 7.0 * s).sum() };
        let card = Rect::new(r.x, y, r.w, h);
        ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(22.0) * s), ui.theme.card());
        ui::icon(ui, Rect::new(card.x + 10.0 * s, y + 10.0 * s, 36.0 * s, 32.0 * s), if level < 2 { g::SHIELD } else { g::WARNING }, 23.0, tint);
        ui::label(ui, t, BOLD, 16.0, card.x + 52.0 * s, y + 26.0 * s, tint, clip);
        // How much, as four steps.
        for i in 0..4 {
            let b = Rect::new(card.right() - 18.0 * s - (4 - i) as f32 * 20.0 * s, y + 23.0 * s, 16.0 * s, 6.0 * s);
            ui.scene.push_solid(b, 3.0 * s, if i <= level as i32 { tint } else { c.on_surface.with_alpha(0.14) });
        }
        let mut ly = y + 58.0 * s;
        if why.is_empty() {
            ui::label(ui, l("Asks for nothing sensitive", "Nie prosi o nic wrażliwego"), REGULAR, 13.5, card.x + 18.0 * s, ly, c.on_surface_variant, clip);
        }
        for (n, t) in lines {
            let tint = match n { 3 => verdict(3).1, 2 => verdict(2).1, _ => c.on_surface_variant };
            ui.scene.push_solid(Rect::new(card.x + 20.0 * s, ly - 3.0 * s, 6.0 * s, 6.0 * s), 3.0 * s, tint);
            for t in t {
                ui::label(ui, &t, REGULAR, 13.5, card.x + 36.0 * s, ly, c.on_surface, clip);
                ly += 18.0 * s;
            }
            ly += 7.0 * s;
        }
        y + h
    }

    fn paint_app(&mut self, ui: &mut Ui, mut area: Rect, i: usize) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let a = self.items[i].clone();
        let tools: &[(char, Hit)] = if a.source.is_empty() { &[] } else { &[(g::OPEN_IN_NEW, Hit::Source)] };
        pocket::head(ui, &mut self.hits, &mut area, "", Some(Hit::Back), tools);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let mut y = top + 2.0 * s;
        let d = Rect::new(list.x, y, 88.0 * s, 88.0 * s);
        self.icon(ui, d, &a);
        let x = d.right() + 16.0 * s;
        let mut ty = y + 16.0 * s;
        for line in leafy_shell::notify::wrap_lines(ui.text, &a.name, BOLD, 21.0 * s, list.right() - x, 2) {
            ui::label(ui, &line, BOLD, 21.0, x, ty, c.on_surface, list);
            ty += 26.0 * s;
        }
        for line in leafy_shell::notify::wrap_lines(ui.text, &a.about, REGULAR, 13.5 * s, list.right() - x, 2) {
            ui::label(ui, &line, REGULAR, 13.5, x, ty, c.on_surface_variant, list);
            ty += 19.0 * s;
        }
        y = (d.bottom()).max(ty) + 16.0 * s;
        let have = self.have.get(&a.id).cloned();
        let go = Rect::new(list.x, y, if have.as_ref().is_some_and(|h| !h.2) { list.w - 62.0 * s } else { list.w }, 50.0 * s);
        self.button(ui, go, i, list);
        if have.is_some_and(|h| !h.2) {
            let b = Rect::new(list.right() - 52.0 * s, y, 52.0 * s, 50.0 * s);
            ui::icon_button(ui, "remove", b, g::DELETE, false, true);
            self.hits.add_in(b, list, Hit::Remove(a.id.clone()));
        }
        y += 62.0 * s;
        if !self.note.is_empty() {
            for line in leafy_shell::notify::wrap_lines(ui.text, &self.note, REGULAR, 13.0 * s, list.w, 3) {
                ui::label(ui, &line, REGULAR, 13.0, list.x + 4.0 * s, y + 6.0 * s, c.error, list);
                y += 20.0 * s;
            }
            y += 8.0 * s;
        }
        // Pictures side by side.
        let pics: Vec<String> = self.more.get(2).map(|p| p.split(' ').filter(|p| !p.is_empty()).take(3).map(str::to_string).collect()).unwrap_or_default();
        if !pics.is_empty() {
            let w = (list.w - 16.0 * s) / 3.0;
            // As high as they need: screens of games lie.
            let need = pics.iter().filter_map(|p| self.pics.get("pic", &format!("{} {p} 640", a.repo))).map(|p| w * p.height as f32 / p.width.max(1) as f32).fold(0.0, f32::max);
            let h = if need > 0.0 { need.min(w * 2.0) } else { w * 2.0 };
            for (k, p) in pics.iter().enumerate() {
                let r = Rect::new(list.x + k as f32 * (w + 8.0 * s), y, w, h);
                match self.pics.get("pic", &format!("{} {p} 640", a.repo)) {
                    Some(p) => {
                        let ratio = p.width as f32 / p.height as f32;
                        let (iw, ih) = if ratio > w / h { (w, w / ratio) } else { (h * ratio, h) };
                        ui.scene.push_image(Rect::new(r.x + (w - iw) * 0.5, r.y + (h - ih) * 0.5, iw, ih), 14.0 * s, p);
                    }
                    None => drop(ui.scene.push_solid(r, 14.0 * s, c.on_surface.with_alpha(0.06))),
                }
            }
            y += h + 12.0 * s;
        }
        let (level, why) = risk(&a.perms, &a.anti, a.target);
        let level = if a.repo == ROOT { 3 } else if a.repo == XPOSED { level.max(2) } else { level };
        if matches!(a.repo, 3 | ITCH | JOLT) && a.page.is_empty() {
            let who = SOURCES.iter().find(|x| x.1 == a.repo).map_or("", |x| x.0);
            let t = if self.info.busy() { format!("{} {who}…", l("Asking", "Pytam")) } else { format!("{who} {}", l("said nothing of it", "nic o niej nie powiedział")) };
            ui::label(ui, &t, REGULAR, 14.0, list.x + 6.0 * s, y + 10.0 * s, c.on_surface_variant, list);
            y += 34.0 * s;
        } else if a.repo != 9 {
            y = Self::paint_risk(ui, list, y, level, &why, list) + 10.0 * s;
        }
        if a.repo == 3 && !a.page.is_empty() {
            y = self.paint_help(ui, list, y, false) + 10.0 * s;
        }
        for (k, title) in [(1usize, l("What's new", "Co nowego")), (0, l("About", "O aplikacji"))] {
            let Some(t) = self.more.get(k).filter(|t| !t.trim().is_empty()).cloned() else { continue };
            y = Self::title(ui, list, y, title);
            let most = if k == 1 { 8 } else if self.whole { 400 } else { 9 };
            let mut n = 0;
            'text: for part in t.split('\n') {
                if part.trim().is_empty() {
                    y += 9.0 * s;
                    continue;
                }
                for line in leafy_shell::notify::wrap_lines(ui.text, part, REGULAR, 14.0 * s, list.w - 12.0 * s, 60) {
                    if n == most {
                        break 'text;
                    }
                    n += 1;
                    if y > list.y - 30.0 * s && y < list.bottom() + 30.0 * s {
                        ui::label(ui, &line, REGULAR, 14.0, list.x + 6.0 * s, y + 8.0 * s, c.on_surface, list);
                    }
                    y += 21.0 * s;
                }
            }
            if k == 0 && n == most {
                let b = Rect::new(list.x, y + 6.0 * s, 130.0 * s, 36.0 * s);
                ui::pill_button(ui, "more", b, None, if self.whole { l("Less", "Mniej") } else { l("More", "Więcej") }, false);
                self.hits.add_in(b, list, Hit::More);
                y += 48.0 * s;
            }
            y += 8.0 * s;
        }
        y += 4.0 * s;
        let from = match a.repo {
            _ if a.id == "app.vanadium.webview" => "GrapheneOS".into(),
            GIT => a.source.split('/').nth(2).unwrap_or("").to_string(),
            n if n >= OWN => self.names.get(&n).cloned().unwrap_or_default(),
            n => SOURCES.iter().find(|x| x.1 == n).map_or("", |x| x.0).to_string(),
        };
        for (k, v) in [(l("Version", "Wersja"), a.version.clone()), (l("Size", "Rozmiar"), pocket::size(a.size)), (l("Changed", "Zmieniona"), if a.changed > 0 { pocket::when(a.changed) } else { String::new() }), (if a.repo == 3 { l("Rating", "Ocena") } else { l("Licence", "Licencja") }, a.licence.clone()), (l("Author", "Autor"), if matches!(a.repo, 3 | ITCH | JOLT | GIT | ROOT | XPOSED) { self.more.get(3).cloned().unwrap_or_default() } else { String::new() }), (l("From", "Źródło"), from), (l("Package", "Pakiet"), if a.id.contains(':') { String::new() } else { a.id.clone() })] {
            if v.is_empty() {
                continue;
            }
            ui::label(ui, k, REGULAR, 13.5, list.x + 6.0 * s, y + 10.0 * s, c.on_surface_variant, list);
            let v = ui::fit(ui, &v, REGULAR, 13.5, list.w - 110.0 * s);
            let w = kit::text_width(ui, &v, REGULAR, 13.5);
            ui::label(ui, &v, REGULAR, 13.5, list.right() - w - 6.0 * s, y + 10.0 * s, c.on_surface, list);
            y += 27.0 * s;
        }
        self.scroll.fit(area, y - top + 24.0 * s);
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    /// What the phone itself does about such apps, and what it cannot.
    fn paint_help(&mut self, ui: &mut Ui, r: Rect, y: f32, whole: bool) -> f32 {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let mut rows = vec![
            (true, l("Files are checked: Google's hashes, the author's signature", "Pliki są sprawdzane: skróty od Google, podpis autora")),
            (true, l("Adverts and trackers: Network and blocking", "Reklamy i śledzenie: Sieć i blokowanie")),
            (true, l("Contacts and calls can look empty to it", "Kontakty i połączenia mogą być dla niej puste")),
            (true, l("It can get a storage of its own instead of your files", "Może dostać własną pamięć zamiast twoich plików")),
            (true, l("It can be frozen until you open it", "Można ją zamrozić, dopóki jej nie otworzysz")),
            (false, l("What you type into it, it knows", "To, co w niej wpiszesz, zna")),
            (false, l("Trackers built into its own servers get through", "Śledzenie przez jej własne serwery przejdzie")),
        ];
        if whole {
            rows.push((false, l("Purchases in Google Play do not work without an account", "Zakupy w Google Play bez konta nie działają")));
            rows.push((false, l("Some banks and games want Google's own certificate", "Niektóre banki i gry chcą certyfikatu Google")));
        }
        let lines: Vec<(bool, Vec<String>)> = rows.into_iter().map(|(ok, t)| (ok, leafy_shell::notify::wrap_lines(ui.text, t, REGULAR, 13.5 * s, r.w - 62.0 * s, 3))).collect();
        let h = 50.0 * s + lines.iter().map(|v| v.1.len() as f32 * 18.0 * s + 8.0 * s).sum::<f32>() + 58.0 * s;
        let card = Rect::new(r.x, y, r.w, h);
        ui::pane(ui.scene, ui.theme, card, Corners::uniform(ui.theme.r(22.0) * s), ui.theme.card());
        ui::label(ui, l("What the phone can do about it", "Co może z tym zrobić telefon"), BOLD, 15.0, card.x + 18.0 * s, y + 26.0 * s, c.on_surface, r);
        let mut ly = y + 56.0 * s;
        for (ok, t) in lines {
            let tint = if ok { verdict(0).1 } else { verdict(2).1 };
            ui::icon(ui, Rect::new(card.x + 14.0 * s, ly - 11.0 * s, 24.0 * s, 22.0 * s), if ok { g::CHECK } else { g::CLOSE }, 16.0, tint);
            for t in t {
                ui::label(ui, &t, REGULAR, 13.5, card.x + 46.0 * s, ly, c.on_surface, r);
                ly += 18.0 * s;
            }
            ly += 8.0 * s;
        }
        let b = Rect::new(card.x + 14.0 * s, ly - 6.0 * s, card.w - 28.0 * s, 40.0 * s);
        ui::pill_button(ui, "privacy", b, None, l("Open Settings", "Otwórz Ustawienia"), false);
        self.hits.add_in(b, r, Hit::Privacy);
        y + h
    }

    /// Google Play: what it means to take apps from there.
    fn paint_play(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, "Google Play", Some(Hit::Back), &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h - 74.0 * s);
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let mut y = top;
        for (title, text) in [
            ("", l("Apps from Google Play come straight from Google's servers, without an account.", "Aplikacje z Google Play przychodzą wprost z serwerów Google, bez konta.")),
            (l("Mind these", "Uważaj na to"), l("Most of them are closed: only their authors know what they do. Many show adverts, count what you do and send it on. Read what an app asks for, and look first whether there is an open one.", "Większość jest zamknięta: tylko autorzy wiedzą, co robią. Wiele pokazuje reklamy, liczy, co robisz, i wysyła to dalej. Czytaj, o co prosi aplikacja, i sprawdź najpierw, czy jest otwarta.")),
            (l("What Google learns", "Czego dowiaduje się Google"), l("Your network address, the phone's model and system, the words you search for and the apps you fetch. The phone gets a random number that changes every week. Google does not allow fetching apps this way in its terms; it may refuse at any time.", "Adres sieciowy, model i system telefonu, szukane słowa i pobierane aplikacje. Telefon dostaje losowy numer, zmieniany co tydzień. Regulamin Google nie pozwala pobierać aplikacji w ten sposób; w każdej chwili może odmówić.")),
        ] {
            if !title.is_empty() {
                y = Self::title(ui, list, y, title);
            }
            for line in leafy_shell::notify::wrap_lines(ui.text, text, REGULAR, 14.5 * s, list.w - 12.0 * s, 20) {
                ui::label(ui, &line, REGULAR, 14.5, list.x + 6.0 * s, y + 8.0 * s, c.on_surface, list);
                y += 21.0 * s;
            }
            y += 12.0 * s;
        }
        y = self.paint_help(ui, list, y, true);
        self.scroll.fit(list, y - top + 10.0 * s);
        ui::clip_page(ui, at, list);
        let r = Rect::new(list.x, area.bottom() - 64.0 * s, list.w, 52.0 * s);
        ui::pill_button(ui, "playturn", r, None, if self.play_on { l("Turn Google Play off", "Wyłącz Google Play") } else { l("I understand, turn it on", "Rozumiem, włącz") }, !self.play_on);
        self.hits.add(r, Hit::PlayTurn);
    }

    fn read_sources(&mut self) {
        self.names = sys::part("sources", "").lines().filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.get(1)?.parse().ok()?, f.get(2)?.to_string()))
        }).collect();
    }

    /// Repositories and projects one follows, and some worth it.
    fn paint_sources(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Sources", "Źródła"), Some(Hit::Back), &[]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let mut y = top;
        let f = Rect::new(list.x, y, list.w - 58.0 * s, 50.0 * s);
        self.address.paint(ui, "address", f);
        self.hits.add_in(f, list, Hit::Address);
        let b = Rect::new(f.right() + 8.0 * s, y, 50.0 * s, 50.0 * s);
        ui::icon_button(ui, "addthis", b, g::ADD, !self.address.text().is_empty(), true);
        self.hits.add_in(b, list, Hit::AddThis);
        y += 60.0 * s;
        let t = if self.adding.busy() {
            l("Asking…", "Pytam…").to_string()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else {
            l("An F-Droid repository, a project on GitHub, GitLab or Codeberg that puts out apk files, or the address of a game for an emulator (gba, nds, iso, swf, zip…)", "Repozytorium F-Droida, projekt na GitHubie, GitLabie czy Codebergu, który wydaje pliki apk, albo adres gry na emulator (gba, nds, iso, swf, zip…)").into()
        };
        for line in leafy_shell::notify::wrap_lines(ui.text, &t, REGULAR, 13.5 * s, list.w - 12.0 * s, 4) {
            ui::label(ui, &line, REGULAR, 13.5, list.x + 6.0 * s, y + 8.0 * s, c.on_surface_variant, list);
            y += 20.0 * s;
        }
        y += 14.0 * s;
        let all = self.sources.clone().unwrap_or_default();
        for (kind, title) in [("own", l("Added by you", "Dodane przez ciebie")), ("more", l("Worth a look", "Warte uwagi"))] {
            let some: Vec<&[String; 4]> = all.iter().filter(|x| x[0] == kind).collect();
            if some.is_empty() {
                continue;
            }
            y = Self::title(ui, list, y, title);
            for (i, x) in some.iter().enumerate() {
                let r = Rect::new(list.x, y, list.w, 62.0 * s);
                y = r.bottom() + 3.0 * s;
                if r.bottom() < list.y || r.y > list.bottom() {
                    continue;
                }
                ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, some.len(), ui.theme.r(22.0) * s, 5.0 * s), ui.theme.card());
                pocket::two(ui, r, r.x + 18.0 * s, r.right() - 62.0 * s, &x[2], x[3].trim_start_matches("https://"), c.on_surface, false, list);
                let b = Rect::new(r.right() - 52.0 * s, r.y + 10.0 * s, 42.0 * s, 42.0 * s);
                let own = kind == "own";
                ui::icon_button(ui, &format!("src{}", x[1]), b, if own { g::DELETE } else { g::ADD }, false, true);
                self.hits.add_in(b, list, if own { Hit::Drop(x[1].clone()) } else { Hit::Add(x[1].clone()) });
            }
            y += 14.0 * s;
        }
        self.scroll.fit(list, y - top + 16.0 * s);
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }

    fn paint_given(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        pocket::head(ui, &mut self.hits, &mut area, l("Install", "Instalacja"), Some(Hit::Leave), &[]);
        let Some(Some(a)) = self.given.clone() else {
            ui::label_centered(ui, l("Reading the file…", "Czytam plik…"), REGULAR, 16.0, area, c.on_surface_variant);
            return;
        };
        if a.id.is_empty() {
            pocket::empty(ui, area, g::WARNING, l("This file holds no app that could be installed", "W tym pliku nie ma aplikacji do zainstalowania"), "");
            return;
        }
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h - 74.0 * s);
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let d = Rect::new(list.x + (list.w - 92.0 * s) * 0.5, top + 6.0 * s, 92.0 * s, 92.0 * s);
        let module = a.id.strip_prefix("module:").map(str::to_string);
        match if module.is_some() { None } else { self.pics.get("app", "") } {
            _ if module.is_some() => {
                ui.scene.push_solid(d, d.w * 0.24, c.secondary_container);
                ui::icon(ui, d, g::EXTENSION, 44.0, c.on_secondary_container);
            }
            Some(p) => drop(ui.scene.push_image(d, d.w * 0.24, p)),
            None => drop(ui.scene.push_solid(d, d.w * 0.24, c.secondary_container)),
        }
        let name = ui::fit(ui, &a.name, BOLD, 22.0, list.w);
        ui::label_centered(ui, &name, BOLD, 22.0, Rect::new(list.x, d.bottom() + 12.0 * s, list.w, 30.0 * s), c.on_surface);
        ui::label_centered(ui, if module.is_some() { &a.author } else { &a.id }, REGULAR, 13.0, Rect::new(list.x, d.bottom() + 42.0 * s, list.w, 20.0 * s), c.on_surface_variant);
        let v = if a.old.is_empty() || a.old == a.version { a.version.clone() } else { format!("{} {} {}", a.old, l("to", "na"), a.version) };
        ui::label_centered(ui, &format!("{v} · {}", pocket::size(a.size)), REGULAR, 14.0, Rect::new(list.x, d.bottom() + 64.0 * s, list.w, 22.0 * s), c.on_surface);
        let mut y = d.bottom() + 102.0 * s;
        let mut warn = Vec::new();
        if !a.same {
            warn.push(l("Signed by someone else than the installed one. Remove that one first, its data goes with it.", "Podpisał ją ktoś inny niż zainstalowaną. Najpierw usuń tamtą, razem z jej danymi."));
        } else if a.code < a.old_code {
            warn.push(l("Older than the installed one. Remove that one first.", "Starsza niż zainstalowana. Najpierw usuń tamtą."));
        }
        let (points, seen) = signs(&a.signs);
        let virus = points >= 4;
        let found = format!("{} {}", if virus { l("This looks like a virus. Do not install it unless you are sure who made it.", "To wygląda jak wirus. Nie instaluj, jeśli nie masz pewności, kto to zrobił.") } else { l("Something here is unusual, though good apps have it too.", "Coś tu jest nietypowe, choć zdarza się też dobrym aplikacjom.") },
            seen.iter().map(|t| format!("{t}.")).collect::<Vec<_>>().join(" "));
        if points >= 2 {
            warn.push(&found);
        }
        if !self.note.is_empty() {
            warn.push(&self.note);
        }
        for w in warn {
            let lines = leafy_shell::notify::wrap_lines(ui.text, w, REGULAR, 14.0 * s, list.w - 64.0 * s, 12);
            let r = Rect::new(list.x, y, list.w, lines.len() as f32 * 20.0 * s + 22.0 * s);
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(20.0 * s), c.error_container);
            ui::icon(ui, Rect::new(r.x + 8.0 * s, r.y, 36.0 * s, r.h), g::WARNING, 21.0, c.on_error_container);
            for (k, t) in lines.iter().enumerate() {
                ui::label(ui, t, REGULAR, 14.0, r.x + 50.0 * s, r.y + 21.0 * s + k as f32 * 20.0 * s, c.on_error_container, list);
            }
            y = r.bottom() + 8.0 * s;
        }
        for t in leafy_shell::notify::wrap_lines(ui.text, &a.about, REGULAR, 14.0 * s, list.w - 12.0 * s, 8) {
            ui::label(ui, &t, REGULAR, 14.0, list.x + 6.0 * s, y + 8.0 * s, c.on_surface, list);
            y += 20.0 * s;
        }
        if !a.about.is_empty() {
            y += 10.0 * s;
        }
        let mut anti = Vec::new();
        if self.given_wild {
            anti.push("Unseen".to_string());
        }
        if module.is_some() {
            anti.push("Root".to_string());
        }
        let (level, why) = risk(&a.perms, &anti, a.target);
        y = Self::paint_risk(ui, list, y, if module.is_some() { 3 } else { level }, &why, list);
        self.scroll.fit(list, y - top + 10.0 * s);
        ui::clip_page(ui, at, list);
        let r = Rect::new(list.x, area.bottom() - 64.0 * s, list.w, 52.0 * s);
        if self.given_done && module.is_some() {
            ui::label_centered(ui, l("Installed. It works after a restart.", "Zainstalowany. Zadziała po ponownym uruchomieniu."), BOLD, 14.0, r, c.primary);
        } else if self.given_done {
            key(ui, "run", r, l("Open", "Otwórz"), true);
            self.hits.add(r, Hit::Run(a.id));
        } else if self.doing.contains_key("given") {
            self.wavy(ui, r, None, l("Installing…", "Instaluję…"));
        } else if virus && a.same && a.code >= a.old_code {
            // Leaving is the big one; going on is there, but asks to be meant.
            let half = (r.w - 8.0 * s) * 0.5;
            let (stay, go) = (Rect::new(r.x, r.y, half, r.h), Rect::new(r.x + half + 8.0 * s, r.y, half, r.h));
            ui::pill_button(ui, "anyway", stay, None, l("Install anyway", "Mimo to zainstaluj"), false);
            self.hits.add(stay, Hit::Install);
            key(ui, "leave", go, l("Do not install", "Nie instaluj"), true);
            self.hits.add(go, Hit::Leave);
        } else if a.same && a.code >= a.old_code {
            key(ui, "install", r, if a.old.is_empty() { l("Install", "Zainstaluj") } else { l("Update", "Zaktualizuj") }, true);
            self.hits.add(r, Hit::Install);
        } else {
            ui::pill_button(ui, "removeold", r, Some(g::DELETE), l("Remove the installed one", "Usuń zainstalowaną"), true);
            self.hits.add(r, Hit::Remove(a.id));
        }
    }

    fn paint_page(&mut self, ui: &mut Ui, mut area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        let title = [l("Store", "Sklep"), l("Apps", "Aplikacje"), l("Yours", "Twoje")][self.tab];
        pocket::head(ui, &mut self.hits, &mut area, title, None, &[(g::ADD, Hit::Sources), (g::REFRESH, Hit::Sync)]);
        let list = Rect::new(area.x + PAD * s, area.y, area.w - 2.0 * PAD * s, area.h);
        if self.items.len() <= self.own.len() && (self.tab != 2 || self.gone.is_empty()) {
            let t = match self.sync {
                Some((n, p)) => format!("{}  {p}%", if n == 0 { l("Fetching F-Droid's list…", "Pobieram listę F-Droida…") } else if n == 1 { l("Fetching IzzyOnDroid's list…", "Pobieram listę IzzyOnDroid…") } else { l("Fetching microG's list…", "Pobieram listę microG…") }),
                None if self.list.busy() => String::new(),
                None => l("The list of apps could not be fetched. Check the connection and try again.", "Nie udało się pobrać listy aplikacji. Sprawdź połączenie i spróbuj ponownie.").into(),
            };
            if !t.is_empty() {
                pocket::empty(ui, list, g::STORE, &t, "");
            }
            return;
        }
        let at = ui.scene.cmds.len();
        let top = list.y - self.scroll.at;
        let mut y = top;
        match self.tab {
            0 => {
                if let Some((_, p)) = self.sync {
                    ui.scene.push_solid(Rect::new(list.x, y, list.w, 4.0 * s), 2.0 * s, c.on_surface.with_alpha(0.1));
                    ui.scene.push_solid(Rect::new(list.x, y, list.w * p as f32 / 100.0, 4.0 * s), 2.0 * s, c.primary);
                    y += 12.0 * s;
                }
                if !self.own.is_empty() {
                    let mine: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].repo == 9 && !self.have.contains_key(&self.items[*i].id)).collect();
                    if !mine.is_empty() {
                        y = Self::title(ui, list, y, "LeafyUI");
                        y = self.rows(ui, list, y, &mine) + 8.0 * s;
                    }
                }
                // The two that stand in for Google's: signing in, push, maps.
                if self.items.iter().any(|i| i.repo == 2) && MICROG.iter().any(|m| !self.have.contains_key(*m)) {
                    let r = Rect::new(list.x, y, list.w, 92.0 * s);
                    ui::pane(ui.scene, ui.theme, r, leafy_render::Corners::uniform(24.0 * s), ui.theme.card());
                    let bw = kit::text_width(ui, l("Install", "Zainstaluj"), BOLD, 14.0) + 32.0 * s;
                    let b = Rect::new(r.right() - bw - 14.0 * s, r.y + 25.0 * s, bw, 42.0 * s);
                    ui::label(ui, "microG", BOLD, 17.0, r.x + 20.0 * s, r.y + 24.0 * s, c.on_surface, r);
                    for (i, t) in [l("Google account, push and maps", "Konto Google, push i mapy"), l("without Google's own apps", "bez aplikacji Google")].into_iter().enumerate() {
                        let t = ui::fit(ui, t, REGULAR, 13.0, b.x - r.x - 28.0 * s);
                        ui::label(ui, &t, REGULAR, 13.0, r.x + 20.0 * s, r.y + (48.0 + 19.0 * i as f32) * s, c.on_surface_variant, r);
                    }
                    let busy = MICROG.iter().any(|m| self.doing.contains_key(*m));
                    ui::pill_button(ui, "microg", b, None, if busy { "…" } else { l("Install", "Zainstaluj") }, !busy);
                    if !busy {
                        self.hits.add_in(b, list, Hit::Google);
                    }
                    y = r.bottom() + 14.0 * s;
                }
                // Good open ones to begin with, that are not here yet.
                const PICKS: [&str; 14] = [
                    "com.better.nothing.music.vizualizer",
                    "org.schabi.newpipe", "org.videolan.vlc", "org.thunderbird.android", "net.osmand.plus", "com.beemdevelopment.aegis", "org.telegram.messenger", "com.kunzisoft.keepass.libre",
                    "org.localsend.localsend_app", "de.danoeh.antennapod", "org.kde.kdeconnect_tp", "com.nextcloud.client", "org.mozilla.fennec_fdroid", "org.breezyweather",
                ];
                let picks: Vec<usize> = PICKS.iter().filter_map(|p| self.by.get(*p).copied()).filter(|i| !self.have.contains_key(&self.items[*i].id)).take(6).collect();
                y = Self::title(ui, list, y, l("Worth having", "Warto mieć"));
                y = self.rows(ui, list, y, &picks) + 8.0 * s;
                y = Self::title(ui, list, y, l("Categories", "Kategorie"));
                let mut x = list.x;
                for i in 0..self.cats.len() {
                    let t = cat_name(&self.cats[i].0).to_string();
                    let w = kit::text_width(ui, &t, BOLD, 13.0) + 24.0 * s;
                    if x + w > list.right() {
                        x = list.x;
                        y += 40.0 * s;
                    }
                    let r = kit::chip(ui, &format!("c{i}"), x, y, &t, false);
                    self.hits.add_in(r, list, Hit::Cat(i));
                    x = r.right() + 7.0 * s;
                }
                y += 52.0 * s;
                y = Self::title(ui, list, y, l("Modules", "Moduły"));
                let mut x = list.x;
                for (k, repo) in [(l("For root", "Dla roota"), ROOT), ("Xposed", XPOSED)] {
                    let r = kit::chip(ui, &format!("mods{repo}"), x, y, k, false);
                    self.hits.add_in(r, list, Hit::Mods(repo));
                    x = r.right() + 7.0 * s;
                }
                y += 52.0 * s;
                y = Self::title(ui, list, y, l("Changed lately", "Ostatnio zmienione"));
                let mut new: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].anti.is_empty()).collect();
                new.sort_by_key(|i| -self.items[*i].changed);
                new.truncate(12);
                y = self.rows(ui, list, y, &new);
            }
            1 => {
                let f = Rect::new(list.x, y, list.w - 58.0 * s, 50.0 * s);
                self.search.paint(ui, "search", f);
                self.hits.add_in(f, list, Hit::Field);
                let b = Rect::new(f.right() + 8.0 * s, y, 50.0 * s, 50.0 * s);
                ui::icon_button(ui, "sift", b, g::TUNE, self.sifting || self.sift != [0; 5], true);
                self.hits.add_in(b, list, Hit::Sift);
                y += 58.0 * s;
                if self.sifting {
                    y = self.paint_sift(ui, list, y + 4.0 * s);
                }
                if let Some(k) = self.cat {
                    let t = format!("{}  ×", cat_name(&self.cats[k].0));
                    let r = kit::chip(ui, "cat", list.x, y, &t, true);
                    self.hits.add_in(r, list, Hit::Cat(k));
                    y += 42.0 * s;
                }
                let all = std::mem::take(&mut self.shown);
                let words = self.search.text().trim().to_string();
                if !words.is_empty() && matches!(self.sift[0], 0 | PLAY) {
                    let r = Rect::new(list.x, y, list.w, 58.0 * s);
                    let ink = pocket::plate(ui, "play", r, Corners::uniform(ui.theme.r(20.0) * s), false);
                    ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y, 44.0 * s, r.h), g::STOREFRONT, 23.0, c.primary);
                    let (t, u) = if self.seek.busy() {
                        (l("Asking Google Play…", "Pytam Google Play…").to_string(), String::new())
                    } else if !self.play_note.is_empty() {
                        ("Google Play".into(), self.play_note.clone())
                    } else if self.play_on {
                        (l("Look in Google Play", "Szukaj w Google Play").into(), if self.sought == words { self.tally() } else { format!("„{words}”") })
                    } else {
                        (l("Google Play is off", "Google Play jest wyłączony").into(), l("What it means to turn it on", "Co oznacza włączenie").into())
                    };
                    pocket::two(ui, r, r.x + 62.0 * s, r.right() - 56.0 * s, &t, &u, ink, true, list);
                    self.hits.add_in(r, list, if self.play_on { Hit::Play } else { Hit::PlayPage });
                    if self.play_on {
                        let b = Rect::new(r.right() - 50.0 * s, r.y + 8.0 * s, 42.0 * s, 42.0 * s);
                        ui::icon_button(ui, "playpage", b, g::INFO, false, true);
                        self.hits.add_in(b, list, Hit::PlayPage);
                    }
                    y = r.bottom() + 10.0 * s;
                }
                if !words.is_empty() && matches!(self.sift[0], 0 | 4 | 5) {
                    let r = Rect::new(list.x, y, list.w, 58.0 * s);
                    let ink = pocket::plate(ui, "wild", r, Corners::uniform(ui.theme.r(20.0) * s), false);
                    ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y, 44.0 * s, r.h), g::SPORTS_ESPORTS, 23.0, c.primary);
                    let u = if self.wild_seek.busy() {
                        l("Asking…", "Pytam…").to_string()
                    } else if !self.wild_note.is_empty() {
                        self.wild_note.clone()
                    } else if self.wild_sought == words {
                        format!("{}: {}", l("Found", "Znaleziono"), self.wild_found.len())
                    } else {
                        format!("„{words}”")
                    };
                    pocket::two(ui, r, r.x + 62.0 * s, r.right() - 16.0 * s, l("Games on itch.io and Game Jolt", "Gry w itch.io i Game Jolt"), &u, ink, true, list);
                    self.hits.add_in(r, list, Hit::Wild);
                    y = r.bottom() + 10.0 * s;
                }
                let wild: Vec<usize> = if self.wild_sought == words { self.wild_found.iter().filter_map(|i| self.by.get(i).copied()).filter(|i| self.passes(&self.items[*i])).collect() } else { Vec::new() };
                for repo in [ITCH, JOLT] {
                    let some: Vec<usize> = wild.iter().copied().filter(|i| self.items[*i].repo == repo).collect();
                    if !some.is_empty() {
                        y = Self::title(ui, list, y, SOURCES.iter().find(|x| x.1 == repo).map_or("", |x| x.0));
                        y = self.rows(ui, list, y, &some) + 8.0 * s;
                    }
                }
                let found: Vec<usize> = if self.sought == words { self.found.iter().filter_map(|i| self.by.get(i).copied()).filter(|i| self.passes(&self.items[*i])).collect() } else { Vec::new() };
                if !found.is_empty() {
                    if !all.is_empty() {
                        // The open ones first; a few of them are enough here.
                        let few: Vec<usize> = all.iter().copied().take(3).collect();
                        y = Self::title(ui, list, y, l("Open apps", "Otwarte aplikacje"));
                        y = self.rows(ui, list, y, &few) + 8.0 * s;
                    }
                    y = Self::title(ui, list, y, "Google Play");
                    y = self.rows(ui, list, y, &found);
                    self.shown = all;
                    self.scroll.fit(list, y - top + 16.0 * s);
                    ui::clip_page(ui, at, list);
                    self.scroll.bar(ui);
                    return;
                }
                if all.is_empty() && wild.is_empty() {
                    let t = if self.sift[0] == PLAY && words.is_empty() { l("Write what to look for in Google Play", "Wpisz, czego szukać w Google Play") } else if !self.mods_note.is_empty() { &self.mods_note } else { l("Nothing found", "Nic nie znaleziono") };
                    ui::label(ui, t, REGULAR, 15.0, list.x + 8.0 * s, y + 16.0 * s, c.on_surface_variant, list);
                }
                y = self.rows(ui, list, y, &all);
                self.shown = all;
            }
            _ => {
                if !self.updates.is_empty() {
                    y = Self::title(ui, list, y, l("To update", "Do aktualizacji"));
                    let w = 160.0 * s;
                    let b = Rect::new(list.right() - w, y - 38.0 * s, w, 34.0 * s);
                    ui::pill_button(ui, "all", b, None, l("Update all", "Aktualizuj wszystkie"), true);
                    self.hits.add_in(b, list, Hit::All);
                    let all = self.updates.clone();
                    y = self.rows(ui, list, y, &all) + 8.0 * s;
                } else {
                    let r = Rect::new(list.x, y, list.w, 60.0 * s);
                    ui::pane(ui.scene, ui.theme, r, Corners::uniform(20.0 * s), ui.theme.card());
                    ui::icon(ui, Rect::new(r.x + 10.0 * s, r.y, 40.0 * s, r.h), g::CHECK, 22.0, c.primary);
                    ui::label(ui, l("Everything is up to date", "Wszystko jest aktualne"), BOLD, 15.0, r.x + 58.0 * s, r.y + r.h * 0.5, c.on_surface, list);
                    y += 70.0 * s;
                }
                if !self.shown.is_empty() {
                    y = Self::title(ui, list, y, l("Installed", "Zainstalowane"));
                    let all = std::mem::take(&mut self.shown);
                    y = self.rows(ui, list, y, &all);
                    self.shown = all;
                }
                if !self.gone.is_empty() {
                    y = Self::title(ui, list, y + 8.0 * s, l("Uninstalled, still in the phone", "Odinstalowane, wciąż w telefonie"));
                    let gone = self.gone.clone();
                    for (k, (id, name)) in gone.iter().enumerate() {
                        let r = Rect::new(list.x, y, list.w, 70.0 * s);
                        y += 73.0 * s;
                        if r.y > list.bottom() || r.bottom() < list.y {
                            continue;
                        }
                        let ink = pocket::plate(ui, &format!("g{id}"), r, ui::row_corners(k, gone.len(), ui.theme.r(20.0) * s, 5.0 * s), false);
                        let d = Rect::new(r.x + 11.0 * s, r.y + 10.0 * s, 50.0 * s, 50.0 * s);
                        if let Some(p) = self.pics.get("app", id) {
                            ui.scene.push_image(d, d.w * 0.24, p);
                        }
                        let w = 92.0 * s;
                        pocket::two(ui, r, d.right() + 13.0 * s, r.right() - w - 18.0 * s, name, id, ink, true, list);
                        let b = Rect::new(r.right() - w - 10.0 * s, r.y + 18.0 * s, w, 34.0 * s);
                        if self.doing.contains_key(id) {
                            self.wavy(ui, b, None, l("Installing", "Instaluję"));
                        } else {
                            key(ui, &format!("back{id}"), b, l("Install", "Zainstaluj"), true);
                            self.hits.add_in(b, list, Hit::Return(id.clone()));
                        }
                    }
                }
            }
        }
        self.scroll.fit(list, y - top + 16.0 * s);
        ui::clip_page(ui, at, list);
        self.scroll.bar(ui);
    }
}

impl App for Store {
    fn app_id(&self) -> &'static str {
        "leafy-store"
    }
    fn title(&self) -> String {
        l("Store", "Sklep").into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        self.hits.clear();
        self.waves = false;
        let start = ui.scene.cmds.len();
        if self.given.is_some() {
            self.paint_given(ui, area);
            self.slide.apply(ui, start);
        } else if self.sources.is_some() {
            self.paint_sources(ui, area);
        } else if self.play_page {
            self.paint_play(ui, area);
            self.slide.apply(ui, start);
        } else if let Some(i) = self.open {
            self.paint_app(ui, area, i);
            self.slide.apply(ui, start);
        } else {
            let mut rest = area;
            let tabs = ui::nav_bar(ui, &mut rest, &[(l("Start", "Start"), g::STORE), (l("Apps", "Aplikacje"), g::APPS), (l("Yours", "Twoje"), g::DOWNLOAD)], self.tab);
            let start = ui.scene.cmds.len();
            self.paint_page(ui, rest);
            self.slide.apply(ui, start);
            for (i, r) in tabs.into_iter().enumerate() {
                self.hits.add(r, Hit::Tab(i));
                if i == 2 && !self.updates.is_empty() {
                    let s = ui.scale;
                    let b = Rect::new(r.x + r.w * 0.5 + 10.0 * s, r.y + 8.0 * s, 20.0 * s, 20.0 * s);
                    let c = ui.theme.roles.clone();
                    ui.scene.push_solid(b, 10.0 * s, c.error);
                    ui::label_centered(ui, &self.updates.len().min(99).to_string(), BOLD, 10.5, b, c.on_error);
                }
            }
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if self.scroll.event(cx, ev) {
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if self.tab == 1 && self.open.is_none() && self.given.is_none() {
                    self.search.press(cx, *x, *y);
                }
                if self.sources.is_some() {
                    self.address.press(cx, *x, *y);
                }
                if self.pressed == Some(Hit::Field) {
                    cx.cursor = Cursor::Text;
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if self.scroll.dragged() {
                    return;
                }
                if let Some(h) = self.hits.at(*x, *y).filter(|h| was.as_ref() == Some(h)) {
                    self.act(h);
                }
            }
            Ev::Leave => self.pressed = None,
            Ev::Key(k) if k.sym == sym::ESCAPE => self.back(),
            Ev::Key(k) if self.sources.is_some() => {
                if matches!(k.sym, sym::RETURN | sym::KP_ENTER) { self.act(Hit::AddThis) } else { drop(self.address.key(cx, k)) }
            }
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) && self.tab == 1 && self.open.is_none() && !self.play_page => {
                self.ask_play();
                sys::call_bool("setKeyboard", false);
            }
            Ev::Key(k) if self.tab == 1 && self.open.is_none() => {
                if self.search.key(cx, k) {
                    self.scroll.at = 0.0;
                    self.filter();
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.slide.moving() || self.waves
    }
    fn wakeup(&self) -> Option<Duration> {
        let busy = self.seek.busy() || self.wild_seek.busy() || self.mods_seek.busy() || self.adding.busy() || self.info.busy() || self.list.busy() || self.leafy.busy() || self.pics.have.len() < self.pics.asked.len();
        Some(Duration::from_millis(if busy { 80 } else { 60_000 }))
    }
    fn poll(&mut self) -> bool {
        let mut any = self.pics.poll();
        if let Some(v) = self.list.take() {
            self.items = v;
            self.settle();
            any = true;
        }
        if let Some((q, v)) = self.seek.take() {
            match v {
                Ok(v) => {
                    self.found = v.iter().map(|a| a.id.clone()).collect();
                    let exact = v.len() == 1 && v[0].id == q;
                    self.learn(v);
                    if exact {
                        if let Some(i) = self.by.get(&q).copied() {
                            self.enter(i);
                        }
                    }
                }
                Err(e) => self.play_note = e,
            }
            any = true;
        }
        if let Some((_, v)) = self.wild_seek.take() {
            match v {
                Ok(v) => {
                    self.wild_found = v.iter().map(|a| a.id.clone()).collect();
                    self.learn(v);
                }
                Err(e) => self.wild_note = e,
            }
            any = true;
        }
        if let Some((repo, v)) = self.mods_seek.take() {
            match v {
                Ok(v) => {
                    self.mods_note.clear();
                    self.mods.retain(|a| a.repo != repo);
                    self.mods.extend(v);
                    self.settle();
                }
                Err(e) => self.mods_note = e,
            }
            // The other one may have been chosen meanwhile.
            self.mods_ask();
            any = true;
        }
        if let Some(v) = self.adding.take() {
            if self.sources.is_some() {
                let kept = self.kept;
                self.act(Hit::Sources);
                self.kept = kept;
            }
            match v {
                Ok(name) => {
                    self.note = format!("{}: {name}", l("Added", "Dodano"));
                    self.address.edit.set("");
                    self.leafy.start(theirs);
                }
                Err(e) => self.note = e,
            }
            any = true;
        }
        if let Some(v) = self.info.take() {
            match v {
                Ok(v) => {
                    self.learn(v);
                    if let Some(i) = self.open.filter(|i| matches!(self.items[*i].repo, 3 | ITCH | JOLT)) {
                        self.more = self.items[i].page.clone();
                    }
                }
                Err(e) => self.note = e,
            }
            any = true;
        }
        if let Some(v) = self.leafy.take() {
            self.own = v;
            self.settle();
            any = true;
        }
        any
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        let (id, rest) = arg.split_once('\t').unwrap_or((arg, ""));
        match verb {
            "sync" => {
                let (n, p) = arg.split_once(' ').unwrap_or(("0", "0"));
                self.sync = Some((n.parse().unwrap_or(0), p.parse().unwrap_or(0)));
            }
            "index" => {
                self.sync = None;
                if arg == "1" {
                    self.read();
                }
            }
            "load" => drop(self.doing.insert(id.into(), Doing::Loads(rest.parse().unwrap_or(0)))),
            // Fetched from where nobody checks: first the page that does.
            "wild" => {
                self.doing.remove(id);
                self.note.clear();
                self.kept = self.scroll.at;
                self.scroll = Scroll::default();
                self.slide.moved(true);
                self.given = Some(None);
                self.given_wild = true;
                self.told("given\n");
            }
            "installing" => drop(self.doing.insert(id.into(), Doing::Installs)),
            "done" | "failed" => {
                self.doing.remove(id);
                if verb == "failed" {
                    // Its page says why, where a list has no room to.
                    let i = self.by.get(id).copied().filter(|i| matches!(self.items[*i].repo, ITCH | JOLT | GIT | ROOT | XPOSED));
                    if let Some(i) = i.filter(|_| self.open.is_none() && self.given.is_none() && self.sources.is_none()) {
                        self.enter(i);
                    }
                    self.note = rest.replace('\u{2028}', " ");
                } else if id == "given" {
                    self.given_done = true;
                }
                self.look();
                self.filter();
                self.next();
            }
            // Someone may have left the page while the file was read.
            "given" if self.given.is_some() => {
                let t = sys::part("given", "");
                let f: Vec<&str> = t.split('\t').collect();
                let n = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                self.pics.asked.remove("app");
                self.pics.have.remove("app");
                self.given_done = false;
                self.given = Some(Some(if f.len() > 9 {
                    Given { id: f[0].into(), name: f[1].into(), version: f[2].into(), code: n(3), size: n(4), target: n(5) as i32, perms: f[6].split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect(), old: f[7].into(), old_code: n(8), same: f[9] == "1", author: f.get(10).unwrap_or(&"").to_string(), about: f.get(11).unwrap_or(&"").to_string(), signs: f.get(12).unwrap_or(&"").to_string() }
                } else {
                    Given::default()
                }));
            }
            // Back from Android's own question: maybe removed, maybe allowed.
            "allowed" => {
                self.look();
                if let Some(i) = self.want.take().filter(|_| !sys::part("may", "").is_empty()) {
                    if i == usize::MAX { self.act(Hit::Install) } else { self.get(i) }
                }
            }
            "shown" => {
                self.look();
                self.filter();
                if matches!(self.given, Some(Some(_))) && !self.given_done && self.doing.is_empty() {
                    self.told("given\n");
                }
            }
            // A game went to the home screen.
            "game" => {
                self.given = None;
                self.act(Hit::Sources);
                self.note = format!("{}: {arg}", l("Added", "Dodano"));
            }
            "open" => {
                self.sources = None;
                if arg == "file" {
                    self.given = Some(None);
                    self.given_wild = false;
                    self.note.clear();
                    self.scroll = Scroll::default();
                } else if let Some(id) = arg.strip_prefix("app ").or_else(|| arg.strip_prefix("find ")) {
                    self.given = None;
                    self.find = Some(id.into());
                    if !self.items.is_empty() {
                        self.settle();
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_by_name() {
        assert!(later("2.13.0", "2.9") && later("4.3", "4.2-beta") && !later("4.3", "4.3") && !later("4.3", "4.10"));
    }

    #[test]
    fn signs_of_a_virus() {
        let (n, why) = signs("4 eyes_sms unknown_sign");
        assert!(n == 4 && why.len() == 1);
        assert_eq!(signs("").0, 0);
    }

    #[test]
    fn what_an_app_can_do() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(risk(&p(&["VIBRATE"]), &[], 35).0, 0);
        assert_eq!(risk(&p(&["INTERNET", "CAMERA"]), &[], 35).0, 1);
        assert_eq!(risk(&p(&["INTERNET", "READ_SMS", "ACCESS_BACKGROUND_LOCATION"]), &p(&["Tracking"]), 35).0, 3);
    }
}
