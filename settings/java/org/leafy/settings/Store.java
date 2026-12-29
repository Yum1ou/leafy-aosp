package org.leafy.settings;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.database.Cursor;
import android.net.Uri;
import android.os.Binder;
import android.os.Bundle;
import android.os.Process;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.SecureRandom;
import java.util.Base64;
import java.util.Map;
import java.util.TreeMap;
import javax.crypto.SecretKeyFactory;
import javax.crypto.spec.PBEKeySpec;

/** Tells the settings to those who act on them, and to nobody else: which apps are hidden from is a secret too. */
public final class Store extends ContentProvider {
    static final Uri URI = Uri.parse("content://org.leafy.settings");
    /** What any Leafy app and the home screen may know: how things look. */
    private static final String[] LOOKS = {"color.", "glass.", "shape.", "anim.", "home.", "handle.", "touch.", "keys.", "look.icons", "look.share", "sound.feel", "sound.overlap", "sound.ears", "sound.buds_card", "bar.burn_in", "wall.", "lock.clock"};

    static Map<String, String> read(Context c, String name) {
        Map<String, String> out = new TreeMap<>();
        try {
            for (String line : Files.readAllLines(new File(c.getFilesDir(), name).toPath())) {
                int i = line.indexOf('=');
                if (i > 0) out.put(line.substring(0, i).trim(), line.substring(i + 1).trim());
            }
        } catch (IOException e) {
            // Nothing was set yet.
        }
        return out;
    }

    private static void write(Context c, String name, Map<String, String> values) throws IOException {
        StringBuilder s = new StringBuilder();
        values.forEach((k, v) -> s.append(k).append(" = ").append(v).append('\n'));
        File f = new File(c.getFilesDir(), name), part = new File(c.getFilesDir(), name + ".new");
        Files.write(part.toPath(), s.toString().getBytes(StandardCharsets.UTF_8));
        Files.move(part.toPath(), f.toPath(), StandardCopyOption.ATOMIC_MOVE);
    }

    static void set(Context c, String key, String value) throws IOException {
        Map<String, String> all = read(c, "leafy.conf");
        all.put(key, value);
        write(c, "leafy.conf", all);
        Hands.changed(c);
    }

    /** What lies behind Leafy's apps, for them alone. */
    @Override
    public android.os.ParcelFileDescriptor openFile(Uri u, String mode) throws java.io.FileNotFoundException {
        boolean figure = "/figure".equals(u.getPath());
        boolean still = "/still".equals(u.getPath());
        if (u.getPath() != null && u.getPath().matches("/face/[0-9]{1,4}/[0-9]{1,4}/[01]") && trust() > 0) {
            long me = Binder.clearCallingIdentity();
            try {
                byte[] b = Hands.face(getContext(), u.getPathSegments());
                if (b == null) throw new java.io.FileNotFoundException();
                android.os.ParcelFileDescriptor[] p = android.os.ParcelFileDescriptor.createPipe();
                new Thread(() -> {
                    try (var out = new android.os.ParcelFileDescriptor.AutoCloseOutputStream(p[1])) { out.write(b); } catch (IOException e) { /* Nobody reads it any more. */ }
                }).start();
                return p[0];
            } catch (java.io.FileNotFoundException e) {
                throw e;
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("leafy", "face", e);
                throw new java.io.FileNotFoundException();
            } finally {
                Binder.restoreCallingIdentity(me);
            }
        }
        if (u.getPath() != null && u.getPath().startsWith("/words/") && trust() > 0) {
            String lang = u.getLastPathSegment();
            if (!lang.matches(Lists.NAME)) throw new java.io.FileNotFoundException();
            return android.os.ParcelFileDescriptor.open(Lists.file(getContext(), lang), android.os.ParcelFileDescriptor.MODE_READ_ONLY);
        }
        boolean lock = "/ground-lock".equals(u.getPath()), clear = "/ground-clear".equals(u.getPath());
        if (!figure && !still && !lock && !clear && !"/ground".equals(u.getPath()) || trust() == 0) throw new java.io.FileNotFoundException();
        long id = Binder.clearCallingIdentity();
        try {
            File f = clear ? Ground.clear(getContext(), Wall.settings(getContext())) : still ? Figure.still(getContext()) : figure ? Figure.file(getContext(), Wall.settings(getContext())) : Ground.file(getContext(), Wall.settings(getContext()), lock ? Ground.lock(getContext()) : android.app.WallpaperManager.FLAG_SYSTEM);
            if (f != null) return android.os.ParcelFileDescriptor.open(f, android.os.ParcelFileDescriptor.MODE_READ_ONLY);
        } catch (IOException | RuntimeException e) {
            android.util.Log.w("leafy", "ground", e);
        } finally {
            Binder.restoreCallingIdentity(id);
        }
        throw new java.io.FileNotFoundException();
    }

