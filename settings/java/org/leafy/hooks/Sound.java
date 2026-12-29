package org.leafy.hooks;

import android.content.Context;
import android.content.SharedPreferences;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.media.audiofx.DynamicsProcessing;
import android.media.audiofx.Virtualizer;
import android.os.Handler;
import android.os.HandlerThread;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** The equaliser over everything that plays, and a volume for each app. */
final class Sound implements org.leafy.app.Loud.Apps {
    private static final float[] TONES = {31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000};

    private final Context c;
    private final AudioManager audio;
    private final Handler work;
    private final SharedPreferences kept;
    private DynamicsProcessing tone;
    private Virtualizer wide;
    private String made = "";
    private final Set<Integer> quiet = new HashSet<>();
    private volatile List<AudioPlaybackConfiguration> now = List.of();

    Sound(Context c) {
        this.c = c;
        audio = c.getSystemService(AudioManager.class);
        kept = c.createDeviceProtectedStorageContext().getSharedPreferences("leafy_sound", 0);
        HandlerThread t = new HandlerThread("leafy-sound");
        t.start();
        work = new Handler(t.getLooper());
        audio.registerAudioPlaybackCallback(new AudioManager.AudioPlaybackCallback() {
            @Override public void onPlaybackConfigChanged(List<AudioPlaybackConfiguration> all) {
                now = all;
                volumes();
            }
        }, work);
        now = audio.getActivePlaybackConfigurations();
        audio.registerAudioDeviceCallback(new android.media.AudioDeviceCallback() {
            @Override public void onAudioDevicesAdded(android.media.AudioDeviceInfo[] all) { again(); }
            @Override public void onAudioDevicesRemoved(android.media.AudioDeviceInfo[] all) { again(); }
            // Where it plays is settled a moment later.
            private void again() { work.removeCallbacks(late); work.postDelayed(late, 600); }
            private final Runnable late = Sound.this::settings;
        }, work);
    }

