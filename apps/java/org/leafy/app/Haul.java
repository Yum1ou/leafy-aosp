package org.leafy.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import java.util.LinkedHashMap;
import java.util.Map;

/** Downloads that go on when the app is left: while there are any, Android does not put the app to sleep. */
public final class Haul extends Service {
    private static final int ID = 77;
    private static final Map<String, Integer> GOING = new LinkedHashMap<>();
    private static final Map<String, String> NAMES = new java.util.HashMap<>();
    private static volatile Haul here;
    private static boolean asked;
    private static long shown;

    static void called(String id, String name) { synchronized (GOING) { NAMES.put(id, name); } }

    /** @param percent below nothing: it is only being put in place */
    static void at(Context c, String id, int percent) {
        synchronized (GOING) { GOING.put(id, percent); }
        Haul h = here;
        if (h != null) {
            // Android passes over what comes more often.
            long now = android.os.SystemClock.uptimeMillis();
            if (now - shown > 500) { shown = now; h.show(); }
            return;
        }
        if (asked) return;
        asked = true;
        try {
            c.startForegroundService(new Intent(c, Haul.class));
        } catch (RuntimeException e) {
            // The app was left before the first byte came: it goes on for as long as Android lets it.
            asked = false;
        }
    }

    static void end(String id) {
        boolean last;
        synchronized (GOING) {
            GOING.remove(id);
            last = GOING.isEmpty();
        }
        Haul h = here;
        if (h == null) return;
        if (last) h.stop(); else h.show();
    }

    private void stop() {
        here = null;
        asked = false;
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    private Notification made() {
        String title = "", name = "";
        int sum = 0, n = 0;
        synchronized (GOING) {
            for (var e : GOING.entrySet()) {
                sum += Math.max(0, e.getValue());
                n++;
                name = NAMES.getOrDefault(e.getKey(), "");
            }
        }
        title = n > 1 ? Part.say("Downloading: ", "Pobieranie: ") + n : name.isEmpty() ? Part.say("Downloading", "Pobieranie") : name;
        Intent open = getPackageManager().getLaunchIntentForPackage(getPackageName());
        return new Notification.Builder(this, "haul").setSmallIcon(android.R.drawable.stat_sys_download).setContentTitle(title).setProgress(100, n == 0 ? 0 : sum / n, false)
            .setContentText(n == 0 ? "" : sum / n + "%").setOngoing(true).setOnlyAlertOnce(true).setCategory(Notification.CATEGORY_PROGRESS)
            .setContentIntent(open == null ? null : PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE)).build();
    }

    private void show() { getSystemService(NotificationManager.class).notify(ID, made()); }

    @Override public int onStartCommand(Intent i, int flags, int id) {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("haul", Part.say("Downloads", "Pobieranie"), NotificationManager.IMPORTANCE_LOW));
        startForeground(ID, made(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        here = this;
        boolean none;
        synchronized (GOING) { none = GOING.isEmpty(); }
        if (none) stop();
        return START_NOT_STICKY;
    }

    @Override public void onTimeout(int id, int type) { stop(); }
    @Override public IBinder onBind(Intent i) { return null; }
}
