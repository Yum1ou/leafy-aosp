package org.leafy.hooks;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.PowerManager;
import android.os.SystemClock;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.MotionEvent;
import android.view.View;
import java.util.ArrayList;
import java.util.List;

/** Small things under the lock screen's clock: weather, battery, alarm, the next event, and thin music. */
final class Strip extends View {
    private static final int ALARM = 0xf00d0, FULL = 0xf00d1, CHARGING = 0xf00d2, PLAY = 0xf0035, PAUSE = 0xf0011, NEXT = 0xf0036, PREVIOUS = 0xf0037, SHUFFLE = 0xf0038, REPEAT = 0xf0039, ONE = 0xf003a, LIKE = 0xf003b, NOTE = 0xf0041, EVENT = 0xf0021;

    private record Chip(int sign, String text, Runnable open) {}

    private static Handler work;
    private static Typeface signs, lines;
    private final TextPaint text = new TextPaint(Paint.ANTI_ALIAS_FLAG);
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final float dp;
    private final List<RectF> places = new ArrayList<>();
    private volatile List<Chip> chips = List.of();
    private volatile MediaController song;
    private volatile String title = "", artist = "", tone = "";
    private volatile Bitmap cover;
    private volatile boolean playing;
    private volatile float at;
    private volatile int[] extras = {-1, -1, -1};
    private volatile long length, started;
    private float seek = -1, amp;
    private Object coverOf;
    private long slow;
    private String sky = "", event = "";
    boolean dark;

    private final Notes notes;
    private final List<Notes.Plate> plates = new ArrayList<>();

    Strip(Context c, Notes notes) {
        super(c);
        this.notes = notes;
        dp = c.getResources().getDisplayMetrics().density;
        setId(View.generateViewId());
        if (work == null) {
            HandlerThread t = new HandlerThread("leafy-strip");
            t.start();
            work = new Handler(t.getLooper());
            try {
                var from = c.createPackageContext("org.leafy.settings", 0).getAssets();
                signs = Typeface.createFromAsset(from, "signs.ttf");
                lines = Typeface.createFromAsset(from, "lines.ttf");
            } catch (Exception e) {
                android.util.Log.w(Entry.TAG, "no signs", e);
            }
        }
    }

    private final Runnable again = () -> {
        look();
        next();
    };

    private void next() {
        work.removeCallbacks(again);
        if (!isAttachedToWindow() || !isShown()) return;
        work.postDelayed(again, getContext().getSystemService(PowerManager.class).isInteractive() ? 1000 : 60_000);
    }

    /** Asked for each frame of the lock screen; works only when it is due. */
    void wake() {
        if (!work.hasCallbacks(again)) work.post(again);
    }

    void changed() {
        slow = 0;
        work.removeCallbacks(again);
        work.post(again);
    }

    private static boolean wants(String k) { return Prefs.on("lock.w_" + k); }

    static boolean any() { return wants("weather") || wants("battery") || wants("alarm") || wants("event") || said() || full() || Prefs.get("lock.media").equals("thin"); }

    /** The title of what plays, as a line of its own. */
    volatile String line = "";

    static boolean said() { String s = Prefs.get("lock.song"); return !s.isEmpty() && !s.equals("hidden"); }

    private static boolean full() { return Prefs.get("lock.media").equals("leafy"); }

    private String ask(String app) {
        try {
            Bundle b = getContext().getContentResolver().call(Uri.parse("content://org.leafy." + app + ".now"), "now", null, null);
            return b == null ? "" : b.getString("now", "");
        } catch (RuntimeException e) {
            return "";
        }
    }

