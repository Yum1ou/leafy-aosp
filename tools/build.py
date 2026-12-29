#!/usr/bin/env python3
"""Builds LeafyAOSP's APKs without Gradle: cargo, javac, d8, aapt2, apksigner.

  tools/build.py apps [NAME…] [--abi arm64|x86_64]   LeafyUI's apps
  tools/build.py settings [--abi …]                  the Settings app (and the hooks)
  tools/build.py module [--abi …]                    the APatch module with everything in it
  … --fast                                           quick build for trying things
  tools/build.py daemon [--abi …]                    leafyd, the root service
  tools/build.py effects [--abi …]                   the sound effects, a part of the module
  tools/build.py news                                parts that have a newer version
  tools/build.py list                                what there is
"""
import hashlib, json, os, re, shutil, subprocess, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KIT = Path(os.environ.get("LEAFY_KIT", ROOT.parent / "narzedzia"))
SDK, JDK = KIT / "sdk", KIT / "jdk"
BT = SDK / "build-tools/36.0.0"
PLATFORM = SDK / "platforms/android-37.0/android.jar"
NDK = next((SDK / "ndk").iterdir()) / "toolchains/llvm/prebuilt/linux-x86_64/bin"
OUT, WORK = ROOT / "out", ROOT / "target/apk"
KEY = KIT / "leafy.jks"
ABIS = {"arm64": ("aarch64-linux-android", "arm64-v8a"), "x86_64": ("x86_64-linux-android", "x86_64")}
VERSION = (102, "0.1.2")
FAST = False

