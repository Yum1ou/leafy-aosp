package org.leafy.app;

import android.content.Context;
import android.content.pm.FeatureInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.os.Build;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import java.util.zip.GZIPOutputStream;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Google Play without an account: the phone checks in as itself, gets a number
 * of its own and with that asks for apps and their files. Search goes through
 * the shop's web page. How it is spoken was worked out by Aurora OSS; this is
 * after their gplayapi (GPL-3.0-or-later, https://gitlab.com/AuroraOSS/gplayapi).
 */
final class Play {
    private static final String HOST = "https://play.googleapis.com", FINSKY = "45.8.21-31 [0] [PR] 747433787";
    private static final int VENDING = 84582130, GMS = 251333035;
    /** What the web page asks for with every search. */
    private static final String TREE = "[[10,[10,50]],true,null,[96,27,4,8,57,30,110,11,16,49,1,9,12,104,55,56,51,10,34,31,145],[null,null,[[null,null,[[[]]]],[null,[[[]]]],[null,[[[]]]],[null,[[[]]]],null,null,null,null,[[[[]]]],[[[[]]]]],[[[[7,1],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,31],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,104],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,9],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,8],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,27],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,49],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,12],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,65],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,110],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,88],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,11],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,56],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,55],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,96],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,122],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,72],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,71],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,64],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[7,113],[[1,73,96,103,58,92,52,112,69,19,31,101,123,74,49,80,20,10,14,79,43]]],[[9,1],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,31],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,104],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,9],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,8],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,27],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,49],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,12],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,65],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,110],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,88],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,11],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,56],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,55],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,96],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,122],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,72],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,71],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,64],[[1,7,9,24,12,31,5,10,15,27,8]]],[[9,113],[[1,7,9,24,12,31,5,10,15,27,8]]],[[17,1],[[1,7,9,25,13,31,5,10,27,8]]],[[17,31],[[1,7,9,25,13,31,5,10,27,8]]],[[17,104],[[1,7,9,25,13,31,5,10,27,8]]],[[17,9],[[1,7,9,25,13,31,5,10,27,8]]],[[17,8],[[1,7,9,25,13,31,5,10,27,8]]],[[17,27],[[1,7,9,25,13,31,5,10,27,8]]],[[17,49],[[1,7,9,25,13,31,5,10,27,8]]],[[17,12],[[1,7,9,25,13,31,5,10,27,8]]],[[17,65],[[1,7,9,25,13,31,5,10,27,8]]],[[17,110],[[1,7,9,25,13,31,5,10,27,8]]],[[17,88],[[1,7,9,25,13,31,5,10,27,8]]],[[17,11],[[1,7,9,25,13,31,5,10,27,8]]],[[17,56],[[1,7,9,25,13,31,5,10,27,8]]],[[17,55],[[1,7,9,25,13,31,5,10,27,8]]],[[17,96],[[1,7,9,25,13,31,5,10,27,8]]],[[17,122],[[1,7,9,25,13,31,5,10,27,8]]],[[17,72],[[1,7,9,25,13,31,5,10,27,8]]],[[17,71],[[1,7,9,25,13,31,5,10,27,8]]],[[17,64],[[1,7,9,25,13,31,5,10,27,8]]],[[17,113],[[1,7,9,25,13,31,5,10,27,8]]],[[10,1],[[1,7,6,9]]],[[10,31],[[1,7,6,9]]],[[10,104],[[1,7,6,9]]],[[10,9],[[1,7,6,9]]],[[10,8],[[1,7,6,9]]],[[10,27],[[1,7,6,9]]],[[10,49],[[1,7,6,9]]],[[10,12],[[1,7,6,9]]],[[10,65],[[1,7,6,9]]],[[10,110],[[1,7,6,9]]],[[10,88],[[1,7,6,9]]],[[10,11],[[1,7,6,9]]],[[10,56],[[1,7,6,9]]],[[10,55],[[1,7,6,9]]],[[10,96],[[1,7,6,9]]],[[10,122],[[1,7,6,9]]],[[10,72],[[1,7,6,9]]],[[10,71],[[1,7,6,9]]],[[10,64],[[1,7,6,9]]],[[10,113],[[1,7,6,9]]],[[1,1],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,31],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,104],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,9],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,8],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,27],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,49],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,12],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,65],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,110],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,88],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,11],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,56],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,55],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,96],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,122],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,72],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,71],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,64],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[1,113],[[1,5,14,38,19,29,7,34,4,12,11,6,30,16,10]]],[[4,1],[[1,3,5,4,7,6,11,19]]],[[4,31],[[1,3,5,4,7,6,11,19]]],[[4,104],[[1,3,5,4,7,6,11,19]]],[[4,9],[[1,3,5,4,7,6,11,19]]],[[4,8],[[1,3,5,4,7,6,11,19]]],[[4,27],[[1,3,5,4,7,6,11,19]]],[[4,49],[[1,3,5,4,7,6,11,19]]],[[4,12],[[1,3,5,4,7,6,11,19]]],[[4,65],[[1,3,5,4,7,6,11,19]]],[[4,110],[[1,3,5,4,7,6,11,19]]],[[4,88],[[1,3,5,4,7,6,11,19]]],[[4,11],[[1,3,5,4,7,6,11,19]]],[[4,56],[[1,3,5,4,7,6,11,19]]],[[4,55],[[1,3,5,4,7,6,11,19]]],[[4,96],[[1,3,5,4,7,6,11,19]]],[[4,122],[[1,3,5,4,7,6,11,19]]],[[4,72],[[1,3,5,4,7,6,11,19]]],[[4,71],[[1,3,5,4,7,6,11,19]]],[[4,64],[[1,3,5,4,7,6,11,19]]],[[4,113],[[1,3,5,4,7,6,11,19]]],[[3,1],[[1,5,14,4,10,17]]],[[3,31],[[1,5,14,4,10,17]]],[[3,104],[[1,5,14,4,10,17]]],[[3,9],[[1,5,14,4,10,17]]],[[3,8],[[1,5,14,4,10,17]]],[[3,27],[[1,5,14,4,10,17]]],[[3,49],[[1,5,14,4,10,17]]],[[3,12],[[1,5,14,4,10,17]]],[[3,65],[[1,5,14,4,10,17]]],[[3,110],[[1,5,14,4,10,17]]],[[3,88],[[1,5,14,4,10,17]]],[[3,11],[[1,5,14,4,10,17]]],[[3,56],[[1,5,14,4,10,17]]],[[3,55],[[1,5,14,4,10,17]]],[[3,96],[[1,5,14,4,10,17]]],[[3,122],[[1,5,14,4,10,17]]],[[3,72],[[1,5,14,4,10,17]]],[[3,71],[[1,5,14,4,10,17]]],[[3,64],[[1,5,14,4,10,17]]],[[3,113],[[1,5,14,4,10,17]]],[[2,1],[[1,5,7,18,4,13,16,12]]],[[2,31],[[1,5,7,18,4,13,16,12]]],[[2,104],[[1,5,7,18,4,13,16,12]]],[[2,9],[[1,5,7,18,4,13,16,12]]],[[2,8],[[1,5,7,18,4,13,16,12]]],[[2,27],[[1,5,7,18,4,13,16,12]]],[[2,49],[[1,5,7,18,4,13,16,12]]],[[2,12],[[1,5,7,18,4,13,16,12]]],[[2,65],[[1,5,7,18,4,13,16,12]]],[[2,110],[[1,5,7,18,4,13,16,12]]],[[2,88],[[1,5,7,18,4,13,16,12]]],[[2,11],[[1,5,7,18,4,13,16,12]]],[[2,56],[[1,5,7,18,4,13,16,12]]],[[2,55],[[1,5,7,18,4,13,16,12]]],[[2,96],[[1,5,7,18,4,13,16,12]]],[[2,122],[[1,5,7,18,4,13,16,12]]],[[2,72],[[1,5,7,18,4,13,16,12]]],[[2,71],[[1,5,7,18,4,13,16,12]]],[[2,64],[[1,5,7,18,4,13,16,12]]],[[2,113],[[1,5,7,18,4,13,16,12]]]]]]]";
    private final Context c;

    Play(Context c) { this.c = c; }

    /** Written as Google's messages are: numbered fields. */
    static final class Out {
        final ByteArrayOutputStream b = new ByteArrayOutputStream();
        private void n(long v) { while ((v & ~127L) != 0) { b.write((int) (v & 127 | 128)); v >>>= 7; } b.write((int) v); }
        Out of(int f, long v) { n(f << 3); n(v); return this; }
        Out of(int f, byte[] v) { n(f << 3 | 2); n(v.length); b.write(v, 0, v.length); return this; }
        Out of(int f, String v) { return of(f, (v == null ? "" : v).getBytes(StandardCharsets.UTF_8)); }
        Out of(int f, Out v) { return of(f, v.b.toByteArray()); }
        byte[] done() { return b.toByteArray(); }
    }

    /** One such message, read. */
    static final class In {
        final List<Object[]> all = new ArrayList<>();
        private final byte[] b;
        private int i;
        In(byte[] b) throws IOException {
            this.b = b;
            while (i < b.length) {
                long t = n();
                Object v;
                switch ((int) (t & 7)) {
                    case 0 -> v = n();
                    case 1 -> v = fix(8);
                    case 5 -> v = fix(4);
                    case 2 -> {
                        int l = (int) n();
                        if (l < 0 || l > b.length - i) throw new IOException("message");
                        v = java.util.Arrays.copyOfRange(b, i, i += l);
                    }
                    default -> throw new IOException("message");
                }
                all.add(new Object[] {(int) (t >>> 3), v});
            }
        }
        private long n() throws IOException {
            long v = 0;
            for (int s = 0; s < 70; s += 7) {
                if (i >= b.length) break;
                byte x = b[i++];
                v |= (x & 127L) << s;
                if (x >= 0) return v;
            }
            throw new IOException("message");
        }
        private long fix(int k) throws IOException {
            if (i + k > b.length) throw new IOException("message");
            long v = 0;
            for (int j = 0; j < k; j++) v |= (b[i++] & 255L) << 8 * j;
            return v;
        }
        /** Every message under a number. */
        List<In> each(int f) throws IOException {
            List<In> l = new ArrayList<>();
            for (Object[] o : all) if ((int) o[0] == f && o[1] instanceof byte[] x) l.add(new In(x));
            return l;
        }
        private Object at(int... way) throws IOException {
            In m = this;
            for (int k = 0; k < way.length; k++) {
                Object v = null;
                for (Object[] o : m.all) if ((int) o[0] == way[k]) { v = o[1]; break; }
                if (v == null || k == way.length - 1) return v;
                if (!(v instanceof byte[] x)) return null;
                m = new In(x);
            }
            return null;
        }
        In in(int... way) throws IOException { return new In(at(way) instanceof byte[] x ? x : new byte[0]); }
        String text(int... way) throws IOException { return at(way) instanceof byte[] x ? new String(x, StandardCharsets.UTF_8) : ""; }
        long number(int... way) throws IOException { return at(way) instanceof Long x ? x : 0; }
    }

    // ------------------------------------------------------------ the phone

    private static List<String> locales() {
        List<String> l = new ArrayList<>();
        android.os.LocaleList all = android.os.LocaleList.getDefault();
        for (int i = 0; i < all.size(); i++) l.add(all.get(i).toString().replaceAll("_#.*", ""));
        if (!l.contains("en_US")) l.add("en_US");
        return l;
    }

    /** What the screen's processor can do: games ask for some of it. */
    private static String[] gl() {
        try {
            android.opengl.EGLDisplay d = android.opengl.EGL14.eglGetDisplay(0);
            int[] v = new int[2], n = new int[1];
            android.opengl.EGL14.eglInitialize(d, v, 0, v, 1);
            android.opengl.EGLConfig[] g = new android.opengl.EGLConfig[1];
            android.opengl.EGL14.eglChooseConfig(d, new int[] {0x3040, 4, 0x3033, 1, 0x3038}, 0, g, 0, 1, n, 0);
            android.opengl.EGLContext x = android.opengl.EGL14.eglCreateContext(d, g[0], android.opengl.EGL14.EGL_NO_CONTEXT, new int[] {0x3098, 2, 0x3038}, 0);
            android.opengl.EGLSurface s = android.opengl.EGL14.eglCreatePbufferSurface(d, g[0], new int[] {0x3057, 1, 0x3056, 1, 0x3038}, 0);
            android.opengl.EGL14.eglMakeCurrent(d, s, s, x);
            String t = android.opengl.GLES20.glGetString(0x1F03);
            android.opengl.EGL14.eglMakeCurrent(d, android.opengl.EGL14.EGL_NO_SURFACE, android.opengl.EGL14.EGL_NO_SURFACE, android.opengl.EGL14.EGL_NO_CONTEXT);
            android.opengl.EGL14.eglDestroySurface(d, s);
            android.opengl.EGL14.eglDestroyContext(d, x);
            return t == null ? new String[0] : t.trim().split(" +");
        } catch (RuntimeException e) {
            return new String[0];
        }
    }

    private Out phone() {
        Configuration f = c.getResources().getConfiguration();
        android.app.ActivityManager am = c.getSystemService(android.app.ActivityManager.class);
        android.app.ActivityManager.MemoryInfo mem = new android.app.ActivityManager.MemoryInfo();
        am.getMemoryInfo(mem);
        android.graphics.Rect r = c.getSystemService(android.view.WindowManager.class).getMaximumWindowMetrics().getBounds();
        PackageManager m = c.getPackageManager();
        Out o = new Out().of(1, f.touchscreen).of(2, f.keyboard).of(3, f.navigation).of(4, f.screenLayout & Configuration.SCREENLAYOUT_SIZE_MASK)
            .of(5, f.keyboard == Configuration.KEYBOARD_QWERTY ? 1 : 0).of(6, 0).of(7, android.util.DisplayMetrics.DENSITY_DEVICE_STABLE).of(8, am.getDeviceConfigurationInfo().reqGlEsVersion);
        String[] libs = m.getSystemSharedLibraryNames();
        if (libs != null) for (String s : libs) o.of(9, s);
        List<String> can = new ArrayList<>();
        for (FeatureInfo i : m.getSystemAvailableFeatures()) if (i.name != null) can.add(i.name);
        for (String s : can) o.of(10, s);
        for (String s : Build.SUPPORTED_ABIS) o.of(11, s);
        o.of(12, Math.min(r.width(), r.height())).of(13, Math.max(r.width(), r.height()));
        for (String s : locales()) o.of(14, s);
        for (String s : gl()) o.of(15, s);
        o.of(16, 0).of(19, am.isLowRamDevice() ? 1 : 0).of(20, mem.totalMem).of(21, Runtime.getRuntime().availableProcessors());
        for (String s : can) o.of(26, new Out().of(1, s).of(2, 0));
        return o;
    }

    private static String finsky() {
        return "Android-Finsky/" + FINSKY + " (api=3,versionCode=" + VENDING + ",sdk=" + Build.VERSION.SDK_INT + ",device=" + Build.DEVICE + ",hardware=" + Build.HARDWARE + ",product=" + Build.PRODUCT
            + ",platformVersionRelease=" + Build.VERSION.RELEASE + ",model=" + Build.MODEL + ",buildId=" + Build.ID + ",isWideScreen=0,supportedAbis=" + String.join(";", Build.SUPPORTED_ABIS) + ")";
    }

    private static byte[] send(String url, byte[] body, String... head) throws IOException {
        HttpURLConnection h = (HttpURLConnection) new URL(url).openConnection();
        h.setConnectTimeout(15_000);
        h.setReadTimeout(30_000);
        for (int i = 0; i < head.length; i += 2) h.setRequestProperty(head[i], head[i + 1].replaceAll("[^\\x20-\\x7e]", ""));
        if (body != null) {
            h.setDoOutput(true);
            try (OutputStream o = h.getOutputStream()) { o.write(body); }
        }
        int code = h.getResponseCode();
        if (code != 200) throw new IOException(code == 429 ? Part.say("Google asks to wait a while", "Google każe chwilę poczekać") : "Google Play: " + code);
        try (InputStream in = h.getInputStream()) { return in.readAllBytes(); }
    }

    /** The number Google gave this phone; a new one every week, so that little is tied to it. */
    private synchronized long number() throws IOException {
        File f = new File(c.getFilesDir(), "play-id");
        if (f.exists() && System.currentTimeMillis() - f.lastModified() < 7 * 86_400_000L) return Long.parseUnsignedLong(Files.readString(f.toPath()), 16);
        Out phone = phone();
        // (No carrier, no serial, no account: Google does without them.)
        Out build = new Out().of(1, Build.FINGERPRINT).of(2, Build.HARDWARE).of(3, Build.BRAND).of(5, Build.BOOTLOADER).of(6, "android-google").of(7, System.currentTimeMillis() / 1000).of(8, GMS)
            .of(9, Build.DEVICE).of(10, Build.VERSION.SDK_INT).of(11, Build.MODEL).of(12, Build.MANUFACTURER).of(13, Build.PRODUCT).of(14, 0);
        byte[] ask = new Out().of(2, 0).of(4, new Out().of(1, build).of(2, 0).of(8, "WIFI::").of(9, 0)).of(6, locales().get(0)).of(12, java.util.TimeZone.getDefault().getID()).of(14, 3).of(18, phone).of(20, 0).done();
        String agent = finsky(), host = "android.clients.google.com";
        In r = new In(send(HOST + "/checkin", ask, "app", "com.google.android.gms", "User-Agent", agent, "Content-Type", "application/x-protobuffer", "Host", host));
        long id = r.number(7);
        if (id == 0) throw new IOException("Google Play: 0");
        String hex = Long.toHexString(id);
        send(HOST + "/fdfe/uploadDeviceConfig", new Out().of(1, phone).done(), "Authorization", "Bearer ", "User-Agent", agent, "X-DFE-Device-Id", hex, "Accept-Language", tag(), "X-DFE-Client-Id", "am-android-google",
            "X-DFE-Network-Type", "4", "X-DFE-Content-Filters", "", "X-DFE-UserLanguages", locales().get(0), "X-DFE-Request-Params", "timeoutMs=4000", "X-DFE-Device-Checkin-Consistency-Token", r.text(12), "Content-Type", "application/x-protobuf", "Host", host);
        Files.writeString(f.toPath(), hex);
        return id;
    }

    void forget() { new File(c.getFilesDir(), "play-id").delete(); }

    private static String tag() { return Locale.getDefault().stripExtensions().toLanguageTag(); }

    private static String packed(Out o) throws IOException {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        try (GZIPOutputStream z = new GZIPOutputStream(b)) { z.write(o.done()); }
        return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(b.toByteArray());
    }

    private String[] head(String... more) throws IOException {
        long id = number(), ms = System.currentTimeMillis();
        Out t = new Out().of(1, ms / 1000).of(2, ms % 1000 * 1_000_000);
        Out where = new Out().of(1, Locale.getDefault().getCountry()).of(2, t);
        Out place = new Out().of(2, 1).of(3, 2).of(4, "").of(8, where).of(9, where).of(11, 0);
        Out phone = new Out().of(1, new Out().of(1, Build.VERSION.SDK_INT).of(2, Build.ID).of(3, Build.VERSION.RELEASE).of(4, VENDING)).of(2, "").of(3, 1);
        Out agent = new Out().of(1, Build.DEVICE).of(2, Build.HARDWARE).of(3, Build.MODEL).of(4, "Finsky/" + FINSKY).of(5, Build.PRODUCT).of(6, id).of(7, Build.FINGERPRINT);
        Out all = new Out().of(1, new Out().of(1, packed(new Out().of(6, new Out().of(1, new Out().of(1, t)).of(2, t))))).of(11, new Out().of(1, packed(place))).of(12, new Out().of(1, 5)).of(14, "").of(20, phone).of(21, agent)
            .of(27, new Out().of(1, UUID.randomUUID().toString()).of(2, 2));
        List<String> l = new ArrayList<>(List.of("User-Agent", "Dalvik/2.1.0 (Linux; U; Android " + Build.VERSION.RELEASE + "; " + Build.MODEL + " Build/" + Build.ID + ")", "accept-language", tag(), "x-dfe-userlanguages", tag(), "x-ps-rh", packed(all)));
        l.addAll(List.of(more));
        return l.toArray(new String[0]);
    }

    // ------------------------------------------------------------ apps

    private static byte[] bits(int... n) {
        java.util.BitSet b = new java.util.BitSet();
        for (int i : n) b.set(i);
        return b.toByteArray();
    }

    private static String plain(String html) { return android.text.Html.fromHtml(html, 0).toString().trim(); }

    /** For each: what `Shop.row` writes of an app, then its long text, news, pictures, author. */
    String details(List<String> ids) throws IOException {
        Out ask = new Out();
        for (String id : ids) ask.of(2, new Out().of(1, new Out().of(1, new Out().of(1, id))));
        String mask = java.util.Base64.getEncoder().withoutPadding().encodeToString(new Out().of(3, bits(1, 2, 7, 8, 10, 11, 30)).of(4, bits(1, 2, 8, 9, 10, 26, 27, 28, 29, 31, 32, 42, 14)).done());
        In r = new In(send(HOST + "/fdfe/getItems", ask.done(), head("x-dfe-item-field-mask", mask, "Content-Type", "application/x-protobuf")));
        StringBuilder b = new StringBuilder();
        for (In i : r.each(11)) {
            In g = i.in(2, 2), v = i.in(2, 3);
            String id = v.text(1, 1);
            if (id.isEmpty()) continue;
            StringBuilder perms = new StringBuilder(), pics = new StringBuilder(), certs = new StringBuilder();
            for (In p : v.in(26).each(1)) perms.append(p.text(1).replace("android.permission.", "")).append(' ');
            int n = 0;
            for (In p : v.in(10).each(1)) if (n++ < 8) pics.append(p.text(6, 1)).append(' ');
            for (In p : v.in(32).each(1)) certs.append(p.text(2)).append(' ');
            long price = 0;
            for (In o : g.in(10, 1).each(1)) { long m = o.number(2, 1, 1); if (price == 0 || m < price) price = m; }
            String anti = (v.number(29, 1) != 0 || !v.text(29, 1).isEmpty() ? "Ads " : "") + (v.number(31, 1) != 0 ? "Buys " : "") + (price > 0 ? "Paid " : "") + (g.number(11, 1) > 1 ? "Barred" : "");
            long stars = g.in(7).number(1);
            b.append(Part.row(id, g.text(1, 1), v.text(14, 1), g.text(2, 1, 6, 1), g.text(30, 1), v.text(2, 2), v.number(2, 1), v.number(27, 4), "play", certs.toString().trim(), v.number(28, 4),
                perms.toString().trim(), anti.trim(), 0, stars == 0 ? "" : String.format(Locale.ROOT, "%.1f", Float.intBitsToFloat((int) stars)), "https://play.google.com/store/apps/details?id=" + id, 3).stripTrailing())
                .append("\t0\t0\t").append(Part.f(plain(g.text(8, 1)))).append('\t').append(Part.f(plain(v.text(9, 1)))).append('\t').append(pics.toString().trim()).append('\t').append(Part.f(v.text(14, 1))).append('\n');
        }
        return b.toString();
    }

    private static Object dig(Object o, int... way) {
        for (int k : way) {
            if (!(o instanceof JSONArray a)) return null;
            // A trailing object holds the far fields by number.
            if (k >= a.length() - 1 && a.length() > 0 && a.opt(a.length() - 1) instanceof JSONObject x) o = x.opt(String.valueOf(k + 1));
            else o = a.opt(k);
        }
        return o;
    }

    private static String str(Object o, int... way) { return dig(o, way) instanceof String s ? s : ""; }

    /** The first fifty for some words: no number of the phone goes with this. */
    String search(String words) throws Exception {
        String arg = "[[[]," + TREE + ",[" + JSONObject.quote(words) + "],4,[null,1],null,null,[]]]", tag = "s@q";
        String ask = "[[" + new JSONArray().put("lGYRle").put(arg).put(JSONObject.NULL).put(tag) + "]]";
        Locale l = Locale.getDefault();
        String r = new String(send("https://play.google.com/_/PlayStoreUi/data/batchexecute?hl=" + l.getLanguage() + "&gl=" + l.getCountry(), ("f.req=" + URLEncoder.encode(ask, "UTF-8")).getBytes(StandardCharsets.UTF_8),
            "Origin", "https://play.google.com", "Content-Type", "application/x-www-form-urlencoded;charset=utf-8", "User-Agent", "LeafyStore"), StandardCharsets.UTF_8);
        StringBuilder b = new StringBuilder();
        for (String line : r.split("\n")) {
            if (!line.startsWith("[[\"wrb.fr")) continue;
            JSONArray frames = new JSONArray(line);
            for (int i = 0; i < frames.length(); i++) {
                String body = str(frames.opt(i), 2);
                if (!tag.equals(str(frames.opt(i), 6)) || body.isEmpty()) continue;
                Object s = dig(new JSONArray(body), 0);
                if (!str(s, 0, 1).equals("Apps")) s = dig(s, 1, 0);
                if (!(dig(s, 0, 0) instanceof JSONArray all)) continue;
                for (int k = 0; k < all.length(); k++) {
                    Object e = all.opt(k);
                    String id = str(e, 12, 0);
                    if (!id.isEmpty()) b.append(Part.row(id, str(e, 2), str(e, 4, 1, 1, 1, 1), str(e, 1, 1, 0, 3, 2), "", "", 0, 0, "play", "", 36, "", "", 0, str(e, 6, 0, 2, 1, 0), str(e, 4, 0, 0, 0), 3, 0, 0));
                }
            }
        }
        return b.toString();
    }

    /** A file of an app: its name, where it is, its hash and size. */
    record Piece(String name, String url, byte[] sha256, long size) {}

    /** Everything the phone needs of an app; the cookie its files are asked for with comes last, as a piece without a hash. */
    List<Piece> pieces(String id, long code) throws IOException {
        In r = new In(send(HOST + "/fdfe/delivery?doc=" + id + "&vc=" + code + "&ot=1", null, head())).in(1, 21);
        long s = r.number(1);
        if (s != 1) throw new IOException(s == 3 ? Part.say("This one has to be bought", "Tę trzeba kupić") : s == 7 ? Part.say("It is not in the shop any more", "Nie ma jej już w sklepie") : Part.say("Google does not give it to this phone", "Google nie daje jej na ten telefon"));
        In d = r.in(2);
        List<Piece> l = new ArrayList<>();
        java.util.Base64.Decoder b = java.util.Base64.getUrlDecoder();
        if (!d.text(3).isEmpty()) l.add(new Piece("base.apk", d.text(3), b.decode(d.text(19)), d.number(1)));
        for (In x : d.each(15)) l.add(new Piece(x.text(1).replaceAll("[^A-Za-z0-9_.-]", "") + ".apk", x.text(5), b.decode(x.text(9)), x.number(2)));
        // Big games keep more beside them; of these only the older hash is given.
        for (In x : d.each(4)) l.add(new Piece((x.number(1) == 0 ? "main." : "patch.") + (x.number(2) != 0 ? x.number(2) : code) + "." + id + ".obb", x.text(4), b.decode(x.text(8)), x.number(3)));
        if (l.isEmpty()) throw new IOException(Part.say("Google gave no files", "Google nie dał plików"));
        StringBuilder k = new StringBuilder();
        for (In x : d.each(5)) k.append(k.length() > 0 ? "; " : "").append(x.text(1)).append('=').append(x.text(2));
        l.add(new Piece("", k.toString(), null, 0));
        return l;
    }
}
