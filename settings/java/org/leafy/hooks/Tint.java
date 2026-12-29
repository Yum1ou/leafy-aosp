package org.leafy.hooks;

import android.app.Activity;
import android.content.Context;
import android.content.res.TypedArray;
import android.graphics.BlendMode;
import android.graphics.BlendModeColorFilter;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.PorterDuff;
import android.graphics.Typeface;
import android.graphics.PorterDuffColorFilter;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.util.SparseIntArray;
import android.view.Window;
import android.view.WindowManager;
import java.lang.reflect.Method;

/**
 * Somebody else's app on Leafy's glass: its plain grounds let the wallpaper
 * through and its own colour becomes the system's. All of it as things are
 * drawn, so it does not matter what the app was made with. Runs only in the
 * apps chosen for it.
 */
final class Tint {
    private final Entry x;
    private final float dp = android.content.res.Resources.getSystem().getDisplayMetrics().density;
    private float cover = 0.72f;
    private int blur = 24, wide, high;
    /** The app's ground is light; its own colour's hue, −1 until known; the system's colour. */
    private boolean light, sure, forced;
    private float hue = -1;
    private final float[] ours = new float[3];
    private int plate;
    private final int[] seen = new int[24];
    private int counted;
    private final SparseIntArray inks = new SparseIntArray();

    Tint(Entry x) { this.x = x; }

    void begin(Context c) {
        Bundle b;
        try {
            b = c.getContentResolver().call(Uri.parse("content://org.leafy.settings"), "guest", null, null);
        } catch (RuntimeException e) {
            return;
        }
        if (b == null) return;
        if (b.getBoolean("font")) x.part("guest letters", this::letters);
        if (!b.getBoolean("glass")) return;
        cover = Float.parseFloat(b.getString("cover", "0.72"));
        blur = Math.round(Float.parseFloat(b.getString("blur", "24")) * dp);
        // Darkened by Android too: then what is light here comes out dark.
        forced = b.getBoolean("dark") && c.getResources().getConfiguration().isNightModeActive();
        if (forced) x.part("guest dark", () -> x.around(Entry.find(Class.forName("android.view.ViewRootImpl"), "determineForceDarkType"), k -> light ? 1 : 0));
        android.util.DisplayMetrics m = c.getResources().getDisplayMetrics();
        wide = Math.min(m.widthPixels, m.heightPixels);
        high = Math.max(m.widthPixels, m.heightPixels);
        x.part("guest windows", () -> x.after(Entry.find(Activity.class, "onPostCreate", Bundle.class), (self, a, r) -> window((Activity) self)));
        x.part("guest colours", this::canvas);
        x.part("guest icons", () -> {
            x.around(PorterDuffColorFilter.class.getConstructor(int.class, PorterDuff.Mode.class), k -> k.proceed(new Object[] {ink((int) k.getArg(0)), k.getArg(1)}));
            x.around(BlendModeColorFilter.class.getConstructor(int.class, BlendMode.class), k -> k.proceed(new Object[] {ink((int) k.getArg(0)), k.getArg(1)}));
        });
    }

    private final java.util.Map<Typeface, Typeface> faces = java.util.Collections.synchronizedMap(new java.util.WeakHashMap<>());

    /** The phone's letters in place of the app's own; signs and letters of equal width stay. */
    private void letters() throws Throwable {
        x.around(Entry.find(android.graphics.Paint.class, "setTypeface", Typeface.class), k -> {
            Typeface t = (Typeface) k.getArg(0);
            if (t == null) return k.proceed();
            Typeface to = faces.get(t);
            if (to == null) {
                faces.put(t, t);
                android.graphics.Paint p = new android.graphics.Paint();
                p.setTextSize(100);
                Typeface same = Typeface.create(Typeface.DEFAULT, Math.max(1, Math.min(1000, t.getWeight())), t.isItalic());
                float[] w = new float[4], d = new float[4];
                p.setTypeface(same);
                p.getTextWidths("iWag", d);
                faces.put(t, t);
                p.setTypeface(t);
                p.getTextWidths("iWag", w);
                // A font of signs has no letters (then these are the phone's already) or all of one width.
                to = w[0] < w[1] * 0.8f && w[2] > 1 && !java.util.Arrays.equals(w, d) ? same : t;
                faces.put(same, same);
                faces.put(t, to);
            }
            return to == t ? k.proceed() : k.proceed(new Object[] {to});
        });
    }

