package org.leafy.hooks;

import android.content.res.Resources;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.os.Bundle;
import android.view.View;
import android.view.ViewParent;
import android.view.ViewTreeObserver;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.WeakHashMap;

/** Notifications of glass: on the lock screen, sliding in and in Android's own panel. */
final class Notes {
    private final Entry x;
    private final WeakHashMap<View, Pane> panes = new WeakHashMap<>();
    private Field own, radii, top, bottom, tint, wide;
    private Method tall, right;

    Notes(Entry x) { this.x = x; }

    private final java.util.Set<View> calls = java.util.Collections.newSetFromMap(new WeakHashMap<>());
    private android.animation.ValueAnimator shake;

    /** While a call rings, pictures of who calls tremble together with the phone. */
    void calls(ClassLoader cl) throws Throwable {
        boolean[] done = {false};
        Prefs.onChange(() -> {
            if (done[0] || Prefs.context == null) return;
            done[0] = true;
            Prefs.context.registerReceiver(new android.content.BroadcastReceiver() {
                @Override public void onReceive(android.content.Context c, android.content.Intent i) { x.quiet(() -> shaken(i.getBooleanExtra("on", false))); }
            }, new android.content.IntentFilter("org.leafy.phone.SHAKES"), "org.leafy.permission.INSIDE", null, android.content.Context.RECEIVER_EXPORTED);
        });
    }

    private static final java.util.regex.Pattern CODE = java.util.regex.Pattern.compile("(?<![\\d.,/:+-])(\\d{4,8}|\\d{3}[ -]\\d{3})(?![\\d.,:/-]*\\d)");
    private static final java.util.regex.Pattern ABOUT = java.util.regex.Pattern.compile("(?iu)\\b(kod\\w*|code|otp|pin|hasł\\w*|passcode|2fa|token|autoryzac\\w*|weryfikac\\w*|verif\\w*)\\b");

    /** Codes from messages go to Leafy's keyboard, which offers them in the row over its keys. */
    void codes(ClassLoader cl) throws Throwable {
        x.after(Entry.find(cl.loadClass("com.android.systemui.statusbar.NotificationListener"), "onNotificationPosted"), (self, a, r) -> {
            android.service.notification.StatusBarNotification n = (android.service.notification.StatusBarNotification) a[0];
            if (n == null || Prefs.off("keys.clip") || Prefs.context == null || System.currentTimeMillis() - n.getPostTime() > 60_000) return;
            Bundle e = n.getNotification().extras;
            CharSequence big = e.getCharSequence(android.app.Notification.EXTRA_BIG_TEXT), small = e.getCharSequence(android.app.Notification.EXTRA_TEXT);
            String t = String.valueOf(big != null ? big : small);
            java.util.regex.Matcher about = ABOUT.matcher(t), m = CODE.matcher(t);
            if (!about.find()) return;
            // The number nearest to the word that speaks of it.
            String best = null;
            int near = Integer.MAX_VALUE;
            while (m.find()) {
                int d = Math.abs(m.start() - about.end());
                if (d < near) { near = d; best = m.group(1); }
            }
            if (best != null) Prefs.context.sendBroadcastAsUser(new android.content.Intent("org.leafy.keyboard.CODE").setPackage("org.leafy.keyboard").putExtra("code", best.replaceAll("\\D", ""))
                .addFlags(android.content.Intent.FLAG_RECEIVER_FOREGROUND | android.content.Intent.FLAG_RECEIVER_REGISTERED_ONLY), n.getUser());
        });
    }

    private void shaken(boolean on) {
        if (shake != null) shake.cancel();
        shake = null;
        if (!on) { calls.forEach(v -> turn(v, 0)); return; }
        shake = android.animation.ValueAnimator.ofFloat(0, (float) (2 * Math.PI)).setDuration(1000);
        shake.setInterpolator(null);
        shake.setRepeatCount(android.animation.ValueAnimator.INFINITE);
        shake.addUpdateListener(a -> {
            float turn = (float) Math.sin((float) a.getAnimatedValue() * 9) * 13;
            calls.forEach(v -> turn(v, turn));
        });
        shake.start();
    }

    private static void turn(View call, float degrees) {
        View icon = named(call, "conversation_icon");
        if (icon != null) icon.setRotation(degrees);
    }

    private static View named(View v, String name) {
        return v.findViewById(Resources.getSystem().getIdentifier(name, "id", "android"));
    }

