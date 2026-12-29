package org.leafy.app;

import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.system.Os;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/** The installer: APatch's engine puts root into a boot image, and after the
 *  first start with it the rest of APatch and LeafyAOSP go in by themselves.
 *  The kernel part is APatch's own, built to know this app by its signature. */
final class Setup extends Part {
    private static final String AP = "/data/adb/ap/";
    private volatile Uri given;
    private volatile Process works;
    private volatile boolean stopped;

    // ---- Root ----

    /** A command as root, through the kernel that knows us; `other`: through someone else's su. */
    private static ProcessBuilder root(boolean other, String... command) {
        List<String> c = new ArrayList<>(other ? List.of("su", "-c") : List.of("/system/bin/truncate", "su", "-Z", "u:r:magisk:s0", "-c"));
        c.addAll(List.of(command));
        return new ProcessBuilder(c).redirectErrorStream(true);
    }

    private static String out(ProcessBuilder b) {
        try {
            Process p = b.redirectErrorStream(true).start();
            p.getOutputStream().close();
            String s = new String(p.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
            p.waitFor();
            return s.trim();
        } catch (IOException | InterruptedException e) { return ""; }
    }

    /** The version of the kernel part when it is there and trusts this app, or "". */
    private static String kernel() {
        Matcher m = Pattern.compile("^([0-9a-f]+),([0-9a-f]+)$", Pattern.MULTILINE).matcher(out(new ProcessBuilder("/system/bin/truncate", "su", "version")));
        if (!m.find()) return "";
        int v = Integer.parseUnsignedInt(m.group(2), 16);
        return (v >> 16 & 255) + "." + (v >> 8 & 255) + "." + (v & 255);
    }

    /** What became of the module: none, wait (for a restart), off, on. */
    private static final String LOOK = "m=/data/adb/modules; if [ -d $m/../modules_update/leafyaosp ] || [ -e $m/leafyaosp/update ]; then echo wait; "
            + "elif [ -e $m/leafyaosp/disable ]; then echo off; elif [ -d $m/leafyaosp ]; then echo on; else echo none; fi; cat " + AP + "version 2>/dev/null";

    private android.content.SharedPreferences kept() { return a.getSharedPreferences("setup", 0); }

    private String state() {
        String k = kernel();
        String[] look = (k.isEmpty() ? "" : out(root(false, LOOK))).split("\n");
        String leafy = look[0];
        if (leafy.equals("on")) door(a, false);
        return row(k, leafy, look.length > 1 ? look[1] : "", System.getProperty("os.version"), out(new ProcessBuilder("getprop", "ro.boot.slot_suffix")),
                kept().getString("image", ""), kept().getString("other", ""), Build.SUPPORTED_ABIS[0], has("leafy.zip") ? 1 : 0, tool("kptools").exists() ? 1 : 0, official() == null ? "" : official()[1]);
    }

    /** Day and device of an official LineageOS, or null. */
    private static String[] official() {
        String[] v = out(new ProcessBuilder("getprop", "ro.lineage.version")).split("-");
        return v.length == 4 && v[1].matches("\\d{8}") && v[2].equalsIgnoreCase("nightly") && v[3].matches("\\w+") ? new String[] {v[1], v[3]} : null;
    }

    private static java.io.InputStream net(String url) throws IOException {
        var c = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        if (c.getResponseCode() != 200) throw new IOException(url + ": " + c.getResponseCode());
        return c.getInputStream();
    }

    /** The boot image of exactly the LineageOS that runs here, from its own site. */
    private void lineage() throws Exception {
        String[] me = official();
        say(say("Asking download.lineageos.org", "Pytam download.lineageos.org"));
        org.json.JSONArray builds;
        try (InputStream i = net("https://download.lineageos.org/api/v2/devices/" + me[1] + "/builds")) { builds = new org.json.JSONArray(new String(i.readAllBytes(), StandardCharsets.UTF_8)); }
        for (int b = 0; b < builds.length(); b++) {
            if (!builds.getJSONObject(b).getString("date").replace("-", "").equals(me[0])) continue;
            var files = builds.getJSONObject(b).getJSONArray("files");
            for (int f = 0; f < files.length(); f++) {
                var one = files.getJSONObject(f);
                if (!one.getString("filename").equals("boot.img")) continue;
                say("boot.img, " + one.getLong("size") / 1000000 + " MB");
                var sum = java.security.MessageDigest.getInstance("SHA-256");
                try (InputStream i = new java.security.DigestInputStream(net(one.getString("url")), sum)) { Files.copy(i, new File(desk(), "boot.img").toPath()); }
                if (!java.util.HexFormat.of().formatHex(sum.digest()).equals(one.getString("sha256"))) throw new Stop(say("The file came damaged", "Plik dotarł uszkodzony"));
                return;
            }
        }
        throw new Stop(say("LineageOS keeps only its newest builds and yours is gone. Update the system, or give the zip you installed.",
                "LineageOS trzyma tylko najnowsze wydania, a twojego już nie ma. Zaktualizuj system albo wskaż zip, który był instalowany."));
    }

    private boolean has(String asset) {
        try (InputStream i = a.getAssets().open(asset)) { return true; } catch (IOException e) { return false; }
    }

    /** The sign on the home screen; Settings open the app without it. */
    static void door(Context c, boolean on) {
        c.getPackageManager().setComponentEnabledSetting(new ComponentName(c, "org.leafy.app.Door"),
                on ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED : PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP);
    }

    // ---- The boot image ----

    private File desk() { return new File(a.getFilesDir(), "patch"); }
    private File tool(String name) { return new File(a.getApplicationInfo().nativeLibraryDir, "lib" + name + ".so"); }
    private void say(String line) { a.tell("log\n" + line); }

    private void clear() {
        File[] all = desk().listFiles();
        if (all != null) for (File f : all) f.delete();
        desk().delete();
    }

    /** A clean folder with APatch's tools and scripts. */
    private void lay() throws Exception {
        clear();
        desk().mkdirs();
        // A program runs only from where Android unpacked it.
        for (String n : new String[] {"kptools", "busybox"}) Os.symlink(tool(n).getPath(), new File(desk(), n).getPath());
        for (String n : new String[] {"boot_patch.sh", "boot_extract.sh", "boot_unpatch.sh", "util_functions.sh", "kpimg"})
            try (InputStream i = a.getAssets().open(n)) { Files.copy(i, new File(desk(), n).toPath()); }
    }

    /** Runs in that folder, line by line into the log; true when it went well. */
    private boolean run(ProcessBuilder b) throws Exception {
        b.directory(desk()).redirectErrorStream(true).environment().put("ASH_STANDALONE", "1");
        Process p = works = b.start();
        p.getOutputStream().close();
        try (java.io.BufferedReader r = new java.io.BufferedReader(new java.io.InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
            for (String l; (l = r.readLine()) != null; ) for (String part : l.split("\r")) if (!part.isBlank() && !part.startsWith("+ ")) say(part.strip());
        }
        works = null;
        if (stopped) throw new Stop("");
        return p.waitFor() == 0;
    }

    private static final class Stop extends Exception { Stop(String why) { super(why); } }

    private String name(Uri u) {
        try (var c = a.getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            return c != null && c.moveToFirst() ? c.getString(0) : "boot.img";
        }
    }

    private static boolean starts(File f, String with) throws IOException {
        byte[] b = new byte[with.length()];
        try (RandomAccessFile r = new RandomAccessFile(f, "r")) { return r.read(b) == b.length && new String(b, StandardCharsets.ISO_8859_1).equals(with); }
    }

    /** boot.img out of what was given: itself, a ROM's zip, or a ROM's address. */
    private void bring(String url) throws Exception {
        File boot = new File(desk(), "boot.img"), all = new File(desk(), "given");
        String from = url;
        if (url.isEmpty()) {
            say(say("Reading the file", "Czytam plik"));
            try (InputStream i = a.getContentResolver().openInputStream(given)) { Files.copy(i, all.toPath(), StandardCopyOption.REPLACE_EXISTING); }
            if (starts(all, "ANDROID!")) { all.renameTo(boot); return; }
            if (!starts(all, "PK\3\4")) throw new Stop(say("This is neither a boot image nor a ROM's zip", "To nie jest obraz boot ani zip z ROM-em"));
            try (ZipInputStream z = new ZipInputStream(new java.io.BufferedInputStream(Files.newInputStream(all.toPath())))) {
                for (ZipEntry e; (e = z.getNextEntry()) != null; ) if (e.getName().equals("boot.img")) { Files.copy(z, boot.toPath()); all.delete(); return; }
            } catch (java.util.zip.ZipException e) { say(String.valueOf(e.getMessage())); }
            from = all.getPath();
        }
        say(say("Taking boot out of the ROM", "Wyjmuję boot z ROM-u"));
        if (!run(new ProcessBuilder("./kptools", "dump-ota", "-p", "boot", "-o", "boot.img", "-t", "15", "--", from)) || boot.length() == 0)
            throw new Stop(say("There is no boot image in it that could be read", "Nie ma w nim obrazu boot, który da się odczytać"));
        all.delete();
    }

    /** The kernel's own version, as the image carries it. */
    private String inside() {
        ProcessBuilder b = new ProcessBuilder("sh", "-c", "./kptools unpacknolog boot.img && ./kptools -l -i kernel");
        b.directory(desk());
        Matcher m = Pattern.compile("Linux version (\\S+)").matcher(out(b));
        return m.find() ? m.group(1) : "";
    }

    private void patch(String url, boolean sure) throws Exception {
        if (!sure) {
            lay();
            if (url.equals("lineage")) lineage(); else bring(url);
            String in = inside(), here = System.getProperty("os.version");
            if (in.isEmpty()) throw new Stop(say("There is no kernel in this image", "W tym obrazie nie ma jądra"));
            say("Linux " + in);
            // Android names a kernel anew with every build, so a hint and no more.
            if (!in.equals(here)) { a.tell("differs\n" + row(in, here).trim()); return; }
        }
        for (String n : new String[] {"kernel", "new-boot.img"}) new File(desk(), n).delete();
        boolean ok = run(new ProcessBuilder("./busybox", "sh", "boot_patch.sh", "su", "boot.img"));
        File done = new File(desk(), "new-boot.img");
        if (!ok || done.length() == 0) throw new Stop(say("APatch could not change this kernel", "APatch nie umie zmienić tego jądra"));
        String day = new java.text.SimpleDateFormat("MMdd-HHmm", java.util.Locale.ROOT).format(new java.util.Date());
        File first = new File(desk(), "ori.img");
        if (first.exists()) {
            put(first, "boot-original-" + day + ".img");
            Files.move(first.toPath(), new File(a.getFilesDir(), "ori.img").toPath(), StandardCopyOption.REPLACE_EXISTING);
        }
        String name = "boot-leafy-" + day + ".img";
        put(done, name);
        kept().edit().putString("image", name).putString("other", first.exists() || new File(a.getFilesDir(), "ori.img").exists() ? "boot-original-" + day + ".img" : "").apply();
        clear();
        a.tell("patched\n" + name);
    }

    private void put(File f, String name) throws Exception {
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        v.put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream");
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, "Download/LeafyAOSP");
        Uri u = a.getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
        try (OutputStream o = a.getContentResolver().openOutputStream(u)) { Files.copy(f.toPath(), o); }
    }

    /** With root already: straight to the partition; `next`: the one a system update has just filled. */
    private void flash(boolean next) throws Exception {
        lay();
        String here = "cd " + desk().getPath() + " && export ASH_STANDALONE=1 && ";
        String found = out(root(false, here + "./busybox sh boot_extract.sh " + next));
        Matcher m = Pattern.compile("^BOOTIMAGE=(/dev/\\S+)$", Pattern.MULTILINE).matcher(found);
        if (!m.find()) throw new Stop(say("The boot partition was not found", "Nie znaleziono partycji boot"));
        String part = m.group(1);
        say(part);
        if (!run(root(false, here + "./busybox sh boot_patch.sh su " + part + " true && ls new-boot.img && { [ ! -f ori.img ] || cp ori.img " + AP + "ori.img; }")))
            throw new Stop(say("Nothing was changed: it could not be done", "Nie udało się; nic nie zostało zmienione"));
        a.tell("flashed\n");
    }

    /** The image as it was before; root and the module go away. */
    private void undo() throws Exception {
        lay();
        String here = "cd " + desk().getPath() + " && export ASH_STANDALONE=1 && ";
        Matcher m = Pattern.compile("^BOOTIMAGE=(/dev/\\S+)$", Pattern.MULTILINE).matcher(out(root(false, here + "./busybox sh boot_extract.sh false")));
        if (!m.find()) throw new Stop(say("The boot partition was not found", "Nie znaleziono partycji boot"));
        // Its own way back runs before the tool that would run it is gone.
        String gone = "sh /data/adb/modules/leafyaosp/uninstall.sh >/dev/null 2>&1; rm -f /data/adb/apd; rm -rf " + AP + " /data/adb/modules /data/adb/modules_update";
        if (!run(root(false, here + "./kptools unpacknolog " + m.group(1) + " && ./kptools -u -i kernel -o kernel.new && mv kernel.new kernel && ./kptools repack " + m.group(1)
                + " && . ./util_functions.sh && flash_image new-boot.img " + m.group(1) + " && { " + gone + "; true; }")))
            throw new Stop(say("It could not be undone", "Nie udało się cofnąć"));
        door(a, true);
        kept().edit().clear().apply();
        a.tell("undone\n");
    }

    // ---- The rest of APatch, and Leafy ----

    /** Written as a script: it goes on when Android puts the app away. */
    private static void install(Context c, boolean other) throws Exception {
        File log = new File(c.getFilesDir(), "log"), zip = new File(c.getFilesDir(), "leafy.zip"), script = new File(c.getFilesDir(), "install.sh"), first = new File(c.getFilesDir(), "ori.img");
        try (InputStream i = c.getAssets().open("leafy.zip")) { Files.copy(i, zip.toPath(), StandardCopyOption.REPLACE_EXISTING); }
        String libs = c.getApplicationInfo().nativeLibraryDir;
        String apatch = String.join("\n",
                "mkdir -p " + AP + "bin " + AP + "log",
                "cp -f " + libs + "/libapd.so /data/adb/apd && chmod 755 /data/adb/apd || exit 1",
                "ln -sf /data/adb/apd " + AP + "bin/apd",
                "ln -sf /data/adb/apd " + AP + "bin/magiskpolicy",
                "ln -sf /data/adb/apd " + AP + "bin/resetprop",
                "cp -f " + libs + "/libbusybox.so " + AP + "bin/busybox; cp -f " + libs + "/libkptools.so " + AP + "bin/kptools",
                "chmod 755 " + AP + "bin/busybox " + AP + "bin/kptools",
                "touch " + AP + "package_config " + AP + "su_path",
                "[ -s " + AP + "su_path ] || echo /system/bin/su >" + AP + "su_path",
                "echo " + APATCH + " >" + AP + "version",
                "[ ! -f " + first + " ] || mv -f " + first + " " + AP + "ori.img",
                "restorecon -R " + AP + " /data/adb/apd",
                AP + "bin/magiskpolicy --magisk --live",
                "echo 'APatch " + APATCH + "'");
        Files.writeString(script.toPath(), String.join("\n",
                "exec >>" + log + " 2>&1",
                other ? "" : apatch,
                "for t in /data/adb/apd /data/adb/ksud; do [ -x $t ] && T=\"$t module install\" && break; done",
                "[ \"$T\" ] || T='magisk --install-module'",
                "$T " + zip + " && echo @done || echo @failed",
                "rm -f " + zip, ""));
        Files.writeString(log.toPath(), "");
        root(other, "setsid sh " + script + " </dev/null >/dev/null 2>&1 &").start();
    }

    /** APatch's version the parts come from; build.py keeps both together. */
    static final String APATCH = "11307";

    private void follow() throws Exception {
        File log = new File(a.getFilesDir(), "log");
        long at = 0, quiet = System.currentTimeMillis();
        while (!stopped) {
            try (RandomAccessFile r = new RandomAccessFile(log, "r")) {
                r.seek(at);
                for (String l; (l = r.readLine()) != null; quiet = System.currentTimeMillis()) {
                    l = new String(l.getBytes(StandardCharsets.ISO_8859_1), StandardCharsets.UTF_8).strip();
                    if (l.equals("@done")) { a.tell("installed\n"); return; }
                    if (l.equals("@failed")) throw new Stop(say("The module did not install", "Moduł się nie zainstalował"));
                    if (!l.isEmpty()) say(l);
                }
                at = r.getFilePointer();
            }
            if (System.currentTimeMillis() - quiet > 180_000) throw new Stop(say("Nothing happens for three minutes", "Od trzech minut nic się nie dzieje"));
            Thread.sleep(200);
        }
    }

    private interface Work { void run() throws Exception; }

    private void go(Work w) {
        stopped = false;
        new Thread(() -> {
            try { w.run(); }
            catch (Stop e) { if (!stopped) a.tell("trouble\n" + e.getMessage()); }
            catch (SecurityException e) { a.tell("trouble\n" + say("Android did not let the file be read; choose it again", "Android nie pozwolił odczytać pliku, wybierz go ponownie")); }
            catch (Throwable e) { if (!stopped) a.tell("trouble\n" + (e.getMessage() == null ? e.toString() : e.getMessage())); }
        }).start();
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "state": return state();
            case "pick": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), 5)); return "";
            case "patch": go(() -> patch(arg, false)); return "";
            case "sure": go(() -> patch("", true)); return "";
            case "flash": go(() -> flash(arg.equals("next"))); return "";
            case "undo": go(this::undo); return "";
            case "install": go(() -> {
                if (arg.equals("su") && !out(root(true, "id")).contains("uid=0")) throw new Stop(say("There is no root here, or it was refused", "Nie ma tu roota albo odmówiono dostępu"));
                install(a, arg.equals("su"));
                follow();
            }); return "";
            case "restart": out(root(arg.equals("su"), "svc power reboot || reboot")); return "";
            case "forget": kept().edit().clear().apply(); return "";
            case "stop": stopped = true; if (works != null) works.destroy(); return "";
            default: return "";
        }
    }

    @Override void result(int code, Intent data) {
        if (code != 5 || data == null || data.getData() == null) return;
        given = data.getData();
        a.tell("given\n" + name(given));
    }

    /** The first start with root: the rest goes in without being asked. */
    public static final class Rise extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            if (!Intent.ACTION_BOOT_COMPLETED.equals(i.getAction())) return;
            PendingResult r = goAsync();
            new Thread(() -> {
                try {
                    if (kernel().isEmpty()) return;
                    String leafy = out(root(false, LOOK)).split("\n")[0];
                    if (leafy.equals("on")) door(c, false);
                    // Only the first time: later it is the user's choice.
                    var kept = c.getSharedPreferences("setup", 0);
                    if (!leafy.equals("none") || kept.getBoolean("tried", false)) return;
                    kept.edit().putBoolean("tried", true).apply();
                    out(root(false, "am start -n " + c.getPackageName() + "/org.leafy.app.MainActivity --ez rise true"));
                } finally { r.finish(); }
            }).start();
        }
    }

    @Override String start(Intent i) {
        if (i.getBooleanExtra("rise", false)) return "rise";
        given = i.getData();
        return given == null ? null : "given\n" + name(given);
    }
}
