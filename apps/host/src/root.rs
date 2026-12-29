//! LeafyAOSP's installer: root with APatch's engine, then everything else.

use crate::app::{sym, App, Cx, Ev, Ui, BTN_LEFT};
use crate::g;
use crate::kit::{self, Hits, Line, Scroll};
use crate::pocket::{self, l, Answer, Ask, PAD};
use crate::sys;
use crate::ui::{self, BOLD, REGULAR};
use leafy_core::layout::Rect;
use leafy_render::Corners;
use std::time::Instant;

#[derive(Clone, PartialEq, Debug)]
enum Hit {
    Pick,
    Lineage,
    Url,
    Field,
    Fetch,
    Own,
    Menu,
    Copy,
    Again,
    Install,
    Restart,
    Stop,
    Sure,
    Flash,
    Next,
    Undo,
    Undone,
    Leave,
}

#[derive(Clone, PartialEq, Debug)]
enum At {
    /// No root of ours: an image is to be chosen.
    Fresh,
    /// The image waits in Downloads for a computer.
    Patched,
    /// The kernel knows us; Leafy is not in yet.
    Rooted,
    /// Something runs: patching, installing, flashing.
    Works(&'static str, &'static str),
    /// In, and seen after the next start.
    Waits,
    Off,
    On,
}

pub struct Root {
    at: At,
    kernel: String,
    apatch: String,
    linux: String,
    slots: bool,
    image: String,
    first: String,
    chip: String,
    /// Its name at LineageOS, when this is an official build.
    device: String,
    ready: bool,
    /// Installing goes through another root manager.
    other: bool,
    log: Vec<String>,
    trouble: String,
    url: Option<Line>,
    ask: Option<Ask<Hit>>,
    scroll: Scroll,
    note: Option<(String, Instant)>,
    hits: Hits<Hit>,
    pressed: Option<Hit>,
    since: Instant,
}

impl Root {
    pub fn new() -> Root {
        let mut r = Root {
            at: At::Fresh,
            kernel: String::new(),
            apatch: String::new(),
            linux: String::new(),
            slots: false,
            image: String::new(),
            first: String::new(),
            chip: String::new(),
            device: String::new(),
            ready: true,
            other: false,
            log: Vec::new(),
            trouble: String::new(),
            url: None,
            ask: None,
            scroll: Scroll::default(),
            note: None,
            hits: Hits::new(),
            pressed: None,
            since: Instant::now(),
        };
        r.look();
        r
    }

    fn look(&mut self) {
        let text = sys::part("state", "");
        let f: Vec<String> = text.trim_end_matches('\n').split('\t').map(str::to_string).collect();
        if f.len() < 11 {
            return;
        }
        self.kernel = f[0].clone();
        self.apatch = f[2].trim().into();
        self.linux = f[3].clone();
        self.slots = !f[4].is_empty();
        self.image = f[5].clone();
        self.first = f[6].clone();
        self.chip = f[7].clone();
        self.device = f[10].clone();
        self.ready = f[8] == "1" && f[9] == "1";
        self.at = match (self.kernel.is_empty(), f[1].as_str()) {
            (true, _) if self.image.is_empty() => At::Fresh,
            (true, _) => At::Patched,
            (_, "wait") => At::Waits,
            (_, "off") => At::Off,
            (_, "on") => At::On,
            _ => At::Rooted,
        };
    }

    fn work(&mut self, what: (&'static str, &'static str), verb: &str, arg: &str) {
        self.log.clear();
        self.trouble.clear();
        self.url = None;
        self.at = At::Works(what.0, what.1);
        sys::call_bool("setKeyboard", false);
        sys::part(verb, arg);
    }

