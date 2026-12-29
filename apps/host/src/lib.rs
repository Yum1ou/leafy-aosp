//! LeafyUI's own apps as Android apps. The apps themselves are LeafyUI's, file
//! for file (`vendor/leafy-ui`); only the window (`host`) is Android's.

#![allow(dead_code)]

#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/app.rs"]
mod app;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/ai.rs"]
mod ai;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/calc.rs"]
mod calc;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/canvas.rs"]
mod canvas;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/board.rs"]
mod board;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/cells.rs"]
mod cells;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/chess.rs"]
mod chess;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/clock.rs"]
mod clock;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/dino.rs"]
mod dino;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/docs.rs"]
mod docs;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/draw.rs"]
mod draw;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/files.rs"]
mod files;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/gallery.rs"]
mod gallery;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/games.rs"]
mod games;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/gate.rs"]
mod gate;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/glide.rs"]
mod glide;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/kit.rs"]
mod kit;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/mine.rs"]
mod mine;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/monitor.rs"]
mod monitor;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/notes.rs"]
mod notes;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/office.rs"]
mod office;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/pdfin.rs"]
mod pdfin;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/pdfout.rs"]
mod pdfout;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/pick.rs"]
mod pick;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/pptx.rs"]
mod pptx;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/raster.rs"]
mod raster;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/shape.rs"]
mod shape;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/sheet.rs"]
mod sheet;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/svg.rs"]
mod svg;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/syntax.rs"]
mod syntax;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/textedit.rs"]
mod textedit;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/ui.rs"]
mod ui;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/write.rs"]
mod write;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/beat.rs"]
mod beat;
#[cfg(feature = "cut")]
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/cut.rs"]
mod cut;
#[cfg(feature = "cut")]
mod speaker;
#[cfg(feature = "studio")]
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/studio.rs"]
mod studio;
#[path = "../../../vendor/leafy-ui/crates/leafy-appwin/src/video.rs"]
mod video;
mod damage;
mod feel;
mod gpu;
mod host;
/// Android has a sandbox of its own; no file is a program here.
mod jail {
    pub fn is_program(_: &std::path::Path) -> bool {
        false
    }
}
#[cfg(any(feature = "settings", feature = "gallery", feature = "camera"))]
mod figure;
#[cfg(feature = "camera")]
mod photo;
#[cfg(feature = "settings")]
mod settings;
#[cfg(feature = "home")]
mod home;
#[cfg(feature = "home")]
mod homesheets;
#[cfg(feature = "home")]
mod styles;
#[cfg(feature = "home")]
mod walls;
#[cfg(feature = "keyboard")]
mod keyboard;
#[cfg(feature = "keyboard")]
mod words;
#[cfg(feature = "panel")]
mod near;
#[cfg(feature = "panel")]
mod panel;
#[cfg(feature = "panel")]
mod volume;
mod powermenu;
#[allow(clippy::all)]
mod g;
mod faces;
mod pocket;
#[cfg(feature = "phone")]
mod phone;
#[cfg(any(feature = "phone", feature = "messages"))]
mod people;
#[cfg(feature = "messages")]
mod messages;
#[cfg(feature = "calendar")]
mod calendar;
#[cfg(feature = "weather")]
mod weather;
#[cfg(feature = "recorder")]
mod recorder;
#[cfg(feature = "music")]
mod music;
#[cfg(feature = "camera")]
mod camera;
#[cfg(feature = "browser")]
mod browser;
#[cfg(feature = "store")]
mod store;
#[cfg(any(feature = "gallery", feature = "files"))]
mod over;
#[cfg(feature = "gallery")]
mod retouch;
#[cfg(feature = "gallery")]
mod swipe;
#[cfg(feature = "files")]
mod space;
#[cfg(feature = "streams")]
mod streams;
#[cfg(feature = "maps")]
mod maps;
#[cfg(feature = "maps")]
mod mapdraw;
#[cfg(feature = "mail")]
mod mail;
#[cfg(feature = "auth")]
mod auth;
#[cfg(feature = "shrink")]
mod shrink;
#[cfg(feature = "root")]
mod root;
#[cfg(feature = "translate")]
mod translate;
mod sys;

use host::Msg;
use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::JNIEnv;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};

