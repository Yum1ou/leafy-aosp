package org.leafy.hooks;

import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.RuntimeShader;
import android.graphics.Shader;
import android.os.IBinder;
import android.view.Choreographer;
import android.view.Display;
import android.view.SurfaceControl;
import android.view.SurfaceControlViewHost;
import android.view.View;
import android.view.WindowManager;
import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executor;

/**
 * An app's window on its way between its icon and the whole screen, on springs:
 * whoever turns back halfway goes on from there with the speed it had. Android
 * moves windows with ready-made animations that can only jump to their end.
 */
final class Flight {
    private static final int OPEN = 1, CLOSE = 2, FRONT = 3, BACK = 4;

    private final Entry x;
    /** Where the home screen has the icons of apps. */
    private final Map<String, RectF> spots = new ConcurrentHashMap<>();
    private Executor frames, shell;
    private Method changes, mode, leash, task, options, bounds, root, rootLeash, endBounds, flags, activity;
    private Method matrix, corner, finished, behind;
    private java.lang.reflect.Field window, config;
    private Trip now;

    Flight(Entry x) { this.x = x; }

    void install(ClassLoader cl) throws Throwable {
        Class<?> handler = cl.loadClass("com.android.wm.shell.transition.DefaultTransitionHandler");
        Class<?> info = Class.forName("android.window.TransitionInfo"), change = Class.forName("android.window.TransitionInfo$Change");
        Class<?> own = Class.forName("android.window.TransitionInfo$AnimationOptions");
        changes = Entry.find(info, "getChanges");
        root = Entry.find(info, "getRoot", int.class);
        rootLeash = Entry.find(Class.forName("android.window.TransitionInfo$Root"), "getLeash");
        mode = Entry.find(change, "getMode");
        leash = Entry.find(change, "getLeash");
        task = Entry.find(change, "getTaskInfo");
        flags = Entry.find(change, "getFlags");
        options = Entry.find(change, "getAnimationOptions");
        endBounds = Entry.find(change, "getEndAbsBounds");
        bounds = Entry.find(own, "getTransitionBounds");
        config = Entry.field(android.app.TaskInfo.class, "configuration");
        window = Entry.field(android.content.res.Configuration.class, "windowConfiguration");
        activity = Entry.find(window.getType(), "getActivityType");
        Method windowing = Entry.find(window.getType(), "getWindowingMode");
        matrix = Entry.find(SurfaceControl.Transaction.class, "setMatrix", SurfaceControl.class, float.class, float.class, float.class, float.class);
        corner = Entry.find(SurfaceControl.Transaction.class, "setCornerRadius", SurfaceControl.class, float.class);
        behind = Entry.find(SurfaceControl.Transaction.class, "setBackgroundBlurRadius", SurfaceControl.class, int.class);
        finished = Entry.find(cl.loadClass("com.android.wm.shell.transition.Transitions$TransitionFinishCallback"), "onTransitionFinished");
        java.lang.reflect.Field anim = Entry.field(handler, "mAnimExecutor"), main = Entry.field(handler, "mMainExecutor");
        full = windowing;

        x.around(Entry.find(handler, "startAnimation"), c -> {
            boolean[] ours = {false};
            x.quiet(() -> {
                frames = (Executor) anim.get(c.getThisObject());
                shell = (Executor) main.get(c.getThisObject());
                ours[0] = start((IBinder) c.getArg(0), c.getArg(1), (SurfaceControl.Transaction) c.getArg(2), (SurfaceControl.Transaction) c.getArg(3), c.getArg(4));
            });
            return ours[0] ? true : c.proceed();
        });
        x.around(Entry.find(handler, "mergeAnimation"), c -> {
            Trip t = now;
            if (t == null || t.token != c.getArg(4)) return c.proceed();
            boolean[] taken = {false};
            x.quiet(() -> taken[0] = turn(t, c.getArg(1), (SurfaceControl.Transaction) c.getArg(2), (SurfaceControl.Transaction) c.getArg(3), c.getArg(5)));
            // Something else comes: out of its way at once.
            if (!taken[0]) frames.execute(() -> t.end(true));
            return null;
        });
        boolean[] done = {false};
        Prefs.onChange(() -> {
            if (done[0] || Prefs.context == null) return;
            done[0] = true;
            Prefs.context.registerReceiver(new BroadcastReceiver() {
                @Override public void onReceive(Context c, Intent i) { 
                    String at = i.getStringExtra("starts");
                    x.quiet(() -> { if (at != null) starts(at); else learn(i.getStringExtra("spots"), spots); });
                 }
            }, new IntentFilter("org.leafy.home.SPOTS"), "org.leafy.permission.INSIDE", null, Context.RECEIVER_EXPORTED);
        });
    }