    fn act(&mut self, h: Hit) {
        match h {
            Hit::Pick => drop(sys::part("pick", "")),
            Hit::Lineage => self.work((l("Preparing the image", "Przygotowuję obraz"), "patch"), "patch", "lineage"),
            Hit::Url => {
                let mut line = Line::new("", "https://…/rom.zip", g::LINK);
                line.focused = true;
                self.url = Some(line);
                sys::call_bool("setKeyboard", true);
            }
            Hit::Field => drop(sys::call_bool("setKeyboard", true)),
            Hit::Fetch => {
                let u = self.url.as_ref().map(|u| u.text().trim().to_string()).unwrap_or_default();
                if !u.starts_with("https://") {
                    return self.note = Some((l("The address starts with https://", "Adres zaczyna się od https://").into(), Instant::now()));
                }
                self.work((l("Preparing the image", "Przygotowuję obraz"), "patch"), "patch", &u);
            }
            Hit::Own => {
                self.other = true;
                self.work((l("Installing LeafyAOSP", "Instaluję LeafyAOSP"), "install"), "install", "su");
            }
            Hit::Install => {
                self.other = false;
                self.work((l("Installing LeafyAOSP", "Instaluję LeafyAOSP"), "install"), "install", "");
            }
            Hit::Copy => {
                sys::call_text("copy", &self.command());
                self.note = Some((l("Copied", "Skopiowano").into(), Instant::now()));
            }
            Hit::Again => {
                sys::part("forget", "");
                self.look();
            }
            Hit::Restart => drop(sys::part("restart", if self.other { "su" } else { "" })),
            Hit::Stop => {
                sys::part("stop", "");
                self.look();
            }
            Hit::Sure => self.work((l("Preparing the image", "Przygotowuję obraz"), "patch"), "sure", ""),
            Hit::Flash => self.work((l("Writing the kernel", "Zapisuję jądro"), "flash"), "flash", ""),
            Hit::Next => self.work((l("Writing the kernel", "Zapisuję jądro"), "flash"), "flash", "next"),
            Hit::Undo => {
                self.ask = Some(Ask::new(
                    l("Remove root and LeafyAOSP?", "Usunąć roota i LeafyAOSP?"),
                    l("The kernel becomes what it was, and every module goes away. Your files stay.", "Jądro wróci do poprzedniego stanu, a wszystkie moduły znikną. Twoje pliki zostaną."),
                    vec![(g::DELETE, l("Remove", "Usuń").into(), Hit::Undone), (g::CLOSE, l("Leave it", "Zostaw").into(), Hit::Leave)],
                ))
            }
            Hit::Undone => self.work((l("Removing root", "Usuwam roota"), "flash"), "undo", ""),
            Hit::Leave => {}
            Hit::Menu => {
                let mut rows = vec![(g::REFRESH, l("Write the kernel part again", "Zapisz część jądra od nowa").to_string(), Hit::Flash)];
                if self.slots {
                    rows.push((g::UPDATE, l("After a system update, before the restart", "Po aktualizacji systemu, przed restartem").into(), Hit::Next));
                }
                rows.push((g::PACKAGE_2, l("Install LeafyAOSP again", "Zainstaluj LeafyAOSP od nowa").into(), Hit::Install));
                rows.push((g::DELETE, l("Remove root and LeafyAOSP", "Usuń roota i LeafyAOSP").into(), Hit::Undo));
                self.ask = Some(Ask::new("", "", rows));
            }
        }
    }

    fn command(&self) -> String {
        format!("fastboot flash boot {}", self.image)
    }

    /// Lines of text from `y` down; returns where they end.
    fn text(ui: &mut Ui, page: Rect, y: f32, words: &str) -> f32 {
        let s = ui.scale;
        let c = ui.theme.roles.on_surface_variant;
        let mut y = y;
        for line in leafy_shell::notify::wrap_lines(ui.text, words, REGULAR, 14.5 * s, page.w - 8.0 * s, 12) {
            ui::label(ui, &line, REGULAR, 14.5, page.x + 4.0 * s, y + 11.0 * s, c, page);
            y += 21.0 * s;
        }
        y
    }

    /// One of the three steps; `k`: 0 to come, 1 now, 2 done.
    fn step(ui: &mut Ui, r: Rect, i: usize, k: u8, title: &str, under: &str, clip: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, 3, ui.theme.r(24.0) * s, 5.0 * s), if k == 1 { c.primary_container } else { ui.theme.card() });
        let d = Rect::new(r.x + 14.0 * s, r.y + (r.h - 38.0 * s) * 0.5, 38.0 * s, 38.0 * s);
        let (bg, fg) = match k {
            2 => (c.primary, c.on_primary),
            1 => (c.on_primary_container, c.primary_container),
            _ => (c.on_surface.with_alpha(0.1), c.on_surface_variant),
        };
        ui.scene.push_solid(d, ui.theme.r(13.0) * s, bg);
        if k == 2 {
            ui::icon(ui, d, g::CHECK, 21.0, fg);
        } else {
            ui::label_centered(ui, &(i + 1).to_string(), BOLD, 16.0, d, fg);
        }
        let ink = if k == 1 { c.on_primary_container } else { c.on_surface };
        pocket::two(ui, r, d.right() + 14.0 * s, r.right() - 14.0 * s, title, under, ink, k == 1, clip);
    }
}

