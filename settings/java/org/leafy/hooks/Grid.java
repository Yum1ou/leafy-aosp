package org.leafy.hooks;

import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.view.View;
import android.view.WindowManager;

/** A grid of dark pixels over everything: on an OLED they are off. It wanders, so that all of them rest the same. */
final class Grid {
    private final Context c;
    private final WindowManager wm;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Sheet sheet;
    /** Where the fingerprint is read: it needs all of its light. */
    private RectF finger;
    private boolean turned;
    private int step;

    Grid(Context c) {
        this.c = c;
        wm = c.getSystemService(WindowManager.class);
        IntentFilter f = new IntentFilter(Intent.ACTION_SCREEN_ON);
        f.addAction(Intent.ACTION_SCREEN_OFF);
        c.registerReceiver(new android.content.BroadcastReceiver() {
            @Override public void onReceive(Context x, Intent i) { apply(); }
        }, f, null, main);
        Prefs.onChange(this::apply);
    }

    void apply() {
        main.removeCallbacks(move);
        boolean on = Prefs.on("grid.on") && c.getSystemService(PowerManager.class).isInteractive();
        if (!on) {
            if (sheet != null) wm.removeViewImmediate(sheet);
            sheet = null;
            return;
        }
        if (sheet == null) {
            sheet = new Sheet(c);
            wm.addView(sheet, params());
        }
        sheet.pattern();
        later(move);
    }

    /** The reader's place in pixels while it is on the screen; nothing: it is not. */
    void finger(Rect at, boolean turned) {
        main.post(() -> {
            // More than the reader itself: the ring of light is larger.
            finger = at == null || at.isEmpty() ? null : new RectF(at.left - at.width() * .5f, at.top - at.height() * .5f, at.right + at.width() * .5f, at.bottom + at.height() * .5f);
            this.turned = at != null && turned;
            if (sheet != null) sheet.invalidate();
        });
    }

    private final Runnable move = new Runnable() {
        @Override public void run() {
            step++;
            if (sheet == null) return;
            sheet.pattern();
            later(this);
        }
    };

    private void later(Runnable r) {
        float every = Prefs.number("grid.move", 1);
        if (every > 0) main.postDelayed(r, Math.round(every * 60_000));
    }

    private static WindowManager.LayoutParams params() {
        WindowManager.LayoutParams p = new WindowManager.LayoutParams(-1, -1, 2015 /* SECURE_SYSTEM_OVERLAY */,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, PixelFormat.TRANSLUCENT);
        p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        p.setFitInsetsTypes(0);
        p.setTitle("LeafyGrid");
        try {
            // Like the rounded corners: not in screenshots, and no app takes it for a trap.
            var own = WindowManager.LayoutParams.class.getField("privateFlags");
            int flags = own.getInt(p);
            for (String n : new String[] {"PRIVATE_FLAG_IS_ROUNDED_CORNERS_OVERLAY", "PRIVATE_FLAG_TRUSTED_OVERLAY", "PRIVATE_FLAG_NO_MOVE_ANIMATION"}) flags |= WindowManager.LayoutParams.class.getField(n).getInt(null);
            own.setInt(p, flags);
        } catch (ReflectiveOperationException e) {
            android.util.Log.w(Entry.TAG, "grid", e);
        }
        return p;
    }

    private final class Sheet extends View {
        private final Paint paint = new Paint(), clear = new Paint(Paint.ANTI_ALIAS_FLAG);

        Sheet(Context c) {
            super(c);
            paint.setFilterBitmap(false);
            clear.setBlendMode(android.graphics.BlendMode.CLEAR);
        }

        void pattern() {
            int[] dark = switch (Prefs.get("grid.share")) {
                case "25" -> new int[] {0xff000000, 0, 0, 0};
                case "75" -> new int[] {0xff000000, 0xff000000, 0xff000000, 0};
                default -> new int[] {0xff000000, 0, 0, 0xff000000};
            };
            Bitmap b = Bitmap.createBitmap(dark, 2, 2, Bitmap.Config.ARGB_8888);
            BitmapShader s = new BitmapShader(b, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT);
            s.setFilterMode(BitmapShader.FILTER_MODE_NEAREST);
            // Around the four pixels: right, down, left, up.
            Matrix m = new Matrix();
            m.setTranslate(step % 4 == 1 || step % 4 == 2 ? 1 : 0, step % 4 >= 2 ? 1 : 0);
            s.setLocalMatrix(m);
            paint.setShader(s);
            invalidate();
        }

        @Override protected void onDraw(Canvas canvas) {
            // Turned sideways the place would have to be counted anew: then no grid at all.
            if (finger != null && turned) return;
            canvas.drawPaint(paint);
            if (finger != null) canvas.drawOval(finger, clear);
        }
    }
}
