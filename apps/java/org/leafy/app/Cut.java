package org.leafy.app;

import android.graphics.Bitmap;

/** Only the figure of a picture; the rest of it clear. */
public final class Cut {
    /** Null when nothing stands out. */
    public static Bitmap figure(Bitmap b) {
        int w = b.getWidth(), h = b.getHeight();
        java.nio.ByteBuffer px = java.nio.ByteBuffer.allocate(w * h * 4);
        b.copyPixelsToBuffer(px);
        byte[] m = Native.figure(px.array(), w, h);
        if (m == null || m.length != w * h) return null;
        int[] rgb = new int[w * h];
        b.getPixels(rgb, 0, w, 0, 0, w, h);
        int in = 0;
        for (int i = 0; i < rgb.length; i++) {
            if (m[i] < 0) in++;
            rgb[i] = rgb[i] & 0xffffff | (m[i] & 255) << 24;
        }
        if (in < rgb.length / 200) return null;
        return Bitmap.createBitmap(rgb, w, h, Bitmap.Config.ARGB_8888);
    }

    private Cut() {}
}
