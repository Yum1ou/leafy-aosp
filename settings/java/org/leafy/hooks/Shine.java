package org.leafy.hooks;

import android.app.AlarmManager;
import android.app.Notification;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Calendar;

/**
 * When the always-on display shines. Where it should not, the phone is told to rest in
 * the state it takes in a pocket: dark, while touches and notifications still work.
 */
final class Shine {
    private final Entry x;
    private final ClassLoader cl;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final AlarmManager.OnAlarmListener ring = this::review;
    private Object machine, shining, dark;
    private Field state;
    private Method ask;
    private NotificationListenerService notes;
    private boolean ready, ours;
    private long since;

    Shine(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void install() throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.doze.DozeMachine"), s = cl.loadClass("com.android.systemui.doze.DozeMachine$State");
        shining = Entry.field(s, "DOZE_AOD").get(null);
        dark = Entry.field(s, "DOZE_AOD_PAUSED").get(null);
        Object leaving = Entry.field(s, "DOZE_AOD_PAUSING").get(null), over = Entry.field(s, "FINISH").get(null);
        state = Entry.field(c, "mState");
        ask = Entry.find(c, "requestState", s);
        x.around(Entry.find(c, "transitionTo", s, int.class), k -> {
            Object to = k.getArg(0), now = state.get(k.getThisObject());
            machine = to == over ? null : k.getThisObject();
            if (to == over && Prefs.context != null) alarms().cancel(ring);
            if (to != shining) {
                ours = false;
                return k.proceed();
            }
            // Fresh from the lit screen, or from showing something.
            if (now != shining && now != dark && now != leaving) since = SystemClock.elapsedRealtime();
            ours = !wanted();
            return ours ? k.proceed(new Object[] {dark, k.getArg(1)}) : k.proceed();
        });
        x.part("always-on in the pocket", () -> x.around(Entry.find(cl.loadClass("com.android.systemui.doze.DozeSensors"), "setProxListening", boolean.class),
            k -> Prefs.on("aod.pocket") ? k.proceed() : k.proceed(new Object[] {false})));
        x.part("always-on with notifications", () -> {
            Class<?> l = cl.loadClass("com.android.systemui.statusbar.NotificationListener");
            Class<?> map = NotificationListenerService.RankingMap.class;
            x.after(Entry.find(l, "onListenerConnected"), (self, a, r) -> notes = (NotificationListenerService) self);
            x.after(Entry.find(l, "onNotificationPosted", StatusBarNotification.class, map), (self, a, r) -> heard(self));
            x.after(Entry.find(l, "onNotificationRemoved", StatusBarNotification.class, map, int.class), (self, a, r) -> heard(self));
        });
    }

    private void heard(Object self) {
        notes = (NotificationListenerService) self;
        if (machine != null && how().equals("notes")) {
            main.removeCallbacks(again);
            main.postDelayed(again, 300);
        }
    }

    private final Runnable again = this::review;

    private static String how() { return Prefs.get("aod.when"); }

    private static AlarmManager alarms() { return Prefs.context.getSystemService(AlarmManager.class); }

    /** Looks once more, unless a pocket or something shown decides now. */
    private void review() {
        if (machine == null) return;
        x.quiet(() -> {
            Object now = state.get(machine);
            if (now == shining && !wanted()) ask.invoke(machine, dark);
            // Asking for the light goes through the same gate.
            else if (now == dark && ours) ask.invoke(machine, shining);
            if (now == shining && state.get(machine) == dark) ours = true;
        });
    }

    private void at(long ms) {
        alarms().setExact(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + ms, "leafy-aod", ring, main);
    }

    private boolean wanted() {
        Context c = Prefs.context;
        if (c == null) return true;
        if (!ready) {
            ready = true;
            IntentFilter f = new IntentFilter(Intent.ACTION_POWER_CONNECTED);
            f.addAction(Intent.ACTION_POWER_DISCONNECTED);
            c.registerReceiver(new BroadcastReceiver() {
                @Override public void onReceive(Context c, Intent i) { if (how().equals("charge")) main.postDelayed(again, 300); }
            }, f, null, main);
            Prefs.onChange(() -> main.post(again));
        }
        switch (how()) {
            case "while": {
                long left = since + (long) (Prefs.number("aod.while", 10) * 1000) - SystemClock.elapsedRealtime();
                if (left <= 0) return false;
                at(left + 50);
                return true;
            }
            case "notes": return waiting();
            case "charge": {
                Intent b = c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
                return b == null || b.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0;
            }
            case "hours": {
                int from = Math.round(Prefs.number("aod.from", 7)), to = Math.round(Prefs.number("aod.to", 23));
                if (from == to) return true;
                Calendar d = Calendar.getInstance();
                int h = d.get(Calendar.HOUR_OF_DAY);
                boolean in = from < to ? h >= from && h < to : h >= from || h < to;
                long now = d.getTimeInMillis();
                d.set(Calendar.HOUR_OF_DAY, in ? to : from);
                d.set(Calendar.MINUTE, 0);
                d.set(Calendar.SECOND, 1);
                if (d.getTimeInMillis() <= now) d.add(Calendar.DAY_OF_MONTH, 1);
                at(d.getTimeInMillis() - now);
                return in;
            }
            default: return true;
        }
    }

    /** Something a person could swipe away: not music, downloads and services. */
    private boolean waiting() {
        if (notes == null) return true;
        try {
            for (StatusBarNotification n : notes.getActiveNotifications()) {
                if (n.isClearable() && (n.getNotification().flags & Notification.FLAG_GROUP_SUMMARY) == 0) return true;
            }
            return false;
        } catch (RuntimeException e) {
            return true;
        }
    }
}