    private Method full;

    /** Where the app that was asked for last starts from, be it the list of all apps. */
    private RectF from;
    private long asked;

    private void starts(String at) {
        String[] w = at.split("\t");
        float l = Float.parseFloat(w[1]), t = Float.parseFloat(w[2]);
        asked = android.os.SystemClock.uptimeMillis();
        from = new RectF(l, t, l + Float.parseFloat(w[3]), t + Float.parseFloat(w[4]));
    }

    static void learn(String all, Map<String, RectF> spots) {
        if (all == null) return;
        spots.clear();
        for (String l : all.split("\n")) {
            String[] w = l.split("\t");
            if (w.length < 5) continue;
            float l0 = Float.parseFloat(w[1]), t0 = Float.parseFloat(w[2]);
            RectF r = new RectF(l0, t0, l0 + Float.parseFloat(w[3]), t0 + Float.parseFloat(w[4]));
            spots.put(w[0], r);
            // An app that starts with another of its windows.
            int cut = w[0].indexOf('/');
            if (cut > 0) spots.putIfAbsent(w[0].substring(0, cut), r);
        }
    }

    /** What moves: one app, whole on the screen, and the home screen the other way. */
    private record Pair(Object app, Object home, boolean opens) {}

    private Pair pair(Object info) throws ReflectiveOperationException {
        Object app = null, home = null;
        for (Object c : (List<?>) changes.invoke(info)) {
            Object t = task.invoke(c);
            if (t == null) {
                // The wallpaper comes and goes with the home screen; anything else is not for us.
                if (((int) flags.invoke(c) & 2) != 0) continue;
                return null;
            }
            Object w = window.get(config.get(t));
            int m = (int) mode.invoke(c);
            if (m != OPEN && m != CLOSE && m != FRONT && m != BACK) return null;
            if ((int) activity.invoke(w) == 2) {
                if (home != null) return null;
                home = c;
            } else {
                if (app != null || (int) full.invoke(w) != 1) return null;
                app = c;
            }
        }
        if (app == null || home == null) return null;
        int a = (int) mode.invoke(app), h = (int) mode.invoke(home);
        boolean opens = a == OPEN || a == FRONT;
        return opens == (h == OPEN || h == FRONT) ? null : new Pair(app, home, opens);
    }

    /** Android starts whatever comes unseen, the wallpaper behind the home screen too. */
    private void wall(Object info, SurfaceControl.Transaction t) throws ReflectiveOperationException {
        for (Object c : (List<?>) changes.invoke(info)) {
            if (task.invoke(c) != null) continue;
            SurfaceControl s = (SurfaceControl) leash.invoke(c);
            t.setVisibility(s, true).setAlpha(s, 1);
        }
    }

    private static boolean moves() { return Prefs.on("anim.motion_blur"); }

    private static String style(boolean opens) {
        String open = Prefs.get("anim.open");
        if (open.isEmpty()) open = "reveal";
        String close = Prefs.get("anim.close");
        return opens || close.isEmpty() || close.equals("same") ? open : close;
    }

