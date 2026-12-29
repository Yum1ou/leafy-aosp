package org.leafy.hooks;

import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;
import java.lang.reflect.Field;

/** Launcher3 (Trebuchet is built on it). */
final class Home {
    private final Entry x;
    private final ClassLoader cl;
    private String made = "";

    Home(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    /** A widget reaches from the top of the icons beside it to their bottom, not to the end of their names. */
    private void level() throws Throwable {
        Class<?> c = cl.loadClass("com.android.launcher3.deviceprofile.WorkspaceProfile"), info = cl.loadClass("com.android.launcher3.widget.LauncherAppWidgetProviderInfo");
        java.lang.reflect.Method cell = Entry.find(c, "getCellSize"), content = Entry.find(c, "getCellHeightPx"), above = Entry.find(c, "getCellYPaddingPx"), icon = Entry.find(c, "getIconSizePx");
        // How many cells a widget asks for stays as the app wants it.
        ThreadLocal<Boolean> counting = new ThreadLocal<>();
        for (var m : info.getDeclaredMethods()) if (m.getName().equals("initSpans")) {
            x.deoptimize(m);
            x.around(m, k -> {
                counting.set(true);
                try {
                    return k.proceed();
                } finally {
                    counting.remove();
                }
            });
        }
        for (String[] m : new String[][] {{"ShortcutAndWidgetContainer", "measureChild"}, {"ShortcutAndWidgetContainer", "setupLp"}, {"Workspace", "getFinalPositionForDropAnimation"}, {"widget.util.WidgetSizes", "getWidgetSizePx"}})
            for (var k : cl.loadClass("com.android.launcher3." + m[0]).getDeclaredMethods()) if (k.getName().equals(m[1])) x.deoptimize(k);
        x.around(Entry.find(c, "getWidgetPadding"), k -> {
            android.graphics.Rect was = (android.graphics.Rect) k.proceed();
            if (was == null || counting.get() != null) return was;
            Object p = k.getThisObject();
            int high = ((android.graphics.Point) cell.invoke(p)).y, size = (Integer) icon.invoke(p), top = (Integer) above.invoke(p);
            if (top < 0) top = Math.max(0, (high - (Integer) content.invoke(p)) / 2);
            return size <= 0 || high < top + size ? was : new android.graphics.Rect(was.left, top, was.right, high - top - size);
        });
    }

    /** The values it starts with; at boot it may be quicker than they are. */
    void started() { made = state(); }

    /** What is only read when the home screen starts. */
    private static String state() {
        StringBuilder s = new StringBuilder();
        for (String k : new String[] {"home.labels", "home.drawer_labels", "handle.width", "handle.height", "handle.lift", "handle.color"}) s.append(Prefs.get(k)).append('|');
        return s.toString();
    }

    void install() {
        x.part("labels", () -> {
            Class<?> icon = cl.loadClass("com.android.launcher3.BubbleTextView");
            Field display = Entry.field(icon, "mDisplay");
            for (java.lang.reflect.Method m : icon.getDeclaredMethods()) {
                if (!m.getName().equals("applyLabel")) continue;
                x.after(m, (self, a, r) -> {
                    // 0: the home screen, 1: the drawer.
                    int d = display.getInt(self);
                    if (d == 0 && Prefs.off("home.labels") || d == 1 && Prefs.off("home.drawer_labels")) ((TextView) self).setText("");
                });
            }
            x.around(Entry.find(cl.loadClass("com.android.launcher3.folder.FolderIcon"), "setTextVisible", boolean.class),
                c -> Prefs.off("home.labels") ? c.proceed(new Object[] {false}) : c.proceed());
        });
        x.part("recent apps", new Recent(x, cl)::install);
        x.part("glass behind recent apps", this::scrim);
        x.part("handle", this::handle);
        x.part("widgets level with icons", this::level);
        x.part("landing in the icon", this::land);
        // Every icon is made anew: the home screen starts again, unseen behind Settings.
        Prefs.onChange(() -> {
            if (!made.equals(state())) android.os.Process.killProcess(android.os.Process.myPid());
        });
    }

    private android.view.SurfaceControl mist;
    private int fog;

    /** What is behind the cards: the wallpaper through Leafy's glass, not one flat colour. */
    private void scrim() throws Throwable {
        Class<?> scrim = cl.loadClass("com.android.launcher3.views.ScrimView"), cards = cl.loadClass("com.android.quickstep.views.RecentsView");
        // Too short to keep a call of its own in there.
        x.deoptimize(Entry.find(scrim, "setScrimColors"));
        Class<?> way = Entry.field(cl.loadClass("com.android.launcher3.LauncherAnimUtils"), "SCRIM_COLORS").get(null).getClass();
        for (java.lang.reflect.Method m : way.getDeclaredMethods()) if (m.getName().equals("set")) x.deoptimize(m);
        // The app's own surface goes: the layer needs another to stand under.
        x.after(Entry.find(cards, "onRecentsAnimationComplete"), (self, b, r) -> { if (fog > 0) fog(((View) self).getRootView(), cards, fog); });
        x.after(Entry.find(scrim, "setBackgroundColor", int.class), (self, a, r) -> {
            View v = (View) self;
            int color = (int) a[0], full = color >>> 24;
            float blur = Prefs.number("glass.blur", 24) * v.getResources().getDisplayMetrics().density, cover = Prefs.number("glass.window_opacity", .72f);
            boolean glass = blur >= 1 && cover < 1;
            // Comes and goes with the colour, under the finger too.
            fog(v.getRootView(), cards, glass ? Math.round(blur * full / 255f) : 0);
            if (glass && v.getBackground() instanceof android.graphics.drawable.ColorDrawable d) d.setColor(color & 0xffffff | Math.round(full * cover) << 24);
        });
    }

    /** A layer that blurs, right under the app being let go of: that one stays sharp. */
    private void fog(View root, Class<?> cards, int blur) throws Throwable {
        Object own = Entry.find(View.class, "getViewRootImpl").invoke(root);
        android.view.SurfaceControl window = own == null ? null : (android.view.SurfaceControl) Entry.find(own.getClass(), "getSurfaceControl").invoke(own);
        if (window == null || !window.isValid() || blur == 0 && fog == 0) return;
        try (var t = new android.view.SurfaceControl.Transaction()) {
            if (mist == null) mist = new android.view.SurfaceControl.Builder().setName("Leafy behind recent apps").build();
            // Each time: the window gets another surface whenever it was hidden.
            t.reparent(mist, window);
            android.view.SurfaceControl over = leash(root, cards);
            if (over == null) t.setLayer(mist, -1);
            else Entry.find(t.getClass(), "setRelativeLayer", android.view.SurfaceControl.class, android.view.SurfaceControl.class, int.class).invoke(t, mist, over, -1);
            Entry.find(t.getClass(), "setBackgroundBlurRadius", android.view.SurfaceControl.class, int.class).invoke(t, mist, blur);
            t.setVisibility(mist, blur > 0).apply();
        }
        fog = blur;
    }

    private static View first(View v, Class<?> of) {
        if (of.isInstance(v)) return v;
        if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) {
            View f = first(g.getChildAt(i), of);
            if (f != null) return f;
        }
        return null;
    }

