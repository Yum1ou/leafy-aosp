package org.leafy.app;

import android.content.Context;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.res.XmlResourceParser;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Looks at how an app is built for what thieves of money and codes have in
 * common. No list of known viruses and nothing leaves the phone, so it can
 * neither promise that an app is good nor prove that one is bad.
 */
public final class Virus {
    private static final String A = "http://schemas.android.com/apk/res/android";
    /** Names often borrowed, and how the real ones' ids begin. */
    private static final String[][] KNOWN = {
        {"whatsapp", "com.whatsapp"}, {"messenger", "com.facebook."}, {"facebook", "com.facebook."}, {"instagram", "com.instagram."}, {"telegram", "org.telegram.", "org.thunderdog."},
        {"signal", "org.thoughtcrime.", "org.signal."}, {"tiktok", "com.zhiliaoapp.", "com.ss.android."}, {"netflix", "com.netflix."}, {"paypal", "com.paypal."}, {"revolut", "com.revolut."},
        {"google play", "com.android.vending", "com.google."}, {"google play store", "com.android.vending", "com.google."}, {"play store", "com.android.vending", "com.google."}, {"google play services", "com.google.", "app.revanced.", "app.morphe."},
        {"chrome", "com.android.chrome", "com.chrome."}, {"google chrome", "com.android.chrome", "com.chrome."}, {"google authenticator", "com.google."},
        {"blik", "-"}, {"iko", "pl.pkobp."}, {"mbank pl", "pl.mbank"}, {"mbank", "pl.mbank", "cz.mbank", "eu.mbank"}, {"inpost mobile", "pl.inpost."}, {"allegro", "pl.allegro"}, {"mobywatel", "pl.nask."},
        {"flash player", "-"}, {"adobe flash player", "-"}, {"system update", "-"}, {"android update", "-"}, {"security update", "-"}, {"chrome update", "-"},
    };

    private Virus() {}

