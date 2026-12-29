package org.leafy.hooks;

import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.res.Resources;
import android.graphics.Canvas;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.hardware.camera2.CameraManager;
import android.media.AudioManager;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Set;
import java.util.WeakHashMap;

/** Status bar, gesture handle, lock screen, quick settings. */
final class SystemUi {
    private final Entry x;
    private final ClassLoader cl;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Set<ViewGroup> bars = weak();
    private final Set<View> handles = weak();
    private final Set<View> lockBars = weak();
    private final Set<Object> blurs = weak();

    SystemUi(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    private static <T> Set<T> weak() { return Collections.newSetFromMap(new WeakHashMap<>()); }

    private static final java.util.concurrent.ConcurrentHashMap<String, Integer> IDS = new java.util.concurrent.ConcurrentHashMap<>();

    /** Looked up once: some of it is asked for before every frame. */
    static int id(View v, String name) { return IDS.computeIfAbsent(name, n -> v.getResources().getIdentifier(n, "id", "com.android.systemui")); }

    /** Android orders another frame even for the place a view already has: said from within a frame, that never ends. */
    private static void shift(View v, android.graphics.Matrix m) {
        android.graphics.Matrix was = v.getAnimationMatrix();
        if (was == null || was.isIdentity() ? m == null || m.isIdentity() : was.equals(m)) return;
        v.setAnimationMatrix(m);
    }

    private static float dp(View v, float n) { return n * v.getResources().getDisplayMetrics().density; }

    /** Hidden, whatever its owner does with its visibility and alpha. */
    private static void veil(View v, boolean hidden) { v.setTransitionAlpha(hidden ? 0f : 1f); }

    void install() {
        x.part("blur", this::blur);
        x.part("status bar", this::bar);
        x.part("notification icons", this::icons);
        x.part("5G", this::net);
        x.part("hold the lock screen", this::hold);
        x.part("handle", this::handle);
        x.part("room of the handle", this::handleRoom);
        x.part("going back", () -> new Back(x).install(cl));
        x.part("lock screen bar", this::lockBar);
        x.part("PIN pad", this::pinPad);
        x.part("quick settings", this::grid);
        x.part("colours of the rest", () -> {
            Overlays o = new Overlays(x);
            Runnable again = () -> x.quiet(() -> o.refresh(Prefs.context));
            Prefs.onChange(again);
            x.after(Entry.find(cl.loadClass("com.android.systemui.statusbar.phone.ConfigurationControllerImpl"), "onConfigurationChanged"), (self, a, r) -> { if (Prefs.context != null) again.run(); });
        });
        x.part("always-on display", (aod = new Aod(x, cl))::install);
        x.part("always-on hours", new Shine(x, cl)::install);
        x.part("lock look", this::lockLook);
        x.part("lock media", this::lockMedia);
        x.part("finger and PIN", (second = new Second(x, cl))::install);
        x.part("grid", this::dark);
        x.part("charging", this::charging);
        x.part("Pixel's clock", this::flex);
        x.part("from the home screen", this::fromHome);
        x.part("volume", this::volume);
        x.part("power", this::power);
        Glass glass = new Glass(x);
        glass.install();
        panes = new Notes(x);
        x.part("notifications", () -> panes.install(cl));
        x.part("private notifications", () -> { veil = new Veil(x); veil.started(); veil.install(cl); });
        x.part("windows in flight", () -> new Flight(x).install(cl));
        x.part("codes for the keyboard", () -> panes.codes(cl));
        x.part("trembling calls", () -> panes.calls(cl));
        x.part("player of glass", () -> panes.player(cl));
        x.part("colours", () -> new Hues(x, cl).install());
        x.part("toasts", () -> glass.toasts(cl));
        x.part("who is it", () -> glass.who(cl));
        x.part("buttons", () -> {
            Runnable[] ear = new Runnable[1];
            ear[0] = () -> {
                if (acts || Prefs.context == null) return;
                acts = true;
                Prefs.context.registerReceiver(new android.content.BroadcastReceiver() {
                    @Override public void onReceive(Context c, Intent i) { x.quiet(() -> act(i.getStringExtra("what"))); }
                }, new android.content.IntentFilter("org.leafy.ACT"), "android.permission.STATUS_BAR_SERVICE", null, Context.RECEIVER_EXPORTED);
            };
            Prefs.onChange(ear[0]);
        });
        x.part("what goes on", () -> Prefs.onChange(() -> x.quiet(() -> {
            if (live == null && (Prefs.on("bar.live") || Prefs.on("lock.live"))) live = new Live(x, Prefs.context, panes, () -> shade != null && shade.shown(), () -> { for (ViewGroup b : bars) if (b.isAttachedToWindow()) return b; return null; });
            if (live != null) live.look();
        })));
        x.part("Glyph", () -> Prefs.onChange(() -> {
            // Only where there are such lights.
            if (lamps == null && Prefs.context != null) quietly(this::lights);
        }));
        x.part("panel", this::panel);
        Prefs.onChange(() -> x.quiet(() -> {
            if (sound == null) sound = new Sound(Prefs.context);
            if (loud != null) loud.apps = sound;
            sound.settings();
        }));
        Prefs.onChange(new Runnable() {
            private boolean ready;
            @Override public void run() {
                if (!ready) {
                    ready = true;
                    x.quiet(SystemUi.this::events);
                }
                shake();
                x.quiet(SystemUi.this::around);
            }
        });
    }

    private void blur() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.BlurUtils");
        Field max = Entry.field(c, "maxBlurRadius");
        Runnable apply = () -> blurs.forEach(b -> x.quiet(() ->
            max.setFloat(b, Prefs.number("glass.blur", 24) * Resources.getSystem().getDisplayMetrics().density)));
        for (var k : c.getDeclaredConstructors()) x.after(k, (self, a, r) -> { blurs.add(self); apply.run(); });
        Prefs.onChange(apply);
    }

    // Status bar

