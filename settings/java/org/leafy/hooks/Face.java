package org.leafy.hooks;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import java.util.Calendar;

/**
 * Another clock over the lock screen, painted where Android's own one stands:
 * that one is only made invisible, so its place, its moves and its light at
 * night stay as they were.
 */
public final class Face extends Drawable {
    private static final String[] DOTS = {
        "0111010001100111010111001100010111000100011000010000100001000010001110", // 0 1
        "0111010001000010001000100010001111111111000100010000010000011000101110", // 2 3
        "0001000110010101001011111000100001011111100001111000001000011000101110", // 4 5
        "0011001000100001111010001100010111011111000010001000100010000100001000", // 6 7
        "0111010001100010111010001100010111001110100011000101111000010001001100", // 8 9
    };
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF in = new RectF();
    private final Matrix place = new Matrix();
    private String style = "";
    private int one = 0xffffffff, two = 0xffffffff, plate = 0xffffffff, minute = -1;
    private boolean full;
    private float alpha;
    private android.graphics.Bitmap ground;
    private float clear, lift = 1;
    private int wide, high;

    /** Glass digits: the blurred wallpaper of a {@code w} by {@code h} screen shines through them, {@code clear} of it. True when that is new. */
    public boolean glass(android.graphics.Bitmap ground, int w, int h, float clear) {
        if (ground == this.ground && clear == this.clear && w == wide && h == high) return false;
        if (ground != this.ground && ground != null) {
            // The closer the wallpaper is to the digits' own light, the more they need of it.
            android.graphics.Bitmap dot = android.graphics.Bitmap.createScaledBitmap(ground, 1, 1, true);
            float l = android.graphics.Color.luminance(dot.getPixel(0, 0));
            lift = 1.35f - .5f * Math.abs(l - .5f);
        }
        this.ground = ground;
        this.clear = clear;
        wide = w;
        high = h;
        return true;
    }

    /** Where and how; true when it has to be painted again. */
    public boolean put(Context c, String style, Rect at, Matrix m, float alpha, boolean dark, boolean full) {
        Calendar now = Calendar.getInstance();
        int minute = now.get(Calendar.HOUR_OF_DAY) * 60 + now.get(Calendar.MINUTE);
        int one = c.getColor(dark ? android.R.color.system_accent1_700 : android.R.color.system_accent1_100);
        int two = c.getColor(dark ? android.R.color.system_accent3_600 : android.R.color.system_accent3_200);
        RectF r = new RectF(at);
        if (r.equals(in) && m.equals(place) && style.equals(this.style) && alpha == this.alpha && minute == this.minute && one == this.one && two == this.two && full == this.full) return false;
        in.set(r);
        place.set(m);
        this.style = style;
        this.alpha = alpha;
        this.minute = minute;
        this.one = one;
        this.two = two;
        plate = c.getColor(dark ? android.R.color.system_accent1_100 : android.R.color.system_accent1_800);
        this.full = full;
        return true;
    }

