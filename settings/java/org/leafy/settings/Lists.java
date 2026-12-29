package org.leafy.settings;

import android.content.Context;
import android.net.Uri;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.HashMap;
import java.util.Map;

/** Words of the phone's languages for the keyboard, fetched once from Leafy's own repository. */
final class Lists {
    static final String NAME = "[a-z]{2,3}(_[a-z]{2,4})?";
    private static final String FROM = "https://raw.githubusercontent.com/Yum1ou/leafy-aosp/main/words/";
    private static final int MOST = 4 << 20;
    private static final Map<String, Long> asked = new HashMap<>();

    static File file(Context c, String lang) { return new File(new File(c.getFilesDir(), "words"), lang + ".txt"); }

    /** Is it here? If not, it is asked for; the keyboard hears when it came. */
    static synchronized boolean want(Context c, String lang) {
        if (file(c, lang).exists()) return true;
        long now = android.os.SystemClock.elapsedRealtime();
        if (now < asked.getOrDefault(lang, 0L)) return false;
        asked.put(lang, now + 10 * 60_000);
        new Thread(() -> get(c, lang)).start();
        return false;
    }

    private static void get(Context c, String lang) {
        File to = file(c, lang), part = new File(to.getPath() + ".new");
        try {
            HttpURLConnection u = Update.dial(FROM + lang + ".txt");
            int code = u.getResponseCode();
            // No such list: not asked for again before a restart.
            if (code == 404) synchronized (Lists.class) { asked.put(lang, Long.MAX_VALUE); }
            if (code != 200) throw new IOException(lang + ": " + code);
            byte[] all;
            try (InputStream in = u.getInputStream()) { all = in.readNBytes(MOST + 1); }
            if (all.length > MOST) throw new IOException(lang + " is too long");
            to.getParentFile().mkdirs();
            Files.write(part.toPath(), all);
            Files.move(part.toPath(), to.toPath(), StandardCopyOption.REPLACE_EXISTING);
            c.getContentResolver().notifyChange(Uri.parse("content://org.leafy.settings/words"), null);
        } catch (IOException | RuntimeException e) {
            android.util.Log.w("leafy", "words: " + e);
        }
    }

    private Lists() {}
}
