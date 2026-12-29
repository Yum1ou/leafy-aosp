package org.leafy.app;

import android.content.Context;
import android.os.SystemClock;
import android.os.VibrationAttributes;
import android.os.VibrationEffect;
import android.os.VibrationEffect.Composition;
import android.os.Vibrator;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** What a finger feels: every click of Leafy's, so strong as the settings say. */
final class Feel {
    private static final ExecutorService HAND = Executors.newSingleThreadExecutor(r -> new Thread(r, "feel"));
    private static float strength = 0.6f;
    private static long read = -100000, last;
    private static Boolean fine;

    static void play(Context c, String what) {
        HAND.execute(() -> {
            try {
                long now = SystemClock.uptimeMillis();
                if (now - read > 4000) {
                    read = now;
                    strength = Float.parseFloat(Look.settings(c).getString("touch.feel", "0.6"));
                }
                // Closer than this they blur into a buzz.
                if (strength <= 0 || now - last < 18) return;
                last = now;
                Vibrator v = c.getSystemService(Vibrator.class);
                if (v == null || !v.hasVibrator()) return;
                v.vibrate(effect(v, what), VibrationAttributes.createForUsage(VibrationAttributes.USAGE_TOUCH));
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", "feel", e);
            }
        });
    }

    private static VibrationEffect effect(Vibrator v, String what) {
        if (fine == null) fine = v.areAllPrimitivesSupported(Composition.PRIMITIVE_CLICK, Composition.PRIMITIVE_TICK, Composition.PRIMITIVE_LOW_TICK);
        if (!fine) return VibrationEffect.createPredefined(switch (what) {
            case "hold", "on" -> strength > 0.7f ? VibrationEffect.EFFECT_HEAVY_CLICK : VibrationEffect.EFFECT_CLICK;
            case "tap", "edge" -> strength > 0.7f ? VibrationEffect.EFFECT_CLICK : VibrationEffect.EFFECT_TICK;
            default -> VibrationEffect.EFFECT_TICK;
        });
        Composition c = VibrationEffect.startComposition();
        switch (what) {
            case "on" -> c.addPrimitive(Composition.PRIMITIVE_TICK, at(0.5f)).addPrimitive(Composition.PRIMITIVE_CLICK, at(1), 40);
            case "off" -> c.addPrimitive(Composition.PRIMITIVE_CLICK, at(0.7f)).addPrimitive(Composition.PRIMITIVE_LOW_TICK, at(0.5f), 40);
            case "hold" -> c.addPrimitive(Composition.PRIMITIVE_CLICK, at(1.3f));
            case "edge" -> c.addPrimitive(Composition.PRIMITIVE_LOW_TICK, at(1.2f));
            case "step" -> c.addPrimitive(Composition.PRIMITIVE_TICK, at(0.6f));
            default -> c.addPrimitive(Composition.PRIMITIVE_CLICK, at(0.6f));
        }
        return c.compose();
    }

    private static float at(float k) { return Math.min(1, Math.max(0.01f, k * strength)); }

    private Feel() {}
}
