package org.leafy.hooks;

import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.view.View;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.WeakHashMap;

/** The sign at the edge while going back: its bubble of glass and its arrow, each of its own. */
final class Back {
    private final Entry x;
    private final WeakHashMap<View, Drawable> panes = new WeakHashMap<>();
    private final Paint pen = new Paint(Paint.ANTI_ALIAS_FLAG), rim = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final RectF box = new RectF();
    private Class<?> c;
    private Field pos;

    Back(Entry x) { this.x = x; }

    private float at(Object v, String name) throws Throwable { return pos.getFloat(Entry.field(c, name).get(v)); }

    void install(ClassLoader cl) throws Throwable {
        c = cl.loadClass("com.android.systemui.navigationbar.gestural.BackPanel");
        pos = Entry.field(cl.loadClass(c.getName() + "$AnimatedFloat"), "pos");
        rim.setStyle(Paint.Style.STROKE);
        x.around(Entry.find(c, "onDraw", Canvas.class), k -> {
            View v = (View) k.getThisObject();
            String show = Prefs.get("back.show");
            try {
                draw(v, (Canvas) k.getArg(0), !show.equals("arrow") && !show.equals("none"), !show.equals("bubble") && !show.equals("none"));
            } catch (Throwable t) {
                x.log(android.util.Log.WARN, Entry.TAG, "back", t);
                return k.proceed();
            }
            // How long it took to appear is for Android's own statistics.
            Field waits = Entry.field(c, "trackingBackArrowLatency");
            if (waits.getBoolean(v)) {
                Object t = Entry.field(c, "latencyTracker").get(v);
                Entry.find(t.getClass(), "onActionEnd", int.class).invoke(t, 15);
                waits.setBoolean(v, false);
            }
            return null;
        });
        Prefs.onChange(() -> panes.keySet().forEach(View::postInvalidate));
    }

    private void draw(View v, Canvas g, boolean bubble, boolean arrow) throws Throwable {
        boolean left = Entry.field(c, "isLeftPanel").getBoolean(v), points = Entry.field(c, "arrowsPointLeft").getBoolean(v);
        float dp = v.getResources().getDisplayMetrics().density, w = at(v, "backgroundWidth"), h = at(v, "backgroundHeight");
        float scale = at(v, "scale"), pivot = at(v, "scalePivotX"), there = Math.max(0, Math.min(1, at(v, "backgroundAlpha")));
        float x0 = at(v, "horizontalTranslation") + pivot * (1 - scale), y0 = v.getHeight() * 0.5f + at(v, "verticalTranslation");
        box.set(x0, y0 - h / 2 * scale, x0 + w * scale, y0 + h / 2 * scale);
        if (!left) box.set(v.getWidth() - box.right, box.top, v.getWidth() - box.left, box.bottom);
        Paint ground = (Paint) Entry.field(c, "arrowBackgroundPaint").get(v), ink = (Paint) Entry.field(c, "arrowPaint").get(v);
        Drawable pane = panes.get(v);
        int blur = Math.round(Prefs.number("glass.blur", 24) * dp);
        if (bubble && w > 0 && h > 0) {
            boolean sharp = Prefs.on("shape.sharp");
            float edge = sharp ? 0 : Math.min(at(v, "backgroundEdgeCornerRadius") * scale, box.height() / 2), far = sharp ? 0 : Math.min(at(v, "backgroundFarCornerRadius") * scale, box.height() / 2);
            float a = left ? edge : far, b = left ? far : edge;
            if (blur > 0 && v.isAttachedToWindow() && v.isHardwareAccelerated()) {
                if (pane == null) panes.put(v, pane = Glass.glass(x, v, 0, blur));
                Entry.find(pane.getClass(), "setCornerRadius", float.class, float.class, float.class, float.class).invoke(pane, a, b, a, b);
                Entry.find(pane.getClass(), "setBlurRadius", int.class).invoke(pane, blur);
                pane.setBounds(Math.round(box.left), Math.round(box.top), Math.round(box.right), Math.round(box.bottom));
                pane.setAlpha(Math.round(255 * there));
                pane.draw(g);
            }
            path.rewind();
            path.addRoundRect(box, new float[] {a, a, b, b, b, b, a, a}, Path.Direction.CW);
            pen.setStyle(Paint.Style.FILL);
            pen.setColor(ground.getColor());
            pen.setAlpha(Math.round(255 * there * (blur == 0 ? 1 : Prefs.number("glass.panel_opacity", 1))));
            g.drawPath(path, pen);
            float line = Prefs.number("glass.rim", 0);
            if (line > 0) {
                rim.setStrokeWidth(dp);
                rim.setColor(Color.WHITE);
                rim.setAlpha(Math.round(90 * there * Math.min(1, line)));
                g.drawPath(path, rim);
            }
        } else if (pane != null) {
            pane.setAlpha(0);
            pane.draw(g);
        }
        if (!arrow) return;
        float len = at(v, "arrowLength") * scale, half = at(v, "arrowHeight") * scale, seen = Math.min(at(v, "arrowAlpha"), there);
        if (seen <= 0) return;
        g.save();
        g.translate(box.centerX(), box.centerY());
        // Always drawn pointing left; Android turns it round where back is forward.
        if (!points) g.scale(-1, 1);
        pen.set(ink);
        pen.setAntiAlias(true);
        pen.setAlpha(Math.round(255 * seen));
        // On its own it has to be seen on anything.
        if (!bubble) pen.setShadowLayer(3 * dp, 0, 0, Color.argb(Math.round(150 * seen), 0, 0, 0));
        sign(g, Prefs.get("back.icon"), len, half, pen);
        g.restore();
    }

