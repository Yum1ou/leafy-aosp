package org.leafy.app;

import android.content.Context;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.media.MediaMetadata;
import android.media.session.MediaController;

/** How well a song sounds: what its app says, else what it gives Android to play. */
public final class Tone {
    public static final String KEY = "org.leafy.sound";

    public static String of(Context c, MediaController m) {
        MediaMetadata d = m.getMetadata();
        if (d != null && d.getString(KEY) != null) return d.getString(KEY);
        try {
            int uid = c.getPackageManager().getPackageUid(m.getPackageName(), 0);
            for (AudioPlaybackConfiguration p : c.getSystemService(AudioManager.class).getActivePlaybackConfigurations()) {
                if ((int) hidden(p, "getClientUid") != uid || !(boolean) hidden(p, "isActive")) continue;
                int rate = (int) hidden(p, "getSampleRate");
                if (rate > 0) return String.format("%.1f kHz", rate / 1000f).replaceFirst("[.,]0 ", " ");
            }
        } catch (Exception e) {
            // Then it stays unsaid.
        }
        return "";
    }

    private static Object hidden(Object o, String name) throws ReflectiveOperationException {
        java.lang.reflect.Method m = o.getClass().getDeclaredMethod(name);
        m.setAccessible(true);
        return m.invoke(o);
    }

    private Tone() {}
}