    private RectF spot(Object change, boolean opens, float w, float h) throws ReflectiveOperationException {
        if (opens) {
            Object o = options.invoke(change);
            if (from != null && android.os.SystemClock.uptimeMillis() - asked < 2000) return new RectF(from);
            Rect b = o == null ? null : (Rect) bounds.invoke(o);
            if (b != null && !b.isEmpty()) return new RectF(b);
        }
        android.app.TaskInfo t = (android.app.TaskInfo) task.invoke(change);
        ComponentName[] names = {t.baseIntent == null ? null : t.baseIntent.getComponent(), t.origActivity, t.baseActivity};
        for (ComponentName n : names) if (n != null && spots.get(n.flattenToString()) != null) return new RectF(spots.get(n.flattenToString()));
        for (ComponentName n : names) if (n != null && spots.get(n.getPackageName()) != null) return new RectF(spots.get(n.getPackageName()));
        return null;
    }

    private boolean start(IBinder token, Object info, SurfaceControl.Transaction first, SurfaceControl.Transaction last, Object done) throws Exception {
        Pair p = pair(info);
        if (p == null || Prefs.context == null || Prefs.off("anim.enabled") || android.animation.ValueAnimator.getDurationScale() == 0) return false;
        if (Prefs.context.getSystemService(android.app.KeyguardManager.class).isKeyguardLocked()) return false;
        Rect whole = (Rect) endBounds.invoke(p.app);
        if (whole.isEmpty()) return false;
        Trip t = new Trip();
        t.token = token;
        t.done = done;
        t.w = whole.width();
        t.h = whole.height();
        t.icon = spot(p.app, p.opens, t.w, t.h);
        if (t.icon == null) {
            // Its icon is not in sight: to the middle, and gone before it is small.
            float s = t.w * .42f;
            t.icon = new RectF((t.w - s) / 2, t.h * .5f - s, (t.w + s) / 2, t.h * .5f + s);
            t.lost = true;
        }
        t.taskId = ((android.app.TaskInfo) task.invoke(p.app)).taskId;
        t.take(p, (SurfaceControl) rootLeash.invoke(root.invoke(info, 0)), last);
        t.set(p.opens, style(p.opens));
        t.k = t.kv = 0;
        t.k = p.opens ? 0 : 1;
        t.cx = p.opens ? t.icon.centerX() : t.w / 2;
        t.cy = p.opens ? t.icon.centerY() : t.h / 2;
        first.setVisibility(t.app, true).setVisibility(t.home, true).setAlpha(t.home, 1);
        first.setLayer(t.app, 900);
        wall(info, first);
        if (t.painted()) {
            // Seen by nobody until its picture is there.
            first.setAlpha(t.app, 1);
            // (A speck in its icon: what lies outside the screen has no picture.)
            if (p.opens) {
                matrix.invoke(first, t.app, .002f, 0f, 0f, .002f);
                first.setPosition(t.app, t.cx, t.cy);
            }
        } else {
            t.place(first);
        }
        now = t;
        // A window has no picture before it is on the screen.
        if (t.painted() && p.opens) first.addTransactionCommittedListener(frames, t::begin);
        else frames.execute(t::begin);
        first.apply();
        return true;
    }

    /** The same app the other way while it still moves. */
    private boolean turn(Trip t, Object info, SurfaceControl.Transaction first, SurfaceControl.Transaction last, Object done) throws Exception {
        Pair p = pair(info);
        if (p == null || t.over || ((android.app.TaskInfo) task.invoke(p.app)).taskId != t.taskId || p.opens == t.opens) return false;
        RectF there = spot(p.app, p.opens, t.w, t.h);
        synchronized (t) {
            if (t.over) return false;
            t.take(p, t.top, last);
            if (there != null) { t.icon = there; t.lost = false; }
            t.turned(p.opens, style(p.opens));
            first.setVisibility(t.app, true).setVisibility(t.home, true).setAlpha(t.home, 1).setLayer(t.app, 900);
            wall(info, first);
            t.place(first);
            t.cover(first);
        }
        first.apply();
        finished.invoke(done, (Object) null);
        return true;
    }