    /** {@code len} and {@code half}: Android's arrow as it stretches under the finger. */
    private void sign(Canvas g, String kind, float len, float half, Paint p) {
        path.rewind();
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeCap(Paint.Cap.ROUND);
        p.setStrokeJoin(Paint.Join.ROUND);
        float l = -len / 2, r = len / 2, lamp = android.content.res.Resources.getSystem().getDisplayMetrics().density;
        switch (kind) {
            case "dots" -> {
                // Five by five, as on a panel of lamps.
                p.setStyle(Paint.Style.FILL);
                float sx = Math.max(len / 2, half * 0.3f), sy = half / 2, d = half * 0.21f;
                // From the tip outwards, one after another, as the arrow is drawn out.
                int full = p.getAlpha();
                float drawn = Math.min(1, half / (16 * lamp)) * 3;
                for (int i = -2; i <= 2; i++) {
                    float lit = Math.max(0, Math.min(1, drawn - Math.abs(i)));
                    p.setAlpha(Math.round(full * (0.25f + 0.75f * lit)));
                    g.drawCircle(sx * (Math.abs(i) - 1), sy * i, d * (0.7f + 0.3f * lit), p);
                }
                p.setAlpha(full);
            }
            case "tail" -> {
                path.moveTo(l, -half * 0.8f);
                path.lineTo(l - half * 0.8f, 0);
                path.lineTo(l, half * 0.8f);
                path.moveTo(l - half * 0.8f, 0);
                path.lineTo(l + half * 1.2f, 0);
                g.translate(half * 0.2f + len / 2, 0);
                g.drawPath(path, p);
            }
            case "double" -> {
                float gap = half * 0.45f;
                for (float o : new float[] {-gap, gap}) {
                    path.moveTo(r + o, -half * 0.85f);
                    path.lineTo(l + o, 0);
                    path.lineTo(r + o, half * 0.85f);
                }
                g.drawPath(path, p);
            }
            case "solid" -> {
                p.setStyle(Paint.Style.FILL_AND_STROKE);
                float d = Math.max(len, half * 0.75f) / 2;
                path.moveTo(d, -half * 0.75f);
                path.lineTo(-d, 0);
                path.lineTo(d, half * 0.75f);
                path.close();
                g.drawPath(path, p);
            }
            case "line" -> g.drawLine(0, -half, 0, half, p);
            default -> {
                path.moveTo(r, -half);
                path.lineTo(l, 0);
                path.lineTo(r, half);
                g.drawPath(path, p);
            }
        }
    }
}