impl App for Root {
    fn app_id(&self) -> &'static str {
        "leafy-root"
    }
    fn title(&self) -> String {
        "LeafyAOSP".into()
    }
    fn size(&self) -> (u32, u32) {
        (420, 860)
    }

    fn paint(&mut self, ui: &mut Ui, area: Rect) {
        let s = ui.scale;
        let c = ui.theme.roles.clone();
        self.hits.clear();
        let mut page = area;
        let rooted = !self.kernel.is_empty() && !matches!(self.at, At::Works(..));
        let tools: &[(char, Hit)] = if rooted { &[(g::MORE_VERT, Hit::Menu)] } else { &[] };
        pocket::head(ui, &mut self.hits, &mut page, "LeafyAOSP", None, tools);
        let page = Rect::new(page.x + PAD * s, page.y, page.w - 2.0 * PAD * s, page.h);

        let done = match (&self.at, self.kernel.is_empty()) {
            (At::Fresh, _) => 0,
            (At::Patched, _) => 1,
            (At::Works(_, "patch"), _) => 0,
            (At::Works(..), true) if !self.other => 1,
            (At::Works(..) | At::Rooted | At::Waits | At::Off, _) => 2,
            (At::On, _) => 3,
        };
        let k = |i: u8| if done > i { 2 } else { (done == i) as u8 };
        let steps = [
            (l("A kernel with root", "Jądro z rootem"), l("Made on the phone from your ROM", "Powstaje na telefonie z twojego ROM-u")),
            (l("Written from a computer", "Wgranie z komputera"), l("One command of fastboot", "Jedno polecenie fastboot")),
            (l("LeafyAOSP by itself", "Instalacja LeafyAOSP"), l("Installs after the first start", "Zacznie się po pierwszym starcie")),
        ];
        let mut y = page.y + 4.0 * s;
        for (i, (t, u)) in steps.iter().enumerate() {
            let r = Rect::new(page.x, y, page.w, 66.0 * s);
            Self::step(ui, r, i, k(i as u8), t, u, page);
            y = r.bottom() + 3.0 * s;
        }
        y += 15.0 * s;

        // The big button, and a quiet one over it.
        let big = Rect::new(page.x, area.bottom() - 74.0 * s, page.w, 56.0 * s);
        let quiet = Rect::new(page.x, big.y - 56.0 * s, page.w, 48.0 * s);
        let mut button = |ui: &mut Ui, hits: &mut Hits<Hit>, r: Rect, ch: Option<char>, t: &str, main: bool, h: Hit| {
            ui::pill_button(ui, &format!("{h:?}"), r, ch, t, main);
            hits.add(r, h);
        };
        if !self.trouble.is_empty() {
            let lines = leafy_shell::notify::wrap_lines(ui.text, &self.trouble, BOLD, 14.0 * s, page.w - 76.0 * s, 4);
            let r = Rect::new(page.x, y, page.w, (lines.len() as f32 * 20.0 + 28.0) * s);
            ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(20.0) * s), c.error.with_alpha(0.18));
            ui::icon(ui, Rect::new(r.x + 12.0 * s, r.y, 36.0 * s, r.h), g::WARNING, 22.0, c.error);
            for (i, t) in lines.iter().enumerate() {
                ui::label(ui, t, BOLD, 14.0, r.x + 58.0 * s, r.y + (24.0 + i as f32 * 20.0) * s, c.on_surface, page);
            }
            y = r.bottom() + 14.0 * s;
        }
        match self.at.clone() {
            At::Fresh => {
                if self.chip != "arm64-v8a" || !self.ready {
                    let t = if self.chip != "arm64-v8a" { l("Root this way needs a phone with a 64-bit ARM chip.", "Ten sposób wymaga telefonu z 64-bitowym układem ARM.") } else { l("This copy of the installer has no module inside.", "Ta kopia instalatora nie ma w sobie modułu.") };
                    y = Self::text(ui, page, y, t) + 10.0 * s;
                }
                let t = if self.device.is_empty() {
                    l(
                        "Give the zip of exactly the LineageOS you have now, or its boot.img. The bootloader has to be unlocked. The kernel as it was lands next to the new one: with it you can go back.",
                        "Wskaż zip dokładnie tego LineageOS, które masz teraz, albo jego boot.img. Bootloader musi być odblokowany. Obok nowego obrazu zapiszę też oryginalny, żeby dało się wrócić.",
                    )
                } else {
                    l(
                        "The boot image of your LineageOS comes from its own site. The bootloader has to be unlocked. The kernel as it was lands next to the new one: with it you can go back.",
                        "Obraz boot twojego LineageOS pobiorę z jego strony. Bootloader musi być odblokowany. Obok nowego obrazu zapiszę też oryginalny, żeby dało się wrócić.",
                    )
                };
                y = Self::text(ui, page, y, t) + 14.0 * s;
                if let Some(line) = &mut self.url {
                    let f = Rect::new(page.x, y, page.w, 50.0 * s);
                    line.paint(ui, "url", f);
                    self.hits.add(f, Hit::Field);
                    button(ui, &mut self.hits, big, Some(g::DOWNLOAD), l("Fetch boot from the net", "Pobierz boot z sieci"), true, Hit::Fetch);
                } else {
                    let mut few = vec![(g::LINK, l("Address", "Adres"), Hit::Url), (g::KEY, l("I have root", "Mam roota"), Hit::Own)];
                    if !self.device.is_empty() {
                        few.insert(0, (g::FOLDER, l("File", "Plik"), Hit::Pick));
                    }
                    let n = few.len() as f32;
                    let w = (page.w - 8.0 * s * (n - 1.0)) / n;
                    for (i, (ch, t, h)) in few.into_iter().enumerate() {
                        let r = Rect { x: quiet.x + i as f32 * (w + 8.0 * s), w, ..quiet };
                        // Three beside each other have no room for signs.
                        button(ui, &mut self.hits, r, (n < 3.0).then_some(ch), t, false, h);
                    }
                    if self.device.is_empty() {
                        button(ui, &mut self.hits, big, Some(g::FOLDER), l("Choose the ROM or boot.img", "Wybierz ROM albo boot.img"), true, Hit::Pick);
                    } else {
                        let t = format!("{} {}", l("Fetch for", "Pobierz dla"), self.device);
                        button(ui, &mut self.hits, big, Some(g::DOWNLOAD), &t, true, Hit::Lineage);
                    }
                }
            }
            At::Patched => {
                let t = l(
                    "Copy the file from Download/LeafyAOSP to a computer, restart the phone into fastboot and write there:",
                    "Skopiuj plik z Download/LeafyAOSP na komputer, uruchom telefon w trybie fastboot i wpisz tam:",
                );
                y = Self::text(ui, page, y, t) + 10.0 * s;
                let command = self.command();
                let lines = leafy_shell::notify::wrap_lines(ui.text, &command, BOLD, 14.5 * s, page.w - 84.0 * s, 3);
                let r = Rect::new(page.x, y, page.w, (lines.len() as f32 * 21.0 + 30.0).max(58.0) * s);
                ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(20.0) * s), ui.theme.card());
                let from = r.y + (r.h - lines.len() as f32 * 21.0 * s) * 0.5;
                for (i, t) in lines.iter().enumerate() {
                    ui::label(ui, t, BOLD, 14.5, r.x + 18.0 * s, from + (i as f32 * 21.0 + 10.5) * s, c.on_surface, page);
                }
                let b = Rect::new(r.right() - 50.0 * s, r.y + (r.h - 42.0 * s) * 0.5, 42.0 * s, 42.0 * s);
                ui::icon_button(ui, "copy", b, g::CONTENT_COPY, false, true);
                self.hits.add(b, Hit::Copy);
                y = r.bottom() + 12.0 * s;
                let mut t = l("Then start the phone and unlock it: the rest happens by itself.", "Potem uruchom telefon i odblokuj go: reszta zrobi się sama.").to_string();
                if !self.first.is_empty() {
                    t += &format!(" {} {}.", l("Should it not start, write back", "Gdyby nie wstał, wgraj z powrotem"), self.first);
                }
                Self::text(ui, page, y, &t);
                button(ui, &mut self.hits, big, None, l("Another image", "Inny obraz"), false, Hit::Again);
            }
            At::Works(title, _) => {
                ui::label(ui, title, BOLD, 17.0, page.x + 4.0 * s, y + 10.0 * s, c.on_surface, page);
                y += 32.0 * s;
                let bar = Rect::new(page.x, y, page.w, 6.0 * s);
                ui.scene.push_solid(bar, 3.0 * s, c.on_surface.with_alpha(0.1));
                let t = (self.since.elapsed().as_secs_f32() * 0.7).fract() * 1.4 - 0.4;
                let (a, b) = (t.max(0.0) * bar.w, (t + 0.4).min(1.0) * bar.w);
                ui.scene.push_solid(Rect::new(bar.x + a, bar.y, (b - a).max(0.0), bar.h), 3.0 * s, c.primary);
                y += 20.0 * s;
                let room = Rect::new(page.x, y, page.w, big.y - 12.0 * s - y);
                self.paint_log(ui, room);
                button(ui, &mut self.hits, big, None, l("Stop", "Przerwij"), false, Hit::Stop);
            }
            At::Rooted => {
                let t = l("The kernel has root and knows this app. Now APatch's other parts and LeafyAOSP.", "Jądro ma roota i zna tę aplikację. Teraz reszta APatcha i LeafyAOSP.");
                y = Self::text(ui, page, y, t) + 12.0 * s;
                self.paint_log(ui, Rect::new(page.x, y, page.w, big.y - 12.0 * s - y));
                button(ui, &mut self.hits, big, Some(g::DOWNLOAD), l("Install", "Zainstaluj"), true, Hit::Install);
            }
            At::Waits => {
                let t = l("Everything is in. It shows after a restart; this sign then leaves the home screen, and the app stays in Settings, Root and modules.", "Wszystko jest na miejscu. Zobaczysz to po restarcie; ta ikona zniknie wtedy z ekranu, a aplikacja zostanie w Ustawieniach, w Root i moduły.");
                y = Self::text(ui, page, y, t) + 12.0 * s;
                self.paint_log(ui, Rect::new(page.x, y, page.w, big.y - 12.0 * s - y));
                button(ui, &mut self.hits, big, Some(g::REFRESH), l("Restart", "Uruchom ponownie"), true, Hit::Restart);
            }
            At::Off => {
                let t = l("The module is switched off: it does that by itself when Android falls three times in a row.", "Moduł jest wyłączony: sam to robi, gdy Android trzy razy z rzędu się wywróci.");
                Self::text(ui, page, y, t);
                button(ui, &mut self.hits, big, Some(g::DOWNLOAD), l("Install again", "Zainstaluj od nowa"), true, Hit::Install);
            }
            At::On => {
                let t = l("Everything works. After a system update the kernel is the ROM's again: write it once more from the menu above.", "Wszystko działa. Po aktualizacji systemu jądro znów jest z ROM-u: zapisz je od nowa z menu u góry.");
                y = Self::text(ui, page, y, t) + 12.0 * s;
                for (i, (a, b)) in [(l("Kernel part", "Część jądra"), &self.kernel), ("APatch", &self.apatch), ("Linux", &self.linux)].iter().enumerate() {
                    let r = Rect::new(page.x, y, page.w, 52.0 * s);
                    ui::pane(ui.scene, ui.theme, r, ui::row_corners(i, 3, ui.theme.r(20.0) * s, 5.0 * s), ui.theme.card());
                    let x = ui::label(ui, a, REGULAR, 15.0, r.x + 18.0 * s, r.y + r.h * 0.5, c.on_surface_variant, page);
                    let _ = x;
                    let b = ui::fit(ui, b, BOLD, 15.0, r.w - 150.0 * s);
                    let w = kit::text_width(ui, &b, BOLD, 15.0);
                    ui::label(ui, &b, BOLD, 15.0, r.right() - 18.0 * s - w, r.y + r.h * 0.5, c.on_surface, page);
                    y = r.bottom() + 3.0 * s;
                }
            }
        }
        pocket::note(ui, area, &mut self.note);
        if let Some(a) = &mut self.ask {
            a.paint(ui, area);
        }
    }

    fn event(&mut self, cx: &mut Cx, _area: Rect, ev: &Ev) {
        cx.redraw();
        if let Some(a) = &mut self.ask {
            match a.event(cx, ev) {
                Answer::Wait => {}
                Answer::Close => self.ask = None,
                Answer::This(h) => {
                    self.ask = None;
                    self.act(h);
                }
            }
            return;
        }
        match ev {
            Ev::Down { x, y, button: BTN_LEFT } => {
                self.pressed = self.hits.at(*x, *y);
                if let (Some(Hit::Field), Some(u)) = (&self.pressed, &mut self.url) {
                    u.press(cx, *x, *y);
                }
            }
            Ev::Up { x, y, button: BTN_LEFT } => {
                let was = self.pressed.take();
                if was.is_some() && was == self.hits.at(*x, *y) {
                    self.act(was.unwrap());
                }
            }
            Ev::Key(k) if k.sym == sym::ESCAPE && self.url.is_some() => {
                self.url = None;
                sys::call_bool("setKeyboard", false);
            }
            Ev::Key(k) if matches!(k.sym, sym::RETURN | sym::KP_ENTER) && self.url.is_some() => self.act(Hit::Fetch),
            Ev::Key(k) => {
                if let Some(u) = &mut self.url {
                    u.key(cx, k);
                }
            }
            _ => {}
        }
    }

    fn animating(&self) -> bool {
        self.note.is_some() || matches!(self.at, At::Works(..)) || self.ask.as_ref().is_some_and(|a| a.moving())
    }

    fn told(&mut self, what: &str) {
        let (verb, arg) = what.split_once('\n').unwrap_or((what, ""));
        // What it was started with comes as "open", with the rest behind.
        let (verb, arg) = if verb == "open" { arg.split_once('\n').unwrap_or((arg, "")) } else { (verb, arg) };
        match verb {
            "rise" if self.at == At::Rooted => self.act(Hit::Install),
            "given" if !arg.is_empty() => self.work((l("Preparing the image", "Przygotowuję obraz"), "patch"), "patch", ""),
            "log" => {
                self.log.push(arg.to_string());
                if self.log.len() > 400 {
                    self.log.drain(..100);
                }
            }
            "differs" => {
                let (a, b) = arg.trim().split_once('\t').unwrap_or((arg, ""));
                self.look();
                let t = format!(
                    "{} {a}, {} {b}. {}",
                    l("The image has the kernel", "Obraz ma jądro"),
                    l("and the phone runs", "a w telefonie działa"),
                    l("An image of another ROM or another phone will not start.", "Z obrazem od innego ROM-u albo innego telefonu urządzenie nie wstanie.")
                );
                self.ask = Some(Ask::new(
                    l("Is this the right image?", "Czy to na pewno ten obraz?"),
                    t,
                    vec![(g::CLOSE, l("Choose another", "Wybierz inny").into(), Hit::Pick), (g::CHECK, l("Yes, I am sure", "Tak, na pewno").into(), Hit::Sure)],
                ));
            }
            "patched" => self.look(),
            "installed" => {
                self.look();
                // Another's root tells us nothing, but the module is in.
                self.at = At::Waits;
            }
            "flashed" => {
                self.look();
                self.note = Some((l("Written; it works after a restart", "Zapisane, zadziała po restarcie").into(), Instant::now()));
            }
            "undone" => {
                self.look();
                self.at = At::Fresh;
                self.note = Some((l("Removed; restart the phone", "Usunięto, uruchom telefon ponownie").into(), Instant::now()));
            }
            "trouble" => {
                self.look();
                self.trouble = arg.to_string();
            }
            _ => {}
        }
    }
}

impl Root {
    /// The last lines that fit.
    fn paint_log(&self, ui: &mut Ui, r: Rect) {
        let s = ui.scale;
        if self.log.is_empty() || r.h < 60.0 * s {
            return;
        }
        let c = ui.theme.roles.on_surface_variant;
        ui::pane(ui.scene, ui.theme, r, Corners::uniform(ui.theme.r(20.0) * s), ui.theme.card());
        let n = ((r.h - 24.0 * s) / (18.0 * s)) as usize;
        for (i, t) in self.log.iter().skip(self.log.len().saturating_sub(n)).enumerate() {
            let t = ui::fit(ui, t, REGULAR, 12.5, r.w - 32.0 * s);
            ui::label(ui, &t, REGULAR, 12.5, r.x + 16.0 * s, r.y + (21.0 + i as f32 * 18.0) * s, c, r);
        }
    }
}