    /** "points sign sign…"; four points and more look like a virus. */
    public static String look(Context c, PackageInfo p, File apk, String called) {
        Set<String> asks = new HashSet<>(p.requestedPermissions == null ? List.of() : List.of(p.requestedPermissions));
        List<String> signs = new ArrayList<>();
        int n = 0;
        boolean eyes = false, admin = false, icon = false, reads = false, sms = asks.contains("android.permission.RECEIVE_SMS") || asks.contains("android.permission.READ_SMS"), texts = false;
        String start = "", own = p.applicationInfo.className;
        try (XmlResourceParser x = c.getPackageManager().getResourcesForApplication(p.applicationInfo).getAssets().openXmlResourceParser("AndroidManifest.xml")) {
            String at = "";
            for (int e; (e = x.next()) != XmlResourceParser.END_DOCUMENT; ) {
                if (e != XmlResourceParser.START_TAG) continue;
                String name = x.getAttributeValue(A, "name");
                switch (x.getName()) {
                    case "activity" -> at = name;
                    case "activity-alias" -> at = x.getAttributeValue(A, "targetActivity");
                    case "service", "receiver" -> {
                        String may = x.getAttributeValue(A, "permission");
                        eyes |= "android.permission.BIND_ACCESSIBILITY_SERVICE".equals(may);
                        admin |= "android.permission.BIND_DEVICE_ADMIN".equals(may);
                        texts |= "android.permission.BROADCAST_SMS".equals(may);
                    }
                    case "category" -> {
                        if ("android.intent.category.LAUNCHER".equals(name) || "android.intent.category.LEANBACK_LAUNCHER".equals(name)) { icon = true; if (at != null) start = at; }
                    }
                    default -> { }
                }
            }
            reads = true;
        } catch (IOException | org.xmlpull.v1.XmlPullParserException | PackageManager.NameNotFoundException | RuntimeException e) {
            android.util.Log.w("leafy", "manifest", e);
        }
        if (eyes && sms) { n += 4; signs.add("eyes_sms"); }
        else if (eyes && asks.contains("android.permission.REQUEST_INSTALL_PACKAGES")) { n += 2; signs.add("eyes_install"); }
        else if (sms && !texts && asks.contains("android.permission.INTERNET")) { n += 1; signs.add("sms_net"); }
        if (eyes && admin) { n += 2; signs.add("eyes_admin"); }
        if (reads && !icon && asks.contains("android.permission.INTERNET")) { n += 1; signs.add("no_icon"); }
        if (p.applicationInfo.targetSdkVersion < 23 && (sms || asks.contains("android.permission.READ_CONTACTS") || asks.contains("android.permission.RECORD_AUDIO"))) { n += 2; signs.add("old_way"); }
        if (called != null && called.toLowerCase(Locale.ROOT).matches(".*\\.(pdf|jpe?g|png|docx?|xlsx?|txt|mp[34]|html?|zip)\\.apk")) { n += 4; signs.add("two_ends"); }
        String label = String.valueOf(p.applicationInfo.loadLabel(c.getPackageManager())).replaceAll("[\\p{Cf}\\p{Z}\\s]+", " ").trim().toLowerCase(Locale.ROOT);
        for (String[] k : KNOWN) if (label.equals(k[0])) {
            boolean real = (p.applicationInfo.flags & android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0;
            for (int i = 1; i < k.length; i++) real |= p.packageName.startsWith(k[i]);
            if (!real) { n += 4; signs.add("pretends"); }
            break;
        }
        try (ZipFile z = new ZipFile(apk)) {
            // What Android has to start must be in the code; when it is not, the code is hidden.
            Set<String> miss = new HashSet<>();
            if (own != null) miss.add(inner(p.packageName, own));
            if (!start.isEmpty()) miss.add(inner(p.packageName, start));
            boolean code = false, carries = false;
            for (Enumeration<? extends ZipEntry> e = z.entries(); e.hasMoreElements(); ) {
                ZipEntry f = e.nextElement();
                String name = f.getName();
                if (name.matches("classes\\d*\\.dex")) {
                    code = true;
                    if (!miss.isEmpty()) try (InputStream in = z.getInputStream(f)) { find(in, miss); }
                } else if (!carries && (name.startsWith("assets/") || name.startsWith("res/raw") || name.startsWith("lib/")) && !f.isDirectory()) carries = app(z, f);
            }
            if (code && !miss.isEmpty()) { n += 2; signs.add("packed"); }
            if (carries) { n += 2; signs.add("carries"); }
        } catch (IOException | RuntimeException e) {
            // Android reads it and others cannot: built so on purpose.
            n += 3;
            signs.add("broken");
        }
        return n + (signs.isEmpty() ? "" : " " + String.join(" ", signs));
    }

    private static String inner(String app, String name) {
        if (name.startsWith(".")) name = app + name;
        else if (name.indexOf('.') < 0) name = app + "." + name;
        return "L" + name.replace('.', '/') + ";";
    }

    /** An app or code by its first bytes, whatever it is called. */
    private static boolean app(ZipFile z, ZipEntry f) throws IOException {
        byte[] b = new byte[64];
        try (InputStream in = z.getInputStream(f)) {
            int k = in.readNBytes(b, 0, b.length);
            if (k >= 4 && b[0] == 'd' && b[1] == 'e' && b[2] == 'x' && b[3] == '\n') return true;
            if (k < 4 || b[0] != 'P' || b[1] != 'K' || b[2] != 3 || b[3] != 4) return false;
        }
        try (var in = new java.util.zip.ZipInputStream(z.getInputStream(f))) {
            int i = 0;
            for (ZipEntry e; i++ < 4000 && (e = in.getNextEntry()) != null; ) if (e.getName().equals("AndroidManifest.xml") || e.getName().equals("classes.dex")) return true;
        }
        return false;
    }

    /** Takes out of miss what is met in the stream. */
    private static void find(InputStream in, Set<String> miss) throws IOException {
        int longest = 0;
        for (String s : miss) longest = Math.max(longest, s.length() * 3);
        byte[] b = new byte[(1 << 18) + longest];
        for (int kept = 0, k; !miss.isEmpty() && (k = in.readNBytes(b, kept, b.length - kept)) > 0; ) {
            int all = kept + k;
            String t = new String(b, 0, all, StandardCharsets.ISO_8859_1);
            miss.removeIf(s -> t.contains(new String(s.getBytes(StandardCharsets.UTF_8), StandardCharsets.ISO_8859_1)));
            kept = Math.min(longest, all);
            System.arraycopy(b, all - kept, b, 0, kept);
        }
    }
}
