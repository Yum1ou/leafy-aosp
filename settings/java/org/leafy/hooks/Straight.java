package org.leafy.hooks;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioMixerAttributes;
import android.media.AudioPlaybackConfiguration;
import android.os.Handler;
import android.os.HandlerThread;
import java.util.List;

/**
 * Whatever app plays to a USB DAC, the DAC runs at the rate of what is played,
 * or gets it untouched. Android lets each app ask for this; here it is asked
 * for the ones that do not know how. Only the system's server may.
 */
final class Straight {
    private static final AudioAttributes MEDIA = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build();
    private final Entry x;
    private final Context c;
    private final AudioManager audio;
    private final Handler work;
    /** Who was asked for last, on what device and how. */
    private int uid = -1, port;
    private String asked = "";
    private final Runnable look = this::now;

    Straight(Entry x, Context c) {
        this.x = x;
        this.c = c;
        audio = c.getSystemService(AudioManager.class);
        HandlerThread t = new HandlerThread("leafy-dac");
        t.start();
        work = Entry.steady(t.getLooper());
        audio.registerAudioPlaybackCallback(new AudioManager.AudioPlaybackCallback() {
            @Override public void onPlaybackConfigChanged(List<AudioPlaybackConfiguration> all) { look(); }
        }, work);
        audio.registerAudioDeviceCallback(new AudioDeviceCallback() {
            @Override public void onAudioDevicesAdded(AudioDeviceInfo[] all) { look(); }
            @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] all) { look(); }
        }, work);
    }

    /** A moment later: a song that starts changes its mind a few times. */
    void look() {
        work.removeCallbacks(look);
        work.postDelayed(look, 250);
    }

    private void now() {
        x.quiet(() -> {
            String how = Prefs.get("sound.usb");
            AudioDeviceInfo dac = null;
            for (AudioDeviceInfo d : audio.getAudioDevicesForAttributes(MEDIA).isEmpty() ? new AudioDeviceInfo[0] : audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS))
                if (d.getType() == AudioDeviceInfo.TYPE_USB_DEVICE || d.getType() == AudioDeviceInfo.TYPE_USB_HEADSET) dac = d;
            if (dac == null || how.isEmpty() || how.equals("mix")) {
                clear();
                asked = "";
                return;
            }
            for (AudioPlaybackConfiguration p : audio.getActivePlaybackConfigurations()) {
                if (!(boolean) hidden(p, "isActive") || p.getAudioAttributes().getUsage() != AudioAttributes.USAGE_MEDIA) continue;
                int who = (int) hidden(p, "getClientUid"), rate = (int) hidden(p, "getSampleRate");
                // Leafy's Music does it by itself, and better: it knows the file.
                if (who < 10000 || rate <= 0 || "org.leafy.music".equals(c.getPackageManager().getNameForUid(who))) continue;
                String want = who + " " + dac.getId() + " " + rate + " " + how;
                if (want.equals(asked)) return;
                AudioMixerAttributes best = null;
                int most = -1;
                for (AudioMixerAttributes m : audio.getSupportedMixerAttributes(dac)) {
                    if (m.getFormat().getSampleRate() != rate || m.getFormat().getChannelCount() != 2) continue;
                    boolean exact = m.getMixerBehavior() == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT;
                    int form = m.getFormat().getEncoding(), good;
                    // Untouched only in what nearly every app plays: 16 bits. Mixed in as many as there are.
                    if (exact) good = how.equals("exact") && form == AudioFormat.ENCODING_PCM_16BIT ? 10 : -1;
                    else good = switch (form) { case AudioFormat.ENCODING_PCM_32BIT -> 3; case AudioFormat.ENCODING_PCM_24BIT_PACKED -> 2; default -> 1; };
                    if (good > most) { most = good; best = m; }
                }
                clear();
                asked = want;
                if (best == null) return;
                int r = (int) Entry.find(Class.forName("android.media.AudioSystem"), "setPreferredMixerAttributes", AudioAttributes.class, int.class, int.class, AudioMixerAttributes.class).invoke(null, MEDIA, dac.getId(), who, best);
                android.util.Log.i(Entry.TAG, "to the DAC: " + best + (r == 0 ? "" : ", refused " + r));
                if (r == 0) { uid = who; port = dac.getId(); }
                return;
            }
        });
    }

    private void clear() throws Exception {
        if (uid < 0) return;
        int who = uid;
        uid = -1;
        Entry.find(Class.forName("android.media.AudioSystem"), "clearPreferredMixerAttributes", AudioAttributes.class, int.class, int.class).invoke(null, MEDIA, port, who);
    }

    private static Object hidden(Object o, String name) throws Exception { return Entry.find(o.getClass(), name).invoke(o); }
}
