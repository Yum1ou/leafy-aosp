package org.leafy.app;

import android.app.ActivityOptions;
import android.app.AlarmManager;
import android.app.KeyguardManager;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.RemoteInput;
import android.app.UiModeManager;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.Icon;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import android.hardware.display.DisplayManager;
import android.location.LocationManager;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.ConnectivityManager;
import android.net.wifi.WifiManager;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.os.UserHandle;
import android.provider.Settings;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.telephony.TelephonyManager;
import android.text.format.DateFormat;
import android.view.Display;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import java.io.File;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * LeafyUI's control centre with the notifications, inside Android's own
 * interface: it may do what the shade may, and it is drawn over the lock
 * screen too. The panel itself is Rust ({@code panel.rs}).
 */
public final class Shade implements SurfaceHolder.Callback {
    private final Context c;
    private final WindowManager wm;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Handler work;
    private final File config;
    private Bundle set = Bundle.EMPTY;
    private volatile long app;
    private FrameLayout root;
    private Surface view;
    private WindowManager.LayoutParams at;
    private int w, h, top, bottom;
    private boolean shown;
    /** {@code all}, or one half: {@code tiles}, {@code notes}. */
    private volatile String part = "all";
    private volatile NotificationListenerService listener;

    public Shade(Context context) {
        Context own = context.createDeviceProtectedStorageContext();
        c = context;
        wm = c.getSystemService(WindowManager.class);
        HandlerThread t = new HandlerThread("leafy-shade");
        t.start();
        work = new Handler(t.getLooper());
        File dir = new File(own.getFilesDir(), "leafy"), cache = new File(own.getCacheDir(), "leafy");
        cache.mkdirs();
        config = new File(dir, "config/leafyui/leafy.conf");
        set = Look.settings(c);
        Look.write(c, set, config);
        String locale = java.util.Locale.getDefault().toLanguageTag().replace('-', '_') + ".UTF-8";
        app = Native.start(this, "panel", "", new String[] {dir.getPath(), dir + "/config", dir + "/data", cache.getPath(), cache.getPath(), cache.getPath(), locale, java.util.TimeZone.getDefault().getID()});
        Native.visible(app, false);
        buds = new Buds(c, work, () -> changed("state"), k -> !"false".equals(set.getString(k)));
    }

    private final Buds buds;

    private volatile int worn;

    /** The interface went dark or light, or took other colours, since the last look. */
    private void colours() {
        int now = c.getColor(android.R.color.system_accent1_500) * 2 + (dark() ? 1 : 0);
        if (now == worn) return;
        worn = now;
        settings();
    }

    public boolean alive() { return app != 0; }

    public void settings() {
        work.post(() -> {
            set = Look.settings(c);
            if (Look.write(c, set, config) && app != 0) Native.look(app);
        });
    }

    public void listener(NotificationListenerService l) { listener = l; }

    /** {@code state} or {@code notes}: something there is new. */
    public void changed(String what) {
        if (shown) tell(what);
    }

    private void tell(String s) {
        long a = app;
        if (a != 0) Native.file(a, s);
    }

    /** {@code open}, {@code tiles}, {@code toggle} or {@code close}. */
    public void ask(String what, boolean split) {
        if (what.equals("close") && !shown) return;
        if (!what.equals("close")) part = split ? what.equals("tiles") ? "tiles" : "notes" : "all";
        colours();
        tell(what);
    }

    public boolean shown() { return shown; }

