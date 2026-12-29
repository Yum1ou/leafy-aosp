package org.leafy.hooks;

import android.os.AsyncTask;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;
import java.lang.reflect.Method;

/** A fingerprint and then a short PIN, as in GrapheneOS: the finger alone does
 *  not open the phone. The ordinary PIN or password always does, by itself. */
final class Second {
    private static final long HOLDS = 30_000;
    private final Entry x;
    private final ClassLoader cl;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Object keys, monitor;
    private Object[] finger;
    private long until;
    private boolean through;

    Second(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void install() throws Throwable {
        Class<?> k = cl.loadClass("com.android.systemui.statusbar.phone.StatusBarKeyguardViewManager"), m = cl.loadClass("com.android.keyguard.KeyguardUpdateMonitor");
        Method ask = Entry.find(k, "showPrimaryBouncer"), listen = Entry.find(m, "updateFingerprintListeningState", int.class), known = Entry.find(m, "onFingerprintAuthenticated", int.class, boolean.class);
        for (var n : k.getDeclaredConstructors()) x.after(n, (self, a, r) -> keys = self);
        x.around(known, c -> {
            if (through || Prefs.get("secret.finger").isEmpty() || keys == null) return c.proceed();
            // From here on nothing may let the finger in by itself, not even a fault.
            monitor = c.getThisObject();
            finger = new Object[] {c.getArg(0), c.getArg(1)};
            until = SystemClock.elapsedRealtime() + HOLDS;
            x.quiet(() -> {
                Prefs.context.getSystemService(PowerManager.class).getClass().getMethod("wakeUp", long.class, int.class, String.class).invoke(Prefs.context.getSystemService(PowerManager.class), SystemClock.uptimeMillis(), 0, "leafy:finger");
                ask.invoke(keys, "leafy:finger", true);
            });
            // The reader has done its work and waits to be started again.
            main.post(() -> x.quiet(() -> listen.invoke(monitor, 2)));
            return null;
        });
        Class<?> credential = Class.forName("com.android.internal.widget.LockscreenCredential");
        Method bytes = Entry.find(credential, "getCredential");
        x.around(Entry.find(Class.forName("com.android.internal.widget.LockPatternChecker"), "checkCredential"), c -> {
            if (finger == null || SystemClock.elapsedRealtime() > until || Prefs.get("secret.finger").isEmpty()) return c.proceed();
            boolean[] right = {false};
            x.quiet(() -> {
                if (!(bytes.invoke(c.getArg(1)) instanceof byte[] pin) || pin.length < 4) return;
                Bundle b = new Bundle();
                b.putByteArray("pin", pin);
                Bundle o = Prefs.context.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "finger", null, b);
                right[0] = o != null && o.getBoolean("right");
            });
            // Anything else is Android's to judge and to count.
            if (!right[0]) return c.proceed();
            Object[] f = finger;
            finger = null;
            Log.i(Entry.TAG, "finger and PIN");
            main.post(() -> x.quiet(() -> {
                through = true;
                try { known.invoke(monitor, f); } finally { through = false; }
            }));
            return new AsyncTask<Void, Void, Void>() { @Override protected Void doInBackground(Void... v) { return null; } };
        });
    }

    /** The screen went dark: a finger counts only for the moment it was given. */
    void dark() { finger = null; }
}
