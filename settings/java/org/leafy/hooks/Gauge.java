package org.leafy.hooks;

import android.animation.ValueAnimator;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.BatteryManager;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;
import android.widget.ImageView;
import android.widget.TextView;

/** Android's page about the battery begins with a large battery, the one about storage with a column of what takes it. */
final class Gauge {
    private static final String BAR = "com.android.settingslib.widget.UsageProgressBarPreference", ITEMS = "com.android.settings.deviceinfo.storage.StorageItemPreferenceController";
    /** Kinds of files as Android calls them, always in this order and these colours: the wallpaper's, lighter and darker in turn. */
    private static final String[] KINDS = {"allAppsExceptGamesSize", "audioSize", "imagesSize", "gamesSize", "videosSize", "documentsSize", "otherSize", "trashSize", "systemSize", "temporaryFilesSize"};
    private static final String[] ROWS = {"mAppsPreference", "mAudioPreference", "mImagesPreference", "mGamesPreference", "mVideosPreference", "mDocumentsPreference", "mOtherPreference", "mTrashPreference", "mSystemPreference", "mTemporaryFilesPreference"};
    private static final int[] LIGHT = {android.R.color.system_accent1_600, android.R.color.system_accent3_400, android.R.color.system_accent2_600, android.R.color.system_accent1_300, android.R.color.system_accent3_700, android.R.color.system_accent2_400, android.R.color.system_accent1_500, android.R.color.system_accent3_300, android.R.color.system_neutral2_400, android.R.color.system_accent2_700};
    private static final int[] DARK = {android.R.color.system_accent1_200, android.R.color.system_accent3_400, android.R.color.system_accent2_200, android.R.color.system_accent1_500, android.R.color.system_accent3_200, android.R.color.system_accent2_500, android.R.color.system_accent1_300, android.R.color.system_accent3_500, android.R.color.system_neutral2_500, android.R.color.system_accent2_300};

    private final Entry x;
    private final long[] sizes = new long[KINDS.length];
    private long total, taken;
    private final java.util.Map<Object, Integer> kind = new java.util.WeakHashMap<>();
    private java.lang.ref.WeakReference<Face> column = new java.lang.ref.WeakReference<>(null);

    Gauge(Entry x) { this.x = x; }

