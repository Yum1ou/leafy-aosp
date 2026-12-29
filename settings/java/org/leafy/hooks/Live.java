package org.leafy.hooks;

import android.app.ActivityManager;
import android.app.KeyguardManager;
import android.app.Notification;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.notification.StatusBarNotification;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.Choreographer;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;

/** What goes on now, in the middle of the status bar: the song, a download, a
 *  timer, the charger. A tap grows it into a card of the same glass, and it
 *  goes back by itself. */
final class Live {
    private static final int PLAY = 0xf0035, PAUSE = 0xf0011, NEXT = 0xf0036, PREVIOUS = 0xf0037, NOTE = 0xf0041, CHARGING = 0xf00d2;

    private static final class Thing {
        String key, app, title = "", under = "";
        /** 0…1, or less than nothing where there is no measure. */
        float part = -1;
        /** A clock: when it began or ends, and which way it goes. */
        long when;
        boolean down;
        int sign;
        Drawable icon;
        PendingIntent open;
        /** What can be done with it, two at most. */
        final List<Notification.Action> can = new ArrayList<>();
        MediaController song;
    }

    private final Entry x;
    private final Context c;
    private final WindowManager wm;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Notes notes;
    private final BooleanSupplier covered;
    private final Map<String, Thing> going = new LinkedHashMap<>();
    private final Map<MediaController, MediaController.Callback> heard = new java.util.HashMap<>();
    private final MediaSessionManager sessions;
    private Thing song, power;
    private String coverOf = "";
    private Bitmap cover;
    private Pill pill;
    private String chosen = "";
    private boolean open, awake = true, plugged;