    @Override public void draw(Canvas c) {
        if (alpha <= 0 || in.isEmpty()) return;
        String h = two(minute / 60), m = two(minute % 60);
        int layer = c.saveLayerAlpha(null, Math.round(alpha * 255));
        c.save();
        c.concat(place);
        switch (style) {
            case "duo" -> stacked(c, h, m, 800, 1, .82f);
            case "column" -> stacked(c, h, m, 900, 1.35f, .7f);
            case "single" -> line(c, h + ":" + m, false);
            case "outline" -> line(c, h + ":" + m, true);
            case "dots" -> dots(c, h, m);
            case "overlap" -> overlap(c, h, m);
            case "bubble" -> bubble(c, h, m);
            case "bigdots" -> { if (full) bigDots(c, h, m); else dots(c, h, m); }
            case "dial" -> dial(c);
            case "slim" -> slim(c, h, m);
            case "glass" -> glass(c, h + ":" + m);
            case "serif" -> serif(c, h + ":" + m);
            case "flex" -> pair(c, h, m, 1000, 200, false);
            case "corner" -> pair(c, h, m, 200, 900, true);
            case "script" -> other(c, h + ":" + m, "cursive", 700, 1.1f);
            case "mono" -> other(c, h + ":" + m, "monospace", 700, 1.35f);
            case "tall" -> tall(c, h, m);
            case "led" -> led(c, h, m);
            case "swiss" -> swiss(c);
            case "cut" -> cut(c, h, m);
            case "boxes" -> boxes(c, h, m);
            case "arcs" -> arcs(c, h, m);
            case "stairs" -> stairs(c, h, m);
            case "giant" -> giant(c, h, m);
            case "side" -> side(c, h, m);
            case "leaf" -> leaf(c, h, m);
            case "cookie" -> cookie(c);
            case "words" -> spoken(c);
            case "echo" -> echo(c, h, m);
            case "stripes" -> stripes(c, h, m);
            case "wave" -> wave(c, h, m);
            case "orbit" -> orbit(c, h, m);
            case "roman" -> roman(c);
            case "clear" -> typed(c, h + ":" + m, "inter", 600, 1);
            case "lofty" -> typed(c, h + ":" + m, "inter", 500, full ? 2.1f : 1);
            case "soft" -> typed(c, h + ":" + m, "nunito", 400, 1);
            case "book" -> typed(c, h + ":" + m, "newsreader", 400, 1.05f);
            case "stencil" -> typed(c, h + ":" + m, "stencil", 400, 1);
            case "matrix" -> typed(c, h + ":" + m, "doto", 400, 1);
            case "lamps" -> twoRows(c, h, m, "doto", 400);
            case "needle" -> needle(c);
            case "tiles" -> metro(c, h, m);
            case "bloom" -> growth(c, h, m);
            case "margin" -> magazine(c, h, m);
            case "hollow" -> half(c, h, m);
            case "slant" -> slash(c, h, m);
            case "rhomb" -> { if (full) rhomb(c, h, m); else stacked(c, h, m, 800, 1, .82f); }
            case "pills" -> pills(c, h, m);
            case "moon" -> moon(c, h, m);
            case "bars" -> bars(c, h, m);
            case "neon" -> neon(c, h, m);
            case "solid" -> solid(c, h, m);
            case "sun" -> sun(c, h, m);
            case "ribbon" -> ribbon(c, h, m);
            case "binary" -> binary(c, h, m);
            case "petals" -> petals(c, m);
            case "rays" -> rays(c, h, m);
            case "domino" -> domino(c, h, m);
            case "stitch" -> stitch(c, h, m);
            case "bricks" -> bricks(c, h, m);
            case "route" -> route(c, h, m);
            case "eclipse" -> eclipse(c, h, m);
            case "sand" -> sand(c, h, m);
            case "barcode" -> barcode(c, h, m);
            case "stars" -> stars(c, h, m);
            case "record" -> record(c, h, m);
            case "honey" -> honey(c, h, m);
            case "spiral" -> spiral(c, h, m);
            case "tape" -> tape(c, h, m);
            case "sketch" -> sketch(c, h, m);
            case "blinds" -> blinds(c, h, m);
            default -> hands(c);
        }
        c.restore();
        if (ground != null && clear > 0 && !style.equals("needle")) {
            Paint p = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.DITHER_FLAG);
            p.setBlendMode(android.graphics.BlendMode.SRC_ATOP);
            p.setAlpha(Math.round(clear * 255));
            c.drawBitmap(ground, null, new RectF(0, 0, wide, high), p);
            // Light falls on it from above; dark digits stay dark.
            RectF b = new RectF(in);
            place.mapRect(b);
            boolean pale = android.graphics.Color.luminance(one) > .4f;
            int light = pale ? 0xffffff : 0;
            paint.reset();
            paint.setBlendMode(android.graphics.BlendMode.SRC_ATOP);
            paint.setShader(new android.graphics.LinearGradient(0, b.top, 0, b.bottom, Math.round(150 * lift * clear) << 24 | light, Math.round(70 * lift * clear) << 24 | light, android.graphics.Shader.TileMode.CLAMP));
            c.drawRect(0, 0, wide, high, paint);
        }
        c.restoreToCount(layer);
    }

    RectF where() { return new RectF(in); }

    private final RectF tight = new RectF();
    private String tightOf = "";

    /** What the digits really take, before they are moved. */
    RectF tight() {
        String now = style + in + full + minute;
        if (now.equals(tightOf) || in.isEmpty()) return new RectF(tight);
        tightOf = now;
        float k = 8;
        int w = Math.max(1, Math.round(in.right / k)) + 40, h = Math.max(1, Math.round(in.bottom / k)) + 40;
        Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Face f = new Face();
        f.in.set(in);
        f.style = style;
        f.alpha = 1;
        f.minute = minute;
        f.one = f.two = 0xffffffff;
        f.full = full;
        Canvas c = new Canvas(b);
        c.scale(1 / k, 1 / k);
        f.draw(c);
        int[] all = new int[w * h];
        b.getPixels(all, 0, w, 0, 0, w, h);
        int l = w, t = h, r = -1, e = -1;
        for (int i = 0; i < all.length; i++) if (all[i] >>> 24 > 30) {
            l = Math.min(l, i % w);
            r = Math.max(r, i % w);
            t = Math.min(t, i / w);
            e = Math.max(e, i / w);
        }
        tight.set(l * k, t * k, (r + 1) * k, (e + 1) * k);
        if (r < 0) tight.set(in);
        return new RectF(tight);
    }

    private static String two(int n) { return (n < 10 ? "0" : "") + n; }

    private void font(int weight) {
        paint.reset();
        paint.setAntiAlias(true);
        paint.setTypeface(Typeface.create(Typeface.SANS_SERIF, weight, false));
        paint.setFontFeatureSettings("tnum");
    }

    /** The text as big as fits a box, standing on its left or in its middle. */
    private Path words(String s, float w, float h, float tall, RectF box) {
        paint.setTextSize(100);
        Path p = new Path();
        paint.getTextPath(s, 0, s.length(), 0, 0, p);
        RectF b = new RectF();
        p.computeBounds(b, true);
        float k = Math.min(w / b.width(), h / (b.height() * tall));
        Matrix m = new Matrix();
        m.setTranslate(-b.left, -b.top);
        m.postScale(k, k * tall);
        p.transform(m);
        p.computeBounds(box, true);
        return p;
    }

    private float left(float w) { return full ? in.centerX() - w / 2 : in.left; }

    private void line(Canvas c, String s, boolean hollow) {
        font(hollow ? 800 : 650);
        RectF b = new RectF();
        Path p = words(s, in.width() * (full ? .86f : 1), in.height() * (full ? .5f : .86f), 1, b);
        c.save();
        c.translate(left(b.width()), in.centerY() - b.height() / 2);
        paint.setColor(one);
        if (hollow) {
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(b.height() * .035f);
            paint.setStrokeJoin(Paint.Join.ROUND);
        }
        c.drawPath(p, paint);
        c.restore();
    }

    /** Hours over minutes; beside them where there is no height. */
    private void stacked(Canvas c, String h, String m, int weight, float tall, float wide) {
        font(weight);
        boolean over = in.height() > in.width() * .45f && full;
        RectF a = new RectF(), b = new RectF();
        float gap = over ? in.height() * .03f : in.height() * .16f;
        float w = over ? in.width() * wide : in.width() / 2 - gap, y = over ? (in.height() - gap) / 2 * .92f : in.height() * .9f;
        Path p = words(h, w, y, tall, a), q = words(m, w, y, tall, b);
        float all = over ? a.height() + gap + b.height() : a.height();
        float top = in.centerY() - all / 2;
        float x = over ? 0 : left(a.width() + gap + b.width());
        c.save();
        c.translate(over ? in.centerX() - a.width() / 2 : x, top);
        paint.setColor(one);
        c.drawPath(p, paint);
        c.restore();
        c.save();
        c.translate(over ? in.centerX() - b.width() / 2 : x + a.width() + gap, over ? top + a.height() + gap : top);
        paint.setColor(two);
        c.drawPath(q, paint);
        c.restore();
    }

    /** Round dots, five by seven a digit. */
    private void dots(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        // Four digits, a gap between each and a colon: 25 dots wide.
        float s = Math.min(in.width() * (full ? .88f : 1) / 25, in.height() * .9f / 7);
        float x = left(25 * s), y = in.centerY() - 3.5f * s;
        String all = h + m;
        for (int d = 0; d < 4; d++) {
            int n = all.charAt(d) - '0';
            String bits = DOTS[n / 2];
            float at = x + (d * 6 + (d > 1 ? 2 : 0)) * s;
            paint.setColor(d > 1 ? two : one);
            for (int i = 0; i < 35; i++) {
                if (bits.charAt(n % 2 * 35 + i) == '1') c.drawCircle(at + (i % 5 + .5f) * s, y + (i / 5 + .5f) * s, s * .42f, paint);
            }
        }
        paint.setColor(one);
        for (int i = 2; i <= 4; i += 2) c.drawCircle(x + 12.5f * s, y + (i + .5f) * s, s * .42f, paint);
    }

    private void hands(Canvas c) {
        paint.reset();
        paint.setAntiAlias(true);
        float r = Math.min(in.width() * .4f, in.height() / 2) * .96f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        Path dial = new Path();
        for (int i = 0; i < 180; i++) {
            double a = Math.PI * i / 90, k = r * (.955 + .045 * Math.cos(12 * a));
            float px = (float) (x + k * Math.cos(a)), py = (float) (y + k * Math.sin(a));
            if (i == 0) dial.moveTo(px, py); else dial.lineTo(px, py);
        }
        dial.close();
        paint.setColor(one);
        paint.setAlpha(56);
        c.drawPath(dial, paint);
        paint.setStrokeCap(Paint.Cap.ROUND);
        hand(c, x, y, minute / 720f, r * .46f, r * .15f, one);
        hand(c, x, y, minute % 60 / 60f, r * .7f, r * .09f, two);
    }

    /** A path of `words` put with its corner at a place. */
    private void at(Canvas c, Path p, float x, float y, int color) {
        c.save();
        c.translate(x, y);
        paint.setColor(color);
        c.drawPath(p, paint);
        c.restore();
    }

    private static int thin(int color, float a) { return color & 0xffffff | Math.round(a * 255) << 24; }

    /** Four big digits leaning on one another, seen through where they meet. */
    private void overlap(Canvas c, String h, String m) {
        font(900);
        String all = h + m;
        boolean over = full;
        float w = in.width() * (over ? .5f : .25f), t = over ? in.height() * .52f : in.height() * .92f;
        for (int i = 0; i < 4; i++) {
            RectF b = new RectF();
            Path p = words(all.substring(i, i + 1), w, t, 1.15f, b);
            float x = over ? in.centerX() + (i % 2 == 0 ? .06f * w - b.width() : -.06f * w) : in.left + i * w * .86f;
            float y = over ? in.centerY() + (i < 2 ? .05f * t - b.height() : -.05f * t) : in.centerY() - b.height() / 2;
            at(c, p, x, y, thin(i == 0 || i == 3 ? one : two, .78f));
        }
    }

    /** Fat and round, with a light on each. */
    private void bubble(Canvas c, String h, String m) {
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + m};
        float t = over ? in.height() * .4f : in.height() * .7f, y = over ? in.centerY() - t * 1.1f : in.centerY() - t / 2;
        for (int i = 0; i < rows.length; i++) {
            font(900);
            RectF b = new RectF();
            Path p = words(rows[i], in.width() * (over ? .7f : .8f), t, 1, b);
            float x = over ? in.centerX() - b.width() / 2 : in.left + t * .1f;
            paint.setStrokeJoin(Paint.Join.ROUND);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStyle(Paint.Style.FILL_AND_STROKE);
            paint.setStrokeWidth(b.height() * .16f);
            at(c, p, x, y, i == 0 ? one : two);
            // The light: a thin line inside, a little up and left.
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(b.height() * .025f);
            at(c, p, x - b.height() * .02f, y - b.height() * .02f, 0x8cffffff);
            y += t * 1.2f;
        }
    }

    private void digit(Canvas c, int n, float x, float y, float s, int color) {
        paint.setColor(color);
        for (int i = 0; i < 35; i++) if (DOTS[n / 2].charAt(n % 2 * 35 + i) == '1') c.drawCircle(x + (i % 5 + .5f) * s, y + (i / 5 + .5f) * s, s * .43f, paint);
    }

    private void bigDots(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        float s = Math.min(in.width() * .74f / 11, in.height() * .94f / 15.5f), x = in.centerX() - 5.5f * s, y = in.centerY() - 7.75f * s;
        String all = h + m;
        for (int i = 0; i < 4; i++) digit(c, all.charAt(i) - '0', x + i % 2 * 6 * s, y + i / 2 * 8.5f * s, s, i < 2 ? one : two);
    }

    /** Sixty dots around: the past ones of this hour are lit; the hands are dots too. */
    private void dial(Canvas c) {
        paint.reset();
        paint.setAntiAlias(true);
        float r = Math.min(in.width() * .42f, in.height() / 2) * .96f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        int now = minute % 60;
        for (int i = 0; i < 60; i++) {
            double a = Math.PI * i / 30;
            paint.setColor(i <= now ? one : thin(one, .3f));
            c.drawCircle((float) (x + Math.sin(a) * r * .94), (float) (y - Math.cos(a) * r * .94), r * (i % 5 == 0 ? .042f : .024f), paint);
        }
        for (int hand = 0; hand < 2; hand++) {
            double a = 2 * Math.PI * (hand == 0 ? minute / 720f : now / 60f);
            paint.setColor(hand == 0 ? one : two);
            for (int i = 0; i < (hand == 0 ? 5 : 8); i++) c.drawCircle((float) (x + Math.sin(a) * r * .1 * i), (float) (y - Math.cos(a) * r * .1 * i), r * (hand == 0 ? .05f : .036f), paint);
        }
    }

    /** Thin and very tall, in one line. */
    private void slim(Canvas c, String h, String m) {
        font(250);
        RectF a = new RectF(), b = new RectF();
        float t = in.height() * (full ? .72f : .92f), tall = full ? 2.6f : 1.5f, w = in.width() * .38f;
        Path p = words(h, w, t, tall, a), q = words(m, w, t, tall, b);
        float gap = in.width() * .06f, x = left(a.width() + gap + b.width());
        at(c, p, x, in.centerY() - a.height() / 2, one);
        at(c, q, x + a.width() + gap, in.centerY() - b.height() / 2, two);
    }

    /** Tall digits as of glass: thin in the middle, light at the edge. */
    private void glass(Canvas c, String s) {
        font(700);
        RectF b = new RectF();
        Path p = words(s, in.width() * (full ? .9f : 1), in.height() * (full ? .7f : .9f), full ? 1.9f : 1, b);
        float x = left(b.width()), y = in.centerY() - b.height() / 2, e = Math.max(1.5f, b.height() * .02f);
        paint.setShader(new android.graphics.LinearGradient(0, 0, 0, b.height(), 0x99ffffff, 0x4dffffff, android.graphics.Shader.TileMode.CLAMP));
        at(c, p, x, y, 0xffffffff);
        paint.setShader(new android.graphics.LinearGradient(0, 0, b.width() * .3f, b.height(), new int[] {0xf2ffffff, 0x59ffffff, 0xccffffff}, null, android.graphics.Shader.TileMode.CLAMP));
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(e);
        at(c, p, x, y, 0xffffffff);
        paint.setShader(null);
    }

    private void serif(Canvas c, String s) {
        font(500);
        paint.setTypeface(Typeface.create(Typeface.SERIF, 500, false));
        RectF b = new RectF();
        Path p = words(s, in.width() * (full ? .84f : 1), in.height() * (full ? .5f : .86f), 1.12f, b);
        at(c, p, left(b.width()), in.centerY() - b.height() / 2, one);
    }

    /** One thick, one thin; {@code apart}: the hours small, up at the edge. */
    private void pair(Canvas c, String h, String m, int thick, int fine, boolean apart) {
        RectF a = new RectF(), b = new RectF();
        font(thick);
        Path p = words(h, in.width() * (apart ? .34f : full ? .6f : .46f), in.height() * (apart ? .3f : full ? .46f : .9f), 1, a);
        font(fine);
        Path q = words(m, in.width() * (apart ? .8f : full ? .6f : .46f), in.height() * (apart ? .62f : full ? .46f : .9f), apart ? 1.2f : 1, b);
        if (!full) {
            float gap = in.height() * .14f;
            at(c, p, in.left, in.centerY() - a.height() / 2, one);
            at(c, q, in.left + a.width() + gap, in.centerY() - b.height() / 2, two);
            return;
        }
        float gap = in.height() * .035f, y = in.centerY() - (a.height() + gap + b.height()) / 2, x = in.centerX() - Math.max(a.width(), b.width()) / 2;
        at(c, p, x, y, one);
        at(c, q, x, y + a.height() + gap, two);
    }

    private void other(Canvas c, String s, String family, int weight, float tall) {
        font(weight);
        paint.setTypeface(Typeface.create(Typeface.create(family, Typeface.NORMAL), weight, false));
        RectF b = new RectF();
        Path p = words(s, in.width() * (full ? .9f : 1), in.height() * (full ? .5f : .86f), tall, b);
        at(c, p, left(b.width()), in.centerY() - b.height() / 2, one);
    }

    /** One line from edge to edge, as tall as the place. */
    private void tall(Canvas c, String h, String m) {
        font(600);
        RectF a = new RectF(), b = new RectF();
        float gap = in.width() * .05f, w = (in.width() * (full ? .96f : .9f) - gap) / 2, t = in.height() * (full ? .94f : .92f);
        Path[] all = {words(h, 1000, t, 1, a), words(m, 1000, t, 1, b)};
        RectF[] box = {a, b};
        for (int i = 0; i < 2; i++) {
            Matrix k = new Matrix();
            k.setScale(Math.min(1, w / box[i].width()), 1);
            all[i].transform(k);
            all[i].computeBounds(box[i], true);
        }
        float x = left(a.width() + gap + b.width());
        at(c, all[0], x, in.centerY() - a.height() / 2, one);
        at(c, all[1], x + a.width() + gap, in.centerY() - b.height() / 2, two);
    }

    /** Seven bars a digit; those that are off are faintly there. */
    private void led(Canvas c, String h, String m) {
        int[] on = {0x77, 0x24, 0x5d, 0x6d, 0x2e, 0x6b, 0x7b, 0x25, 0x7f, 0x6f};
        paint.reset();
        paint.setAntiAlias(true);
        paint.setStrokeCap(Paint.Cap.ROUND);
        boolean over = full;
        float t = in.height() * (over ? .42f : .8f), w = Math.min(t * .54f, in.width() * (over ? .3f : .19f));
        t = w / .54f;
        float gap = w * .42f, thick = w * .17f;
        String all = h + m;
        for (int i = 0; i < 4; i++) {
            int col = over ? i % 2 : i, row = over ? i / 2 : 0;
            float x = (over ? in.centerX() - w - gap / 2 : in.left + thick) + col * (w + gap) + (!over && i > 1 ? gap * .6f : 0);
            float y = (over ? in.centerY() - t - gap / 2 : in.centerY() - t / 2) + row * (t + gap);
            // Top, left up, right up, middle, left down, right down, bottom.
            float[][] bars = {{0, 0, 1, 0}, {0, 0, 0, .5f}, {1, 0, 1, .5f}, {0, .5f, 1, .5f}, {0, .5f, 0, 1}, {1, .5f, 1, 1}, {0, 1, 1, 1}};
            paint.setStrokeWidth(thick);
            for (int n = 0; n < 7; n++) {
                boolean lit = (on[all.charAt(i) - '0'] >> n & 1) == 1;
                paint.setColor(lit ? i < 2 ? one : two : thin(one, .1f));
                float[] l = bars[n];
                float dx = l[0] != l[2] ? thick * .75f : 0, dy = dx == 0 ? thick * .75f : 0;
                c.drawLine(x + l[0] * w + dx, y + l[1] * t + dy, x + l[2] * w - dx, y + l[3] * t - dy, paint);
            }
        }
    }

    /** A station's clock: plain strokes and square hands. */
    private void swiss(Canvas c) {
        paint.reset();
        paint.setAntiAlias(true);
        float r = Math.min(in.width() * .42f, in.height() / 2) * .97f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        paint.setStrokeCap(Paint.Cap.BUTT);
        for (int i = 0; i < 60; i++) {
            boolean hour = i % 5 == 0;
            double a = Math.PI * i / 30;
            float s = (float) Math.sin(a), k = (float) -Math.cos(a), from = r * (hour ? .76f : .92f);
            paint.setColor(hour ? one : thin(one, .6f));
            paint.setStrokeWidth(r * (hour ? .055f : .018f));
            c.drawLine(x + s * from, y + k * from, x + s * r, y + k * r, paint);
        }
        for (int i = 0; i < 2; i++) {
            double a = 2 * Math.PI * (i == 0 ? minute / 720f : minute % 60 / 60f);
            float s = (float) Math.sin(a), k = (float) -Math.cos(a), len = r * (i == 0 ? .56f : .86f), back = r * .16f;
            paint.setColor(i == 0 ? one : two);
            paint.setStrokeWidth(r * (i == 0 ? .1f : .075f));
            c.drawLine(x - s * back, y - k * back, x + s * len, y + k * len, paint);
        }
    }

    /** Cut through the middle, the lower half a step aside. */
    private void cut(Canvas c, String h, String m) {
        font(900);
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + m};
        float t = in.height() * (over ? .45f : .9f), y = over ? in.centerY() - t * 1.03f : in.centerY() - t / 2;
        for (int i = 0; i < rows.length; i++) {
            RectF b = new RectF();
            Path p = words(rows[i], in.width() * .8f, t, 1.1f, b);
            float x = left(b.width()), step = b.height() * .07f, mid = y + b.height() * .5f;
            for (int half = 0; half < 2; half++) {
                c.save();
                c.clipRect(0, half == 0 ? y - 9 : mid + b.height() * .018f, in.right + in.width(), half == 0 ? mid - b.height() * .018f : y + b.height() + 9);
                at(c, p, x + (half == 0 ? -step : step) / 2, y, half == 0 ? one : two);
                c.restore();
            }
            y += t * 1.06f;
        }
    }

    /** The digits are cut out of two plates. */
    private void boxes(Canvas c, String h, String m) {
        font(800);
        boolean over = full;
        float gap = in.height() * .04f, t = over ? (in.height() - gap) / 2 : in.height() * .96f, w = Math.min(over ? in.width() * .62f : in.width() * .4f, t * 1.25f);
        for (int i = 0; i < 2; i++) {
            RectF b = new RectF();
            Path p = words(i == 0 ? h : m, w * .72f, t * .62f, 1.1f, b);
            float x = over ? in.centerX() - w / 2 : in.left + i * (w + gap * 2), y = over ? in.top + i * (t + gap) : in.centerY() - t / 2;
            float big = t * .3f, small = t * .07f;
            boolean first = i == 0;
            Path plate = new Path();
            // Less round where they meet.
            float tl = big, tr = over || !first ? big : small, br = over ? first ? small : big : first ? small : big, bl = over ? first ? small : big : first ? big : small;
            if (over && !first) { tl = small; tr = small; }
            if (!over && !first) tl = small;
            plate.addRoundRect(x, y, x + w, y + t, new float[] {tl, tl, tr, tr, br, br, bl, bl}, Path.Direction.CW);
            Path digits = new Path(p);
            digits.offset(x + (w - b.width()) / 2, y + (t - b.height()) / 2);
            plate.op(digits, Path.Op.DIFFERENCE);
            paint.setColor(first ? one : two);
            c.drawPath(plate, paint);
        }
    }

    /** Two rings fill up, the time stands inside. */
    private void arcs(Canvas c, String h, String m) {
        float r = Math.min(in.width() * .42f, in.height() / 2) * .94f, x = full ? in.centerX() : in.left + r, y = in.centerY(), t = r * .11f;
        font(700);
        RectF b = new RectF();
        Path p = words(h + ":" + m, r * 1.18f, r * .7f, 1.15f, b);
        at(c, p, x - b.width() / 2, y - b.height() / 2, one);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeWidth(t);
        for (int i = 0; i < 2; i++) {
            float k = r - t * .5f - i * t * 1.5f, part = i == 0 ? minute % 60 / 60f : minute % 720 / 720f;
            paint.setColor(thin(i == 0 ? two : one, .22f));
            c.drawCircle(x, y, k, paint);
            paint.setColor(i == 0 ? two : one);
            c.drawArc(x - k, y - k, x + k, y + k, -90, Math.max(.5f, 360 * part), false, paint);
        }
    }

    /** Hours up on the left, minutes down on the right. */
    private void stairs(Canvas c, String h, String m) {
        if (!full) { stacked(c, h, m, 700, 1, .8f); return; }
        font(700);
        RectF a = new RectF(), b = new RectF();
        Path p = words(h, in.width() * .56f, in.height() * .44f, 1.1f, a), q = words(m, in.width() * .56f, in.height() * .44f, 1.1f, b);
        at(c, p, in.left + in.width() * .06f, in.centerY() - a.height() - in.height() * .02f, one);
        at(c, q, in.right - in.width() * .06f - b.width(), in.centerY() + in.height() * .02f, two);
    }

    /** As wide as there is room. */
    private void giant(Canvas c, String h, String m) {
        if (!full) { stacked(c, h, m, 1000, 1, .8f); return; }
        font(1000);
        float gap = in.height() * .03f, t = (in.height() - gap) / 2;
        String[] rows = {h, m};
        for (int i = 0; i < 2; i++) {
            RectF b = new RectF();
            Path p = words(rows[i], in.width(), t, 1, b);
            // Stretched to the edges.
            Matrix wide = new Matrix();
            wide.setScale(Math.min(1.6f, in.width() / b.width()), t / b.height());
            p.transform(wide);
            p.computeBounds(b, true);
            at(c, p, in.centerX() - b.width() / 2, in.top + i * (t + gap), i == 0 ? one : two);
        }
    }

    /** Big hours and small minutes beside them, as in a magazine. */
    private void side(Canvas c, String h, String m) {
        font(800);
        RectF a = new RectF(), b = new RectF();
        Path p = words(h, in.width() * .62f, in.height() * (full ? .6f : .92f), 1.25f, a);
        font(350);
        Path q = words(m, in.width() * .26f, a.height() * .42f, 1, b);
        float gap = a.width() * .07f, x = left(a.width() + gap + b.width()), y = in.centerY() - a.height() / 2;
        font(800);
        at(c, p, x, y, one);
        at(c, q, x + a.width() + gap, y, two);
        c.drawRoundRect(x + a.width() + gap, y + a.height() * .93f, x + a.width() + gap + b.width(), y + a.height(), a.height() * .035f, a.height() * .035f, paint);
    }

    /** A digit at each corner of a diamond. */
    private void rhomb(Canvas c, String h, String m) {
        font(800);
        String all = h + m;
        float t = in.height() * .35f, dx = Math.min(in.width() * .3f, t * .72f), dy = in.height() * .3f;
        for (int i = 0; i < 4; i++) {
            RectF b = new RectF();
            Path p = words(all.substring(i, i + 1), in.width() * .3f, t, 1.1f, b);
            // Top, right, left, bottom: read as the hours over the minutes.
            float x = in.centerX() + (i == 1 ? dx : i == 2 ? -dx : 0), y = in.centerY() + (i == 0 ? -dy : i == 3 ? dy : 0);
            at(c, p, x - b.width() / 2, y - b.height() / 2, i < 2 ? one : two);
        }
    }

    private static final java.util.Map<String, Typeface> FONTS = new java.util.concurrent.ConcurrentHashMap<>();

    /** One of the free fonts that come with us, digits only. */
    private void font(String name, int weight) {
        paint.reset();
        paint.setAntiAlias(true);
        paint.setTypeface(FONTS.computeIfAbsent(name + weight, k -> {
            try (java.io.InputStream in = Face.class.getClassLoader().getResourceAsStream("assets/clocks/" + name + ".ttf")) {
                byte[] b = in.readAllBytes();
                java.nio.ByteBuffer d = java.nio.ByteBuffer.allocateDirect(b.length);
                d.put(b).flip();
                var f = new android.graphics.fonts.Font.Builder(d);
                if (name.equals("inter")) f.setFontVariationSettings("'wght' " + weight);
                return new Typeface.CustomFallbackBuilder(new android.graphics.fonts.FontFamily.Builder(f.build()).build()).build();
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "clock's font", e);
                return Typeface.create(Typeface.SANS_SERIF, weight, false);
            }
        }));
        paint.setFontFeatureSettings("tnum");
    }

    /** One line, the colon in the middle of the digits' height. */
    private void typed(Canvas c, String s, String name, int weight, float tall) {
        font(name, weight);
        paint.setFontFeatureSettings(null);
        paint.setTextSize(100);
        Path p = new Path();
        float x = 0;
        RectF all = new RectF(), b = new RectF();
        paint.getTextPath("0", 0, 1, 0, 0, p);
        p.computeBounds(all, true);
        float mid = all.centerY();
        p.rewind();
        for (int i = 0; i < s.length(); i++) {
            Path one = new Path();
            paint.getTextPath(s, i, i + 1, x, 0, one);
            if (s.charAt(i) == ':') {
                one.computeBounds(b, true);
                float side = 8;
                if (name.equals("doto")) {
                    // Two plain dots of the digits' own size.
                    float dot = all.height() / 14;
                    p.addCircle(x + side + dot, mid - dot * 4, dot * .95f, Path.Direction.CW);
                    p.addCircle(x + side + dot, mid + dot * 4, dot * .95f, Path.Direction.CW);
                    x += dot * 2 + 2 * side;
                    continue;
                }
                one.offset(x + side - b.left, mid - b.centerY());
                p.addPath(one);
                x += b.width() + 2 * side;
                continue;
            }
            p.addPath(one);
            x += paint.measureText(s, i, i + 1);
        }
        p.computeBounds(all, true);
        float k = Math.min(in.width() * (full ? .8f : .96f) / all.width(), in.height() * (full ? .92f : .86f) / (all.height() * tall));
        Matrix m = new Matrix();
        m.setTranslate(-all.left, -all.top);
        m.postScale(k, k * tall);
        p.transform(m);
        // High, near the date.
        at(c, p, left(all.width() * k), full ? in.top + in.height() * .04f : in.centerY() - all.height() * k * tall / 2, one);
    }

    private void twoRows(Canvas c, String h, String m, String name, int weight) {
        if (!full) { typed(c, h + ":" + m, name, weight, 1); return; }
        font(name, weight);
        float t = in.height() * .47f;
        for (int i = 0; i < 2; i++) {
            RectF b = new RectF();
            Path p = words(i == 0 ? h : m, in.width() * .8f, t, 1, b);
            at(c, p, in.centerX() - b.width() / 2, in.centerY() + (i == 0 ? -b.height() * 1.04f : b.height() * .04f), one);
        }
    }

    /** A dark disc, white hands and one red dot, for a calm screen. */
    private void needle(Canvas c) {
        paint.reset();
        paint.setAntiAlias(true);
        float r = Math.min(in.width() * .4f, in.height() / 2) * .97f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        paint.setColor(plate);
        c.drawCircle(x, y, r, paint);
        for (int i = 0; i < 60; i++) {
            double a = Math.PI * i / 30;
            paint.setColor(i % 5 == 0 ? one : thin(one, .4f));
            c.drawCircle(x + (float) Math.sin(a) * r * .88f, y - (float) Math.cos(a) * r * .88f, r * (i % 5 == 0 ? .02f : .011f), paint);
        }
        paint.setStrokeCap(Paint.Cap.ROUND);
        hand(c, x, y, minute / 720f, r * .42f, r * .1f, one);
        hand(c, x, y, minute % 60 / 60f, r * .7f, r * .1f, (Integer) new android.animation.ArgbEvaluator().evaluate(.45f, one, plate));
        paint.setColor(two);
        c.drawCircle(x, y, r * .075f, paint);
    }

    /** Lines of an underground, their stops at the ends. */
    private static final float[][][] LINES = {
        {{0, .25f, .25f, 0, .75f, 0, 1, .25f, 1, 1.75f, .75f, 2, .25f, 2, 0, 1.75f, 0, .25f}},
        {{.2f, .3f, .55f, 0, .55f, 2}},
        {{0, .3f, .3f, 0, .75f, 0, 1, .25f, 1, .7f, 0, 2, 1, 2}},
        {{0, 0, 1, 0, .45f, .85f, .75f, .85f, 1, 1.1f, 1, 1.75f, .75f, 2, .25f, 2, 0, 1.75f}},
        {{.75f, 2, .75f, 0, 0, 1.4f, 1, 1.4f}},
        {{1, 0, .1f, 0, .1f, .85f, .75f, .85f, 1, 1.1f, 1, 1.75f, .75f, 2, .25f, 2, 0, 1.75f}},
        {{.8f, 0, 0, 1.25f, 0, 1.75f, .25f, 2, .75f, 2, 1, 1.75f, 1, 1.2f, .75f, .95f, .22f, .95f}},
        {{0, 0, 1, 0, .35f, 2}},
        {{.25f, .95f, 0, .7f, 0, .25f, .25f, 0, .75f, 0, 1, .25f, 1, .7f, .75f, .95f, .25f, .95f, 0, 1.2f, 0, 1.75f, .25f, 2, .75f, 2, 1, 1.75f, 1, 1.2f, .75f, .95f}},
        {{.2f, 2, 1, .75f, 1, .25f, .75f, 0, .25f, 0, 0, .25f, 0, .8f, .25f, 1.05f, .78f, 1.05f}}};

    private void metro(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        float w = full ? Math.min(in.width() * .28f, in.height() * .46f / 2.5f) : Math.min(in.width() * .17f, in.height() * .36f), gap = w * .55f, thick = w * .24f;
        for (int i = 0; i < 4; i++) {
            float x = (full ? in.centerX() - w - gap / 2 : in.left + thick) + (full ? i % 2 : i) * (w + gap), y = full ? in.centerY() + (i < 2 ? -2 * w - gap * .55f : gap * .55f) : in.centerY() - w;
            float[] l = LINES[all.charAt(i) - '0'][0];
            Path p = new Path();
            for (int k = 0; k < l.length; k += 2) if (k == 0) p.moveTo(x + l[0] * w, y + l[1] * w); else p.lineTo(x + l[k] * w, y + l[k + 1] * w);
            paint.setPathEffect(new android.graphics.CornerPathEffect(w * .12f));
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeJoin(Paint.Join.ROUND);
            paint.setStrokeWidth(thick);
            paint.setColor(i == 0 || i == 3 ? one : two);
            c.drawPath(p, paint);
            paint.setPathEffect(null);
            paint.setStyle(Paint.Style.FILL);
            // The stops are holes, the wallpaper shows in them.
            paint.setBlendMode(android.graphics.BlendMode.CLEAR);
            int n = l.length;
            c.drawCircle(x + l[0] * w, y + l[1] * w, thick * .26f, paint);
            c.drawCircle(x + l[n - 2] * w, y + l[n - 1] * w, thick * .26f, paint);
            paint.setBlendMode(null);
        }
    }

    /** Leaves grow out of the digits, one for every ten minutes of the hour. */
    private void growth(Canvas c, String h, String m) {
        font(700);
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + ":" + m};
        float t = in.height() * (over ? .38f : .7f), y = over ? in.centerY() - t * 1.02f : in.centerY() - t * .4f;
        Path all = new Path();
        RectF box = new RectF();
        for (String s : rows) {
            RectF b = new RectF();
            Path p = words(s, in.width() * .7f, t, 1, b);
            p.offset(left(b.width()), y);
            all.addPath(p);
            y += t * 1.14f;
        }
        all.computeBounds(box, true);
        paint.setColor(one);
        c.drawPath(all, paint);
        int n = 1 + minute % 60 / 10;
        float len = t * .3f;
        float[][] from = {{.12f, 0, -20}, {.9f, 0, 24}, {.5f, 0, 0}, {1, .3f, 70}, {0, .72f, -75}, {1, .8f, 60}};
        paint.setStrokeCap(Paint.Cap.ROUND);
        for (int i = 0; i < n; i++) {
            c.save();
            c.translate(box.left + from[i][0] * box.width(), box.top + from[i][1] * box.height());
            c.rotate(from[i][2]);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(t * .018f);
            paint.setColor(two);
            c.drawLine(0, len * .1f, 0, -len * .55f, paint);
            paint.setStyle(Paint.Style.FILL);
            for (int side = -1; side < 2; side += 2) {
                Path leaf = new Path();
                leaf.moveTo(0, -len * .3f);
                leaf.quadTo(side * len * .1f, -len * .85f, side * len * .6f, -len * .85f);
                leaf.quadTo(side * len * .6f, -len * .35f, 0, -len * .3f);
                c.drawPath(leaf, paint);
            }
            c.restore();
        }
    }

    /** At the left edge, thin over bold, with a line between. */
    private void magazine(Canvas c, String h, String m) {
        if (!full) { pair(c, h, m, 200, 800, false); return; }
        float t = in.height() * .4f, x = in.left + in.width() * .09f, y = in.centerY() - t * 1.08f;
        for (int i = 0; i < 2; i++) {
            font(i == 0 ? 250 : 800);
            RectF b = new RectF();
            Path p = words(i == 0 ? h : m, in.width() * .6f, t, 1.15f, b);
            at(c, p, x, y, i == 0 ? one : two);
            y += t * 1.16f;
        }
        paint.setColor(two);
        c.drawRoundRect(x, in.centerY() - t * .02f, x + in.width() * .14f, in.centerY() + t * .015f, t, t, paint);
    }

    /** Filled hours, hollow minutes. */
    private void half(Canvas c, String h, String m) {
        font(900);
        float t = in.height() * (full ? .46f : .86f), w = in.width() * (full ? .8f : .42f), x = in.left;
        for (int i = 0; i < 2; i++) {
            RectF b = new RectF();
            Path p = words(i == 0 ? h : m, w, t, full ? 1.25f : 1, b);
            if (i == 1) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeJoin(Paint.Join.ROUND);
                paint.setStrokeWidth(b.height() * .028f);
            }
            at(c, p, full ? in.centerX() - b.width() / 2 : x, full ? in.centerY() + (i == 0 ? -b.height() * 1.05f : b.height() * .05f) : in.centerY() - b.height() / 2, i == 0 ? one : two);
            x += b.width() + in.width() * .05f;
        }
    }

    /** Hours above a slanting line, minutes below it. */
    private void slash(Canvas c, String h, String m) {
        font(700);
        float t = in.height() * (full ? .36f : .55f), w = full ? in.width() * .7f : Math.min(in.width() * .8f, in.height() * 1.9f), x0 = full ? in.centerX() - w / 2 : in.left;
        RectF b = new RectF();
        Path p = words(h, w * .5f, t, 1.05f, b);
        at(c, p, x0, in.centerY() - b.height() * (full ? .98f : .85f), one);
        RectF d = new RectF();
        Path q = words(m, w * .5f, t, 1.05f, d);
        at(c, q, x0 + w - d.width(), in.centerY() - d.height() * (full ? .02f : .15f), two);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeWidth(t * .035f);
        paint.setColor(thin(one, .8f));
        float s = t * .62f;
        c.drawLine(x0 + w / 2 - s * .55f, in.centerY() + s, x0 + w / 2 + s * .55f, in.centerY() - s, paint);
    }

    /** Hours and minutes on two leaves. */
    private void leaf(Canvas c, String h, String m) {
        font(800);
        boolean over = full;
        float t = over ? in.height() * .5f : in.height() * .94f, w = Math.min(t * 1.2f, in.width() * (over ? .6f : .42f));
        t = w / 1.2f;
        for (int i = 0; i < 2; i++) {
            float x = over ? in.centerX() - w / 2 + (i == 0 ? -.11f : .11f) * w : in.left + i * w * 1.04f, y = over ? in.centerY() + (i == 0 ? -t * 1.02f : t * .02f) : in.centerY() - t / 2;
            float r = t * .5f, k = t * .06f;
            float[] a = {r, r, k, k, r, r, k, k}, b = {k, k, r, r, k, k, r, r};
            Path leaf = new Path();
            leaf.addRoundRect(x, y, x + w, y + t, i == 0 ? a : b, Path.Direction.CW);
            RectF box = new RectF();
            Path p = words(i == 0 ? h : m, w * .6f, t * .52f, 1, box);
            p.offset(x + (w - box.width()) / 2, y + (t - box.height()) / 2);
            leaf.op(p, Path.Op.DIFFERENCE);
            paint.setColor(i == 0 ? one : two);
            c.drawPath(leaf, paint);
        }
    }

    /** A biscuit with thick hands, the minute's end is a dot. */
    private void cookie(Canvas c) {
        paint.reset();
        paint.setAntiAlias(true);
        float r = Math.min(in.width() * .42f, in.height() / 2) * .96f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        Path p = new Path();
        for (int i = 0; i <= 360; i++) {
            double a = Math.PI * i / 180;
            float k = r * (.93f + .07f * (float) Math.cos(12 * a)), px = x + k * (float) Math.sin(a), py = y - k * (float) Math.cos(a);
            if (i == 0) p.moveTo(px, py); else p.lineTo(px, py);
        }
        p.close();
        paint.setColor(thin(one, .24f));
        c.drawPath(p, paint);
        paint.setStrokeCap(Paint.Cap.ROUND);
        hand(c, x, y, minute / 720f, r * .4f, r * .17f, one);
        hand(c, x, y, minute % 60 / 60f, r * .62f, r * .1f, two);
        double a = 2 * Math.PI * (minute % 60 / 60f);
        c.drawCircle(x + (float) Math.sin(a) * r * .74f, y - (float) Math.cos(a) * r * .74f, r * .085f, paint);
    }

    private static final String[] HOURS = {"zero", "pierwsza", "druga", "trzecia", "czwarta", "piąta", "szósta", "siódma", "ósma", "dziewiąta", "dziesiąta", "jedenasta", "dwunasta", "trzynasta", "czternasta", "piętnasta", "szesnasta", "siedemnasta", "osiemnasta", "dziewiętnasta", "dwudziesta", "dwudziesta pierwsza", "dwudziesta druga", "dwudziesta trzecia"};
    private static final String[][] NUMBERS = {
        {"zero", "jeden", "dwa", "trzy", "cztery", "pięć", "sześć", "siedem", "osiem", "dziewięć", "dziesięć", "jedenaście", "dwanaście", "trzynaście", "czternaście", "piętnaście", "szesnaście", "siedemnaście", "osiemnaście", "dziewiętnaście", "dwadzieścia", "trzydzieści", "czterdzieści", "pięćdziesiąt"},
        {"zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty", "fifty"}};

    private static String number(String[] n, int i) { return i < 20 ? n[i] : n[18 + i / 10] + (i % 10 == 0 ? "" : " " + n[i % 10]); }

    /** The time in words, a line each. */
    private void spoken(Canvas c) {
        boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
        String[] n = NUMBERS[pl ? 0 : 1];
        int hour = minute / 60, m = minute % 60;
        String a = pl ? HOURS[hour] : number(n, hour), b = m == 0 ? pl ? "równo" : "o'clock" : m < 10 ? (pl ? "zero " : "oh ") + n[m] : number(n, m);
        java.util.List<String> rows = new java.util.ArrayList<>();
        if (full) {
            rows.addAll(java.util.Arrays.asList(a.split(" ")));
            int first = rows.size();
            rows.addAll(java.util.Arrays.asList(b.split(" ")));
            lines(c, rows, first);
        } else {
            rows.add(a);
            rows.add(b);
            lines(c, rows, 1);
        }
    }

    /** Lines of one size, the later ones in the second colour. */
    private void lines(Canvas c, java.util.List<String> rows, int first) {
        font(750);
        paint.setTextSize(100);
        float most = 1;
        for (String s : rows) most = Math.max(most, paint.measureText(s));
        float size = 100 * Math.min(in.width() * (full ? .86f : .9f) / most, in.height() * .94f / (rows.size() * 108)), y = in.centerY() - rows.size() * size * 1.08f / 2 + size * .87f;
        paint.setTextSize(size);
        for (int i = 0; i < rows.size(); i++) {
            paint.setColor(i < first ? one : two);
            c.drawText(rows.get(i), full ? in.centerX() - paint.measureText(rows.get(i)) / 2 : in.left, y + i * size * 1.08f, paint);
        }
    }

    /** The digits and their fading outlines behind. */
    private void echo(Canvas c, String h, String m) {
        font(850);
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + ":" + m};
        float t = in.height() * (over ? .38f : .7f), y = over ? in.centerY() - t * 1.12f : in.centerY() - t * .62f;
        for (int i = 0; i < rows.length; i++) {
            RectF b = new RectF();
            Path p = words(rows[i], in.width() * .7f, t, 1, b);
            float x = left(b.width() * 1.1f), step = b.height() * .07f;
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(b.height() * .018f);
            for (int k = 3; k > 0; k--) at(c, p, x + k * step, y + k * step, thin(i == 0 ? two : one, .75f - k * .19f));
            paint.setStyle(Paint.Style.FILL);
            at(c, p, x, y, i == 0 ? one : two);
            y += t * 1.2f;
        }
    }

    /** Digits cut out of slanting stripes. */
    private void stripes(Canvas c, String h, String m) {
        font(1000);
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + m};
        float t = in.height() * (over ? .45f : .88f), y = over ? in.centerY() - t * 1.03f : in.centerY() - t / 2;
        for (int i = 0; i < rows.length; i++) {
            RectF b = new RectF();
            Path p = words(rows[i], in.width() * .82f, t, 1.1f, b);
            float x = left(b.width()), wide = b.height() * .085f;
            c.save();
            c.translate(x, y);
            c.clipPath(p);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(wide * .62f);
            paint.setColor(i == 0 ? one : two);
            for (float k = -b.height(); k < b.width() + b.height(); k += wide) {
                float lean = i == 0 ? b.height() : -b.height();
                c.drawLine(k, b.height(), k + lean, 0, paint);
            }
            c.restore();
            paint.setStyle(Paint.Style.FILL);
            y += t * 1.06f;
        }
    }

    /** Digits like water in a glass: as high as much of the hour has passed. */
    private void wave(Canvas c, String h, String m) {
        font(900);
        boolean over = full;
        String[] rows = over ? new String[] {h, m} : new String[] {h + ":" + m};
        float t = in.height() * (over ? .45f : .88f), y = over ? in.centerY() - t * 1.03f : in.centerY() - t / 2, part = minute % 60 / 60f;
        Path all = new Path();
        for (String s : rows) {
            RectF b = new RectF();
            Path p = words(s, in.width() * .82f, t, 1.1f, b);
            p.offset(left(b.width()), y);
            all.addPath(p);
            y += t * 1.06f;
        }
        RectF b = new RectF();
        all.computeBounds(b, true);
        paint.setColor(thin(one, .38f));
        c.drawPath(all, paint);
        float top = b.bottom - b.height() * Math.max(.04f, part), high = b.height() * .022f, long1 = b.width() / 2.2f;
        Path water = new Path();
        water.moveTo(b.left, b.bottom + 1);
        for (float x = b.left; x <= b.right + 4; x += 4) water.lineTo(x, top + high * (float) Math.sin((x - b.left) / long1 * 2 * Math.PI));
        water.lineTo(b.right + 4, b.bottom + 1);
        water.close();
        c.save();
        c.clipPath(all);
        paint.setColor(one);
        c.drawPath(water, paint);
        c.restore();
    }

    /** The hour is a sun, the minute a planet on its way around. */
    private void orbit(Canvas c, String h, String m) {
        float r = Math.min(in.width() * .42f, in.height() / 2) * .8f, x = full ? in.centerX() : in.left + r * 1.2f, y = in.centerY(), dot = r * .23f;
        font(850);
        RectF b = new RectF();
        Path p = words(h, r * 1.05f, r * .72f, 1.1f, b);
        at(c, p, x - b.width() / 2, y - b.height() / 2, one);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(r * .025f);
        paint.setColor(thin(one, .35f));
        c.drawCircle(x, y, r, paint);
        double a = 2 * Math.PI * (minute % 60 / 60f);
        float px = x + (float) Math.sin(a) * r, py = y - (float) Math.cos(a) * r;
        Path planet = new Path();
        planet.addCircle(px, py, dot, Path.Direction.CW);
        paint.setStyle(Paint.Style.FILL);
        Path q = words(m, dot * 1.2f, dot * .9f, 1, b);
        q.offset(px - b.width() / 2, py - b.height() / 2);
        planet.op(q, Path.Op.DIFFERENCE);
        paint.setColor(two);
        c.drawPath(planet, paint);
    }

    /** Roman figures around, fine hands. */
    private void roman(Canvas c) {
        String[] n = {"XII", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI"};
        float r = Math.min(in.width() * .42f, in.height() / 2) * .97f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        paint.reset();
        paint.setAntiAlias(true);
        paint.setTypeface(Typeface.create("serif", Typeface.BOLD));
        paint.setTextAlign(Paint.Align.CENTER);
        paint.setTextSize(r * .23f);
        for (int i = 0; i < 12; i++) {
            c.save();
            c.rotate(i * 30, x, y);
            paint.setColor(i % 3 == 0 ? one : thin(one, .7f));
            c.drawText(n[i], x, y - r * .78f, paint);
            c.restore();
        }
        paint.setStrokeCap(Paint.Cap.ROUND);
        hand(c, x, y, minute / 720f, r * .44f, r * .055f, one);
        hand(c, x, y, minute % 60 / 60f, r * .68f, r * .032f, two);
        paint.setColor(two);
        c.drawCircle(x, y, r * .055f, paint);
    }

    /** Text with its middle at a place. */
    private void mid(Canvas c, String s, float x, float y, float w, float h, float tall, int color) {
        RectF b = new RectF();
        Path p = words(s, w, h, tall, b);
        at(c, p, x - b.width() / 2, y - b.height() / 2, color);
    }

    /** One capsule full, its digits cut out, and one drawn as a line. */
    private void pills(Canvas c, String h, String m) {
        font(850);
        float w = full ? in.width() * .74f : in.width() * .46f, t = full ? Math.min(in.height() * .4f, w * .46f) : Math.min(in.height() * .8f, w * .6f), line = t * .055f;
        for (int i = 0; i < 2; i++) {
            float x = full ? in.centerX() - w / 2 + (i == 0 ? -.05f : .05f) * in.width() : in.left + i * (w + in.width() * .04f);
            float y = full ? in.centerY() + (i == 0 ? -t * 1.06f : t * .06f) : in.centerY() - t / 2;
            RectF b = new RectF(), box = new RectF(x, y, x + w, y + t);
            Path p = words(i == 0 ? h : m, w * .62f, t * .58f, 1, b);
            p.offset(x + (w - b.width()) / 2, y + (t - b.height()) / 2);
            Path q = new Path();
            q.addRoundRect(box, t / 2, t / 2, Path.Direction.CW);
            if (i == 0) q.op(p, Path.Op.DIFFERENCE);
            else {
                box.inset(line, line);
                Path hole = new Path();
                hole.addRoundRect(box, t / 2 - line, t / 2 - line, Path.Direction.CW);
                q.op(hole, Path.Op.DIFFERENCE);
                q.op(p, Path.Op.UNION);
            }
            paint.setColor(i == 0 ? one : two);
            c.drawPath(q, paint);
        }
    }

    /** The moon as it is tonight, the time under it. */
    private void moon(Canvas c, String h, String m) {
        font(700);
        double days = System.currentTimeMillis() / 86400000.0 - 10962.76, age = (days / 29.530588853 % 1 + 1) % 1;
        float r = full ? Math.min(in.width() * .3f, in.height() * .3f) : in.height() * .42f;
        float x = full ? in.centerX() : in.left + r, y = full ? in.top + r * 1.1f : in.centerY();
        paint.setColor(thin(one, .2f));
        c.drawCircle(x, y, r, paint);
        // Lit on the right while it grows, on the left after full.
        Path lit = new Path();
        float edge = (float) Math.cos(2 * Math.PI * age) * r;
        int n = 48;
        for (int i = 0; i <= 2 * n; i++) {
            double a = Math.PI * (i <= n ? i : 2 * n - i) / n;
            float px = (float) Math.sin(a) * (i <= n ? r : edge), py = -(float) Math.cos(a) * r;
            if (age > .5) px = -px;
            if (i == 0) lit.moveTo(x + px, y + py); else lit.lineTo(x + px, y + py);
        }
        lit.close();
        for (float[] k : new float[][] {{-.3f, -.35f, .16f}, {.34f, .1f, .22f}, {-.12f, .45f, .12f}, {.2f, -.55f, .09f}, {-.55f, .12f, .1f}}) {
            Path hole = new Path();
            hole.addCircle(x + k[0] * r, y + k[1] * r, k[2] * r, Path.Direction.CW);
            hole.op(lit, Path.Op.INTERSECT);
            lit.op(hole, Path.Op.DIFFERENCE);
            paint.setColor(thin(one, .62f));
            c.drawPath(hole, paint);
        }
        paint.setColor(one);
        c.drawPath(lit, paint);
        if (full) mid(c, h + ":" + m, x, y + r * 1.75f, in.width() * .7f, in.height() * .24f, 1, two);
        else mid(c, h + ":" + m, (x + r + in.right) / 2 + r * .1f, y, in.right - x - r * 1.5f, in.height() * .55f, 1, two);
    }

    /** Four columns, as tall as their digit is great. */
    private void bars(Canvas c, String h, String m) {
        font(850);
        String all = h + m;
        float w = in.width() * (full ? .17f : .2f), gap = w * .22f, x = left(w * 4 + gap * 3), t = in.height() * (full ? .94f : .96f), low = Math.min(w, t * .42f), y = in.centerY() + t / 2;
        for (int i = 0; i < 4; i++) {
            float up = low + (t - low) * (all.charAt(i) - '0') / 9f, l = x + i * (w + gap);
            Path q = new Path(), tail = new Path();
            tail.addRoundRect(l, in.centerY() - t / 2, l + w, y, w * .32f, w * .32f, Path.Direction.CW);
            paint.setColor(thin(i < 2 ? one : two, .18f));
            c.drawPath(tail, paint);
            q.addRoundRect(l, y - up, l + w, y, w * .32f, w * .32f, Path.Direction.CW);
            RectF b = new RectF();
            Path p = words(all.substring(i, i + 1), w * .56f, low * .56f, 1, b);
            p.offset(l + (w - b.width()) / 2, y - up + (low - b.height()) / 2);
            q.op(p, Path.Op.DIFFERENCE);
            paint.setColor(i < 2 ? one : two);
            c.drawPath(q, paint);
        }
    }

    /** The middle line of every digit, one after another. */
    private interface Stroke { void draw(Path p, int i, float x, float y, float w); }

    private void strokes(String all, float share, float space, Stroke s) {
        float w = full ? Math.min(in.width() * share, in.height() * .44f / 2.2f) : Math.min(in.width() * .17f, in.height() * .36f), gap = w * space;
        for (int i = 0; i < 4; i++) {
            float x = (full ? in.centerX() - w - gap / 2 : in.left + w * .15f) + (full ? i % 2 : i) * (w + gap), y = full ? in.centerY() + (i < 2 ? -2 * w - gap * .5f : gap * .5f) : in.centerY() - w;
            Path p = new Path();
            for (float[] l : LINES[all.charAt(i) - '0']) for (int k = 0; k < l.length; k += 2) if (k == 0) p.moveTo(x + l[0] * w, y + l[1] * w); else p.lineTo(x + l[k] * w, y + l[k + 1] * w);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeJoin(Paint.Join.ROUND);
            s.draw(p, i, x, y, w);
        }
    }

    /** Bent tubes and the light around them. */
    private void neon(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        strokes(h + m, .27f, .6f, (p, i, x, y, w) -> {
            int color = i == 0 || i == 3 ? one : two;
            paint.setPathEffect(new android.graphics.CornerPathEffect(w * .22f));
            paint.setMaskFilter(new android.graphics.BlurMaskFilter(w * .2f, android.graphics.BlurMaskFilter.Blur.NORMAL));
            paint.setStrokeWidth(w * .2f);
            paint.setColor(thin(color, .55f));
            c.drawPath(p, paint);
            paint.setMaskFilter(null);
            paint.setStrokeWidth(w * .1f);
            paint.setColor(color);
            c.drawPath(p, paint);
            paint.setStrokeWidth(w * .035f);
            paint.setColor(0xffffffff);
            c.drawPath(p, paint);
        });
    }

    /** Digits with a body, seen from above and the side. */
    private void solid(Canvas c, String h, String m) {
        font(900);
        for (int i = 0; i < 2; i++) {
            RectF b = new RectF();
            Path p = words(i == 0 ? h : m, in.width() * (full ? .66f : .42f), in.height() * (full ? .4f : .78f), 1, b);
            float deep = b.height() * .16f, x = full ? in.centerX() - (b.width() + deep) / 2 : in.left + i * in.width() * .5f, y = full ? in.centerY() + (i == 0 ? -b.height() - deep * 1.1f : deep * .35f) : in.centerY() - (b.height() + deep) / 2;
            int steps = 40;
            for (int k = steps; k > 0; k--) at(c, p, x + deep * k / steps, y + deep * k / steps, shade(i == 0 ? one : two, .42f));
            at(c, p, x, y, i == 0 ? one : two);
        }
    }

    /** Darker, still not seen through. */
    private static int shade(int color, float k) {
        return 0xff000000 | Math.round((color >> 16 & 255) * k) << 16 | Math.round((color >> 8 & 255) * k) << 8 | Math.round((color & 255) * k);
    }

    /** The sun on its way over the horizon, below it at night. */
    private void sun(Canvas c, String h, String m) {
        font(800);
        float w = full ? in.width() * .8f : in.width(), l = left(w), y = full ? in.top + in.height() * .5f : in.centerY() + in.height() * .1f, up = full ? in.height() * .36f : in.height() * .36f;
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeWidth(in.height() * .012f);
        Path way = new Path(), gone = new Path();
        for (int i = 0; i <= 144; i++) {
            float px = l + w * i / 144, py = y - (float) Math.sin((i / 144.0 - .25) * 2 * Math.PI) * up;
            if (i == 0) { way.moveTo(px, py); gone.moveTo(px, py); } else { way.lineTo(px, py); if (i * 10 <= minute) gone.lineTo(px, py); }
        }
        paint.setColor(thin(one, .25f));
        c.drawPath(way, paint);
        c.drawLine(l, y, l + w, y, paint);
        paint.setColor(two);
        c.drawPath(gone, paint);
        paint.setStyle(Paint.Style.FILL);
        float r = in.height() * (full ? .05f : .09f), px = l + w * minute / 1440f, py = y - (float) Math.sin((minute / 1440.0 - .25) * 2 * Math.PI) * up;
        paint.setBlendMode(android.graphics.BlendMode.CLEAR);
        c.drawCircle(px, py, r * 1.5f, paint);
        paint.setBlendMode(null);
        paint.setColor(two);
        c.drawCircle(px, py, r, paint);
        if (full) mid(c, h + ":" + m, in.centerX(), in.bottom - in.height() * .04f, w * .5f, in.height() * .13f, 1, one);
        else mid(c, h + ":" + m, l + w * .5f, y + in.height() * .2f, w * .3f, in.height() * .26f, 1, one);
    }

    /** A folded ribbon: light on one side of it, shade on the other. */
    private void ribbon(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        strokes(h + m, .28f, .62f, (p, i, x, y, w) -> {
            int color = i < 2 ? one : two;
            paint.setStrokeCap(Paint.Cap.BUTT);
            for (int k = 3; k >= 0; k--) {
                float d = w * (.12f - .08f * k);
                c.save();
                c.translate(d, d);
                paint.setStrokeWidth(w * .085f);
                paint.setColor(shade(color, 1 - .19f * k));
                c.drawPath(p, paint);
                c.restore();
            }
        });
    }

    /** Four digits in ones and noughts, the greatest on top. */
    private void binary(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        float s = full ? Math.min(in.width() * .8f, in.height() * .94f) / 4 : Math.min(in.width() / 4, in.height() * .96f / 4), wide = full ? s : s * 1.7f, x = left(wide * 4), y = in.centerY() - 2 * s;
        for (int i = 0; i < 4; i++) for (int k = 0; k < 4; k++) {
            boolean lit = (all.charAt(i) - '0' >> 3 - k & 1) == 1;
            float cx = x + (i + .5f) * wide, cy = y + (k + .5f) * s, r = s * .4f, q = lit ? r * .62f : r;
            paint.setColor(lit ? i < 2 ? one : two : thin(one, .16f));
            float side = wide / s;
            c.drawRoundRect(cx - r * side, cy - r, cx + r * side, cy + r, q, q, paint);
        }
    }

    /** Twelve petals; this hour's is in bloom, the minutes sit in the middle. */
    private void petals(Canvas c, String m) {
        font(850);
        float r = Math.min(in.width() * .43f, in.height() / 2) * .98f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        int now = minute / 60 % 12;
        for (int i = 0; i < 12; i++) {
            c.save();
            c.rotate(i * 30, x, y);
            Path p = new Path();
            float w = r * .135f, from = y - r * .42f, to = y - r * (i == now ? 1 : .88f);
            p.moveTo(x, from);
            p.cubicTo(x - w * 1.7f, from - r * .18f, x - w * 1.3f, to, x, to);
            p.cubicTo(x + w * 1.3f, to, x + w * 1.7f, from - r * .18f, x, from);
            paint.setColor(i == now ? two : thin(one, i < now ? .8f : .32f));
            c.drawPath(p, paint);
            c.restore();
        }
        mid(c, m, x, y, r * .56f, r * .36f, 1, one);
    }

    /** Sixty rays, long up to this minute. */
    private void rays(Canvas c, String h, String m) {
        font(800);
        float r = Math.min(in.width() * .43f, in.height() / 2) * .98f, x = full ? in.centerX() : in.left + r, y = in.centerY();
        mid(c, h, x, y - r * .2f, r * .6f, r * .32f, 1, one);
        mid(c, m, x, y + r * .2f, r * .6f, r * .32f, 1, two);
        paint.setStrokeCap(Paint.Cap.ROUND);
        for (int i = 0; i < 60; i++) {
            boolean lit = i <= minute % 60;
            double a = Math.PI * i / 30;
            float s = (float) Math.sin(a), k = -(float) Math.cos(a), from = r * .66f, to = lit ? r * (.82f + .15f * (i + 1) / (minute % 60 + 1)) : r * .72f;
            paint.setStrokeWidth(r * .038f);
            paint.setColor(lit ? i == minute % 60 ? two : one : thin(one, .35f));
            c.drawLine(x + s * from, y + k * from, x + s * to, y + k * to, paint);
        }
    }

    private static final String[] PIPS = {"000000000", "000010000", "100000001", "100010001", "101000101", "101010101", "111000111", "111010111", "111101111", "111111111"};

    /** Two tiles, a digit on each half. */
    private void domino(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        float s = full ? Math.min(in.width() * .38f, in.height() * .46f) : Math.min(in.width() * .23f, in.height() * .9f), gap = s * .14f;
        float x = full ? in.centerX() - s - gap / 2 : in.left, y = full ? in.centerY() - s : in.centerY() - s / 2;
        for (int t = 0; t < 2; t++) {
            float l = x + t * ((full ? s : 2 * s) + gap), w = full ? s : 2 * s, e = full ? 2 * s : s;
            Path p = new Path();
            p.addRoundRect(l, y, l + w, y + e, s * .24f, s * .24f, Path.Direction.CW);
            for (int k = 0; k < 2; k++) {
                float ox = l + (full ? 0 : k * s), oy = y + (full ? k * s : 0);
                String pips = PIPS[all.charAt(t * 2 + k) - '0'];
                Path holes = new Path();
                for (int i = 0; i < 9; i++) if (pips.charAt(i) == '1') holes.addCircle(ox + s * (.24f + .26f * (i % 3)), oy + s * (.24f + .26f * (i / 3)), s * .088f, Path.Direction.CW);
                p.op(holes, Path.Op.DIFFERENCE);
            }
            Path cut = new Path();
            if (full) cut.addRect(l + s * .14f, y + s - s * .012f, l + s * .86f, y + s + s * .012f, Path.Direction.CW);
            else cut.addRect(l + s - s * .012f, y + s * .14f, l + s + s * .012f, y + s * .86f, Path.Direction.CW);
            p.op(cut, Path.Op.DIFFERENCE);
            paint.setColor(t == 0 ? one : two);
            c.drawPath(p, paint);
        }
    }

    /** Cross-stitch. */
    private void stitch(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        paint.setStrokeCap(Paint.Cap.ROUND);
        String all = h + m;
        float s = full ? Math.min(in.width() * .76f / 11, in.height() * .94f / 15.5f) : Math.min(in.width() / 24, in.height() * .9f / 7), x = full ? in.centerX() - 5.5f * s : in.left, y = in.centerY() - (full ? 7.75f : 3.5f) * s, r = s * .33f;
        paint.setStrokeWidth(s * .24f);
        for (int d = 0; d < 4; d++) {
            int n = all.charAt(d) - '0';
            float ox = x + (full ? d % 2 : d) * 6 * s, oy = y + (full ? d / 2 * 8.5f * s : 0);
            int color = d == 0 || d == 3 ? one : two;
            for (int i = 0; i < 35; i++) if (DOTS[n / 2].charAt(n % 2 * 35 + i) == '1') {
                float cx = ox + (i % 5 + .5f) * s, cy = oy + (i / 5 + .5f) * s;
                paint.setColor(shade(color, .72f));
                c.drawLine(cx - r, cy - r, cx + r, cy + r, paint);
                paint.setColor(color);
                c.drawLine(cx - r, cy + r, cx + r, cy - r, paint);
            }
        }
    }

    private interface Cell { void draw(int digit, float x, float y, float s); }

    /** Every lit cell of the four digits, five by seven. */
    private void cells(String all, float gap, Cell one) {
        float s = full ? Math.min(in.width() * .78f / (10 + gap), in.height() * .94f / (14 + gap)) : Math.min(in.width() / (20 + 3 * gap), in.height() * .92f / 7);
        float x = full ? in.centerX() - (5 + gap / 2) * s : in.left, y = in.centerY() - (full ? 7 + gap / 2 : 3.5f) * s;
        for (int d = 0; d < 4; d++) {
            int n = all.charAt(d) - '0';
            float ox = x + (full ? d % 2 : d) * (5 + gap) * s, oy = y + (full ? d / 2 * (7 + gap) * s : 0);
            for (int i = 0; i < 35; i++) if (DOTS[n / 2].charAt(n % 2 * 35 + i) == '1') one.draw(d, ox + i % 5 * s, oy + i / 5 * s, s);
        }
    }

    /** Plastic bricks with a stud on each. */
    private void bricks(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        cells(h + m, 1, (d, x, y, s) -> {
            int color = d == 0 || d == 3 ? one : two;
            float g = s * .035f, r = s * .12f;
            paint.setColor(shade(color, .62f));
            c.drawRoundRect(x + g, y + g, x + s - g, y + s - g, r, r, paint);
            paint.setColor(color);
            c.drawRoundRect(x + g, y + g, x + s - g, y + s * .88f, r, r, paint);
            paint.setColor(shade(color, .7f));
            c.drawCircle(x + s / 2, y + s * .5f, s * .27f, paint);
            paint.setColor(color);
            c.drawCircle(x + s / 2, y + s * .43f, s * .27f, paint);
            paint.setColor(0x40ffffff);
            c.drawCircle(x + s / 2, y + s * .41f, s * .2f, paint);
        });
    }

    /** Lines of an underground, a stop at every bend. */
    private void route(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        strokes(all, .27f, .62f, (p, i, x, y, w) -> {
            int color = i < 2 ? one : two;
            paint.setPathEffect(new android.graphics.CornerPathEffect(w * .3f));
            paint.setStrokeWidth(w * .2f);
            paint.setColor(color);
            c.drawPath(p, paint);
            paint.setPathEffect(null);
            paint.setStyle(Paint.Style.FILL);
            for (float[] l : LINES[all.charAt(i) - '0']) for (int k : new int[] {0, l.length - 2}) {
                float px = x + l[k] * w, py = y + l[k + 1] * w;
                paint.setColor(shade(color, .3f));
                c.drawCircle(px, py, w * .17f, paint);
                paint.setColor(0xffffffff);
                c.drawCircle(px, py, w * .115f, paint);
            }
        });
    }

    /** A disc slides over the digits with the minutes; what it covers turns inside out. */
    private void eclipse(Canvas c, String h, String m) {
        font(850);
        Path all = new Path();
        RectF b = new RectF();
        if (full) {
            float t = in.height() * .42f;
            Path p = words(h, in.width() * .72f, t, 1, b);
            p.offset(in.centerX() - b.width() / 2, in.centerY() - b.height() * 1.06f);
            all.addPath(p);
            p = words(m, in.width() * .72f, t, 1, b);
            p.offset(in.centerX() - b.width() / 2, in.centerY() + b.height() * .06f);
            all.addPath(p);
        } else {
            Path p = words(h + ":" + m, in.width() * .86f, in.height() * .62f, 1, b);
            p.offset(in.left + in.width() * .05f, in.centerY() - b.height() / 2);
            all.addPath(p);
        }
        all.computeBounds(b, true);
        float r = full ? in.width() * .33f : in.height() * .5f, k = minute % 60 / 59f;
        float x = full ? b.centerX() + (float) Math.sin(k * 2 * Math.PI) * b.width() * .3f : b.left + b.width() * k, y = full ? b.top + b.height() * (.15f + .7f * k) : in.centerY();
        Path disc = new Path();
        disc.addCircle(x, y, r, Path.Direction.CW);
        Path out = new Path(all);
        out.op(disc, Path.Op.DIFFERENCE);
        paint.setColor(one);
        c.drawPath(out, paint);
        disc.op(all, Path.Op.DIFFERENCE);
        paint.setColor(two);
        c.drawPath(disc, paint);
    }

    /** A sand-glass turned over every hour. */
    private void sand(Canvas c, String h, String m) {
        font(800);
        float t = full ? in.height() * .66f : in.height() * .94f, w = t * .56f, x = full ? in.centerX() : in.left + w / 2, y = full ? in.top + in.height() * .02f : in.centerY() - t / 2, k = minute % 60 / 60f, line = t * .022f;
        Path glass = new Path();
        float neck = w * .045f, bar = t * .05f, top = y + bar, low = y + t - bar, mid = y + t / 2;
        glass.moveTo(x - w * .42f, top);
        glass.cubicTo(x - w * .42f, mid - t * .13f, x - neck, mid - t * .1f, x - neck, mid);
        glass.cubicTo(x - neck, mid + t * .1f, x - w * .42f, mid + t * .13f, x - w * .42f, low);
        glass.lineTo(x + w * .42f, low);
        glass.cubicTo(x + w * .42f, mid + t * .13f, x + neck, mid + t * .1f, x + neck, mid);
        glass.cubicTo(x + neck, mid - t * .1f, x + w * .42f, mid - t * .13f, x + w * .42f, top);
        glass.close();
        paint.setColor(thin(one, .2f));
        c.drawPath(glass, paint);
        c.save();
        c.clipPath(glass);
        paint.setColor(two);
        // (The bulb narrows down: its last quarter of height holds little.)
        c.drawRect(x - w, mid - (t / 2 - bar) * (float) Math.pow(1 - k, .62) * .92f, x + w, mid, paint);
        float pile = (t / 2 - bar) * .86f * (float) Math.pow(k, .8);
        Path heap = new Path();
        heap.moveTo(x - w * .5f, low);
        heap.lineTo(x - w * .5f, low - pile * .55f);
        heap.quadTo(x, low - pile * 1.45f, x + w * .5f, low - pile * .55f);
        heap.lineTo(x + w * .5f, low);
        heap.close();
        c.drawPath(heap, paint);
        if (k < 1) c.drawRect(x - line * .4f, mid, x + line * .4f, low, paint);
        c.restore();
        paint.setColor(one);
        for (float by : new float[] {y, low}) c.drawRoundRect(x - w / 2, by, x + w / 2, by + bar, bar / 2, bar / 2, paint);
        if (full) mid(c, h + ":" + m, x, in.bottom - in.height() * .13f, in.width() * .72f, in.height() * .22f, 1, one);
        else mid(c, h + ":" + m, (x + w / 2 + in.right) / 2, in.centerY(), in.right - x - w * .72f, in.height() * .6f, 1, one);
    }

    private static final String[] CODE = {"0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"};

    /** The way shops write numbers. */
    private void barcode(Canvas c, String h, String m) {
        font(700);
        String all = h + m;
        float t = in.height() * (full ? .8f : .96f), w = full ? in.width() * .8f : Math.min(in.width(), in.height() * 2.6f), u = w / 39, x = left(w), y = in.centerY() - t / 2, low = t * .16f;
        float[] at = {x};
        paint.setColor(one);
        java.util.function.BiConsumer<String, Boolean> put = (bits, guard) -> {
            for (int i = 0; i < bits.length(); i++) {
                if (bits.charAt(i) == '1') c.drawRect(at[0], y, at[0] + u * 1.02f, y + t - (guard ? 0 : low * 1.35f), paint);
                at[0] += u;
            }
        };
        put.accept("101", true);
        for (int i = 0; i < 4; i++) {
            float from = at[0];
            paint.setColor(i < 2 ? one : two);
            put.accept(CODE[all.charAt(i) - '0'], false);
            mid(c, all.substring(i, i + 1), from + u * 3.5f, y + t - low / 2, u * 5, low, 1, i < 2 ? one : two);
            paint.setColor(one);
            if (i == 1) put.accept("01010", true);
        }
        put.accept("101", true);
    }

    /** Stars joined into digits. */
    private void stars(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        java.util.Random r = new java.util.Random(minute / 60);
        for (int i = 0; i < 46; i++) {
            paint.setColor(thin(one, .2f + .45f * r.nextFloat()));
            c.drawCircle(in.left + in.width() * r.nextFloat(), in.top + in.height() * r.nextFloat(), in.height() * (full ? .0035f : .008f) * (.6f + r.nextFloat()), paint);
        }
        strokes(all, .27f, .62f, (p, i, x, y, w) -> {
            int color = i < 2 ? one : two;
            paint.setStrokeWidth(w * .026f);
            paint.setColor(thin(color, .6f));
            c.drawPath(p, paint);
            paint.setStyle(Paint.Style.FILL);
            for (float[] l : LINES[all.charAt(i) - '0']) for (int k = 0; k < l.length; k += 2) {
                float px = x + l[k] * w, py = y + l[k + 1] * w, q = w * (k % 4 == 0 ? .17f : .12f);
                paint.setColor(thin(color, .22f));
                c.drawCircle(px, py, q * .85f, paint);
                Path star = new Path();
                star.moveTo(px, py - q);
                for (int e = 1; e <= 4; e++) {
                    double a = e * Math.PI / 2;
                    star.quadTo(px, py, px + (float) Math.sin(a) * q, py - (float) Math.cos(a) * q);
                }
                paint.setColor(color);
                c.drawPath(star, paint);
                c.drawCircle(px, py, q * .32f, paint);
            }
        });
    }

    /** A record; its arm goes inwards with the minutes. */
    private void record(Canvas c, String h, String m) {
        font(850);
        float r = Math.min(in.width() * .4f, in.height() / 2) * .96f, x = full ? in.centerX() - r * .06f : in.left + r, y = in.centerY();
        Path disc = new Path();
        disc.addCircle(x, y, r, Path.Direction.CW);
        paint.setColor(shade(one, .2f));
        c.drawPath(disc, paint);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(r * .008f);
        for (int i = 0; i < 13; i++) {
            paint.setColor(thin(one, i % 4 == 0 ? .5f : .2f));
            c.drawCircle(x, y, r * (.5f + .037f * i), paint);
        }
        // Light on the grooves.
        paint.setStrokeWidth(r * .4f);
        paint.setStrokeCap(Paint.Cap.BUTT);
        paint.setColor(thin(one, .1f));
        RectF o = new RectF(x - r * .73f, y - r * .73f, x + r * .73f, y + r * .73f);
        c.drawArc(o, -62, 34, false, paint);
        c.drawArc(o, 118, 34, false, paint);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(two);
        c.drawCircle(x, y, r * .43f, paint);
        int ink = shade(two, .22f);
        mid(c, h, x, y - r * .19f, r * .5f, r * .22f, 1, ink);
        mid(c, m, x, y + r * .19f, r * .5f, r * .22f, 1, ink);
        paint.setColor(ink);
        c.drawCircle(x, y, r * .03f, paint);
        // The arm.
        float k = minute % 60 / 60f, bx = x + r * 1.04f, by = y - r * .82f, d = r * (.95f - .42f * k), a = (float) Math.toRadians(38);
        float nx = x + d * (float) Math.cos(a), ny = y + d * (float) Math.sin(a);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeWidth(r * .045f);
        paint.setColor(one);
        c.drawLine(bx, by, nx, ny, paint);
        c.drawCircle(bx, by, r * .11f, paint);
        paint.setStrokeWidth(r * .1f);
        float ex = nx - bx, ey = ny - by, e = (float) Math.hypot(ex, ey);
        c.drawLine(nx, ny, nx - ex / e * r * .13f, ny - ey / e * r * .13f, paint);
    }

    /** Digits of honeycomb. */
    private void honey(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        float[] top = {Float.NaN};
        cells(h + m, 1.5f, (d, x, y, s) -> {
            if (Float.isNaN(top[0])) top[0] = y;
            int row = Math.round((y - top[0]) / s) % 9;
            float cx = x + s * (.5f + (row % 2 == 0 ? -.25f : .25f)), cy = y + s / 2, r = s * .56f;
            Path p = new Path();
            for (int i = 0; i < 6; i++) {
                double a = Math.PI * i / 3;
                float px = cx + (float) Math.sin(a) * r, py = cy - (float) Math.cos(a) * r;
                if (i == 0) p.moveTo(px, py); else p.lineTo(px, py);
            }
            p.close();
            int color = d == 0 || d == 3 ? one : two;
            paint.setPathEffect(new android.graphics.CornerPathEffect(s * .12f));
            paint.setColor(color);
            c.drawPath(p, paint);
            paint.setPathEffect(null);
            paint.setColor(0x38ffffff);
            c.drawCircle(cx - s * .13f, cy - s * .17f, s * .1f, paint);
        });
    }

    /** Twelve hours wound into a spiral; it fills as they pass. */
    private void spiral(Canvas c, String h, String m) {
        font(850);
        float r = Math.min(in.width() * .43f, in.height() / 2) * .97f, x = full ? in.centerX() : in.left + r, y = in.centerY(), done = minute % 720 / 720f;
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeJoin(Paint.Join.ROUND);
        paint.setStrokeWidth(r * .095f);
        Path all = new Path(), part = new Path();
        float px = x, py = y;
        int n = 360, upto = Math.max(1, Math.round(n * done));
        for (int i = 0; i <= n; i++) {
            double a = 2 * Math.PI * 3 * i / n;
            float q = r * (.42f + .53f * i / n), sx = x + (float) Math.sin(a) * q, sy = y - (float) Math.cos(a) * q;
            if (i == 0) { all.moveTo(sx, sy); part.moveTo(sx, sy); }
            else { all.lineTo(sx, sy); if (i <= upto) { part.lineTo(sx, sy); px = sx; py = sy; } }
        }
        paint.setColor(thin(one, .2f));
        c.drawPath(all, paint);
        paint.setColor(one);
        c.drawPath(part, paint);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(two);
        c.drawCircle(px, py, r * .085f, paint);
        mid(c, h, x, y - r * .14f, r * .42f, r * .22f, 1, one);
        mid(c, m, x, y + r * .14f, r * .42f, r * .22f, 1, two);
    }

    /** A measuring tape drawn past a mark. */
    private void tape(Canvas c, String h, String m) {
        font(800);
        float w = full ? in.width() * .94f : in.width(), x = left(w), t = in.height() * (full ? .34f : .56f), y = full ? in.centerY() - t * .1f : in.bottom - t, mid = x + w / 2, step = w / 90;
        mid(c, h + ":" + m, full ? in.centerX() : mid, full ? y - in.height() * .24f : in.top + in.height() * .18f, w * (full ? .74f : .5f), in.height() * (full ? .3f : .32f), 1, one);
        c.save();
        c.clipRect(x, y, x + w, y + t);
        for (int k = -46; k <= 46; k++) {
            int at = Math.floorMod(minute + k, 1440);
            float px = mid + k * step, fade = 1 - Math.abs(k) / 46f, len = t * (at % 60 == 0 ? .5f : at % 30 == 0 ? .4f : at % 5 == 0 ? .3f : .17f);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeWidth(step * (at % 5 == 0 ? .42f : .26f));
            paint.setColor(thin(one, Math.max(0, Math.min(1, fade * 1.6f)) * (at % 5 == 0 ? 1 : .6f)));
            c.drawLine(px, y + step, px, y + len, paint);
            if (at % 15 == 0) {
                boolean hour = at % 60 == 0;
                mid(c, hour ? "" + at / 60 : two(at % 60), px, y + t * (hour ? .76f : .7f), step * (hour ? 11 : 8), t * (hour ? .32f : .19f), 1, thin(one, Math.max(0, Math.min(1, fade * 1.6f)) * (hour ? 1 : .65f)));
            }
        }
        c.restore();
        paint.setColor(two);
        c.drawRoundRect(mid - step * .45f, y - t * .04f, mid + step * .45f, y + t * .58f, step, step, paint);
        c.drawCircle(mid, y - t * .02f, step * 1.5f, paint);
    }

    /** Drawn with a pencil, line over line. */
    private void sketch(Canvas c, String h, String m) {
        paint.reset();
        paint.setAntiAlias(true);
        String all = h + m;
        java.util.Random r = new java.util.Random(minute);
        strokes(all, .27f, .6f, (p, i, x, y, w) -> {
            int color = i < 2 ? one : two;
            for (int pass = 0; pass < 9; pass++) {
                Path q = new Path();
                for (float[] l : LINES[all.charAt(i) - '0']) for (int k = 0; k + 2 < l.length; k += 2) {
                    float ax = x + l[k] * w, ay = y + l[k + 1] * w, bx = x + l[k + 2] * w, by = y + l[k + 3] * w, j = w * .085f;
                    // Every line goes a little too far, as hands do.
                    float ex = (bx - ax) * .04f, ey = (by - ay) * .04f;
                    q.moveTo(ax - ex + j * (r.nextFloat() - .5f) * 1.7f, ay - ey + j * (r.nextFloat() - .5f) * 1.7f);
                    q.quadTo((ax + bx) / 2 + j * (r.nextFloat() - .5f) * 2.2f, (ay + by) / 2 + j * (r.nextFloat() - .5f) * 2.2f, bx + ex + j * (r.nextFloat() - .5f) * 1.7f, by + ey + j * (r.nextFloat() - .5f) * 1.7f);
                }
                paint.setStrokeWidth(w * (.016f + .014f * r.nextFloat()));
                paint.setColor(thin(color, .5f + .45f * r.nextFloat()));
                c.drawPath(q, paint);
            }
        });
    }

    /** Thin slats across; they open where the digits are. */
    private void blinds(Canvas c, String h, String m) {
        font(900);
        RectF b = new RectF();
        Path all = new Path();
        String[] rows = full ? new String[] {h, m} : new String[] {h + ":" + m};
        float w = full ? in.width() * .84f : in.width(), t = in.height() * (full ? .46f : .94f), l = left(w), y = in.centerY() - (full ? t * 1.04f : t / 2);
        for (int i = 0; i < rows.length; i++) {
            Path p = words(rows[i], w * .94f, t, 1.25f, b);
            p.offset(l + (w - b.width()) / 2, y + (t - b.height()) / 2 + i * t * 1.08f);
            all.addPath(p);
        }
        all.computeBounds(b, true);
        int n = full ? 34 : 15;
        float step = b.height() / n;
        for (int i = 0; i < n; i++) {
            float at = b.top + step * (i + .5f);
            paint.setColor(thin(one, .3f));
            c.drawRoundRect(l, at - step * .05f, l + w, at + step * .05f, step, step, paint);
        }
        c.save();
        c.clipPath(all);
        for (int i = 0; i < n; i++) {
            float at = b.top + step * (i + .5f);
            paint.setColor(full && i >= n / 2 ? two : one);
            c.drawRect(l, at - step * .37f, l + w, at + step * .37f, paint);
        }
        c.restore();
    }

    private void hand(Canvas c, float x, float y, float turn, float len, float wide, int color) {
        double a = turn * 2 * Math.PI;
        paint.setColor(color);
        paint.setStrokeWidth(wide);
        c.drawLine(x, y, (float) (x + Math.sin(a) * len), (float) (y - Math.cos(a) * len), paint);
    }

    @Override public void setAlpha(int a) {}
    @Override public void setColorFilter(ColorFilter f) {}
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