    /** Keep a PIN as a slow, salted hash; an empty one takes it away. */
    static void secret(Context c, String key, String pin) {
        try {
            Map<String, String> all = read(c, "secrets");
            if (pin.isEmpty()) {
                all.remove(key);
            } else {
                byte[] salt = new byte[16];
                new SecureRandom().nextBytes(salt);
                byte[] hash = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(new PBEKeySpec(pin.toCharArray(), salt, 60000, 256)).getEncoded();
                Base64.Encoder b = Base64.getEncoder().withoutPadding();
                all.put(key, b.encodeToString(salt) + ":" + b.encodeToString(hash));
            }
            write(c, "secrets", all);
        } catch (IOException | java.security.GeneralSecurityException e) {
            android.util.Log.e("leafy", "secret", e);
        }
    }

    private static int wrong;
    private static long wait;

    /** The short PIN after a fingerprint. Five wrong ones and it rests for longer and longer. */
    private synchronized boolean finger(byte[] pin) {
        String[] kept = read(getContext(), "secrets").getOrDefault("secret.finger", "").split(":");
        long now = android.os.SystemClock.elapsedRealtime();
        if (kept.length != 2 || pin == null || now < wait) return false;
        try {
            char[] c = new String(pin, StandardCharsets.UTF_8).toCharArray();
            byte[] hash = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(new PBEKeySpec(c, Base64.getDecoder().decode(kept[0]), 60000, 256)).getEncoded();
            if (java.security.MessageDigest.isEqual(hash, Base64.getDecoder().decode(kept[1]))) {
                wrong = 0;
                return true;
            }
        } catch (java.security.GeneralSecurityException | IllegalArgumentException e) {
            android.util.Log.e("leafy", "finger", e);
        }
        if (++wrong >= 5) wait = now + (60_000L << Math.min(10, wrong - 5));
        return false;
    }

    /** What of the sound belongs to one output: not how Leafy treats all of them. */
    private static final java.util.Set<String> EACH = java.util.Set.of("sound.preset", "sound.bands", "sound.bass", "sound.clear", "sound.phones", "sound.width", "sound.room", "sound.size", "sound.spin",
        "sound.deep", "sound.tube", "sound.words", "sound.gain", "sound.even", "sound.balance", "sound.swap");

    /** Another output plays now: its own effects in place of the last one's.
     *  One heard for the first time begins with those that were on. */
    private synchronized boolean output(String name) {
        try {
            File dir = new File(getContext().getFilesDir(), "outputs"), now = new File(dir, "now");
            dir.mkdirs();
            String is = java.util.HexFormat.of().formatHex(java.security.MessageDigest.getInstance("SHA-256").digest(name.getBytes(StandardCharsets.UTF_8)), 0, 8);
            String was = now.exists() ? Files.readString(now.toPath()).trim() : "";
            if (is.equals(was)) return false;
            Map<String, String> all = read(getContext(), "leafy.conf"), mine = new TreeMap<>();
            all.forEach((k, v) -> { if (EACH.contains(k)) mine.put(k, v); });
            if (was.matches("[0-9a-f]{16}")) write(getContext(), "outputs/" + was, mine);
            Files.writeString(now.toPath(), is);
            if (!new File(dir, is).exists()) return false;
            Map<String, String> theirs = read(getContext(), "outputs/" + is);
            if (theirs.equals(mine)) return false;
            all.keySet().removeAll(EACH);
            all.putAll(theirs);
            write(getContext(), "leafy.conf", all);
            Hands.changed(getContext());
            return true;
        } catch (IOException | java.security.GeneralSecurityException e) {
            android.util.Log.w("leafy", "output", e);
            return false;
        }
    }

