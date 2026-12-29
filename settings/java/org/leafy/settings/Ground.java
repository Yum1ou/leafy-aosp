package org.leafy.settings;

import android.app.WallpaperManager;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ColorMatrix;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.drawable.Drawable;
import android.os.ParcelFileDescriptor;
import android.view.WindowManager;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.file.Files;
import java.util.Map;

/**
 * What lies behind every Leafy app: the wallpaper, blurred and coloured once
 * when it changes, not sixty times a second.
 */
final class Ground {
    private static final Object LOCK = new Object();

    private static float number(Map<String, String> v, String k, float or) {
        try { return Float.parseFloat(v.getOrDefault(k, "")); } catch (NumberFormatException e) { return or; }
    }

    /** Changes whenever the picture would; empty when the system is to blur by itself. */
    static String stamp(Context c, Map<String, String> v) { return stamp(c, v, WallpaperManager.FLAG_SYSTEM); }

    /** The lock screen's own wallpaper, or the common one. */
    static int lock(Context c) { return c.getSystemService(WallpaperManager.class).getWallpaperId(WallpaperManager.FLAG_LOCK) >= 0 ? WallpaperManager.FLAG_LOCK : WallpaperManager.FLAG_SYSTEM; }

    static String stamp(Context c, Map<String, String> v, int which) {
        if (v.getOrDefault("glass.live", "false").equals("true")) return "";
        WallpaperManager m = c.getSystemService(WallpaperManager.class);
        Rect r = c.getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
        File base = Wall.base(c);
        boolean system = which == WallpaperManager.FLAG_SYSTEM;
        String of = system && Wall.ours(m) ? "w" + base.lastModified() : (system ? m.getWallpaperInfo() : m.getWallpaperInfo(which)) != null ? "" : "p" + m.getWallpaperId(which);
        // Somebody else's moving wallpaper cannot be kept as a picture.
        if (of.isEmpty()) return "";
        return of + " " + Math.min(r.width(), r.height()) + "x" + Math.max(r.width(), r.height()) + " " + v.get("glass.blur") + " " + v.get("glass.contrast") + " " + v.get("glass.brightness") + " " + v.get("glass.saturation");
    }

    static Bitmap wallpaper(Context c, int w, int h) throws java.io.IOException { return wallpaper(c, w, h, WallpaperManager.FLAG_SYSTEM); }

