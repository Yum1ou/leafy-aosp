package org.leafy.hooks;

import android.app.KeyguardManager;
import android.app.Notification;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.media.audiofx.Visualizer;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.PowerManager;
import android.service.notification.NotificationListenerService.Ranking;
import android.service.notification.NotificationListenerService.RankingMap;
import android.service.notification.StatusBarNotification;
import android.telephony.TelephonyCallback;
import android.telephony.TelephonyManager;
import java.io.IOException;
import java.io.OutputStream;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * Tells leafyd what the lights at the back are to show: calls, notifications,
 * volume, the battery, progress and the music as it sounds. Which light does
 * what is leafyd's business. Everything here runs on a thread of its own.
 */
final class Lamps {
    private static final int BANDS = 16;

    private final Entry x;
    private final Context c;
    private final Handler h;
    private final PowerManager.WakeLock awake;
    private OutputStream out;
    private boolean lying, phone, listens;
    /** Calls of other apps, apps that wait for an answer, things under way. */
    private final Set<String> calls = new HashSet<>(), waits = new HashSet<>();
    private final Map<String, Float> going = new HashMap<>();
    private final Map<String, String> said = new HashMap<>();
    private Visualizer ear;
    private int quiet;

    Lamps(Entry x, Context c) {
        this.x = x;
        this.c = c;
        HandlerThread t = new HandlerThread("leafy-glyph");
        t.start();
        h = new Handler(t.getLooper());
        awake = c.getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "leafy:glyph");
        new Thread(this::serve, "leafy-glyph-in").start();
        h.post(() -> x.quiet(this::listen));
        Prefs.onChange(() -> h.post(() -> x.quiet(this::settings)));
    }

    private void serve() {
        try (LocalServerSocket s = new LocalServerSocket("leafy.glyph")) {
            while (true) {
                LocalSocket one = s.accept();
                if (one.getPeerCredentials().getUid() != 0) {
                    one.close();
                    continue;
                }
                OutputStream o = one.getOutputStream();
                h.post(() -> x.quiet(() -> {
                    out = o;
                    Map<String, String> again = new HashMap<>(said);
                    said.clear();
                    again.forEach(this::state);
                    ring();
                }));
            }
        } catch (IOException e) {
            x.log(android.util.Log.WARN, Entry.TAG, "glyph", e);
        }
    }

    private void say(String line) {
        if (out == null) return;
        try {
            out.write((line + "\n").getBytes(java.nio.charset.StandardCharsets.US_ASCII));
        } catch (IOException e) {
            out = null;
        }
    }

    /** Something that lasts: told once, and again to a leafyd that starts anew. */
    private void state(String what, String value) {
        if (!value.equals(said.put(what, value))) say(what + " " + value);
    }

    private boolean may() {
        return Prefs.on("glyph.own") && switch (Prefs.get("glyph.when")) {
            case "off" -> !c.getSystemService(PowerManager.class).isInteractive();
            case "down" -> lying;
            default -> true;
        };
    }

    /** Kept here: Android itself holds it only weakly. */
    private final Calls listener = new Calls(this);

    private void listen() {
        IntentFilter f = new IntentFilter(Intent.ACTION_BATTERY_CHANGED);
        f.addAction("android.media.VOLUME_CHANGED_ACTION");
        f.addAction(Intent.ACTION_SCREEN_ON);
        f.addAction(Intent.ACTION_SCREEN_OFF);
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) { x.quiet(() -> heard(i)); }
        }, f, null, h, Context.RECEIVER_EXPORTED);
        c.getSystemService(TelephonyManager.class).registerTelephonyCallback(h::post, listener);
        c.getSystemService(AudioManager.class).registerAudioPlaybackCallback(new AudioManager.AudioPlaybackCallback() {
            @Override public void onPlaybackConfigChanged(List<AudioPlaybackConfiguration> all) { x.quiet(Lamps.this::ear); }
        }, h);
        settings();
    }

    private static final class Calls extends TelephonyCallback implements TelephonyCallback.CallStateListener {
        private final Lamps l;
        Calls(Lamps l) { this.l = l; }
        @Override public void onCallStateChanged(int state) {
            l.phone = state == TelephonyManager.CALL_STATE_RINGING;
            l.x.quiet(l::ring);
        }
    }

    private final SensorEventListener down = new SensorEventListener() {
        @Override public void onSensorChanged(SensorEvent e) {
            boolean now = e.values[2] < (lying ? -7.5f : -8.8f);
            if (now == lying) return;
            lying = now;
            x.quiet(() -> all());
        }
        @Override public void onAccuracyChanged(Sensor s, int a) {}
    };

    private void settings() {
        boolean need = Prefs.on("glyph.own") && Prefs.get("glyph.when").equals("down");
        if (need != listens) {
            SensorManager s = c.getSystemService(SensorManager.class);
            if (need) s.registerListener(down, s.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), 500_000, h);
            else s.unregisterListener(down);
            listens = need;
            lying = false;
        }
        waits.removeIf(k -> !waiting(k.split("\\|")[1]));
        all();
    }

    private static boolean waiting(String app) { return List.of(Prefs.get("glyph.wait").split(",")).contains(app); }

    /** What may be shown has changed. */
    private void all() {
        ring();
        lasting();
        battery(c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED)));
        ear();
    }

    private void heard(Intent i) {
        switch (i.getAction()) {
            case Intent.ACTION_BATTERY_CHANGED -> battery(i);
            case "android.media.VOLUME_CHANGED_ACTION" -> {
                int s = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1), now = i.getIntExtra("android.media.EXTRA_VOLUME_STREAM_VALUE", 0);
                // (The others follow these two by themselves.)
                if (s != AudioManager.STREAM_MUSIC && s != AudioManager.STREAM_RING || now == i.getIntExtra("android.media.EXTRA_PREV_VOLUME_STREAM_VALUE", now) || !may()) return;
                awake.acquire(2500);
                say(String.format(Locale.ROOT, "volume %.3f", now / (float) Math.max(1, c.getSystemService(AudioManager.class).getStreamMaxVolume(s))));
            }
            default -> all();
        }
    }

    private void battery(Intent i) {
        if (i == null) return;
        float full = i.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) / (float) Math.max(1, i.getIntExtra(BatteryManager.EXTRA_SCALE, 100));
        int from = i.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0);
        boolean on = from != 0 && may();
        feel(from != 0 && Prefs.on("glyph.own") && Prefs.get("glyph.charge").equals("move"));
        String now = String.format(Locale.ROOT, "%.3f %d", full, !on ? 0 : from == BatteryManager.BATTERY_PLUGGED_WIRELESS ? 2 : 1);
        if (on && !now.equals(said.get("charge"))) awake.acquire(6000);
        state("charge", now);
    }

    private boolean feels;
    private float[] rest;
    private long moved, begun;

    /** While it charges: whether the phone is taken up or pushed. */
    private void feel(boolean on) {
        if (on == feels) return;
        feels = on;
        SensorManager s = c.getSystemService(SensorManager.class);
        s.unregisterListener(hand);
        rest = null;
        begun = android.os.SystemClock.elapsedRealtime();
        Sensor a = s.getDefaultSensor(Sensor.TYPE_ACCELEROMETER, true);
        if (on) s.registerListener(hand, a != null ? a : s.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), 150_000, h);
    }

    private final SensorEventListener hand = new SensorEventListener() {
        @Override public void onSensorChanged(SensorEvent e) {
            if (rest == null) rest = e.values.clone();
            float far = 0;
            for (int i = 0; i < 3; i++) {
                float d = e.values[i] - rest[i];
                far += d * d;
                rest[i] += d * 0.25f;
            }
            long now = android.os.SystemClock.elapsedRealtime();
            // More than a table that trembles or a phone that vibrates.
            if (far < 1.4f * 1.4f || now - moved < 6000 || now - begun < 3000 || !may()) return;
            moved = now;
            awake.acquire(6000);
            say("moved");
        }
        @Override public void onAccuracyChanged(Sensor s, int a) {}
    };

    private boolean ringing() { return (phone || !calls.isEmpty()) && may(); }

    private void ring() {
        boolean on = ringing();
        if (on) awake.acquire(60_000);
        else if ("1".equals(said.get("ring")) && awake.isHeld()) awake.release();
        state("ring", on ? "1" : "0");
        ear();
    }

    private void lasting() {
        boolean may = may();
        state("wait", may && !waits.isEmpty() ? "1" : "0");
        // Where the screen shows it already, nobody looks at the back.
        boolean dark = !c.getSystemService(PowerManager.class).isInteractive();
        Float p = may && dark && Prefs.on("glyph.progress") ? going.values().stream().findFirst().orElse(null) : null;
        state("progress", p == null ? "-" : String.format(Locale.ROOT, "%.3f", p));
    }

    void posted(StatusBarNotification s, RankingMap ranks) {
        h.post(() -> x.quiet(() -> {
            Notification n = s.getNotification();
            Bundle e = n.extras;
            String key = s.getKey();
            // An incoming call of an app of its own; the phone's are known already.
            if (Notification.CATEGORY_CALL.equals(n.category) && e.getInt(Notification.EXTRA_CALL_TYPE) == 1 && !s.getPackageName().equals(c.getSystemService(android.telecom.TelecomManager.class).getDefaultDialerPackage())) {
                if (calls.add(key)) ring();
                return;
            }
            if (calls.remove(key)) ring();
            int most = e.getInt(Notification.EXTRA_PROGRESS_MAX);
            if (most > 0 && !e.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE)) {
                going.put(key, e.getInt(Notification.EXTRA_PROGRESS) / (float) most);
                lasting();
            } else if (going.remove(key) != null) lasting();
            if ((n.flags & (Notification.FLAG_ONGOING_EVENT | Notification.FLAG_GROUP_SUMMARY)) != 0 || !fresh(s)) return;
            Ranking r = new Ranking();
            if (ranks != null && ranks.getRanking(key, r) && (r.getImportance() < android.app.NotificationManager.IMPORTANCE_DEFAULT || !r.matchesInterruptionFilter())) return;
            if (waiting(s.getPackageName()) && waits.add(key)) lasting();
            // In the hand and looked at, it is on the screen.
            if (!may() || c.getSystemService(PowerManager.class).isInteractive() && !lying && !c.getSystemService(KeyguardManager.class).isKeyguardLocked()) return;
            awake.acquire(3500);
            say("note");
        }));
    }

    private final Map<String, Long> last = new HashMap<>();

    /** Not the same one again: some change every second. */
    private boolean fresh(StatusBarNotification s) {
        long now = android.os.SystemClock.elapsedRealtime();
        last.values().removeIf(t -> now - t > 60_000);
        Long was = last.put(s.getKey(), now);
        return was == null || (s.getNotification().flags & Notification.FLAG_ONLY_ALERT_ONCE) == 0 && now - was > 3000;
    }

    void removed(StatusBarNotification s) {
        h.post(() -> x.quiet(() -> {
            if (calls.remove(s.getKey())) ring();
            if (waits.remove(s.getKey()) | going.remove(s.getKey()) != null) lasting();
        }));
    }

    // The music

    private void ear() {
        boolean ring = ringing() && Prefs.get("glyph.ring").equals("sound");
        boolean want = out != null && (ring || may() && !Prefs.get("glyph.vis").equals("none") && c.getSystemService(AudioManager.class).isMusicActive());
        if (want == (ear != null)) return;
        if (want) {
            try {
                Visualizer v = new Visualizer(0);
                v.setEnabled(false);
                v.setCaptureSize(Math.max(Visualizer.getCaptureSizeRange()[0], Math.min(1024, Visualizer.getCaptureSizeRange()[1])));
                // The picture comes stretched to the full height, quiet or not;
                // how loud it really is comes beside it.
                v.setScalingMode(Visualizer.SCALING_MODE_NORMALIZED);
                v.setMeasurementMode(Visualizer.MEASUREMENT_MODE_PEAK_RMS);
                v.setEnabled(true);
                ear = v;
                quiet = 0;
                h.post(hear);
            } catch (RuntimeException e) {
                x.log(android.util.Log.WARN, Entry.TAG, "glyph ear", e);
            }
        } else deaf();
    }

    private void deaf() {
        h.removeCallbacks(this.hear);
        if (ear != null) ear.release();
        ear = null;
        say("music");
    }

    private final Runnable hear = new Runnable() {
        @Override public void run() {
            Visualizer v = ear;
            if (v == null) return;
            byte[] f = new byte[v.getCaptureSize()];
            if (v.getFft(f) == Visualizer.SUCCESS) {
                float[] b = bands(f, v.getSamplingRate() / 1000f, loud(v));
                float most = 0;
                StringBuilder line = new StringBuilder("music");
                for (float one : b) {
                    most = Math.max(most, one);
                    line.append(' ').append(Math.round(one * 1000) / 1000f);
                }
                quiet = most < 0.03f ? quiet + 1 : 0;
                // Paused: nothing to tell sixty times a second.
                if (quiet < 60) say(line.toString());
                else if (quiet == 60) say("music");
            }
            h.postDelayed(this, quiet < 60 ? 16 : 200);
        }
    };

    private final Visualizer.MeasurementPeakRms measured = new Visualizer.MeasurementPeakRms();
    private float turned;
    private int until;

    /** 0..1: how loud the song itself is now, whatever the phone's volume. */
    private float loud(Visualizer v) {
        if (v.getMeasurementPeakRms(measured) != Visualizer.SUCCESS) return 1;
        if (until-- <= 0) {
            until = 30;
            AudioManager a = c.getSystemService(AudioManager.class);
            int s = ringing() ? AudioManager.STREAM_RING : AudioManager.STREAM_MUSIC, at = a.getStreamVolume(s);
            var to = a.getAudioDevicesForAttributes(new android.media.AudioAttributes.Builder().setLegacyStreamType(s).build());
            float db = at == 0 ? 0 : a.getStreamVolumeDb(s, at, to.isEmpty() ? android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER : to.get(0).getType());
            turned = Float.isFinite(db) ? Math.max(-50, Math.min(0, db)) : 0;
        }
        return (float) Math.min(1, Math.pow(10, (measured.mPeak / 100f - turned) / 20));
    }

    /** Of equal width to the ear, from 40 to 12000 Hz. */
    static float[] bands(byte[] f, float rate, float loud) {
        float[] b = new float[BANDS];
        int bins = f.length / 2;
        double wide = rate / f.length, step = Math.log(12000.0 / 40) / BANDS;
        for (int i = 0; i < BANDS; i++) {
            double from = 40 * Math.exp(step * i) / wide, to = 40 * Math.exp(step * (i + 1)) / wide;
            int a = Math.max(1, (int) Math.round(from)), z = Math.min(bins - 1, Math.max(a, (int) Math.round(to) - 1));
            double most = 0;
            for (int k = a; k <= z; k++) most = Math.max(most, Math.hypot(f[2 * k], f[2 * k + 1]));
            // High notes carry less and are heard as well.
            b[i] = (float) Math.min(1, Math.log(1 + most * loud * (1 + i * 0.12)) / Math.log(181));
        }
        return b;
    }
}
