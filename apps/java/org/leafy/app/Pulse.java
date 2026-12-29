package org.leafy.app;

import android.content.Context;
import android.media.AudioManager;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaPlayer;
import android.media.MediaTimestamp;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.PowerManager;
import android.os.Process;
import android.os.VibrationAttributes;
import android.os.VibrationEffect;
import android.os.VibrationEffect.Composition;
import android.os.Vibrator;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

/** The song under the fingers: its drums and deep notes, felt exactly when heard. */
final class Pulse {
    private static final VibrationAttributes MUSIC = VibrationAttributes.createForUsage(VibrationAttributes.USAGE_MEDIA);
    private static Pulse one;
    private final Context c;
    private final Vibrator v;
    private final boolean fine, strong;
    private final Handler beat, ear;
    private MediaPlayer player;
    private long song = -1;
    private List<Ear.Hit> hits = List.of();
    private float power;
    private long asked = -100_000;
    private boolean rest;
    /** The song that is being listened to beforehand; another one ends that. */
    private volatile long wanted = -1;

    static synchronized Pulse of(Context c) {
        if (one == null) one = new Pulse(c);
        return one;
    }

    private Pulse(Context c) {
        this.c = c;
        v = c.getSystemService(Vibrator.class);
        strong = v.hasAmplitudeControl();
        fine = v.areAllPrimitivesSupported(Composition.PRIMITIVE_CLICK, Composition.PRIMITIVE_TICK, Composition.PRIMITIVE_THUD);
        HandlerThread a = new HandlerThread("pulse", Process.THREAD_PRIORITY_URGENT_DISPLAY), b = new HandlerThread("ear", Process.THREAD_PRIORITY_BACKGROUND);
        a.start();
        b.start();
        beat = new Handler(a.getLooper());
        ear = new Handler(b.getLooper());
    }

    static boolean on(Context c) {
        return "true".equals(Look.settings(c).getString("sound.feel", "false"));
    }

    /** Told at every start, pause, jump and new song. */
    void follow(MediaPlayer p, long id, Uri file, boolean playing) {
        beat.post(() -> {
            beat.removeCallbacksAndMessages(this);
            player = playing ? p : null;
            if (!playing || !v.hasVibrator()) return;
            if (id != song) {
                song = id;
                hits = List.of();
                wanted = id;
                ear.post(() -> {
                    List<Ear.Hit> h = heard(id, file);
                    beat.post(() -> {
                        if (song != id) return;
                        hits = h;
                        next();
                    });
                });
            } else next();
        });
    }

    /** Where the song is now, as the ear has it; -1: it does not move. */
    private double now() {
        try {
            MediaPlayer p = player;
            if (p == null || !p.isPlaying()) return -1;
            MediaTimestamp t = p.getTimestamp();
            if (t == null || t.getMediaClockRate() == 0) return -1;
            return t.getAnchorMediaTimeUs() / 1000.0 + (System.nanoTime() - t.getAnchorSystemNanoTime()) / 1e6 * t.getMediaClockRate();
        } catch (RuntimeException e) {
            return -1;
        }
    }

    /** A motor needs a moment to get going; a heavy one a longer one. */
    private int lead() { return fine ? 12 : 35; }

    private void next() {
        beat.removeCallbacksAndMessages(this);
        if (hits.isEmpty() || player == null) return;
        double at = now();
        // (Just started: the clock does not run yet.)
        if (at < 0) { beat.postDelayed(this::next, this, 200); return; }
        int lo = 0, hi = hits.size();
        while (lo < hi) {
            int m = (lo + hi) / 2;
            if (hits.get(m).ms() - lead() <= at + 4) lo = m + 1; else hi = m;
        }
        if (lo == hits.size()) return;
        Ear.Hit h = hits.get(lo);
        double wait = h.ms() - lead() - at;
        // Long waits are cut: the clock of the card is not the phone's.
        if (wait > 2000) { beat.postDelayed(this::next, this, 1500); return; }
        beat.postDelayed(() -> {
            double late = now() - (h.ms() - lead());
            if (late > -30 && late < 45) play(h);
            next();
        }, this, (long) wait);
    }

    private void play(Ear.Hit h) {
        long t = android.os.SystemClock.uptimeMillis();
        if (t - asked > 4000) {
            asked = t;
            look();
        }
        if (rest || power <= 0) return;
        try {
            v.vibrate(effect(h.kind(), Math.min(1, Math.max(0.05f, h.power() * power))), MUSIC);
        } catch (RuntimeException e) {
            android.util.Log.w("leafy", "pulse", e);
        }
    }