    static Bitmap wallpaper(Context c, int w, int h, int which) throws java.io.IOException {
        WallpaperManager m = c.getSystemService(WallpaperManager.class);
        android.graphics.ImageDecoder.OnHeaderDecodedListener small = (d, i, s) -> {
            float k = Math.max(w / (float) i.getSize().getWidth(), h / (float) i.getSize().getHeight());
            if (k < 1) d.setTargetSize((int) Math.ceil(i.getSize().getWidth() * k), (int) Math.ceil(i.getSize().getHeight() * k));
            d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
        };
        if (which == WallpaperManager.FLAG_SYSTEM && Wall.ours(m) && Wall.base(c).exists()) return android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(Wall.base(c)), small);
        try (ParcelFileDescriptor f = m.getWallpaperFile(which)) {
            if (f != null) {
                byte[] all = new ParcelFileDescriptor.AutoCloseInputStream(f).readAllBytes();
                return android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(all)), small);
            }
        }
        Drawable d = m.getBuiltInDrawable(which);
        Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        if (d != null) {
            float k = Math.max(w / (float) d.getIntrinsicWidth(), h / (float) d.getIntrinsicHeight());
            int dw = (int) Math.ceil(d.getIntrinsicWidth() * k), dh = (int) Math.ceil(d.getIntrinsicHeight() * k);
            d.setBounds((w - dw) / 2, (h - dh) / 2, (w + dw) / 2, (h + dh) / 2);
            d.draw(new Canvas(b));
        }
        return b;
    }

    /** The picture for `stamp`, made when it is not there yet. */
    static File file(Context c, Map<String, String> v) throws java.io.IOException { return file(c, v, WallpaperManager.FLAG_SYSTEM); }

    /** Hardly blurred, for the edges of clear glass. */
    static File clear(Context c, Map<String, String> v) throws java.io.IOException {
        Map<String, String> sharp = new java.util.TreeMap<>(v);
        sharp.put("glass.blur", "5");
        return file(c, sharp, WallpaperManager.FLAG_SYSTEM, "ground-clear");
    }

    static File file(Context c, Map<String, String> v, int which) throws java.io.IOException { return file(c, v, which, which == WallpaperManager.FLAG_SYSTEM ? "ground" : "ground-lock"); }

    private static File file(Context c, Map<String, String> v, int which, String name) throws java.io.IOException {
        synchronized (LOCK) {
            File f = new File(c.getCacheDir(), name + ".png"), mark = new File(c.getCacheDir(), name + ".txt");
            String now = stamp(c, v, which);
            if (now.isEmpty()) return null;
            if (f.exists() && mark.exists() && Files.readString(mark.toPath()).equals(now)) return f;
            Rect r = c.getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
            int sw = Math.min(r.width(), r.height()), sh = Math.max(r.width(), r.height());
            float radius = number(v, "glass.blur", 24) * c.getResources().getDisplayMetrics().density;
            // The stronger the blur, the fewer points it takes.
            float k = Math.min(1, Math.max(8f / Math.max(radius, 1), 200f / sw));
            int w = Math.max(1, Math.round(sw * k)), h = Math.max(1, Math.round(sh * k));
            Bitmap from = wallpaper(c, w, h, which), to = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
            float cover = Math.max(w / (float) from.getWidth(), h / (float) from.getHeight());
            float dw = from.getWidth() * cover, dh = from.getHeight() * cover;
            Paint p = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.DITHER_FLAG);
            ColorMatrix m = new ColorMatrix();
            m.setSaturation(number(v, "glass.saturation", 1));
            float con = number(v, "glass.contrast", 1), light = number(v, "glass.brightness", 1), add = 127.5f * (1 - con);
            m.postConcat(new ColorMatrix(new float[] {con, 0, 0, 0, add, 0, con, 0, 0, add, 0, 0, con, 0, add, 0, 0, 0, 1, 0}));
            // Below one it darkens, above it goes towards white.
            float mul = light <= 1 ? light : 2 - light, plus = light <= 1 ? 0 : 255 * (light - 1);
            m.postConcat(new ColorMatrix(new float[] {mul, 0, 0, 0, plus, 0, mul, 0, 0, plus, 0, 0, mul, 0, plus, 0, 0, 0, 1, 0}));
            p.setColorFilter(new ColorMatrixColorFilter(m));
            new Canvas(to).drawBitmap(from, null, new android.graphics.RectF((w - dw) / 2, (h - dh) / 2, (w + dw) / 2, (h + dh) / 2), p);
            int[] px = new int[w * h];
            to.getPixels(px, 0, w, 0, 0, w, h);
            // Three boxes make as good as a Gauss; Android's own blur spreads about a third of its radius.
            int box = Math.round(radius * k * 0.33f);
            for (int i = 0; box > 0 && i < 3; i++) px = box(box(px, w, h, box), h, w, box);
            to.setPixels(px, 0, w, 0, 0, w, h);
            File part = new File(c.getCacheDir(), "ground.new");
            try (FileOutputStream out = new FileOutputStream(part)) { to.compress(Bitmap.CompressFormat.PNG, 100, out); }
            part.renameTo(f);
            Files.writeString(mark.toPath(), now);
            return f;
        }
    }

    /** One box along the rows; what comes out is turned on its side. */
    private static int[] box(int[] in, int w, int h, int r) {
        int[] out = new int[w * h];
        int n = 2 * r + 1;
        for (int y = 0; y < h; y++) {
            int at = y * w, a = 0, g = 0, b = 0;
            for (int i = -r; i <= r; i++) {
                int c = in[at + Math.min(w - 1, Math.max(0, i))];
                a += c >> 16 & 255; g += c >> 8 & 255; b += c & 255;
            }
            for (int x = 0; x < w; x++) {
                out[x * h + y] = 0xff000000 | (a + r) / n << 16 | (g + r) / n << 8 | (b + r) / n;
                int c = in[at + Math.min(w - 1, x + r + 1)], d = in[at + Math.max(0, x - r)];
                a += (c >> 16 & 255) - (d >> 16 & 255);
                g += (c >> 8 & 255) - (d >> 8 & 255);
                b += (c & 255) - (d & 255);
            }
        }
        return out;
    }

    private Ground() {}
}
