package org.leafy.settings;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.HexFormat;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** New versions of LeafyAOSP: one question a week. leafyd puts them in. */
public final class Update extends JobService {
    private static final String LATEST = "https://api.github.com/repos/Yum1ou/leafy-aosp/releases/latest";
    private static final int JOB = 1;
    private static boolean busy;

    /** Once a week, not over a network that costs; it outlives a restart. */
    static void plan(Context c) {
        JobScheduler s = c.getSystemService(JobScheduler.class);
        boolean on = "true".equals(Store.read(c, "leafy.conf").getOrDefault("update.daily", "true"));
        if (!on) s.cancel(JOB);
        else if (s.getPendingJob(JOB) == null || s.getPendingJob(JOB).getIntervalMillis() < 7 * 24 * 3600_000L) s.schedule(new JobInfo.Builder(JOB, new ComponentName(c, Update.class)).setPeriodic(7 * 24 * 3600_000L).setRequiresCharging(true).setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED).setPersisted(true).build());
    }

    @Override public boolean onStartJob(JobParameters p) {
        new Thread(() -> {
            look(this, true);
            jobFinished(p, false);
        }).start();
        return true;
    }

    @Override public boolean onStopJob(JobParameters p) { return false; }

    /** {@code look}, {@code get} or {@code lineage}; what became of it is in the file {@code update}. */
    static void act(Context c, String what) {
        if (what.equals("lineage")) {
            Intent i = new Intent("android.settings.SYSTEM_UPDATE_SETTINGS").putExtra("org.leafy.android", true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            try { c.startActivity(i); } catch (RuntimeException e) { android.util.Log.w("leafy", e); }
            return;
        }
        synchronized (Update.class) {
            if (busy) return;
            busy = true;
        }
        new Thread(() -> {
            try {
                if (what.equals("get")) get(c); else look(c, false);
            } finally {
                synchronized (Update.class) { busy = false; }
            }
        }).start();
    }

    private static void tell(Context c, String state, String version, String about, String more) {
        File f = new File(c.getFilesDir(), "update"), part = new File(c.getFilesDir(), "update.new");
        try {
            Files.writeString(part.toPath(), "state = " + state + "\nversion = " + version + "\nabout = " + about.replaceAll("\\s+", " ") + "\nmore = " + more.replaceAll("\\s+", " ") + "\n");
            Files.move(part.toPath(), f.toPath(), StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            android.util.Log.w("leafy", e);
        }
    }

    private static HttpURLConnection dial(String url) throws IOException {
        HttpURLConnection u = (HttpURLConnection) URI.create(url).toURL().openConnection();
        u.setConnectTimeout(15000);
        u.setReadTimeout(30000);
        u.setRequestProperty("User-Agent", "leafy-app");
        return u;
    }

    private static String here(Context c) {
        try { return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName; } catch (android.content.pm.PackageManager.NameNotFoundException e) { return "0"; }
    }

    /** 0.10 is later than 0.9. */
    static boolean later(String now, String old) {
        String[] a = now.split("\\D+"), b = old.split("\\D+");
        for (int i = 0; i < Math.max(a.length, b.length); i++) {
            int x = i < a.length && !a[i].isEmpty() ? Integer.parseInt(a[i]) : 0, y = i < b.length && !b[i].isEmpty() ? Integer.parseInt(b[i]) : 0;
            if (x != y) return x > y;
        }
        return false;
    }

    /** The release and its zip, when it is later than what is here. */
    private static JSONObject[] newest(Context c) throws Exception {
        HttpURLConnection u = dial(LATEST);
        int code = u.getResponseCode();
        if (code == 404) return null;
        if (code != 200) throw new IOException("GitHub: " + code);
        JSONObject r;
        try (InputStream in = u.getInputStream()) { r = new JSONObject(new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8)); }
        if (!later(r.getString("tag_name").replaceFirst("^[vV]", ""), here(c))) return null;
        JSONArray all = r.getJSONArray("assets");
        for (int i = 0; i < all.length(); i++) {
            JSONObject a = all.getJSONObject(i);
            if (a.getString("name").matches("LeafyAOSP-.*\\.zip") && a.optString("digest").matches("sha256:[0-9a-f]{64}") && a.getString("browser_download_url").startsWith("https://")) return new JSONObject[] {r, a};
        }
        return null;
    }

    private static void look(Context c, boolean quiet) {
        String told = Store.read(c, "update").getOrDefault("version", "");
        if (!quiet) tell(c, "looks", told, "", "");
        try {
            JSONObject[] n = newest(c);
            if (n == null) {
                tell(c, "fresh", "", "", "");
                return;
            }
            String v = n[0].getString("tag_name").replaceFirst("^[vV]", ""), about = n[0].optString("name");
            tell(c, "found", v, about, String.valueOf(n[1].optLong("size")));
            // Each is told about once.
            if (quiet && !v.equals(told)) say(c, v, about);
        } catch (Exception e) {
            android.util.Log.w("leafy", "update: " + e);
            if (!quiet) tell(c, "failed", "", "", String.valueOf(e.getMessage()));
        }
    }

    private static void say(Context c, String v, String about) {
        boolean pl = Locale.getDefault().getLanguage().equals("pl");
        NotificationManager m = c.getSystemService(NotificationManager.class);
        m.createNotificationChannel(new NotificationChannel("update", pl ? "Aktualizacje" : "Updates", NotificationManager.IMPORTANCE_DEFAULT));
        PendingIntent open = PendingIntent.getActivity(c, 0, new Intent().setClassName(c, "org.leafy.settings.Updates"), PendingIntent.FLAG_IMMUTABLE);
        m.notify(1, new Notification.Builder(c, "update").setSmallIcon(c.getResources().getIdentifier("tile_updates", "drawable", c.getPackageName()))
            .setContentTitle((pl ? "Nowa wersja LeafyAOSP: " : "New version of LeafyAOSP: ") + v).setContentText(about).setContentIntent(open).setAutoCancel(true)
            .addAction(new Notification.Action.Builder(null, pl ? "Aktualizuj" : "Update", open).build()).build());
    }

    private static void get(Context c) {
        String v = "", about = "";
        File zip = new File(c.getFilesDir(), "update.zip");
        try {
            JSONObject[] n = newest(c);
            if (n == null) {
                tell(c, "fresh", "", "", "");
                return;
            }
            v = n[0].getString("tag_name").replaceFirst("^[vV]", "");
            about = n[0].optString("name");
            long size = Math.max(1, n[1].optLong("size"));
            String hash = n[1].getString("digest").substring(7);
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            tell(c, "loads", v, about, "0");
            try (InputStream in = dial(n[1].getString("browser_download_url")).getInputStream(); OutputStream out = new FileOutputStream(zip)) {
                byte[] b = new byte[1 << 16];
                long at = 0, said = 0;
                for (int k; (k = in.read(b)) > 0; ) {
                    out.write(b, 0, k);
                    sha.update(b, 0, k);
                    at += k;
                    if (at - said > size / 50) {
                        said = at;
                        tell(c, "loads", v, about, String.valueOf(at * 100 / size));
                    }
                }
            }
            if (!HexFormat.of().formatHex(sha.digest()).equals(hash)) throw new IOException("SHA-256");
            tell(c, "installs", v, about, "");
            File part = new File(c.getFilesDir(), "do.new");
            Files.writeString(part.toPath(), "update " + hash);
            Files.move(part.toPath(), new File(c.getFilesDir(), "do").toPath(), StandardCopyOption.REPLACE_EXISTING);
        } catch (Exception e) {
            android.util.Log.w("leafy", "update: " + e);
            zip.delete();
            tell(c, "failed", v, about, String.valueOf(e.getMessage()));
        }
    }
}