    void settings() {
        work.post(() -> {
            try {
                if (Prefs.on("sound.each")) {
                    // The settings of this output come back as a change of settings.
                    android.os.Bundle b = c.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "output", output(), null);
                    if (b != null && b.getBoolean("other")) return;
                }
                effects();
            } catch (RuntimeException e) {
                // A phone without these effects.
                android.util.Log.w(Entry.TAG, "sound", e);
                off();
            }
            volumes();
        });
    }

    /** What plays media now, by a name that stays the same. */
    private String output() {
        var all = audio.getAudioDevicesForAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).build());
        if (all.isEmpty()) return "speaker";
        var d = all.get(0);
        return switch (d.getType()) {
            case android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE, android.media.AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "speaker";
            case android.media.AudioDeviceInfo.TYPE_WIRED_HEADPHONES, android.media.AudioDeviceInfo.TYPE_WIRED_HEADSET -> "wired";
            case android.media.AudioDeviceInfo.TYPE_USB_DEVICE, android.media.AudioDeviceInfo.TYPE_USB_HEADSET -> "usb " + d.getProductName();
            case android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, android.media.AudioDeviceInfo.TYPE_BLE_HEADSET, android.media.AudioDeviceInfo.TYPE_BLE_SPEAKER, android.media.AudioDeviceInfo.TYPE_HEARING_AID -> "blue " + d.getAddress();
            default -> "type " + d.getType();
        };
    }

    private void off() {
        if (tone != null) tone.release();
        if (wide != null) wide.release();
        tone = null;
        wide = null;
    }

    private void effects() {
        if (Prefs.on("sound.eq") && own()) return;
        if (!Prefs.on("sound.eq") && fx != null) {
            fx.setEnabled(false);
            fx.release();
            fx = null;
            told = null;
        }
        String[] b = Prefs.get("sound.bands").split(" ");
        float gain = Prefs.number("sound.gain", 0), even = Prefs.number("sound.even", 0), side = Prefs.number("sound.balance", 0), space = Prefs.number("sound.width", 1) - 1;
        String want = Prefs.on("sound.eq") + String.join(" ", b) + " " + gain + " " + even + " " + side + " " + space;
        if (want.equals(made)) return;
        made = want;
        if (!Prefs.on("sound.eq") || b.length != TONES.length) {
            off();
            return;
        }
        if (tone == null || !tone.hasControl()) {
            if (tone != null) tone.release();
            // Two channels, ten bands after a compressor of one, then the limiter.
            tone = new DynamicsProcessing(1000, 0, new DynamicsProcessing.Config.Builder(DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION, 2, true, TONES.length, true, 1, false, 0, true).setPreferredFrameDuration(10).build());
        }
        // As much as the loudest band adds is taken off first: nothing may clip.
        float top = 0;
        float[] db = new float[TONES.length];
        for (int i = 0; i < db.length; i++) top = Math.max(top, db[i] = Float.parseFloat(b[i]));
        for (int ch = 0; ch < 2; ch++) {
            float cut = ch == 0 ? Math.max(0, side) : Math.max(0, -side);
            // Fully to one side: the other is silent.
            tone.setInputGainbyChannel(ch, gain - top * .5f + (cut >= .99f ? -80 : 20 * (float) Math.log10(1 - cut)));
            for (int i = 0; i < db.length; i++) {
                float edge = i + 1 < db.length ? (float) Math.sqrt(TONES[i] * TONES[i + 1]) : 20000;
                tone.setPreEqBandByChannelIndex(ch, i, new DynamicsProcessing.EqBand(true, edge, db[i]));
            }
            tone.setMbcBandByChannelIndex(ch, 0, new DynamicsProcessing.MbcBand(true, 20000, 5, 120, 1 + 3 * even, -18 - 14 * even, 8, -80, 1, 0, even * 14));
            tone.setLimiterByChannelIndex(ch, new DynamicsProcessing.Limiter(true, true, 0, 1, 60, 10, -.5f, 0));
        }
        tone.setEnabled(true);
        if (space > 0) {
            if (wide == null) wide = new Virtualizer(1000, 0);
            if (wide.getStrengthSupported()) wide.setStrength((short) Math.round(space * 1000));
            wide.setEnabled(true);
        } else if (wide != null) {
            wide.release();
            wide = null;
        }
    }

    private android.media.audiofx.AudioEffect fx;
    private float[] told;
    private boolean without;

    /** Through Leafy's own effect (core/fx); false where the phone's sound service did not take it in. */
    private boolean own() {
        if (without) return false;
        if (fx != null && !fx.hasControl()) {
            fx.release();
            fx = null;
        }
        if (fx == null) {
            told = null;
            try {
                var k = android.media.audiofx.AudioEffect.class.getDeclaredConstructor(java.util.UUID.class, java.util.UUID.class, int.class, int.class);
                k.setAccessible(true);
                fx = k.newInstance(java.util.UUID.fromString("ec7178ec-e5e1-4432-a3f4-4657e6795210"), java.util.UUID.fromString("1eaf0001-5f58-4c45-8146-59414f535001"), 1000, 0);
                off();
                made = "";
            } catch (ReflectiveOperationException e) {
                android.util.Log.w(Entry.TAG, "no Leafy effects here, Android's own instead: " + e.getCause());
                without = true;
                return false;
            }
        }
        int where = where();
        // In the DAC already: not twice.
        boolean there = Prefs.on("sound.dac") && Prefs.get("sound.dac_now").equals("on") && where == USB;
        float[] v = new float[25];
        String[] b = Prefs.get("sound.bands").trim().split(" +");
        for (int i = 0; i < 10 && i < b.length && !there; i++) v[i] = Float.parseFloat(b[i]);
        String[] rest = {there ? "" : "bass", there ? "" : "clear", "width", where == SPEAKER ? "" : "phones", "", "gain", "even", "balance", "deep", "tube", "words", "room", "size", where == SPEAKER ? "" : "spin", ""};
        for (int i = 0; i < rest.length; i++) if (!rest[i].isEmpty()) v[10 + i] = Prefs.number("sound." + rest[i], rest[i].equals("width") ? 1 : 0);
        v[14] = where == SPEAKER && !Prefs.off("sound.speaker") ? 1 : 0;
        v[24] = Prefs.on("sound.swap") ? 1 : 0;
        if (java.util.Arrays.equals(v, told)) return true;
        java.nio.ByteBuffer value = java.nio.ByteBuffer.allocate(v.length * 4).order(java.nio.ByteOrder.nativeOrder());
        for (float f : v) value.putFloat(f);
        try {
            var m = android.media.audiofx.AudioEffect.class.getDeclaredMethod("setParameter", byte[].class, byte[].class);
            m.setAccessible(true);
            int r = (int) m.invoke(fx, new byte[4], value.array());
            if (r != 0) throw new IllegalStateException("effect says " + r);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
        if (told == null) fx.setEnabled(true);
        told = v;
        return true;
    }

    private static final int SPEAKER = 0, HEADPHONES = 1, USB = 2;

    /** What media plays on now. */
    private int where() {
        var media = new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).build();
        int out = SPEAKER;
        for (var d : audio.getAudioDevicesForAttributes(media)) switch (d.getType()) {
            case android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, android.media.AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE, android.media.AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> { return SPEAKER; }
            case android.media.AudioDeviceInfo.TYPE_USB_HEADSET, android.media.AudioDeviceInfo.TYPE_USB_DEVICE, android.media.AudioDeviceInfo.TYPE_USB_ACCESSORY -> out = USB;
            default -> out = HEADPHONES;
        }
        return out;
    }

    // Each app's own volume

    private static Object hidden(Object o, String name, Object... args) {
        try {
            for (var m : o.getClass().getDeclaredMethods()) {
                if (!m.getName().equals(name) || m.getParameterCount() != args.length) continue;
                m.setAccessible(true);
                return m.invoke(o, args);
            }
        } catch (ReflectiveOperationException e) {
            android.util.Log.w(Entry.TAG, name, e);
        }
        return null;
    }

    private static int uid(AudioPlaybackConfiguration p) { return hidden(p, "getClientUid") instanceof Integer i ? i : -1; }

    private float of(int uid) { return kept.getFloat("u" + uid, 1); }

    private void volumes() {
        boolean on = !Prefs.off("sound.apps");
        for (AudioPlaybackConfiguration p : now) {
            int uid = uid(p);
            float v = on ? of(uid) : 1;
            // Whoever was never touched stays untouched.
            if (uid < 10000 || v == 1 && !quiet.contains(uid)) continue;
            Object proxy = hidden(p, "getPlayerProxy");
            if (proxy != null) hidden(proxy, "setVolume", v * v);
            quiet.add(uid);
        }
    }

    @Override public Map<Integer, Float> playing() {
        Map<Integer, Float> out = new LinkedHashMap<>();
        for (AudioPlaybackConfiguration p : audio.getActivePlaybackConfigurations()) {
            int uid = uid(p);
            if (uid >= 10000 && Boolean.TRUE.equals(hidden(p, "isActive")) && c.getPackageManager().getPackagesForUid(uid) != null) out.put(uid, of(uid));
        }
        return out;
    }

    @Override public void set(int uid, float v) {
        float to = v > .985f ? 1 : v;
        work.post(() -> {
            if (to == 1) kept.edit().remove("u" + uid).apply(); else kept.edit().putFloat("u" + uid, to).apply();
            quiet.add(uid);
            volumes();
        });
    }
}
