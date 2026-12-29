package org.leafy.hooks;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.text.TextPaint;
import android.text.TextUtils;

/** One line of text on the lock screen: the title of what plays. */
final class Line extends Drawable {
    private final TextPaint paint = new TextPaint(Paint.ANTI_ALIAS_FLAG);
    private final float dp;
    private String text = "", side = "";
    private float y, alpha;
    private boolean dark;

    Line(float dp) {
        this.dp = dp;
        paint.setTypeface(Typeface.create(Typeface.SANS_SERIF, 500, false));
        paint.setTextSize(16 * dp);
    }

    /** True when it has to be painted again. */
    boolean put(String text, String side, float y, float alpha, boolean dark) {
        if (text.equals(this.text) && side.equals(this.side) && y == this.y && alpha == this.alpha && dark == this.dark) return false;
        this.text = text;
        this.side = side;
        this.y = y;
        this.alpha = alpha;
        this.dark = dark;
        return true;
    }

    @Override public void draw(Canvas c) {
        if (text.isEmpty() || alpha <= 0) return;
        float edge = 28 * dp, room = getBounds().width() - 2 * edge;
        String s = TextUtils.ellipsize(text, paint, room, TextUtils.TruncateAt.END).toString();
        float w = paint.measureText(s), x = side.equals("left") ? edge : side.equals("right") ? edge + room - w : edge + (room - w) / 2;
        paint.setColor((dark ? 0x1b1b1f : 0xffffff) | Math.round(alpha * 255) << 24);
        if (dark) paint.clearShadowLayer(); else paint.setShadowLayer(3 * dp, 0, dp / 2, 0x59000000);
        c.drawText(s, x, y + 18 * dp, paint);
    }

    @Override public void setAlpha(int a) {}
    @Override public void setColorFilter(ColorFilter f) {}
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
