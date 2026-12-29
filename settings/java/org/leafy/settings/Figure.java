package org.leafy.settings;

import android.app.WallpaperManager;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.view.WindowManager;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.file.Files;
import java.util.Map;
import java.util.Set;

/** The figure of the lock screen's wallpaper, cut out once when it changes. */
final class Figure {
    private static final Object LOCK = new Object();
    /** These move the picture itself. */
    private static final Set<String> MOVES = Set.of("film", "sway", "waves", "fog", "led", "flute", "glass", "mosaic", "crt", "print", "noir", "engrave", "glitch", "heat", "stained", "blackhole", "kaleido", "paint");

    static File file(Context c, Map<String, String> v) throws java.io.IOException {
        synchronized (LOCK) {
            WallpaperManager m = c.getSystemService(WallpaperManager.class);
            Rect r = c.getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
            int w = Math.min(r.width(), r.height()), h = Math.max(r.width(), r.height());
            int lock = m.getWallpaperId(WallpaperManager.FLAG_LOCK);
            String of;
            if (lock > 0) of = "l" + lock;
            else if (Wall.ours(m)) of = MOVES.contains(v.get("wall.effect")) ? "" : "w" + Wall.base(c).lastModified();
            else of = m.getWallpaperInfo() != null ? "" : "p" + m.getWallpaperId(WallpaperManager.FLAG_SYSTEM);
            if (of.isEmpty()) return null;
            of += " " + w + "x" + h;
            File f = new File(c.getCacheDir(), "figure.webp"), mark = new File(c.getCacheDir(), "figure.txt");
            if (mark.exists() && Files.readString(mark.toPath()).equals(of)) return f.exists() ? f : null;
            Bitmap from = Ground.wallpaper(c, w, h, lock > 0 ? WallpaperManager.FLAG_LOCK : WallpaperManager.FLAG_SYSTEM), to = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
            float k = Math.max(w / (float) from.getWidth(), h / (float) from.getHeight()), dw = from.getWidth() * k, dh = from.getHeight() * k;
            new Canvas(to).drawBitmap(from, null, new android.graphics.RectF((w - dw) / 2, (h - dh) / 2, (w + dw) / 2, (h + dh) / 2), new Paint(Paint.FILTER_BITMAP_FLAG));
            Bitmap cut = org.leafy.app.Cut.figure(to);
            if (cut == null) f.delete();
            else {
                File part = new File(c.getCacheDir(), "figure.new");
                try (FileOutputStream out = new FileOutputStream(part)) { cut.compress(Bitmap.CompressFormat.WEBP_LOSSY, 95, out); }
                part.renameTo(f);
            }
            Files.writeString(mark.toPath(), of);
            return cut == null ? null : f;
        }
    }

    /** The lock screen's wallpaper as one picture of the screen's size; none when somebody else's moves. */
    static File still(Context c) throws java.io.IOException {
        synchronized (LOCK) {
            WallpaperManager m = c.getSystemService(WallpaperManager.class);
            Rect r = c.getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
            int w = Math.min(r.width(), r.height()), h = Math.max(r.width(), r.height()), lock = m.getWallpaperId(WallpaperManager.FLAG_LOCK);
            if (lock <= 0 && !Wall.ours(m) && m.getWallpaperInfo() != null) return null;
            String of = (lock > 0 ? "l" + lock : Wall.ours(m) ? "w" + Wall.base(c).lastModified() : "p" + m.getWallpaperId(WallpaperManager.FLAG_SYSTEM)) + " " + w + "x" + h;
            File f = new File(c.getCacheDir(), "still.webp"), mark = new File(c.getCacheDir(), "still.txt");
            if (f.exists() && mark.exists() && Files.readString(mark.toPath()).equals(of)) return f;
            Bitmap b = Ground.wallpaper(c, w, h, lock > 0 ? WallpaperManager.FLAG_LOCK : WallpaperManager.FLAG_SYSTEM);
            File part = new File(c.getCacheDir(), "still.new");
            try (FileOutputStream out = new FileOutputStream(part)) { b.compress(Bitmap.CompressFormat.WEBP_LOSSY, 90, out); }
            part.renameTo(f);
            Files.writeString(mark.toPath(), of);
            return f;
        }
    }

    private Figure() {}
}
