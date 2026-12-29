package org.leafy.hooks;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.BlurMaskFilter;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.View;
import android.view.ViewGroup;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.WeakHashMap;

/** The always-on display: the wallpaper, its brightness, the song's words. */
final class Aod {
    /** Display.STATE_DOZE and STATE_DOZE_SUSPEND: only the first shows what changes. */
    private static final int DOZE = 3, SUSPEND = 4;
    /** The voices behind the first one are smaller. */
    private static final float BEHIND = 0.68f;

    private final Entry x;
    private final ClassLoader cl;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final WeakHashMap<ViewGroup, Night> nights = new WeakHashMap<>();
    private final WeakHashMap<ViewGroup, Words> words = new WeakHashMap<>();
    private Handler work;
    private float doze;
    private Object screen;
    private Method apply;
    private int asked;
    private String set = "";

    Aod(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void install() throws Throwable {
        Class<?> state = cl.loadClass("com.android.systemui.statusbar.StatusBarStateControllerImpl");
        x.after(Entry.find(state, "setDozeAmountInternal", float.class), (self, a, r) -> {
            doze = (Float) a[0];
            nights.keySet().forEach(View::invalidate);
            words.values().forEach(Words::turn);
        });
        x.part("always-on effects", () -> {
            Class<?> c = cl.loadClass("com.android.systemui.statusbar.LightRevealScrim");
            java.lang.reflect.Field opaque = Entry.field(c, "isScrimOpaque"), hears = Entry.field(c, "isScrimOpaqueChangedListener");
            // The wallpaper itself stays, under a veil of ours.
            x.around(Entry.find(c, "onDraw", Canvas.class), k -> effects() ? null : k.proceed());
            x.around(Entry.find(c, "updateScrimOpaque"), k -> {
                if (!effects()) {
                    Object r = k.proceed();
                    covered = opaque.getBoolean(k.getThisObject());
                    return r;
                }
                // Said once that it covers everything, the window must also hear that it no longer does.
                if (!opaque.getBoolean(k.getThisObject()) && !covered) return null;
                covered = false;
                opaque.setBoolean(k.getThisObject(), false);
                if (hears.get(k.getThisObject()) instanceof java.util.function.Consumer<?> l) {
                    @SuppressWarnings("unchecked") var to = (java.util.function.Consumer<Object>) l;
                    to.accept(false);
                }
                return null;
            });
        });
        x.part("always-on brightness", () -> x.around(Entry.find(android.service.dreams.DreamService.class, "setDozeScreenBrightness", float.class), c -> {
            float v = (Float) c.getArg(0), k = Prefs.number("aod.light", 1);
            // Below nought: not said, or off.
            return k == 1 || !(v > 0) ? c.proceed() : c.proceed(new Object[] {Math.min(1, Math.max(0.0005f, v * k))});
        }));
        x.part("always-on words", () -> {
            Class<?> c = cl.loadClass("com.android.systemui.doze.DozeScreenState");
            apply = Entry.find(c, "applyScreenState", int.class);
            x.around(apply, k -> {
                screen = k.getThisObject();
                asked = (Integer) k.getArg(0);
                return asked == SUSPEND && moving() ? k.proceed(new Object[] {DOZE}) : k.proceed();
            });
        });
    }

    float doze() { return doze; }

    private boolean lively, ours, covered;
    private long looked;

    /** Leafy's moving wallpaper goes on behind the clock. */
    private boolean effects() {
        if (!Prefs.on("aod.wall") || !Prefs.on("aod.wall_moves") || Prefs.get("wall.effect").equals("none") || Prefs.context == null) return false;
        long now = SystemClock.uptimeMillis();
        if (looked == 0 || now - looked > 3000) {
            looked = now;
            android.app.WallpaperInfo i = Prefs.context.getSystemService(android.app.WallpaperManager.class).getWallpaperInfo();
            ours = i != null && i.getPackageName().equals("org.leafy.settings");
        }
        return ours;
    }

    private boolean moving() {
        if (lively && effects()) return true;
        for (Words w : words.values()) if (w.live()) return true;
        return false;
    }

    /** The screen has to be awake enough for words that move, and only then. */
    private void screen() {
        if (doze == 1 && screen != null && asked == SUSPEND) x.quiet(() -> apply.invoke(screen, SUSPEND));
    }

    void put(ViewGroup root) {
        if (nights.containsKey(root)) return;
        Context c = root.getContext();
        if (work == null) {
            HandlerThread t = new HandlerThread("leafy-aod", android.os.Process.THREAD_PRIORITY_BACKGROUND);
            t.start();
            work = new Handler(t.getLooper());
            Runnable on = () -> {
                String how = Prefs.get("aod.on");
                if (how.equals(set)) return;
                set = how;
                if (how.equals("on") || how.equals("off")) x.quiet(() -> Settings.Secure.putInt(c.getContentResolver(), "doze_always_on", how.equals("on") ? 1 : 0));
            };
            Prefs.onChange(on);
            c.registerReceiver(new android.content.BroadcastReceiver() {
                @Override public void onReceive(Context c, android.content.Intent i) {
                    lively = i.getBooleanExtra("on", false);
                    screen();
                }
            }, new android.content.IntentFilter("org.leafy.AOD"), "android.permission.SET_WALLPAPER_COMPONENT", main, Context.RECEIVER_EXPORTED);
            on.run();
        }
        Night n = new Night(root);
        nights.put(root, n);
        root.setBackground(n);
        Words w = new Words(root);
        words.put(root, w);
        root.getOverlay().add(w);
        Runnable fit = () -> {
            n.look();
            w.turn();
        };
        root.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> w.setBounds(0, 0, r - l, b - t));
        w.setBounds(0, 0, root.getWidth(), root.getHeight());
        c.getSystemService(android.app.WallpaperManager.class).addOnColorsChangedListener((k, which) -> {
            n.asked = "";
            n.look();
        }, main);
        Prefs.onChange(fit);
        fit.run();
    }

