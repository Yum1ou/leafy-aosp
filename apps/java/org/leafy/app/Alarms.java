package org.leafy.app;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.RingtoneManager;
import java.io.File;
import java.util.Calendar;
import java.util.Locale;

/** Wakes the phone for the Clock app: alarms, timers and pomodoro. What is
 *  due is decided in Rust (Native.clock); here is only Android's part. */
public final class Alarms extends BroadcastReceiver {
    private static final String RING = "org.leafy.clock.RING", STOP = "org.leafy.clock.STOP", LATER = "org.leafy.clock.LATER", HOLD = "org.leafy.clock.HOLD", END = "org.leafy.clock.END";

    @Override
    public void onReceive(Context c, Intent i) {
        String a = i.getAction() == null ? "" : i.getAction();
        NotificationManager n = c.getSystemService(NotificationManager.class);
        if (a.equals(STOP) || a.equals(LATER)) n.cancel(1);
        String told = clock(c, a.equals(RING) ? 1 : a.equals(LATER) ? 2 : a.equals(HOLD) ? 4 : a.equals(END) ? 5 : 0);
        StringBuilder names = new StringBuilder();
        for (String l : told.split("\n")) if (l.startsWith("ring ")) names.append(names.length() > 0 ? ", " : "").append(l.substring(5));
        if (names.length() > 0) ring(c, n, names.toString());
        plan(c, told);
    }

    /** {@code alarm minute days name} or {@code timer seconds name}, with tabs. */
    static void set(Context c, String what) { plan(c, clock(c, 3, what)); }

    private static String clock(Context c, int what) { return clock(c, what, ""); }

    private static String clock(Context c, int what, String set) {
        String lang = Locale.getDefault().toLanguageTag().replace('-', '_') + ".UTF-8";
        return Native.clock(new File(c.getFilesDir(), "data").getPath(), lang, what, set);
    }

    /** Ask the system to wake us for whatever comes first. */
    static void plan(Context c) { plan(c, clock(c, 0)); }

    /** What runs, quietly: it counts by itself, here nothing wakes up for it. */
    private static void running(Context c, String told) {
        NotificationManager n = c.getSystemService(NotificationManager.class);
        String[] p = null;
        for (String l : told.split("\n")) if (l.startsWith("now ")) p = l.split(" ", 5);
        if (p == null) { n.cancel(2); return; }
        boolean pl = Locale.getDefault().getLanguage().equals("pl"), down = p[1].equals("1"), held = p[2].equals("1");
        long s = Long.parseLong(p[3]);
        n.createNotificationChannel(new NotificationChannel("running", pl ? "Odliczanie" : "Counting", NotificationManager.IMPORTANCE_LOW));
        Notification.Builder b = new Notification.Builder(c, "running")
            .setSmallIcon(c.getResources().getIdentifier("ic_front", "drawable", c.getPackageName()))
            .setContentTitle(p[4]).setCategory(Notification.CATEGORY_STOPWATCH).setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true).setOngoing(!held).setContentIntent(open(c))
            .addAction(new Notification.Action.Builder(null, held ? pl ? "Wznów" : "Go on" : pl ? "Wstrzymaj" : "Pause", to(c, HOLD)).build())
            .addAction(new Notification.Action.Builder(null, pl ? "Zakończ" : "End", to(c, END)).build());
        if (held) b.setContentText(android.text.format.DateUtils.formatElapsedTime(s)).setShowWhen(false);
        else b.setWhen(System.currentTimeMillis() + (down ? s : -s) * 1000).setShowWhen(true).setUsesChronometer(true).setChronometerCountDown(down);
        if (!held && down) b.setContentText((pl ? "Do " : "Until ") + android.text.format.DateFormat.getTimeFormat(c).format(new java.util.Date(System.currentTimeMillis() + s * 1000)));
        n.notify(2, b.build());
    }

    private static void plan(Context c, String told) {
        running(c, told);
        long first = Long.MAX_VALUE;
        for (String l : told.split("\n")) {
            String[] p = l.split(" ");
            if (p[0].equals("at")) first = Math.min(first, Long.parseLong(p[1]));
            if (p[0].equals("alarm")) {
                Calendar at = Calendar.getInstance();
                at.add(Calendar.DAY_OF_MONTH, Integer.parseInt(p[1]));
                int m = Integer.parseInt(p[2]);
                at.set(Calendar.HOUR_OF_DAY, m / 60);
                at.set(Calendar.MINUTE, m % 60);
                at.set(Calendar.SECOND, 0);
                at.set(Calendar.MILLISECOND, 0);
                first = Math.min(first, at.getTimeInMillis());
            }
        }
        AlarmManager m = c.getSystemService(AlarmManager.class);
        PendingIntent ring = to(c, RING);
        if (first == Long.MAX_VALUE) m.cancel(ring);
        else m.setAlarmClock(new AlarmManager.AlarmClockInfo(first, open(c)), ring);
    }

    private static PendingIntent to(Context c, String action) {
        return PendingIntent.getBroadcast(c, 0, new Intent(action).setClass(c, Alarms.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private static PendingIntent open(Context c) {
        return PendingIntent.getActivity(c, 0, new Intent(c, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE);
    }

    private static void ring(Context c, NotificationManager n, String what) {
        boolean pl = Locale.getDefault().getLanguage().equals("pl");
        NotificationChannel ch = new NotificationChannel("alarm", pl ? "Budziki i minutniki" : "Alarms and timers", NotificationManager.IMPORTANCE_HIGH);
        ch.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM), new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build());
        ch.enableVibration(true);
        ch.setVibrationPattern(new long[] {0, 500, 500});
        ch.setBypassDnd(true);
        ch.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
        n.createNotificationChannel(ch);
        String time = android.text.format.DateFormat.getTimeFormat(c).format(new java.util.Date());
        Notification x = new Notification.Builder(c, "alarm")
            .setSmallIcon(c.getResources().getIdentifier("ic_front", "drawable", c.getPackageName()))
            .setContentTitle(time).setContentText(what)
            .setCategory(Notification.CATEGORY_ALARM)
            .setOngoing(true)
            .setContentIntent(to(c, STOP))
            .setFullScreenIntent(open(c), true)
            .setTimeoutAfter(10 * 60_000)
            .addAction(new Notification.Action.Builder(null, pl ? "Za 5 minut" : "In 5 minutes", to(c, LATER)).build())
            .addAction(new Notification.Action.Builder(null, pl ? "Wyłącz" : "Stop", to(c, STOP)).build())
            .build();
        // The sound again and again, until it is answered.
        x.flags |= Notification.FLAG_INSISTENT;
        n.notify(1, x);
    }
}
