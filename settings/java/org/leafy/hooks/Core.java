package org.leafy.hooks;

import android.content.Context;
import android.content.pm.InstallSourceInfo;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.os.Binder;
import android.os.PowerManager;
import java.io.File;
import java.security.MessageDigest;
import java.util.Base64;
import javax.crypto.SecretKeyFactory;
import javax.crypto.spec.PBEKeySpec;

/** The system server: emergency PINs, sound, windows, installed apps. */
final class Core {
    private static final String PLAY = "com.android.vending";
    /** While it is there only the locking PIN opens the way to the ordinary one. */
    private static final File HELD = new File("/data/system/leafy-held");
    private final Entry x;
    private final ClassLoader cl;

    Core(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
        keys = new Keys(x, cl);
        locks = new Locks(x, cl);
        apart = new Apart(x);
        other = new Other(x);
    }

    private final Keys keys;
    private final Locks locks;
    private final Apart apart;
    private final Other other;

    void install() {
        x.part("start", () -> {
            Class<?> ams = cl.loadClass("com.android.server.am.ActivityManagerService");
            java.lang.reflect.Field context = Entry.field(ams, "mContext");
            // Providers answer from here on; never waited for.
            x.after(Entry.find(ams, "finishBooting"), (self, a, r) -> {
                Context c = (Context) context.get(self);
                Prefs.start(c, false);
                x.quiet(() -> keys.start(c));
                x.quiet(() -> locks.start(c));
                x.quiet(() -> apart.started(c));
                x.quiet(() -> other.started(c));
                c.registerReceiver(new android.content.BroadcastReceiver() {
                    @Override public void onReceive(Context c, android.content.Intent i) { x.quiet(() -> rings(c, i)); }
                }, new android.content.IntentFilter("org.leafy.phone.RINGS"), "org.leafy.permission.INSIDE", null, Context.RECEIVER_EXPORTED);
            });
        });
        x.part("buttons", keys::install);
        x.part("locked apps", locks::install);
        x.part("apart", () -> apart.install(cl));
        x.part("another phone", () -> other.install(cl));
        x.part("told", () -> new Told(x).install(cl));
        x.part("PINs", this::pins);
        // (1: every way up; Android asks for it on each turn of the phone.)
        x.part("upside down", () -> x.around(Entry.find(cl.loadClass("com.android.server.wm.DisplayRotation"), "getAllowAllRotations"), c -> {
            Object r = c.proceed();
            return Prefs.on("turn.over") ? (Object) 1 : r;
        }));
        x.part("sound", this::sound);
        x.part("screenshots", this::shots);
        x.part("source of apps", this::source);
        x.part("straight to a DAC", () -> Prefs.onChange(() -> {
            if (straight == null && !Prefs.get("sound.usb").equals("mix") && !Prefs.get("sound.usb").isEmpty()) straight = new Straight(x, Prefs.context);
            if (straight != null) straight.look();
        }));
        x.part("stop when unplugged", () -> {
            x.after(Entry.find(cl.loadClass("com.android.server.audio.AudioDeviceBroker"), "postBroadcastBecomingNoisy"), (self, a, r) -> { if (halt != null) halt.gone(); });
            // Too early there is no audio service yet; the next change tries again.
            Prefs.onChange(() -> x.quiet(() -> { if (halt == null && Prefs.on("sound.halt")) halt = new Halt(x, Prefs.context); }));
        });
        x.part("ways in", () -> Prefs.onChange(() -> {
            if (guard == null && (Prefs.get("lock.usb").matches("locked|never") || Prefs.number("lock.wifi_off", 0) > 0 || Prefs.number("lock.blue_off", 0) > 0)) guard = new Guard(x, Prefs.context);
            if (guard != null) guard.look();
        }));
        x.part("colours of the screen", () -> {
            Vivid v = new Vivid(x, cl);
            Prefs.onChange(v::look);
        });
        x.part("Vanadium", this::web);
        x.part("sleep of apps", this::sleep);
        x.part("dark apps", this::dark);
        x.part("apps on glass", () -> Prefs.onChange(this::guests));
        x.part("full screen", this::full);
        x.part("which app", this::which);
        x.part("page of an app", this::page);
        x.part("icons of modules", this::icons);
        x.part("always-on display", this::always);
        x.part("no Google apps", this::strangers);
        x.part("Google Play", () -> new Play(x, cl).install());
    }

