package org.leafy.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import java.io.File;
import java.nio.file.Files;

/**
 * What the lock screen may say of an app: only Android's own interface can ask
 * (the manifest wants its permission).
 */
public final class Now extends ContentProvider {
    private static long tried;

    @Override
    public Bundle call(String method, String arg, Bundle extras) {
        if (getContext().checkCallingPermission("android.permission.STATUS_BAR_SERVICE") != android.content.pm.PackageManager.PERMISSION_GRANTED) return null;
        Bundle b = new Bundle();
        long id = android.os.Binder.clearCallingIdentity();
        try {
            String s = "words".equals(method) ? words(getContext(), arg) : getContext().getPackageName().endsWith("weather") ? sky(getContext()) : date(getContext());
            b.putString("now", s);
        } catch (Exception e) {
            android.util.Log.w("leafy", "now", e);
        } finally {
            android.os.Binder.restoreCallingIdentity(id);
        }
        return b;
    }

    /** {@code degrees TAB WMO code TAB day}, at most an hour old while there is a network. */
    private static String sky(Context c) throws Exception {
        File places = new File(c.getFilesDir(), "config/places");
        if (!places.exists()) return "";
        java.util.List<String> all = Files.readAllLines(places.toPath());
        int at = all.isEmpty() || !all.get(0).startsWith("at ") ? 0 : Integer.parseInt(all.get(0).substring(3).trim());
        if (at + 1 >= all.size()) return "";
        String[] p = all.get(at + 1).split("\t");
        double lat = Double.parseDouble(p[0]), lon = Double.parseDouble(p[1]);
        File f = new File(c.getCacheDir(), String.format(java.util.Locale.ROOT, "sky_%.2f_%.2f", lat, lon)), own = new File(c.getCacheDir(), "now");
        File best = own.lastModified() > f.lastModified() ? own : f;
        long now = System.currentTimeMillis();
        if (now - best.lastModified() > 3_600_000L && now - tried > 600_000L) {
            tried = now;
            String t = Part.get("https://api.open-meteo.com/v1/forecast?latitude=" + lat + "&longitude=" + lon + "&current=temperature_2m,is_day,weather_code&timezone=auto");
            if (t.startsWith("200\n")) {
                Files.writeString(own.toPath(), t.substring(4));
                best = own;
            }
        }
        // Yesterday's weather is no weather.
        if (!best.exists() || now - best.lastModified() > 6 * 3_600_000L) return "";
        org.json.JSONObject o = new org.json.JSONObject(Files.readString(best.toPath())).getJSONObject("current");
        return Math.round(o.getDouble("temperature_2m")) + "\t" + o.getInt("weather_code") + "\t" + o.getInt("is_day");
    }

    /** A song's words with their times. {@code song}: title, artist, album, milliseconds. */
    private static String words(Context c, String song) {
        if (!c.getPackageName().endsWith("music")) return "";
        String[] p = song.split("\n", -1), own = {"", ""};
        if (p.length < 4) return "";
        if (c.checkSelfPermission(android.Manifest.permission.READ_MEDIA_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED)
            Part.each(c, android.provider.MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, new String[] {"_id", "_data"}, "title=? AND (artist=? OR ?='')", new String[] {p[0], p[1], p[1]}, null, q -> {
                own[0] = q.getString(0);
                own[1] = Part.f(q.getString(1));
            });
        return Native.words(c.getFilesDir() + "/data", c.getFilesDir() + "/config", song + "\n" + own[0] + "\n" + own[1]);
    }

    /** The next event of the coming day: {@code begin TAB title TAB id}. */
    private static String date(Context c) {
        if (c.checkSelfPermission(android.Manifest.permission.READ_CALENDAR) != android.content.pm.PackageManager.PERMISSION_GRANTED) return "";
        long now = System.currentTimeMillis();
        Uri u = android.provider.CalendarContract.Instances.CONTENT_URI.buildUpon().appendPath(String.valueOf(now)).appendPath(String.valueOf(now + 24 * 3_600_000L)).build();
        String[] out = {""};
        Part.each(c, u, new String[] {"begin", "title", "event_id"}, "visible=1 AND allDay=0 AND begin>" + (now - 600_000), null, "begin", q -> {
            if (out[0].isEmpty()) out[0] = q.getLong(0) + "\t" + Part.f(q.getString(1)) + "\t" + q.getLong(2);
        });
        return out[0];
    }

    @Override public boolean onCreate() { return true; }
    @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return null; }
    @Override public String getType(Uri u) { return null; }
    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
