package org.leafy.settings;

import android.app.WallpaperManager;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ImageDecoder;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;

/** Wallpapers to choose from: Wallhaven's, and those used or picked before. */
public final class Walls {
    private static final int KEPT = 24;
    private static final long CACHE = 120L << 20;

    private Walls() {}

    static File own(Context c) {
        File d = new File(c.getFilesDir(), "walls");
        d.mkdirs();
        return d;
    }

    private static byte[] load(String url, int most) throws IOException {
        URI u = URI.create(url);
        String host = String.valueOf(u.getHost());
        if (!"https".equals(u.getScheme()) || !(host.equals("wallhaven.cc") || host.endsWith(".wallhaven.cc"))) throw new IOException("not Wallhaven");
        HttpURLConnection h = (HttpURLConnection) u.toURL().openConnection();
        h.setConnectTimeout(12000);
        h.setReadTimeout(25000);
        h.setRequestProperty("User-Agent", "leafy-app");
        if (h.getResponseCode() != 200) throw new IOException("Wallhaven: " + h.getResponseCode());
        try (InputStream in = h.getInputStream()) {
            byte[] b = in.readNBytes(most + 1);
            if (b.length > most) throw new IOException("too big");
            return b;
        }
    }

    private static File kept(Context c, String url) throws IOException {
        File d = new File(c.getCacheDir(), "walls");
        d.mkdirs();
        File f = new File(d, url.replaceAll("[^A-Za-z0-9.]", "_"));
        if (f.exists()) {
            f.setLastModified(System.currentTimeMillis());
            return f;
        }
        byte[] b = load(url, 40 << 20);
        File part = File.createTempFile("part", "", d);
        Files.write(part.toPath(), b);
        part.renameTo(f);
        // The longest unused go first.
        File[] all = d.listFiles();
        if (all != null) {
            Arrays.sort(all, (x, y) -> Long.compare(y.lastModified(), x.lastModified()));
            long sum = 0;
            for (File o : all) if ((sum += o.length()) > CACHE && !o.equals(f)) o.delete();
        }
        return f;
    }

    /** {@code mine:NAME} or an address. */
    private static File file(Context c, String id) throws IOException {
        if (id.startsWith("look:")) {
            if (!id.matches("look:[A-Za-z0-9]+")) throw new IOException("name");
            File d = new File(c.getFilesDir(), "looks");
            d.mkdirs();
            return new File(d, id.substring(5));
        }
        if (!id.startsWith("mine:")) return kept(c, id);
        String n = id.substring(5);
        if (!n.matches("[A-Za-z0-9._-]+")) throw new IOException("name");
        return new File(own(c), n);
    }

    private static File[] mine(Context c) {
        File[] all = own(c).listFiles(f -> !f.getName().endsWith(".new") && f.length() > 0);
        if (all == null) return new File[0];
        Arrays.sort(all, (x, y) -> Long.compare(y.lastModified(), x.lastModified()));
        return all;
    }

    /** Kept among one's own, so that it can be gone back to. */
    static void keep(Context c, InputStream in) throws IOException {
        File part = File.createTempFile("wall", ".new", own(c)), to = new File(own(c), Long.toString(System.currentTimeMillis(), 36));
        Files.copy(in, part.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        part.renameTo(to);
        File[] all = mine(c);
        for (int i = KEPT; i < all.length; i++) all[i].delete();
    }

    public static String ask(Context c, String verb, String arg) {
        try {
            switch (verb) {
                case "find": return new String(load("https://wallhaven.cc/api/v1/search?" + arg, 4 << 20), StandardCharsets.UTF_8);
                case "mine": {
                    StringBuilder b = new StringBuilder();
                    for (File f : mine(c)) b.append(f.getName()).append('\n');
                    return b.toString();
                }
                case "drop": {
                    file(c, arg).delete();
                    return "ok";
                }
                // The lock screen's wallpaper of now, whole.
                case "snap": {
                    WallpaperManager m = c.getSystemService(WallpaperManager.class);
                    int which = m.getWallpaperId(WallpaperManager.FLAG_LOCK) >= 0 ? WallpaperManager.FLAG_LOCK : WallpaperManager.FLAG_SYSTEM;
                    var size = c.getResources().getDisplayMetrics();
                    Bitmap b = Ground.wallpaper(c, size.widthPixels, size.heightPixels, which);
                    File to = file(c, "look:" + arg), part = new File(to.getPath() + ".new");
                    try (var out = new java.io.FileOutputStream(part)) { b.compress(Bitmap.CompressFormat.WEBP_LOSSY, 96, out); }
                    return part.renameTo(to) ? "ok" : "";
                }
                case "own": {
                    c.startActivity(new android.content.Intent(c, Pick.class).putExtra("wall", true).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
                    return "ok";
                }
                case "page": {
                    if (!arg.matches("[a-z0-9]+")) return "";
                    c.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse("https://wallhaven.cc/w/" + arg)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
                    return "ok";
                }
                case "set": {
                    int at = arg.indexOf(' ');
                    String id = arg.substring(at + 1);
                    File f = file(c, id);
                    WallpaperManager m = c.getSystemService(WallpaperManager.class);
                    for (int which : new int[] {WallpaperManager.FLAG_SYSTEM, WallpaperManager.FLAG_LOCK}) {
                        if ((Integer.parseInt(arg.substring(0, at)) & which) != 0) try (InputStream in = Files.newInputStream(f.toPath())) { m.setStream(in, null, true, which); }
                    }
                    if (id.startsWith("look:")) return "ok";
                    if (!id.startsWith("mine:")) try (InputStream in = Files.newInputStream(f.toPath())) { keep(c, in); }
                    else f.setLastModified(System.currentTimeMillis());
                    return "ok";
                }
            }
        } catch (IOException | RuntimeException e) {
            android.util.Log.w("leafy", "walls: " + e);
        }
        return "";
    }

    /** {@code width height id} → that much of its middle. */
    public static byte[] picture(Context c, String arg) throws IOException {
        String[] p = arg.split(" ", 3);
        int w = Math.min(2000, Integer.parseInt(p[0])), h = Math.min(4000, Integer.parseInt(p[1]));
        Bitmap b = ImageDecoder.decodeBitmap(ImageDecoder.createSource(file(c, p[2])), (d, i, s) -> {
            float k = Math.max(w / (float) i.getSize().getWidth(), h / (float) i.getSize().getHeight());
            if (k < 1) d.setTargetSize((int) Math.ceil(i.getSize().getWidth() * k), (int) Math.ceil(i.getSize().getHeight() * k));
            d.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
        });
        float k = Math.max(w / (float) b.getWidth(), h / (float) b.getHeight());
        Bitmap cut = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Canvas to = new Canvas(cut);
        to.translate((w - b.getWidth() * k) / 2, (h - b.getHeight() * k) / 2);
        to.scale(k, k);
        to.drawBitmap(b, 0, 0, new android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG));
        var out = new java.io.ByteArrayOutputStream();
        cut.compress(Bitmap.CompressFormat.JPEG, 92, out);
        return out.toByteArray();
    }
}