    private void look() {
        Context c = getContext();
        long now = SystemClock.elapsedRealtime();
        if (slow == 0 || now - slow > 60_000) {
            slow = now;
            sky = wants("weather") ? ask("weather") : "";
            event = wants("event") ? ask("calendar") : "";
        }
        List<Chip> all = new ArrayList<>();
        String[] s = sky.split("\t");
        if (s.length == 3) all.add(new Chip(weather(Integer.parseInt(s[1]), s[2].equals("1")), s[0] + "°", () -> open("org.leafy.weather")));
        if (wants("battery")) {
            BatteryManager b = c.getSystemService(BatteryManager.class);
            all.add(new Chip(b.isCharging() ? CHARGING : FULL, b.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) + "%", null));
        }
        if (wants("alarm")) {
            var a = c.getSystemService(android.app.AlarmManager.class).getNextAlarmClock();
            if (a != null && a.getTriggerTime() - System.currentTimeMillis() < 24 * 3_600_000L) all.add(new Chip(ALARM, hour(a.getTriggerTime()), a.getShowIntent() == null ? null : () -> send(a.getShowIntent())));
        }
        String[] e = event.split("\t");
        if (e.length == 3) all.add(new Chip(EVENT, hour(Long.parseLong(e[0])) + "  " + e[1], () -> open("org.leafy.calendar")));
        chips = all;
        music(c);
        postInvalidate();
    }

    private void music(Context c) {
        MediaController best = null;
        if (said() || full() || Prefs.get("lock.media").equals("thin")) {
            try {
                for (MediaController m : c.getSystemService(MediaSessionManager.class).getActiveSessions(null)) {
                    MediaMetadata d = m.getMetadata();
                    if (d == null || TextUtils.isEmpty(d.getText(MediaMetadata.METADATA_KEY_TITLE))) continue;
                    PlaybackState p = m.getPlaybackState();
                    boolean on = p != null && p.getState() == PlaybackState.STATE_PLAYING;
                    if (best == null || on) best = m;
                    if (on) break;
                }
            } catch (SecurityException e) {
                // No music, then.
            }
        }
        MediaMetadata d = best == null ? null : best.getMetadata();
        PlaybackState is = best == null ? null : best.getPlaybackState();
        CharSequence who1 = d == null ? null : d.getText(MediaMetadata.METADATA_KEY_ARTIST);
        line = d == null || !said() || is == null || is.getState() != PlaybackState.STATE_PLAYING ? "" : d.getText(MediaMetadata.METADATA_KEY_TITLE) + (TextUtils.isEmpty(who1) ? "" : " · " + who1);
        if (d == null || !full() && !Prefs.get("lock.media").equals("thin")) {
            song = null;
            cover = null;
            coverOf = null;
            return;
        }
        PlaybackState p = best.getPlaybackState();
        playing = p != null && p.getState() == PlaybackState.STATE_PLAYING;
        long len = d.getLong(MediaMetadata.METADATA_KEY_DURATION);
        long pos = p == null ? 0 : p.getPosition() + (playing ? (long) ((SystemClock.elapsedRealtime() - p.getLastPositionUpdateTime()) * p.getPlaybackSpeed()) : 0);
        at = len > 0 ? Math.min(1, Math.max(0, pos / (float) len)) : 0;
        title = String.valueOf(d.getText(MediaMetadata.METADATA_KEY_TITLE));
        String by = d.getText(MediaMetadata.METADATA_KEY_ARTIST) == null ? "" : d.getText(MediaMetadata.METADATA_KEY_ARTIST).toString();
        String how = org.leafy.app.Tone.of(c, best);
        artist = by;
        tone = how.replace(" · ", "  ");
        String of = best.getPackageName() + title + by;
        if (!of.equals(coverOf) || cover == null) {
            Bitmap b = d.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
            if (b == null) b = d.getBitmap(MediaMetadata.METADATA_KEY_ART);
            int n = Math.round(44 * dp);
            if (b != null && b.getConfig() == Bitmap.Config.HARDWARE) b = b.copy(Bitmap.Config.ARGB_8888, false);
            cover = b == null ? null : Bitmap.createScaledBitmap(b, n, n, true);
            coverOf = of;
        }
        String[] names = {"shuffle", "like", "repeat"};
        int[] can = new int[3];
        for (int i = 0; i < 3; i++) {
            PlaybackState.CustomAction k = org.leafy.app.Shade.extra(p, names[i]);
            can[i] = k != null ? org.leafy.app.Shade.lit(c, best, k) : i == 1 && org.leafy.app.Shade.hearts(best) ? d.getRating(MediaMetadata.METADATA_KEY_USER_RATING) != null && d.getRating(MediaMetadata.METADATA_KEY_USER_RATING).hasHeart() ? 1 : 0 : -1;
        }
        extras = can;
        length = len;
        started = SystemClock.elapsedRealtime() - pos;
        song = best;
    }

    private String hour(long t) { return android.text.format.DateFormat.getTimeFormat(getContext()).format(t); }

    private static int weather(int code, boolean day) {
        return switch (code) {
            case 0 -> day ? 0xf0026 : 0xf0074;
            case 1, 2 -> day ? 0xf0027 : 0xf002d;
            case 3 -> 0xf0028;
            case 45, 48 -> 0xf002c;
            case 71, 73, 75, 77, 85, 86 -> 0xf002b;
            case 95, 96, 99 -> 0xf002a;
            default -> 0xf0029;
        };
    }

    float tall() {
        float h = 0;
        if (!chips.isEmpty()) h += 44;
        if (song != null) h += full() ? 158 : 68;
        if (h > 0) h += 4;
        return h * dp;
    }

    private int colour(int light, int night) { return getContext().getColor(dark ? night : light); }

    private void sign(Canvas c, int code, float x, float y, float size, int colour) { sign(c, signs, code, x, y, size, colour); }

    private void sign(Canvas c, Typeface of, int code, float x, float y, float size, int colour) {
        if (of == null) return;
        text.setTypeface(of);
        text.setFontVariationSettings(null);
        text.setTextSize(size);
        text.setColor(colour);
        text.setTextAlign(Paint.Align.CENTER);
        // The signs fill their square from the bottom to the top.
        String s = new String(Character.toChars(code));
        Paint.FontMetrics m = text.getFontMetrics();
        c.drawText(s, x, y - (m.ascent + m.descent) / 2, text);
        text.setTextAlign(Paint.Align.LEFT);
    }

    private void font(int weight, float size, int colour) {
        text.setTypeface(Typeface.create(Typeface.SANS_SERIF, weight, false));
        text.setTextSize(size * dp);
        text.setColor(colour);
    }

    @Override protected void onDraw(Canvas c) {
        places.clear();
        float side = 28 * dp, right = getWidth() - side, x = side, y = 4 * dp;
        int main = colour(android.R.color.system_neutral1_10, android.R.color.system_neutral1_900);
        int soft = colour(android.R.color.system_neutral2_200, android.R.color.system_neutral2_700);
        int tint = colour(android.R.color.system_accent1_200, android.R.color.system_accent1_600);
        int used = 0;
        String align = Prefs.get("lock.align");
        if (align.equals("center") || align.equals("right")) {
            float all = -8 * dp;
            font(600, 14, main);
            for (Chip k : chips) all += text.measureText(k.text) + 50 * dp;
            if (all < right - side) x = align.equals("right") ? right - all : (getWidth() - all) / 2;
        }
        for (Chip k : chips) {
            font(600, 14, main);
            float room = right - x - 42 * dp;
            if (room < 24 * dp) break;
            String s = TextUtils.ellipsize(k.text, text, room, TextUtils.TruncateAt.END).toString();
            float w = text.measureText(s) + 42 * dp;
            RectF r = new RectF(x, y, x + w, y + 36 * dp);
            plate(used++).draw(c, r, 18 * dp, !dark);
            Paint.FontMetrics m = text.getFontMetrics();
            c.drawText(s, x + 31 * dp, r.centerY() - (m.ascent + m.descent) / 2, text);
            sign(c, k.sign, x + 18 * dp, r.centerY(), 18 * dp, tint);
            places.add(r);
            x += w + 8 * dp;
        }
        while (places.size() < chips.size()) places.add(new RectF());
        int rest = song == null ? used : used + 1;
        for (int i = rest; i < plates.size(); i++) plates.get(i).hide();
        if (song == null) return;
        if (!chips.isEmpty()) y += 44 * dp;
        if (full()) {
            player(c, y, plate(used));
            return;
        }
        RectF r = new RectF(side, y, right, y + 60 * dp);
        plate(used).draw(c, r, 20 * dp, !dark);
        RectF art = new RectF(r.left + 8 * dp, r.top + 8 * dp, r.left + 52 * dp, r.top + 52 * dp);
        Bitmap b = cover;
        if (b != null) {
            BitmapShader sh = new BitmapShader(b, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            Matrix m = new Matrix();
            m.setTranslate(art.left, art.top);
            sh.setLocalMatrix(m);
            paint.setColor(0xffffffff);
            paint.setShader(sh);
            c.drawRoundRect(art, 13 * dp, 13 * dp, paint);
            paint.setShader(null);
        } else sign(c, NOTE, art.centerX(), art.centerY(), 24 * dp, tint);
        float stop = r.right - 96 * dp, from = art.right + 12 * dp;
        font(650, 15, main);
        c.drawText(TextUtils.ellipsize(title, text, stop - from, TextUtils.TruncateAt.END).toString(), from, r.top + (artist.isEmpty() ? 35 : 26) * dp, text);
        font(450, 13, soft);
        font(650, 11, tint);
        float tag = tone.isEmpty() ? 0 : text.measureText(tone) + 14 * dp, gap = tag > 0 && !artist.isEmpty() ? 8 * dp : 0;
        font(450, 13, soft);
        String who = TextUtils.ellipsize(artist, text, Math.max(0, stop - from - tag - gap), TextUtils.TruncateAt.END).toString();
        c.drawText(who, from, r.top + 44 * dp, text);
        if (tag > 0) {
            // The music player's own tag.
            float left = from + text.measureText(who) + gap, mid = r.top + 39.3f * dp;
            paint.setColor(tint & 0xffffff | 0x29000000);
            c.drawRoundRect(left, mid - 9.5f * dp, left + tag, mid + 9.5f * dp, 5.7f * dp, 5.7f * dp, paint);
            font(650, 11, tint);
            c.drawText(tone, left + 7 * dp, mid + 4 * dp, text);
        }
        sign(c, playing ? PAUSE : PLAY, r.right - 68 * dp, r.centerY(), 26 * dp, main);
        sign(c, NEXT, r.right - 28 * dp, r.centerY(), 26 * dp, main);
        if (at > 0) {
            paint.setColor(tint);
            c.drawRoundRect(from, r.bottom - 6 * dp, from + (stop - from) * at, r.bottom - 3.5f * dp, 2 * dp, 2 * dp, paint);
        }
        places.add(r);
    }

    private Notes.Plate plate(int i) {
        while (plates.size() <= i) plates.add(notes.new Plate(this));
        return plates.get(i);
    }

    private final RectF bar = new RectF();
    /** Shuffle, back, play, on, repeat, the heart. */
    private final RectF[] keys = {new RectF(), new RectF(), new RectF(), new RectF(), new RectF(), new RectF()};
    private int held = -1;

    /** The panel's player, to the point. */
    private void player(Canvas c, float y, Notes.Plate plate) {
        Context x = getContext();
        // (`dark` is about letters straight on the wallpaper; here they are on glass.)
        boolean night = !dark;
        int ink = x.getColor(night ? android.R.color.system_neutral1_100 : android.R.color.system_neutral1_900);
        int soft = x.getColor(night ? android.R.color.system_neutral2_200 : android.R.color.system_neutral2_700);
        int tint = x.getColor(night ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600);
        int onTint = x.getColor(night ? android.R.color.system_accent1_800 : android.R.color.system_accent1_0);
        int second = x.getColor(night ? android.R.color.system_accent2_700 : android.R.color.system_accent2_100);
        int onSecond = x.getColor(night ? android.R.color.system_accent2_100 : android.R.color.system_accent2_900);
        RectF r = new RectF(16 * dp, y, getWidth() - 16 * dp, y + 150 * dp);
        plate.draw(c, r, Prefs.number("shape.radius", 28) * dp, night);
        int[] can = extras;
        float from = r.left + 18 * dp, stop = r.right - (can[1] >= 0 ? 58 : 18) * dp;
        Bitmap b = cover;
        if (b != null) {
            RectF art = new RectF(from, r.top + 13 * dp, from + 42 * dp, r.top + 55 * dp);
            BitmapShader sh = new BitmapShader(b, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            Matrix m = new Matrix();
            m.setScale(art.width() / b.getWidth(), art.height() / b.getHeight());
            m.postTranslate(art.left, art.top);
            sh.setLocalMatrix(m);
            paint.setColor(0xffffffff);
            paint.setShader(sh);
            c.drawRoundRect(art, 12 * dp, 12 * dp, paint);
            paint.setShader(null);
            from = art.right + 12 * dp;
        }
        font(650, 15.5f, ink);
        c.drawText(TextUtils.ellipsize(title, text, stop - from, TextUtils.TruncateAt.END).toString(), from, r.top + 29 * dp, text);
        font(650, 11, tint);
        float tag = tone.isEmpty() ? 0 : text.measureText(tone) + 14 * dp, gap = tag > 0 && !artist.isEmpty() ? 8 * dp : 0;
        font(450, 13, soft);
        String who = TextUtils.ellipsize(artist, text, Math.max(0, stop - from - tag - gap), TextUtils.TruncateAt.END).toString();
        c.drawText(who, from, r.top + 48 * dp, text);
        if (tag > 0) {
            float left = from + text.measureText(who) + gap, mid = r.top + 43.3f * dp;
            paint.setColor(tint & 0xffffff | 0x29000000);
            c.drawRoundRect(left, mid - 9.5f * dp, left + tag, mid + 9.5f * dp, 5.7f * dp, 5.7f * dp, paint);
            font(650, 11, tint);
            c.drawText(tone, left + 7 * dp, mid + 4 * dp, text);
        }
        if (can[1] >= 0) {
            keys[5].set(r.right - 48 * dp, r.top + 17 * dp, r.right - 14 * dp, r.top + 51 * dp);
            sign(c, can[1] > 0 ? signs : lines, LIKE, keys[5].centerX(), keys[5].centerY(), 24 * dp, can[1] > 0 ? tint : soft);
        } else keys[5].setEmpty();

        // The song's way: a wave while it plays.
        bar.set(r.left + 18 * dp, r.top + 67 * dp, r.right - 18 * dp, r.top + 79 * dp);
        long now = SystemClock.elapsedRealtime();
        float part = seek >= 0 ? seek : length <= 0 ? 0 : playing ? Math.min(1, Math.max(0, (now - started) / (float) length)) : at;
        amp += ((playing && seek < 0 ? 1 : 0) - amp) * 0.12f;
        float mid = bar.centerY(), head = bar.left + bar.width() * part;
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeWidth(4 * dp);
        paint.setStyle(Paint.Style.STROKE);
        paint.setColor(second);
        if (head + 9 * dp < bar.right) c.drawLine(head + 9 * dp, mid, bar.right, mid, paint);
        paint.setColor(tint);
        android.graphics.Path wave = new android.graphics.Path();
        float end = head - 7 * dp, phase = now % 1600 / 1600f * 2 * (float) Math.PI;
        for (float p = bar.left; p <= end; p += 2 * dp) {
            float h = (float) Math.sin((p - bar.left) / dp * 2 * Math.PI / 26 - phase) * 3.2f * dp * amp * Math.min(1, (end - p) / (10 * dp));
            if (p == bar.left) wave.moveTo(p, mid + h); else wave.lineTo(p, mid + h);
        }
        c.drawPath(wave, paint);
        paint.setStyle(Paint.Style.FILL);
        c.drawRoundRect(head - 2 * dp, mid - 10 * dp, head + 2 * dp, mid + 10 * dp, 2 * dp, 2 * dp, paint);

        float d = 44 * dp, w = 68 * dp, g = 10 * dp, small = 38 * dp, top = r.bottom - 14 * dp - d, left = r.centerX() - (2 * d + w + 2 * g) / 2;
        keys[1].set(left, top, left + d, top + d);
        keys[2].set(left + d + g, top, left + d + g + w, top + d);
        keys[3].set(left + d + g + w + g, top, left + 2 * d + 2 * g + w, top + d);
        float in = top + (d - small) / 2;
        if (can[0] >= 0) keys[0].set(left - g - small, in, left - g, in + small); else keys[0].setEmpty();
        if (can[2] >= 0) keys[4].set(keys[3].right + g, in, keys[3].right + g + small, in + small); else keys[4].setEmpty();
        int[] signs = {SHUFFLE, PREVIOUS, playing ? PAUSE : PLAY, NEXT, can[2] == 2 ? ONE : REPEAT};
        boolean[] lit = {can[0] > 0, false, true, false, can[2] > 0};
        for (int i = 0; i < 5; i++) {
            RectF k = keys[i];
            if (k.isEmpty()) continue;
            boolean side = i == 0 || i == 4;
            paint.setColor(lit[i] ? tint : side ? second & 0xffffff | 0x80000000 : second);
            // Playing: a square with soft corners, as in the panel.
            float corner = held == i ? k.height() * 0.28f : i == 2 && playing ? 14 * dp : k.height() / 2;
            c.drawRoundRect(k, corner, corner, paint);
            sign(c, signs[i], k.centerX(), k.centerY(), (side ? 20 : 26) * dp, lit[i] ? onTint : onSecond);
        }
        places.add(r);
        if (isShown() && getAlpha() > 0 && (playing || amp > 0.01f)) postInvalidateOnAnimation();
    }

    private boolean touched(MotionEvent e) {
        float x = e.getX(), y = e.getY();
        MediaController m = song;
        if (!full() || m == null) return false;
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN -> {
                held = -1;
                for (int i = 0; i < 6; i++) if (!keys[i].isEmpty() && x > keys[i].left - 4 * dp && x < keys[i].right + 4 * dp && y > keys[i].top - 4 * dp && y < keys[i].bottom + 4 * dp) held = i;
                if (held < 0 && length > 0 && y > bar.top - 10 * dp && y < bar.bottom + 8 * dp && x > bar.left - 10 * dp && x < bar.right + 10 * dp) {
                    seek = Math.min(1, Math.max(0, (x - bar.left) / bar.width()));
                    getParent().requestDisallowInterceptTouchEvent(true);
                }
                invalidate();
                return held >= 0 || seek >= 0;
            }
            case MotionEvent.ACTION_MOVE -> {
                if (seek < 0) return held >= 0;
                float to = Math.min(1, Math.max(0, (x - bar.left) / bar.width()));
                if ((int) (to * 20) != (int) (seek * 20)) performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK);
                seek = to;
                invalidate();
                return true;
            }
            case MotionEvent.ACTION_CANCEL -> {
                seek = held = -1;
                invalidate();
                return false;
            }
            case MotionEvent.ACTION_UP -> {
                if (seek < 0 && held < 0) return false;
                var t = m.getTransportControls();
                PlaybackState p = m.getPlaybackState();
                if (seek >= 0) {
                    t.seekTo((long) (seek * length));
                    started = SystemClock.elapsedRealtime() - (long) (seek * length);
                    at = seek;
                } else if (keys[held].contains(x, y)) {
                    performHapticFeedback(android.view.HapticFeedbackConstants.CONTEXT_CLICK);
                    String name = held == 0 ? "shuffle" : held == 4 ? "repeat" : held == 5 ? "like" : "";
                    if (held == 1) t.skipToPrevious();
                    else if (held == 3) t.skipToNext();
                    else if (held == 2) { if (playing) t.pause(); else t.play(); }
                    else {
                        PlaybackState.CustomAction k = org.leafy.app.Shade.extra(p, name);
                        if (k != null) t.sendCustomAction(k, k.getExtras());
                        else if (held == 5) t.setRating(android.media.Rating.newHeartRating(extras[1] <= 0));
                    }
                }
                seek = held = -1;
                invalidate();
                work.postDelayed(this::changed, 250);
                return true;
            }
            default -> { return false; }
        }
    }

    private float downX, downY;

    @Override public boolean onTouchEvent(MotionEvent e) {
        if (touched(e)) return true;
        float x = e.getX(), y = e.getY();
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            downX = x;
            downY = y;
            return hit(x, y) >= 0;
        }
        if (e.getActionMasked() == MotionEvent.ACTION_UP && Math.hypot(x - downX, y - downY) < 12 * dp) {
            int i = hit(x, y);
            List<Chip> all = chips;
            if (i >= 0) performHapticFeedback(android.view.HapticFeedbackConstants.CONTEXT_CLICK);
            if (i >= 0 && i < all.size()) {
                if (all.get(i).open != null) all.get(i).open.run();
            } else if (i == all.size() && song != null) {
                RectF r = places.get(i);
                MediaController m = song;
                var t = m.getTransportControls();
                if (full()) { if (m.getSessionActivity() != null) send(m.getSessionActivity()); }
                else if (x > r.right - 48 * dp) t.skipToNext();
                else if (x > r.right - 92 * dp) { if (playing) t.pause(); else t.play(); }
                else if (m.getSessionActivity() != null) send(m.getSessionActivity());
                work.postDelayed(this::changed, 250);
            }
        }
        return true;
    }

    private int hit(float x, float y) {
        for (int i = 0; i < places.size(); i++) if (places.get(i).contains(x, y)) return i;
        return -1;
    }

    /** Android asks for the PIN first, then opens. */
    private void send(PendingIntent p) {
        try {
            p.send(getContext(), 0, null, null, null, null, android.app.ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(android.app.ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle());
            unlock();
        } catch (PendingIntent.CanceledException e) {
            // Gone meanwhile.
        }
    }

    private void open(String app) {
        Intent i = getContext().getPackageManager().getLaunchIntentForPackage(app);
        if (i == null) return;
        getContext().startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        unlock();
    }

    private void unlock() {
        try {
            Object wm = Class.forName("android.view.WindowManagerGlobal").getMethod("getWindowManagerService").invoke(null);
            for (var m : wm.getClass().getMethods()) if (m.getName().equals("dismissKeyguard") && m.getParameterCount() == 2) m.invoke(wm, null, null);
        } catch (ReflectiveOperationException e) {
            android.util.Log.w(Entry.TAG, "unlock", e);
        }
    }
}