    private void window(Activity c) {
        Window w = c.getWindow();
        TypedArray t = c.obtainStyledAttributes(new int[] {android.R.attr.colorBackground, android.R.attr.colorPrimary, android.R.attr.colorAccent, android.R.attr.windowIsTranslucent, android.R.attr.windowIsFloating});
        int ground = t.getColor(0, 0), one = t.getColor(1, 0), two = t.getColor(2, 0);
        boolean own = t.getBoolean(3, false) || t.getBoolean(4, false);
        t.recycle();
        boolean dark = (c.getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        // A picture for a ground says nothing: then as the phone is.
        boolean was = light;
        light = Color.alpha(ground) < 128 ? !dark : Color.luminance(ground) > 0.4f;
        android.graphics.Color.colorToHSV(c.getColor(light ? android.R.color.system_accent1_600 : android.R.color.system_accent1_200), ours);
        plate = c.getColor(light ? android.R.color.system_neutral1_50 : android.R.color.system_neutral1_900) & 0xffffff;
        for (int v : new int[] {two, one}) if (!sure && vivid(v)) { hue = hue(v); sure = true; }
        if (was != light) inks.clear();
        if (own || w.isFloating()) return;
        w.setBackgroundDrawable(new ColorDrawable(plate | Math.round(255 * cover) << 24));
        w.setFormat(PixelFormat.TRANSLUCENT);
        w.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER | (blur > 0 ? WindowManager.LayoutParams.FLAG_BLUR_BEHIND : 0));
        WindowManager.LayoutParams p = w.getAttributes();
        p.setBlurBehindRadius(blur);
        w.setAttributes(p);
        w.getDecorView().post(() -> {
            var bars = w.getInsetsController();
            int mask = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (bars != null) bars.setSystemBarsAppearance(light && !forced ? mask : 0, mask);
        });
    }

    // ------------------------------------------------------------ colours

    private static boolean vivid(int c) {
        int r = Color.red(c), g = Color.green(c), b = Color.blue(c);
        return Color.alpha(c) > 60 && Math.max(r, Math.max(g, b)) - Math.min(r, Math.min(g, b)) > 70;
    }

    private static float hue(int c) {
        float[] h = new float[3];
        Color.colorToHSV(c, h);
        return h[0];
    }

    /** The app's colour in the system's; anything else stays. */
    private int ink(int c) {
        if (!vivid(c)) return c;
        int known = inks.indexOfKey(c);
        if (known >= 0) return inks.valueAt(known);
        float[] h = new float[3];
        Color.colorToHSV(c, h);
        if (!sure) {
            // The theme says nothing: the colour most often drawn is the app's.
            seen[(int) (h[0] / 15) % 24]++;
            if (++counted >= 40) {
                int most = 0;
                for (int i = 1; i < 24; i++) if (seen[i] > seen[most]) most = i;
                hue = most * 15 + 7.5f;
                sure = true;
            }
            return c;
        }
        float far = Math.abs(h[0] - hue);
        if (Math.min(far, 360 - far) > 28) { inks.put(c, c); return c; }
        // As light as it was, so that what is written on it is still read.
        float was = Color.luminance(c);
        float[] o = {ours[0], Math.max(0.25f, Math.min(h[1], ours[1] + 0.25f)), h[2]};
        for (int i = 0; i < 6; i++) {
            float now = Color.luminance(Color.HSVToColor(o));
            if (Math.abs(now - was) < 0.02f) break;
            if (now < was) { if (o[2] < 0.98f) o[2] = Math.min(1, o[2] * 1.12f); else o[1] *= 0.8f; } else o[2] *= 0.92f;
        }
        int n = Color.HSVToColor(Color.alpha(c), o);
        if (inks.size() < 400) inks.put(c, n);
        return n;
    }

    /** A filled shape: a ground lets through what is behind it. */
    private int fill(int c, float w, float h) {
        int a = Color.alpha(c);
        if (a < 200) return ink(c);
        int r = Color.red(c), g = Color.green(c), b = Color.blue(c), top = Math.max(r, Math.max(g, b)), low = Math.min(r, Math.min(g, b));
        boolean ground = light ? low > 205 && top - low < 38 : top < 72 && top - low < 38;
        if (!ground) return ink(c);
        // Knobs and marks stay whole.
        if (w < 40 * dp || h < 20 * dp) return c;
        if (w >= wide * 0.9f && h >= high * 0.22f) return 0;
        return plate | Math.round(255 * Math.min(0.6f, cover * 0.7f)) << 24;
    }