    private final class Trip implements Choreographer.FrameCallback {
        IBinder token;
        Object done;
        SurfaceControl app, home, top;
        float w, h;
        RectF icon;
        int taskId;
        boolean opens, lost, over;
        String style;
        /** 0: the icon, 1: the whole screen; and the middle of the window. Each with its speed. */
        float k, kv, cx, cxv, cy, cyv;
        private float stiff, damp, screen, depth, speed;
        private long last;
        private Picture picture;
        private final RectF at = new RectF(), was = new RectF();

        void take(Pair p, SurfaceControl top, SurfaceControl.Transaction end) throws ReflectiveOperationException {
            app = (SurfaceControl) leash.invoke(p.app);
            home = (SurfaceControl) leash.invoke(p.home);
            this.top = top;
            // Android itself puts these back only where its own animations touch them.
            for (SurfaceControl s : new SurfaceControl[] {app, home}) {
                matrix.invoke(end, s, 1f, 0f, 0f, 1f);
                corner.invoke(end, s, 0f);
                end.setCrop(s, null).setPosition(s, 0, 0).setAlpha(s, 1);
            }
        }

        void set(boolean opens, String style) {
            this.opens = opens;
            this.style = style;
            Display d = Prefs.context.getSystemService(android.hardware.display.DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
            android.view.RoundedCorner c = d.getRoundedCorner(android.view.RoundedCorner.POSITION_TOP_LEFT);
            screen = c == null ? 0 : c.getRadius();
            speed = Math.max(.25f, Prefs.number("anim.speed", 1));
            depth = Prefs.number("anim.depth", .5f);
            float bounce = Math.max(0, Math.min(1, Prefs.number("anim.bounce", .35f)));
            stiff = switch (style) {
                case "bubble" -> 210;
                case "rise" -> 330;
                case "funnel" -> 120;
                case "ribbon", "veil", "flow" -> 150;
                case "dust", "drop" -> 90;
                default -> 270;
            } * speed * speed;
            damp = switch (style) {
                case "funnel", "dust", "fade" -> 1;
                case "veil", "drop", "flow" -> 1 - .15f * bounce;
                default -> 1 - .5f * bounce;
            };
        }

        /** Turned round in the middle: a window that is flown as a picture stays one, in its own way. */
        void turned(boolean opens, String style) {
            set(opens, picture != null || !kind(style).isEmpty() ? this.style : style);
        }

        /** Drawn by a shader from a picture of the window, not by moving the window itself. */
        boolean painted() { return !kind(style).isEmpty() || moves() && !style.equals("none") && !style.equals("fade"); }

        void begin() {
            if (over) return;
            x.quiet(() -> { if (painted()) picture(); });
            Choreographer.getInstance().postFrameCallback(this);
        }

        private void picture() throws Exception {
            Bitmap b = shot(app, (int) w, (int) h);
            if (b == null) {
                // A window that may not be looked at moves by itself.
                if (!kind(style).isEmpty()) set(opens, "reveal");
                return;
            }
            picture = new Picture(this, b);
        }

        @Override
        public void doFrame(long nanos) {
            if (over) return;
            synchronized (this) {
                float dt = last == 0 ? 1 / 120f : Math.min(.034f, (nanos - last) / 1e9f);
                last = nanos;
                step(dt);
                SurfaceControl.Transaction t = new SurfaceControl.Transaction();
                x.quiet(() -> { place(t); cover(t); });
                t.apply();
                if (picture != null) picture.show();
            }
            if (rests()) end(false);
            else Choreographer.getInstance().postFrameCallback(this);
        }

        private void step(float dt) {
            was.set(at);
            kWas = k;
            if (style.equals("none")) { k = opens ? 1 : 0; kv = 0; }
            float to = opens ? 1 : 0, tx = opens ? w / 2 : icon.centerX(), ty = opens ? h / 2 : icon.centerY();
            // The middle goes a little ahead of the size: the way is an arc, not a line.
            float c = 2 * damp * (float) Math.sqrt(stiff), own = stiff * (opens ? 1.25f : 1f), d = 2 * Math.max(.8f, damp) * (float) Math.sqrt(own);
            int n = Math.max(1, Math.round(dt / .002f));
            float s = dt / n;
            for (int i = 0; i < n; i++) {
                kv += (stiff * (to - k) - c * kv) * s;
                k += kv * s;
                cxv += (own * (tx - cx) - d * cxv) * s;
                cx += cxv * s;
                cyv += (own * (ty - cy) - d * cyv) * s;
                cy += cyv * s;
            }
        }

        private float kWas;

        private boolean rests() {
            if (!opens && k < .004f && Math.abs(kv) < 3) return true;
            return Math.abs(k - (opens ? 1 : 0)) < .0015f && Math.abs(kv) < .03f && Math.abs(cx - (opens ? w / 2 : icon.centerX())) < 1 && Math.abs(cy - (opens ? h / 2 : icon.centerY())) < 1;
        }

        /** Where the window is now, into `at`; its corners. */
        private float shape() {
            float p = Math.max(0, k);
            switch (style) {
                case "zoom" -> { float s = .82f + .18f * p; box(w / 2, h / 2, w * s, h * s); return screen + (1 - p) * w * .06f; }
                case "slide" -> { box(w / 2, h / 2 + (1 - p) * h, w, h); return screen; }
                case "fade", "none" -> { box(w / 2, h / 2, w, h); return 0; }
                case "bubble" -> {
                    float bw = icon.width() + (w - icon.width()) * p, a = icon.height() / icon.width();
                    float e = Math.min(1, p * 1.5f);
                    a += (h / w - a) * e * e * (3 - 2 * e);
                    box(cx, cy, bw, bw * a);
                }
                default -> box(cx, cy, icon.width() + (w - icon.width()) * p, icon.height() + (h - icon.height()) * p);
            }
            return Math.min(Math.min(at.width(), at.height()) / 2, icon.width() * .5f + (screen - icon.width() * .5f) * Math.min(1, p * p));
        }

        private void box(float x, float y, float w, float h) { at.set(x - w / 2, y - h / 2, x + w / 2, y + h / 2); }

        private float alpha() {
            if (style.equals("none")) return opens ? 1 : 0;
            if (style.equals("slide")) return 1;
            if (style.equals("fade") || style.equals("zoom")) return Math.max(0, Math.min(1, k));
            float from = lost ? .3f : .02f, to = lost ? .8f : .26f;
            float a = Math.max(0, Math.min(1, (k - from) / (to - from)));
            return a * a * (3 - 2 * a);
        }

        /** The window itself. */
        void place(SurfaceControl.Transaction t) throws ReflectiveOperationException {
            float r = shape();
            if (was.isEmpty()) was.set(at);
            float back = 1 - .16f * depth * Math.max(0, Math.min(1.05f, k));
            matrix.invoke(t, home, back, 0f, 0f, back);
            t.setPosition(home, w * (1 - back) / 2, h * (1 - back) / 2);
            haze(t);
            if (picture != null) return;
            if (style.equals("rise")) {
                // Uncovered rather than blown up: what is in it grows less than its frame.
                float s = .62f + .38f * Math.max(0, Math.min(1, k)), cw = Math.min(w, at.width() / s), ch = Math.min(h, at.height() / s);
                float l = (w - cw) * .5f, u = (h - ch) * .5f;
                t.setCrop(app, new Rect(Math.round(l), Math.round(u), Math.round(l + cw), Math.round(u + ch)));
                matrix.invoke(t, app, s, 0f, 0f, s);
                t.setPosition(app, at.centerX() - w * s / 2, at.centerY() - h * s / 2);
                corner.invoke(t, app, r / s);
            } else {
                float s = Math.max(.01f, at.width() / w), ch = Math.min(h, at.height() / s);
                t.setCrop(app, new Rect(0, 0, Math.round(w), Math.max(1, Math.round(ch))));
                matrix.invoke(t, app, s, 0f, 0f, s);
                t.setPosition(app, at.left, at.top);
                corner.invoke(t, app, r / s);
            }
            t.setAlpha(app, alpha());
        }

        private SurfaceControl haze;

        /** What is behind blurs as the window comes and clears as it goes. */
        private void haze(SurfaceControl.Transaction t) throws ReflectiveOperationException {
            if (Prefs.off("anim.haze") || top == null || over) return;
            if (haze == null) {
                SurfaceControl.Builder b = new SurfaceControl.Builder().setName("Leafy haze");
                Entry.find(SurfaceControl.Builder.class, "setEffectLayer").invoke(b);
                haze = b.setParent(top).build();
                t.setLayer(haze, 899).setVisibility(haze, true).setAlpha(haze, 1).setCrop(haze, new Rect(0, 0, (int) w, (int) h));
            }
            float p = Math.max(0, Math.min(1, k)), dp = Prefs.context.getResources().getDisplayMetrics().density;
            behind.invoke(t, haze, Math.round(p * (2 - p) * Prefs.number("glass.blur", 24) * dp));
        }

        /** Its picture, once drawn, is seen instead of it. */
        void cover(SurfaceControl.Transaction t) {
            if (picture == null) return;
            picture.tell(at, was, shape(), alpha(), k, kWas, icon, opens);
            t.reparent(picture.surface, top).setLayer(picture.surface, 901).setVisibility(picture.surface, true);
            if (picture.seen) t.setAlpha(app, 0);
        }

        synchronized void end(boolean hurry) {
            if (over) return;
            over = true;
            Picture was = picture;
            SurfaceControl.Transaction t = new SurfaceControl.Transaction();
            x.quiet(() -> {
                matrix.invoke(t, app, 1f, 0f, 0f, 1f);
                corner.invoke(t, app, 0f);
                t.setCrop(app, null).setPosition(app, 0, 0).setAlpha(app, opens ? 1 : 0);
                if (haze != null) t.reparent(haze, null);
            });
            t.apply();
            if (now == this) now = null;
            shell.execute(() -> x.quiet(() -> finished.invoke(done, (Object) null)));
            if (was != null) new android.os.Handler(android.os.Looper.myLooper()).postDelayed(was::drop, hurry ? 0 : 40);
        }
    }