    Live(Entry x, Context c, Notes notes, BooleanSupplier covered) {
        this.x = x;
        this.c = c;
        this.notes = notes;
        this.covered = covered;
        wm = c.getSystemService(WindowManager.class);
        sessions = c.getSystemService(MediaSessionManager.class);
        sessions.addOnActiveSessionsChangedListener(this::sessions, null, main);
        sessions(sessions.getActiveSessions(null));
        IntentFilter f = new IntentFilter(Intent.ACTION_SCREEN_ON);
        for (String s : new String[] {Intent.ACTION_SCREEN_OFF, Intent.ACTION_USER_PRESENT, Intent.ACTION_POWER_CONNECTED, Intent.ACTION_POWER_DISCONNECTED}) f.addAction(s);
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) { x.quiet(() -> told(i.getAction())); }
        }, f, null, main);
    }

    /** The settings, the panel or the app in front changed. */
    void look() { main.post(() -> x.quiet(this::show)); }

    private void told(String what) throws Throwable {
        switch (what) {
            case Intent.ACTION_SCREEN_OFF -> { awake = false; open = false; }
            case Intent.ACTION_SCREEN_ON -> awake = true;
            case Intent.ACTION_POWER_CONNECTED -> {
                Thing t = new Thing();
                int now = c.getSystemService(BatteryManager.class).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
                t.key = "power";
                t.app = "";
                t.sign = CHARGING;
                t.title = now + "%";
                t.part = now / 100f;
                power = t;
                main.postDelayed(() -> { power = null; look(); }, 4000);
            }
            case Intent.ACTION_POWER_DISCONNECTED -> power = null;
            default -> {}
        }
        show();
    }

    // The music

    private void sessions(List<MediaController> all) {
        x.quiet(() -> {
            heard.forEach(MediaController::unregisterCallback);
            heard.clear();
            if (all != null) for (MediaController m : all) {
                MediaController.Callback b = new MediaController.Callback() {
                    @Override public void onPlaybackStateChanged(PlaybackState s) { main.removeCallbacks(tune); main.postDelayed(tune, 60); }
                    @Override public void onMetadataChanged(MediaMetadata d) { main.removeCallbacks(tune); main.postDelayed(tune, 60); }
                };
                m.registerCallback(b, main);
                heard.put(m, b);
            }
            tune.run();
        });
    }

    private final Runnable tune = () -> main.post(this::tune);

    private void tune() {
        x.quiet(() -> {
            Thing t = null;
            for (MediaController m : heard.keySet()) {
                PlaybackState p = m.getPlaybackState();
                MediaMetadata d = m.getMetadata();
                boolean plays = p != null && p.getState() == PlaybackState.STATE_PLAYING;
                // Paused from the card, it may be played again from the card.
                boolean kept = open && song != null && song.song.getSessionToken().equals(m.getSessionToken());
                if (d == null || !plays && !kept || TextUtils.isEmpty(d.getText(MediaMetadata.METADATA_KEY_TITLE))) continue;
                t = new Thing();
                t.key = "song";
                t.app = m.getPackageName();
                t.title = d.getText(MediaMetadata.METADATA_KEY_TITLE).toString();
                CharSequence by = d.getText(MediaMetadata.METADATA_KEY_ARTIST);
                t.under = by == null ? "" : by.toString();
                t.sign = NOTE;
                t.song = m;
                t.open = m.getSessionActivity();
                String of = t.app + t.title + t.under;
                Bitmap b = d.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
                if (b == null) b = d.getBitmap(MediaMetadata.METADATA_KEY_ART);
                if (!of.equals(coverOf) || cover == null) {
                    int n = Math.round(56 * c.getResources().getDisplayMetrics().density);
                    if (b != null && b.getConfig() == Bitmap.Config.HARDWARE) b = b.copy(Bitmap.Config.ARGB_8888, false);
                    cover = b == null ? null : Bitmap.createScaledBitmap(b, n, n, true);
                    coverOf = of;
                }
                if (plays) break;
            }
            song = t;
            show();
        });
    }

    private static boolean plays(Thing t) { PlaybackState p = t.song.getPlaybackState(); return p != null && p.getState() == PlaybackState.STATE_PLAYING; }

    private static float part(Thing t) {
        if (t.song == null) return t.part;
        PlaybackState p = t.song.getPlaybackState();
        MediaMetadata d = t.song.getMetadata();
        long len = d == null ? 0 : d.getLong(MediaMetadata.METADATA_KEY_DURATION);
        if (p == null || len <= 0) return -1;
        long at = p.getPosition() + (plays(t) ? (long) ((SystemClock.elapsedRealtime() - p.getLastPositionUpdateTime()) * p.getPlaybackSpeed()) : 0);
        return Math.min(1, Math.max(0, at / (float) len));
    }

    // Notifications that tell how far something is

    void posted(StatusBarNotification s) {
        main.post(() -> x.quiet(() -> {
            Notification n = s.getNotification();
            Bundle e = n.extras;
            int most = e.getInt(Notification.EXTRA_PROGRESS_MAX);
            boolean goes = most > 0 && !e.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE) && e.getInt(Notification.EXTRA_PROGRESS) < most;
            boolean clock = e.getBoolean(Notification.EXTRA_SHOW_CHRONOMETER) && (n.flags & Notification.FLAG_ONGOING_EVENT) != 0;
            // Calls have Android's own sign beside the clock, and what it shows there itself is not shown twice.
            boolean theirs = Notification.CATEGORY_CALL.equals(n.category) || (n.flags & 0x40000 /* FLAG_PROMOTED_ONGOING */) != 0;
            if (theirs || !goes && !clock || (n.flags & Notification.FLAG_GROUP_SUMMARY) != 0) {
                if (going.remove(s.getKey()) != null) show();
                return;
            }
            Thing t = going.computeIfAbsent(s.getKey(), k -> new Thing());
            t.key = s.getKey();
            t.app = s.getPackageName();
            t.title = String.valueOf(e.getCharSequence(Notification.EXTRA_TITLE, ""));
            t.under = String.valueOf(e.getCharSequence(Notification.EXTRA_TEXT, ""));
            t.part = goes ? e.getInt(Notification.EXTRA_PROGRESS) / (float) most : -1;
            t.when = clock ? n.when : 0;
            t.down = e.getBoolean(Notification.EXTRA_CHRONOMETER_COUNT_DOWN);
            t.open = n.contentIntent;
            t.can.clear();
            if (n.actions != null) for (Notification.Action b : n.actions) if (t.can.size() < 2 && b.actionIntent != null && b.title != null && b.getRemoteInputs() == null) t.can.add(b);
            if (t.icon == null && n.getSmallIcon() != null) t.icon = n.getSmallIcon().loadDrawable(c.createPackageContext(t.app, 0));
            show();
        }));
    }

    void removed(StatusBarNotification s) { main.post(() -> { if (going.remove(s.getKey()) != null) x.quiet(this::show); }); }

    private static String clock(Thing t) {
        long s = Math.max(0, (t.down ? t.when - System.currentTimeMillis() + 999 : System.currentTimeMillis() - t.when) / 1000);
        return s >= 3600 ? String.format(java.util.Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String.format(java.util.Locale.ROOT, "%d:%02d", s / 60, s % 60);
    }

    // The window

    private List<Thing> all() {
        List<Thing> l = new ArrayList<>();
        if (power != null) l.add(power);
        l.addAll(going.values());
        if (song != null) l.add(song);
        return l;
    }

    private String front() {
        List<ActivityManager.RunningTaskInfo> t = c.getSystemService(ActivityManager.class).getRunningTasks(1);
        return t.isEmpty() || t.get(0).topActivity == null ? "" : t.get(0).topActivity.getPackageName();
    }

    private final Runnable again = this::look;

    private void show() throws Throwable {
        main.removeCallbacks(again);
        List<Thing> all = all();
        Thing t = null;
        for (Thing i : all) if (t == null || i.key.equals(chosen) && all.get(0) != power) t = i;
        boolean may = Prefs.on("bar.live") && awake && !Prefs.get("bar.clock").equals("center") && !covered.getAsBoolean() && !c.getSystemService(KeyguardManager.class).isKeyguardLocked()
            && c.getResources().getConfiguration().orientation == android.content.res.Configuration.ORIENTATION_PORTRAIT;
        // In front of one's eyes already.
        if (t != null && may && !open && t.app.equals(front())) may = false;
        if (t != null && awake) main.postDelayed(again, t.when != 0 ? 1000 : 3000);
        if (t == null || !may) {
            if (pill != null) pill.leave();
            return;
        }
        if (pill == null) {
            pill = new Pill();
            wm.addView(pill, pill.params());
        }
        pill.set(t);
    }

    private final class Pill extends View implements Choreographer.FrameCallback {
        private final float dp = getResources().getDisplayMetrics().density;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        private final TextPaint text = new TextPaint(Paint.ANTI_ALIAS_FLAG);
        private final Notes.Plate plate = notes.new Plate(this);
        private final RectF at = new RectF(), hold = new RectF();
        private final RectF[] keys = {new RectF(), new RectF(), new RectF()};
        private Typeface signs;
        private Thing t;
        /** How far grown into a card, and how far here at all: springs. */
        private float grown, speed, here, hereSpeed;
        private boolean going, big;
        private long last;
        private float x0, y0;
        private int press = -1;

        Pill() {
            super(c);
            try { signs = Typeface.createFromAsset(c.createPackageContext("org.leafy.settings", 0).getAssets(), "signs.ttf"); } catch (Exception e) { android.util.Log.w(Entry.TAG, "no signs", e); }
        }

        private int bar() {
            int id = getResources().getIdentifier("status_bar_height", "dimen", "android");
            return id == 0 ? Math.round(28 * dp) : getResources().getDimensionPixelSize(id);
        }

        private float small() { return Math.min(bar() - 4 * dp, 28 * dp); }

        /** Room the camera takes when it is in the middle. */
        private float hole() {
            var i = wm.getCurrentWindowMetrics();
            var cut = i.getWindowInsets().getDisplayCutout();
            if (cut == null) return 0;
            android.graphics.Rect r = cut.getBoundingRectTop();
            return !r.isEmpty() && Math.abs(r.centerX() - i.getBounds().width() / 2) < 20 * dp ? r.width() : 0;
        }

        private float narrow() { return Math.max(96 * dp, hole() + 84 * dp); }

        WindowManager.LayoutParams params() {
            WindowManager.LayoutParams p = new WindowManager.LayoutParams(-1, 1, 2017 /* STATUS_BAR_SUB_PANEL */,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS
                    | WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED, PixelFormat.TRANSLUCENT);
            p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
            p.gravity = android.view.Gravity.TOP | android.view.Gravity.CENTER_HORIZONTAL;
            p.setFitInsetsTypes(0);
            p.setTitle("LeafyLive");
            x.quiet(() -> {
                var own = WindowManager.LayoutParams.class.getField("privateFlags");
                own.setInt(p, own.getInt(p) | WindowManager.LayoutParams.class.getField("PRIVATE_FLAG_TRUSTED_OVERLAY").getInt(null) | WindowManager.LayoutParams.class.getField("PRIVATE_FLAG_NO_MOVE_ANIMATION").getInt(null));
            });
            size(p, false);
            return p;
        }

        /** Small, the window takes no more touches than it needs. */
        private void size(WindowManager.LayoutParams p, boolean big) {
            this.big = big;
            p.width = big ? -1 : Math.round(narrow() + 8 * dp);
            p.height = big ? Math.round(bar() + 150 * dp) : bar();
        }

        private void resize(boolean big) {
            if (this.big == big || !isAttachedToWindow()) return;
            WindowManager.LayoutParams p = (WindowManager.LayoutParams) getLayoutParams();
            size(p, big);
            wm.updateViewLayout(this, p);
        }

        void set(Thing t) {
            this.t = t;
            // An app over the whole screen: it stays hidden with the bar.
            going = !wm.getCurrentWindowMetrics().getWindowInsets().isVisible(WindowInsets.Type.statusBars());
            invalidate();
            move();
        }

        void leave() {
            going = true;
            open = false;
            move();
        }

        private void move() {
            Choreographer.getInstance().removeFrameCallback(this);
            last = 0;
            Choreographer.getInstance().postFrameCallback(this);
        }

        @Override public void doFrame(long now) {
            float dt = last == 0 ? 1 / 120f : Math.min(.032f, (now - last) / 1e9f);
            last = now;
            float to = open ? 1 : 0, in = going ? 0 : 1;
            for (int i = 0; i < 4; i++) {
                float s = dt / 4;
                speed += (330 * (to - grown) - 27 * speed) * s;
                grown += speed * s;
                hereSpeed += (420 * (in - here) - 34 * hereSpeed) * s;
                here += hereSpeed * s;
            }
            boolean still = Math.abs(to - grown) < .002f && Math.abs(speed) < .02f && Math.abs(in - here) < .002f && Math.abs(hereSpeed) < .02f;
            if (still) {
                grown = to;
                here = in;
                if (!open) resize(false);
                if (going && this == pill && t != null && all().isEmpty() | !awake) {
                    pill = null;
                    plate.hide();
                    if (isAttachedToWindow()) wm.removeView(this);
                    return;
                }
            } else Choreographer.getInstance().postFrameCallback(this);
            invalidate();
        }

        private float mix(float a, float b) { return a + (b - a) * grown; }

        private void font(int weight, float size, int colour) {
            text.setTypeface(Typeface.create(Typeface.SANS_SERIF, weight, false));
            text.setTextSize(size * dp);
            text.setColor(colour);
            text.setTextAlign(Paint.Align.LEFT);
        }

        private void sign(Canvas c, int code, float x, float y, float size, int colour) {
            if (signs == null) return;
            text.setTypeface(signs);
            text.setTextSize(size);
            text.setColor(colour);
            text.setTextAlign(Paint.Align.CENTER);
            Paint.FontMetrics m = text.getFontMetrics();
            c.drawText(new String(Character.toChars(code)), x, y - (m.ascent + m.descent) / 2, text);
        }

        private int fade(int colour, float k) { return colour & 0xffffff | Math.round((colour >>> 24) * Math.max(0, Math.min(1, k))) << 24; }

        @Override protected void onDraw(Canvas cv) {
            if (t == null || here < .01f) { plate.hide(); return; }
            boolean night = getResources().getConfiguration().isNightModeActive();
            Context c = getContext();
            int ink = c.getColor(night ? android.R.color.system_neutral1_50 : android.R.color.system_neutral1_900);
            int soft = c.getColor(night ? android.R.color.system_neutral2_200 : android.R.color.system_neutral2_700);
            int tint = c.getColor(night ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600);
            int onTint = c.getColor(night ? android.R.color.system_accent1_800 : android.R.color.system_accent1_0);
            int second = c.getColor(night ? android.R.color.system_accent2_700 : android.R.color.system_accent2_100);
            int onSecond = c.getColor(night ? android.R.color.system_accent2_100 : android.R.color.system_accent2_900);
            float h0 = small(), w0 = narrow(), w1 = getResources().getDisplayMetrics().widthPixels - 24 * dp, h1 = (t.song != null || !t.can.isEmpty() ? 132 : 84) * dp;
            float w = Math.max(h0, mix(w0, w1)) * (.55f + .45f * here), h = mix(h0, h1), mid = getWidth() / 2f;
            float top = mix((bar() - h0) / 2, bar() + 2 * dp) - (1 - here) * bar() * .4f;
            at.set(mid - w / 2, top, mid + w / 2, top + h);
            cv.save();
            int layer = here < 1 ? cv.saveLayerAlpha(null, Math.round(255 * Math.min(1, here))) : -1;
            plate.draw(cv, at, mix(h0 / 2, Prefs.number("shape.radius", 28) * dp), night);
            // The picture goes from the pill into the card.
            float d = mix(h0 - 8 * dp, 48 * dp), px = at.left + mix(4 * dp, 16 * dp), py = at.top + mix(4 * dp, 16 * dp);
            RectF art = new RectF(px, py, px + d, py + d);
            float round = mix(d / 2, 13 * dp), part = part(t);
            if (t.song != null && cover != null) {
                BitmapShader sh = new BitmapShader(cover, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
                Matrix m = new Matrix();
                m.setScale(d / cover.getWidth(), d / cover.getHeight());
                m.postTranslate(art.left, art.top);
                sh.setLocalMatrix(m);
                paint.setColor(0xffffffff);
                paint.setShader(sh);
                cv.drawRoundRect(art, round, round, paint);
                paint.setShader(null);
            } else if (t.icon != null) {
                // Our own signs have the empty edge of a home screen icon.
                float in = d * (t.app != null && t.app.startsWith("org.leafy.") ? -.12f : .14f);
                t.icon.setTint(tint);
                t.icon.setBounds(Math.round(art.left + in), Math.round(art.top + in), Math.round(art.right - in), Math.round(art.bottom - in));
                t.icon.draw(cv);
            } else sign(cv, t.sign, art.centerX(), art.centerY(), d * .82f, tint);
            float small = 1 - Math.min(1, grown * 2.5f), large = Math.max(0, grown * 2 - 1);
            if (small > 0) {
                float right = at.right - 4 * dp, cy = at.centerY(), r = (h0 - 8 * dp) / 2;
                if (t.when != 0 || t.song == null) {
                    font(650, 12, fade(ink, small));
                    text.setTextAlign(Paint.Align.RIGHT);
                    String s = t.when != 0 ? clock(t) : Math.round(part * 100) + "%";
                    Paint.FontMetrics m = text.getFontMetrics();
                    cv.drawText(s, right - 5 * dp, cy - (m.ascent + m.descent) / 2, text);
                } else {
                    // How far the song is, as a ring.
                    hold.set(right - 2 * r + 2 * dp, cy - r + 2 * dp, right - 2 * dp, cy + r - 2 * dp);
                    paint.setStyle(Paint.Style.STROKE);
                    paint.setStrokeWidth(2.5f * dp);
                    paint.setStrokeCap(Paint.Cap.ROUND);
                    paint.setColor(fade(second, small));
                    cv.drawArc(hold, 0, 360, false, paint);
                    paint.setColor(fade(tint, small));
                    if (part > 0) cv.drawArc(hold, -90, 360 * part, false, paint);
                    paint.setStyle(Paint.Style.FILL);
                }
            }
            if (large > 0) {
                float from = art.right + 14 * dp, stop = at.right - 18 * dp;
                String right = t.when != 0 ? clock(t) : t.song == null && part >= 0 ? Math.round(part * 100) + "%" : "";
                if (!right.isEmpty()) {
                    font(650, 18, fade(tint, large));
                    float rw = text.measureText(right);
                    cv.drawText(right, stop - rw, at.top + 46 * dp, text);
                    stop -= rw + 12 * dp;
                }
                font(650, 15.5f, fade(ink, large));
                cv.drawText(TextUtils.ellipsize(t.title, text, Math.max(0, stop - from), TextUtils.TruncateAt.END).toString(), from, at.top + (t.under.isEmpty() ? 46 : 36) * dp, text);
                font(450, 13, fade(soft, large));
                cv.drawText(TextUtils.ellipsize(t.under, text, Math.max(0, stop - from), TextUtils.TruncateAt.END).toString(), from, at.top + 55 * dp, text);
                if (part >= 0) {
                    float y = t.song != null ? at.top + 120 * dp : t.can.isEmpty() ? at.bottom - 9 * dp : at.top + 70 * dp, l = at.left + 18 * dp, r = at.right - 18 * dp;
                    paint.setColor(fade(second, large));
                    cv.drawRoundRect(l, y - 2 * dp, r, y + 2 * dp, 2 * dp, 2 * dp, paint);
                    paint.setColor(fade(tint, large));
                    cv.drawRoundRect(l, y - 2 * dp, l + (r - l) * part, y + 2 * dp, 2 * dp, 2 * dp, paint);
                }
                if (t.song == null) for (int i = 0; i < t.can.size(); i++) {
                    float all = at.width() - 32 * dp, kw = (all - 8 * dp * (t.can.size() - 1)) / t.can.size(), kx = at.left + 16 * dp + i * (kw + 8 * dp), y = at.top + 101 * dp;
                    keys[i].set(kx, y - 19 * dp, kx + kw, y + 19 * dp);
                    paint.setColor(fade(second, large));
                    cv.drawRoundRect(keys[i], press == i ? 9 * dp : 19 * dp, press == i ? 9 * dp : 19 * dp, paint);
                    font(600, 14, fade(onSecond, large));
                    String s = TextUtils.ellipsize(t.can.get(i).title, text, kw - 20 * dp, TextUtils.TruncateAt.END).toString();
                    Paint.FontMetrics m = text.getFontMetrics();
                    cv.drawText(s, keys[i].centerX() - text.measureText(s) / 2, y - (m.ascent + m.descent) / 2, text);
                }
                if (t.song != null) {
                    boolean plays = plays(t);
                    float y = at.top + 90 * dp;
                    int[] s = {PREVIOUS, plays ? PAUSE : PLAY, NEXT};
                    for (int i = 0; i < 3; i++) {
                        float kw = (i == 1 ? 64 : 44) * dp, kx = mid + (i - 1) * 64 * dp;
                        keys[i].set(kx - kw / 2, y - 19 * dp, kx + kw / 2, y + 19 * dp);
                        paint.setColor(fade(i == 1 ? tint : second, large));
                        float corner = press == i ? 9 * dp : i == 1 && plays ? 13 * dp : 19 * dp;
                        cv.drawRoundRect(keys[i], corner, corner, paint);
                        sign(cv, s[i], keys[i].centerX(), y, 24 * dp, fade(i == 1 ? onTint : onSecond, large));
                    }
                }
            }
            if (layer >= 0) cv.restoreToCount(layer);
            cv.restore();
        }

        private void grow(boolean on) {
            if (open == on) return;
            open = on;
            performHapticFeedback(on ? HapticFeedbackConstants.CONTEXT_CLICK : HapticFeedbackConstants.CLOCK_TICK);
            if (on) resize(true);
            main.removeCallbacks(back);
            if (on) main.postDelayed(back, 6000);
            move();
            if (!on) main.post(tune);
        }

        private final Runnable back = () -> grow(false);

        @Override public boolean onTouchEvent(MotionEvent e) {
            float ex = e.getX(), ey = e.getY();
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_OUTSIDE -> { grow(false); return false; }
                case MotionEvent.ACTION_DOWN -> {
                    x0 = ex;
                    y0 = ey;
                    if (open && !at.contains(ex, ey)) { grow(false); return true; }
                    press = -1;
                    if (open && t != null) for (int i = 0; i < (t.song != null ? 3 : t.can.size()); i++) if (keys[i].contains(ex, ey)) press = i;
                    main.removeCallbacks(back);
                    invalidate();
                }
                case MotionEvent.ACTION_UP -> {
                    if (open) main.postDelayed(back, 6000);
                    int k = press;
                    press = -1;
                    invalidate();
                    if (t == null) return true;
                    if (Math.abs(ex - x0) > 40 * dp && Math.abs(ex - x0) > Math.abs(ey - y0)) next();
                    else if (open && ey - y0 < -20 * dp) grow(false);
                    else if (!open) grow(true);
                    else if (k >= 0 && keys[k].contains(ex, ey)) {
                        performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK);
                        if (t.song == null) {
                            if (k < t.can.size()) x.quiet(() -> t.can.get(k).actionIntent.send());
                            return true;
                        }
                        var c = t.song.getTransportControls();
                        if (k == 0) c.skipToPrevious(); else if (k == 2) c.skipToNext(); else if (plays(t)) c.pause(); else c.play();
                    } else if (at.contains(ex, ey) && Math.hypot(ex - x0, ey - y0) < 12 * dp && t.open != null) {
                        PendingIntent p = t.open;
                        grow(false);
                        x.quiet(() -> p.send(getContext(), 0, null, null, null, null, android.app.ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(android.app.ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle()));
                    }
                }
                case MotionEvent.ACTION_CANCEL -> press = -1;
                default -> {}
            }
            return true;
        }

        /** Aside: the next of the things that go on. */
        private void next() {
            List<Thing> all = all();
            if (all.size() < 2) return;
            int i = 0;
            for (int k = 0; k < all.size(); k++) if (all.get(k).key.equals(t.key)) i = k;
            chosen = all.get((i + 1) % all.size()).key;
            performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            look();
        }
    }
}
