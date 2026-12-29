package org.leafy.app;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.net.Uri;
import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** What an app needs of Android: its half in Java. The Rust half asks with a
 *  verb and gets text back, one record a line, its fields apart by tabs. */
abstract class Part {
    MainActivity a;
    /** Where a view of Android's stands behind the app's surface and takes fingers. */
    volatile Rect hole;

    static Part of(String app, MainActivity a) {
        Part p = switch (app) {
            case "phone" -> new Phone();
            case "messages" -> new Texts();
            case "calendar" -> new Dates();
            case "weather" -> new Sky();
            case "recorder" -> new Voice();
            case "music" -> new Music();
            case "camera" -> new Lens();
            case "browser" -> new Web();
            case "store" -> new Shop();
            case "streams" -> new Streams();
            case "mail" -> new Letters();
            case "maps" -> new Paths();
            case "auth" -> new Codes();
            case "root" -> new Setup();
            case "studio" -> new Beat();
            case "shrink" -> new Squeeze();
            case "translate" -> new Tongues();
            case "settings" -> new Info();
            default -> null;
        };
        if (p != null) p.a = a;
        return p;
    }

    /** What the intent asks for, in the Rust half's words; null: nothing. */
    String start(Intent i) { return null; }
    void stop() {}
    /** Views of Android's go under the app's own surface. */
    void under(android.widget.FrameLayout root) {}
    void shown(boolean on) {}

    /** Android asks for memory back. */
    void trim(int level) {}
    /** Nothing of the wallpaper shows: the window keeps its own ground. */
    boolean solid() { return false; }
    /** What we draw has a hole with a view of Android's: the glass is the window's own. */
    boolean over() { return false; }
    /** A finger, before the Rust half gets it; true: it was not for it. */
    boolean touch(android.view.MotionEvent e) { return false; }
    boolean key(int code) { return false; }
    void result(int code, Intent data) {}
    String ask(String verb, String arg) throws Exception { return ""; }
    byte[] bytes(String verb, String arg) throws Exception { return null; }

    static boolean polish() { return Locale.getDefault().getLanguage().equals("pl"); }
    static String say(String en, String pl) { return polish() ? pl : en; }

    /** One field of a record. */
    static String f(String s) { return s == null ? "" : s.replace('\t', ' ').replace("\n", "\u2028").replace("\r", ""); }

    static String row(Object... fields) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < fields.length; i++) b.append(i > 0 ? "\t" : "").append(f(fields[i] == null ? "" : String.valueOf(fields[i])));
        return b.append('\n').toString();
    }

    static boolean may(Context c, String permission) { return c.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED; }

    /** Only for comfort: an app works without them too. */
    private static final java.util.Set<String> EXTRA = java.util.Set.of(android.Manifest.permission.POST_NOTIFICATIONS, android.Manifest.permission.ACCESS_FINE_LOCATION);

    /** "1" when all that matter are given; otherwise the person is asked and "allowed" follows. */
    String need(boolean ask, String... permissions) {
        List<String> missing = new ArrayList<>();
        for (String p : permissions) if (!may(a, p)) missing.add(p);
        if (missing.stream().allMatch(p -> EXTRA.contains(p) && permissions.length > 1)) return "1";
        if (ask) a.runOnUiThread(() -> a.requestPermissions(missing.toArray(new String[0]), 7));
        return "";
    }

    /** Whether the app has a role; asked for when `ask`. */
    String role(boolean ask, String name) {
        android.app.role.RoleManager m = a.getSystemService(android.app.role.RoleManager.class);
        if (!m.isRoleAvailable(name) || m.isRoleHeld(name)) return "1";
        if (ask) a.runOnUiThread(() -> a.startActivityForResult(m.createRequestRoleIntent(name), 8));
        return "";
    }

    interface Each { void row(Cursor c) throws Exception; }

    static void each(Context c, Uri uri, String[] columns, String where, String[] args, String order, Each each) {
        try (Cursor q = c.getContentResolver().query(uri, columns, where, args, order)) {
            while (q != null && q.moveToNext()) each.row(q);
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
        }
    }

    /** A page off the network as text; the first line is its status. */
    static String get(String url) throws Exception {
        java.net.HttpURLConnection c = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
        c.setConnectTimeout(12_000);
        c.setReadTimeout(25_000);
        c.setRequestProperty("User-Agent", "Mozilla/5.0 (Android) LeafyAOSP/0.1");
        try (java.io.InputStream in = c.getResponseCode() < 400 ? c.getInputStream() : c.getErrorStream()) {
            return c.getResponseCode() + "\n" + (in == null ? "" : new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8));
        } finally {
            c.disconnect();
        }
    }

    /** An encrypted line to a server that is who it says (sockets alone don't ask). */
    static javax.net.ssl.SSLSocket tls(java.net.Socket over, String host, int port) throws java.io.IOException {
        javax.net.ssl.SSLSocketFactory f = (javax.net.ssl.SSLSocketFactory) javax.net.ssl.SSLSocketFactory.getDefault();
        if (over == null) {
            over = new java.net.Socket();
            over.connect(new java.net.InetSocketAddress(host, port), 15_000);
        }
        javax.net.ssl.SSLSocket s = (javax.net.ssl.SSLSocket) f.createSocket(over, host, port, true);
        javax.net.ssl.SSLParameters p = s.getSSLParameters();
        p.setEndpointIdentificationAlgorithm("HTTPS");
        s.setSSLParameters(p);
        s.startHandshake();
        return s;
    }

    static byte[] png(Bitmap b) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        b.compress(Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    /** A picture at `uri`, at most about `side` wide. */
    static byte[] picture(Context c, Uri uri, int side) throws Exception {
        Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(c.getContentResolver(), uri), (d, info, s) -> {
            int big = Math.max(info.getSize().getWidth(), info.getSize().getHeight());
            if (big > side) d.setTargetSize(Math.max(1, info.getSize().getWidth() * side / big), Math.max(1, info.getSize().getHeight() * side / big));
            d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
        });
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        b.compress(b.hasAlpha() ? Bitmap.CompressFormat.PNG : Bitmap.CompressFormat.JPEG, 90, out);
        return out.toByteArray();
    }

    void open(Intent i) {
        a.runOnUiThread(() -> {
            try {
                a.startActivity(i);
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", String.valueOf(e));
            }
        });
    }

    static int icon(Context c) { return c.getResources().getIdentifier("ic_front", "drawable", c.getPackageName()); }
}