    /** The wallpaper, as much of it as was asked for. */
    private final class Night extends Drawable {
        private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
        private final Matrix m = new Matrix();
        private final View root;
        private Bitmap wall;
        String asked = "";

        Night(View root) { this.root = root; }

        void look() {
            float blur = Prefs.number("aod.wall_blur", 0) * root.getResources().getDisplayMetrics().density;
            String now = Prefs.on("aod.wall") + " " + blur;
            invalidateSelf();
            if (now.equals(asked)) return;
            asked = now;
            if (!Prefs.on("aod.wall")) {
                wall = null;
                return;
            }
            work.postDelayed(() -> {
                Bitmap b = null;
                try (java.io.InputStream in = root.getContext().getContentResolver().openInputStream(Uri.parse("content://org.leafy.settings/still"))) {
                    b = BitmapFactory.decodeStream(in);
                    if (blur > 0 && b != null) b = soft(b, blur);
                } catch (java.io.IOException | RuntimeException e) {
                    // A moving one of somebody else's.
                }
                Bitmap got = b;
                main.post(() -> {
                    wall = got;
                    invalidateSelf();
                });
            }, 700);
        }

        /** Blurred once, on a small copy: nothing to work out while the screen sleeps. */
        private static Bitmap soft(Bitmap b, float radius) {
            float k = Math.min(1, Math.max(3 / radius, 0.03f));
            int w = Math.max(1, Math.round(b.getWidth() * k)), h = Math.max(1, Math.round(b.getHeight() * k)), r = Math.max(1, Math.round(radius * k));
            Bitmap t = Bitmap.createScaledBitmap(b, w, h, true);
            int[] p = new int[w * h], q = new int[w * h];
            t.getPixels(p, 0, w, 0, 0, w, h);
            for (int pass = 0; pass < 3; pass++) {
                box(p, q, w, h, r);
                box(q, p, h, w, r);
            }
            return Bitmap.createBitmap(p, w, h, Bitmap.Config.ARGB_8888);
        }

        /** Each row's running mean, written as a column. */
        private static void box(int[] in, int[] out, int w, int h, int r) {
            int n = 2 * r + 1;
            for (int y = 0; y < h; y++) {
                int a = 0, g = 0, b = 0;
                for (int x = -r; x <= r; x++) {
                    int c = in[y * w + Math.min(w - 1, Math.max(0, x))];
                    a += c >> 16 & 255;
                    g += c >> 8 & 255;
                    b += c & 255;
                }
                for (int x = 0; x < w; x++) {
                    out[x * h + y] = 0xff000000 | a / n << 16 | g / n << 8 | b / n;
                    int in_ = in[y * w + Math.min(w - 1, x + r + 1)], gone = in[y * w + Math.max(0, x - r)];
                    a += (in_ >> 16 & 255) - (gone >> 16 & 255);
                    g += (in_ >> 8 & 255) - (gone >> 8 & 255);
                    b += (in_ & 255) - (gone & 255);
                }
            }
        }

