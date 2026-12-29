package org.leafy.hooks;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.HandlerThread;
import java.util.List;

/**
 * Headphones or a DAC gone: Android only tells the apps and hopes they stop. Here media
 * goes silent first, every player is paused, and sound comes back once nothing plays on.
 */
final class Halt {
    private final Entry x;
    private final Context c;
    private final AudioManager audio;
    private final Handler work;
    private boolean hushed;
    private final Runnable look = this::look;

    Halt(Entry x, Context c) {
        this.x = x;
        this.c = c;
        audio = c.getSystemService(AudioManager.class);
        HandlerThread t = new HandlerThread("leafy-halt");
        t.start();
        work = Entry.steady(t.getLooper());
        audio.registerAudioPlaybackCallback(new AudioManager.AudioPlaybackCallback() {
            @Override public void onPlaybackConfigChanged(List<AudioPlaybackConfiguration> all) { later(); }
        }, work);
        audio.registerAudioDeviceCallback(new AudioDeviceCallback() {
            @Override public void onAudioDevicesAdded(AudioDeviceInfo[] all) {
                for (AudioDeviceInfo d : all) if (hushed && d.isSink() && outside(d.getType())) loud();
            }
        }, work);
    }

    /** Called with the audio service's locks held: only passes it on. */
    void gone() {
        if (Prefs.on("sound.halt")) work.postAtFrontOfQueue(() -> x.quiet(this::stop));
    }

    private void stop() {
        if (playing() && !audio.isStreamMute(AudioManager.STREAM_MUSIC)) {
            audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_MUTE, 0);
            hushed = true;
        }
        for (MediaController m : c.getSystemService(MediaSessionManager.class).getActiveSessions(null)) {
            PlaybackState s = m.getPlaybackState();
            MediaController.PlaybackInfo i = m.getPlaybackInfo();
            if (s != null && s.isActive() && (i == null || i.getPlaybackType() == MediaController.PlaybackInfo.PLAYBACK_TYPE_LOCAL)) m.getTransportControls().pause();
        }
        later();
    }

    private void later() {
        if (!hushed) return;
        work.removeCallbacks(look);
        // Longer than Android takes to move what plays to the speaker.
        work.postDelayed(look, 1500);
    }

    private void look() {
        x.quiet(() -> { if (hushed && !playing()) loud(); });
    }

    private void loud() {
        hushed = false;
        // The volume keys may have done it already.
        if (audio.isStreamMute(AudioManager.STREAM_MUSIC)) audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_UNMUTE, 0);
    }

    /** Music and films; games may go on aloud. */
    private boolean playing() {
        for (AudioPlaybackConfiguration p : audio.getActivePlaybackConfigurations()) {
            int u = p.getAudioAttributes().getUsage();
            if ((u == AudioAttributes.USAGE_MEDIA || u == AudioAttributes.USAGE_UNKNOWN) && on(p)) return true;
        }
        return false;
    }

    /** Started, also while muted: `isActive` would say no then, and the sound would be back. */
    private static boolean on(AudioPlaybackConfiguration p) {
        try {
            return (int) AudioPlaybackConfiguration.class.getMethod("getPlayerState").invoke(p) == 2;
        } catch (ReflectiveOperationException e) {
            return true;
        }
    }

    private static boolean outside(int type) {
        return switch (type) {
            case AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLE_HEADSET,
                AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_LINE_ANALOG, AudioDeviceInfo.TYPE_HDMI -> true;
            default -> false;
        };
    }
}