/// What it was opened with, said as if it came later.
fn told(mut a: Box<dyn app::App>, what: Option<PathBuf>) -> Box<dyn app::App> {
    if let Some(w) = what {
        a.told(&format!("open\n{}", w.to_string_lossy()));
    }
    a
}

fn open(name: &str, file: Option<PathBuf>) -> Option<Box<dyn app::App>> {
    Some(match name {
        #[cfg(feature = "settings")]
        "settings" => Box::new(settings::Settings::new(file)),
        #[cfg(feature = "calc")]
        "calc" => Box::new(calc::Calc::new(None)),
        #[cfg(feature = "notes")]
        "notes" => Box::new(notes::Notes::new(notes::Tab::Notes, file.into_iter().collect())),
        #[cfg(feature = "files")]
        "files" => Box::new(over::Over::new(Box::new(files::Files::new(file)), |what, _| match what {
            "space" => Some(Box::new(space::Space::new(0))),
            _ => None,
        })),
        #[cfg(feature = "clock")]
        "clock" => Box::new(clock::ClockWin::new(None)),
        #[cfg(feature = "gallery")]
        "gallery" => {
            let edit = file.as_ref().and_then(|f| f.to_string_lossy().strip_prefix("edit:").map(str::to_string));
            // For another app that asked for a picture.
            let pick = file.as_ref().is_some_and(|f| f.as_os_str() == "pick:");
            gallery::PICK.store(pick, std::sync::atomic::Ordering::Relaxed);
            let mut a = over::Over::new(Box::new(gallery::Gallery::new(file.filter(|_| edit.is_none() && !pick))), |what, arg| match what {
                "pick" => {
                    sys::call_text("openThis", arg);
                    None
                }
                "sort" => Some(Box::new(swipe::Swipe::new())),
                // Java asks who it is, and says "vaulted".
                "vault" => {
                    sys::call("vault");
                    None
                }
                "vaulted" => Some(Box::new(gallery::Gallery::vault())),
                "edit" | "retouch" => Some(Box::new(retouch::Retouch::new(std::path::Path::new(arg), what == "retouch"))),
                "share" => {
                    sys::call_text("shareThis", arg);
                    None
                }
                "wall" => {
                    sys::call_text("wallThis", arg);
                    None
                }
                _ => None,
            });
            if let Some(e) = edit {
                app::App::told(&mut a, &format!("over\nretouch\n{e}"));
            }
            Box::new(a)
        }
        #[cfg(feature = "monitor")]
        "monitor" => Box::new(monitor::Monitor::new()),
        #[cfg(feature = "draw")]
        "draw" => Box::new(draw::Draw::new(false, file)),
        #[cfg(feature = "edit")]
        "edit" => Box::new(draw::Draw::new(true, file)),
        #[cfg(feature = "animate")]
        "animate" => Box::new(draw::Draw::animator(file)),
        #[cfg(feature = "write")]
        "write" => Box::new(write::Writer::new(file)),
        #[cfg(feature = "sheet")]
        "sheet" => Box::new(sheet::SheetWin::new(file)),
        #[cfg(feature = "show")]
        "show" => Box::new(board::Board::new(board::Kind::Slides, file)),
        #[cfg(feature = "vector")]
        "vector" => Box::new(board::Board::new(board::Kind::Vector, file)),
        #[cfg(feature = "pdf")]
        "pdf" => Box::new(board::Board::new(board::Kind::Pdf, file)),
        #[cfg(feature = "chess")]
        "chess" => Box::new(chess::Chess::new()),
        #[cfg(feature = "dino")]
        "dino" => Box::new(dino::Dino::new()),
        #[cfg(feature = "cookie")]
        "cookie" => Box::new(games::Cookie::new()),
        #[cfg(feature = "cut")]
        "cut" => Box::new(cut::Cut::new(file.into_iter().collect())),
        #[cfg(feature = "studio")]
        "studio" => Box::new(studio::Studio::new(file)),
        #[cfg(feature = "ai")]
        "ai" => Box::new(ai::Ai::new(false)),
        #[cfg(feature = "phone")]
        "phone" => Box::new(phone::Phone::new(file)),
        #[cfg(feature = "messages")]
        "messages" => Box::new(messages::Messages::new(file)),
        #[cfg(feature = "calendar")]
        "calendar" => Box::new(calendar::Calendar::new(file)),
        #[cfg(feature = "weather")]
        "weather" => Box::new(weather::Weather::new()),
        #[cfg(feature = "recorder")]
        "recorder" => Box::new(recorder::Recorder::new()),
        #[cfg(feature = "music")]
        "music" => Box::new(music::Music::new(file)),
        #[cfg(feature = "camera")]
        "camera" => Box::new(camera::Camera::new(file)),
        #[cfg(feature = "browser")]
        "browser" => Box::new(browser::Browser::new(file)),
        #[cfg(feature = "store")]
        "store" => Box::new(store::Store::new(file)),
        #[cfg(feature = "streams")]
        "streams" => told(Box::new(streams::Streams::new()), file),
        #[cfg(feature = "maps")]
        "maps" => told(Box::new(maps::Maps::new()), file),
        #[cfg(feature = "mail")]
        "mail" => told(Box::new(mail::Mail::new()), file),
        #[cfg(feature = "auth")]
        "auth" => told(Box::new(auth::Auth::new()), file),
        #[cfg(feature = "shrink")]
        "shrink" => told(Box::new(shrink::Shrink::new()), file),
        #[cfg(feature = "root")]
        "root" => told(Box::new(root::Root::new()), file),
        #[cfg(feature = "translate")]
        "translate" => told(Box::new(translate::Translate::new()), file),
        #[cfg(feature = "home")]
        "home" => Box::new(home::Launcher::new()),
        #[cfg(feature = "panel")]
        "volume" => Box::new(volume::Volume::new()),
        "powermenu" => Box::new(powermenu::PowerMenu::new()),
        #[cfg(feature = "panel")]
        "panel" => Box::new(panel::Panel::new()),
        #[cfg(feature = "keyboard")]
        "keyboard" => Box::new(keyboard::Keyboard::new()),
        _ => return None,
    })
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

/// The sender Java holds as a number.
fn tx(handle: jlong) -> &'static Sender<Msg> {
    // SAFETY: made by `start`, freed by `stop`, both on the UI thread as is
    // every call in between.
    unsafe { &*(handle as *const Sender<Msg>) }
}

