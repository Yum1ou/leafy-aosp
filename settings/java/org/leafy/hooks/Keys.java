package org.leafy.hooks;

import android.content.Context;
import android.content.Intent;
import android.media.AudioManager;
import android.os.Handler;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.view.KeyEvent;
import java.lang.reflect.Field;
import java.lang.reflect.Method;

/** The phone's own buttons: what holding the side one does, and songs by the volume ones in the dark. */
final class Keys {
    private final Entry x;
    private final ClassLoader cl;
    private Handler main;
    private Context c;

    Keys(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void start(Context c) {
        this.c = c;
        main = new Handler(c.getMainLooper());
    }

    private static boolean ours(String key) {
        String v = Prefs.get(key);
        return !v.isEmpty() && !v.equals("phone");
    }

    void install() throws Throwable {
        Class<?> policy = cl.loadClass("com.android.server.policy.PhoneWindowManager"), rule = cl.loadClass("com.android.server.policy.PhoneWindowManager$PowerKeyRule"), event = cl.loadClass("com.android.server.policy.SingleKeyGestureEvent"), detector = cl.loadClass("com.android.server.policy.SingleKeyGestureDetector");
        Field of = Entry.field(rule, "this$0"), handled = Entry.field(policy, "mPowerKeyHandled"), single = Entry.field(policy, "mSingleKeyGestureDetector");
        Method dark = Entry.find(detector, "beganFromNonInteractive"), action = Entry.find(event, "getAction"), menu = Entry.find(policy, "showGlobalActions");
        x.around(Entry.find(rule, "supportLongPress"), k -> ours("button.side") || ours("button.side_dark") ? (Object) true : k.proceed());
        x.around(Entry.find(rule, "onLongPress", event), k -> {
            Object p = of.get(k.getThisObject());
            boolean out = (Boolean) dark.invoke(single.get(p));
            String key = out ? "button.side_dark" : "button.side";
            if (!ours(key) || c == null) return k.proceed();
            if ((Integer) action.invoke(k.getArg(0)) != 1) return null;
            handled.setBoolean(p, true);
            String what = Prefs.get(key);
            if (what.equals("menu")) menu.invoke(p);
            else if (!what.equals("none")) {
                c.sendBroadcast(new Intent("org.leafy.ACT").setPackage("com.android.systemui").putExtra("what", what), null);
                // What needs no screen leaves it dark.
                if (out && what.matches("torch|mute|song")) main.postDelayed(() -> x.quiet(() -> Entry.find(android.os.PowerManager.class, "goToSleep", long.class).invoke(c.getSystemService(android.os.PowerManager.class), android.os.SystemClock.uptimeMillis())), 500);
            }
            return null;
        });

        x.around(Entry.find(policy, "interceptKeyBeforeQueueing", KeyEvent.class, int.class), k -> {
            KeyEvent e = (KeyEvent) k.getArg(0);
            int code = e.getKeyCode();
            if (code != KeyEvent.KEYCODE_VOLUME_UP && code != KeyEvent.KEYCODE_VOLUME_DOWN || c == null) return k.proceed();
            if (e.getAction() == KeyEvent.ACTION_DOWN && held == 0) {
                // (FLAG_INTERACTIVE)
                if (((Integer) k.getArg(1) & 0x20000000) != 0 || !Prefs.on("button.songs") || !plays()) return k.proceed();
                held = code;
                skipped = false;
                main.postDelayed(skip, 450);
                return 0;
            }
            if (held == 0) return k.proceed();
            if (code != held) return k.proceed();
            if (e.getAction() == KeyEvent.ACTION_UP) {
                held = 0;
                main.removeCallbacks(skip);
                // A short press is still the volume.
                if (!skipped) main.post(() -> audio().adjustStreamVolume(AudioManager.STREAM_MUSIC, code == KeyEvent.KEYCODE_VOLUME_UP ? AudioManager.ADJUST_RAISE : AudioManager.ADJUST_LOWER, 0));
            }
            return 0;
        });
    }

    private volatile int held;
    private volatile boolean skipped;
    private final Runnable skip = () -> {
        int code = held;
        if (code == 0) return;
        skipped = true;
        int key = code == KeyEvent.KEYCODE_VOLUME_UP ? KeyEvent.KEYCODE_MEDIA_NEXT : KeyEvent.KEYCODE_MEDIA_PREVIOUS;
        audio().dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, key));
        audio().dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, key));
        c.getSystemService(Vibrator.class).vibrate(VibrationEffect.createPredefined(VibrationEffect.EFFECT_CLICK));
    };

    private AudioManager audio() { return c.getSystemService(AudioManager.class); }

    private boolean plays() {
        long id = android.os.Binder.clearCallingIdentity();
        try { return audio().isMusicActive(); } finally { android.os.Binder.restoreCallingIdentity(id); }
    }
}