# name: (label, label in Polish, icon in Material Symbols, sees all files, opens)
APPS = {
    "calc": ("Calculator", "Kalkulator", "calculate", False, []),
    "notes": ("Notes", "Notatki", "edit_note", False, ["text/*"]),
    "files": ("Files", "Pliki", "folder", True, []),
    "clock": ("Clock", "Zegar", "schedule", False, []),
    "gallery": ("Gallery", "Galeria", "photo_library", True, ["image/*"]),
    "monitor": ("Task manager", "Menedżer zadań", "monitoring", False, []),
    "draw": ("Paint", "Paint", "brush", False, []),
    "edit": ("Picture editor", "Edytor zdjęć", "tune", False, ["image/*"]),
    "animate": ("Animator", "Animator", "animation", False, []),
    "write": ("Documents", "Dokumenty", "description", False, ["application/vnd.openxmlformats-officedocument.wordprocessingml.document", "text/markdown"]),
    "sheet": ("Sheets", "Arkusze", "table_chart", False, ["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "text/csv"]),
    "show": ("Slides", "Prezentacje", "slideshow", False, ["application/vnd.openxmlformats-officedocument.presentationml.presentation"]),
    "vector": ("Vector", "Wektory", "polyline", False, ["image/svg+xml"]),
    "pdf": ("PDF", "PDF", "picture_as_pdf", False, ["application/pdf"]),
    "chess": ("Chess", "Szachy", "chess", False, []),
    "dino": ("Dino", "Dino", "pets", False, []),
    "cookie": ("Cookie", "Ciastko", "cookie", False, []),
    "studio": ("Beat Studio", "Studio bitów", "piano", True, []),
    "cut": ("Film editor", "Edytor filmów", "movie_edit", True, ["video/*"]),
    "keyboard": ("Leafy keyboard", "Klawiatura Leafy", "keyboard", False, []),
    "home": ("Leafy home screen", "Ekran główny Leafy", "home", False, []),
    "phone": ("Phone", "Telefon", "call", False, []),
    "messages": ("Messages", "Wiadomości", "chat", False, []),
    "calendar": ("Calendar", "Kalendarz", "calendar_month", False, []),
    "weather": ("Weather", "Pogoda", "partly_cloudy_day", False, []),
    "recorder": ("Recorder", "Dyktafon", "mic", False, []),
    "music": ("Music", "Muzyka", "music_note", False, []),
    "camera": ("Camera", "Aparat", "photo_camera", False, []),
    "browser": ("Browser", "Przeglądarka", "public", False, []),
    "streams": ("Streams", "Streamy", "videocam", False, []),
    "maps": ("Maps", "Mapy", "map", False, []),
    "mail": ("Mail", "Poczta", "mail", False, []),
    "auth": ("Codes", "Kody", "password", False, []),
    "root": ("LeafyAOSP", "LeafyAOSP", "eco", False, []),
    "shrink": ("Shrinker", "Zmniejszacz", "compress", False, []),
    "translate": ("Translator", "Tłumacz", "translate", False, []),
    "store": ("Store", "Sklep", "store", False, []),
    "ai": ("Leafy AI", "Leafy AI", "auto_awesome", False, []),
}


DEFAULT = '<category android:name="android.intent.category.DEFAULT"/>'


def answers(name, files, opens):
    """The window again, for apps that wait for what one chooses in it."""
    if name in ("gallery", "phone"):
        # Before Android's own windows, which stand at 101 to 120.
        opens = opens.replace("<intent-filter>", '<intent-filter android:priority="130">')
    opens = opens.replace(DEFAULT, DEFAULT + '<category android:name="android.intent.category.OPENABLE"/>') if name != "camera" else opens
    return (f'<activity android:name="org.leafy.app.Answer" android:exported="true" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|keyboard|keyboardHidden|navigation|uiMode|density|layoutDirection|locale|fontScale|assetsPaths"'
            f' android:windowSoftInputMode="adjustResize|stateHidden"><meta-data android:name="app" android:value="{name}"/><meta-data android:name="files" android:value="{str(files).lower()}"/>{opens}</activity>')


def filter_(actions, schemes="", types="", browsable=False):
    data = "".join(f'<data android:scheme="{x}"/>' for x in schemes.split()) + "".join(f'<data android:mimeType="{x}"/>' for x in types.split())
    acts = "".join(f'<action android:name="{a if "." in a else "android.intent.action." + a}"/>' for a in actions.split())
    more = '<category android:name="android.intent.category.BROWSABLE"/>' if browsable else ""
    return f"<intent-filter>{acts}{DEFAULT}{more}{data}</intent-filter>"


SHARED = '<provider android:name="org.leafy.app.Shared" android:authorities="org.leafy.@NAME@.files" android:exported="false" android:grantUriPermissions="true"/>'

# What the lock screen shows of it.
NOW = '<provider android:name="org.leafy.app.Now" android:authorities="org.leafy.@NAME@.now" android:exported="true"/>'

HAUL = '<service android:name="org.leafy.app.Haul" android:exported="false" android:foregroundServiceType="dataSync"/>'

# What an app with a Java half (`Part`) needs in its manifest.
EXTRA = {
    "phone": {
        "answers": filter_("PICK GET_CONTENT", types=" ".join(f"vnd.android.cursor.{a}/{b}" for a in ("dir", "item") for b in ("contact", "phone", "phone_v2", "email_v2"))),
        "perms": "READ_CONTACTS WRITE_CONTACTS READ_CALL_LOG WRITE_CALL_LOG CALL_PHONE POST_NOTIFICATIONS READ_PHONE_STATE USE_FULL_SCREEN_INTENT MANAGE_OWN_CALLS FOREGROUND_SERVICE "
                 "FOREGROUND_SERVICE_PHONE_CALL VIBRATE org.leafy.permission.INSIDE",
        "opens": filter_("DIAL") + filter_("DIAL VIEW", "tel", browsable=True) + filter_("VIEW", types="vnd.android.cursor.dir/calls") + filter_("CALL_BUTTON")
                 + filter_("VIEW", types="vnd.android.cursor.item/contact vnd.android.cursor.dir/contact") + filter_("INSERT", types="vnd.android.cursor.dir/contact vnd.android.cursor.dir/raw_contact")
                 + filter_("VIEW SEND", types="text/x-vcard text/vcard text/directory")
                 + filter_("INSERT_OR_EDIT", types="vnd.android.cursor.item/contact") + filter_("com.android.contacts.action.SHOW_OR_CREATE_CONTACT", "tel mailto"),
        "more": '<service android:name="org.leafy.app.Calls" android:exported="true" android:permission="android.permission.BIND_INCALL_SERVICE" android:foregroundServiceType="phoneCall">'
                '<meta-data android:name="android.telecom.IN_CALL_SERVICE_UI" android:value="true"/><intent-filter><action android:name="android.telecom.InCallService"/></intent-filter></service>'
                '<receiver android:name="org.leafy.app.Calls$Buttons" android:exported="false"/>'
                # (Before the first unlock too: Android says them right after a start.) With this Android leaves missed calls to us instead of saying them a second time.
                '<receiver android:name="org.leafy.app.Calls$Missed" android:directBootAware="true" android:exported="true" android:permission="android.permission.MODIFY_PHONE_STATE"><intent-filter><action android:name="android.telecom.action.SHOW_MISSED_CALLS_NOTIFICATION"/></intent-filter></receiver>',
    },
    "calendar": {
        "perms": "READ_CALENDAR WRITE_CALENDAR POST_NOTIFICATIONS RECEIVE_BOOT_COMPLETED",
        "opens": filter_("VIEW", types="time/epoch vnd.android.cursor.item/event") + filter_("INSERT EDIT", types="vnd.android.cursor.item/event vnd.android.cursor.dir/event")
                 + '<intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.APP_CALENDAR"/></intent-filter>',
        "more": '<receiver android:name="org.leafy.app.Dates$Due" android:exported="true"><intent-filter><action android:name="android.intent.action.EVENT_REMINDER"/><data android:scheme="content"/></intent-filter></receiver>' + NOW,
    },
    "weather": {"perms": "INTERNET ACCESS_COARSE_LOCATION", "more": NOW},
    "recorder": {
        "perms": "RECORD_AUDIO FOREGROUND_SERVICE FOREGROUND_SERVICE_MICROPHONE POST_NOTIFICATIONS WAKE_LOCK",
        "opens": filter_("android.provider.MediaStore.RECORD_SOUND"),
        "more": '<service android:name="org.leafy.app.Voice$Tape" android:exported="false" android:foregroundServiceType="microphone"/>',
    },
    "music": {
        "perms": "READ_MEDIA_AUDIO POST_NOTIFICATIONS FOREGROUND_SERVICE FOREGROUND_SERVICE_MEDIA_PLAYBACK FOREGROUND_SERVICE_DATA_SYNC WAKE_LOCK INTERNET ACCESS_NETWORK_STATE MODIFY_AUDIO_SETTINGS",
        "opens": filter_("VIEW", types="audio/*") + filter_("MUSIC_PLAYER")
                 + '<intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.APP_MUSIC"/></intent-filter>',
        "more": '<service android:name="org.leafy.app.Music$Stage" android:exported="false" android:foregroundServiceType="mediaPlayback"/>' + NOW + HAUL,
    },
    "camera": {
        "perms": "CAMERA RECORD_AUDIO READ_MEDIA_IMAGES READ_MEDIA_VIDEO ACCESS_COARSE_LOCATION ACCESS_FINE_LOCATION",
        "opens": filter_("android.media.action.STILL_IMAGE_CAMERA") + filter_("android.media.action.STILL_IMAGE_CAMERA_SECURE") + filter_("android.media.action.VIDEO_CAMERA"),
        "answers": filter_("android.media.action.IMAGE_CAPTURE") + filter_("android.media.action.VIDEO_CAPTURE") + filter_("com.google.zxing.client.android.SCAN"),
    },
    "gallery": {"perms": "USE_BIOMETRIC", "answers": filter_("PICK GET_CONTENT", types="image/* video/* vnd.android.cursor.dir/image vnd.android.cursor.dir/video")},
    "files": {"perms": "", "answers": filter_("GET_CONTENT", types="*/*")},
    "streams": {
        "perms": "INTERNET",
        "opens": "".join(f'<intent-filter><action android:name="android.intent.action.VIEW"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.BROWSABLE"/>'
                         f'<data android:scheme="https" android:host="{h}" android:pathPattern="/[a-zA-Z0-9_]*"/></intent-filter>' for h in ("www.twitch.tv", "m.twitch.tv", "twitch.tv")),
    },
    "maps": {"perms": "INTERNET ACCESS_COARSE_LOCATION ACCESS_FINE_LOCATION", "opens": filter_("VIEW", "geo google.navigation", browsable=True)},
    "mail": {
        "perms": "INTERNET ACCESS_NETWORK_STATE POST_NOTIFICATIONS RECEIVE_BOOT_COMPLETED",
        "opens": filter_("SENDTO VIEW", "mailto", browsable=True) + filter_("SEND SEND_MULTIPLE", types="*/*")
                 + '<intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.APP_EMAIL"/></intent-filter>',
        "more": '<service android:name="org.leafy.app.Post$Round" android:exported="false" android:permission="android.permission.BIND_JOB_SERVICE"/>'
                '<receiver android:name="org.leafy.app.Post$Act" android:exported="false"/>',
    },
    "auth": {"perms": "USE_BIOMETRIC", "opens": filter_("VIEW", "otpauth otpauth-migration", browsable=True)},
    "root": {"perms": "INTERNET RECEIVE_BOOT_COMPLETED", "opens": "",
             "more": '<activity-alias android:name="org.leafy.app.Door" android:targetActivity="org.leafy.app.MainActivity" android:exported="true"><intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.LAUNCHER"/></intent-filter><meta-data android:name="app" android:value="root"/><meta-data android:name="files" android:value="false"/></activity-alias>'
                     '<receiver android:name="org.leafy.app.Setup$Rise" android:exported="false"><intent-filter><action android:name="android.intent.action.BOOT_COMPLETED"/></intent-filter></receiver>'},
    "shrink": {"perms": "", "opens": filter_("SEND", types="video/* image/*")},
    "translate": {"perms": "INTERNET", "opens": filter_("PROCESS_TEXT SEND TRANSLATE", types="text/plain")},
    "browser": {
        "perms": "INTERNET ACCESS_NETWORK_STATE CAMERA RECORD_AUDIO MODIFY_AUDIO_SETTINGS ACCESS_COARSE_LOCATION ACCESS_FINE_LOCATION",
        "opens": filter_("VIEW", "http https", browsable=True) + filter_("WEB_SEARCH") + filter_("SEND", types="text/plain")
                 + '<intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.APP_BROWSER"/></intent-filter>',
        "more": '<activity android:name="org.leafy.app.Secret" android:process=":private" android:exported="false" android:excludeFromRecents="true" android:taskAffinity="org.leafy.browser.private" android:launchMode="singleTask"'
                ' android:windowSoftInputMode="adjustResize" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|uiMode|fontScale"><meta-data android:name="app" android:value="browser"/></activity>'
                '<activity android:name="org.leafy.app.Site" android:exported="false" android:documentLaunchMode="intoExisting" android:taskAffinity="org.leafy.browser.site" android:theme="@style/Leafy"'
                ' android:windowSoftInputMode="adjustResize" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|uiMode|fontScale"/>',
    },
    # Never INSTALL_PACKAGE: Android will not start with two system installers.
    "store": {
        "perms": "INTERNET INSTALL_PACKAGES REQUEST_INSTALL_PACKAGES REQUEST_DELETE_PACKAGES UPDATE_PACKAGES_WITHOUT_USER_ACTION QUERY_ALL_PACKAGES POST_NOTIFICATIONS FOREGROUND_SERVICE FOREGROUND_SERVICE_DATA_SYNC",
        "opens": filter_("VIEW", "content file", "application/vnd.android.package-archive application/vnd.apkm application/xapk-package-archive application/apks application/zip application/octet-stream") + filter_("VIEW", "market", browsable=True)
                 + '<intent-filter><action android:name="android.intent.action.VIEW"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.BROWSABLE"/>'
                   '<data android:scheme="https" android:host="f-droid.org" android:pathPattern=".*/packages/.*"/></intent-filter>'
                   '<intent-filter><action android:name="android.intent.action.VIEW"/><category android:name="android.intent.category.DEFAULT"/><category android:name="android.intent.category.BROWSABLE"/>'
                   '<data android:scheme="https" android:host="play.google.com" android:pathPrefix="/store/apps/details"/></intent-filter>',
        "more": HAUL + '<receiver android:name="org.leafy.app.Shop$Done" android:exported="false"/><activity android:name="org.leafy.app.Rom" android:exported="false" android:theme="@android:style/Theme.Translucent.NoTitleBar" android:excludeFromRecents="true" android:taskAffinity=""/>',
    },
    "messages": {
        "perms": "READ_SMS SEND_SMS RECEIVE_SMS RECEIVE_MMS RECEIVE_WAP_PUSH READ_CONTACTS POST_NOTIFICATIONS READ_PHONE_STATE VIBRATE",
        "opens": filter_("SENDTO VIEW", "sms smsto mms mmsto", browsable=True) + filter_("SEND", types="text/plain image/*"),
        "more": '<receiver android:name="org.leafy.app.Texts$In" android:exported="true" android:permission="android.permission.BROADCAST_SMS">'
                '<intent-filter><action android:name="android.provider.Telephony.SMS_DELIVER"/></intent-filter></receiver>'
                '<receiver android:name="org.leafy.app.Pushes" android:exported="true" android:permission="android.permission.BROADCAST_WAP_PUSH">'
                '<intent-filter><action android:name="android.provider.Telephony.WAP_PUSH_DELIVER"/><data android:mimeType="application/vnd.wap.mms-message"/></intent-filter></receiver>'
                '<service android:name="org.leafy.app.Texts$Quick" android:exported="true" android:permission="android.permission.SEND_RESPOND_VIA_MESSAGE">'
                '<intent-filter><action android:name="android.intent.action.RESPOND_VIA_MESSAGE"/><category android:name="android.intent.category.DEFAULT"/>'
                '<data android:scheme="sms"/><data android:scheme="smsto"/><data android:scheme="mms"/><data android:scheme="mmsto"/></intent-filter></service>'
                '<provider android:name="org.leafy.app.Mms$Files" android:authorities="org.leafy.messages.mms" android:exported="false" android:grantUriPermissions="true"/>',
    },
}


def run(*cmd, **kw):
    env = dict(os.environ, JAVA_HOME=str(JDK), PATH=f"{JDK}/bin:{os.environ['PATH']}", **kw.pop("env", {}))
    r = subprocess.run([str(c) for c in cmd], env=env, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"{cmd[0]}: failed\n{(r.stdout + r.stderr)[-6000:]}")
    return r.stdout


def fresh(d):
    shutil.rmtree(d, ignore_errors=True)
    d.mkdir(parents=True)
    return d


def native(target, features, abi, crate, profile="release"):
    """One Rust library for `abi`."""
    triple, _ = ABIS[abi]
    clang = NDK / f"{triple}31-clang"
    up = triple.upper().replace("-", "_")
    # 16 kB pages: Android 15+ refuses less on some phones.
    env = {f"CARGO_TARGET_{up}_LINKER": str(clang), f"CC_{triple.replace('-', '_')}": str(clang),
           f"AR_{triple.replace('-', '_')}": str(NDK / "llvm-ar"),
           "LEAFY_VERSION": VERSION[1],
           f"CARGO_TARGET_{up}_RUSTFLAGS": "-C link-arg=-Wl,-z,max-page-size=16384"
           # No paths of the computer it was built on.
           f" --remap-path-prefix={ROOT}=leafy --remap-path-prefix={Path.home()}=home"}
    run("cargo", "build", "--profile", profile, "--target", triple, *(["--features", features] if features else []), cwd=crate, env=env)
    return plain(ROOT / "target" / triple / profile / target)


def plain(file):
    """Takes the builder's home folder out of what the compiler could not be told to leave out; the length stays."""
    home = str(Path.home()).encode()
    data = file.read_bytes()
    if home + b"/" in data:
        file.write_bytes(data.replace(home + b"/", b"/" + b"_" * (len(home) - 1) + b"/"))
    return file


def effects(abi):
    """core/fx for `abi` (arm too: the audio service of some 64-bit phones is a 32-bit one)."""
    triple = {"arm64": "aarch64-linux-android", "x86_64": "x86_64-linux-android", "arm": "armv7a-linux-androideabi"}[abi]
    out = fresh(WORK / "fx" / abi) / "libleafyfx.so"
    run(NDK / f"{triple}30-clang", "-O2", "-ffast-math", "-fno-finite-math-only", "-shared", "-fPIC", "-fvisibility=hidden", "-Wl,-z,max-page-size=16384", "-s", "-o", out, ROOT / "core/fx/fx.c", "-lm")
    return out


def dex(sources, work, classpath=(), with_=()):
    """Compile Java files to `work/dex/classes.dex`."""
    classes, dexes = fresh(work / "classes"), fresh(work / "dex")
    cp = ":".join(str(p) for p in (PLATFORM, *classpath, *with_))
    run("javac", "-nowarn", "-source", "17", "-target", "17", "-encoding", "UTF-8", "-cp", cp, "-d", classes, *sources)
    # -cp with the platform instead of --release: hidden classes are stubs of ours.
    run(BT / "d8", "--release", "--min-api", "31", "--lib", PLATFORM, *(f"--classpath={p}" for p in ()), "--output", dexes, *classes.rglob("*.class"), *with_)
    return dexes


def key():
    if not KEY.exists():
        run("keytool", "-genkeypair", "-keystore", KEY, "-storepass", "leafyaosp", "-keypass", "leafyaosp", "-alias", "leafy", "-keyalg", "RSA",
            "-keysize", "3072", "-validity", "20000", "-dname", "CN=LeafyAOSP")
    return KEY


def pack(name, manifest, res, dexes, libs, out, meta=None, extra=()):
    """aapt2 + dex + libraries → a signed APK."""
    work = WORK / name
    (work / "AndroidManifest.xml").write_text(manifest)
    compiled = fresh(work / "flat")
    for r in res:
        run(BT / "aapt2", "compile", "--dir", r, "-o", compiled / f"{len(list(compiled.iterdir()))}.zip")
    base = work / "base.apk"
    run(BT / "aapt2", "link", "-I", PLATFORM, "--manifest", work / "AndroidManifest.xml", "--min-sdk-version", "31", "--target-sdk-version", "37",
        "--version-code", VERSION[0], "--version-name", VERSION[1], "--auto-add-overlay", *extra, "-o", base, *sorted(compiled.iterdir()))
    with zipfile.ZipFile(base, "a", zipfile.ZIP_DEFLATED) as z:
        if dexes:
            for d in sorted(dexes.glob("*.dex")):
                z.write(d, d.name)
        for f in sorted((meta / "META-INF").rglob("*.*")) if meta else ():
            z.write(f, f.relative_to(meta))
        if name in ("home", "settings"):
            z.write(ROOT / "apps/host/fonts/More.ttf", "assets/signs.ttf")
            z.write(ROOT / "apps/host/fonts/MoreLine.ttf", "assets/lines.ttf")
        if name == "settings":
            for f in sorted((ROOT / "settings/assets/clocks").iterdir()):
                z.write(f, f"assets/clocks/{f.name}")
            for f in ("wallfx", "walllook"):
                z.write(ROOT / f"vendor/leafy-ui/assets/shaders/{f}.glsl", f"assets/{f}.glsl")
        for abi, lib in libs:
            z.write(lib, f"lib/{ABIS[abi][1]}/{lib.name}", zipfile.ZIP_DEFLATED if name == "root" else zipfile.ZIP_STORED)
        if name == "cut":
            # A small ffmpeg of ours: tools/ffmpeg.sh.
            for abi, _ in libs:
                z.write(plain(KIT / f"ffmpeg/out-{abi}/ffmpeg"), f"lib/{ABIS[abi][1]}/libffmpeg.so", zipfile.ZIP_DEFLATED)
        if name == "root":
            engine(z, [abi for abi, _ in libs])
    aligned = work / "aligned.apk"
    run(BT / "zipalign", "-f", "-P", "16", "4", base, aligned)
    out.parent.mkdir(parents=True, exist_ok=True)
    # APatch's kernel part believes an app signed in the second way and no other.
    only = ("--v1-signing-enabled", "false", "--v2-signing-enabled", "true", "--v3-signing-enabled", "false") if name == "root" else ()
    run(BT / "apksigner", "sign", *only, "--ks", key(), "--ks-pass", "pass:leafyaosp", "--key-pass", "pass:leafyaosp", "--v4-signing-enabled", "false", "--out", out, aligned)
    print(f"{out.relative_to(ROOT)}  {out.stat().st_size // 1024} kB")


def engine(z, abis):
    """APatch's tools and scripts, our kernel part, and the module to install."""
    with zipfile.ZipFile(part("apatch")) as a:
        for n in ("boot_patch.sh", "boot_extract.sh", "boot_unpatch.sh", "util_functions.sh"):
            z.writestr(f"assets/{n}", a.read(f"assets/{n}"))
        for n in ("apd", "busybox", "kptools"):
            if "arm64" in abis:
                z.writestr(f"lib/arm64-v8a/lib{n}.so", a.read(f"lib/arm64-v8a/lib{n}.so"), zipfile.ZIP_DEFLATED)
            # Only for trying the installer in an emulator.
            tried = ROOT / f"bundle/cache/x86_64/lib{n}.so"
            if "x86_64" in abis and tried.exists():
                z.write(tried, f"lib/x86_64/lib{n}.so")
    z.write(ROOT / "apps/root/kpimg", "assets/kpimg")
    leafy = OUT / f"LeafyAOSP-{VERSION[1]}.zip"
    if leafy.exists():
        z.write(leafy, "assets/leafy.zip", zipfile.ZIP_STORED)
    else:
        print("root: no module inside; build it first")


def glyph(name):
    """A Material Symbol as path data in a 108×108 adaptive icon. Drawn once
    from the font (needs fontTools), then kept in tools/glyphs.json."""
    store = ROOT / "tools/glyphs.json"
    known = json.loads(store.read_text()) if store.exists() else {}
    if name not in known:
        code = """
import sys
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
f = TTFont(sys.argv[1])
g = f.getGlyphSet(location={"FILL": 1, "wght": 500, "opsz": 48, "GRAD": 0})
n = sys.argv[2]
k = 46.0 / f["head"].unitsPerEm
p = SVGPathPen(g, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
g[n + ".fill" if n + ".fill" in g else n].draw(TransformPen(p, (k, 0, 0, -k, 31, 77)))
print(p.getCommands())
"""
        known[name] = run(KIT / "venv/bin/python", "-c", code, KIT / "MaterialSymbolsRounded.ttf", name).strip()
        store.write_text(json.dumps(known, indent=0, sort_keys=True))
    return known[name]


def icon(dest, symbol):
    d = dest / "drawable"
    a = dest / "mipmap-anydpi-v26"
    for p in (d, a):
        p.mkdir(parents=True, exist_ok=True)
    vector = '<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108"><path android:fillColor="{}" android:pathData="{}"/></vector>'
    (d / "ic_front.xml").write_text(vector.format("@android:color/system_accent1_700", glyph(symbol)))
    (a / "ic_app.xml").write_text('<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android"><background android:drawable="@android:color/system_accent1_100"/><foreground android:drawable="@drawable/ic_front"/><monochrome android:drawable="@drawable/ic_front"/></adaptive-icon>')


def strings(dest, en, pl):
    for folder, label in (("values", en), ("values-pl", pl)):
        (dest / folder).mkdir(parents=True, exist_ok=True)
        (dest / folder / "strings.xml").write_text(f'<resources><string name="app">{label}</string></resources>')


def apps(names, abis, shared=False):
    """`shared`: without the native library, which then lies once beside them."""
    java = sorted((ROOT / "apps/java").rglob("*.java"))
    WORK.mkdir(parents=True, exist_ok=True)
    dexes = dex(java, WORK / "java", with_=[part("zxing")])
    for name in names:
        en, pl, symbol, files, opens = APPS[name]
        work = fresh(WORK / name)
        res = work / "res"
        icon(res, symbol)
        strings(res, en, pl)
        libs = []
        for abi in () if shared else abis:
            built = native("libleafy.so", "all" if FAST else name, abi, ROOT / "apps/host", "fast" if FAST else "release")
            mine = work / abi / "libleafy.so"
            mine.parent.mkdir()
            shutil.copy(built, mine)
            libs.append((abi, mine))
        filters = "".join(f'<data android:mimeType="{m}"/>' for m in opens)
        opener = f'<intent-filter><action android:name="android.intent.action.VIEW"/><action android:name="android.intent.action.EDIT"/><category android:name="android.intent.category.DEFAULT"/><data android:scheme="content"/><data android:scheme="file"/>{filters}</intent-filter>' if opens else ""
        perms = '<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE"/>' if files else ""
        if name == "ai":
            perms += '<uses-permission android:name="android.permission.INTERNET"/>'
        more = ""
        if name == "clock":
            perms += "".join(f'<uses-permission android:name="android.permission.{p}"/>' for p in ("USE_EXACT_ALARM", "POST_NOTIFICATIONS", "USE_FULL_SCREEN_INTENT", "RECEIVE_BOOT_COMPLETED", "VIBRATE"))
            when = "".join(f'<action android:name="android.intent.action.{a}"/>' for a in ("BOOT_COMPLETED", "MY_PACKAGE_REPLACED", "TIMEZONE_CHANGED", "TIME_SET"))
            more = f'<receiver android:name="org.leafy.app.Alarms" android:exported="false"><intent-filter>{when}</intent-filter></receiver>'
            more += '<activity android:name="org.leafy.app.SetClock" android:exported="true" android:permission="com.android.alarm.permission.SET_ALARM" android:theme="@android:style/Theme.Translucent.NoTitleBar" android:excludeFromRecents="true" android:taskAffinity=""><intent-filter><action android:name="android.intent.action.SET_ALARM"/><action android:name="android.intent.action.SET_TIMER"/><category android:name="android.intent.category.DEFAULT"/></intent-filter></activity>'
            opener += '<intent-filter><action android:name="android.intent.action.SHOW_ALARMS"/><action android:name="android.intent.action.SHOW_TIMERS"/><category android:name="android.intent.category.DEFAULT"/></intent-filter>'
        if name in ("monitor", "files"):
            perms += '<uses-permission android:name="android.permission.QUERY_ALL_PACKAGES"/>'
        if name in EXTRA:
            x = EXTRA[name]
            perms += "".join(f'<uses-permission android:name="{p if "." in p else "android.permission." + p}"/>' for p in x["perms"].split())
            opener += x.get("opens", "")
            more += x.get("more", "")
            if "answers" in x:
                more += answers(name, files, x["answers"])
        manifest = (ROOT / "apps/AndroidManifest.xml").read_text()
        own = [ROOT / "apps/res", res]
        if name == "keyboard":
            # A service only: there is no window to open.
            manifest = re.sub(r"<activity.*</activity>", "", manifest, flags=re.S)
            perms = '<uses-permission android:name="android.permission.VIBRATE"/>'
            more = ('<service android:name="org.leafy.app.Keyboard" android:exported="true" android:permission="android.permission.BIND_INPUT_METHOD">'
                    '<intent-filter><action android:name="android.view.InputMethod"/></intent-filter><meta-data android:name="android.view.im" android:resource="@xml/keyboard"/></service>')
            manifest = manifest.replace("<queries>", '<queries><intent><action android:name="android.view.InputMethod"/></intent>', 1)
            own.append(ROOT / "apps/keyboard")
        if name == "music":
            # A server at home seldom has a certificate.
            manifest = manifest.replace("<application ", '<application android:usesCleartextTraffic="true" ', 1)
        if name == "root":
            # The sign on the home screen is a door that can be taken away; the
            # tools inside have to lie on the disk to be run.
            manifest = manifest.replace('<category android:name="android.intent.category.LAUNCHER"/>', "").replace('extractNativeLibs="false"', 'extractNativeLibs="true"')
        if name == "cut":
            manifest = manifest.replace('extractNativeLibs="false"', 'extractNativeLibs="true"')
        if name == "home":
            manifest = manifest.replace('"org.leafy.app.MainActivity" android:exported="true"', '"org.leafy.app.Home" android:exported="true" android:excludeFromRecents="true" android:stateNotNeeded="true" android:resumeWhilePausing="true" android:taskAffinity=""')
            manifest = manifest.replace('<category android:name="android.intent.category.LAUNCHER"/>', '<category android:name="android.intent.category.HOME"/><category android:name="android.intent.category.DEFAULT"/>')
            opener = '<intent-filter><action android:name="android.intent.action.ALL_APPS"/><category android:name="android.intent.category.DEFAULT"/></intent-filter>'
            more = '<activity android:name="org.leafy.app.Pin" android:exported="true" android:excludeFromRecents="true" android:noHistory="true" android:theme="@android:style/Theme.Translucent.NoTitleBar"><intent-filter><action android:name="android.content.pm.action.CONFIRM_PIN_SHORTCUT"/><category android:name="android.intent.category.DEFAULT"/></intent-filter></activity>'
            perms = "".join(f'<uses-permission android:name="android.permission.{p}"/>' for p in ("QUERY_ALL_PACKAGES", "EXPAND_STATUS_BAR", "REQUEST_DELETE_PACKAGES", "MEDIA_CONTENT_CONTROL", "READ_WALLPAPER_INTERNAL", "SET_WALLPAPER", "BIND_APPWIDGET", "VIBRATE", "USE_BIOMETRIC")) + '<uses-permission android:name="org.leafy.permission.INSIDE"/>'
        if ".VIBRATE\"" not in perms:
            perms += '<uses-permission android:name="android.permission.VIBRATE"/>'
        for k, v in {"@MORE@": more + (SHARED if name != "keyboard" else ""), "@PERMS@": perms, "@OPENER@": opener, "@FILES@": str(files).lower(), "@NAME@": name}.items():
            manifest = manifest.replace(k, v)
        pack(name, manifest, own, dexes, libs, (WORK if shared else OUT) / f"leafy-{name}.apk")


# Where in the system's own Settings a page of ours stands.
TILES = {"look": "display", "wall": "display", "glass": "display", "motion": "display", "bar": "display", "qs": "display", "home": "display", "handle": "system", "keys": "system",
         "lock": "security", "net": "wireless", "power": "battery", "sound": "sound", "auto": "system", "apps": "apps", "glyph": "display", "updates": "system", "root": "homepage"}

TILE = '<intent-filter><action android:name="com.android.settings.action.IA_SETTINGS"/></intent-filter><meta-data android:name="com.android.settings.category" android:value="com.android.settings.category.ia.{}"/>'

# On the first page a tile without a group stands outside the cards.
GROUP = '<meta-data android:name="com.android.settings.group_key" android:value="top_level_security_privacy_category"/>'


def schema():
    """`(pages, defaults)` of core/schema/settings.txt."""
    pages, defaults = [], {}
    for line in (ROOT / "core/schema/settings.txt").read_text().splitlines():
        if line.startswith("="):
            pages.append([c.strip() for c in line[1:].split("|")])
        elif line.strip() and not line.startswith("#"):
            c = [c.strip() for c in line.split("|")]
            defaults[c[0]] = c[2]
    return pages, defaults


def settings(abis):
    pages, defaults = schema()
    work = fresh(WORK / "settings")
    made = work / "java/org/leafy/settings/Defaults.java"
    made.parent.mkdir(parents=True)
    puts = "".join(f"        ALL.put({json.dumps(k)}, {json.dumps(v)});\n" for k, v in defaults.items())
    made.write_text("package org.leafy.settings;\n\n/** Written by tools/build.py from core/schema/settings.txt. */\nfinal class Defaults {\n"
                    f"    static final java.util.Map<String, String> ALL = new java.util.TreeMap<>();\n    static {{\n{puts}    }}\n}}\n")
    java = [*sorted((ROOT / "apps/java").rglob("*.java")), *sorted((ROOT / "settings/java").rglob("*.java")), made]
    dexes = dex(java, work, [KIT / "libs/libxposed-api.jar"], [part("zxing")])
    res = work / "res"
    icon(res, "tune")
    vector = '<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="24dp" android:height="24dp" android:viewportWidth="46" android:viewportHeight="46"><group android:translateX="-31" android:translateY="-31"><path android:fillColor="@android:color/black" android:pathData="{}"/></group></vector>'
    aliases = []
    for lang, at in (("values", 0), ("values-pl", 1)):
        (res / lang).mkdir(parents=True, exist_ok=True)
        rows = "".join(f'<string name="{p[0]}">{p[2 + at]}</string><string name="{p[0]}_about">{p[4 + at]}</string>' for p in pages)
        (res / lang / "strings.xml").write_text(f'<resources><string name="app">{["Settings: LeafyAOSP", "Ustawienia: LeafyAOSP"][at]}</string>{rows}</resources>')
    for i, p in enumerate(pages):
        (res / f"drawable/tile_{p[0]}.xml").write_text(vector.format(glyph(p[1])))
        aliases.append(f"""
        <activity-alias android:name="org.leafy.settings.{p[0].title()}" android:targetActivity="org.leafy.app.MainActivity" android:exported="true"{' android:enabled="false"' if p[0] == "glyph" else ""} android:label="@string/{p[0]}">
            {TILE.format(TILES[p[0]]) if p[0] in TILES else ""}
            <meta-data android:name="com.android.settings.title" android:resource="@string/{p[0]}"/>
            <meta-data android:name="com.android.settings.summary" android:resource="@string/{p[0]}_about"/>
            <meta-data android:name="com.android.settings.icon" android:resource="@drawable/tile_{p[0]}"/>
            <meta-data android:name="com.android.settings.icon_tintable" android:value="true"/>
            <meta-data android:name="com.android.settings.order" android:value="{-10 - len(pages) + i}"/>
            {GROUP if p[0] == "root" else ""}
            <meta-data android:name="app" android:value="settings"/>
            <meta-data android:name="page" android:value="{p[0]}"/>
        </activity-alias>""")
    libs = []
    for abi in abis:
        mine = work / abi / "libleafy.so"
        mine.parent.mkdir()
        shutil.copy(native("libleafy.so", "all" if FAST else "settings,panel", abi, ROOT / "apps/host", "fast" if FAST else "panel"), mine)
        libs.append((abi, mine))
    (res / "xml").mkdir()
    (res / "xml/wall.xml").write_text('<wallpaper xmlns:android="http://schemas.android.com/apk/res/android" android:thumbnail="@mipmap/ic_app" android:supportsAmbientMode="true"/>')
    manifest = (ROOT / "settings/AndroidManifest.xml").read_text().replace("@TILES@", "".join(aliases))
    pack("settings", manifest, [ROOT / "apps/res", res], dexes, libs, OUT / "leafy-settings.apk", ROOT / "settings")


# What the module brings along, unchanged: name in it, file, where from, sha256.
PARTS = json.loads((ROOT / "tools/parts.json").read_text())


def part(name):
    """A component from bundle/cache, fetched when it is not there, always checked."""
    p = PARTS[name]
    f = ROOT / "bundle/cache" / p["file"]
    if not f.exists():
        f.parent.mkdir(parents=True, exist_ok=True)
        run("curl", "-fsSL", "-o", f, p["url"])
    if hashlib.sha256(f.read_bytes()).hexdigest() != p["sha256"]:
        sys.exit(f"{f}: not the file that was checked")
    return f


# In place of the system's own; the rest is for the store.
BASIC = ("home", "keyboard", "phone", "messages", "camera", "gallery", "browser", "store", "calendar", "clock", "music", "files", "calc", "notes", "recorder", "weather", "monitor")


def foundation(to, abi):
    """What modules stand on, as their makers built it: mounting, Zygisk, Xposed."""
    long, short = {"arm64": ("arm64-v8a", "armeabi-v7a"), "x86_64": ("x86_64", "x86")}[abi]

    def put(z, name, at):
        (to / at).parent.mkdir(parents=True, exist_ok=True)
        (to / at).write_bytes(z.read(name))

    with zipfile.ZipFile(part("magic-mount")) as z:
        put(z, f"bin/{long}/magic_mount_rs", "bin/mount-rs")
    with zipfile.ZipFile(part("neozygisk")) as z:
        put(z, f"bin/{long}/zygiskd", "bin/zygiskd64")
        put(z, f"lib/{long}/libzygisk_ptrace.so", "bin/zygisk-ptrace64")
        put(z, f"lib/{long}/libzygisk.so", "lib64/libzygisk.so")
    with zipfile.ZipFile(part("vector")) as z:
        # Its manager stays out: Settings does that.
        for bits, a in (("64", long), ("32", short)):
            put(z, f"lib/{a}/libzygisk.so", f"zygisk/{a}.so")
            put(z, f"bin/{a}/dex2oat", f"xps/bin/dex2oat{bits}")
            put(z, f"bin/{a}/liboat_hook.so", f"xps/bin/liboat_hook{bits}.so")
        put(z, "framework/vector.dex", "xps/framework/vector.dex")
        put(z, "daemon", "xps/daemon")
        (to / "xps/cli").write_bytes(z.read("cli").replace(b"zygisk_vector", b"leafyaosp/xps"))
        moved(z.read("daemon.apk"), to / "xps/daemon.apk")


def moved(apk, to):
    """Vector's service knows its folder by name; ours is as long, so the code only needs new sums."""
    import io, zlib
    n = 0
    with zipfile.ZipFile(io.BytesIO(apk)) as old, zipfile.ZipFile(to, "w") as new:
        for i in old.infolist():
            b = old.read(i)
            if i.filename.endswith(".dex"):
                n += b.count(b"/data/adb/modules/zygisk_vector/")
                b = bytearray(b.replace(b"/data/adb/modules/zygisk_vector/", b"/data/adb/modules/leafyaosp/xps/"))
                b[12:32] = hashlib.sha1(b[32:]).digest()
                b[8:12] = zlib.adler32(bytes(b[12:])).to_bytes(4, "little")
            new.writestr(i.filename, bytes(b), zipfile.ZIP_STORED)
    if n != 2:
        sys.exit(f"Vector: {n} paths of its own, not 2")
    # Read where it lies, not unpacked first.
    raw = to.rename(to.with_suffix(".raw"))
    run(BT / "zipalign", "-f", "-P", "16", "4", raw, to)
    raw.unlink()


def module(abis):
    settings(abis)
    apps(BASIC, abis, True)
    work = fresh(WORK / "module")
    shutil.copytree(ROOT / "module", work, dirs_exist_ok=True)
    prop = work / "module.prop"
    prop.write_text(prop.read_text().replace("@VERSION@", VERSION[1]).replace("@CODE@", str(VERSION[0])))
    for abi in abis:
        its = work / "abi" / abi
        foundation(its, abi)
        shutil.copy(native("leafyd", "", abi, ROOT / "core/leafyd"), its / "bin/leafyd")
        home = its / "system/system_ext/priv-app/LeafyHome"
        home.mkdir(parents=True)
        shutil.copy(native("libleafy.so", "all" if FAST else ",".join(BASIC), abi, ROOT / "apps/host", "fast" if FAST else "release"), home)
    for abi in {*abis, *(["arm"] if "arm64" in abis else [])}:
        (work / "fx" / abi).mkdir(parents=True)
        shutil.copy(effects(abi), work / "fx" / abi)
    ext = work / "system/system_ext"
    (ext / "priv-app/LeafySettings").mkdir(parents=True)
    shutil.copy(OUT / "leafy-settings.apk", ext / "priv-app/LeafySettings/LeafySettings.apk")
    for name in BASIC:
        d = ext / ("priv-app" if name in ("home", "store", "gallery", "phone") else "app") / f"Leafy{name.title()}"
        d.mkdir(parents=True)
        shutil.copy(WORK / f"leafy-{name}.apk", d / f"{d.name}.apk")
    (ext / "etc/permissions").mkdir(parents=True)
    (ext / "etc/permissions/privapp-org.leafy.settings.xml").write_text('<permissions><privapp-permissions package="org.leafy.settings"><permission name="android.permission.SET_WALLPAPER_COMPONENT"/><permission name="android.permission.PACKAGE_USAGE_STATS"/><permission name="android.permission.READ_WALLPAPER_INTERNAL"/></privapp-permissions></permissions>\n')
    (ext / "etc/permissions/privapp-org.leafy.home.xml").write_text(
        '<permissions><privapp-permissions package="org.leafy.home"><permission name="android.permission.MEDIA_CONTENT_CONTROL"/>'
        '<permission name="android.permission.READ_WALLPAPER_INTERNAL"/><permission name="android.permission.BIND_APPWIDGET"/></privapp-permissions></permissions>\n')
    # What is tapped in the store is installed, without Android asking once more.
    (ext / "etc/permissions/privapp-org.leafy.store.xml").write_text('<permissions><privapp-permissions package="org.leafy.store"><permission name="android.permission.INSTALL_PACKAGES"/></privapp-permissions></permissions>\n')
    rules = [zipfile.ZipFile(part(n)).read("sepolicy.rule").decode() for n in ("neozygisk", "vector")]
    (work / "sepolicy.rule").write_text("\n".join(rules))
    out = OUT / f"LeafyAOSP-{VERSION[1]}.zip"
    out.unlink(missing_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(p for p in work.rglob("*") if p.is_file()):
            z.write(f, f.relative_to(work))
    print(f"{out.relative_to(ROOT)}  {out.stat().st_size // 1024} kB")


def main():
    global FAST
    args = sys.argv[1:]
    if "--fast" in args:
        FAST = True
        args.remove("--fast")
    abis = ["arm64"]
    if "--abi" in args:
        i = args.index("--abi")
        abis = args[i + 1].split(",")
        del args[i:i + 2]
    if args[:1] == ["apps"]:
        apps(args[1:] or list(APPS), abis)
    elif args[:1] == ["settings"]:
        settings(abis)
    elif args[:1] == ["module"]:
        module(abis)
    elif args[:1] == ["daemon"]:
        for abi in abis:
            out = OUT / f"leafyd-{abi}"
            OUT.mkdir(exist_ok=True)
            shutil.copy(native("leafyd", "", abi, ROOT / "core/leafyd"), out)
            print(f"{out.relative_to(ROOT)}  {out.stat().st_size // 1024} kB")
    elif args[:1] == ["effects"]:
        for abi in abis:
            print(effects(abi))
    elif args[:1] == ["news"]:
        for name, p in PARTS.items():
            if "github.com" in p["url"]:
                run("curl", "-fsS", "-o", "/dev/null", "-w", f"{name}: {p['url'].split('/')[-2]}, newest %{{redirect_url}}\n", f"https://github.com/{p['repo']}/releases/latest")
    elif args[:1] == ["list"]:
        print(*APPS)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