    /** A picture of a window; nothing when it does not want to be seen. */
    private static Bitmap shot(SurfaceControl s, int w, int h) throws ReflectiveOperationException {
        Class<?> c;
        try {
            c = Class.forName("android.window.ScreenCaptureInternal");
        } catch (ClassNotFoundException e) {
            c = Class.forName("android.window.ScreenCapture");
        }
        Object b = Entry.find(c, "captureLayers", SurfaceControl.class, Rect.class, float.class).invoke(null, s, new Rect(0, 0, w, h), 1f);
        if (b == null || (boolean) Entry.find(b.getClass(), "containsSecureLayers").invoke(b)) return null;
        return (Bitmap) Entry.find(b.getClass(), "asBitmap").invoke(b);
    }

    /** The part of the shader a style needs; empty: a plain rectangle. */
    private static String kind(String style) {
        return switch (style) {
            // Drawn into the icon as through a neck.
            case "funnel" -> neck("1.0", "0.0");
            case "ribbon" -> neck("0.72", "0.5");
            case "veil" -> neck("0.4", "0.25");
            case "flow" -> neck("0.55", "1.0");
            case "dust" -> """
                half4 at(float2 q, float p, float4 r, float rad) {
                    float2 cell = floor(q / grain);
                    float n = fract(sin(dot(cell, float2(12.9898, 78.233))) * 43758.5453);
                    float2 to = icon.xy + icon.zw * .5 - q;
                    float far = length(to) / length(size);
                    float t = clamp((1. - p) * 1.9 - n * .35 - (.55 - far) * .55, 0., 1.);
                    float2 away = normalize(to + .001) * t * t * size.x * .35 + (float2(n, fract(n * 7.3)) - .5) * t * size.x * .22;
                    float2 u = q - away;
                    float in1 = step(0., u.x) * step(0., u.y) * step(u.x, size.x) * step(u.y, size.y);
                    return img.eval(u) * in1 * (1. - smoothstep(.45, 1., t));
                }
                """;
            case "drop" -> """
                half4 at(float2 q, float p, float4 r, float rad) {
                    float2 to = q - icon.xy - icon.zw * .5;
                    float d = length(to), edge = p * length(size) * 1.08, wide = size.x * .16;
                    float near = clamp(1. - abs(d - edge) / wide, 0., 1.) * clamp((1. - p) * 5., 0., 1.);
                    float2 u = q - normalize(to + .001) * near * near * sin((d - edge) / wide * 5.) * wide * .5;
                    return img.eval(clamp(u, float2(0), size)) * smoothstep(edge, edge - 3., d) * (1. + .25 * near * near);
                }
                """;
            default -> "";
        };
    }