    private static void buttons(android.view.ViewGroup in, java.util.List<View> out) {
        for (int i = 0; i < in.getChildCount(); i++) {
            View v = in.getChildAt(i);
            if (v.getClass().getName().endsWith(".EmphasizedNotificationButton")) { if (v.getVisibility() == View.VISIBLE) out.add(v); }
            else if (v instanceof android.view.ViewGroup g) buttons(g, out);
        }
    }

    private final WeakHashMap<View, Bundle> data = new WeakHashMap<>();
    private Method paint;

    private void level(android.view.ViewGroup call) throws ReflectiveOperationException {
        // Here, not when it is made: that happens on another thread.
        calls.add(call);
        View fold = named(call, "expand_button"), column = named(call, "notification_headerless_view_column");
        View line = named(call, "notification_top_line"), icon = named(call, "conversation_icon");
        if (fold != null) fold.setTransitionAlpha(0);
        Bundle told;
        synchronized (data) { told = data.get(call); }
        java.util.List<View> buttons = new java.util.ArrayList<>();
        if (told != null) buttons(call, buttons);
        for (int i = 0; i < buttons.size(); i++) {
            // Of two the last one answers. (Android knows the colours asked for and keeps to its own.)
            int c = told.getInt(i > 0 && i == buttons.size() - 1 ? "android.answerColor" : "android.declineColor", 0);
            if (c != 0) paint.invoke(buttons.get(i), android.content.res.ColorStateList.valueOf(c));
        }
        if (line == null || icon == null) return;
        View text = named(call, "text");
        // Android hides it for a moment while it moves; only one that is gone has nothing to say.
        boolean alone = text == null || text.getVisibility() == View.GONE;
        android.graphics.Rect a = new android.graphics.Rect(0, 0, line.getWidth(), line.getHeight()), b = new android.graphics.Rect(0, 0, icon.getWidth(), icon.getHeight());
        call.offsetDescendantRectToMyCoords(line, a);
        call.offsetDescendantRectToMyCoords(icon, b);
        (column != null ? column : line).setTranslationY(alone ? b.exactCenterY() - a.exactCenterY() : 0);
    }

    void install(ClassLoader cl) throws Throwable {
        // "Answer" and "Decline" are written like every other button.
        x.quiet(() -> {
            Class<?> b = Class.forName("com.android.internal.widget.EmphasizedNotificationButton");
            paint = Entry.find(b, "setButtonBackground", android.content.res.ColorStateList.class);
            for (String set : new String[] {"setData", "setDataAsync"})
                x.after(Entry.find(Class.forName("com.android.internal.widget.CallLayout"), set, Bundle.class), (self, a, r) -> { synchronized (data) { data.put((View) self, (Bundle) a[0]); } });
            x.after(paint, (self, a, r) -> ((android.widget.Button) self).setAllCaps(false));
            // A call has nothing to unfold; a name with nothing under it stands level with the picture.
            x.after(Entry.find(Class.forName("com.android.internal.widget.CallLayout"), "onFinishInflate"), (self, a, r) -> {
                ((View) self).addOnLayoutChangeListener((v, l, t, rr, bb, ol, ot, or, ob) -> x.quiet(() -> level((android.view.ViewGroup) v)));
            });
        });
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.notification.row.NotificationBackgroundView");
        own = Entry.field(c, "mBackground");
        radii = Entry.field(c, "mCornerRadii");
        top = Entry.field(c, "mClipTopAmount");
        bottom = Entry.field(c, "mClipBottomAmount");
        tint = Entry.field(c, "mTintColor");
        wide = Entry.field(c, "mActualWidth");
        right = Entry.find(c, "isAlignedToRight");
        tall = Entry.find(c, "getActualHeight$1");
        x.around(Entry.find(c, "onDraw", Canvas.class), k -> {
            View v = (View) k.getThisObject();
            Drawable d = (Drawable) own.get(v);
            float cover = Prefs.number("glass.panel_opacity", 1);
            int blur = Math.round(Prefs.number("glass.blur", 24) * Resources.getSystem().getDisplayMetrics().density);
            // Tinted with less than all: Android has made it of glass itself.
            boolean on = Prefs.on("glass.notes") && d != null && blur > 0 && cover < 1;
            Pane p = panes.get(v);
            if (!on) {
                if (p != null) p.drop();
                return k.proceed();
            }
            if (p == null) panes.put(v, p = new Pane(v));
            Pane now = p;
            x.quiet(() -> now.under((Canvas) k.getArg(0), blur));
            int was = d.getAlpha();
            boolean whole = Color.alpha(tint.getInt(v)) == 255 || tint.getInt(v) == 0;
            if (whole) d.setAlpha(Math.round(was * Math.max(0.05f, cover)));
            Object r = k.proceed();
            if (whole) d.setAlpha(was);
            x.quiet(() -> now.over((Canvas) k.getArg(0)));
            return r;
        });
        Prefs.onChange(() -> panes.keySet().forEach(View::invalidate));
    }