    private interface Size { float[] of(Object[] a); }

    private void canvas() throws Throwable {
        Class<?> k = Class.forName("android.graphics.BaseRecordingCanvas");
        for (Method m : k.getDeclaredMethods()) {
            Class<?>[] p = m.getParameterTypes();
            if (p.length == 0) continue;
            String n = m.getName();
            if (n.equals("drawColor") && p[0] == int.class) {
                x.around(m, c -> {
                    int was = (int) c.getArg(0);
                    if (p.length > 1 && c.getArg(1) != PorterDuff.Mode.SRC_OVER && c.getArg(1) != BlendMode.SRC_OVER) return c.proceed();
                    android.graphics.Canvas on = (android.graphics.Canvas) c.getThisObject();
                    int now = fill(was, on.getWidth(), on.getHeight());
                    if (now == was) return c.proceed();
                    if (now == 0) return null;
                    Object[] a = c.getArgs().toArray();
                    a[0] = now;
                    return c.proceed(a);
                });
                continue;
            }
            if (p[p.length - 1] != Paint.class) continue;
            Size size = switch (n) {
                case "drawRect" -> p.length == 5 ? a -> new float[] {(float) a[2] - (float) a[0], (float) a[3] - (float) a[1]} : p[0] == Rect.class ? a -> new float[] {((Rect) a[0]).width(), ((Rect) a[0]).height()} : a -> new float[] {((RectF) a[0]).width(), ((RectF) a[0]).height()};
                case "drawRoundRect" -> p.length == 7 ? a -> new float[] {(float) a[2] - (float) a[0], (float) a[3] - (float) a[1]} : a -> new float[] {((RectF) a[0]).width(), ((RectF) a[0]).height()};
                case "drawPath" -> a -> { RectF r = new RectF(); ((android.graphics.Path) a[0]).computeBounds(r, false); return new float[] {r.width(), r.height()}; };
                case "drawText", "drawTextRun", "drawCircle", "drawArc", "drawLine", "drawLines", "drawOval" -> a -> null;
                default -> null;
            };
            if (size == null) continue;
            x.around(m, c -> {
                Object[] a = c.getArgs().toArray();
                Paint q = (Paint) a[a.length - 1];
                if (q == null || q.getShader() != null || q.getBlendMode() != null && q.getBlendMode() != BlendMode.SRC_OVER) return c.proceed();
                int was = q.getColor();
                if (Color.alpha(was) < 8) return c.proceed();
                float[] s = q.getStyle() == Paint.Style.STROKE ? null : size.of(a);
                int now = s == null ? ink(was) : fill(was, s[0], s[1]);
                if (now == was) return c.proceed();
                if (now == 0) return null;
                long whole = q.getColorLong();
                q.setColor(now);
                try { return c.proceed(); } finally { q.setColor(whole); }
            });
        }
        // A shadow shows through glass.
        x.part("guest shadows", () -> x.before(Entry.find(android.graphics.RenderNode.class, "setOutline", android.graphics.Outline.class), (self, a, r) -> { if (a[0] != null) ((android.graphics.Outline) a[0]).setAlpha(0); }));
        for (Method m : android.graphics.drawable.Drawable.class.getDeclaredMethods()) if (m.getName().contains("Filter")) x.quiet(() -> x.deoptimize(m));
        for (Class<?> d : new Class<?>[] {android.graphics.drawable.VectorDrawable.class, android.graphics.drawable.BitmapDrawable.class, android.graphics.drawable.NinePatchDrawable.class, android.graphics.drawable.ClipDrawable.class, android.graphics.drawable.DrawableWrapper.class, android.graphics.drawable.ScaleDrawable.class, android.graphics.drawable.LayerDrawable.class, android.graphics.drawable.GradientDrawable.class})
            for (Method m : d.getDeclaredMethods()) if (m.getName().matches("setTint.*|ensure.*|updateLocalState|draw|applyTheme|inflate|computeVectorSize|onStateChange|init")) x.quiet(() -> x.deoptimize(m));
        // Compiled together with what they draw: called properly again.
        for (Class<?> d : new Class<?>[] {ColorDrawable.class, android.graphics.drawable.GradientDrawable.class, android.graphics.drawable.ShapeDrawable.class, android.text.Layout.class})
            for (Method m : d.getDeclaredMethods()) if (m.getName().startsWith("draw")) x.quiet(() -> x.deoptimize(m));
    }
}
