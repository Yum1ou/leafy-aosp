package org.leafy.app;

import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.Region;
import android.graphics.drawable.Drawable;
import android.media.AudioManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.FrameLayout;
import java.io.File;

/** The window of LeafyUI's volume display ({@code volume.rs}) or of its power menu ({@code powermenu.rs}) inside Android's own interface. */
public final class Loud implements SurfaceHolder.Callback {
    /** Media, calls, ringing, notifications, alarms. */
    private static final int[] STREAMS = {3, 0, 2, 5, 4};

    private final Context c;
    private final WindowManager wm;
    private final AudioManager audio;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Handler work;
    private final File config;
    private Bundle set = Bundle.EMPTY;
    private volatile long app;
    private FrameLayout root;
    private View glass;
    private Drawable blur;
    private boolean shown;
    private int worn, first = 3;

    private final java.util.function.Consumer<Boolean> seen;
    /** The power menu: does what was chosen; the volume has none. */
    private final java.util.function.Consumer<String> todo;
    /** For the power menu: what is possible now, as lines for it. */
    public volatile String can = "";

    /** {@code seen}: told when the card comes and goes; until then the first press of a key changes nothing. */
    public Loud(Context context, java.util.function.Consumer<Boolean> seen) { this(context, seen, null); }

    public Loud(Context context, java.util.function.Consumer<Boolean> seen, java.util.function.Consumer<String> todo) {
        c = context;
        this.todo = todo;
        this.seen = seen;
        Context own = c.createDeviceProtectedStorageContext();
        wm = c.getSystemService(WindowManager.class);
        audio = c.getSystemService(AudioManager.class);
        HandlerThread t = new HandlerThread(todo == null ? "leafy-loud" : "leafy-power");
        t.start();
        work = new Handler(t.getLooper());
        File dir = new File(own.getFilesDir(), "leafy"), cache = new File(own.getCacheDir(), "leafy");
        cache.mkdirs();
        config = new File(dir, "config/leafyui/leafy.conf");
        set = Look.settings(c);
        Look.write(c, set, config);
        String locale = java.util.Locale.getDefault().toLanguageTag().replace('-', '_') + ".UTF-8";
        app = Native.start(this, todo == null ? "volume" : "powermenu", "", new String[] {dir.getPath(), dir + "/config", dir + "/data", cache.getPath(), cache.getPath(), cache.getPath(), locale, java.util.TimeZone.getDefault().getID()});
        Native.visible(app, false);
    }

    public boolean alive() { return app != 0; }

    public void settings() {
        work.post(() -> {
            set = Look.settings(c);
            if (Look.write(c, set, config) && app != 0) Native.look(app);
        });
    }

    private void tell(String s) {
        long a = app;
        if (a != 0) Native.file(a, s);
    }

    /** A key was pressed. */
    public void show() {
        int now = c.getColor(android.R.color.system_accent1_500) * 2 + (dark() ? 1 : 0);
        if (now != worn) {
            worn = now;
            settings();
        }
        tell("show");
    }

    public void hide() { if (shown) tell("hide"); }
    public void changed() { if (shown) tell("state"); }