macro_rules! java {
    ($name:ident ( $($arg:ident : $ty:ty),* ) $body:expr) => {
        #[no_mangle]
        pub extern "system" fn $name(_env: JNIEnv, _: JClass, handle: jlong $(, $arg: $ty)*) {
            let _ = tx(handle).send($body);
        }
    };
}

/// `dirs`: home, config, data, cache.
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_start<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, activity: JObject<'a>, name: JString<'a>, file: JString<'a>, dirs: JObjectArray<'a>) -> jlong {
    for (i, key) in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "TMPDIR", "LANG", "TZ"].iter().enumerate() {
        if let Ok(v) = env.get_object_array_element(&dirs, i as i32) {
            let v = text(&mut env, &v.into());
            if std::env::var(key).as_deref() != Ok(v.as_str()) {
                // SAFETY: before the app's own threads start; a second app of
                // the same process has the same folders.
                unsafe { std::env::set_var(key, v) };
            }
        }
    }
    let name = text(&mut env, &name);
    let file = text(&mut env, &file);
    let own = sys::attach(&env, &activity);
    let _ = leafy_render::emoji::PAINTER.set(sys::emoji);
    let _ = app::OPENER.set(|what| sys::call_text("openThis", what));
    std::panic::set_hook(Box::new(|p| sys::log(&p.to_string())));
    let (sender, rx) = channel();
    let started = std::thread::Builder::new().name("leafy-ui".into()).stack_size(8 << 20).spawn(move || {
        sys::own(own);
        leafy_core::i18n::init_from_env();
        if let Ok(c) = leafy_core::config::Config::load(&leafy_core::paths::config_file()) {
            leafy_core::i18n::set(leafy_core::i18n::resolve(&c.theme.language));
        }
        let run = || match open(&name, (!file.is_empty()).then(|| file.into())) {
            Some(app) => host::run(app, rx),
            None => sys::log(&format!("no app called {name} in this library")),
        };
        if name != "panel" && name != "volume" && name != "powermenu" {
            return run();
        }
        // Inside Android's interface a fault must not take that along.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        sys::call("gone");
    });
    if let Err(err) = started {
        sys::log(&err.to_string());
    }
    Box::into_raw(Box::new(sender)) as jlong
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_stop(_: JNIEnv, _: JClass, handle: jlong) {
    // SAFETY: Java forgets the number after this.
    let sender = unsafe { Box::from_raw(handle as *mut Sender<Msg>) };
    let _ = sender.send(Msg::Quit);
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_surface(env: JNIEnv, _: JClass, handle: jlong, surface: JObject) {
    let window = if surface.is_null() { None } else { sys::Window::new(&env, &surface) };
    let _ = tx(handle).send(Msg::Surface(window));
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_text(mut env: JNIEnv, _: JClass, handle: jlong, s: JString) {
    let _ = tx(handle).send(Msg::Text(text(&mut env, &s)));
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_file(mut env: JNIEnv, _: JClass, handle: jlong, s: JString) {
    let _ = tx(handle).send(Msg::Files(vec![text(&mut env, &s).into()]));
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_tell(mut env: JNIEnv, _: JClass, handle: jlong, s: JString) {
    let _ = tx(handle).send(Msg::Told(text(&mut env, &s)));
}

java!(Java_org_leafy_app_Native_size(w: jint, h: jint, density: jfloat, l: jint, t: jint, r: jint, b: jint)
    Msg::Size { w, h, density, insets: [l, t, r, b] });
java!(Java_org_leafy_app_Native_touch(id: jint, tip: jint, x: jfloat, y: jfloat)
    Msg::Touch { id, tip: [app::Tip::Down, app::Tip::Move, app::Tip::Up, app::Tip::Cancel][tip.clamp(0, 3) as usize], x, y });
java!(Java_org_leafy_app_Native_key(sym: jint, ctrl: jboolean, shift: jboolean) Msg::Key(sym as u32, ctrl != 0, shift != 0));
java!(Java_org_leafy_app_Native_back() Msg::Back);
java!(Java_org_leafy_app_Native_look() Msg::Look);

/// Left, top, right, bottom, where it stands and how far it goes; nothing when no column is on the screen.
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_page<'a>(env: JNIEnv<'a>, _: JClass<'a>) -> jni::sys::jfloatArray {
    let p = crate::kit::page().map_or(Vec::new(), |p| vec![p.area.x, p.area.y, p.area.right(), p.area.bottom(), p.at, p.max]);
    let Ok(a) = env.new_float_array(p.len() as i32) else { return std::ptr::null_mut() };
    let _ = env.set_float_array_region(&a, 0, &p);
    a.into_raw()
}

/// Below zero: back to the finger.
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_pageTo(_: JNIEnv, _: JClass, at: jni::sys::jfloat) {
    crate::kit::page_to((at >= 0.0).then_some(at));
}

#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_pageForget(_: JNIEnv, _: JClass) {
    crate::kit::page_forget();
}
java!(Java_org_leafy_app_Native_visible(on: jboolean) Msg::Visible(on != 0));

#[cfg(feature = "camera")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_burst(_: JNIEnv, _: JClass, w: jint, h: jint) -> jlong {
    Box::into_raw(Box::new(photo::Burst::new(w.max(0) as usize, h.max(0) as usize))) as jlong
}

#[cfg(feature = "camera")]
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_org_leafy_app_Native_burstAdd<'a>(env: JNIEnv<'a>, _: JClass<'a>, burst: jlong, y: jni::objects::JByteBuffer<'a>, ys: jint, yp: jint, u: jni::objects::JByteBuffer<'a>, us: jint, up: jint, v: jni::objects::JByteBuffer<'a>, vs: jint, vp: jint) -> bool {
    let plane = |b: &jni::objects::JByteBuffer, stride: jint, step: jint| {
        let (at, n) = (env.get_direct_buffer_address(b).ok()?, env.get_direct_buffer_capacity(b).ok()?);
        // SAFETY: Java keeps the picture open until this returns.
        Some(photo::Raw { px: unsafe { std::slice::from_raw_parts(at, n) }, stride: stride.max(0) as usize, step: step.max(0) as usize })
    };
    let (Some(y), Some(u), Some(v)) = (plane(&y, ys, yp), plane(&u, us, up), plane(&v, vs, vp)) else { return false };
    // SAFETY: made by `burst`, used on one thread, freed once by one of the two below.
    unsafe { &mut *(burst as *mut photo::Burst) }.add(y, u, v)
}

