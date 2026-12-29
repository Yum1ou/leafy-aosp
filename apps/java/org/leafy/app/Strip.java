package org.leafy.app;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.ScrollCaptureCallback;
import android.view.ScrollCaptureSession;
import android.view.SurfaceView;
import java.util.function.Consumer;
import java.util.function.LongSupplier;

/** Android's long screenshots of our apps: the column is moved, and copied piece by piece. */
final class Strip implements ScrollCaptureCallback {
    private final SurfaceView v;
    private final LongSupplier app;
    private final Handler h = new Handler(Looper.getMainLooper());
    private float from;
    private Rect area = new Rect();

    Strip(SurfaceView v, LongSupplier app) {
        this.v = v;
        this.app = app;
    }

    private void draw() {
        if (app.getAsLong() != 0) Native.look(app.getAsLong());
    }

    @Override public void onScrollCaptureSearch(CancellationSignal stop, Consumer<Rect> tell) {
        if (app.getAsLong() == 0) {
            tell.accept(new Rect());
            return;
        }
        // What was on the screen before may be gone.
        Native.pageForget();
        draw();
        h.postDelayed(() -> {
            float[] p = Native.page();
            Rect r = p.length == 6 ? new Rect((int) p[0], (int) Math.ceil(p[1]), (int) p[2], (int) p[3]) : new Rect();
            if (!r.isEmpty() && !r.intersect(0, 0, v.getWidth(), v.getHeight())) r.setEmpty();
            // The whole width: what stands beside the column belongs to it.
            if (!r.isEmpty()) {
                r.left = 0;
                r.right = v.getWidth();
            }
            tell.accept(r);
        }, 120);
    }

    @Override public void onScrollCaptureStart(ScrollCaptureSession s, CancellationSignal stop, Runnable ready) {
        float[] p = Native.page();
        area = new Rect(s.getScrollBounds());
        from = p.length == 6 ? p[4] : 0;
        ready.run();
    }

    @Override public void onScrollCaptureImageRequest(ScrollCaptureSession s, CancellationSignal stop, Rect want, Consumer<Rect> tell) {
        float[] p = Native.page();
        if (p.length != 6) {
            tell.accept(new Rect());
            return;
        }
        // `want` counts from the top of the column as it stood at the start.
        float at = Math.max(0, Math.min(p[5], Math.round(from + want.top)));
        Native.pageTo(at);
        draw();
        // One frame learns where to stand, the next one stands there.
        h.postDelayed(this::draw, 40);
        h.postDelayed(() -> copy(s, stop, want, tell), 130);
    }

    private void copy(ScrollCaptureSession s, CancellationSignal stop, Rect want, Consumer<Rect> tell) {
        float[] p = Native.page();
        int moved = p.length == 6 ? Math.round(p[4] - from) : 0;
        Rect got = new Rect(want);
        if (stop.isCanceled() || !got.intersect(0, moved, area.width(), moved + area.height())) {
            tell.accept(new Rect());
            return;
        }
        Rect src = new Rect(got);
        src.offset(area.left, area.top - moved);
        Bitmap b = Bitmap.createBitmap(got.width(), got.height(), Bitmap.Config.ARGB_8888);
        PixelCopy.request(v, src, b, ok -> {
            if (ok != PixelCopy.SUCCESS || stop.isCanceled()) {
                tell.accept(new Rect());
                return;
            }
            Canvas c = s.getSurface().lockHardwareCanvas();
            try {
                // Glass has nothing behind it here: the plain colour of the system.
                boolean dark = (v.getResources().getConfiguration().uiMode & 0x30) == 0x20;
                c.drawColor(v.getContext().getColor(dark ? android.R.color.system_neutral1_900 : android.R.color.system_neutral1_50));
                c.drawBitmap(b, got.left - want.left, got.top - want.top, null);
            } finally {
                s.getSurface().unlockCanvasAndPost(c);
            }
            tell.accept(got);
        }, h);
    }

    @Override public void onScrollCaptureEnd(Runnable done) {
        Native.pageTo(from);
        draw();
        h.postDelayed(() -> {
            Native.pageTo(-1);
            draw();
            done.run();
        }, 100);
    }
}