    void install(ClassLoader cl) throws Throwable {
        Class<?> bar = cl.loadClass(BAR), row = cl.loadClass("androidx.preference.Preference"), holder = cl.loadClass("androidx.preference.PreferenceViewHolder");
        java.lang.reflect.Field item = Entry.field(holder, "itemView");
        x.after(Entry.find(bar, "onBindViewHolder", holder), (self, a, r) -> {
            String key = String.valueOf(Entry.find(row, "getKey").invoke(self));
            boolean cell = key.equals("battery_header");
            if (!cell && !key.equals("storage_summary") || !(item.get(a[0]) instanceof ViewGroup in)) return;
            Face f = in.findViewWithTag("leafy");
            Typeface font = null;
            for (int i = 0; i < in.getChildCount(); i++) if (in.getChildAt(i) != f) {
                if (font == null) font = font(in.getChildAt(i));
                in.getChildAt(i).setVisibility(View.GONE);
            }
            if (f == null) {
                f = cell ? new Cell(in.getContext()) : new Column(in.getContext());
                f.setTag("leafy");
                f.font = font == null ? Typeface.DEFAULT : font;
                in.addView(f, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.round((cell ? 148 : 272) * f.dp)));
            }
            f.under = text(bar, self, "mBottomSummary");
            if (cell) {
                Intent b = f.getContext().registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
                f.to(b == null ? Entry.field(bar, "mPercent").getInt(self) / 100f : b.getIntExtra("level", 0) / (float) b.getIntExtra("scale", 100));
                f.invalidate();
            } else {
                f.under = text(bar, self, "mTotalSummary");
                column = new java.lang.ref.WeakReference<>(f);
                f.to(1);
            }
            f.setContentDescription(text(bar, self, "mUsageSummary") + " " + f.under);
        });
        Class<?> items = cl.loadClass(ITEMS);
        x.after(Entry.find(items, "onLoadFinished", android.util.SparseArray.class, int.class), (self, a, r) -> {
            if (a[0] == null) return;
            Object all = Entry.find(items, "getSizeInfo", android.util.SparseArray.class, int.class).invoke(self, a[0], a[1]);
            if (all == null) return;
            for (int i = 0; i < KINDS.length; i++) {
                int at = i;
                x.quiet(() -> sizes[at] = Entry.field(all.getClass(), KINDS[at]).getLong(all));
            }
            total = Entry.field(items, "mTotalSize").getLong(self);
            taken = Entry.field(items, "mUsedBytes").getLong(self);
            for (int i = 0; i < ROWS.length; i++) {
                int at = i;
                x.quiet(() -> { Object p = Entry.field(items, ROWS[at]).get(self); if (p != null && kind.put(p, at) == null) Entry.find(row, "notifyChanged").invoke(p); });
            }
            Face f = column.get();
            if (f != null) f.invalidate();
        });
        // Its invitation to another app: what it leads to is in Files already.
        x.part("invitation", () -> x.around(Entry.find(cl.loadClass("com.android.settings.deviceinfo.storage.ManageStoragePreferenceController"), "getAvailabilityStatus"), c -> 3));
        // Their rows say which colour is whose; the bars in them would say it all twice.
        x.after(Entry.find(cl.loadClass("com.android.settings.deviceinfo.StorageItemPreference"), "onBindViewHolder", holder), (self, a, r) -> {
            Integer k = kind.get(self);
            if (!(item.get(a[0]) instanceof View in) || k == null) return;
            View line = in.findViewById(android.R.id.progress);
            if (line != null) line.setVisibility(View.GONE);
            ImageView i = in.findViewById(android.R.id.icon);
            if (i == null) return;
            float dp = in.getResources().getDisplayMetrics().density;
            GradientDrawable d = new GradientDrawable();
            d.setColor(colour(in.getContext(), k));
            d.setCornerRadius((Prefs.on("shape.sharp") ? 0 : 13) * dp);
            i.setBackground(d);
            i.setImageTintList(android.content.res.ColorStateList.valueOf(Color.luminance(colour(in.getContext(), k)) > 0.25f ? 0xff1b1b1f : Color.WHITE));
            i.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
            int pad = Math.round(8 * dp);
            i.setPadding(pad, pad, pad, pad);
            i.setMaxWidth(Math.round(40 * dp));
            i.setMaxHeight(Math.round(40 * dp));
            i.getLayoutParams().width = i.getLayoutParams().height = Math.round(40 * dp);
            i.setTranslationX(-6 * dp);
            i.requestLayout();
        });
    }

    private static CharSequence text(Class<?> bar, Object self, String name) throws Exception {
        Object t = Entry.field(bar, name).get(self);
        return t instanceof CharSequence s ? s : "";
    }

    private static Typeface font(View v) {
        if (v instanceof TextView t) return t.getTypeface();
        if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) { Typeface f = font(g.getChildAt(i)); if (f != null) return f; }
        return null;
    }

    private static boolean dark(Context c) { return c.getResources().getConfiguration().isNightModeActive(); }

    private static int colour(Context c, int kind) { return c.getColor((dark(c) ? DARK : LIGHT)[kind]); }

    private abstract static class Face extends View {
        final float dp = getResources().getDisplayMetrics().density;
        final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        Typeface font;
        CharSequence under = "";
        float now, goal = -1;
        private ValueAnimator run;

        Face(Context c) { super(c); }

        void to(float v) {
            if (v == goal) return;
            goal = v;
            if (run != null) run.cancel();
            if (!ValueAnimator.areAnimatorsEnabled()) { now = v; invalidate(); return; }
            run = ValueAnimator.ofFloat(now, v);
            run.setDuration(900);
            run.setInterpolator(new PathInterpolator(0.05f, 0.7f, 0.1f, 1));
            run.addUpdateListener(a -> { now = (float) a.getAnimatedValue(); invalidate(); });
            run.start();
        }

        int color(int light, int dark) { return getContext().getColor(dark(getContext()) ? dark : light); }
        int ink() { return color(android.R.color.system_on_surface_light, android.R.color.system_on_surface_dark); }
        int soft() { return color(android.R.color.system_on_surface_variant_light, android.R.color.system_on_surface_variant_dark); }

        void word(Canvas c, String s, float size, boolean heavy, float x, float middle, float room, int color) {
            p.setShader(null);
            p.setStyle(Paint.Style.FILL);
            p.setTypeface(Typeface.create(font, heavy ? 600 : 400, false));
            p.setTextAlign(Paint.Align.CENTER);
            p.setTextSize(size * dp);
            float w = p.measureText(s);
            if (w > room) p.setTextSize(size * dp * room / w);
            p.setColor(color);
            c.drawText(s, x, middle - (p.ascent() + p.descent()) / 2, p);
        }
    }

    private static final class Cell extends Face {
        private final Path wave = new Path(), body = new Path(), bolt = new Path();

        Cell(Context c) { super(c); }

        @Override protected void onDraw(Canvas c) {
            Intent b = getContext().registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            boolean fed = b != null && b.getIntExtra("plugged", 0) != 0, full = b != null && b.getIntExtra("status", 0) == BatteryManager.BATTERY_STATUS_FULL || goal >= 1;
            boolean low = goal <= 0.15f && !fed;
            float w = Math.min(248 * dp, getWidth() - 80 * dp), h = 116 * dp, x = (getWidth() - w - 14 * dp) / 2, y = 16 * dp;
            float corner = Prefs.on("shape.sharp") ? 0 : 38 * dp;
            int on = low ? color(android.R.color.system_error_light, android.R.color.system_error_dark) : color(android.R.color.system_primary_light, android.R.color.system_primary_dark);
            int over = low ? color(android.R.color.system_on_error_light, android.R.color.system_on_error_dark) : color(android.R.color.system_on_primary_light, android.R.color.system_on_primary_dark);
            RectF r = new RectF(x, y, x + w, y + h);
            p.setStyle(Paint.Style.FILL);
            p.setColor(on & 0xffffff | 0x38000000);
            c.drawRoundRect(r, corner, corner, p);
            // The pole; full once the battery is.
            if (goal >= 0.995f) p.setColor(on);
            c.drawRoundRect(x + w + 5 * dp, y + h * 0.32f, x + w + 14 * dp, y + h * 0.68f, corner == 0 ? 0 : 4.5f * dp, corner == 0 ? 0 : 4.5f * dp, p);
            body.rewind();
            body.addRoundRect(r, corner, corner, Path.Direction.CW);
            boolean moves = fed && !full && ValueAnimator.areAnimatorsEnabled();
            float edge = x + w * now, high = now >= 0.995f || now <= 0.02f ? 0 : 4 * dp, turn = moves ? android.os.SystemClock.uptimeMillis() % 2400 / 2400f * 6.2832f : 0;
            wave.rewind();
            wave.moveTo(x, y);
            for (float t = 0; t <= h; t += 2 * dp) wave.lineTo(edge + high * (float) Math.sin(t / h * 6.2832f * 1.5f + turn), y + t);
            wave.lineTo(x, y + h);
            wave.close();
            c.save();
            c.clipPath(body);
            p.setColor(on);
            c.drawPath(wave, p);
            c.restore();
            String n = Math.round(now * 100) + "%";
            float mid = x + w / 2 + (fed ? 14 * dp : 0);
            // Its two inks meet where the charge ends.
            for (int i = 0; i < 2; i++) {
                c.save();
                c.clipPath(wave);
                if (i == 0) { c.restore(); c.save(); c.clipOutPath(wave); }
                int color = i == 0 ? ink() : over;
                word(c, n, 50, true, mid, y + h / 2, w * 0.7f, color);
                if (fed) {
                    float s = 34 * dp, bx = mid - p.measureText(n) / 2 - 30 * dp, by = y + h / 2 - s / 2;
                    bolt.rewind();
                    bolt.moveTo(bx + s * 0.42f, by);
                    bolt.lineTo(bx, by + s * 0.58f);
                    bolt.lineTo(bx + s * 0.28f, by + s * 0.58f);
                    bolt.lineTo(bx + s * 0.2f, by + s);
                    bolt.lineTo(bx + s * 0.64f, by + s * 0.4f);
                    bolt.lineTo(bx + s * 0.36f, by + s * 0.4f);
                    bolt.close();
                    p.setStyle(Paint.Style.FILL_AND_STROKE);
                    p.setStrokeWidth(2.5f * dp);
                    p.setStrokeJoin(Paint.Join.ROUND);
                    c.drawPath(bolt, p);
                    p.setStyle(Paint.Style.FILL);
                }
                c.restore();
            }
            // Slowly, and only while it is charged and looked at.
            if (moves && isShown()) postInvalidateDelayed(33);
        }
    }

    private final class Column extends Face {
        private final Path body = new Path();

        Column(Context c) { super(c); }

        @Override protected void onDraw(Canvas c) {
            long used = 0;
            for (long s : sizes) used += Math.max(0, s);
            long real = taken > 0 ? taken : used;
            boolean sharp = Prefs.on("shape.sharp"), pl = getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
            float w = 104 * dp, h = getHeight() - 32 * dp, y = 16 * dp, corner = sharp ? 0 : 30 * dp, small = sharp ? 0 : 7 * dp, gap = 3 * dp;
            float x = Math.max(24 * dp, (getWidth() - w - 32 * dp - 170 * dp) / 2);
            p.setStyle(Paint.Style.FILL);
            int track = color(android.R.color.system_primary_light, android.R.color.system_primary_dark) & 0xffffff | 0x30000000;
            body.rewind();
            body.addRoundRect(x, y, x + w, y + h, corner, corner, Path.Direction.CW);
            c.save();
            c.clipPath(body);
            if (total <= 0 || used <= 0) {
                p.setColor(track);
                c.drawPaint(p);
            } else {
                // Whatever is there is seen; the larger ones share what is left.
                float least = 9 * dp, low = 0;
                float[] tall = new float[sizes.length + 1];
                long all = used + Math.max(0, total - real), rest = 0;
                for (int i = 0; i <= sizes.length; i++) {
                    long s = i == sizes.length ? all - used : sizes[i];
                    if (s < all / 2000) continue;
                    if (h * s / all < least) { tall[i] = least; low += least; } else { tall[i] = -1; rest += s; }
                }
                float at = y + h, free = y + h;
                for (int i = 0; i <= sizes.length; i++) {
                    long s = i == sizes.length ? all - used : sizes[i];
                    if (tall[i] == 0) continue;
                    // They grow up from the bottom; what is free gives way.
                    float t = tall[i] < 0 ? Math.max(least, (h - low) * s / rest) : tall[i], top = i == sizes.length ? y : at - t * now;
                    p.setColor(i == sizes.length ? track : colour(getContext(), i));
                    if (at - gap > top) c.drawRoundRect(x, top, x + w, at - (at == free ? 0 : gap), small, small, p);
                    at = top;
                }
            }
            c.restore();
            float left = x + w + 32 * dp, room = getWidth() - left - 20 * dp;
            Context k = getContext();
            line(c, android.text.format.Formatter.formatShortFileSize(k, real), 44, true, left, y + h * 0.3f, room, ink());
            line(c, under.toString(), 16, false, left, y + h * 0.5f, room, soft());
            if (total > real) line(c, (pl ? "Wolne " : "Free ") + android.text.format.Formatter.formatShortFileSize(k, total - real), 16, false, left, y + h * 0.62f, room, soft());
        }

        private void line(Canvas c, String s, float size, boolean heavy, float x, float middle, float room, int color) {
            p.setTypeface(Typeface.create(font, heavy ? 600 : 400, false));
            p.setTextSize(size * dp);
            word(c, s, size, heavy, x + Math.min(room, p.measureText(s)) / 2, middle, room, color);
        }
    }
}