    private Straight straight;
    private Guard guard;
    private volatile Halt halt;

    /** Apps not opened for long wait with their work; goes with deep sleep, which leafyd switches on. */
    private void sleep() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.usage.AppStandbyController"), in = cl.loadClass("com.android.server.usage.AppStandbyController$Injector");
        x.around(Entry.find(in, "isAppIdleEnabled"), k -> (boolean) k.proceed() && !Prefs.off("idle.doze") || Prefs.on("idle.doze"));
        java.lang.reflect.Field inside = Entry.field(c, "mInjector");
        x.after(Entry.find(c, "onBootPhase", int.class), (self, a, r) -> {
            if ((int) a[0] == 500) Prefs.onChange(() -> x.quiet(() -> Entry.find(c, "setAppIdleEnabled", boolean.class).invoke(self, Entry.find(in, "isAppIdleEnabled").invoke(inside.get(self)))));
        });
    }

    /** Android's own way to darken an app that has no dark theme, for the chosen ones. */
    private void dark() throws Throwable {
        x.around(Entry.find(cl.loadClass("com.android.server.UiModeManagerService$Stub"), "getForceInvertState", int.class), c -> {
            Object r = c.proceed();
            String list = Prefs.get("apps.dark");
            Context at = Prefs.context;
            if (list.isEmpty() || at == null || !at.getResources().getConfiguration().isNightModeActive()) return r;
            int uid = android.os.Binder.getCallingUid();
            long id = android.os.Binder.clearCallingIdentity();
            try {
                String[] names = at.getPackageManager().getPackagesForUid(uid);
                java.util.List<String> all = java.util.Arrays.asList(list.split("[ ,]+"));
                if (names != null) for (String n : names) if (all.contains(n)) return 1;
            } finally { android.os.Binder.restoreCallingIdentity(id); }
            return r;
        });
    }

    /** They may ask our settings how thick the glass is; no other app learns that we are here. */
    private void guests() {
        String list = (Prefs.get("apps.glass") + " " + Prefs.get("apps.font")).trim();
        if (list.isEmpty()) return;
        x.quiet(() -> {
            Context c = Prefs.context;
            Class<?> k = cl.loadClass("android.content.pm.PackageManagerInternal");
            Object pm = Entry.find(cl.loadClass("com.android.server.LocalServices"), "getService", Class.class).invoke(null, k);
            int us = c.getPackageManager().getPackageUid("org.leafy.settings", 0);
            for (String n : list.split("[ ,]+")) x.quiet(() -> Entry.find(k, "grantImplicitAccess", int.class, android.content.Intent.class, int.class, int.class, boolean.class)
                .invoke(pm, 0, null, c.getPackageManager().getPackageUid(n, 0) % 100000, us, true));
        });
    }

    /** GrapheneOS's WebView, when it is installed and chosen: apps draw their pages with it. */
    private void web() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.webkit.SystemImpl"), info = Class.forName("android.webkit.WebViewProviderInfo"), stub = cl.loadClass("com.android.server.webkit.WebViewUpdateServiceImpl2");
        var make = info.getDeclaredConstructor(String.class, String.class, boolean.class, boolean.class, String[].class);
        make.setAccessible(true);
        var context = Entry.field(c, "mContext");
        Object[] ours = {null};
        x.around(Entry.find(c, "getWebViewPackages"), k -> {
            Object all = k.proceed();
            if (!Prefs.get("apps.webview").equals("vanadium")) return all;
            if (ours[0] == null) x.quiet(() -> {
                var s = ((Context) context.get(k.getThisObject())).getPackageManager().getPackageInfo(VANADIUM, android.content.pm.PackageManager.GET_SIGNING_CERTIFICATES).signingInfo.getApkContentsSigners();
                // Only the one GrapheneOS signed.
                if (s.length != 1 || !java.util.HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(s[0].toByteArray())).equals("c6adb8b83c6d4c17d292afde56fd488a51d316ff8f2c11c5410223bff8a7dbb3")) return;
                ours[0] = make.newInstance(VANADIUM, "Vanadium", true, false, new String[] {Base64.getEncoder().encodeToString(s[0].toByteArray())});
            });
            if (ours[0] == null) return all;
            int n = java.lang.reflect.Array.getLength(all);
            Object more = java.lang.reflect.Array.newInstance(info, n + 1);
            System.arraycopy(all, 0, more, 0, n);
            java.lang.reflect.Array.set(more, n, ours[0]);
            return more;
        });
        Object[] service = {null};
        String[] was = {""};
        for (var n : stub.getDeclaredConstructors()) x.after(n, (self, a, r) -> service[0] = self);
        Runnable choose = () -> x.quiet(() -> {
            String want = Prefs.get("apps.webview");
            if (service[0] == null || want.isEmpty() || want.equals(was[0])) return;
            boolean here = true;
            try { Prefs.context.getPackageManager().getPackageInfo(VANADIUM, 0); } catch (android.content.pm.PackageManager.NameNotFoundException e) { here = false; }
            if (want.equals("vanadium") && !here) return;
            boolean first = was[0].isEmpty();
            was[0] = want;
            Object now = Entry.find(stub, "getCurrentWebViewPackage").invoke(service[0]);
            boolean on = now instanceof android.content.pm.PackageInfo p && p.packageName.equals(VANADIUM);
            if (want.equals("vanadium") == on || first && !want.equals("vanadium")) return;
            // Android stops the apps that have pages open, so only on a change.
            String to = want.equals("vanadium") ? VANADIUM : (String) Entry.field(info, "packageName").get(Entry.find(stub, "getDefaultWebViewPackage").invoke(service[0]));
            android.util.Log.i(Entry.TAG, "webview: " + Entry.find(stub, "changeProviderAndSetting", String.class).invoke(service[0], to));
        });
        Prefs.onChange(() -> new Thread(choose, "leafy-webview").start());
        // Installed after it was chosen.
        x.after(Entry.find(stub, "packageStateChanged"), (self, a, r) -> { if (VANADIUM.equals(a[0])) { ours[0] = null; new Thread(choose, "leafy-webview").start(); } });
    }

    private static final String VANADIUM = "app.vanadium.webview";

    private Object ear;

    /** While a call rings, Leafy's phone hears when the phone vibrates: apps may not ask. */
    private void rings(Context c, android.content.Intent i) throws Exception {
        Class<?> kind = Class.forName("android.os.Vibrator$OnVibratorStateChangedListener");
        android.os.Vibrator v = c.getSystemService(android.os.VibratorManager.class).getDefaultVibrator();
        if (ear != null) Entry.find(v.getClass(), "removeVibratorStateListener", kind).invoke(v, ear);
        ear = null;
        if (!i.getBooleanExtra("on", false)) return;
        android.os.Messenger back = i.getParcelableExtra("back", android.os.Messenger.class);
        ear = java.lang.reflect.Proxy.newProxyInstance(kind.getClassLoader(), new Class<?>[] {kind}, (self, m, a) -> switch (m.getName()) {
            case "hashCode" -> System.identityHashCode(self);
            case "equals" -> self == a[0];
            case "toString" -> "leafy";
            default -> { x.quiet(() -> back.send(android.os.Message.obtain(null, (boolean) a[0] ? 1 : 0))); yield null; }
        });
        Entry.find(v.getClass(), "addVibratorStateListener", java.util.concurrent.Executor.class, kind).invoke(v, c.getMainExecutor(), ear);
    }

    /** Android asks which app is to open something from a process of its own
     *  that no hook reaches; its Settings run as the same user and are reached. */
    private void which() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.wm.ActivityTaskSupervisor");
        x.after(Entry.find(c, "resolveActivity", android.content.Intent.class, android.content.pm.ResolveInfo.class, int.class, cl.loadClass("android.app.ProfilerInfo")), (self, a, r) -> {
            if (!(r instanceof android.content.pm.ActivityInfo i) || !"system:ui".equals(i.processName) || !i.name.endsWith(".ResolverActivity") || !"leafy".equals(Prefs.get("glass.asks"))) return;
            i.processName = "com.android.settings";
        });
    }

    /** What the home screen, notifications and other apps open as "App info". */
    private void page() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.wm.ActivityStarter$Request");
        java.lang.reflect.Field intent = Entry.field(c, "intent");
        x.before(Entry.find(c, "resolveActivity", cl.loadClass("com.android.server.wm.ActivityTaskSupervisor")), (self, a, r) -> {
            // The system's updates: ours stand on the same page, with a way on to these.
            if (intent.get(self) instanceof android.content.Intent u && "android.settings.SYSTEM_UPDATE_SETTINGS".equals(u.getAction()) && !u.getBooleanExtra("org.leafy.android", false)) {
                intent.set(self, new android.content.Intent().setClassName("org.leafy.settings", "org.leafy.settings.Updates").addFlags(u.getFlags()));
                return;
            }
            // A missed call opens the chosen phone app; Android's own, still there, would make it ask which.
            if (intent.get(self) instanceof android.content.Intent m && "vnd.android.cursor.dir/calls".equals(m.getType()) && m.getComponent() == null && m.getPackage() == null) {
                Context c0 = (Context) Class.forName("android.app.ActivityThread").getMethod("currentApplication").invoke(null);
                if (c0 == null) return;
                long id = Binder.clearCallingIdentity();
                try {
                    String app = c0.getSystemService(android.telecom.TelecomManager.class).getDefaultDialerPackage();
                    if (app != null && c0.getPackageManager().resolveActivity(new android.content.Intent(m).setPackage(app), 0) != null) m.setPackage(app);
                } finally { Binder.restoreCallingIdentity(id); }
                return;
            }
            if (intent.get(self) instanceof android.content.Intent d && "leafy".equals(Prefs.get("phone.page")) && phone(d) && !d.getBooleanExtra("org.leafy.android", false)) {
                intent.set(self, new android.content.Intent().setClassName("org.leafy.settings", "org.leafy.settings.Phone").addFlags(d.getFlags()));
                return;
            }
            if (!(intent.get(self) instanceof android.content.Intent i) || !android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS.equals(i.getAction()) || !"leafy".equals(Prefs.get("apps.page"))) return;
            if (i.getComponent() != null && !"com.android.settings".equals(i.getComponent().getPackageName()) || i.getBooleanExtra("org.leafy.android", false)) return;
            android.content.Intent to = new android.content.Intent(i);
            to.setSelector(null);
            to.setPackage(null);
            to.setComponent(new android.content.ComponentName("org.leafy.settings", "org.leafy.app.MainActivity"));
            intent.set(self, to);
        });
    }

    /** Modules open from Settings; no launcher is told of their icons, unless wanted. */
    private void icons() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.pm.LauncherAppsService$LauncherAppsImpl"), slice = Class.forName("android.content.pm.ParceledListSlice");
        var list = slice.getMethod("getList");
        var make = slice.getConstructor(java.util.List.class);
        var info = Entry.find(Class.forName("android.content.pm.LauncherActivityInfoInternal"), "getActivityInfo");
        var context = Entry.field(c, "mContext");
        x.around(Entry.find(c, "getLauncherActivities", String.class, String.class, android.os.UserHandle.class), k -> {
            Object[] r = {k.proceed()};
            x.quiet(() -> {
                if (r[0] == null) return;
                java.util.List<String> shown = java.util.List.of(Prefs.get("root.icons").split(","));
                var pm = ((Context) context.get(k.getThisObject())).getPackageManager();
                java.util.List<Object> left = new java.util.ArrayList<>();
                long id = Binder.clearCallingIdentity();
                try {
                    for (Object o : (java.util.List<?>) list.invoke(r[0])) {
                        var a = ((android.content.pm.ActivityInfo) info.invoke(o)).applicationInfo;
                        boolean ours = (a.flags & android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0 || shown.contains(a.packageName);
                        if (!ours) try {
                            ours = !Mods.is(pm.getApplicationInfo(a.packageName, android.content.pm.PackageManager.GET_META_DATA));
                        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
                            ours = true;
                        }
                        if (ours) left.add(o);
                    }
                } finally {
                    Binder.restoreCallingIdentity(id);
                }
                r[0] = make.newInstance(left);
            });
            return r[0];
        });
    }

    /** Asked for by its name, or from the list of Android's Settings, which shows it as one of its pieces. */
    private static boolean phone(android.content.Intent i) {
        if (android.provider.Settings.ACTION_DEVICE_INFO_SETTINGS.equals(i.getAction())) return true;
        if (i.getComponent() == null || !"com.android.settings".equals(i.getComponent().getPackageName())) return false;
        String name = i.getComponent().getClassName();
        return name.endsWith("$MyDeviceInfoActivity") || name.endsWith(".SubSettings") && "com.android.settings.deviceinfo.aboutphone.MyDeviceInfoFragment".equals(i.getStringExtra(":settings:show_fragment"));
    }

    /** Android itself reads its settings before any overlay is there. */
    private void always() throws Throwable {
        Class<?> c = cl.loadClass("android.hardware.display.AmbientDisplayConfiguration");
        x.around(Entry.find(c, "alwaysOnDisplayAvailable"), k -> Prefs.get("aod.on").equals("on") ? true : k.proceed());
        x.around(Entry.find(c, "ambientDisplayComponent"), k -> {
            Object r = k.proceed();
            return Prefs.get("aod.on").equals("on") && (r == null || r.equals("")) ? Overlays.DOZE : r;
        });
    }

    /** What Google signed is not let in at all, whoever brings it; microG and
     *  Morphe bear the same names but their own signatures. */
    private void strangers() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.pm.PackageInstallerSession");
        java.lang.reflect.Field name = Entry.field(c, "mPackageName"), signed = Entry.field(c, "mSigningDetails");
        var by = Class.forName("android.content.pm.SigningDetails").getMethod("getSignatures");
        var error = cl.loadClass("com.android.server.pm.PackageManagerException").getDeclaredConstructor(int.class, String.class);
        error.setAccessible(true);
        x.hook(Entry.find(c, "validateApkInstallLocked")).setExceptionMode(io.github.libxposed.api.XposedInterface.ExceptionMode.PASSTHROUGH).intercept(k -> {
            Object r = k.proceed();
            boolean[] theirs = {false};
            x.quiet(() -> {
                String app = (String) name.get(k.getThisObject());
                Object how = signed.get(k.getThisObject());
                if (!Prefs.off("apps.google") || app == null || !(app.startsWith("com.google.") || app.equals(PLAY) || app.equals("com.android.chrome")) || how == null) return;
                if (!(by.invoke(how) instanceof android.content.pm.Signature[] all)) return;
                for (android.content.pm.Signature s : all) {
                    var cert = (java.security.cert.X509Certificate) java.security.cert.CertificateFactory.getInstance("X.509").generateCertificate(new java.io.ByteArrayInputStream(s.toByteArray()));
                    theirs[0] |= cert.getSubjectX500Principal().getName().contains("O=Google");
                }
            });
            // -22: PackageManager.INSTALL_FAILED_VERIFICATION_FAILURE
            if (theirs[0]) throw (Throwable) error.newInstance(-22, "Google's apps are not let in (LeafyAOSP, Settings, Apps)");
            return r;
        });
    }

    private static boolean same(String kept, byte[] pin) {
        int i = kept.indexOf(':');
        if (i < 0) return false;
        try {
            char[] c = new String(pin, java.nio.charset.StandardCharsets.UTF_8).toCharArray();
            Base64.Decoder d = Base64.getDecoder();
            byte[] hash = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(new PBEKeySpec(c, d.decode(kept.substring(0, i)), 60000, 256)).getEncoded();
            return MessageDigest.isEqual(hash, d.decode(kept.substring(i + 1)));
        } catch (java.security.GeneralSecurityException | IllegalArgumentException e) {
            return false;
        }
    }

    private void pins() throws Throwable {
        Class<?> service = cl.loadClass("com.android.server.locksettings.LockSettingsService");
        Class<?> credential = Class.forName("com.android.internal.widget.LockscreenCredential");
        var bytes = Entry.find(credential, "getCredential");
        var no = Entry.find(Class.forName("com.android.internal.widget.VerifyCredentialResponse"), "fromError", new Class<?>[0]);
        x.part("length of the PIN", () -> lengths(service, credential));
        x.around(Entry.find(service, "doVerifyCredential"), c -> {
            if (!Prefs.on("lock.auto_pin") || c.getArg(0) == null) return c.proceed();
            Object copy = Entry.find(credential, "duplicate").invoke(c.getArg(0)), r = c.proceed();
            x.quiet(() -> { if ((boolean) Entry.find(no.getReturnType(), "isMatched").invoke(r)) try { learn((int) c.getArg(1), copy); } catch (Exception e) { throw new IllegalStateException(e); } });
            return r;
        });
        x.around(Entry.find(service, "doVerifyCredential"), c -> {
            String hard = Prefs.secret("secret.hard"), duress = Prefs.secret("secret.duress"), away = Prefs.secret("secret.other");
            int who = (int) c.getArg(1);
            Object typed = c.getArg(0);
            // Just after the start: held is held, also before it is known by what.
            if (!Prefs.settled && HELD.exists()) return no(no);
            if (hard.isEmpty() && duress.isEmpty() && away.isEmpty() || typed == null || !(bytes.invoke(typed) instanceof byte[] pin) || pin.length == 0) return c.proceed();
            if (same(duress, pin)) {
                new Thread(this::erase, "leafy-erase").start();
                return no(no);
            }
            if (same(hard, pin)) {
                if (HELD.exists()) {
                    HELD.delete();
                } else {
                    HELD.createNewFile();
                    long id = Binder.clearCallingIdentity();
                    try {
                        new android.os.Handler(android.os.Looper.getMainLooper()).post(() -> Prefs.context.getSystemService(PowerManager.class).reboot(null));
                    } finally {
                        Binder.restoreCallingIdentity(id);
                    }
                }
                return no(no);
            }
            // Without a locking PIN there would be no way to let it go.
            if (HELD.exists() && !hard.isEmpty()) return no(no);
            if (who == 0 && other.ready() && same(away, pin)) {
                other.enter(c.getThisObject(), new String(pin, java.nio.charset.StandardCharsets.UTF_8));
                return no(no);
            }
            if (!other.is(who)) return c.proceed();
            // The owner's PIN leads back from there.
            Object mine = Entry.find(credential, "duplicate").invoke(typed), done = c.proceed();
            var fits = Entry.find(no.getReturnType(), "isMatched");
            if (!(boolean) fits.invoke(done) && (boolean) fits.invoke(Entry.find(service, "doVerifyCredential").invoke(c.getThisObject(), mine, 0, null, c.getArg(3)))) other.back();
            return done;
        });
    }

    /** Android keeps a PIN's length only for its own automatic confirming, from six digits up. */
    private static final File LENGTHS = new File("/data/system/leafy-pin");
    private final java.util.Properties lengths = new java.util.Properties();

    private void learn(int user, Object typed) throws Exception {
        String n = "0";
        if (Prefs.on("lock.auto_pin") && (boolean) Entry.find(typed.getClass(), "isPin").invoke(typed)) n = String.valueOf(((byte[]) Entry.find(typed.getClass(), "getCredential").invoke(typed)).length);
        synchronized (lengths) {
            if (n.equals(lengths.getProperty(String.valueOf(user), "0"))) return;
            lengths.setProperty(String.valueOf(user), n);
            try (var out = new java.io.FileOutputStream(LENGTHS)) { lengths.store(out, null); }
        }
    }

    private void lengths(Class<?> service, Class<?> credential) throws Throwable {
        if (LENGTHS.exists()) try (var in = new java.io.FileInputStream(LENGTHS)) { lengths.load(in); }
        x.around(Entry.find(service, "getPinLength", int.class), k -> {
            Object r = k.proceed();
            if ((int) r > 0 || !Prefs.on("lock.auto_pin")) return r;
            synchronized (lengths) {
                int n = Integer.parseInt(lengths.getProperty(String.valueOf(k.getArg(0)), "0"));
                return n > 0 ? (Object) n : r;
            }
        });
        // Another PIN: by the old length nobody could finish typing it.
        x.around(Entry.find(service, "setLockCredentialInternal"), k -> {
            Object to = k.getArg(0), copy = Entry.find(credential, "duplicate").invoke(to), r = k.proceed();
            if (Boolean.TRUE.equals(r)) x.quiet(() -> { try { learn((int) k.getArg(2), copy); } catch (Exception e) { throw new IllegalStateException(e); } });
            return r;
        });
        Prefs.onChange(() -> { if (!Prefs.on("lock.auto_pin") && Prefs.settled && LENGTHS.exists()) { LENGTHS.delete(); synchronized (lengths) { lengths.clear(); } } });
    }

    private static Object no(java.lang.reflect.Method fromError) throws ReflectiveOperationException {
        return fromError.getParameterCount() == 0 ? fromError.invoke(null) : fromError.invoke(null, 0);
    }

    private void erase() {
        x.quiet(() -> Entry.find(android.os.RecoverySystem.class, "rebootWipeUserData", Context.class, boolean.class, String.class, boolean.class, boolean.class)
            .invoke(null, Prefs.context, false, "LeafyDuress", true, true));
    }

    /** Losing the sound to a game or a video is ignored; to a call, a ringtone or other music it is not. */
    private void sound() throws Throwable {
        Class<?> control = cl.loadClass("com.android.server.audio.MediaFocusControl");
        Class<?> requester = cl.loadClass("com.android.server.audio.FocusRequester");
        var attributes = Entry.find(requester, "getAudioAttributes");
        var client = Entry.find(requester, "getClientId");
        x.around(Entry.find(control, "propagateFocusLossFromGain_syncAf"), c -> {
            if (!Prefs.on("sound.together")) return c.proceed();
            Object winner = c.getArg(1);
            AudioAttributes a = (AudioAttributes) attributes.invoke(winner);
            int use = a.getUsage();
            boolean call = use == AudioAttributes.USAGE_VOICE_COMMUNICATION || use == AudioAttributes.USAGE_NOTIFICATION_RINGTONE || use == AudioAttributes.USAGE_ALARM
                || String.valueOf(client.invoke(winner)).startsWith("AudioFocus_For_Phone");
            boolean music = !Prefs.on("sound.both") && use == AudioAttributes.USAGE_MEDIA && a.getContentType() == AudioAttributes.CONTENT_TYPE_MUSIC && (Integer) c.getArg(0) == AudioManager.AUDIOFOCUS_GAIN;
            return call || music ? c.proceed() : null;
        });
    }

    private void shots() throws Throwable {
        Class<?> t = Class.forName("android.view.SurfaceControl$Transaction"), sc = Class.forName("android.view.SurfaceControl");
        x.around(Entry.find(t, "setSecure", sc, boolean.class), c -> Prefs.on("apps.shots") ? c.proceed(new Object[] {c.getArg(0), false}) : c.proceed());
        x.around(Entry.find(Class.forName("android.view.SurfaceControl$Builder"), "setSecure", boolean.class), c -> Prefs.on("apps.shots") ? c.proceed(new Object[] {false}) : c.proceed());
    }

    /** Only the app itself is told this; the system goes on knowing the truth. */
    private void source() throws Throwable {
        Class<?> engine = cl.loadClass("com.android.server.pm.ComputerEngine");
        var uid = Entry.find(engine, "getPackageUid", String.class, long.class, int.class);
        java.util.function.BiPredicate<Object, String> itself = (self, app) -> {
            int caller = Binder.getCallingUid();
            if (!Prefs.on("apps.store") || caller % 100000 < 10000) return false;
            long id = Binder.clearCallingIdentity();
            try {
                return (Integer) uid.invoke(self, app, 0L, caller / 100000) == caller;
            } catch (ReflectiveOperationException e) {
                return false;
            } finally {
                Binder.restoreCallingIdentity(id);
            }
        };
        x.around(Entry.find(engine, "getInstallerPackageName", String.class, int.class), c -> itself.test(c.getThisObject(), (String) c.getArg(0)) ? PLAY : c.proceed());
        var make = InstallSourceInfo.class.getDeclaredConstructor(String.class, android.content.pm.SigningInfo.class, String.class, String.class, String.class, int.class);
        make.setAccessible(true);
        x.around(Entry.find(engine, "getInstallSourceInfo", String.class, int.class), c -> {
            Object r = c.proceed();
            if (!(r instanceof InstallSourceInfo i) || !itself.test(c.getThisObject(), (String) c.getArg(0))) return r;
            // 2: PackageInstaller.PACKAGE_SOURCE_STORE
            return make.newInstance(PLAY, i.getInitiatingPackageSigningInfo(), null, PLAY, PLAY, 2);
        });
    }

    private void full() throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.wm.AppCompatAspectRatioOverrides");
        called = Entry.field(cl.loadClass("com.android.server.wm.ActivityRecord"), "packageName");
        var of = Entry.field(c, "mActivityRecord");
        for (var m : c.getDeclaredMethods()) {
            if (m.getName().equals("hasFullscreenOverride")) x.around(m, k -> whole(of.get(k.getThisObject())) ? true : k.proceed());
        }
        x.around(Entry.find(cl.loadClass("com.android.server.wm.ActivityRecord"), "getMaxAspectRatio"), k -> whole(k.getThisObject()) ? 0f : k.proceed());
    }

    private java.lang.reflect.Field called;

    private boolean whole(Object activity) throws ReflectiveOperationException {
        if (Prefs.on("apps.full")) return true;
        String some = Prefs.get("apps.full_for");
        return !some.isEmpty() && java.util.Arrays.asList(some.split("[ ,]+")).contains((String) called.get(activity));
    }
}