    /** A finger from the status bar: the sheet comes along. {@code which}: the part to show. */
    public void pull(MotionEvent e, String which) {
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            part = which;
            colours();
            // It has to know its size before it is seen.
            android.graphics.Rect b = wm.getMaximumWindowMetrics().getBounds();
            w = b.width();
            h = b.height();
            android.graphics.Insets i = wm.getMaximumWindowMetrics().getWindowInsets().getInsets(WindowInsets.Type.statusBars() | WindowInsets.Type.displayCutout());
            top = i.top;
            sizes();
        }
        touch(e);
    }

    private void touch(MotionEvent e) {
        long a = app;
        if (a == 0) return;
        int i = e.getActionIndex();
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> Native.touch(a, e.getPointerId(i), 0, e.getRawX(i), e.getRawY(i));
            case MotionEvent.ACTION_MOVE -> {
                for (int p = 0; p < e.getPointerCount(); p++) Native.touch(a, e.getPointerId(p), 1, e.getRawX(p), e.getRawY(p));
            }
            case MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> Native.touch(a, e.getPointerId(i), 2, e.getRawX(i), e.getRawY(i));
            case MotionEvent.ACTION_CANCEL -> {
                for (int p = 0; p < e.getPointerCount(); p++) Native.touch(a, e.getPointerId(p), 3, e.getRawX(p), e.getRawY(p));
            }
            default -> {}
        }
    }

    // The window

    void reveal() {
        main.post(() -> {
            if (shown) return;
            shown = true;
            if (root == null) make();
            root.setVisibility(View.VISIBLE);
            Native.visible(app, true);
            work.removeCallbacks(again);
            work.postDelayed(again, 1000);
        });
    }

    void hide() {
        main.post(() -> {
            shown = false;
            work.removeCallbacks(again);
            if (reply != null) endReply();
            if (root != null) root.setVisibility(View.GONE);
            Native.visible(app, false);
        });
    }

    private final Runnable again = new Runnable() {
        @Override public void run() {
            if (!shown) return;
            tell("state");
            work.postDelayed(this, 1000);
        }
    };

    private void make() {
        root = new FrameLayout(c) {
            @Override public boolean dispatchKeyEvent(KeyEvent e) {
                if (e.getKeyCode() == KeyEvent.KEYCODE_BACK) {
                    if (e.getAction() == KeyEvent.ACTION_UP) back();
                    return true;
                }
                return super.dispatchKeyEvent(e);
            }

            @Override protected void onAttachedToWindow() {
                super.onAttachedToWindow();
                var d = findOnBackInvokedDispatcher();
                if (d != null) d.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, Shade.this::back);
            }

            @Override public WindowInsets onApplyWindowInsets(WindowInsets i) {
                top = i.getInsets(WindowInsets.Type.statusBars() | WindowInsets.Type.displayCutout()).top;
                bottom = i.getInsets(WindowInsets.Type.navigationBars()).bottom;
                sizes();
                return WindowInsets.CONSUMED;
            }
        };
        view = new Surface();
        root.addView(view, new FrameLayout.LayoutParams(-1, -1));
        // STATUS_BAR_SUB_PANEL: over the bar and the lock screen, under the navigation.
        at = new WindowManager.LayoutParams(-1, -1, 2017,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, PixelFormat.TRANSLUCENT);
        at.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        at.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING | WindowManager.LayoutParams.SOFT_INPUT_STATE_UNCHANGED;
        at.setFitInsetsTypes(0);
        at.setTitle("LeafyShade");
        wm.addView(root, at);
    }

    private void back() {
        if (reply != null) endReply();
        else if (app != 0) Native.back(app);
    }

    void blur(String k) {
        main.post(() -> {
            if (root == null) return;
            float dp;
            try {
                dp = Float.parseFloat(set.getString("glass.blur", "24"));
            } catch (NumberFormatException e) {
                dp = 24;
            }
            float t = Float.parseFloat(k);
            int now = Math.round(dp * t * c.getResources().getDisplayMetrics().density);
            // The dim also makes SurfaceFlinger look at the blur again.
            int both = WindowManager.LayoutParams.FLAG_BLUR_BEHIND | WindowManager.LayoutParams.FLAG_DIM_BEHIND;
            at.flags = now > 0 ? at.flags | both : at.flags & ~both;
            at.setBlurBehindRadius(now);
            at.dimAmount = 0.2f * t;
            if (root.isAttachedToWindow()) wm.updateViewLayout(root, at);
        });
    }

    private final class Surface extends SurfaceView {
        Surface() {
            super(Shade.this.c);
            getHolder().setFormat(PixelFormat.TRANSLUCENT);
            setZOrderOnTop(true);
            getHolder().addCallback(Shade.this);
        }

        @Override public boolean onTouchEvent(MotionEvent e) {
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN) requestUnbufferedDispatch(e);
            touch(e);
            return true;
        }
    }

    private void sizes() {
        if (app != 0 && w > 0) Native.size(app, w, h, c.getResources().getDisplayMetrics().density, 0, top, 0, bottom);
    }

    @Override public void surfaceCreated(SurfaceHolder s) {}
    @Override public void surfaceDestroyed(SurfaceHolder s) { if (app != 0) Native.surface(app, null); }

    @Override
    public void surfaceChanged(SurfaceHolder s, int format, int width, int height) {
        w = width;
        h = height;
        if (app != 0) Native.surface(app, s.getSurface());
        sizes();
    }

    // What the panel asks for, from its own thread

    void feel(String what) { Feel.play(c, what); }
    void leave() { tell("close"); }
    void finish() {}
    void setKeyboard(boolean on) {}
    void setFull(boolean on) {}
    byte[] emoji(String s) { return Look.emoji(s); }

    /** The panel's thread ended: Android's own shade takes over. */
    void gone() {
        app = 0;
        main.post(() -> {
            shown = false;
            if (root != null) wm.removeViewImmediate(root);
            root = null;
        });
    }

    interface Ask<T> { T get() throws Exception; }

    /** Notifications that say only whose they are until somebody confirms who they are. */
    public interface Cover { boolean covered(String app); void ask(android.content.Context c, String app); }
    public volatile Cover cover;
    /** Covered or uncovered: read them anew. */
    public void turned() { if (shown) tell("notes"); }
    private boolean covered(StatusBarNotification n) { return cover != null && cover.covered(n.getPackageName()); }

    /** What a phone cannot tell is simply off. */
    static <T> T or(T otherwise, Ask<T> a) {
        try {
            T v = a.get();
            return v == null ? otherwise : v;
        } catch (Exception | LinkageError e) {
            return otherwise;
        }
    }

    /** A method that is not in the SDK: the first with this name and so many parameters. */
    static Object hidden(Object on, String name, Object... args) throws Exception {
        for (Class<?> k = on.getClass(); k != null; k = k.getSuperclass()) {
            for (Method m : k.getDeclaredMethods()) {
                if (!m.getName().equals(name) || m.getParameterCount() != args.length || !fits(m, args)) continue;
                m.setAccessible(true);
                try {
                    return m.invoke(on, args);
                } catch (InvocationTargetException e) {
                    throw e.getCause() instanceof Exception x ? x : e;
                }
            }
        }
        throw new NoSuchMethodException(name);
    }

    private static boolean fits(Method m, Object[] args) {
        Class<?>[] p = m.getParameterTypes();
        for (int i = 0; i < p.length; i++) {
            Object a = args[i];
            if (a == null) {
                if (p[i].isPrimitive()) return false;
            } else if (p[i].isPrimitive()) {
                if (p[i] == int.class && !(a instanceof Integer) || p[i] == boolean.class && !(a instanceof Boolean) || p[i] == float.class && !(a instanceof Float) || p[i] == long.class && !(a instanceof Long)) return false;
            } else if (!p[i].isInstance(a)) return false;
        }
        return true;
    }

    private Object service(String name) { return c.getSystemService(name); }
    private int global(String k) { return Settings.Global.getInt(c.getContentResolver(), k, 0); }

    private static String line(CharSequence s) {
        return s == null ? "" : s.toString().replace('\t', ' ').replace('\r', ' ').replace('\n', '\u001e').strip();
    }

    private PowerManager.WakeLock awake;
    private Boolean torch = false;
    private String torchId;
    /** The steps 0..4 as drawn, and how many the diode itself knows. */
    private int torchStep = 4, torchMost = 1, glyph;
    private boolean glyphs, steps;

    private Bundle leafy(String verb, String arg) { return or(null, () -> c.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), verb, arg, null)); }

    private void torch(int step) throws Exception {
        CameraManager m = c.getSystemService(CameraManager.class);
        if (torchId.isEmpty()) return;
        if (step > 0) torchStep = step;
        if (step == 0) m.setTorchMode(torchId, false);
        else if (torchMost > 1) m.turnOnTorchWithStrengthLevel(torchId, Math.max(1, Math.round(torchMost * step / 4f)));
        else {
            boolean was = torch;
            m.setTorchMode(torchId, true);
            // The camera's service sets its own brightness first.
            if (steps && (was || step < 4)) work.postDelayed(() -> leafy("heard", "torch " + step), was ? 0 : 180);
        }
    }

    private void glyph(int step) {
        glyph = step;
        leafy("heard", "glyph " + step);
        changed("state");
    }


    private void torchWatch() {
        if (torchId != null) return;
        torchId = or("", () -> {
            CameraManager m = c.getSystemService(CameraManager.class);
            for (String id : m.getCameraIdList()) {
                CameraCharacteristics k = m.getCameraCharacteristics(id);
                if (!Boolean.TRUE.equals(k.get(CameraCharacteristics.FLASH_INFO_AVAILABLE))) continue;
                Integer most = k.get(CameraCharacteristics.FLASH_INFO_STRENGTH_MAXIMUM_LEVEL);
                torchMost = most == null ? 1 : most;
                return id;
            }
            return "";
        });
        Bundle has = leafy("lamps", null);
        glyphs = has != null && "1".equals(has.getString("glyph"));
        steps = has != null && "1".equals(has.getString("torch"));
        if (!torchId.isEmpty()) c.getSystemService(CameraManager.class).registerTorchCallback(new CameraManager.TorchCallback() {
            @Override public void onTorchModeChanged(String id, boolean on) {
                if (id.equals(torchId)) torch = on;
                changed("state");
            }
        }, work);
    }

    private boolean wifi() { return or(false, () -> c.getSystemService(WifiManager.class).isWifiEnabled()); }
    private BluetoothAdapter bt() { return c.getSystemService(BluetoothManager.class).getAdapter(); }
    private boolean night() { return or(false, () -> (Boolean) hidden(service("color_display"), "isNightDisplayActivated")); }
    private boolean mic() { return or(false, () -> (Boolean) hidden(service("sensor_privacy"), "isSensorPrivacyEnabled", 1, 1)); }
    private boolean hotspot() { return or(0, () -> (Integer) hidden(c.getSystemService(WifiManager.class), "getWifiApState")) == 13; }
    private boolean dark() { return (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES; }
    private boolean invert() { return Settings.Secure.getInt(c.getContentResolver(), "accessibility_display_inversion_enabled", 0) == 1; }
    private boolean rotate() { return Settings.System.getInt(c.getContentResolver(), Settings.System.ACCELEROMETER_ROTATION, 0) == 1; }
    private boolean data() { return or(false, () -> c.getSystemService(TelephonyManager.class).isDataEnabled()); }
    /** The ringer's own mode: the public one also says "silent" for do not disturb. */
    private int ringer() { return or(AudioManager.RINGER_MODE_NORMAL, () -> (Integer) hidden(c.getSystemService(AudioManager.class), "getRingerModeInternal")); }
    private boolean dnd() { return global("zen_mode") != 0; }
    private boolean locked() { return c.getSystemService(KeyguardManager.class).isKeyguardLocked(); }

    String state(String unused) {
        torchWatch();
        colours();
        StringBuilder s = new StringBuilder();
        AudioManager audio = c.getSystemService(AudioManager.class);
        boolean wifi = wifi();
        put(s, "wifi", wifi);
        put(s, "ssid", !wifi ? "" : or("", () -> {
            String n = c.getSystemService(WifiManager.class).getConnectionInfo().getSSID().replace("\"", "");
            return n.contains("unknown ssid") ? "" : n;
        }));
        put(s, "bt", or(false, () -> bt().isEnabled()));
        put(s, "btname", or("", () -> {
            for (BluetoothDevice d : bt().getBondedDevices()) if ((Boolean) hidden(d, "isConnected")) return d.getAlias();
            return "";
        }));
        put(s, "data", data());
        put(s, "operator", or("", () -> c.getSystemService(TelephonyManager.class).getNetworkOperatorName()));
        put(s, "torch", torch || glyph > 0);
        put(s, "torchstep", torch ? torchStep : 0);
        put(s, "torchsteps", torchId.isEmpty() ? 0 : torchMost > 1 || steps ? 4 : 1);
        if (glyphs) put(s, "glyphstep", glyph);
        put(s, "hotspot", hotspot());
        put(s, "location", or(false, () -> c.getSystemService(LocationManager.class).isLocationEnabled()));
        put(s, "rotate", rotate());
        put(s, "night", night());
        put(s, "dnd", dnd());
        put(s, "awake", awake != null && awake.isHeld());
        put(s, "grid", "true".equals(set.getString("grid.on")));
        put(s, "saver", c.getSystemService(PowerManager.class).isPowerSaveMode());
        put(s, "plane", global("airplane_mode_on") == 1);
        put(s, "mic", mic());
        put(s, "invert", invert());
        put(s, "dark", dark());
        put(s, "muted", ringer() != AudioManager.RINGER_MODE_NORMAL);
        put(s, "volume", (float) audio.getStreamVolume(AudioManager.STREAM_MUSIC) / audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC));
        put(s, "bright", or(0.5f, this::bright));
        put(s, "alarm", or("", () -> {
            AlarmManager.AlarmClockInfo a = c.getSystemService(AlarmManager.class).getNextAlarmClock();
            return a == null ? "" : DateFormat.format(DateFormat.getBestDateTimePattern(java.util.Locale.getDefault(), DateFormat.is24HourFormat(c) ? "EEEHm" : "EEEhm"), a.getTriggerTime()).toString();
        }));
        BatteryManager b = c.getSystemService(BatteryManager.class);
        put(s, "battery", b.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY));
        put(s, "charging", b.isCharging());
        put(s, "wifilevel", !wifi ? 0 : or(4, () -> {
            WifiManager w = c.getSystemService(WifiManager.class);
            android.net.wifi.WifiInfo i = w.getConnectionInfo();
            return i.getNetworkId() == -1 && i.getRssi() <= -127 ? 0 : Math.max(1, w.calculateSignalLevel(i.getRssi()) * 4 / Math.max(1, w.getMaxSignalLevel()));
        }));
        put(s, "signal", or(-1, () -> {
            TelephonyManager t = c.getSystemService(TelephonyManager.class);
            return t.getSimState() != TelephonyManager.SIM_STATE_READY || global("airplane_mode_on") == 1 ? -1 : t.getSignalStrength() == null ? 0 : t.getSignalStrength().getLevel();
        }));
        put(s, "batterylook", set.getString("bar.battery", "percent"));
        put(s, "unseen", set.getString("bar.hide_icons", ""));
        put(s, "part", part);
        put(s, "history", Settings.Secure.getInt(c.getContentResolver(), "notification_history_enabled", 0) == 1);
        put(s, "locked", locked());
        put(s, "bare", "false".equals(set.getString("qs.bar")));
        put(s, "round", "true".equals(set.getString("qs.round")));
        List<MediaController> all = players();
        MediaController m = player(all);
        MediaMetadata d = m == null ? null : m.getMetadata();
        if (d != null) {
            PlaybackState p = m.getPlaybackState();
            boolean on = p != null && p.getState() == PlaybackState.STATE_PLAYING;
            long len = d.getLong(MediaMetadata.METADATA_KEY_DURATION);
            long pos = p == null ? 0 : p.getPosition() + (on ? (long) ((SystemClock.elapsedRealtime() - p.getLastPositionUpdateTime()) * p.getPlaybackSpeed()) : 0);
            put(s, "title", line(d.getText(MediaMetadata.METADATA_KEY_TITLE)));
            String by = line(d.getText(MediaMetadata.METADATA_KEY_ARTIST)), how = "false".equals(set.getString("qs.tone")) ? "" : or("", () -> Tone.of(c, m));
            put(s, "artist", how.isEmpty() ? by : by + "\u2063" + how);
            put(s, "playing", on);
            put(s, "art", art(d) != null);
            for (String k : new String[] {"shuffle", "like", "repeat"}) {
                PlaybackState.CustomAction x = extra(p, k);
                if (x != null) put(s, k, lit(m, x));
                else if (k.equals("like") && hearts(m)) put(s, k, d.getRating(MediaMetadata.METADATA_KEY_USER_RATING) != null && d.getRating(MediaMetadata.METADATA_KEY_USER_RATING).hasHeart() ? 1 : 0);
            }
            put(s, "pos", Math.max(0, pos) / 1000.0);
            put(s, "len", Math.max(0, len) / 1000.0);
            put(s, "players", all.size());
            put(s, "player", all.indexOf(m));
        }
        return s.toString();
    }

    private static void put(StringBuilder s, String k, Object v) {
        s.append(k).append('\t').append(v instanceof Boolean b ? b ? "1" : "0" : line(v.toString())).append('\n');
    }

    // Music

    /** Android has no common words for these: players name their buttons themselves. */
    public static PlaybackState.CustomAction extra(PlaybackState p, String what) {
        if (p == null) return null;
        String is = switch (what) {
            case "shuffle" -> ".*(shuffle|losow).*";
            case "repeat" -> ".*(repeat|loop|powtarz).*";
            default -> ".*(like|heart|love|favou?rite|collection|library|polub|ulubion|thumb.?s?.?up).*";
        };
        for (PlaybackState.CustomAction x : p.getCustomActions()) {
            String name = (x.getAction() + " " + x.getName()).toLowerCase(java.util.Locale.ROOT);
            if (name.matches(is) && !name.matches(".*(dislike|thumb.?s?.?down).*")) return x;
        }
        return null;
    }

    public static boolean hearts(MediaController m) {
        PlaybackState p = m.getPlaybackState();
        return m.getRatingType() == android.media.Rating.RATING_HEART && p != null && (p.getActions() & PlaybackState.ACTION_SET_RATING) != 0;
    }

    /** Is it on? Leafy's own say so; of others the picture's name and the offered action tell. */
    private int lit(MediaController m, PlaybackState.CustomAction x) { return lit(c, m, x); }

    public static int lit(Context c, MediaController m, PlaybackState.CustomAction x) {
        if (x.getExtras() != null && x.getExtras().containsKey("org.leafy.on")) return x.getExtras().getInt("org.leafy.on");
        String icon = or("", () -> c.getPackageManager().getResourcesForApplication(m.getPackageName()).getResourceEntryName(x.getIcon()));
        String all = (x.getAction() + " " + x.getName() + " " + icon).toLowerCase(java.util.Locale.ROOT);
        if (all.matches(".*(repeat|loop).?(one|1|track|song).*")) return 2;
        return all.matches(".*(remove|unlike|undo|disable|turn.?off|usuń|wyłącz|_filled|_fill\\b|_on\\b|_active|_selected|_enabled|_checked).*") ? 1 : 0;
    }

    private android.media.session.MediaSession.Token chosen;

    private List<MediaController> players() {
        return or(Collections.emptyList(), () -> {
            List<MediaController> out = new ArrayList<>();
            for (MediaController m : c.getSystemService(MediaSessionManager.class).getActiveSessions(null)) if (m.getMetadata() != null && m.getMetadata().getText(MediaMetadata.METADATA_KEY_TITLE) != null) out.add(m);
            return out;
        });
    }

    private MediaController player(List<MediaController> all) {
        for (MediaController m : all) if (m.getSessionToken().equals(chosen)) return m;
        for (MediaController m : all) if (m.getPlaybackState() != null && m.getPlaybackState().getState() == PlaybackState.STATE_PLAYING) return m;
        return all.isEmpty() ? null : all.get(0);
    }

    // Brightness: the eye's scale (HLG) on the screen's

    private Display display() { return c.getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY); }

    private float bright() throws Exception {
        Object i = hidden(display(), "getBrightnessInfo");
        float v = i.getClass().getField("brightness").getFloat(i), lo = i.getClass().getField("brightnessMinimum").getFloat(i), hi = i.getClass().getField("brightnessMaximum").getFloat(i);
        float n = Math.max(0, Math.min(1, (v - lo) / (hi - lo))) * 12;
        return n <= 1 ? (float) Math.sqrt(n) * 0.5f : 0.17883277f * (float) Math.log(n - 0.28466892f) + 0.55991073f;
    }

    private void bright(float g, boolean last) throws Exception {
        Object i = hidden(display(), "getBrightnessInfo");
        float lo = i.getClass().getField("brightnessMinimum").getFloat(i), hi = i.getClass().getField("brightnessMaximum").getFloat(i);
        float n = g <= 0.5f ? (g / 0.5f) * (g / 0.5f) : (float) Math.exp((g - 0.55991073f) / 0.17883277f) + 0.28466892f;
        hidden(c.getSystemService(DisplayManager.class), last ? "setBrightness" : "setTemporaryBrightness", Display.DEFAULT_DISPLAY, lo + (hi - lo) * Math.max(0, Math.min(1, n / 12)));
    }

    private float wanted;
    private final Runnable keep = () -> or(null, () -> {
        bright(wanted, true);
        return null;
    });

    // Notifications

    private final Map<String, Integer> ids = new HashMap<>();
    private final Map<Integer, StatusBarNotification> notes = new HashMap<>();
    private int next = 1;

    String notes(String unused) {
        NotificationListenerService l = listener;
        if (l == null || part.equals("tiles")) return "";
        StringBuilder out = new StringBuilder();
        synchronized (notes) {
            notes.clear();
            StatusBarNotification[] all = or(new StatusBarNotification[0], l::getActiveNotifications);
            NotificationListenerService.RankingMap map = l.getCurrentRanking();
            Map<String, StatusBarNotification> by = new HashMap<>();
            Map<String, Integer> groups = new HashMap<>();
            for (StatusBarNotification n : all) {
                by.put(n.getKey(), n);
                if (!summary(n)) groups.merge(n.getGroupKey(), 1, Integer::sum);
            }
            boolean locked = locked(), secret = locked && Settings.Secure.getInt(c.getContentResolver(), "lock_screen_allow_private_notifications", 1) == 0;
            for (String key : map == null ? by.keySet().toArray(new String[0]) : map.getOrderedKeys()) {
                StatusBarNotification n = by.get(key);
                if (n == null || summary(n) && groups.containsKey(n.getGroupKey())) continue;
                var r = new NotificationListenerService.Ranking();
                if (map != null && map.getRanking(key, r) && (r.isSuspended() || r.getImportance() == NotificationManager.IMPORTANCE_NONE
                    || locked && r.getImportance() <= NotificationManager.IMPORTANCE_MIN)) continue;
                Notification o = n.getNotification();
                Bundle x = o.extras;
                // What plays has its own tile.
                if (x.containsKey(Notification.EXTRA_MEDIA_SESSION)) continue;
                int id = ids.computeIfAbsent(key, k -> next++);
                notes.put(id, n);
                boolean veil = covered(n), hide = veil || secret || locked && o.visibility == Notification.VISIBILITY_SECRET;
                String title = line(x.getCharSequence(Notification.EXTRA_TITLE)), body = text(o);
                if (title.isEmpty()) {
                    title = body;
                    body = "";
                }
                String app = or(n.getPackageName(), () -> c.getPackageManager().getApplicationLabel(c.getPackageManager().getApplicationInfo(n.getPackageName(), 0)).toString());
                StringBuilder acts = new StringBuilder();
                if (o.actions != null && !hide) for (Notification.Action a : o.actions) acts.append(line(a.title)).append('\u001f');
                out.append(id).append('\t').append(line(app)).append('\t').append(when(o.when)).append('\t').append(hide ? line(app) : title).append('\t').append(veil ? c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl") ? "Dotknij, aby zobaczyć" : "Tap to see it" : hide ? "" : body)
                    .append('\t').append(n.isClearable() ? 1 : 0).append('\t').append(acts).append('\n');
            }
        }
        return out.toString();
    }

    private static boolean summary(StatusBarNotification n) { return n.isGroup() && (n.getNotification().flags & Notification.FLAG_GROUP_SUMMARY) != 0; }

    private String text(Notification o) {
        Bundle x = o.extras;
        CharSequence[] lines = x.getCharSequenceArray(Notification.EXTRA_TEXT_LINES);
        if (lines != null && lines.length > 0) return line(String.join("\n", lines));
        Notification.Style style = o.extras.containsKey(Notification.EXTRA_MESSAGES) ? or(null, () -> Notification.Builder.recoverBuilder(c, o).getStyle()) : null;
        if (style instanceof Notification.MessagingStyle said && !said.getMessages().isEmpty()) {
            StringBuilder s = new StringBuilder();
            var all = said.getMessages();
            for (var m : all.subList(Math.max(0, all.size() - 4), all.size())) {
                if (s.length() > 0) s.append('\n');
                if (said.isGroupConversation() && m.getSenderPerson() != null && m.getSenderPerson().getName() != null) s.append(m.getSenderPerson().getName()).append(": ");
                s.append(m.getText());
            }
            return line(s);
        }
        CharSequence big = x.getCharSequence(Notification.EXTRA_BIG_TEXT);
        return line(big != null && big.length() > 0 ? big : x.getCharSequence(Notification.EXTRA_TEXT));
    }

    private static String when(long t) {
        long min = (System.currentTimeMillis() - t) / 60000;
        if (t <= 0 || min < 1) return "";
        return min < 60 ? min + " min" : min < 24 * 60 ? min / 60 + " h" : min / 1440 + " d";
    }

    private static Bitmap art(MediaMetadata d) {
        Bitmap b = d.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
        return b != null ? b : d.getBitmap(MediaMetadata.METADATA_KEY_ART);
    }

    /** The picture of what plays, cut to a square. */
    byte[] cover(String unused) {
        MediaController m = player(players());
        MediaMetadata t = m == null ? null : m.getMetadata();
        Bitmap b = t == null ? null : art(t);
        if (b == null) return null;
        if (b.getConfig() == Bitmap.Config.HARDWARE) b = b.copy(Bitmap.Config.ARGB_8888, false);
        int d = Math.round(56 * c.getResources().getDisplayMetrics().density), side = Math.min(b.getWidth(), b.getHeight()), x = (b.getWidth() - side) / 2, y = (b.getHeight() - side) / 2;
        Bitmap to = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
        // In halves first: a large picture made small at once glitters.
        while (side > 2 * d) {
            b = Bitmap.createScaledBitmap(b, b.getWidth() / 2, b.getHeight() / 2, true);
            side /= 2;
            x /= 2;
            y /= 2;
        }
        new Canvas(to).drawBitmap(b, new android.graphics.Rect(x, y, x + side, y + side), new android.graphics.Rect(0, 0, d, d), new Paint(Paint.FILTER_BITMAP_FLAG));
        java.nio.ByteBuffer out = java.nio.ByteBuffer.allocate(d * d * 4);
        to.copyPixelsToBuffer(out);
        return out.array();
    }

    /** The sender's picture, or the app's sign on a disc of the theme's colour. */
    byte[] noteIcon(String id) {
        StatusBarNotification n;
        synchronized (notes) { n = notes.get(Integer.parseInt(id)); }
        if (n == null) return null;
        int d = Math.round(48 * c.getResources().getDisplayMetrics().density);
        Bitmap b = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
        Canvas k = new Canvas(b);
        Icon large = n.getNotification().getLargeIcon();
        Drawable pic = large == null || covered(n) ? null : or(null, () -> large.loadDrawable(c));
        if (pic != null) {
            pic.setBounds(0, 0, d, d);
            pic.draw(k);
            Paint cut = new Paint(Paint.ANTI_ALIAS_FLAG);
            cut.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.DST_OUT));
            android.graphics.Path out = Look.shape(set.getString("home.shape", "circle"), d);
            out.toggleInverseFillType();
            k.drawPath(out, cut);
        } else {
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
            p.setColor(c.getColor(dark() ? android.R.color.system_accent1_700 : android.R.color.system_accent1_100));
            k.drawPath(Look.shape(set.getString("home.shape", "circle"), d), p);
            Drawable i = covered(n) ? new Padlock(d / 2, 0) : or(null, () -> n.getNotification().getSmallIcon().loadDrawable(c));
            if (i == null) return null;
            i.setTint(c.getColor(dark() ? android.R.color.system_accent1_100 : android.R.color.system_accent1_700));
            // Leafy's own signs are drawn with room for a launcher's mask.
            int m = n.getPackageName().startsWith("org.leafy.") ? -d / 10 : d / 4;
            i.setBounds(m, m, d - m, d - m);
            i.draw(k);
        }
        java.nio.ByteBuffer out = java.nio.ByteBuffer.allocate(d * d * 4);
        b.copyPixelsToBuffer(out);
        b.recycle();
        return out.array();
    }

    private void send(PendingIntent p, Intent fill) throws PendingIntent.CanceledException {
        Bundle o = ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle();
        p.send(c, 0, fill, null, null, null, o);
    }

    private void start(Intent i) {
        unlocked(() -> c.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)));
    }

    private android.content.BroadcastReceiver opened;

    /** Now, or once the owner has unlocked the phone. */
    private void unlocked(Runnable then) {
        tell("close");
        if (!locked()) {
            then.run();
            return;
        }
        if (opened != null) c.unregisterReceiver(opened);
        long until = SystemClock.elapsedRealtime() + 30_000;
        opened = new android.content.BroadcastReceiver() {
            @Override public void onReceive(Context x, Intent i) {
                c.unregisterReceiver(this);
                opened = null;
                if (SystemClock.elapsedRealtime() < until) then.run();
            }
        };
        c.registerReceiver(opened, new android.content.IntentFilter(Intent.ACTION_USER_PRESENT), null, work, Context.RECEIVER_EXPORTED);
        or(null, () -> {
            Object wms = Class.forName("android.view.WindowManagerGlobal").getMethod("getWindowManagerService").invoke(null);
            return hidden(wms, "dismissKeyguard", null, null);
        });
    }

    /** What a thief would turn off first. */
    private static final java.util.Set<String> OWNER = java.util.Set.of("wifi", "bt", "data", "hotspot", "location", "plane", "mic");

    // Tiles

    void act(String what) {
        work.post(() -> {
            try {
                String[] a = what.split(" ");
                act(a, what);
            } catch (Exception | LinkageError e) {
                android.util.Log.w("leafy", "shade: " + what, e);
            }
        });
    }

    private void act(String[] a, String what) throws Exception {
        AudioManager audio = c.getSystemService(AudioManager.class);
        switch (a[0]) {
            case "volume" -> {
                int max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC), v = Math.round(Float.parseFloat(a[1]) * max);
                if (v != audio.getStreamVolume(AudioManager.STREAM_MUSIC)) audio.setStreamVolume(AudioManager.STREAM_MUSIC, v, 0);
            }
            case "bright" -> {
                wanted = Float.parseFloat(a[1]);
                bright(wanted, false);
                work.removeCallbacks(keep);
                work.postDelayed(keep, 180);
            }
            case "tile" -> {
                tile(a[1]);
                work.postDelayed(() -> changed("state"), 350);
            }
            case "more" -> more(a[1]);
            case "torch" -> torch(Integer.parseInt(a[1]));
            case "glyph" -> glyph(Integer.parseInt(a[1]));
            case "settings" -> start(new Intent(Settings.ACTION_SETTINGS));
            case "power" -> {
                tell("close");
                Object wms = Class.forName("android.view.WindowManagerGlobal").getMethod("getWindowManagerService").invoke(null);
                hidden(wms, "showGlobalActions");
            }
            case "prev", "play", "next", "seek", "player", "extra" -> {
                MediaController m = player(players());
                if (m == null) return;
                MediaController.TransportControls t = m.getTransportControls();
                switch (a[0]) {
                    case "prev" -> t.skipToPrevious();
                    case "next" -> t.skipToNext();
                    case "extra" -> {
                        PlaybackState.CustomAction x = extra(m.getPlaybackState(), a[1]);
                        if (x != null) t.sendCustomAction(x, x.getExtras());
                        else if (hearts(m)) {
                            android.media.Rating r = m.getMetadata().getRating(MediaMetadata.METADATA_KEY_USER_RATING);
                            t.setRating(android.media.Rating.newHeartRating(r == null || !r.hasHeart()));
                        }
                    }
                    case "seek" -> t.seekTo(Long.parseLong(a[1]));
                    case "player" -> {
                        tell("close");
                        if (m.getSessionActivity() != null) send(m.getSessionActivity(), null);
                        else start(c.getPackageManager().getLaunchIntentForPackage(m.getPackageName()));
                    }
                    default -> {
                        if (m.getPlaybackState() != null && m.getPlaybackState().getState() == PlaybackState.STATE_PLAYING) t.pause();
                        else t.play();
                    }
                }
                work.postDelayed(() -> changed("state"), 300);
            }
            case "choose" -> {
                List<MediaController> all = players();
                int i = Integer.parseInt(a[1]);
                if (i < all.size()) chosen = all.get(i).getSessionToken();
                changed("state");
            }
            case "unlock" -> unlocked(() -> {});
            case "scan" -> scan(a[1]);
            case "join" -> join(a[1], Integer.parseInt(a[2]));
            case "buds" -> {
                Object o;
                synchronized (found) { o = Integer.parseInt(a[1]) < found.size() ? found.get(Integer.parseInt(a[1])) : null; }
                if (o instanceof BluetoothDevice d && !locked()) buds.mode(d, Integer.parseInt(a[2]));
            }
            case "history" -> start(new Intent("android.settings.NOTIFICATION_HISTORY"));
            case "clear" -> listener.cancelAllNotifications();
            case "dismiss" -> {
                StatusBarNotification n = note(a[1]);
                if (n != null) listener.cancelNotification(n.getKey());
            }
            case "about" -> {
                StatusBarNotification n = note(a[1]);
                if (n != null) start(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, n.getPackageName()));
            }
            case "open" -> {
                StatusBarNotification n = note(a[1]);
                if (n == null) return;
                if (covered(n) && !locked()) {
                    main.post(() -> cover.ask(c, n.getPackageName()));
                    return;
                }
                Notification o = n.getNotification();
                PendingIntent p = o.contentIntent;
                if (p == null) return;
                tell("close");
                send(p, null);
                if ((o.flags & Notification.FLAG_AUTO_CANCEL) != 0) listener.cancelNotification(n.getKey());
            }
            case "do" -> {
                StatusBarNotification n = note(a[1]);
                if (n == null) return;
                Notification.Action x = n.getNotification().actions[Integer.parseInt(a[2])];
                RemoteInput free = null;
                if (x.getRemoteInputs() != null) for (RemoteInput r : x.getRemoteInputs()) if (r.getAllowFreeFormInput()) free = r;
                if (free != null) {
                    RemoteInput in = free;
                    main.post(() -> askReply(x, in));
                    return;
                }
                if (x.actionIntent.isActivity()) tell("close");
                send(x.actionIntent, null);
            }
            default -> android.util.Log.w("leafy", "shade: what is " + what);
        }
    }

    private StatusBarNotification note(String id) {
        synchronized (notes) { return notes.get(Integer.parseInt(id)); }
    }

    /** A tile pressed from elsewhere: by a button of the phone, a shake. */
    public void press(String k) {
        work.post(() -> or(null, () -> {
            torchWatch();
            tile(k);
            return null;
        }));
    }

    private void tile(String k) throws Exception {
        if (OWNER.contains(k) && c.getSystemService(KeyguardManager.class).isDeviceLocked()) {
            unlocked(() -> or(null, () -> {
                tile(k);
                return null;
            }));
            return;
        }
        PowerManager power = c.getSystemService(PowerManager.class);
        switch (k) {
            case "wifi" -> c.getSystemService(WifiManager.class).setWifiEnabled(!wifi());
            case "bt" -> hidden(bt(), bt().isEnabled() ? "disable" : "enable");
            case "data" -> {
                TelephonyManager t = c.getSystemService(TelephonyManager.class);
                t.setDataEnabled(!t.isDataEnabled());
            }
            case "torch" -> {
                String what = glyphs ? set.getString("glyph.torch", "flash") : "flash";
                boolean on = !torch && glyph == 0;
                if (torch || on && !what.equals("glyph")) torch(on ? torchStep : 0);
                if (glyph > 0 || on && !what.equals("flash")) glyph(on ? 4 : 0);
            }
            case "hotspot" -> {
                Object t = service("tethering");
                if (hotspot()) hidden(t, "stopTethering", 0);
                else {
                    Class<?> cb = Class.forName("android.net.TetheringManager$StartTetheringCallback");
                    Object none = java.lang.reflect.Proxy.newProxyInstance(cb.getClassLoader(), new Class<?>[] {cb}, (p, m, x) -> m.getName().equals("hashCode") ? 1 : m.getName().equals("equals") ? p == x[0] : null);
                    hidden(t, "startTethering", 0, (java.util.concurrent.Executor) work::post, none);
                }
                work.postDelayed(() -> changed("state"), 2500);
            }
            case "location" -> {
                LocationManager l = c.getSystemService(LocationManager.class);
                hidden(l, "setLocationEnabledForUser", !l.isLocationEnabled(), android.os.Process.myUserHandle());
            }
            case "rotate" -> Settings.System.putInt(c.getContentResolver(), Settings.System.ACCELEROMETER_ROTATION, rotate() ? 0 : 1);
            case "night" -> hidden(service("color_display"), "setNightDisplayActivated", !night());
            case "dnd" -> {
                NotificationManager n = c.getSystemService(NotificationManager.class);
                int to = dnd() ? 0 : 1;
                try {
                    hidden(n, "setZenMode", to, null, "leafy", true);
                } catch (NoSuchMethodException e) {
                    hidden(n, "setZenMode", to, null, "leafy");
                }
            }
            case "awake" -> {
                if (awake == null) awake = power.newWakeLock(PowerManager.SCREEN_BRIGHT_WAKE_LOCK | PowerManager.ACQUIRE_CAUSES_WAKEUP, "leafy:awake");
                if (awake.isHeld()) awake.release();
                else awake.acquire(4 * 3600_000L);
            }
            case "grid" -> {
                put("grid.on", String.valueOf(!"true".equals(set.getString("grid.on"))));
            }
            case "saver" -> hidden(power, "setPowerSaveModeEnabled", !power.isPowerSaveMode());
            case "plane" -> hidden(c.getSystemService(ConnectivityManager.class), "setAirplaneMode", global("airplane_mode_on") != 1);
            case "mic" -> hidden(service("sensor_privacy"), "setSensorPrivacy", 1, 1, !mic());
            case "invert" -> Settings.Secure.putInt(c.getContentResolver(), "accessibility_display_inversion_enabled", invert() ? 0 : 1);
            case "theme" -> hidden(c.getSystemService(UiModeManager.class), "setNightModeActivated", !dark());
            case "mute" -> {
                hidden(c.getSystemService(AudioManager.class), "setRingerModeInternal", ringer() == AudioManager.RINGER_MODE_NORMAL ? AudioManager.RINGER_MODE_VIBRATE : AudioManager.RINGER_MODE_NORMAL);
            }
            case "lock" -> {
                tell("close");
                Object wms = Class.forName("android.view.WindowManagerGlobal").getMethod("getWindowManagerService").invoke(null);
                hidden(wms, "lockNow", (Object) null);
                hidden(power, "goToSleep", SystemClock.uptimeMillis());
            }
            case "shot" -> {
                tell("close");
                main.postDelayed(() -> or(null, () -> {
                    Class<?> h = Class.forName("com.android.internal.util.ScreenshotHelper");
                    hidden(h.getConstructor(Context.class).newInstance(c), "takeScreenshot", 0, main, null);
                    return null;
                }), 550);
            }
            case "alarm" -> start(new Intent(android.provider.AlarmClock.ACTION_SHOW_ALARMS));
            case "calc" -> start(Intent.makeMainSelectorActivity(Intent.ACTION_MAIN, Intent.CATEGORY_APP_CALCULATOR));
            default -> more(k);
        }
    }

    private void put(String key, String value) {
        Bundle to = new Bundle();
        to.putString("value", value);
        c.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "put", key, to);
        set = Look.settings(c);
        changed("state");
    }

    private static final String[] SHARES = {"25", "50", "75"};

    /** A tile held: its page in the settings. */
    private void more(String k) {
        String page = switch (k) {
            case "grid" -> "org.leafy.settings.Bar";
            case "wifi" -> Settings.ACTION_WIFI_SETTINGS;
            case "bt" -> Settings.ACTION_BLUETOOTH_SETTINGS;
            case "data" -> Settings.ACTION_DATA_USAGE_SETTINGS;
            case "hotspot" -> "com.android.settings.WIFI_TETHER_SETTINGS";
            case "location" -> Settings.ACTION_LOCATION_SOURCE_SETTINGS;
            case "night" -> Settings.ACTION_NIGHT_DISPLAY_SETTINGS;
            case "dnd" -> "android.settings.ZEN_MODE_SETTINGS";
            case "saver" -> Settings.ACTION_BATTERY_SAVER_SETTINGS;
            case "plane" -> Settings.ACTION_AIRPLANE_MODE_SETTINGS;
            case "mute" -> Settings.ACTION_SOUND_SETTINGS;
            case "mic" -> Settings.ACTION_PRIVACY_SETTINGS;
            case "invert" -> Settings.ACTION_ACCESSIBILITY_SETTINGS;
            case "alarm" -> android.provider.AlarmClock.ACTION_SHOW_ALARMS;
            default -> Settings.ACTION_DISPLAY_SETTINGS;
        };
        start(page.startsWith("org.leafy.") ? new Intent().setClassName("org.leafy.settings", page) : new Intent(page));
    }

    // The small lists of networks and devices

    private final List<Object> found = new ArrayList<>();
    private final Map<String, BluetoothDevice> fresh = new java.util.LinkedHashMap<>();
    private android.content.BroadcastReceiver seeker;

    private void scan(String k) {
        if (seeker != null) {
            c.unregisterReceiver(seeker);
            seeker = null;
            or(null, () -> bt().cancelDiscovery());
        }
        synchronized (fresh) { fresh.clear(); }
        if (k.equals("wifi")) or(null, () -> c.getSystemService(WifiManager.class).startScan());
        if (!k.equals("bt")) return;
        seeker = new android.content.BroadcastReceiver() {
            @Override public void onReceive(Context x, Intent i) {
                BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice.class);
                if (d != null && d.getBondState() != BluetoothDevice.BOND_BONDED && !android.text.TextUtils.isEmpty(d.getName())) synchronized (fresh) { fresh.put(d.getAddress(), d); }
            }
        };
        android.content.IntentFilter f = new android.content.IntentFilter(BluetoothDevice.ACTION_FOUND);
        f.addAction(BluetoothDevice.ACTION_NAME_CHANGED);
        c.registerReceiver(seeker, f, Context.RECEIVER_EXPORTED);
        or(null, () -> bt().startDiscovery());
    }

    private static String safety(android.net.wifi.ScanResult r) {
        String s = r.capabilities;
        return s.contains("EAP") ? "eap" : s.contains("PSK") ? "psk" : s.contains("SAE") ? "sae" : s.contains("WEP") ? "wep" : s.contains("OWE") ? "owe" : "open";
    }

    /** {@code number, name, about, level, flags}: connected, locked, new. */
    String near(String k) {
        boolean pl = c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
        StringBuilder s = new StringBuilder();
        if (k.equals("saver")) {
            String[] names = pl ? new String[] {"Ciemny motyw", "Ciemniejszy ekran", "Bez ekranu zawsze włączonego", "Nieruchoma tapeta", "Bez rozmycia", "Bez animacji", "Wolniejszy procesor", "Usypiaj aplikacje w tle", "Lokalizacja tylko na ekranie", "Bez szukania urządzeń", "Bez 5G", "Oszczędzaj dane", "Bez wibracji", "Bez budzenia gestami"}
                : new String[] {"Dark theme", "Darker screen", "No always-on display", "Still wallpaper", "No blur", "No animations", "Slower processor", "Put apps in the background to sleep", "Location only on the screen", "No scanning for devices", "No 5G", "Save data", "No vibration", "No waking by gestures"};
            for (int i = 0; i < SAVES.length; i++) s.append(i).append('\t').append(names[i]).append("\t\t-1\t").append("true".equals(set.getString(SAVES[i])) ? "c" : "").append('\n');
            return s.toString();
        }
        if (k.equals("grid")) {
            String[] names = pl ? new String[] {"Ćwierć", "Połowa", "Trzy czwarte"} : new String[] {"A quarter", "Half", "Three quarters"};
            for (int i = 0; i < 3; i++) s.append(i).append('\t').append(names[i]).append('\t').append(SHARES[i]).append("%\t-1\t").append(SHARES[i].equals(set.getString("grid.share")) ? "c" : "").append('\n');
            return s.toString();
        }
        List<Object> all = new ArrayList<>();
        if (k.equals("wifi")) or(null, () -> {
            WifiManager w = c.getSystemService(WifiManager.class);
            if (!w.isWifiEnabled()) return null;
            Map<String, android.net.wifi.WifiConfiguration> known = new HashMap<>();
            for (android.net.wifi.WifiConfiguration o : w.getConfiguredNetworks()) known.put(o.SSID, o);
            String now = w.getConnectionInfo().getNetworkId() >= 0 ? w.getConnectionInfo().getSSID() : "";
            Map<String, android.net.wifi.ScanResult> best = new HashMap<>();
            for (android.net.wifi.ScanResult r : w.getScanResults()) {
                if (android.text.TextUtils.isEmpty(r.SSID)) continue;
                android.net.wifi.ScanResult was = best.get(r.SSID);
                if (was == null || r.level > was.level) best.put(r.SSID, r);
            }
            List<android.net.wifi.ScanResult> rows = new ArrayList<>(best.values());
            java.util.function.ToIntFunction<android.net.wifi.ScanResult> rank = r -> ('"' + r.SSID + '"').equals(now) ? 0 : known.containsKey('"' + r.SSID + '"') ? 1 : 2;
            rows.sort((a, b) -> rank.applyAsInt(a) != rank.applyAsInt(b) ? rank.applyAsInt(a) - rank.applyAsInt(b) : b.level - a.level);
            for (android.net.wifi.ScanResult r : rows) {
                int n = rank.applyAsInt(r);
                boolean open = safety(r).equals("open") || safety(r).equals("owe");
                String about = n == 0 ? pl ? "Połączono" : "Connected" : n == 1 ? pl ? "Zapisana" : "Saved" : open ? pl ? "Bez hasła" : "Open" : "";
                s.append(all.size()).append('\t').append(line(r.SSID)).append('\t').append(about).append('\t').append(w.calculateSignalLevel(r.level) * 4 / Math.max(1, w.getMaxSignalLevel())).append('\t').append(n == 0 ? "c" : "").append(open ? "" : "l").append('\n');
                all.add(n < 2 ? known.get('"' + r.SSID + '"') : r);
            }
            return null;
        });
        else or(null, () -> {
            if (!bt().isEnabled()) return null;
            List<BluetoothDevice> rows = new ArrayList<>(bt().getBondedDevices());
            java.util.function.Predicate<BluetoothDevice> on = d -> or(false, () -> (Boolean) hidden(d, "isConnected"));
            rows.sort((a, b) -> Boolean.compare(on.test(b), on.test(a)));
            for (BluetoothDevice d : rows) {
                boolean is = on.test(d);
                int left = is ? or(-1, () -> (Integer) hidden(d, "getBatteryLevel")) : -1;
                String[] more = is ? buds.of(d) : new String[] {"", ""};
                String about = !is ? "" : !more[0].isEmpty() ? more[0] : (pl ? "Połączono" : "Connected") + (left >= 0 ? " · " + left + "%" : "");
                s.append(all.size()).append('\t').append(line(d.getAlias())).append('\t').append(about).append('\t').append(left).append('\t').append(is ? "c" + more[1] : "").append('\n');
                all.add(d);
            }
            synchronized (fresh) {
                for (BluetoothDevice d : fresh.values()) {
                    if (d.getBondState() == BluetoothDevice.BOND_BONDED) continue;
                    s.append(all.size()).append('\t').append(line(d.getName())).append("\t\t-1\tn\n");
                    all.add(d);
                }
            }
            return null;
        });
        synchronized (found) {
            found.clear();
            found.addAll(all);
        }
        return s.toString();
    }

    private static final String[] SAVES = {"saver.dark", "saver.dim", "saver.aod", "saver.wall", "saver.blur", "saver.anim", "saver.slow", "saver.sleep", "saver.place", "saver.scan", "saver.nr", "saver.data", "saver.vibration", "saver.wake"};

    private void join(String k, int i) throws Exception {
        if (k.equals("saver")) {
            put(SAVES[i], String.valueOf(!"true".equals(set.getString(SAVES[i]))));
            return;
        }
        if (k.equals("grid")) {
            put("grid.share", SHARES[i]);
            put("grid.on", "true");
            return;
        }
        Object o;
        synchronized (found) {
            if (i >= found.size()) return;
            o = found.get(i);
        }
        if (locked()) return;
        WifiManager w = c.getSystemService(WifiManager.class);
        if (o instanceof BluetoothDevice d) {
            if (d.getBondState() != BluetoothDevice.BOND_BONDED) {
                // Android asks about the code over everything else.
                tell("close");
                bt().cancelDiscovery();
                d.createBond();
            } else hidden(d, (Boolean) hidden(d, "isConnected") ? "disconnect" : "connect");
        } else if (o instanceof android.net.wifi.WifiConfiguration n) {
            if (n.networkId != w.getConnectionInfo().getNetworkId()) hidden(w, "connect", n.networkId, null);
        } else if (o instanceof android.net.wifi.ScanResult r) {
            String how = safety(r);
            if (how.equals("eap") || how.equals("wep")) more("wifi");
            else if (how.equals("open") || how.equals("owe")) join(w, r, how, null);
            else main.post(() -> askText(r.SSID, true, EditorInfo.IME_ACTION_GO, p -> join(w, r, how, p)));
        }
        work.postDelayed(() -> changed("state"), 2500);
    }

    private void join(WifiManager w, android.net.wifi.ScanResult r, String how, String pass) throws Exception {
        android.net.wifi.WifiConfiguration n = new android.net.wifi.WifiConfiguration();
        n.SSID = '"' + r.SSID + '"';
        n.setSecurityParams(switch (how) {
            case "psk" -> android.net.wifi.WifiConfiguration.SECURITY_TYPE_PSK;
            case "sae" -> android.net.wifi.WifiConfiguration.SECURITY_TYPE_SAE;
            case "owe" -> android.net.wifi.WifiConfiguration.SECURITY_TYPE_OWE;
            default -> android.net.wifi.WifiConfiguration.SECURITY_TYPE_OPEN;
        });
        if (pass != null) n.preSharedKey = pass.matches("[0-9A-Fa-f]{64}") ? pass : '"' + pass + '"';
        hidden(w, "connect", n, null);
    }

    // A reply without leaving the panel

    private EditText reply;

    private interface Said { void run(String s) throws Exception; }

    private void askReply(Notification.Action x, RemoteInput in) {
        askText(in.getLabel() == null ? x.title : in.getLabel(), false, EditorInfo.IME_ACTION_SEND, s -> {
            Intent fill = new Intent();
            Bundle said = new Bundle();
            said.putCharSequence(in.getResultKey(), s);
            RemoteInput.addResultsToIntent(x.getRemoteInputs(), fill, said);
            send(x.actionIntent, fill);
        });
    }

    private void askText(CharSequence hint, boolean secret, int key, Said then) {
        if (root == null || !shown) return;
        if (reply != null) endReply();
        float dp = c.getResources().getDisplayMetrics().density;
        EditText e = new EditText(c);
        GradientDrawable back = new GradientDrawable();
        back.setColor(c.getColor(dark() ? android.R.color.system_neutral1_800 : android.R.color.system_neutral1_50));
        back.setCornerRadius(26 * dp);
        e.setBackground(back);
        e.setTextColor(dark() ? Color.WHITE : Color.BLACK);
        e.setHintTextColor(0xff888888);
        e.setHint(secret ? (c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl") ? "Hasło do " : "Password of ") + hint : hint);
        e.setPadding(Math.round(20 * dp), Math.round(13 * dp), Math.round(20 * dp), Math.round(13 * dp));
        e.setInputType(EditorInfo.TYPE_CLASS_TEXT | (secret ? EditorInfo.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD | EditorInfo.TYPE_TEXT_FLAG_NO_SUGGESTIONS : EditorInfo.TYPE_TEXT_FLAG_CAP_SENTENCES));
        e.setImeOptions(key);
        e.setSingleLine(true);
        e.setOnEditorActionListener((v, id, k) -> {
            String text = v.getText().toString();
            endReply();
            work.post(() -> or(null, () -> {
                then.run(text);
                return null;
            }));
            return true;
        });
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM);
        p.setMargins(Math.round(16 * dp), 0, Math.round(16 * dp), Math.round(10 * dp));
        // The panel's surface lies over the window: the field needs one of its own.
        field = new FrameLayout(c);
        field.addView(e, p);
        WindowManager.LayoutParams q = new WindowManager.LayoutParams(-1, -2, 2017, WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, PixelFormat.TRANSLUCENT);
        q.gravity = Gravity.BOTTOM;
        q.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE | WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE;
        q.setTitle("LeafyReply");
        q.setFitInsetsTypes(WindowInsets.Type.ime() | WindowInsets.Type.navigationBars());
        wm.addView(field, q);
        reply = e;
        e.requestFocus();
        e.postDelayed(() -> c.getSystemService(InputMethodManager.class).showSoftInput(e, 0), 120);
    }

    private FrameLayout field;

    private void endReply() {
        if (field != null) wm.removeViewImmediate(field);
        field = null;
        reply = null;
    }
}
