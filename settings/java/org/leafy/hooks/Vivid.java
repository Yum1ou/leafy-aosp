package org.leafy.hooks;

import java.lang.reflect.Method;
import java.util.Arrays;

/** The colours of the whole screen. Ours is one more of the matrices Android
 *  multiplies anyway, so night light and corrections for eyes go on working. */
final class Vivid {
    /** Beside Android's own: 100 night light, 200 saturation, 300 inversion. */
    private static final int LEVEL = 250;
    private final Entry x;
    private final ClassLoader cl;
    private float[] now;

    Vivid(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void look() {
        float[] to = matrix();
        if (Arrays.equals(to, now)) return;
        x.quiet(() -> {
            Class<?> k = cl.loadClass("com.android.server.display.color.DisplayTransformManager");
            Object m = Entry.find(cl.loadClass("com.android.server.LocalServices"), "getService", Class.class).invoke(null, k);
            if (m == null) return;
            Method set = Entry.find(k, "setColorMatrix", int.class, float[].class);
            set.invoke(m, LEVEL, to);
            now = to;
        });
    }

    /** null: as the phone has it. By columns, as OpenGL likes it. */
    private static float[] matrix() {
        float sat, contrast, warm;
        switch (Prefs.get("screen.look")) {
            case "vivid" -> { sat = 1.2f; contrast = 1.03f; warm = 0; }
            case "deep" -> { sat = 1.12f; contrast = 1.1f; warm = 0; }
            case "cinema" -> { sat = 0.94f; contrast = 1.05f; warm = 0.22f; }
            case "own" -> { sat = Prefs.number("screen.colour", 1); contrast = Prefs.number("screen.contrast", 1); warm = Prefs.number("screen.warm", 0); }
            default -> { return null; }
        }
        if (Math.abs(sat - 1) < .001f && Math.abs(contrast - 1) < .001f && Math.abs(warm) < .001f) return null;
        // Never brighter than white: warmth and cold take light away.
        float[] light = {1 - .15f * Math.max(0, -warm), 1 - .06f * Math.abs(warm), 1 - .3f * Math.max(0, warm)};
        float[] grey = {.2126f, .7152f, .0722f};
        float[] m = new float[16];
        for (int in = 0; in < 3; in++) for (int out = 0; out < 3; out++) m[in * 4 + out] = ((1 - sat) * grey[in] + (in == out ? sat : 0)) * contrast * light[out];
        // Round the middle: dark gets darker and light lighter.
        for (int out = 0; out < 3; out++) m[12 + out] = .5f * (1 - contrast) * light[out];
        m[15] = 1;
        return m;
    }
}