        @Override public void draw(Canvas c) {
            float a = doze * Prefs.number("aod.wall_seen", 0.3f);
            if (effects()) {
                veil(c, a);
                return;
            }
            if (glass != null) glass.setAlpha(0);
            if (wall == null || a <= 0) return;
            float w = getBounds().width(), h = getBounds().height(), k = Math.max(w / wall.getWidth(), h / wall.getHeight()) * 1.02f;
            // A step aside every minute: no point of the screen shows the same thing all night.
            long t = System.currentTimeMillis() / 60_000;
            m.setScale(k, k);
            m.postTranslate((w - wall.getWidth() * k) / 2 + (t % 9 - 4) * w * 0.002f, (h - wall.getHeight() * k) / 2 + (t % 7 - 3) * h * 0.002f);
            paint.setAlpha(Math.round(255 * a));
            c.drawBitmap(wall, m, paint);
        }

        private Drawable glass;

        /** Over the moving one: its blur and as much black as it is not to be seen. */
        private void veil(Canvas c, float a) {
            int blur = Math.round(Prefs.number("aod.wall_blur", 0) * root.getResources().getDisplayMetrics().density);
            if (doze > 0 && blur > 0 && glass == null) glass = Glass.glass(x, root, 0, blur);
            if (glass != null) {
                x.quiet(() -> Entry.find(glass.getClass(), "setBlurRadius", int.class).invoke(glass, Math.round(blur * doze)));
                glass.setAlpha(blur > 0 && doze > 0 ? 255 : 0);
                glass.setBounds(getBounds());
                glass.draw(c);
            }
            c.drawColor(Math.round(255 * (doze - a)) << 24);
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    /** One row of a line: its letters, where each stands and when it is sung. */
    private static final class Row {
        String text = "";
        final List<Float> x = new ArrayList<>();
        final List<Long> from = new ArrayList<>(), to = new ArrayList<>();
        float wide, size = 1;

        /** How far the voice has got. */
        float sweep(long now) {
            for (int i = 0; i < from.size(); i++) {
                if (now < from.get(i)) return x.get(i);
                if (now < to.get(i)) return x.get(i) + (x.get(i + 1) - x.get(i)) * (now - from.get(i)) / (float) (to.get(i) - from.get(i));
            }
            return wide;
        }
    }

    /** Words of one voice: `L`, `V` and `W` of the music app's answer. */
    private static final class Voice {
        boolean behind;
        final StringBuilder text = new StringBuilder();
        final List<Long> from = new ArrayList<>(), to = new ArrayList<>();
    }

    private static final class Line {
        long from, to;
        final List<Voice> voices = new ArrayList<>();
        final List<Row> rows = new ArrayList<>();
        float middle, tall;
        /** Springs without a bounce: where it is, how much it is the one being sung. */
        float y, vy, lit, vlit;
    }

    /** What is sung now, word by word, and what comes next. */
    private final class Words extends Drawable {
        private final Context c;
        private final TextPaint paint = new TextPaint(Paint.ANTI_ALIAS_FLAG);
        private final MediaController.Callback heard = new MediaController.Callback() {
            @Override public void onMetadataChanged(MediaMetadata m) { song(); }
            @Override public void onPlaybackStateChanged(PlaybackState s) { song(); }
            @Override public void onSessionDestroyed() { find(null); }
        };
        private final MediaSessionManager.OnActiveSessionsChangedListener others = this::find;
        private final Runnable tick = this::tick;
        private MediaController from;
        private List<Line> lines = List.of();
        private String of = "";
        private boolean on, busy;
        private float laid;
        private long last;
        private int light = 0xffffffff;

        Words(View root) { c = root.getContext(); }

        boolean live() { return on && !lines.isEmpty() && playing(); }

        private boolean playing() {
            PlaybackState s = from == null ? null : from.getPlaybackState();
            return s != null && s.getState() == PlaybackState.STATE_PLAYING;
        }

        void turn() {
            boolean want = doze > 0 && Prefs.on("aod.words");
            invalidateSelf();
            if (want == on) return;
            on = want;
            last = 0;
            light = c.getColor(android.R.color.system_accent1_200);
            MediaSessionManager m = c.getSystemService(MediaSessionManager.class);
            try {
                if (on) {
                    m.addOnActiveSessionsChangedListener(others, null, main);
                    find(null);
                } else {
                    m.removeOnActiveSessionsChangedListener(others);
                    if (from != null) from.unregisterCallback(heard);
                    from = null;
                    main.removeCallbacks(tick);
                }
            } catch (SecurityException e) {
                android.util.Log.w(Entry.TAG, "no music", e);
            }
        }

        private void find(List<MediaController> all) {
            if (!on) return;
            MediaController best = null;
            for (MediaController k : all != null ? all : c.getSystemService(MediaSessionManager.class).getActiveSessions(null)) {
                PlaybackState s = k.getPlaybackState();
                boolean plays = s != null && s.getState() == PlaybackState.STATE_PLAYING;
                if (best == null || plays) best = k;
                if (plays) break;
            }
            if (from != null) from.unregisterCallback(heard);
            from = best;
            if (from != null) from.registerCallback(heard, main);
            song();
        }

        private void song() {
            if (!on) return;
            MediaMetadata d = from == null ? null : from.getMetadata();
            CharSequence title = d == null ? null : d.getText(MediaMetadata.METADATA_KEY_TITLE), by = d == null ? null : d.getText(MediaMetadata.METADATA_KEY_ARTIST), album = d == null ? null : d.getText(MediaMetadata.METADATA_KEY_ALBUM);
            String now = TextUtils.isEmpty(title) ? "" : one(title) + "\n" + one(by) + "\n" + one(album) + "\n" + d.getLong(MediaMetadata.METADATA_KEY_DURATION);
            if (!now.equals(of)) {
                of = now;
                lines = List.of();
                if (!now.isEmpty()) work.post(() -> {
                    String t = "";
                    try {
                        Bundle b = c.getContentResolver().call(Uri.parse("content://org.leafy.music.now"), "words", now, null);
                        if (b != null) t = b.getString("now", "");
                    } catch (RuntimeException e) {
                        // No Leafy music here.
                    }
                    List<Line> got = read(t);
                    main.post(() -> {
                        if (!now.equals(of)) return;
                        lines = got;
                        laid = 0;
                        screen();
                        tick();
                    });
                });
            }
            screen();
            tick();
        }

        private static String one(CharSequence s) { return s == null ? "" : s.toString().replace('\n', ' ').trim(); }

        private static List<Line> read(String t) {
            List<Line> out = new ArrayList<>();
            for (String s : t.split("\n")) {
                String[] p = s.split("\t", 4);
                if (p.length < 4) continue;
                Line l = out.isEmpty() ? null : out.get(out.size() - 1);
                switch (p[0]) {
                    case "L" -> {
                        out.add(l = new Line());
                        l.from = Long.parseLong(p[1]);
                        l.to = Long.parseLong(p[2]);
                    }
                    case "V" -> {
                        if (l == null) break;
                        l.voices.add(new Voice());
                        l.voices.get(l.voices.size() - 1).behind = p[1].equals("1");
                    }
                    case "W" -> {
                        if (l == null || l.voices.isEmpty()) break;
                        Voice v = l.voices.get(l.voices.size() - 1);
                        long a = Long.parseLong(p[1]), b = Long.parseLong(p[2]);
                        int n = p[3].length();
                        for (int i = 0; i < n; i++) {
                            v.from.add(a + (b - a) * i / n);
                            v.to.add(a + (b - a) * (i + 1) / n);
                        }
                        v.text.append(p[3]);
                    }
                    default -> { }
                }
            }
            return out;
        }

        /** Rows no wider than the screen; done anew when it turns. */
        private void lay(float wide, float px) {
            if (laid == wide) return;
            laid = wide;
            float top = 0;
            for (Line l : lines) {
                l.rows.clear();
                l.tall = 0;
                for (Voice v : l.voices) {
                    float size = v.behind ? BEHIND : 1;
                    face(px * size);
                    String s = v.text.toString();
                    float[] w = new float[s.length()];
                    paint.getTextWidths(s, w);
                    for (int i = 0; i < s.length(); ) {
                        int end = i, gap = -1;
                        float sum = 0;
                        while (end < s.length() && (sum + w[end] <= wide || end == i || s.charAt(end) == ' ')) {
                            sum += w[end];
                            if (s.charAt(end++) == ' ') gap = end;
                        }
                        if (end < s.length() && gap > i) end = gap;
                        int last = end;
                        while (last > i && s.charAt(last - 1) == ' ') last--;
                        while (i < last && s.charAt(i) == ' ') i++;
                        Row r = new Row();
                        r.size = size;
                        r.text = s.substring(i, last);
                        for (int k = i; k < last; k++) {
                            r.x.add(r.wide);
                            r.wide += w[k];
                            r.from.add(v.from.get(k));
                            r.to.add(v.to.get(k));
                        }
                        r.x.add(r.wide);
                        if (last > i) {
                            l.rows.add(r);
                            l.tall += px * 1.3f * size;
                        }
                        i = end;
                    }
                }
                l.middle = top + l.tall / 2;
                if (l.tall > 0) top += l.tall + px * 0.55f;
            }
            last = 0;
        }

        private void face(float size) {
            paint.setTypeface(Typeface.create(Typeface.SANS_SERIF, 700, false));
            paint.setTextSize(size);
        }

        private long at() {
            PlaybackState s = from == null ? null : from.getPlaybackState();
            if (s == null) return 0;
            return s.getPosition() + (playing() ? (long) ((SystemClock.elapsedRealtime() - s.getLastPositionUpdateTime()) * s.getPlaybackSpeed()) : 0);
        }

        /** Thirty times a second while something moves, not at all while nobody sings. */
        private void tick() {
            main.removeCallbacks(tick);
            invalidateSelf();
            if (!live()) return;
            if (busy) {
                main.postDelayed(tick, Math.max(1, Math.round(1000 / Prefs.number("aod.fps", 30)) - 1));
                return;
            }
            long now = at(), next = Long.MAX_VALUE;
            for (Line l : lines) if (l.from > now) next = Math.min(next, l.from);
            if (next < Long.MAX_VALUE) main.postDelayed(tick, Math.max(30, next - now));
        }

        @Override public void draw(Canvas k) {
            if (!on || lines.isEmpty() || !playing()) return;
            long now = at(), clock = SystemClock.uptimeMillis();
            float dp = c.getResources().getDisplayMetrics().density, px = 27 * dp, w = getBounds().width(), h = getBounds().height();
            boolean one = Prefs.get("aod.words_look").equals("one");
            if (one) px = 19 * dp;
            float half = h * 0.2f, middle = h * 0.64f, fade = 56 * dp;
            if (w <= 0) return;
            lay(one ? 1e9f : w - 48 * dp, px);
            int i = -1;
            while (i + 1 < lines.size() && lines.get(i + 1).from <= now) i++;
            int anchor = Math.max(0, i);
            while (anchor > 0 && lines.get(anchor).tall == 0) anchor--;
            while (anchor < lines.size() - 1 && lines.get(anchor).tall == 0) anchor++;
            boolean first = last == 0;
            float dt = first ? 0 : Math.min(0.1f, (clock - last) / 1000f), to = lines.get(anchor).middle;
            last = clock;
            busy = false;
            for (int n = 0; n < lines.size(); n++) {
                Line l = lines.get(n);
                if (l.tall == 0) continue;
                float aim = one ? 0 : l.middle - to, want = n == i ? 1 : 0;
                if (first) {
                    l.y = aim;
                    l.lit = want;
                    l.vy = l.vlit = 0;
                } else {
                    // Those below follow a little later: the text pours upwards.
                    float o = (float) Math.sqrt(190 / (1 + 0.16f * Math.min(8, Math.max(0, n - anchor)))), e = (float) Math.exp(-o * dt), d = l.y - aim, q = l.vy + o * d;
                    l.y = aim + (d + q * dt) * e;
                    l.vy = (l.vy - o * q * dt) * e;
                    o = 20.5f;
                    e = (float) Math.exp(-o * dt);
                    d = l.lit - want;
                    q = l.vlit + o * d;
                    l.lit = want + (d + q * dt) * e;
                    l.vlit = (l.vlit - o * q * dt) * e;
                }
                if (one) {
                    busy |= Math.abs(l.lit - want) > 0.004f;
                    if (l.lit > 0.01f) single(k, l, now, w, middle + (n < i ? -1 : n > i ? 1 : l.vlit < 0 ? -1 : 1) * (1 - l.lit) * px * 0.9f, px, w - 56 * dp);
                    if (n == i && now < l.rows.get(0).to.get(l.rows.get(0).to.size() - 1)) busy = true;
                    continue;
                }
                if (Math.abs(l.y) > half + l.tall) continue;
                busy |= Math.abs(l.y - aim) > 0.3f || Math.abs(l.lit - want) > 0.004f;
                float y = middle + l.y - l.tall / 2;
                for (Row r : l.rows) {
                    float tall = px * 1.3f * r.size, at = y + tall / 2;
                    y += tall;
                    float edge = Math.min(1, Math.max(0, (half - Math.abs(at - middle)) / fade)), seen = edge * edge * (3 - 2 * edge) * doze;
                    if (seen < 0.01f) continue;
                    row(k, r, now, w / 2, at, px * r.size, l.lit, seen, Math.min(1, Math.abs(at - middle) / half) * 5 * dp * (1 - l.lit));
                    if (n == i && now < r.to.get(r.to.size() - 1)) busy = true;
                }
            }
        }

        /** The line alone; one longer than the screen goes sideways with the voice. */
        private void single(Canvas k, Line l, long now, float w, float at, float px, float room) {
            Row r = l.rows.get(0);
            float over = Math.max(0, r.wide - room) / 2, side = Math.min(over, Math.max(-over, r.wide / 2 - r.sweep(now)));
            float seen = l.lit * l.lit * doze, from = (w - room) / 2;
            if (over == 0) {
                row(k, r, now, w / 2, at, px, 1, seen, 0);
                return;
            }
            int layer = k.saveLayer(from, at - px * 1.5f, w - from, at + px * 1.5f, null);
            row(k, r, now, w / 2 + side, at, px, 1, seen, 0);
            Paint edge = new Paint();
            float soft = Math.min(0.2f, 1.4f * px / room);
            edge.setShader(new android.graphics.LinearGradient(from, 0, w - from, 0, new int[] {side < over - 1 ? 0 : 0xff000000, 0xff000000, 0xff000000, side > 1 - over ? 0 : 0xff000000}, new float[] {0, soft, 1 - soft, 1}, android.graphics.Shader.TileMode.CLAMP));
            edge.setBlendMode(android.graphics.BlendMode.DST_IN);
            k.drawRect(from, at - px * 1.5f, w - from, at + px * 1.5f, edge);
            k.restoreToCount(layer);
        }

        /** As in the music app: letters rise and brighten with the voice, a glow around it. */
        private void row(Canvas k, Row r, long now, float centre, float at, float px, float lit, float seen, float blur) {
            face(px);
            paint.setMaskFilter(blur > 1 ? new BlurMaskFilter(blur, BlurMaskFilter.Blur.NORMAL) : null);
            float rest = 0.42f, size = 0.88f + 0.12f * lit, left = -r.wide / 2, base = px * 0.36f, sweep = left + r.sweep(now);
            k.save();
            k.translate(centre, at);
            k.scale(size, size);
            if (lit < 0.02f) {
                paint.setColor(shade(rest * seen));
                k.drawText(r.text, left, base, paint);
            } else for (int i = 0; i < r.text.length(); i++) {
                if (r.text.charAt(i) == ' ') continue;
                float x = left + r.x.get(i), wide = r.x.get(i + 1) - r.x.get(i), past = (sweep - x - wide / 2) / px;
                float up = step(-0.35f, 0.85f, past) * lit * 0.075f * px, on = Math.min(1, Math.max(0, (sweep - x + wide * 0.3f) / (wide * 1.3f))) * lit;
                float grown = 1 + 0.05f * lit * (float) Math.exp(-past * past * 2.5f);
                float glow = (past > 0 ? (float) Math.exp(-past / 2.4f) : step(-0.9f, 0, past)) * lit * 0.5f * seen;
                k.save();
                k.translate(x + wide / 2, base - up);
                k.scale(grown, grown);
                if (glow > 0.02f && sweep > left + 1) {
                    paint.setMaskFilter(new BlurMaskFilter(px * 0.24f, BlurMaskFilter.Blur.NORMAL));
                    paint.setColor(light & 0xffffff | Math.round(255 * glow) << 24);
                    k.drawText(r.text, i, i + 1, -wide / 2, 0, paint);
                    paint.setMaskFilter(null);
                }
                paint.setColor(shade((rest + (1 - rest) * on) * seen));
                k.drawText(r.text, i, i + 1, -wide / 2, 0, paint);
                k.restore();
            }
            k.restore();
        }

        private static float step(float a, float b, float x) {
            float t = Math.min(1, Math.max(0, (x - a) / (b - a)));
            return t * t * (3 - 2 * t);
        }

        private static int shade(float a) { return Math.round(255 * a) << 24 | 0xffffff; }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }
}