    private static android.view.SurfaceControl leash(View root, Class<?> cards) {
        try {
            View in = first(root, cards);
            // One from before is still valid, but no longer on the screen.
            if (in == null || Entry.field(cards, "mRecentsAnimationController").get(in) == null) return null;
            Object[] all = (Object[]) Entry.field(cards, "mRemoteTargetHandles").get(in);
            if (all == null || all.length == 0) return null;
            Object how = Entry.find(all[0].getClass(), "getTransformParams").invoke(all[0]);
            Object set = Entry.find(how.getClass(), "getTargetSet").invoke(how);
            Object[] apps = set == null ? null : (Object[]) Entry.field(set.getClass(), "apps").get(set);
            if (apps == null || apps.length == 0) return null;
            var s = (android.view.SurfaceControl) Entry.field(apps[0].getClass(), "leash").get(apps[0]);
            return s != null && s.isValid() ? s : null;
        } catch (ReflectiveOperationException | RuntimeException e) {
            return null;
        }
    }

    private final java.util.Map<String, android.graphics.RectF> spots = new java.util.concurrent.ConcurrentHashMap<>();
    private final java.util.Set<Object> landing = java.util.Collections.newSetFromMap(new java.util.WeakHashMap<>());

    /** The window let go by the gesture flies into its icon on Leafy's home screen, known beforehand. */
    private void land() throws Throwable {
        Class<?> handler = cl.loadClass("com.android.quickstep.FallbackSwipeHandler");
        Field rect = Entry.field(cl.loadClass("com.android.quickstep.FallbackSwipeHandler$FallbackHomeAnimationFactory"), "mTargetRect");
        x.before(Entry.find(handler, "startHomeIntent"), (self, a, none) -> {
            ComponentName app = null;
            for (Object o : a) {
                if (o == null) continue;
                if (o.getClass().getName().endsWith(".RemoteAnimationTarget")) {
                    android.app.TaskInfo t = (android.app.TaskInfo) Entry.field(o.getClass(), "taskInfo").get(o);
                    if (t != null) app = t.baseIntent != null && t.baseIntent.getComponent() != null ? t.baseIntent.getComponent() : t.baseActivity;
                } else if (o instanceof View) {
                    Object t = Entry.find(o.getClass(), "getFirstTask").invoke(o);
                    if (t != null) {
                        Object key = Entry.field(t.getClass(), "key").get(t);
                        app = (ComponentName) Entry.find(key.getClass(), "getComponent").invoke(key);
                    }
                }
            }
            if (app == null || a[0] == null) return;
            android.graphics.RectF r = spots.get(app.flattenToString());
            if (r == null) r = spots.get(app.getPackageName());
            if (r == null) return;
            ((android.graphics.RectF) rect.get(a[0])).set(r);
            landing.add(a[0]);
        });
        x.around(Entry.find(cl.loadClass("com.android.quickstep.SwipeUpAnimationLogic$HomeAnimationFactory"), "getWindowAlpha", float.class), c -> {
            if (!landing.contains(c.getThisObject())) return c.proceed();
            float p = (float) c.getArg(0);
            return p < .72f ? 1f : Math.max(0, 1 - (p - .72f) / .26f);
        });
        boolean[] done = {false};
        Prefs.onChange(() -> {
            if (done[0] || Prefs.context == null) return;
            done[0] = true;
            Prefs.context.registerReceiver(new BroadcastReceiver() {
                @Override public void onReceive(Context c, Intent i) { x.quiet(() -> Flight.learn(i.getStringExtra("spots"), spots)); }
            }, new IntentFilter("org.leafy.home.SPOTS"), "org.leafy.permission.INSIDE", null, Context.RECEIVER_EXPORTED);
        });
    }