    /** Whether the phone would rather not: warm, nearly empty, saving, or in a call. */
    private void look() {
        PowerManager pm = c.getSystemService(PowerManager.class);
        BatteryManager b = c.getSystemService(BatteryManager.class);
        rest = !on(c) || pm.isPowerSaveMode() || pm.getCurrentThermalStatus() >= PowerManager.THERMAL_STATUS_MODERATE
            || b.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) <= 15 && !b.isCharging()
            || c.getSystemService(AudioManager.class).getMode() != AudioManager.MODE_NORMAL;
        try {
            power = Float.parseFloat(Look.settings(c).getString("sound.feel_power", "0.7"));
        } catch (NumberFormatException e) {
            power = 0.7f;
        }
    }

    private VibrationEffect effect(int kind, float p) {
        if (kind == Ear.LONG && strong) {
            // Fades as the note does.
            int[] a = new int[6];
            for (int i = 0; i < a.length; i++) a[i] = Math.max(1, (int) (255 * p * (1 - i / 6f)));
            return VibrationEffect.createWaveform(new long[] {30, 30, 30, 30, 30, 30}, a, -1);
        }
        if (fine) return VibrationEffect.startComposition().addPrimitive(switch (kind) {
            case Ear.LIGHT -> Composition.PRIMITIVE_TICK;
            case Ear.SNAP -> Composition.PRIMITIVE_CLICK;
            default -> Composition.PRIMITIVE_THUD;
        }, p).compose();
        int ms = switch (kind) { case Ear.LIGHT -> 10; case Ear.SNAP -> 14; case Ear.LONG -> 60; default -> 24; };
        // Without shades of strength the length has to tell.
        return strong ? VibrationEffect.createOneShot(ms, Math.max(1, (int) (255 * p))) : VibrationEffect.createOneShot(Math.max(8, (int) (ms * (0.5f + p))), VibrationEffect.DEFAULT_AMPLITUDE);
    }

    // Hearing the song before

    private List<Ear.Hit> heard(long id, Uri file) {
        File kept = new File(c.getCacheDir(), "pulse/" + id);
        try {
            if (kept.exists()) return read(Files.readAllBytes(kept.toPath()));
            long t = android.os.SystemClock.elapsedRealtime();
            List<Ear.Hit> all = listen(id, file);
            if (all == null) return List.of();
            // A simple motor turns on for a while after each knock, so fewer of them.
            all = Ear.spare(all, fine ? 140 : 240, fine ? 2.2f : 1.6f);
            android.util.Log.i("leafy", "pulse: " + all.size() + " beats, heard in " + (android.os.SystemClock.elapsedRealtime() - t) + " ms");
            kept.getParentFile().mkdirs();
            File[] old = kept.getParentFile().listFiles();
            if (old != null && old.length > 400) for (File f : old) f.delete();
            Files.write(kept.toPath(), write(all));
            return all;
        } catch (Exception e) {
            android.util.Log.w("leafy", "pulse", e);
            return List.of();
        }
    }

    private static byte[] write(List<Ear.Hit> all) throws java.io.IOException {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        DataOutputStream o = new DataOutputStream(b);
        for (Ear.Hit h : all) {
            o.writeInt(h.ms());
            o.writeByte(h.kind());
            o.writeFloat(h.power());
        }
        return b.toByteArray();
    }

    private static List<Ear.Hit> read(byte[] b) throws java.io.IOException {
        DataInputStream in = new DataInputStream(new ByteArrayInputStream(b));
        List<Ear.Hit> all = new ArrayList<>();
        for (int i = 0; i < b.length / 9; i++) all.add(new Ear.Hit(in.readInt(), in.readByte(), in.readFloat()));
        return all;
    }

    /** The whole song through the decoder, in small pieces; null when another one is wanted meanwhile. */
    private List<Ear.Hit> listen(long id, Uri file) throws Exception {
        MediaExtractor x = new MediaExtractor();
        MediaCodec d = null;
        try {
            x.setDataSource(c, file, null);
            MediaFormat f = null;
            for (int i = 0; i < x.getTrackCount() && f == null; i++) if (x.getTrackFormat(i).getString(MediaFormat.KEY_MIME).startsWith("audio/")) { x.selectTrack(i); f = x.getTrackFormat(i); }
            if (f == null) return List.of();
            f.setInteger(MediaFormat.KEY_PCM_ENCODING, android.media.AudioFormat.ENCODING_PCM_16BIT);
            d = MediaCodec.createDecoderByType(f.getString(MediaFormat.KEY_MIME));
            d.configure(f, null, null, 0);
            d.start();
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            Ear e = null;
            boolean fed = false, floats = false;
            int ways = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT), rate = f.getInteger(MediaFormat.KEY_SAMPLE_RATE);
            while (true) {
                if (wanted != id) return null;
                int i = fed ? -1 : d.dequeueInputBuffer(5_000);
                if (i >= 0) {
                    int n = x.readSampleData(d.getInputBuffer(i), 0);
                    fed = n < 0;
                    d.queueInputBuffer(i, 0, Math.max(0, n), Math.max(0, x.getSampleTime()), fed ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                    x.advance();
                }
                int o = d.dequeueOutputBuffer(b, 5_000);
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    MediaFormat now = d.getOutputFormat();
                    rate = now.getInteger(MediaFormat.KEY_SAMPLE_RATE);
                    ways = now.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
                    floats = now.getInteger(MediaFormat.KEY_PCM_ENCODING, android.media.AudioFormat.ENCODING_PCM_16BIT) == android.media.AudioFormat.ENCODING_PCM_FLOAT;
                } else if (o >= 0) {
                    if (e == null) e = new Ear(rate);
                    ByteBuffer s = d.getOutputBuffer(o).order(ByteOrder.nativeOrder());
                    s.position(b.offset).limit(b.offset + b.size);
                    int each = floats ? 4 : 2;
                    while (s.remaining() >= ways * each) {
                        float sum = 0;
                        for (int w = 0; w < ways; w++) sum += floats ? s.getFloat() : s.getShort() / 32768f;
                        e.hear(sum / ways);
                    }
                    d.releaseOutputBuffer(o, false);
                    if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
                }
            }
            return e == null ? List.of() : e.hits();
        } finally {
            if (d != null) d.release();
            x.release();
        }
    }
}