    /** 3: keeps contacts or pictures and only has to know whom to tell nothing;
     *  2: a part of the system, 1: a Leafy app or the home screen, 0: anybody else. */
    private int trust() {
        int uid = Binder.getCallingUid();
        if (uid == Process.myUid() || uid % 100000 < Process.FIRST_APPLICATION_UID) return 2;
        Context c = getContext();
        PackageManager pm = c.getPackageManager();
        long id = Binder.clearCallingIdentity();
        try {
            String[] names = pm.getPackagesForUid(uid);
            if (names == null) return 0;
            for (String n : names) if (n.equals("com.android.systemui") && pm.checkSignatures("android", n) == PackageManager.SIGNATURE_MATCH) return 2;
            if (pm.checkSignatures(uid, Process.myUid()) == PackageManager.SIGNATURE_MATCH) return 1;
            for (String n : names) if (n.matches("com\\.android\\.providers\\.contacts|com\\.(google\\.)?android\\.providers\\.media\\.module") && (pm.getApplicationInfo(n, 0).flags & android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0) return 3;
            // The system's windows with questions: they are on glass too.
            for (String n : names) if (n.matches("com\\.android\\.(permissioncontroller|packageinstaller|intentresolver)") && (pm.getApplicationInfo(n, 0).flags & android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0) return 1;
            // The system's home screens, also before the first unlock.
            Intent home = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME);
            int all = PackageManager.MATCH_SYSTEM_ONLY | PackageManager.MATCH_DIRECT_BOOT_AWARE | PackageManager.MATCH_DIRECT_BOOT_UNAWARE;
            for (ResolveInfo i : pm.queryIntentActivities(home, all)) for (String n : names) if (n.equals(i.activityInfo.packageName)) return 1;
        } catch (RuntimeException | PackageManager.NameNotFoundException e) {
            android.util.Log.w("leafy", "trust", e);
        } finally {
            Binder.restoreCallingIdentity(id);
        }
        return 0;
    }

    @Override
    public Bundle call(String method, String arg, Bundle extras) {
        int trust = trust();
        Bundle out = new Bundle();
        if (method.equals("guest")) {
            // An app on glass learns how thick the glass is, nothing else.
            Map<String, String> all = new TreeMap<>(Defaults.ALL);
            all.putAll(read(getContext(), "leafy.conf"));
            String who = getCallingPackage();
            java.util.function.Predicate<String> in = k -> who != null && java.util.Arrays.asList(all.getOrDefault(k, "").split("[ ,]+")).contains(who);
            if (!in.test("apps.glass") && !in.test("apps.font")) return null;
            out.putBoolean("glass", in.test("apps.glass"));
            out.putBoolean("font", in.test("apps.font"));
            out.putString("cover", all.get("glass.window_opacity"));
            out.putString("blur", all.get("glass.blur"));
            out.putBoolean("dark", in.test("apps.dark"));
            return out;
        }
        if (method.equals("all") && trust > 0) {
            Map<String, String> all = new TreeMap<>(Defaults.ALL);
            all.putAll(read(getContext(), "leafy.conf"));
            all.putAll(read(getContext(), "seed"));
            long id = Binder.clearCallingIdentity();
            try {
                out.putString("glass.ground", Ground.stamp(getContext(), all));
                out.putString("glass.ground_lock", Ground.stamp(getContext(), all, Ground.lock(getContext())));
            } catch (RuntimeException e) { android.util.Log.w("leafy", "ground", e); } finally { Binder.restoreCallingIdentity(id); }
            if (trust == 2) try { out.putString("sound.dac_now", Files.readString(new File(getContext().getFilesDir(), "dac").toPath()).trim()); } catch (IOException e) { /* No such DAC was asked for. */ }
            all.forEach((k, v) -> {
                boolean look = false;
                for (String l : LOOKS) look |= k.startsWith(l);
                if (trust == 3 ? k.startsWith("fake.") : look || trust == 2) out.putString(k, v);
            });
            if (trust == 2 && !read(getContext(), "secrets").getOrDefault("secret.finger", "").isEmpty()) out.putString("secret.finger", "set");
        } else if (method.equals("words") && trust > 0 && arg != null && arg.matches(Lists.NAME)) {
            // The keyboard has no network of its own.
            long id = Binder.clearCallingIdentity();
            try { out.putBoolean("here", Lists.want(getContext(), arg)); } finally { Binder.restoreCallingIdentity(id); }
        } else if (method.equals("secrets") && Binder.getCallingUid() == Process.SYSTEM_UID) {
            read(getContext(), "secrets").forEach(out::putString);
        } else if (method.equals("output") && trust == 2 && arg != null) {
            out.putBoolean("other", output(arg));
        } else if (method.equals("finger") && trust == 2 && extras != null) {
            out.putBoolean("right", finger(extras.getByteArray("pin")));
        } else if (method.equals("put") && trust > 0 && arg != null && extras != null) {
            // The home screen's grid is also changed on the home screen.
            String v = extras.getString("value", "");
            boolean grid = (arg.equals("home.cols") || arg.equals("home.rows")) && v.matches("[0-9]{1,2}");
            // An app hidden by holding it in the drawer.
            boolean hides = arg.equals("home.hidden") && "org.leafy.home".equals(getCallingPackage()) && v.matches("[A-Za-z0-9_.,]{0,20000}");
            // A tile of the panel.
            if (!grid && !hides && !(trust == 2 && (arg.equals("net.blocked") && v.matches("[A-Za-z0-9_., ]{0,20000}") || arg.equals("grid.on") && v.matches("true|false") || arg.matches("saver\\.(dark|dim|aod|wall|blur|anim|slow|sleep|place|scan|nr|data|vibration|wake)") && v.matches("true|false") || arg.equals("grid.share") && v.matches("25|50|75")))) return null;
            try {
                set(getContext(), arg, v);
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
            }
        } else if (method.equals("heard") && trust == 2 && arg != null && arg.matches("wifi|buds|nobuds|blink|(glyph|torch) [0-4]")) {
            // For leafyd's automations.
            File f = new File(getContext().getFilesDir(), "heard"), part = new File(getContext().getFilesDir(), "heard.new");
            try {
                Files.writeString(part.toPath(), arg);
                part.renameTo(f);
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
            }
        } else if (method.equals("module") && "org.leafy.store".equals(getCallingPackage()) && trust == 1 && extras != null) {
            // The user agreed to it on the store's own page.
            File dir = getContext().getFilesDir(), part = new File(dir, "module.new"), word = new File(dir, "do.new");
            var fd = extras.getParcelable("file", android.os.ParcelFileDescriptor.class);
            if (fd == null) return null;
            try (var in = new android.os.ParcelFileDescriptor.AutoCloseInputStream(fd); var to = new java.io.FileOutputStream(part)) {
                in.transferTo(to);
                new File(dir, "module.log").delete();
                part.renameTo(new File(dir, "module.zip"));
                Files.writeString(word.toPath(), "do.module_install");
                word.renameTo(new File(dir, "do"));
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
                return null;
            }
        } else if (method.equals("module_log") && "org.leafy.store".equals(getCallingPackage()) && trust == 1) {
            try { out.putString("log", Files.readString(new File(getContext().getFilesDir(), "module.log").toPath())); } catch (IOException e) { /* Not done yet. */ }
        } else if (method.equals("where") && trust == 2 && arg != null && arg.matches("[0-9 -]{10,120}")) {
            try {
                Files.writeString(new File(getContext().getFilesDir(), "where").toPath(), arg);
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
            }
        } else if (method.equals("seed") && trust == 2 && arg != null && arg.matches("#[0-9a-f]{6}")) {
            // The wallpaper's colour, as the system found it.
            try {
                write(getContext(), "seed", new TreeMap<>(Map.of("color.seed", arg)));
                Hands.changed(getContext());
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
            }
        } else if (method.equals("boot") && trust == 2) {
            long id = Binder.clearCallingIdentity();
            try {
                Boot.leafy(getContext());
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("leafy", "boot animation", e);
            } finally {
                Binder.restoreCallingIdentity(id);
            }
        } else if (method.equals("lamps") && trust == 2) {
            out.putAll(lamps(getContext()));
            // Its tile in Android's Settings, only where there is a Glyph.
            int now = "1".equals(out.getString("glyph")) ? android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED : android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT;
            var tile = new android.content.ComponentName(getContext(), "org.leafy.settings.Glyph");
            long id = Binder.clearCallingIdentity();
            try {
                if (getContext().getPackageManager().getComponentEnabledSetting(tile) != now) getContext().getPackageManager().setComponentEnabledSetting(tile, now, android.content.pm.PackageManager.DONT_KILL_APP);
            } finally { Binder.restoreCallingIdentity(id); }
        } else if (method.equals("battery") && trust == 2) {
            out.putString("health", told(getContext()));
        } else if (method.equals("changed") && trust == 2) {
            // The file was written by somebody else than the app (a script, leafyd).
            Hands.changed(getContext());
        } else {
            return null;
        }
        return out;
    }

    private static String told(Context c) {
        try {
            return Files.readString(new File(c.getFilesDir(), "battery").toPath()).trim();
        } catch (IOException e) {
            // This phone does not say.
            return "";
        }
    }

    /** What leafyd found at the back of the phone. */
    private static Bundle lamps(Context c) {
        Bundle b = new Bundle();
        read(c, "lamps").forEach(b::putString);
        return b;
    }

    @Override public boolean onCreate() { return true; }
    @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return null; }
    @Override public String getType(Uri u) { return null; }
    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
