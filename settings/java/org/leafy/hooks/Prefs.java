package org.leafy.hooks;

import android.content.Context;
import android.database.ContentObserver;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/** The settings, read once and again whenever one changes. */
final class Prefs {
    private static final Uri URI = Uri.parse("content://org.leafy.settings");
    private static volatile Bundle now = Bundle.EMPTY;
    private static volatile Bundle secrets = Bundle.EMPTY;
    private static final List<Runnable> listeners = new CopyOnWriteArrayList<>();
    private static final Handler main = Entry.steady(Looper.getMainLooper());
    static volatile Context context;
    private static volatile Handler reader;

    /** `wait`: a moment for the first values, so that what starts now has them. */
    static void start(Context c, boolean wait) {
        context = c.getApplicationContext() == null ? c : c.getApplicationContext();
        HandlerThread t = new HandlerThread("leafy-settings");
        t.start();
        Handler h = Entry.steady(t.getLooper());
        reader = h;
        java.util.concurrent.CountDownLatch first = new java.util.concurrent.CountDownLatch(1);
        h.post(() -> {
            read();
            first.countDown();
            try {
                context.getContentResolver().registerContentObserver(URI, true, new ContentObserver(h) {
                    @Override public void onChange(boolean self) { read(); }
                });
            } catch (RuntimeException e) {
                android.util.Log.w(Entry.TAG, "no settings to watch", e);
            }
        });
        if (wait) {
            try {
                first.await(1500, java.util.concurrent.TimeUnit.MILLISECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
    }

    private static void read() {
        try {
            Bundle b = context.getContentResolver().call(URI, "all", null, null);
            if (b == null) {
                // Too early in the start to know who asks; later it will.
                again();
                return;
            }
            now = b;
            if (android.os.Process.myUid() == android.os.Process.SYSTEM_UID) {
                b = context.getContentResolver().call(URI, "secrets", null, null);
                if (b != null) secrets = b;
            }
        } catch (RuntimeException e) {
            android.util.Log.w(Entry.TAG, "no settings", e);
            again();
            return;
        }
        settled = true;
        for (Runnable r : listeners) main.post(r);
    }

    private static int tries;
    /** The values are here, or it is certain that nobody will tell them. */
    static volatile boolean settled;

    private static void again() {
        if (tries++ < 20) reader.postDelayed(Prefs::read, 3000);
        else settled = true;
    }

    /** Something the settings tell of has changed outside them. */
    static void refresh() { if (reader != null) reader.post(Prefs::read); }

    static void onChange(Runnable r) { listeners.add(r); }
    static String get(String key) { return now.getString(key, ""); }
    static boolean on(String key) { return "true".equals(now.getString(key)); }
    /** Switched off by the user: not the same as not known yet. */
    static boolean off(String key) { return "false".equals(now.getString(key)); }
    static String secret(String key) { return secrets.getString(key, ""); }

    static float number(String key, float otherwise) {
        try {
            return Float.parseFloat(now.getString(key, ""));
        } catch (NumberFormatException e) {
            return otherwise;
        }
    }

    private Prefs() {}
}