    /** `bend`: how much its sides narrow before it moves; `round`: how round it gets. */
    private static String neck(String bend, String round) {
        return "const float bend = " + bend + "; const float soft = " + round + ";" + """
            half4 at(float2 q, float p, float4 r, float rad) {
                float o = clamp(1. - p, 0., 1.);
                float2 c = icon.xy + icon.zw * .5;
                // Above and below the icon: each half runs towards it.
                float down = step(q.y, c.y);
                float reach = max(mix(size.y - c.y, c.y, down), 1.);
                float away = clamp(abs(q.y - c.y) / reach, 0., 1.);
                float narrow = smoothstep(0., 1., clamp(2. * o * bend * (1. - away) + max(0., 2. * o - 1.) + o * (1. - bend) * .9, 0., 1.));
                float run = smoothstep(.18, 1., o);
                float top = mix(0., icon.y, run), bottom = mix(size.y, icon.y + icon.w, run * run * (3. - 2. * run));
                float left = mix(0., icon.x, narrow), right = mix(size.x, icon.x + icon.z, narrow);
                float2 u = float2((q.x - left) / max(right - left, 1.), (q.y - top) / max(bottom - top, 1.));
                float2 half1 = float2(right - left, bottom - top) * .5;
                float k = min(min(half1.x, half1.y), size.x * .5 * o * soft + 1.);
                float2 e = abs(q - float2(left + right, top + bottom) * .5) - half1 + k;
                float mask = clamp(.5 - (length(max(e, 0.)) + min(max(e.x, e.y), 0.) - k), 0., 1.);
                return img.eval(clamp(u, 0., 1.) * size) * mask * smoothstep(1., .93, o);
            }
            """;
    }

