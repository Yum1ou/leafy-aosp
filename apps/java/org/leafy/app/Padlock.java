package org.leafy.app;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.drawable.Drawable;

/** The sign of what stays covered until somebody says who they are. */
public final class Padlock extends Drawable {
    private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int size;

    public Padlock(int size, int colour) { this.size = size; ink.setColor(colour); }

    @Override public void draw(Canvas c) {
        var b = getBounds();
        float s = Math.min(b.width(), b.height()) / 24f;
        c.save();
        c.translate(b.centerX() - 12 * s, b.centerY() - 12 * s);
        c.scale(s, s);
        Path body = new Path(), hole = new Path();
        body.addRoundRect(4.5f, 9.5f, 19.5f, 21.5f, 3, 3, Path.Direction.CW);
        hole.addCircle(12, 15.5f, 1.9f, Path.Direction.CW);
        body.op(hole, Path.Op.DIFFERENCE);
        ink.setStyle(Paint.Style.FILL);
        c.drawPath(body, ink);
        ink.setStyle(Paint.Style.STROKE);
        ink.setStrokeWidth(2.1f);
        Path bow = new Path();
        bow.moveTo(8, 10);
        bow.lineTo(8, 7);
        bow.arcTo(8, 3, 16, 11, 180, 180, false);
        bow.lineTo(16, 10);
        c.drawPath(bow, ink);
        c.restore();
    }

    @Override public int getIntrinsicWidth() { return size; }
    @Override public int getIntrinsicHeight() { return size; }
    @Override public void setAlpha(int a) { ink.setAlpha(a); }
    @Override public void setTint(int c) { ink.setColor(c); invalidateSelf(); }
    @Override public void setColorFilter(ColorFilter f) { ink.setColorFilter(f); }
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
