package org.leafy.hooks;

import android.app.WallpaperManager;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;

/** The wallpaper's figure once more, in front of the lock screen's clock. */
final class Front extends Drawable {
    private static final Uri FROM = Uri.parse("content://org.leafy.settings/figure");
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF box = new RectF();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Handler work;
    private final Context c;
    private volatile Bitmap figure;
    private float zoom = 1.05f, alpha, hides;
    private int shade;
    private String asked = "";

    Front(Context c) {
        this.c = c;
        HandlerThread t = new HandlerThread("leafy-figure", android.os.Process.THREAD_PRIORITY_BACKGROUND);
        t.start();
        work = new Handler(t.getLooper());
        c.getSystemService(WallpaperManager.class).addOnColorsChangedListener((colours, which) -> {
            asked = "";
            look();
        }, main);
        look();
    }

    /** Fetched again when there may be another one. */
    void look() {
        String now = Prefs.get("lock.depth") + Prefs.get("wall.effect");
        if (now.equals(asked)) return;
        asked = now;
        work.removeCallbacksAndMessages(null);
        if (!Prefs.on("lock.depth")) {
            figure = null;
            invalidateSelf();
            return;
        }
        work.postDelayed(() -> {
            Bitmap b = null;
            WallpaperManager m = c.getSystemService(WallpaperManager.class);
            float z = 1.05f;
            if (m.getWallpaperInfo() == null || m.getWallpaperId(WallpaperManager.FLAG_LOCK) > 0) {
                int id = c.getResources().getIdentifier("config_wallpaperMaxScale", "dimen", "android");
                z = id == 0 ? 1 : c.getResources().getFloat(id);
            }
            try (java.io.InputStream in = c.getContentResolver().openInputStream(FROM)) {
                b = BitmapFactory.decodeStream(in);
            } catch (java.io.IOException | RuntimeException e) {
                // No figure in it.
            }
            zoom = z;
            Bitmap got = b;
            main.post(() -> {
                figure = got;
                box.setEmpty();
                invalidateSelf();
            });
        }, 700);
    }

    private Matrix place() {
        Matrix m = new Matrix();
        float w = getBounds().width(), h = getBounds().height();
        m.setScale(w / figure.getWidth(), h / figure.getHeight());
        m.postScale(zoom, zoom, w / 2, h / 2);
        return m;
    }

    /** {@code at}: where the clock is; how much of it can be seen; the veil Android has over the wallpaper. */
    void put(RectF at, float alpha, int shade) {
        if (figure == null || at.equals(box) && alpha == this.alpha && shade == this.shade) return;
        if (shade != this.shade) paint.setColorFilter(shade >>> 24 == 0 ? null : new android.graphics.PorterDuffColorFilter(shade, android.graphics.PorterDuff.Mode.SRC_ATOP));
        this.shade = shade;
        if (!at.equals(box)) {
            box.set(at);
            // A clock nobody can read is no clock.
            Matrix back = new Matrix();
            place().invert(back);
            int in = 0, all = 0;
            float[] p = new float[2];
            for (int y = 0; y < 24; y++) for (int x = 0; x < 24; x++) {
                p[0] = at.left + (x + .5f) / 24 * at.width();
                p[1] = at.top + (y + .5f) / 24 * at.height();
                back.mapPoints(p);
                int px = (int) p[0], py = (int) p[1];
                if (px < 0 || py < 0 || px >= figure.getWidth() || py >= figure.getHeight()) continue;
                all++;
                if (figure.getPixel(px, py) >>> 24 > 127) in++;
            }
            hides = all == 0 ? 0 : in / (float) all;
        }
        this.alpha = alpha;
        invalidateSelf();
    }

    @Override public void draw(Canvas c) {
        if (figure == null || alpha <= 0 || box.isEmpty() || hides > .6f) return;
        c.save();
        c.clipRect(box);
        paint.setAlpha(Math.round(alpha * 255));
        c.drawBitmap(figure, place(), paint);
        c.restore();
    }

    @Override public void setAlpha(int a) {}
    @Override public void setColorFilter(ColorFilter f) {}
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