    private void bar() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.phone.PhoneStatusBarView");
        x.after(Entry.find(c, "onFinishInflate"), (self, a, r) -> {
            bars.add((ViewGroup) self);
            arrange((ViewGroup) self);
        });
        x.after(Entry.find(c, "onAttachedToWindow"), (self, a, r) -> main.post(() -> arrange((ViewGroup) self)));
        Prefs.onChange(() -> bars.forEach(this::arrange));
        // The colour under the clock changes with what is behind the bar; the
        // battery's text follows.
        x.after(Entry.find(TextView.class, "setTextColor", int.class), (self, a, r) -> {
            View v = (View) self;
            if (v.getTag() == BATTERY || !v.getClass().getName().endsWith("policy.Clock")) return;
            for (ViewGroup b : bars) {
                TextView t = b.findViewWithTag(BATTERY);
                if (t != null && b.findViewById(id(b, "clock")) == v) t.setTextColor((int) a[0]);
            }
        });
    }

    private static final Object BATTERY = "leafy-battery";
    private int level = -1;

    /** Android has a second clock of its own, only Google's phones offer it. */
    private void flex() {
        Prefs.onChange(() -> x.quiet(() -> {
            var r = Prefs.context.getContentResolver();
            String key = "lock_screen_custom_clock_face", ours = "{\"clockId\":\"DIGITAL_CLOCK_FLEX\"}", now = android.provider.Settings.Secure.getString(r, key), style = Prefs.get("lock.clock");
            boolean flex = now != null && now.contains("DIGITAL_CLOCK_FLEX");
            if (style.equals("phone_flex") && !flex) android.provider.Settings.Secure.putString(r, key, ours);
            else if (ours.equals(now) && !style.isEmpty() && !style.equals("phone_flex")) android.provider.Settings.Secure.putString(r, key, null);
        }));
    }

    /** Beside the percents while it charges: watts, degrees, volts. */
    private void charging() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.KeyguardIndicationController");
        x.around(Entry.find(c, "computePowerIndication"), k -> {
            Object said = k.proceed();
            if (!(said instanceof String s) || s.isEmpty() || Prefs.off("lock.charge_info")) return said;
            String more = watts();
            return more.isEmpty() ? s : s + "\n" + more;
        });
        java.lang.reflect.Method again = Entry.find(c, "updateDeviceEntryIndication", boolean.class);
        for (var n : c.getDeclaredConstructors()) x.after(n, (self, a, r) -> {
            // The current changes much more often than Android tells of it.
            Handler h = new Handler(android.os.Looper.getMainLooper());
            h.postDelayed(new Runnable() {
                @Override public void run() {
                    boolean on = Prefs.context != null && awake && !Prefs.off("lock.charge_info") && Prefs.context.getSystemService(KeyguardManager.class).isKeyguardLocked()
                        && Prefs.context.getSystemService(android.os.BatteryManager.class).isCharging();
                    if (on) x.quiet(() -> again.invoke(self, false));
                    h.postDelayed(this, on ? 3000 : 10_000);
                }
            }, 10_000);
        });
    }

    private static String watts() {
        Intent b = Prefs.context.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (b == null || b.getIntExtra("plugged", 0) == 0) return "";
        java.util.Locale l = Prefs.context.getResources().getConfiguration().getLocales().get(0);
        float volts = b.getIntExtra("voltage", 0) / 1000f, warm = b.getIntExtra("temperature", 0) / 10f;
        // Some phones tell volts themselves.
        if (volts > 0 && volts < .1f) volts *= 1000;
        float now = Math.abs(Prefs.context.getSystemService(android.os.BatteryManager.class).getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CURRENT_NOW));
        // It should be microamperes; some makers count in thousandths.
        float amps = now == Integer.MIN_VALUE || now > 3e7f ? 0 : now < 20_000 ? now / 1000 : now / 1e6f;
        java.util.List<String> all = new java.util.ArrayList<>();
        if (amps * volts > .05f) all.add(String.format(l, "%.1f W", amps * volts));
        if (warm != 0) all.add(String.format(l, "%.0f°C", warm));
        if (volts > 0) all.add(String.format(l, "%.2f V", volts));
        return String.join(" · ", all);
    }

    private boolean larger;

    /** A larger clock is on the home screen; somebody tapped it twice. */
    private void fromHome() {
        Runnable listen = new Runnable() {
            private boolean done;
            @Override public void run() {
                if (done) return;
                done = true;
                IntentFilter f = new IntentFilter("org.leafy.home.CLOCK");
                f.addAction("org.leafy.home.SLEEP");
                Prefs.context.registerReceiver(new BroadcastReceiver() {
                    @Override public void onReceive(Context c, Intent i) {
                        if (i.getAction().endsWith("SLEEP")) { sleep(); return; }
                        larger = i.getBooleanExtra("seen", false);
                        bars.forEach(b -> x.quiet(() -> fade(b.findViewById(id(b, "clock")))));
                    }
                }, f, "org.leafy.permission.INSIDE", null, Context.RECEIVER_EXPORTED);
            }
        };
        Prefs.onChange(listen);
    }

    private void fade(View clock) {
        if (clock == null) return;
        float to = larger && Prefs.on("bar.clock_once") ? 0 : 1, from = clock.getTransitionAlpha();
        if (clock.getTag(id(clock, "clock")) instanceof android.animation.ValueAnimator old) old.cancel();
        if (from == to) return;
        var a = android.animation.ValueAnimator.ofFloat(from, to).setDuration(220);
        a.addUpdateListener(v -> { clock.setTransitionAlpha((float) v.getAnimatedValue()); if (live != null) live.follow(); });
        clock.setTag(id(clock, "clock"), a);
        a.start();
    }

    private void sleep() {
        x.quiet(() -> {
            Object p = Prefs.context.getSystemService(android.os.PowerManager.class);
            Entry.find(p.getClass(), "goToSleep", long.class).invoke(p, SystemClock.uptimeMillis());
        });
    }

    /** Two quick taps at one place. */
    private final class Twice {
        private long down, up;
        private float x0, y0, x1, y1;

        boolean is(android.view.MotionEvent e, float near) {
            switch (e.getActionMasked()) {
                case android.view.MotionEvent.ACTION_DOWN -> { down = e.getEventTime(); x0 = e.getX(); y0 = e.getY(); }
                case android.view.MotionEvent.ACTION_UP -> {
                    boolean tap = e.getEventTime() - down < 220 && Math.hypot(e.getX() - x0, e.getY() - y0) < near / 4;
                    boolean second = tap && up > 0 && down - up < 300 && Math.hypot(x0 - x1, y0 - y1) < near;
                    up = tap && !second ? e.getEventTime() : 0;
                    x1 = x0;
                    y1 = y0;
                    return second;
                }
                case android.view.MotionEvent.ACTION_POINTER_DOWN, android.view.MotionEvent.ACTION_CANCEL -> { up = 0; down = 0; }
                default -> {}
            }
            return false;
        }
    }

    private final Twice onBar = new Twice(), onEmpty = new Twice();

    /** Nothing to press lies there. */
    private boolean empty(View root, float px, float py) {
        for (String n : new String[] {"start_button", "end_button", "device_entry_icon_view", "keyguard_slice_view"}) if (on(root.findViewById(id(root, n)), px, py)) return false;
        for (Strip s : strips.values()) if (s.isShown() && s.tall() > 0 && py >= s.getY() && py <= s.getY() + s.tall()) return false;
        if (root.findViewById(id(root, "notification_stack_scroller")) instanceof ViewGroup list) {
            for (int i = 0; i < list.getChildCount(); i++) {
                View v = list.getChildAt(i);
                if (v.getVisibility() == View.VISIBLE && v.getAlpha() > 0 && !v.getClass().getSimpleName().contains("Shelf") && on(v, px, py)) return false;
            }
        }
        return true;
    }

    private static boolean on(View v, float px, float py) {
        if (v == null || !v.isShown()) return false;
        int[] at = new int[2];
        v.getLocationInWindow(at);
        return px >= at[0] && py >= at[1] && px < at[0] + v.getWidth() && py < at[1] + v.getHeight();
    }

    /** Put the clock and the battery where the settings say. */
    private void arrange(ViewGroup bar) {
        x.quiet(() -> {
            View clock = bar.findViewById(id(bar, "clock"));
            ViewGroup start = bar.findViewById(id(bar, "status_bar_start_side_except_heads_up"));
            ViewGroup end = bar.findViewById(id(bar, "status_bar_end_side_content"));
            if (clock != null && start != null && end != null) {
                String where = Prefs.get("bar.clock");
                ViewGroup to = where.equals("center") ? bar : where.equals("right") ? end : start;
                if (clock.getParent() != to) {
                    ((ViewGroup) clock.getParent()).removeView(clock);
                    if (to == bar) to.addView(clock, new FrameLayout.LayoutParams(-2, -1, Gravity.CENTER));
                    else to.addView(clock, to == end ? -1 : Math.min(1, to.getChildCount()), new LinearLayout.LayoutParams(-2, -1));
                }
                ViewGroup.LayoutParams p = clock.getLayoutParams();
                int w = where.equals("hidden") ? 0 : -2;
                if (p.width != w) {
                    p.width = w;
                    clock.setLayoutParams(p);
                }
            }
            ViewGroup system = bar.findViewById(id(bar, "system_icons"));
            if (system != null) battery(system, clock);
            grain(system);
            grain(bar.findViewById(id(bar, "notificationIcons")));
        });
    }

    /** Any picture put together from dots, squares or stripes, larger where there is more of it. */
    private static final String GRAIN = """
        uniform shader what;
        uniform float s;
        uniform float kind;
        half4 main(float2 p) {
            float2 c = (floor(p / s) + .5) * s;
            float q = s * .27;
            if (kind > 2.5) {
                half4 v = (what.eval(float2(p.x, c.y - q)) + what.eval(float2(p.x, c.y)) + what.eval(float2(p.x, c.y + q))) / 3.;
                return v * clamp(s * .33 - abs(p.y - c.y) + .5, 0., 1.);
            }
            half4 v = (what.eval(c) * 2. + what.eval(c + float2(q, q)) + what.eval(c + float2(-q, q)) + what.eval(c + float2(q, -q)) + what.eval(c - float2(q, q))) / 6.;
            if (v.a < .2) return half4(0.);
            float r = s * .5 * sqrt(min(v.a * 1.3, 1.)), d = kind > 1.5 ? max(abs(p.x - c.x), abs(p.y - c.y)) + .08 * s : distance(p, c);
            return v / v.a * clamp(r - d + .5, 0., 1.);
        }""";

    private static void grain(View v) {
        if (v == null) return;
        int kind = List.of("plain", "dots", "pixels", "stripes").indexOf(Prefs.get("bar.icon_look"));
        if (kind < 1) {
            v.setRenderEffect(null);
            return;
        }
        android.graphics.RuntimeShader g = new android.graphics.RuntimeShader(GRAIN);
        // Whole pixels, or the grid beats against the screen's.
        g.setFloatUniform("s", Math.max(3, Math.round(dp(v, 1.35f))));
        g.setFloatUniform("kind", kind);
        v.setRenderEffect(android.graphics.RenderEffect.createRuntimeShaderEffect(g, "what"));
    }

    private void battery(ViewGroup system, View clock) {
        String how = Prefs.get("bar.battery");
        for (int i = 0; i < system.getChildCount(); i++) {
            View v = system.getChildAt(i);
            if (!v.getClass().getName().endsWith("ComposeView")) continue;
            ViewGroup.LayoutParams p = v.getLayoutParams();
            boolean hide = how.equals("hidden") || how.equals("text");
            veil(v, hide);
            if (hide && p.width != 0) {
                v.setTag(id(v, "clock"), p.width);
                p.width = 0;
                v.setLayoutParams(p);
            } else if (!hide && v.getTag(id(v, "clock")) instanceof Integer w && p.width != w) {
                p.width = w;
                v.setLayoutParams(p);
            }
        }
        TextView text = system.findViewWithTag(BATTERY);
        if (how.equals("text") && text == null) {
            text = new TextView(system.getContext());
            text.setTag(BATTERY);
            text.setGravity(Gravity.CENTER_VERTICAL);
            text.setPaddingRelative(Math.round(dp(system, 4)), 0, 0, 0);
            if (clock instanceof TextView c) {
                text.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, c.getTextSize());
                text.setTypeface(c.getTypeface());
                text.setTextColor(c.getCurrentTextColor());
            }
            system.addView(text, new LinearLayout.LayoutParams(-2, -1));
        }
        if (text != null) {
            text.setVisibility(how.equals("text") ? View.VISIBLE : View.GONE);
            text.setText(level < 0 ? "" : level + "%");
        }
    }

    private void icons() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.phone.NotificationIconContainer");
        Field max = Entry.field(c, "mMaxIcons");
        Field still = Entry.field(c, "mIsStaticLayout");
        Set<View> all = weak();
        x.around(Entry.find(c, "onMeasure", int.class, int.class), k -> {
            View v = (View) k.getThisObject();
            // The row on the lock screen and the always-on one has its own rules.
            boolean ours = v.getId() == id(v, "notificationIcons") && still.getBoolean(v);
            int n = Math.round(Prefs.number("bar.notif", 4));
            if (ours) {
                all.add(v);
                max.setInt(v, Math.max(n, 1));
            }
            Object r = k.proceed();
            if (ours) {
                boolean icons = Prefs.get("bar.notif_mark").equals("icons");
                veil(v, !icons);
                if (!icons) Entry.find(View.class, "setMeasuredDimension", int.class, int.class).invoke(v, 0, v.getMeasuredHeight());
                boolean any = false;
                for (int i = 0; i < ((ViewGroup) v).getChildCount(); i++) any |= ((ViewGroup) v).getChildAt(i).getVisibility() == View.VISIBLE;
                dot(v, any && Prefs.get("bar.notif_mark").equals("dot"));
            }
            return r;
        });
        Prefs.onChange(() -> all.forEach(View::requestLayout));
    }

    /** Holding the lock screen: the cards with looks, once it is unlocked. */
    private void hold() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.keyguard.domain.interactor.KeyguardTouchHandlingInteractor");
        Field keys = Entry.field(c, "statusBarKeyguardViewManager");
        Field starter = Entry.field(cl.loadClass("com.android.systemui.statusbar.phone.StatusBarKeyguardViewManager"), "mActivityStarter");
        java.lang.reflect.Method go = cl.loadClass("com.android.systemui.plugins.ActivityStarter").getMethod("startActivityDismissingKeyguard", Intent.class, boolean.class, boolean.class, String.class);
        x.around(Entry.find(c, "onLongPress"), k -> {
            if (!Prefs.on("lock.hold")) return k.proceed();
            Intent i = new Intent().setClassName("org.leafy.settings", "org.leafy.settings.Looks").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            Object at = starter.get(keys.get(k.getThisObject()));
            main.post(() -> x.quiet(() -> go.invoke(at, i, false, true, null)));
            return null;
        });
    }

    /** 5G or LTE: small in the empty corner over the short bars, beside them, or not at all. */
    private void net() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.pipeline.mobile.ui.view.ModernStatusBarMobileView");
        Set<View> all = weak();
        for (java.lang.reflect.Method m : c.getDeclaredMethods()) if (m.getName().equals("constructAndBind")) x.after(m, (self, a, r) -> {
            if (!(r instanceof ViewGroup v)) return;
            all.add(v);
            v.addOnLayoutChangeListener((w, l, t, ri, b, ol, ot, or, ob) -> tuck(v));
        });
        Prefs.onChange(() -> all.forEach(v -> tuck((ViewGroup) v)));
    }

    private void tuck(ViewGroup v) {
        View type = v.findViewById(id(v, "mobile_type_container")), signal = v.findViewById(id(v, "mobile_signal"));
        if (type == null || signal == null || !(type.getLayoutParams() instanceof LinearLayout.LayoutParams p)) return;
        String how = Prefs.get("bar.net_type");
        float dp = v.getResources().getDisplayMetrics().density;
        int w = type.getWidth(), start = Math.round(2.5f * dp), end = Math.round(dp);
        float size = how.equals("small") ? 0.56f : how.equals("off") ? 0 : 1;
        if (size < 1) {
            start = 0;
            // What stands out on the left of the bars.
            end = size == 0 ? -w : Math.round(w * size * 0.66f) - w;
        }
        type.setPivotX(0);
        type.setPivotY(0);
        type.setScaleX(size);
        type.setScaleY(size);
        int[] a = new int[2], b = new int[2];
        if (size == 0.56f && signal.getHeight() > 0) {
            type.setTranslationY(0);
            type.getLocationInWindow(a);
            signal.getLocationInWindow(b);
            type.setTranslationY(b[1] - a[1] - dp * 0.5f);
        } else type.setTranslationY(0);
        if (p.getMarginStart() == start && p.getMarginEnd() == end) return;
        p.setMarginStart(start);
        p.setMarginEnd(end);
        type.post(() -> type.setLayoutParams(p));
    }

    private final WeakHashMap<View, Boolean> dots = new WeakHashMap<>();

    /** Leafy's one dot before the time. */
    private void dot(View by, boolean on) {
        if (!(by.getRootView().findViewById(id(by, "clock")) instanceof TextView clock) || dots.getOrDefault(clock, false) == on) return;
        dots.put(clock, on);
        clock.post(() -> {
            if (!on) {
                clock.setCompoundDrawablesRelative(null, null, null, null);
                return;
            }
            android.graphics.drawable.Drawable d = new android.graphics.drawable.Drawable() {
                private final android.graphics.Paint paint = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
                @Override public void draw(android.graphics.Canvas c) {
                    // The accent, light or dark as the time is.
                    int ink = clock.getCurrentTextColor();
                    paint.setColor(clock.getContext().getColor((ink >> 8 & 255) > 127 ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600));
                    android.graphics.Rect r = getBounds();
                    c.drawCircle(r.exactCenterX(), r.exactCenterY(), r.width() / 2f, paint);
                }
                @Override public void setAlpha(int a) {}
                @Override public void setColorFilter(android.graphics.ColorFilter f) {}
                @Override public int getOpacity() { return android.graphics.PixelFormat.TRANSLUCENT; }
            };
            int side = Math.round(dp(clock, 7));
            d.setBounds(0, 0, side, side);
            clock.setCompoundDrawablePadding(Math.round(dp(clock, 6)));
            clock.setCompoundDrawablesRelative(d, null, null, null);
        });
    }

    // Gesture handle

    private void handle() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.navigationbar.gestural.NavigationHandle");
        Field radius = Entry.field(c, "mRadius"), bottom = Entry.field(c, "mBottom");
        Field light = Entry.field(c, "mLightColor"), dark = Entry.field(c, "mDarkColor");
        WeakHashMap<Object, Float> own = new WeakHashMap<>();
        WeakHashMap<Object, int[]> colours = new WeakHashMap<>();
        Runnable apply = () -> handles.forEach(v -> x.quiet(() -> {
            float h = Prefs.number("handle.height", 4);
            radius.setFloat(v, dp(v, h) / 2);
            bottom.setFloat(v, own.get(v) + dp(v, Prefs.number("handle.lift", 0)));
            boolean accent = Prefs.get("handle.color").equals("accent");
            light.setInt(v, accent ? v.getContext().getColor(android.R.color.system_accent1_200) : colours.get(v)[0]);
            dark.setInt(v, accent ? v.getContext().getColor(android.R.color.system_accent1_600) : colours.get(v)[1]);
            ViewGroup.LayoutParams p = v.getLayoutParams();
            int w = Math.round(dp(v, Prefs.number("handle.width", 108)));
            if (p != null && p.width != w) {
                p.width = w;
                v.setLayoutParams(p);
            }
            v.invalidate();
        }));
        for (var k : c.getDeclaredConstructors()) {
            if (k.getParameterCount() != 2) continue;
            x.after(k, (self, a, r) -> {
                View v = (View) self;
                own.put(v, bottom.getFloat(v));
                colours.put(v, new int[] {light.getInt(v), dark.getInt(v)});
                handles.add(v);
                v.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
                    @Override public void onViewAttachedToWindow(View w) { apply.run(); }
                    @Override public void onViewDetachedFromWindow(View w) {}
                });
            });
        }
        x.around(Entry.find(c, "onDraw", Canvas.class), k -> {
            View v = (View) k.getThisObject();
            boolean hide = Prefs.off("handle.show");
            if (!hide && Prefs.off("handle.lock")) hide = v.getContext().getSystemService(KeyguardManager.class).isKeyguardLocked();
            return hide ? null : k.proceed();
        });
        Prefs.onChange(apply);
    }

    private final java.util.Set<Object> navs = java.util.Collections.newSetFromMap(new java.util.WeakHashMap<>());

    /** Without the handle its room at the bottom goes too: apps and the keyboard reach the edge. */
    private void handleRoom() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.navigationbar.views.NavigationBar");
        Field owned = Entry.field(android.view.WindowManager.LayoutParams.class, "providedInsets");
        x.after(Entry.find(c, "getBarLayoutParamsForRotation"), (self, a, r) -> {
            navs.add(self);
            android.view.WindowManager.LayoutParams p = (android.view.WindowManager.LayoutParams) r;
            // (2: gestures; buttons stay where they are.)
            if (p == null || Prefs.context == null || !Prefs.off("handle.show") || android.provider.Settings.Secure.getInt(Prefs.context.getContentResolver(), "navigation_mode", 0) != 2) return;
            Object[] all = (Object[]) owned.get(p);
            if (all != null) for (Object o : all)
                if ((int) Entry.find(o.getClass(), "getType").invoke(o) == android.view.WindowInsets.Type.navigationBars())
                    Entry.find(o.getClass(), "setInsetsSize", android.graphics.Insets.class).invoke(o, android.graphics.Insets.NONE);
        });
        java.lang.reflect.Method again = Entry.find(c, "repositionNavigationBar", int.class);
        boolean[] was = {Prefs.off("handle.show")};
        Prefs.onChange(() -> {
            boolean now = Prefs.off("handle.show");
            if (now == was[0]) return;
            was[0] = now;
            for (Object n : navs) x.quiet(() -> again.invoke(n, Prefs.context.getSystemService(android.hardware.display.DisplayManager.class).getDisplay(0).getRotation()));
        });
    }

    // Lock screen

    private void lockBar() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.statusbar.phone.KeyguardStatusBarView");
        Field carrier = Entry.field(c, "mCarrierLabel");
        Runnable apply = () -> lockBars.forEach(v -> x.quiet(() -> {
            veil(v, Prefs.off("lock.bar"));
            veil((View) carrier.get(v), Prefs.off("bar.carrier"));
        }));
        x.after(Entry.find(c, "onFinishInflate"), (self, a, r) -> { lockBars.add((View) self); apply.run(); });
        Prefs.onChange(apply);
    }

    private Aod aod;
    private Notes panes;

    /** Where the clock, the date and the buttons are; nothing of it goes through Android's own layout. */
    private void lockLook() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.keyguard.ui.view.KeyguardRootView");
        x.after(c.getDeclaredConstructor(android.content.Context.class, android.util.AttributeSet.class), (self, a, r) -> {
            ViewGroup root = (ViewGroup) self;
            root.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
                private final android.view.ViewTreeObserver.OnPreDrawListener place = () -> {
                    x.quiet(() -> lay(root));
                    return true;
                };
                @Override public void onViewAttachedToWindow(View v) {
                    v.getViewTreeObserver().addOnPreDrawListener(place);
                    x.quiet(() -> aod.put(root));
                }
                @Override public void onViewDetachedFromWindow(View v) { v.getViewTreeObserver().removeOnPreDrawListener(place); }
            });
            Prefs.onChange(root::postInvalidateOnAnimation);
        });
    }

    private android.graphics.Bitmap ground;
    private String groundOf = "";
    private boolean watches;

    /** The lock screen's wallpaper, blurred as the settings say; nothing: it cannot be had as a picture. */
    private android.graphics.Bitmap behind() {
        if (!watches) {
            watches = true;
            Prefs.context.getSystemService(android.app.WallpaperManager.class).addOnColorsChangedListener((colours, which) -> Prefs.refresh(), new Handler(android.os.Looper.getMainLooper()));
        }
        String now = Prefs.get("glass.ground_lock");
        if (now.equals(groundOf)) return ground;
        groundOf = now;
        if (now.isEmpty()) return ground = null;
        new Thread(() -> {
            try (var in = Prefs.context.getContentResolver().openInputStream(android.net.Uri.parse("content://org.leafy.settings/ground-lock"))) {
                android.graphics.Bitmap b = android.graphics.BitmapFactory.decodeStream(in);
                new Handler(android.os.Looper.getMainLooper()).post(() -> {
                    if (now.equals(groundOf)) ground = b;
                    faces.keySet().forEach(View::postInvalidateOnAnimation);
                });
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w(Entry.TAG, "ground", e);
            }
        }, "leafy-ground").start();
        return ground;
    }

    private void lay(ViewGroup root) {
        if (!root.isShown()) return;
        float size = Prefs.number("lock.clock_size", 1), turn = Prefs.number("lock.clock_turn", 0);
        float dx = Prefs.number("lock.clock_x", 0) / 100 * root.getWidth(), dy = Prefs.number("lock.clock_y", 0) / 100 * root.getHeight();
        String date = Prefs.get("lock.date"), finger = Prefs.get("lock.finger");
        boolean still = size == 1 && turn == 0 && dx == 0 && dy == 0 && Prefs.number("lock.clock_wide", 1) == 1 && Prefs.number("lock.clock_high", 1) == 1;
        String style = Prefs.get("lock.clock");
        boolean own = !style.startsWith("phone");
        android.graphics.Matrix moved = new android.graphics.Matrix();
        View clock = null, day = null;
        for (int i = 0; i < root.getChildCount(); i++) {
            View v = root.getChildAt(i);
            String id = v.getId() == View.NO_ID || v.getId() >>> 24 == 0 ? "" : or(v);
            if (id.equals("keyguard_slice_view")) day = v;
            else if (id.startsWith("lockscreen_clock_view") || v.getClass().getName().toLowerCase(java.util.Locale.ROOT).contains("clock")) {
                if (v.getVisibility() == View.VISIBLE && v.getAlpha() > 0 && v.getHeight() > 0) {
                    clock = v;
                    moved.reset();
                }
                if (still) {
                    shift(v, null);
                } else {
                    android.graphics.Matrix m = new android.graphics.Matrix();
                    // Grows from where it starts, turns about its middle.
                    m.set(shape(v, size, turn, dx, dy, root.getWidth()));
                    m.preTranslate(v.getLeft() + v.getTranslationX(), v.getTop() + v.getTranslationY());
                    m.postTranslate(-v.getLeft() - v.getTranslationX(), -v.getTop() - v.getTranslationY());
                    shift(v, m);
                    if (clock == v) moved.set(m);
                }
                veil(v, own);
            } else if (id.equals("start_button") || id.equals("end_button")) {
                android.graphics.drawable.Drawable b = v.getBackground();
                int a = Prefs.off("lock.shortcut_bg") ? 0 : 255;
                if (b != null && b.getAlpha() != a) b.mutate().setAlpha(a);
            } else if (id.equals("device_entry_icon_view")) {
                veil(v, finger.equals("hidden"));
                View b = v.findViewById(id(v, "device_entry_icon_bg"));
                if (b != null) veil(b, finger.equals("bare"));
            }
        }
        Face face = faces.get(root);
        boolean fresh = false;
        if (own && face == null) {
            faces.put(root, face = new Face());
            fresh = true;
            root.getOverlay().add(face);
        }
        if (face != null) {
            android.graphics.Rect at = new android.graphics.Rect();
            float shown = 0;
            boolean full = false;
            if (own && clock != null) {
                full = clock.getHeight() > root.getHeight() / 4;
                int side = full ? 0 : Math.round(28 * root.getResources().getDisplayMetrics().density);
                at.set(full ? 0 : Math.max(side, clock.getLeft()), clock.getTop(), full ? root.getWidth() : root.getWidth() - side, clock.getBottom());
                moved.preTranslate(-clock.getLeft(), -clock.getTop());
                moved.postTranslate(clock.getLeft() + clock.getTranslationX(), clock.getTop() + clock.getTranslationY());
                shown = clock.getAlpha();
            }
            face.setBounds(0, 0, root.getWidth(), root.getHeight());
            float solid = Math.max(.3f, Prefs.number("glass.panel_opacity", .4f));
            boolean clear = face.glass(Prefs.on("lock.clock_glass") ? behind() : null, root.getWidth(), root.getHeight(), (1 - solid) * (Prefs.off("aod.clock_solid") ? 1 : 1 - aod.doze()));
            if (clear | face.put(root.getContext(), style, at, moved, shown, darkText(root.getContext()), full)) face.invalidateSelf();
        }
        Front front = fronts.get(root);
        if (front == null && Prefs.on("lock.depth")) {
            fronts.put(root, front = new Front(root.getContext()));
            root.getOverlay().add(front);
            Prefs.onChange(front::look);
        } else if (front != null && fresh) {
            // Over the clock, whichever came later.
            root.getOverlay().remove(front);
            root.getOverlay().add(front);
        }
        if (front != null) {
            android.graphics.RectF at = new android.graphics.RectF();
            if (clock != null) {
                at.set(own && face != null ? face.where() : new android.graphics.RectF(0, 0, clock.getWidth(), clock.getHeight()));
                if (own) moved.mapRect(at);
                else {
                    moved.postTranslate(clock.getX(), clock.getY());
                    moved.mapRect(at);
                }
            }
            front.setBounds(0, 0, root.getWidth(), root.getHeight());
            front.put(at, clock == null || !awake ? 0 : clock.getAlpha(), veil(root));
        }
        strip(root, day);
        if (live != null) {
            View padlock = root.findViewById(id(root, "device_entry_icon_view"));
            float seen = (day == null ? 1 : day.getAlpha()) * (1 - aod.doze());
            x.quiet(() -> live.lock(root, padlock, seen));
        }
        around(root, clock, day, own && face != null ? face.tight() : null, clock == null ? null : shape(clock, size, turn, dx, dy, root.getWidth()));
    }

    /** How the clock's view is changed, in the root's own places. */
    private static android.graphics.Matrix shape(View v, float size, float turn, float dx, float dy, int wide) {
        android.graphics.Matrix m = new android.graphics.Matrix();
        float x = v.getLeft() + v.getTranslationX(), y = v.getTop() + v.getTranslationY();
        float mx = x + v.getWidth() / 2f, my = y + v.getHeight() / 2f;
        m.postScale(Prefs.number("lock.clock_wide", 1), Prefs.number("lock.clock_high", 1), mx, my);
        m.postRotate(turn, mx, my);
        // In the middle it grows both ways, at a side away from it.
        m.postScale(size, size, Math.abs(mx - wide / 2f) < wide * .06f ? mx : x, y);
        m.postTranslate(dx, dy);
        return m;
    }

    private final java.util.WeakHashMap<ViewGroup, Line> lines = new java.util.WeakHashMap<>();
    private String told = "";

    /** The date and the song's title above or below the clock, at their sides. */
    private void around(ViewGroup root, View clock, View day, android.graphics.RectF tight, android.graphics.Matrix moved) {
        String date = Prefs.get("lock.date"), song = Prefs.get("lock.song");
        float dp = root.getResources().getDisplayMetrics().density, w = root.getWidth(), gap = 10 * dp;
        boolean full = clock != null && clock.getHeight() > root.getHeight() / 4;
        android.graphics.RectF box = new android.graphics.RectF();
        if (clock != null) {
            box.set(tight != null ? tight : new android.graphics.RectF(clock.getLeft(), clock.getTop(), clock.getRight(), clock.getBottom()));
            if (tight != null) box.offset(clock.getTranslationX(), clock.getTranslationY());
            moved.mapRect(box);
        }
        float over = box.top - gap, under = box.bottom + gap;
        if (day != null) {
            apart(day, 8 * dp);
            veil(day, date.equals("hidden"));
            android.graphics.RectF is = ink(day, root);
            float to = 0, down = 0;
            String side = Prefs.get("lock.align");
            if (side.equals("center")) to = (w - is.width()) / 2 - is.left;
            else if (side.equals("right")) to = w - 28 * dp - is.right;
            if (full && date.equals("above")) { down = over - is.bottom; over -= is.height() + gap * .6f; }
            else if (full && date.equals("below")) { down = under - is.top; under += is.height() + gap * .6f; }
            // Its own place, but never under the digits.
            else if (full && !date.equals("hidden") && is.bottom > box.top && is.top < box.top) down = Math.max(over - is.bottom, 34 * dp - is.top);
            if (to == 0 && down == 0) shift(day, null);
            else {
                android.graphics.Matrix m = new android.graphics.Matrix();
                m.setTranslate(to, down);
                shift(day, m);
            }
            if (full && awake) tell(root, clock, is);
        }
        Line line = lines.get(root);
        if (line == null) {
            if (!Strip.said()) return;
            lines.put(root, line = new Line(dp));
            root.getOverlay().add(line);
        }
        Strip s = strips.get(root);
        String text = s == null || !Strip.said() || !full ? "" : s.line;
        float high = 24 * dp, y = song.equals("above") ? over - high : song.equals("below") ? under : root.getHeight() * .8f;
        line.setBounds(0, 0, root.getWidth(), root.getHeight());
        if (line.put(text, Prefs.get("lock.song_align"), y, clock == null ? 0 : clock.getAlpha(), darkText(root.getContext()))) line.invalidateSelf();
    }

    /** The date and the alarm next to it are not one word. */
    private static void apart(View day, float by) {
        if (!(day.findViewById(id(day, "row")) instanceof ViewGroup row)) return;
        for (int i = 1; i < row.getChildCount(); i++) {
            View v = row.getChildAt(i);
            if (v.getLayoutParams() instanceof ViewGroup.MarginLayoutParams l && l.getMarginStart() == 0) {
                l.setMarginStart(Math.round(by));
                v.setLayoutParams(l);
            }
        }
    }

    /** What a view shows of itself. */
    private static android.graphics.RectF ink(View v, ViewGroup root) {
        android.graphics.RectF all = new android.graphics.RectF();
        java.util.ArrayDeque<View> next = new java.util.ArrayDeque<>(List.of(v));
        while (!next.isEmpty()) {
            View n = next.poll();
            if (n.getVisibility() != View.VISIBLE) continue;
            if (n instanceof ViewGroup g) {
                for (int i = 0; i < g.getChildCount(); i++) next.add(g.getChildAt(i));
            } else if (n.getWidth() > 0 && !(n instanceof TextView t && t.length() == 0)) {
                float x = 0, y = 0;
                for (View p = n; p != v && p != null; p = p.getParent() instanceof View q ? q : null) { x += p.getLeft(); y += p.getTop(); }
                float wide = n instanceof TextView t && t.getLayout() != null ? Math.min(n.getWidth(), t.getCompoundPaddingLeft() + t.getLayout().getLineWidth(0) + t.getCompoundPaddingRight()) : n.getWidth();
                all.union(x, y, x + wide, y + n.getHeight());
            }
        }
        if (all.isEmpty()) all.set(0, 0, v.getWidth(), v.getHeight());
        all.offset(v.getLeft() + v.getTranslationX(), v.getTop() + v.getTranslationY());
        return all;
    }

    /** The editor in the settings draws the lock screen by this. */
    private void tell(ViewGroup root, View clock, android.graphics.RectF day) {
        String now = root.getWidth() + " " + root.getHeight() + " " + clock.getLeft() + " " + clock.getTop() + " " + clock.getRight() + " " + clock.getBottom() + " " + Math.round(day.left) + " " + Math.round(day.top) + " " + Math.round(day.right) + " " + Math.round(day.bottom);
        if (now.equals(told)) return;
        told = now;
        new Thread(() -> x.quiet(() -> Prefs.context.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "where", now, android.os.Bundle.EMPTY))).start();
    }

    private Field veilTint, veilAlpha;

    /** How Android darkens the wallpaper behind the lock screen. */
    private int veil(View root) {
        View v = root.getRootView().findViewById(id(root, "scrim_behind"));
        if (v == null || v.getVisibility() != View.VISIBLE) return 0;
        int[] out = {0};
        x.quiet(() -> {
            if (veilTint == null) {
                veilTint = Entry.field(v.getClass(), "mTintColor");
                veilAlpha = Entry.field(v.getClass(), "mViewAlpha");
            }
            out[0] = veilTint.getInt(v) & 0xffffff | Math.round(255 * veilAlpha.getFloat(v) * v.getAlpha()) << 24;
        });
        return out[0];
    }

    /** Our thin player or none in place of the big one. */
    private void lockMedia() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.media.controls.ui.controller.KeyguardMediaController");
        Set<Object> all = weak();
        for (var k : c.getDeclaredConstructors()) x.after(k, (self, a, r) -> all.add(self));
        x.around(Entry.find(c, "setVisibility", int.class, ViewGroup.class), k -> {
            String how = Prefs.get("lock.media");
            return how.equals("leafy") || how.equals("thin") || how.equals("hidden") ? k.proceed(new Object[] {View.GONE, k.getArg(1)}) : k.proceed();
        });
        java.lang.reflect.Method again = Entry.find(c, "refreshMediaPosition", String.class);
        Prefs.onChange(() -> all.forEach(o -> x.quiet(() -> again.invoke(o, "leafy"))));
    }

    private final java.util.WeakHashMap<ViewGroup, Strip> strips = new java.util.WeakHashMap<>();
    private int added;

    /** Our row between the date and the notifications, which move down for it. */
    private void strip(ViewGroup root, View day) {
        Strip s = strips.get(root);
        View list = root.findViewById(id(root, "nssl_placeholder"));
        if (list == null || !(list.getLayoutParams() instanceof ViewGroup.MarginLayoutParams p)) return;
        if (s == null || s.getParent() != root) {
            if (!Strip.any()) return;
            if (s == null) {
                strips.put(root, s = new Strip(root.getContext(), panes));
                Prefs.onChange(s::changed);
            }
            if (s.getParent() instanceof ViewGroup old) old.removeView(s);
            root.addView(s, new ViewGroup.LayoutParams(-1, Math.round(220 * root.getResources().getDisplayMetrics().density)));
            return;
        }
        s.wake();
        s.dark = darkText(root.getContext());
        int tall = Strip.any() ? Math.round(s.tall()) : 0;
        if (added != tall || p.topMargin < tall) {
            p.topMargin += tall - (p.topMargin >= added ? added : 0);
            added = tall;
            list.setLayoutParams(p);
        }
        s.setVisibility(tall > 0 ? View.VISIBLE : View.INVISIBLE);
        s.setAlpha((day == null ? 1 : day.getAlpha()) * (1 - aod.doze()));
        float y = list.getTop() - tall;
        if (s.getTranslationY() != y) s.setTranslationY(y);
    }

    private final java.util.WeakHashMap<View, Front> fronts = new java.util.WeakHashMap<>();
    private final java.util.WeakHashMap<View, Face> faces = new java.util.WeakHashMap<>();
    private long looked;
    private boolean dark;

    /** Is the lock screen's wallpaper so bright that text on it is dark? */
    private boolean darkText(android.content.Context c) {
        long now = android.os.SystemClock.elapsedRealtime();
        if (looked != 0 && now - looked < 5000) return dark;
        looked = now;
        android.app.WallpaperManager m = c.getSystemService(android.app.WallpaperManager.class);
        android.app.WallpaperColors w = m.getWallpaperColors(android.app.WallpaperManager.FLAG_LOCK);
        if (w == null) w = m.getWallpaperColors(android.app.WallpaperManager.FLAG_SYSTEM);
        return dark = w != null && (w.getColorHints() & android.app.WallpaperColors.HINT_SUPPORTS_DARK_TEXT) != 0;
    }

    private static String or(View v) {
        try {
            return v.getResources().getResourceEntryName(v.getId());
        } catch (android.content.res.Resources.NotFoundException e) {
            return "";
        }
    }

    private void pinPad() throws Throwable {
        Class<?> key = cl.loadClass("com.android.keyguard.NumPadKey");
        Field digit = Entry.field(key, "mDigit"), text = Entry.field(key, "mDigitText"), letters = Entry.field(key, "mKlondikeText");
        // First: without it a scrambled pad would lie to a keyboard.
        typed(key, digit);
        // No frame around the dots: they are the field.
        x.after(Entry.find(cl.loadClass("com.android.keyguard.KeyguardPinBasedInputView"), "onFinishInflate"), (self, a, r) -> {
            View v = (View) self, dots = v.findViewById(id(v, "pinEntry"));
            if (dots == null) return;
            dots.setDefaultFocusHighlightEnabled(false);
            dots.setBackground(null);
            dots.getViewTreeObserver().addOnPreDrawListener(() -> { if (dots.getBackground() != null) dots.setBackground(null); return true; });
        });
        x.part("PIN without enter", () -> x.around(Entry.find(Class.forName("com.android.internal.widget.LockPatternUtils"), "isAutoPinConfirmEnabled", int.class), k ->
            Prefs.on("lock.auto_pin") ? (Object) (length(k.getThisObject(), (int) k.getArg(0)) > 0) : k.proceed()));
        x.part("PIN in questions", this::question);
        x.part("shapes of the PIN", () -> new PinShapes(x).lock(cl));
        x.part("shapes of the PIN in questions", () -> new PinShapes(x).question(cl));
        x.part("no emergency button", () -> x.after(Entry.find(cl.loadClass("com.android.keyguard.EmergencyButton"), "onFinishInflate"), (self, a, r) -> {
            View v = (View) self;
            boolean[] ours = {false};
            v.getViewTreeObserver().addOnPreDrawListener(() -> {
                // During a call it is the way back to it.
                boolean hide = Prefs.on("lock.no_emergency") && !v.getContext().getSystemService(android.telecom.TelecomManager.class).isInCall();
                if (hide && v.getVisibility() == View.VISIBLE) { v.setVisibility(View.INVISIBLE); ours[0] = true; }
                else if (!hide && ours[0]) { v.setVisibility(View.VISIBLE); ours[0] = false; }
                return true;
            });
        }));
        x.before(Entry.find(cl.loadClass("com.android.keyguard.KeyguardPINView"), "startAppearAnimation"), (self, a, r) -> {
            List<View> keys = new ArrayList<>();
            collect((View) self, key, keys);
            if (keys.size() != 10) return;
            List<Integer> digits = new ArrayList<>();
            boolean mix = Prefs.on("lock.scramble");
            int own = id((View) self, "clock");
            for (View k : keys) {
                if (k.getTag(own) == null) k.setTag(own, digit.getInt(k));
                digits.add((Integer) k.getTag(own));
            }
            if (mix) Collections.shuffle(digits, new java.security.SecureRandom());
            for (int i = 0; i < keys.size(); i++) {
                View k = keys.get(i);
                String n = String.valueOf(digits.get(i));
                digit.setInt(k, digits.get(i));
                ((TextView) text.get(k)).setText(n);
                k.setContentDescription(n);
                // Letters belong to a digit's usual place.
                veil((View) letters.get(k), mix);
            }
        });
    }

    private static int length(Object locks, int user) throws ReflectiveOperationException { return (int) Entry.find(locks.getClass(), "getPinLength", int.class).invoke(locks, user); }

    private Object enter;
    private int typedNow;
    private boolean ofEnter;

    /** The pad in the question about the PIN: the lock screen's keys, and no enter when that is chosen. */
    private void question() throws Throwable {
        Class<?> pad = cl.loadClass("com.android.systemui.biometrics.ui.view.CredentialPinPadKt"), keys = cl.loadClass("com.android.systemui.bouncer.ui.composable.PinBouncerKt");
        var press = Entry.find(cl.loadClass("kotlin.jvm.functions.Function0"), "invoke");
        android.os.Handler main = new android.os.Handler(android.os.Looper.getMainLooper());
        Class<?> look = cl.loadClass("kotlin.jvm.functions.Function3");
        Object unit = Entry.field(cl.loadClass("kotlin.Unit"), "INSTANCE").get(null);
        Object nothing = java.lang.reflect.Proxy.newProxyInstance(cl, new Class<?>[] {look}, (self, m, a) -> switch (m.getName()) {
            case "equals" -> self == a[0];
            case "hashCode" -> 7;
            case "toString" -> "no sign";
            default -> unit;
        });
        for (var m : keys.getDeclaredMethods()) {
            // (Compose keeps a colour in the upper half of a long.)
            if (m.getName().startsWith("DigitButton")) x.around(m, k -> k.proceed(shaded(k.getArgs().toArray(), glassKey(false))));
            if (m.getName().startsWith("ActionButton")) x.around(m, k -> {
                Object[] a = k.getArgs().toArray();
                boolean last = "key_enter".equals(a[3]);
                if (last) enter = a[2];
                ofEnter = last && auto();
                if (ofEnter) a[1] = true;
                try { return k.proceed(shaded(a, glassKey(true))); } finally { ofEnter = false; }
            });
            if (m.getName().startsWith("PinPadButton")) x.around(m, k -> {
                if (!ofEnter) return k.proceed();
                Object[] a = k.getArgs().toArray();
                for (int i = 0; i < a.length; i++) if (a[i] instanceof Long) a[i] = 0L; else if (look.isInstance(a[i])) a[i] = nothing;
                return k.proceed(a);
            });
        }
        for (var m : pad.getDeclaredMethods()) if (m.getName().equals("PinDisplay")) x.after(m, (self, a, r) -> {
            int n = a[0] instanceof String s ? s.length() : 0, was = typedNow;
            typedNow = n;
            Object go = enter;
            if (n > was && go != null && auto() && n == length(locks(), 0)) main.post(() -> x.quiet(() -> press.invoke(go)));
        });
    }

    private Object locks;
    private Object locks() throws ReflectiveOperationException {
        if (locks == null) locks = Class.forName("com.android.internal.widget.LockPatternUtils").getConstructor(android.content.Context.class).newInstance(Prefs.context);
        return locks;
    }
    private boolean auto() throws ReflectiveOperationException { return Prefs.on("lock.auto_pin") && length(locks(), 0) > 0; }

    private static long glassKey(boolean action) {
        boolean dark = (Prefs.context.getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        long c = action ? dark ? 0x1fffffffL : 0x24000000L : dark ? 0x40000000L : 0x80ffffffL;
        return c << 32;
    }

    private static Object[] shaded(Object[] a, long colour) {
        for (int i = 0; i < a.length; i++) if (a[i] instanceof Long) a[i] = colour;
        return a;
    }

    /** A keyboard's digits press the key at the digit's usual place: find where it is now. */
    private void typed(Class<?> key, Field digit) throws Throwable {
        Class<?> pad = cl.loadClass("com.android.keyguard.KeyguardPinBasedInputView");
        Field buttons = Entry.field(pad, "mButtons");
        x.around(Entry.find(pad, "onKeyDown", int.class, android.view.KeyEvent.class), c -> {
            int code = (Integer) c.getArg(0);
            int n = code >= android.view.KeyEvent.KEYCODE_NUMPAD_0 ? code - android.view.KeyEvent.KEYCODE_NUMPAD_0 : code - android.view.KeyEvent.KEYCODE_0;
            Object[] all = (Object[]) buttons.get(c.getThisObject());
            for (int i = 0; n >= 0 && n <= 9 && i < all.length; i++) {
                if (key.isInstance(all[i]) && digit.getInt(all[i]) == n) return c.proceed(new Object[] {android.view.KeyEvent.KEYCODE_0 + i, c.getArg(1)});
            }
            return c.proceed();
        });
    }

    private static void collect(View v, Class<?> c, List<View> out) {
        if (c.isInstance(v)) out.add(v);
        else if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) collect(g.getChildAt(i), c, out);
    }

    // Quick settings and volume

    private void grid() throws Throwable {
        java.util.concurrent.ConcurrentHashMap<Integer, String> known = new java.util.concurrent.ConcurrentHashMap<>();
        x.around(Entry.find(Resources.class, "getInteger", int.class), k -> {
            int id = (Integer) k.getArg(0);
            if (id >>> 24 != 0x7f) return k.proceed();
            String key = known.computeIfAbsent(id, i -> {
                try {
                    return switch (((Resources) k.getThisObject()).getResourceEntryName(i)) {
                        case "quick_settings_infinite_grid_num_columns", "quick_settings_dual_shade_num_columns", "quick_settings_split_shade_num_columns" -> "qs.columns";
                        case "quick_qs_paginated_grid_num_rows" -> "qs.rows";
                        default -> "";
                    };
                } catch (Resources.NotFoundException e) {
                    return "";
                }
            });
            float n = key.isEmpty() ? 0 : Prefs.number(key, 0);
            return n > 0 ? (Object) Math.round(n) : k.proceed();
        });
    }

    private Sound sound;
    private org.leafy.app.Loud loud;
    private Object control;

    private void seen(boolean on) {
        x.quiet(() -> {
            if (control != null) Entry.find(control.getClass(), "notifyVisible", boolean.class).invoke(control, on);
        });
    }

    private void volume() throws Throwable {
        Class<?> said = cl.loadClass("com.android.systemui.volume.VolumeDialogControllerImpl$C");
        // Asked right before the first showing: this is who to tell.
        x.after(Entry.find(cl.loadClass("com.android.systemui.volume.VolumeDialogControllerImpl"), "shouldShowUI", int.class), (self, a, r) -> control = self);
        x.around(Entry.find(said, "onShowRequested"), k -> {
            if (loud == null || !loud.alive() || !Prefs.get("volume.style").equals("leafy")) return k.proceed();
            loud.show();
            return null;
        });
        x.after(Entry.find(said, "onStateChanged"), (self, a, r) -> { if (loud != null) loud.changed(); });
        x.after(Entry.find(said, "onScreenOff"), (self, a, r) -> { if (loud != null) loud.hide(); if (menu != null) menu.hide(); });
        Prefs.onChange(() -> x.quiet(() -> {
            if (!Prefs.get("volume.style").equals("leafy")) return;
            if (loud == null) {
                loud = new org.leafy.app.Loud(Prefs.context, this::seen);
                loud.apps = sound;
            }
            else loud.settings();
        }));
        Class<?> c = cl.loadClass("com.android.systemui.volume.dialog.VolumeDialog");
        x.after(Entry.find(android.app.Dialog.class, "show"), (self, a, r) -> {
            if (!c.isInstance(self)) return;
            int side = Prefs.get("volume.side").equals("left") ? Gravity.LEFT : Gravity.RIGHT;
            android.view.Window w = ((android.app.Dialog) self).getWindow();
            w.setGravity(w.getAttributes().gravity & ~Gravity.HORIZONTAL_GRAVITY_MASK & ~Gravity.RELATIVE_LAYOUT_DIRECTION | side);
            ViewGroup content = ((android.app.Dialog) self).getWindow().getDecorView().findViewById(android.R.id.content);
            // The main slider is the last one on the right: turn the row round,
            // and each thing in it back.
            float turn = side == Gravity.LEFT ? -1 : 1;
            if (!(content.getChildAt(0) instanceof ViewGroup all)) return;
            if (all.getLayoutParams() instanceof FrameLayout.LayoutParams p) p.gravity = side;
            all.setScaleX(turn);
            leaves(all, turn);
            all.requestLayout();
        });
    }

    // The power menu

    private org.leafy.app.Loud menu;
    private Object own;
    private boolean asked;

    private void power() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.globalactions.GlobalActionsDialogLite");
        java.util.function.Function<String, Object> of = f -> {
            try {
                return Entry.field(c, f).get(own);
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException(e);
            }
        };
        x.around(Entry.find(c, "showOrHideDialog"), k -> {
            if (menu == null || !menu.alive() || !Prefs.get("power.style").equals("leafy") || Boolean.FALSE.equals(k.getArg(1))) return k.proceed();
            own = k.getThisObject();
            if (asked) {
                menu.hide();
                return null;
            }
            asked = true;
            // Android waits for this word; without it, it would show its oldest menu.
            Object m = of.apply("mWindowManagerFuncs");
            Entry.find(m.getClass(), "onGlobalActionsShown").invoke(m);
            menu.can = "locked\t" + (Boolean.TRUE.equals(k.getArg(0)) ? 1 : 0) + "\ncall\t" + (Boolean.TRUE.equals(of.apply("mHasTelephonyCalling")) ? 1 : 0);
            menu.show();
            return null;
        });
        Prefs.onChange(() -> x.quiet(() -> {
            if (!Prefs.get("power.style").equals("leafy")) return;
            if (menu != null) {
                menu.settings();
                return;
            }
            menu = new org.leafy.app.Loud(Prefs.context, on -> x.quiet(() -> {
                if (on) return;
                asked = false;
                Object m = of.apply("mWindowManagerFuncs");
                Entry.find(m.getClass(), "onGlobalActionsHidden").invoke(m);
            }), what -> x.quiet(() -> chosen(what, of)));
        }));
    }

    private void chosen(String what, java.util.function.Function<String, Object> of) throws Throwable {
        Object m = of.apply("mWindowManagerFuncs");
        android.os.PowerManager p = Prefs.context.getSystemService(android.os.PowerManager.class);
        switch (what) {
            case "off" -> Entry.find(m.getClass(), "shutdown").invoke(m);
            case "restart" -> Entry.find(m.getClass(), "reboot", boolean.class).invoke(m, false);
            case "restart recovery" -> p.reboot("recovery");
            case "restart bootloader" -> p.reboot("bootloader");
            case "shell" -> android.os.Process.killProcess(android.os.Process.myPid());
            case "lock" -> {
                // Android's lockdown: a finger or a face does not open it any more, only the PIN.
                Object l = of.apply("mLockPatternUtils");
                Entry.find(l.getClass(), "requireStrongAuth", int.class, int.class).invoke(l, 0x20, -1);
                Object w = of.apply("mIWindowManager");
                Entry.find(w.getClass(), "lockNow", android.os.Bundle.class).invoke(w, (Object) null);
                Entry.find(p.getClass(), "goToSleep", long.class).invoke(p, android.os.SystemClock.uptimeMillis());
            }
            case "shot" -> {
                Object h = of.apply("mScreenshotHelper");
                for (java.lang.reflect.Method t : h.getClass().getMethods()) if (t.getName().equals("takeScreenshot") && t.getParameterCount() == 3 && t.getParameterTypes()[0] == int.class) {
                    t.invoke(h, 0, new Handler(android.os.Looper.getMainLooper()), null);
                    return;
                }
            }
            case "call" -> {
                Object t = of.apply("mTelecomManager");
                Intent i = (Intent) Entry.find(t.getClass(), "createLaunchEmergencyDialerIntent", String.class).invoke(t, (Object) null);
                Prefs.context.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP));
            }
            default -> {}
        }
    }

    private static void leaves(ViewGroup g, float turn) {
        for (int i = 0; i < g.getChildCount(); i++) {
            View v = g.getChildAt(i);
            if (v instanceof ViewGroup in && !v.getClass().getName().contains("Compose")) leaves(in, turn);
            else v.setScaleX(turn);
        }
    }

    // The desktop's control centre in place of the shade

    private org.leafy.app.Shade shade;
    private android.service.notification.NotificationListenerService notes;
    private boolean ours;
    private String part;

    /** The grid of dark pixels gives way to the fingerprint reader. */
    private void dark() throws Throwable {
        Grid[] g = {null};
        Prefs.onChange(() -> x.quiet(() -> {
            if (g[0] != null || !Prefs.on("grid.on")) return;
            g[0] = new Grid(Prefs.context);
            g[0].apply();
            if (reader != null) reader.run();
        }));
        Class<?> c = cl.loadClass("com.android.systemui.biometrics.UdfpsController");
        Field where = Entry.field(c, "mOverlayParams");
        x.after(Entry.find(c, "showUdfpsOverlay"), (self, a, r) -> {
            reader = () -> x.quiet(() -> {
                Object p = where.get(self);
                if (g[0] != null && p != null) g[0].finger((android.graphics.Rect) Entry.field(p.getClass(), "sensorBounds").get(p), Entry.field(p.getClass(), "rotation").getInt(p) != 0);
            });
            reader.run();
        });
        x.after(Entry.find(c, "hideUdfpsOverlay"), (self, a, r) -> {
            reader = null;
            if (g[0] != null) g[0].finger(null, false);
        });
    }

    private Second second;
    private Live live;
    private Runnable reader;
    private java.util.concurrent.Callable<Boolean> bouncer;
    private boolean onLock;

    /** The PIN is being asked for. */
    private boolean bouncer() {
        try {
            return bouncer != null && bouncer.call();
        } catch (Exception e) {
            return false;
        }
    }

    private boolean leafy() { return shade != null && shade.alive() && !Prefs.get("qs.style").equals("android"); }

    private void panel() throws Throwable {
        Class<?> bar = cl.loadClass("com.android.systemui.statusbar.phone.PhoneStatusBarView");
        Class<?> queue = cl.loadClass("com.android.systemui.statusbar.phone.CentralSurfacesCommandQueueCallbacks");
        Class<?> heard = cl.loadClass("com.android.systemui.statusbar.NotificationListener");
        x.around(Entry.find(bar, "dispatchTouchEvent", android.view.MotionEvent.class), k -> {
            android.view.MotionEvent e = (android.view.MotionEvent) k.getArg(0);
            if (Prefs.on("bar.sleep") && onBar.is(e, dp((View) k.getThisObject(), 60))) sleep();
            if (e.getActionMasked() == android.view.MotionEvent.ACTION_DOWN) {
                boolean apart = Prefs.get("qs.style").equals("split");
                View v = (View) k.getThisObject();
                ours = leafy();
                part = !apart ? "all" : e.getX() < v.getWidth() * 0.5f ? "notes" : "tiles";
            }
            if (!ours) return k.proceed();
            x.quiet(() -> shade.pull(e, part));
            return true;
        });
        Class<?> keys = cl.loadClass("com.android.systemui.statusbar.phone.StatusBarKeyguardViewManager");
        java.lang.reflect.Method asked = Entry.find(keys, "isBouncerShowing");
        for (var n : keys.getDeclaredConstructors()) x.after(n, (self, a, r) -> bouncer = () -> (Boolean) asked.invoke(self));
        x.around(Entry.find(cl.loadClass("com.android.systemui.shade.NotificationShadeWindowView"), "dispatchTouchEvent", android.view.MotionEvent.class), k -> {
            android.view.MotionEvent e = (android.view.MotionEvent) k.getArg(0);
            View v = (View) k.getThisObject();
            if (e.getActionMasked() == android.view.MotionEvent.ACTION_DOWN) {
                // (This window has no insets.)
                int size = v.getResources().getIdentifier("status_bar_height", "dimen", "android"), top = size == 0 ? 0 : v.getResources().getDimensionPixelSize(size);
                onLock = e.getY() < top * 1.25f && leafy() && v.getContext().getSystemService(KeyguardManager.class).isKeyguardLocked()
                    && v.getContext().getSystemService(android.os.PowerManager.class).isInteractive() && !bouncer();
            }
            if (Prefs.on("lock.sleep") && v.getContext().getSystemService(KeyguardManager.class).isKeyguardLocked() && onEmpty.is(e, dp(v, 60)) && awake && !bouncer() && (shade == null || !shade.shown()) && empty(v, e.getX(), e.getY())) sleep();
            if (!onLock) return k.proceed();
            x.quiet(() -> shade.pull(e, "tiles"));
            return true;
        });
        String[][] asks = {{"animateExpandNotificationsPanel", "open"}, {"animateExpandSettingsPanel", "tiles"}, {"toggleNotificationsPanel", "toggle"}};
        for (String[] a : asks) {
            x.around(Entry.find(queue, a[0]), k -> {
                if (!leafy()) return k.proceed();
                if (Prefs.context.getSystemService(KeyguardManager.class).isKeyguardLocked()) {
                    // The lock screen has the notifications itself.
                    if (bouncer()) return k.proceed();
                    shade.ask("tiles", true);
                } else shade.ask(a[1], Prefs.get("qs.style").equals("split"));
                return null;
            });
        }
        x.before(Entry.find(queue, "animateCollapsePanels", int.class, boolean.class), (self, a, r) -> { if (shade != null) shade.ask("close", false); });
        for (String m : new String[] {"onListenerConnected", "onNotificationPosted", "onNotificationRemoved", "onNotificationRankingUpdate"}) {
            x.after(Entry.find(heard, m), (self, a, r) -> {
                notes = (android.service.notification.NotificationListenerService) self;
                if (shade != null) {
                    shade.listener(notes);
                    shade.changed("notes");
                }
                if (live != null && a.length > 0 && a[0] instanceof android.service.notification.StatusBarNotification s) {
                    if (m.equals("onNotificationPosted")) live.posted(s); else live.removed(s);
                }
                if (lamps != null && a.length > 0 && a[0] instanceof android.service.notification.StatusBarNotification n) {
                    if (m.equals("onNotificationPosted")) lamps.posted(n, a.length > 1 && a[1] instanceof android.service.notification.NotificationListenerService.RankingMap r2 ? r2 : null);
                    else lamps.removed(n);
                }
            });
        }
        Prefs.onChange(() -> x.quiet(() -> {
            if (Prefs.get("qs.style").isEmpty() || Prefs.get("qs.style").equals("android") && shade == null) return;
            if (shade == null) {
                try {
                    shade = new org.leafy.app.Shade(Prefs.context);
                    shade.cover = veil;
                    veil.turned = shade::turned;
                } catch (LinkageError e) {
                    x.log(android.util.Log.WARN, Entry.TAG, "no panel", e);
                    return;
                }
                if (notes != null) shade.listener(notes);
            } else shade.settings();
        }));
    }

    private volatile Lamps lamps;
    private Veil veil;
    private boolean found;

    private void lights() {
        if (found) return;
        android.os.Bundle b = Prefs.context.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "lamps", null, null);
        // Empty: leafyd has not found yet.
        if (b == null || b.getString("glyph") == null) return;
        found = true;
        if (b.getString("glyph").equals("1")) lamps = new Lamps(x, Prefs.context);
    }

    private void quietly(Runnable r) { new Thread(() -> x.quiet(r::run), "leafy-lights").start(); }

    // What automations wait for

    private boolean listens;

    private void around() {
        if (listens || Prefs.get("auto.rules").isEmpty()) return;
        listens = true;
        Handler h = new Handler(quiet().getLooper());
        java.util.function.Consumer<String> say = w -> x.quiet(() -> Prefs.context.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "heard", w, null));
        android.net.ConnectivityManager net = Prefs.context.getSystemService(android.net.ConnectivityManager.class);
        net.registerNetworkCallback(new android.net.NetworkRequest.Builder().addTransportType(android.net.NetworkCapabilities.TRANSPORT_WIFI).build(), new android.net.ConnectivityManager.NetworkCallback() {
            @Override public void onAvailable(android.net.Network n) { h.postDelayed(() -> say.accept("wifi"), 1500); }
            @Override public void onLost(android.net.Network n) { h.postDelayed(() -> say.accept("wifi"), 1500); }
        }, h);
        Prefs.context.getSystemService(AudioManager.class).registerAudioDeviceCallback(new android.media.AudioDeviceCallback() {
            private boolean first = true;
            private boolean any(android.media.AudioDeviceInfo[] all) {
                for (var d : all) if (d.isSink()) switch (d.getType()) {
                    case android.media.AudioDeviceInfo.TYPE_WIRED_HEADPHONES, android.media.AudioDeviceInfo.TYPE_WIRED_HEADSET, android.media.AudioDeviceInfo.TYPE_USB_HEADSET,
                         android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, android.media.AudioDeviceInfo.TYPE_BLE_HEADSET -> { return true; }
                    default -> {}
                }
                return false;
            }
            @Override public void onAudioDevicesAdded(android.media.AudioDeviceInfo[] all) {
                // The first call only tells what was there before.
                if (!first && any(all)) say.accept("buds");
                first = false;
            }
            @Override public void onAudioDevicesRemoved(android.media.AudioDeviceInfo[] all) { if (any(all)) say.accept("nobuds"); }
        }, h);
    }

    private static android.os.HandlerThread quiet() {
        android.os.HandlerThread t = new android.os.HandlerThread("leafy-around");
        t.start();
        return t;
    }

    // What happens around

    private void events() {
        IntentFilter f = new IntentFilter(Intent.ACTION_TIME_TICK);
        f.addAction(Intent.ACTION_BATTERY_CHANGED);
        f.addAction(Intent.ACTION_SCREEN_ON);
        f.addAction(Intent.ACTION_SCREEN_OFF);
        f.addAction(Intent.ACTION_USER_PRESENT);
        Prefs.context.registerReceiver(new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) {
                switch (i.getAction()) {
                    case Intent.ACTION_BATTERY_CHANGED -> {
                        int now = 100 * i.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) / Math.max(1, i.getIntExtra(BatteryManager.EXTRA_SCALE, 100));
                        if (now != level) {
                            level = now;
                            if (Prefs.get("bar.battery").equals("text")) bars.forEach(SystemUi.this::arrange);
                        }
                    }
                    case Intent.ACTION_TIME_TICK -> wander();
                    case Intent.ACTION_SCREEN_ON, Intent.ACTION_SCREEN_OFF -> {
                        awake = i.getAction().equals(Intent.ACTION_SCREEN_ON);
                        if (!awake && second != null) second.dark();
                        shake();
                        handles.forEach(View::invalidate);
                    }
                    default -> handles.forEach(View::invalidate);
                }
            }
        }, f, Context.RECEIVER_NOT_EXPORTED);
    }

    private int step;

    /** Once a minute, a pixel or two: no point of the screen shines all day. */
    private void wander() {
        boolean on = Prefs.on("bar.burn_in");
        step = on ? step + 1 : 0;
        // Two periods without a common factor: every place gets its turn.
        int dx = on ? Math.abs(step % 12 - 6) - 3 : 0, dy = on ? Math.abs(step % 5 - 2) - 1 : 0;
        for (ViewGroup b : bars) {
            View v = b.findViewById(id(b, "status_bar_contents"));
            if (v != null) {
                v.setTranslationX(dx);
                v.setTranslationY(dy);
            }
        }
        for (View h : handles) {
            h.setTranslationX(dx * 2);
            h.setTranslationY(dy);
        }
    }

    // Shaking twice

    private boolean awake = true;
    private SensorEventListener listener;
    private android.os.PowerManager.WakeLock hold;
    private boolean inDark;

    private void shake() {
        SensorManager m = Prefs.context.getSystemService(SensorManager.class);
        boolean want = (awake || Prefs.on("gesture.shake_dark")) && !Prefs.get("gesture.shake").isEmpty() && !Prefs.get("gesture.shake").equals("none");
        // Set otherwise than when it began to listen: anew.
        if (want && listener != null && inDark != Prefs.on("gesture.shake_dark")) {
            m.unregisterListener(listener);
            listener = null;
            if (hold != null) { hold.release(); hold = null; }
        }
        if (want && listener == null) {
            // One that wakes the phone, where it has it.
            Sensor w = Prefs.on("gesture.shake_dark") ? m.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION, true) : null, s = w != null ? w : m.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION);
            if (s == null) return;
            listener = new SensorEventListener() {
                private int turns;
                private float last;
                private long since, done;

                /** Four quick turns along one axis: there, back, there, back. */
                @Override
                public void onSensorChanged(SensorEvent e) {
                    long now = SystemClock.elapsedRealtime();
                    float v = e.values[0];
                    float need = 6 + 2.2f * Prefs.number("gesture.shake_force", 5);
                    if (now - since > 900) turns = 0;
                    if (Math.abs(v) < need || turns > 0 && Math.signum(v) == Math.signum(last)) return;
                    if (turns == 0) since = now;
                    last = v;
                    if (++turns >= 4 && now - done > 1500) {
                        done = now;
                        turns = 0;
                        x.quiet(SystemUi.this::shaken);
                    }
                }

                @Override public void onAccuracyChanged(Sensor s, int a) {}
            };
            m.registerListener(listener, s, SensorManager.SENSOR_DELAY_UI);
            if (Prefs.on("gesture.shake_dark") && w == null) {
                hold = Prefs.context.getSystemService(android.os.PowerManager.class).newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "leafy:shake");
                hold.acquire();
            }
            inDark = Prefs.on("gesture.shake_dark");
        } else if (!want && listener != null) {
            m.unregisterListener(listener);
            listener = null;
            if (hold != null) { hold.release(); hold = null; }
        }
    }

    private boolean torch, acts;

    private void shaken() throws Throwable {
        Prefs.context.getSystemService(android.os.Vibrator.class).vibrate(android.os.VibrationEffect.createPredefined(android.os.VibrationEffect.EFFECT_HEAVY_CLICK));
        act(Prefs.get("gesture.shake"));
    }

    /** What a shake or a button was told to do. */
    private void act(String what) throws Throwable {
        Context c = Prefs.context;
        switch (what) {
            case "torch" -> {
                // Ours knows of the Glyph and the brightness.
                if (shade != null && shade.alive()) {
                    shade.press("torch");
                    return;
                }
                CameraManager m = c.getSystemService(CameraManager.class);
                for (String id : m.getCameraIdList()) {
                    if (Boolean.TRUE.equals(m.getCameraCharacteristics(id).get(android.hardware.camera2.CameraCharacteristics.FLASH_INFO_AVAILABLE))) {
                        m.setTorchMode(id, torch = !torch);
                        break;
                    }
                }
            }
            case "song" -> {
                AudioManager m = c.getSystemService(AudioManager.class);
                for (int a : new int[] {android.view.KeyEvent.ACTION_DOWN, android.view.KeyEvent.ACTION_UP}) m.dispatchMediaKeyEvent(new android.view.KeyEvent(a, android.view.KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE));
            }
            case "notes", "app" -> {
                String app = what.equals("notes") ? "org.leafy.notes" : Prefs.get("button.app").trim().split("[ ,]+")[0];
                Intent i = app.isEmpty() ? null : c.getPackageManager().getLaunchIntentForPackage(app);
                if (i == null) return;
                c.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                if (c.getSystemService(KeyguardManager.class).isKeyguardLocked()) Strip.unlock();
            }
            case "camera" -> c.startActivity(new Intent(android.provider.MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA_SECURE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            case "mute" -> {
                AudioManager m = c.getSystemService(AudioManager.class);
                m.setRingerMode(m.getRingerMode() == AudioManager.RINGER_MODE_NORMAL ? AudioManager.RINGER_MODE_VIBRATE : AudioManager.RINGER_MODE_NORMAL);
            }
            case "shot" -> {
                Class<?> h = Class.forName("com.android.internal.util.ScreenshotHelper");
                Object helper = h.getConstructor(Context.class).newInstance(c);
                Entry.find(h, "takeScreenshot", int.class, Handler.class, java.util.function.Consumer.class).invoke(helper, 0, main, null);
            }
            default -> {}
        }
    }
}