    private static final String PLAIN = """
        half4 at(float2 q, float p, float4 r, float rad) {
            float2 half1 = r.zw * .5;
            float2 e = abs(q - r.xy - half1) - half1 + rad;
            float mask = clamp(.5 - (length(max(e, 0.)) + min(max(e.x, e.y), 0.) - rad), 0., 1.);
            return img.eval((q - r.xy) * size.x / r.z) * mask;
        }
        """;

    /** The window's picture on a surface of its own, drawn anew every frame. */
    private static final class Picture extends View {
        final SurfaceControl surface;
        volatile boolean seen;
        private final SurfaceControlViewHost host;
        private final RuntimeShader shader;
        private final Paint paint = new Paint();
        private boolean asked;

        Picture(Trip t, Bitmap b) throws ReflectiveOperationException {
            super(Prefs.context);
            float blur = moves() ? Prefs.number("anim.blur", .5f) : 0;
            int n = blur <= .01f ? 1 : Math.max(2, Math.min(24, Math.round(Prefs.number("anim.blur_quality", 10))));
            this.blur = blur;
            String kind = kind(t.style);
            // Several moments between the last frame and this one, laid over each other.
            shader = new RuntimeShader("""
                uniform shader img;
                uniform float2 size;
                uniform float4 icon;
                uniform float4 now;
                uniform float4 was;
                uniform float rad;
                uniform float p;
                uniform float pwas;
                uniform float alpha;
                uniform float grain;
                """ + (kind.isEmpty() ? PLAIN : kind) + """
                half4 main(float2 q) {
                    half4 sum = half4(0);
                    float jit = fract(sin(dot(q, float2(12.9898, 78.233))) * 43758.5453);
                    for (int i = 0; i < COUNT; i++) {
                        float t = COUNT == 1 ? 0. : (float(i) + jit) / float(COUNT);
                        sum += at(q, mix(p, pwas, t), mix(now, was, t), rad);
                    }
                    return sum * half(alpha / float(COUNT));
                }
                """.replace("COUNT", String.valueOf(n)));
            BitmapShader img = new BitmapShader(b, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            img.setFilterMode(BitmapShader.FILTER_MODE_LINEAR);
            shader.setInputShader("img", img);
            shader.setFloatUniform("size", t.w, t.h);
            shader.setFloatUniform("grain", 2.5f * getResources().getDisplayMetrics().density);
            whole = !kind.isEmpty();
            Display d = Prefs.context.getSystemService(android.hardware.display.DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
            host = new SurfaceControlViewHost(Prefs.context.createDisplayContext(d), d, (IBinder) null);
            WindowManager.LayoutParams p = new WindowManager.LayoutParams((int) t.w, (int) t.h, WindowManager.LayoutParams.TYPE_APPLICATION,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, android.graphics.PixelFormat.TRANSLUCENT);
            Entry.find(SurfaceControlViewHost.class, "setView", View.class, WindowManager.LayoutParams.class).invoke(host, this, p);
            surface = (SurfaceControl) Entry.find(SurfaceControlViewHost.SurfacePackage.class, "getSurfaceControl").invoke(host.getSurfacePackage());
        }

        private final float blur;
        private final boolean whole;
        private float a;

        void tell(RectF now, RectF was, float radius, float alpha, float k, float kWas, RectF icon, boolean opens) {
            // How long the shutter stays open: up to two frames.
            float s = blur * 2;
            shader.setFloatUniform("icon", icon.left, icon.top, icon.width(), icon.height());
            shader.setFloatUniform("now", now.left, now.top, now.width(), now.height());
            shader.setFloatUniform("was", now.left + (was.left - now.left) * s, now.top + (was.top - now.top) * s, now.width() + (was.width() - now.width()) * s, now.height() + (was.height() - now.height()) * s);
            shader.setFloatUniform("rad", radius);
            shader.setFloatUniform("p", k);
            shader.setFloatUniform("pwas", k + (kWas - k) * s);
            shader.setFloatUniform("alpha", a = whole ? 1 : alpha);
        }

        void show() {
            invalidate();
            if (asked) return;
            asked = true;
            getViewTreeObserver().registerFrameCommitCallback(() -> seen = true);
        }

        @Override
        protected void onDraw(Canvas c) {
            paint.setShader(shader);
            c.drawPaint(paint);
        }

        void drop() {
            host.release();
            new SurfaceControl.Transaction().reparent(surface, null).apply();
            surface.release();
        }
    }
}