    private boolean dark() { return (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES; }

    // The window

    void reveal() {
        main.post(() -> {
            shown = true;
            seen.accept(true);
            if (root == null) make();
            root.setVisibility(View.VISIBLE);
            Native.visible(app, true);
        });
    }

    /** Called from the panel's thread when the card is gone. */
    void hideNow() {
        main.post(() -> {
            shown = false;
            seen.accept(false);
            if (root != null) root.setVisibility(View.GONE);
            Native.visible(app, false);
        });
    }

    private void make() {
        root = new FrameLayout(c) {
            @Override public boolean onTouchEvent(MotionEvent e) {
                if (e.getActionMasked() == MotionEvent.ACTION_OUTSIDE) tell("hide");
                return true;
            }

            @Override public boolean dispatchKeyEvent(android.view.KeyEvent e) {
                if (e.getKeyCode() == android.view.KeyEvent.KEYCODE_BACK && e.getAction() == android.view.KeyEvent.ACTION_UP) tell("hide");
                return super.dispatchKeyEvent(e);
            }

            @Override public WindowInsets onApplyWindowInsets(WindowInsets i) {
                insets = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                sizes();
                return WindowInsets.CONSUMED;
            }
        };
        glass = new View(c);
        root.addView(glass, new FrameLayout.LayoutParams(1, 1));
        SurfaceView v = new SurfaceView(c) {
            @Override public boolean onTouchEvent(MotionEvent e) {
                long a = app;
                int i = e.getActionIndex();
                int kind = switch (e.getActionMasked()) {
                    case MotionEvent.ACTION_DOWN -> 0;
                    case MotionEvent.ACTION_MOVE -> 1;
                    case MotionEvent.ACTION_UP -> 2;
                    case MotionEvent.ACTION_CANCEL -> 3;
                    default -> -1;
                };
                if (a != 0 && kind >= 0) Native.touch(a, e.getPointerId(i), kind, e.getX(i), e.getY(i));
                return true;
            }
        };
        v.getHolder().setFormat(PixelFormat.TRANSLUCENT);
        v.setZOrderOnTop(true);
        v.getHolder().addCallback(this);
        root.addView(v, new FrameLayout.LayoutParams(-1, -1));
        // VOLUME_OVERLAY: also over the lock screen.
        WindowManager.LayoutParams at = new WindowManager.LayoutParams(-1, -1, 2020,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
            | WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, PixelFormat.TRANSLUCENT);
        at.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        at.setFitInsetsTypes(0);
        at.setTitle("LeafyVolume");
        if (todo != null) {
            // Nothing else is to be pressed while it asks.
            at.flags = WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED;
            at.setTitle("LeafyPower");
        }
        wm.addView(root, at);
        // Until the card says where it is, nothing here takes a finger.
        if (todo == null) root.post(() -> { if (root != null && root.getRootSurfaceControl() != null) root.getRootSurfaceControl().setTouchableRegion(new Region(0, 0, 1, 1)); });
    }

    /** {@code x y w h radius shown}: the card as it is drawn. */
    void frame(String f) {
        main.post(() -> {
            if (root == null || !root.isAttachedToWindow()) return;
            String[] p = f.split(" ");
            int x = Integer.parseInt(p[0]), y = Integer.parseInt(p[1]), w = Integer.parseInt(p[2]), h = Integer.parseInt(p[3]);
            float t = Float.parseFloat(p[5]);
            if (glass.getWidth() != w || glass.getHeight() != h) glass.setLayoutParams(new FrameLayout.LayoutParams(w, h));
            glass.setTranslationX(x);
            glass.setTranslationY(y);
            if (todo == null && root.getRootSurfaceControl() != null) root.getRootSurfaceControl().setTouchableRegion(new Region(new Rect(x, y, x + w, y + h)));
            try {
                if (blur == null) {
                    blur = (Drawable) Shade.hidden(Shade.hidden(root, "getViewRootImpl"), "createBackgroundBlurDrawable");
                    glass.setBackground(blur);
                }
                float dp;
                try {
                    dp = Float.parseFloat(set.getString("glass.blur", "24"));
                } catch (NumberFormatException e) {
                    dp = 24;
                }
                Shade.hidden(blur, "setBlurRadius", Math.round(dp * t * c.getResources().getDisplayMetrics().density));
                Shade.hidden(blur, "setCornerRadius", Float.parseFloat(p[4]));
            } catch (Exception | LinkageError e) {
                // Without blur: the card has its own tint.
            }
        });
    }

    private android.graphics.Insets insets = android.graphics.Insets.NONE;
    private int w, h;

    private void sizes() {
        if (app != 0 && w > 0) Native.size(app, w, h, c.getResources().getDisplayMetrics().density, insets.left, insets.top, insets.right, insets.bottom);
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

    // What the card asks for

    void feel(String what) { Feel.play(c, what); }
    void leave() { tell("hide"); }
    void finish() {}
    void setKeyboard(boolean on) {}
    void setFull(boolean on) {}
    byte[] emoji(String s) { return Look.emoji(s); }

    void gone() {
        app = 0;
        main.post(() -> {
            shown = false;
            if (root != null) wm.removeViewImmediate(root);
            root = null;
        });
    }

    /** Volumes of apps: user number to 0…1, only of those that play. */
    public interface Apps {
        java.util.Map<Integer, Float> playing();
        void set(int uid, float v);
    }

    public volatile Apps apps;

    byte[] face(String uid) {
        String[] p = c.getPackageManager().getPackagesForUid(Integer.parseInt(uid));
        if (p == null) return null;
        try {
            Drawable d = c.getPackageManager().getApplicationIcon(p[0]);
            android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(96, 96, android.graphics.Bitmap.Config.ARGB_8888);
            d.setBounds(0, 0, 96, 96);
            d.draw(new android.graphics.Canvas(b));
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out);
            return out.toByteArray();
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            return null;
        }
    }

    /** What the keys change now. */
    private int active() {
        int m = audio.getMode();
        if (m == AudioManager.MODE_IN_CALL || m == AudioManager.MODE_IN_COMMUNICATION) return 0;
        if (m == AudioManager.MODE_RINGTONE) return 2;
        return Shade.or(false, () -> (Boolean) Shade.hidden(audio, "isStreamActive", 4, 0)) ? 4 : 3;
    }

    String state(String unused) {
        String glass = set.getString("glass.panel_opacity", "0.4");
        if (todo != null) return "glass\t" + glass + "\n" + can;
        first = active();
        StringBuilder s = new StringBuilder("side\t").append(set.getString("volume.side", "right")).append("\nglass\t").append(glass).append("\nringer\t").append(ringer()).append('\n');
        row(s, first);
        if (apps != null && !"false".equals(set.getString("sound.apps"))) apps.playing().forEach((uid, v) -> s.append(1_000_000 + uid).append('\t').append(v).append('\n'));
        for (int id : STREAMS) if (id != first && (id != 0 || first == 0)) row(s, id);
        return s.toString();
    }

    private void row(StringBuilder s, int id) {
        int lo = audio.getStreamMinVolume(id), hi = audio.getStreamMaxVolume(id);
        s.append(id).append('\t').append(audio.isStreamMute(id) ? 0 : (float) (audio.getStreamVolume(id) - lo) / Math.max(1, hi - lo)).append('\n');
    }

    private int ringer() { return Shade.or(2, () -> (Integer) Shade.hidden(audio, "getRingerModeInternal")); }

    void act(String what) {
        if (todo != null) {
            // Not before the menu is gone: it would be on the picture of the screen.
            main.postDelayed(() -> todo.accept(what), what.equals("shot") ? 600 : 0);
            return;
        }
        work.post(() -> {
            try {
                String[] a = what.split(" ");
                switch (a[0]) {
                    case "set" -> {
                        if (a[1].length() > 6) {
                            if (apps != null) apps.set(Integer.parseInt(a[1]) - 1_000_000, Float.parseFloat(a[2]));
                            return;
                        }
                        int id = Integer.parseInt(a[1]), lo = audio.getStreamMinVolume(id), hi = audio.getStreamMaxVolume(id);
                        int v = lo + Math.round(Float.parseFloat(a[2]) * (hi - lo));
                        if (v != audio.getStreamVolume(id) || audio.isStreamMute(id)) audio.setStreamVolume(id, v, 0);
                    }
                    // Loud, vibrating, silent.
                    case "ringer" -> {
                        Shade.hidden(audio, "setRingerModeInternal", (ringer() + 2) % 3);
                        tell("state");
                    }
                    case "settings" -> c.startActivity(new Intent(Settings.ACTION_SOUND_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    default -> {}
                }
            } catch (Exception | LinkageError e) {
                android.util.Log.w("leafy", "volume: " + what, e);
            }
        });
    }
}