/// Width above, height below.
#[cfg(feature = "camera")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_burstSize(_: JNIEnv, _: JClass, burst: jlong) -> jlong {
    // SAFETY: as above.
    let (w, h) = unsafe { &*(burst as *const photo::Burst) }.size();
    (w as jlong) << 32 | h as jlong
}

#[cfg(feature = "camera")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_burstDrop(_: JNIEnv, _: JClass, burst: jlong) {
    // SAFETY: Java forgets the number after this.
    drop(unsafe { Box::from_raw(burst as *mut photo::Burst) });
}

#[cfg(feature = "camera")]
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_org_leafy_app_Native_burstEnd<'a>(env: JNIEnv<'a>, _: JClass<'a>, burst: jlong, to: JObject<'a>, gain: f32, most: f32, blur: f32, turn: jint) -> bool {
    // SAFETY: Java forgets the number after this.
    let b = unsafe { Box::from_raw(burst as *mut photo::Burst) };
    let (w, h) = b.size();
    sys::bitmap(&env, &to, |px, stride, bw, bh| {
        if (bw, bh) != (w, h) || !b.finish(photo::Light { gain, most }, px, stride) {
            return false;
        }
        if blur > 0.0 {
            // Small and upright, as the net knows people.
            let k = (w.max(h) / 640).max(1);
            let (sw, sh) = (w / k, h / k);
            let (uw, uh) = if turn % 180 == 0 { (sw, sh) } else { (sh, sw) };
            let from = |x: usize, y: usize| match turn {
                90 => (y, sh - 1 - x),
                180 => (sw - 1 - x, sh - 1 - y),
                270 => (sw - 1 - y, x),
                _ => (x, y),
            };
            let mut up = vec![0; uw * uh * 4];
            for y in 0..uh {
                for x in 0..uw {
                    let (sx, sy) = from(x, y);
                    let p = sy * k * stride + sx * k * 4;
                    up[(y * uw + x) * 4..][..4].copy_from_slice(&px[p..p + 4]);
                }
            }
            if let Some(m) = figure::mask(figure::NET, &up, uw, uh) {
                let mut back = vec![0; sw * sh];
                for y in 0..uh {
                    for x in 0..uw {
                        let (sx, sy) = from(x, y);
                        back[sy * sw + sx] = m[y * uw + x];
                    }
                }
                // Nobody there: nothing to stand out from the rest.
                if back.iter().filter(|v| **v > 128).count() > sw * sh / 100 {
                    photo::blur_behind(px, stride, w, h, &back, sw, sh, blur);
                }
            }
        }
        true
    })
}