    private final java.util.Map<View, Slab> slabs = new WeakHashMap<>();

    /** Android's music player is the same glass, not a picture of the cover. */
    void player(ClassLoader cl) throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.media.controls.ui.view.MediaViewHolder");
        Class<?> panel = cl.loadClass("com.android.systemui.media.controls.ui.controller.MediaControlPanel");
        Field card = Entry.field(c, "player"), cover = Entry.field(c, "albumView"), holder = Entry.field(panel, "mMediaViewHolder");
        x.after(Entry.find(panel, "bindPlayer"), (self, a, r) -> {
            Object all = holder.get(self);
            if (all == null || slabs.containsKey((View) card.get(all))) return;
            View v = (View) card.get(all), art = (View) cover.get(all);
            Drawable was = v.getBackground();
            v.setLayerType(View.LAYER_TYPE_NONE, null);
            Slab s = new Slab(v, was);
            slabs.put(v, s);
            v.setBackground(s);
            Runnable fit = () -> {
                art.setTransitionAlpha(s.on() ? 0 : 1);
                // Ripples and noise lie on plates as dark as the cover was.
                if (v instanceof android.view.ViewGroup g) for (int i = 0; i < g.getChildCount(); i++)
                    if (g.getChildAt(i).getClass().getName().contains(".surfaceeffects.")) g.getChildAt(i).setTransitionAlpha(s.on() ? 0 : 1);
                v.invalidate();
            };
            fit.run();
            Prefs.onChange(fit);
        });
    }

    private static int blur() { return Math.round(Prefs.number("glass.blur", 24) * Resources.getSystem().getDisplayMetrics().density); }

    /** Do cards let through what is behind them? */
    static boolean glassy() { return blur() > 0 && Prefs.number("glass.panel_opacity", 1) < 1 && Prefs.on("glass.notes"); }

    /** A card of the same glass anywhere in a view of ours. */
    final class Plate {
        private final Pane pane;
        private final View v;
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();

        Plate(View v) {
            this.v = v;
            pane = new Pane(v);
        }

        void hide() { pane.hide(); }

        void draw(Canvas c, RectF r, float corner, boolean dark) {
            draw(c, r, corner, v.getContext().getColor(dark ? android.R.color.system_neutral1_900 : android.R.color.system_neutral1_50));
        }

        void draw(Canvas c, RectF r, float corner, int colour) {
            float cover = Prefs.number("glass.panel_opacity", 1);
            boolean glass = glassy();
            java.util.Arrays.fill(pane.eight, Prefs.on("shape.sharp") ? 0 : corner);
            pane.at.set(r);
            if (glass) x.quiet(() -> pane.under(c, blur(), r));
            else pane.hide();
            fill.setColor(colour & 0xffffff | Math.round(255 * (glass ? cover : 1)) << 24);
            path.reset();
            path.addRoundRect(r, pane.eight, Path.Direction.CW);
            c.drawPath(path, fill);
            pane.over(c);
        }
    }

    private final class Slab extends Drawable {
        private final View v;
        private final Drawable was;
        private final Pane pane;
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();

        Slab(View v, Drawable was) {
            this.v = v;
            this.was = was;
            pane = new Pane(v);
        }

        boolean on() { return Prefs.on("glass.notes") && blur() > 0 && Prefs.number("glass.panel_opacity", 1) < 1; }

        @Override protected void onBoundsChange(android.graphics.Rect b) { if (was != null) was.setBounds(b); }
        @Override public void draw(Canvas c) {
            if (!on()) {
                pane.hide();
                if (was != null) was.draw(c);
                return;
            }
            int id = v.getResources().getIdentifier("notification_corner_radius", "dimen", "com.android.systemui");
            float corner = Prefs.on("shape.sharp") ? 0 : id == 0 ? 28 * v.getResources().getDisplayMetrics().density : v.getResources().getDimension(id);
            RectF in = new RectF(getBounds());
            java.util.Arrays.fill(pane.eight, corner);
            x.quiet(() -> pane.under(c, blur(), in));
            // Its letters are light whatever the theme.
            fill.setColor(v.getContext().getColor(android.R.color.system_neutral1_900) & 0xffffff | Math.round(255 * Prefs.number("glass.panel_opacity", 1)) << 24);
            path.reset();
            path.addRoundRect(in, pane.eight, Path.Direction.CW);
            c.drawPath(path, fill);
            pane.over(c);
        }
        @Override public void getOutline(android.graphics.Outline o) { if (was != null) was.getOutline(o); }
        @Override public void setTintList(android.content.res.ColorStateList t) { if (was != null) was.setTintList(t); }
        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(android.graphics.ColorFilter f) {}
        @Override public int getOpacity() { return android.graphics.PixelFormat.TRANSLUCENT; }
    }

    private final class Pane implements ViewTreeObserver.OnPreDrawListener, View.OnAttachStateChangeListener {
        private final View v;
        private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF at = new RectF();
        private final Path path = new Path();
        private final float[] eight = new float[8];
        private Drawable blur;
        private float shown = -1;

        Pane(View v) {
            this.v = v;
            v.addOnAttachStateChangeListener(this);
            v.getViewTreeObserver().addOnPreDrawListener(this);
        }

        void drop() {
            if (blur != null) blur.setAlpha(0);
            v.getViewTreeObserver().removeOnPreDrawListener(this);
            v.removeOnAttachStateChangeListener(this);
            panes.remove(v);
        }

        @Override public void onViewAttachedToWindow(View w) { w.getViewTreeObserver().addOnPreDrawListener(this); }

        @Override public void onViewDetachedFromWindow(View w) {
            w.getViewTreeObserver().removeOnPreDrawListener(this);
            // The blur belongs to the window it was made for.
            blur = null;
        }

        /** The blur knows nothing of how faint its card is. */
        @Override public boolean onPreDraw() {
            float a = v.isShown() ? v.getAlpha() * v.getTransitionAlpha() : 0;
            for (ViewParent p = v.getParent(); a > 0 && p instanceof View w; p = w.getParent()) a *= w.getAlpha() * w.getTransitionAlpha();
            if (Math.abs(a - shown) > 0.004f || a == 0 && shown != 0) {
                shown = a;
                v.invalidate();
            }
            return true;
        }

        void under(Canvas c, int radius) throws Throwable {
            float h = (Integer) tall.invoke(v);
            System.arraycopy((float[]) radii.get(v), 0, eight, 0, 8);
            // The row of small icons is as wide as they are.
            float all = v.getWidth(), w = wide.getInt(v) > 0 ? Math.min(all, wide.getInt(v)) : all, from = (Boolean) right.invoke(v) ? all - w : 0;
            under(c, radius, new RectF(from, top.getInt(v), from + w, h - bottom.getInt(v)));
        }

        void hide() { if (blur != null) blur.setAlpha(0); }

        void under(Canvas c, int radius, RectF where) throws Throwable {
            at.set(where);
            float[] r = eight;
            if (at.height() <= 0) return;
            if (blur == null) blur = Glass.glass(x, v, 0, radius);
            Entry.find(blur.getClass(), "setBlurRadius", int.class).invoke(blur, radius);
            Entry.find(blur.getClass(), "setCornerRadius", float.class, float.class, float.class, float.class).invoke(blur, r[0], r[2], r[6], r[4]);
            blur.setAlpha(Math.round(255 * Math.max(0, shown)));
            blur.setBounds(Math.round(at.left), Math.round(at.top), Math.round(at.right), Math.round(at.bottom));
            blur.draw(c);
        }

        void over(Canvas c) {
            float rim = Prefs.number("glass.rim", 0) * v.getResources().getDisplayMetrics().density;
            if (rim <= 0 || at.height() <= 0) return;
            boolean dark = (v.getResources().getConfiguration().uiMode & 0x30) == 0x20;
            line.setStyle(Paint.Style.STROKE);
            line.setStrokeWidth(rim);
            line.setShader(new LinearGradient(0, at.top, 0, at.bottom, dark ? 0x59ffffff : 0xb3ffffff, dark ? 0x1fffffff : 0x4dffffff, Shader.TileMode.CLAMP));
            RectF in = new RectF(at);
            in.inset(rim / 2, rim / 2);
            path.reset();
            path.addRoundRect(in, eight, Path.Direction.CW);
            c.drawPath(path, line);
        }
    }
}
