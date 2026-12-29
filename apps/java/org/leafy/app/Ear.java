package org.leafy.app;

import java.util.ArrayList;
import java.util.List;

/**
 * Finds the moments of a song worth feeling: drums and the starts of deep
 * notes. The whole song is heard before, so a quiet end stays quiet and
 * nothing trembles just because something plays.
 */
final class Ear {
    /** What a moment feels like. */
    static final int LIGHT = 0, SNAP = 1, THUD = 2, LONG = 3;
    /** Milliseconds in one look. */
    private static final int STEP = 10;

    record Hit(int ms, int kind, float power) {}

    private final int every;
    private final float kLow, kMid;
    private float low, low2, mid;
    private double sumLow, sumHigh;
    private int n;
    private float[] lows = new float[4096], highs = new float[4096];
    private int size;

    Ear(int rate) {
        every = Math.max(1, rate * STEP / 1000);
        kLow = (float) (1 - Math.exp(-2 * Math.PI * 130 / rate));
        kMid = (float) (1 - Math.exp(-2 * Math.PI * 1800 / rate));
    }

    /** One moment of sound, -1 to 1, both sides together. */
    void hear(float v) {
        low += (v - low) * kLow;
        low2 += (low - low2) * kLow;
        mid += (v - mid) * kMid;
        float high = v - mid;
        sumLow += low2 * low2;
        sumHigh += high * high;
        if (++n < every) return;
        if (size == lows.length) {
            lows = java.util.Arrays.copyOf(lows, size * 2);
            highs = java.util.Arrays.copyOf(highs, size * 2);
        }
        lows[size] = (float) Math.sqrt(sumLow / n);
        highs[size++] = (float) Math.sqrt(sumHigh / n);
        n = 0;
        sumLow = sumHigh = 0;
    }

    /** How loud the loud places are. */
    private static float top(float[] v, int n) {
        if (n == 0) return 0;
        float[] s = java.util.Arrays.copyOf(v, n);
        java.util.Arrays.sort(s);
        return s[Math.min(n - 1, (int) (n * 0.97f))];
    }

    /** How much louder each look is than a moment before, as a part of `top`. */
    private static float[] rises(float[] v, int n, float top) {
        float[] r = new float[n];
        for (int i = 2; i < n; i++) r[i] = Math.max(0, v[i] - Math.min(v[i - 1], v[i - 2])) / top;
        return r;
    }

    /** Peaks that stand out of what is around them. */
    private static boolean peak(float[] r, int i, int n, float least) {
        if (r[i] < least) return false;
        for (int k = Math.max(0, i - 6); k <= Math.min(n - 1, i + 6); k++) if (r[k] > r[i] || r[k] == r[i] && k < i) return false;
        float sum = 0;
        int from = Math.max(0, i - 60), to = Math.min(n, i + 60);
        for (int k = from; k < to; k++) sum += r[k];
        return r[i] > sum / (to - from) * 2.4f;
    }

    List<Hit> hits() {
        float topLow = top(lows, size), topHigh = top(highs, size);
        List<Hit> out = new ArrayList<>();
        // (Silence, or a hiss.)
        if (topLow < 0.004f && topHigh < 0.004f) return out;
        topLow = Math.max(topLow, 0.004f);
        topHigh = Math.max(topHigh, 0.004f);
        float[] a = rises(lows, size, topLow), b = rises(highs, size, topHigh);
        for (int i = 2; i < size; i++) {
            boolean deep = peak(a, i, size, 0.22f), sharp = peak(b, i, size, 0.3f);
            if (!deep && !sharp) continue;
            float power;
            int kind;
            if (deep) {
                power = Math.min(1, 0.35f + a[i] * 0.75f);
                // A note that holds is a wave, not a knock.
                int held = 0;
                for (int k = i + 8; k < Math.min(size, i + 34); k++) if (lows[k] > topLow * 0.62f) held++;
                kind = held > 18 && a[i] > 0.4f ? LONG : THUD;
            } else {
                power = Math.min(1, 0.2f + b[i] * 0.55f);
                kind = b[i] > 0.62f ? SNAP : LIGHT;
            }
            Hit last = out.isEmpty() ? null : out.get(out.size() - 1);
            // Both bands of the same drum.
            if (last != null && (i - 1) * STEP - last.ms < 60) {
                if (last.power >= power) continue;
                out.remove(out.size() - 1);
            }
            out.add(new Hit((i - 1) * STEP, kind, power));
        }
        return out;
    }

    /**
     * Not everything: a motor that never rests gets warm, and a hand numb.
     * It has a store of strength that fills slowly; what is weaker than the
     * neighbours gives way first.
     */
    static List<Hit> spare(List<Hit> all, int gap, float perSecond) {
        List<Hit> out = new ArrayList<>();
        float store = 2.5f, most = 3;
        int at = 0;
        for (int i = 0; i < all.size(); i++) {
            Hit h = all.get(i);
            store = Math.min(most, store + (h.ms - at) / 1000f * perSecond);
            at = h.ms;
            float cost = (h.kind == LONG ? 1.8f : h.kind == LIGHT ? 0.6f : 1) * h.power;
            boolean better = false;
            for (int k = i + 1; k < all.size() && all.get(k).ms - h.ms < gap; k++) better |= all.get(k).power > h.power;
            boolean close = !out.isEmpty() && h.ms - out.get(out.size() - 1).ms < gap;
            // Light ones only when there is plenty.
            float need = h.kind == LIGHT ? 2.2f : h.power < 0.5f ? 1.5f : cost;
            // Four in any second at the very most.
            boolean full = out.size() >= 4 && h.ms - out.get(out.size() - 4).ms < 1000;
            if (better || close || full || store < Math.max(need, cost)) continue;
            store -= cost;
            out.add(h);
        }
        return out;
    }
}