/// Where the figure of a picture is: RGBA in, one byte a point out.
#[cfg(feature = "settings")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_figure<'a>(env: JNIEnv<'a>, _: JClass<'a>, rgba: jni::objects::JByteArray<'a>, w: jint, h: jint) -> jni::sys::jbyteArray {
    let px = env.convert_byte_array(&rgba).unwrap_or_default();
    let m = figure::mask(figure::NET, &px, w.max(0) as usize, h.max(0) as usize).unwrap_or_default();
    env.byte_array_from_slice(&m).map_or(std::ptr::null_mut(), |a| a.into_raw())
}

/// A song's words while there may be no window: see `music::words_for`.
#[cfg(feature = "music")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_words<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, data: JString<'a>, config: JString<'a>, song: JString<'a>) -> JString<'a> {
    let (data, config, song) = (text(&mut env, &data), text(&mut env, &config), text(&mut env, &song));
    // SAFETY: the same values `start` sets.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", data);
        std::env::set_var("XDG_CONFIG_HOME", config);
    }
    let env = std::cell::RefCell::new(env);
    let get = |url: &str| {
        let mut e = env.borrow_mut();
        let u = e.new_string(url).ok()?;
        let r = e.call_static_method("org/leafy/app/Part", "get", "(Ljava/lang/String;)Ljava/lang/String;", &[(&u).into()]).and_then(|v| v.l());
        let Ok(r) = r else {
            // No network.
            let _ = e.exception_clear();
            return None;
        };
        let t = text(&mut e, &JString::from(r));
        leafy_core::json::parse(t.strip_prefix("200\n")?)
    };
    let out = music::words_for(&song, &get);
    let e = env.into_inner();
    e.new_string(out).unwrap_or_default()
}