    private View bar;

    /** Newer Androids give the gesture handle to the home screen's task bar. */
    private void handle() throws Throwable {
        Class<?> c = cl.loadClass("com.android.launcher3.taskbar.StashedHandleViewController");
        Class<?> view = cl.loadClass("com.android.launcher3.taskbar.StashedHandleView");
        Field own = Entry.field(c, "mStashedHandleView"), height = Entry.field(c, "mStashedHandleHeight"), radius = Entry.field(c, "mStashedHandleRadius");
        Field light = Entry.field(view, "mStashedHandleLightColor"), dark = Entry.field(view, "mStashedHandleDarkColor");
        Field width = Entry.field(c, "mStashedHandleWidth"), region = Entry.field(view, "mIsRegionDark");
        var paint = Entry.find(view, "updateHandleColor", boolean.class, boolean.class);
        // Read in there, by a method too short to be hooked.
        x.after(Entry.find(c, "init"), (self, a, r) -> {
            View v = (View) own.get(self);
            width.setInt(self, Math.round(Prefs.number("handle.width", 108) * v.getResources().getDisplayMetrics().density));
            Object was = region.get(v);
            region.set(v, null);
            paint.invoke(v, Boolean.TRUE.equals(was), false);
            if (v.getLayoutParams() instanceof ViewGroup.MarginLayoutParams p) p.bottomMargin = Math.round(2 * Prefs.number("handle.lift", 0) * v.getResources().getDisplayMetrics().density);
            v.requestLayout();
        });
        for (var k : c.getDeclaredConstructors()) {
            x.after(k, (self, a, r) -> {
                View v = (View) own.get(self);
                int h = Math.round(Prefs.number("handle.height", 4) * v.getResources().getDisplayMetrics().density);
                height.setInt(self, h);
                radius.setFloat(self, h / 2f);
                if (Prefs.get("handle.color").equals("accent")) {
                    light.setInt(v, v.getContext().getColor(android.R.color.system_accent1_200));
                    dark.setInt(v, v.getContext().getColor(android.R.color.system_accent1_600));
                }
                bar = v;
                watch(v.getContext());
                show();
            });
        }
        Prefs.onChange(this::show);
    }

    private void show() {
        if (bar == null) return;
        boolean locked = Prefs.off("handle.lock") && bar.getContext().getSystemService(KeyguardManager.class).isKeyguardLocked();
        bar.setTransitionAlpha(Prefs.off("handle.show") || locked ? 0f : 1f);
    }

    private boolean watched;
    private int step;

    private void watch(Context c) {
        if (watched) return;
        watched = true;
        IntentFilter f = new IntentFilter(Intent.ACTION_TIME_TICK);
        f.addAction(Intent.ACTION_SCREEN_ON);
        f.addAction(Intent.ACTION_SCREEN_OFF);
        f.addAction(Intent.ACTION_USER_PRESENT);
        c.getApplicationContext().registerReceiver(new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) {
                show();
                if (i.getAction().equals(Intent.ACTION_TIME_TICK) && bar != null) {
                    step = Prefs.on("bar.burn_in") ? step + 1 : 0;
                    bar.setTranslationX(step == 0 ? 0 : 2 * (Math.abs(step % 12 - 6) - 3));
                }
            }
        }, f, Context.RECEIVER_NOT_EXPORTED);
    }
}