/// The clock while its window may not even exist. `data`: its data folder.
/// `what`: 0 only tells, 1 the time has come, 2 five more minutes. Lines:
/// `ring NAME`, `at MILLISECONDS`, `alarm DAYS_AHEAD MINUTE`, and what runs:
/// `now DOWN PAUSED SECONDS NAME`. 4 holds it or lets it go on, 5 ends it.
#[cfg(feature = "clock")]
#[no_mangle]
pub extern "system" fn Java_org_leafy_app_Native_clock<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, data: JString<'a>, lang: JString<'a>, what: jint, set: JString<'a>) -> JString<'a> {
    use leafy_core::clock::{now_ms, Clock, Event, Run};
    let (data, lang, set) = (text(&mut env, &data), text(&mut env, &lang), text(&mut env, &set));
    // SAFETY: the same values `start` sets.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", data);
        std::env::set_var("LANG", lang);
    }
    leafy_core::i18n::init_from_env();
    let t = leafy_core::i18n::t;
    let now = now_ms();
    let dt = leafy_shell::datetime::DateTime::now();
    let (day, minute) = (dt.weekday, dt.hour * 60 + dt.minute);
    let mut out = String::new();
    let c = Clock::edit(|c| match what {
        1 => {
            for e in c.due(now, Some((day, minute))) {
                let (kind, name) = match e {
                    Event::Alarm(n) => ("Alarm", n),
                    Event::Timer(n) => ("Timer", n),
                    Event::Phase(p) => (p.label(), String::new()),
                };
                out += &format!("ring {}\n", if name.is_empty() { t(kind).to_string() } else { name });
            }
        }
        2 => c.start_timer(300, t("Alarm"), now),
        4 => c.toggle_shown(now),
        5 => c.end_shown(now),
        3 => {
            let p: Vec<&str> = set.split('\t').collect();
            match p[..] {
                ["alarm", at, days, name] => {
                    let new = leafy_core::clock::Alarm { minute: at.parse().unwrap_or(0), days: days.parse().unwrap_or(0), on: true, name: name.into() };
                    // Asked for twice, it still rings once.
                    c.alarms.retain(|a| (a.minute, a.days, &a.name) != (new.minute, new.days, &new.name));
                    c.alarms.push(new);
                }
                ["timer", secs, name] => c.start_timer(secs.parse().unwrap_or(60), name, now),
                _ => {}
            }
        }
        _ => {}
    });
    if let Some(s) = c.shown(now) {
        use leafy_core::clock::What;
        let name = match s.what {
            What::Timer => c.timers.iter().min_by_key(|t| (t.run.paused(), t.run.left(now))).map(|t| t.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t("Timer").into()),
            What::Pomodoro(p) => t(p.label()).to_string(),
            What::Watch => t("Stopwatch").to_string(),
        };
        out += &format!("now {} {} {} {name}\n", (s.what != What::Watch) as u8, s.paused as u8, s.secs);
    }
    let runs = c.timers.iter().map(|x| x.run).chain(c.pomo.map(|p| p.1));
    if let Some(at) = runs.filter_map(|r| if let Run::Until(e) = r { Some(e) } else { None }).min() {
        out += &format!("at {at}\n");
    }
    let ahead = |a: &leafy_core::clock::Alarm| (0..=7u32).find(|d| (*d > 0 || a.minute as u32 > minute) && (a.days == 0 || a.days >> ((day + d) % 7) & 1 == 1)).map(|d| (d, a.minute));
    if let Some((d, m)) = c.alarms.iter().filter(|a| a.on).filter_map(ahead).min() {
        out += &format!("alarm {d} {m}\n");
    }
    env.new_string(out).unwrap_or_default()
}
