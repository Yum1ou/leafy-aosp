package org.leafy.app;

import android.app.AppOpsManager;
import android.app.usage.NetworkStats;
import android.app.usage.NetworkStatsManager;
import android.app.usage.StorageStats;
import android.app.usage.StorageStatsManager;
import android.app.usage.UsageStats;
import android.app.usage.UsageStatsManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.PermissionInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.net.ConnectivityManager;
import android.net.Uri;
import android.os.Bundle;
import android.os.Process;
import android.provider.Settings;
import java.io.ByteArrayOutputStream;
import java.util.Calendar;
import java.util.TreeSet;

/** Settings: what is known of one app, and the ways to the system's pages about it. */
public final class Info extends Part {
    @Override
    String start(Intent i) {
        Uri u = i.getData();
        if (Settings.ACTION_APPLICATION_DETAILS_SETTINGS.equals(i.getAction()) && u != null && "package".equals(u.getScheme()) && plain(u.getSchemeSpecificPart())) return "app:" + u.getSchemeSpecificPart();
        try {
            Bundle meta = i.getComponent() == null ? null : a.getPackageManager().getActivityInfo(i.getComponent(), PackageManager.GET_META_DATA).metaData;
            return meta == null ? null : meta.getString("page");
        } catch (PackageManager.NameNotFoundException e) {
            return null;
        }
    }

    private void go(String what) {
        Intent i = new Intent(Settings.ACTION_DEVICE_INFO_SETTINGS);
        i.putExtra("org.leafy.android", true);
        a.runOnUiThread(() -> { try { a.startActivity(i); } catch (android.content.ActivityNotFoundException e) { android.util.Log.w("leafy", "go", e); } });
    }

    private static String prop(String name) {
        try { return (String) Class.forName("android.os.SystemProperties").getMethod("get", String.class).invoke(null, name); } catch (ReflectiveOperationException e) { return ""; }
    }

    private static String line(String file) {
        try (var r = new java.io.BufferedReader(new java.io.FileReader(file))) { String l = r.readLine(); return l == null ? "" : l.trim(); } catch (java.io.IOException e) { return ""; }
    }

    /** What the phone is made of and how it is. */
    private String phone() throws Exception {
        StringBuilder b = new StringBuilder();
        String own = Settings.Global.getString(a.getContentResolver(), Settings.Global.DEVICE_NAME), maker = android.os.Build.MANUFACTURER;
        put(b, "name", own == null || own.isEmpty() ? android.os.Build.MODEL : own);
        put(b, "maker", maker.isEmpty() ? "" : maker.substring(0, 1).toUpperCase() + maker.substring(1));
        put(b, "model", android.os.Build.MODEL.equals(android.os.Build.DEVICE) ? android.os.Build.MODEL : android.os.Build.MODEL + " · " + android.os.Build.DEVICE);
        put(b, "android", android.os.Build.VERSION.RELEASE);
        put(b, "build", android.os.Build.DISPLAY);
        String lineage = prop("ro.lineage.version");
        put(b, "rom", lineage.isEmpty() ? "" : "LineageOS " + lineage);
        try {
            put(b, "patch", java.time.LocalDate.parse(android.os.Build.VERSION.SECURITY_PATCH).format(java.time.format.DateTimeFormatter.ofLocalizedDate(java.time.format.FormatStyle.MEDIUM)));
        } catch (java.time.DateTimeException e) {
            put(b, "patch", android.os.Build.VERSION.SECURITY_PATCH);
        }
        put(b, "kernel", System.getProperty("os.version"));
        put(b, "radio", android.os.Build.getRadioVersion() == null ? "" : android.os.Build.getRadioVersion().split(",")[0]);
        long up = android.os.SystemClock.elapsedRealtime() / 60000;
        put(b, "up", (up >= 1440 ? up / 1440 + " d " : "") + (up >= 60 ? up / 60 % 24 + " h " : "") + up % 60 + " min");

        String soc = android.os.Build.SOC_MODEL, by = android.os.Build.SOC_MANUFACTURER;
        put(b, "soc", soc.equals(android.os.Build.UNKNOWN) ? android.os.Build.HARDWARE : (by.equals(android.os.Build.UNKNOWN) || soc.startsWith(by) ? "" : (by.equals("QTI") ? "Qualcomm" : by) + " ") + soc);
        int cores = Runtime.getRuntime().availableProcessors();
        long fast = 0;
        for (int i = 0; i < cores; i++) try { fast = Math.max(fast, Long.parseLong(line("/sys/devices/system/cpu/cpu" + i + "/cpufreq/cpuinfo_max_freq"))); } catch (NumberFormatException e) { /* Not told. */ }
        put(b, "cores", say(cores + " cores", cores + (cores % 10 >= 2 && cores % 10 <= 4 && cores / 10 != 1 ? " rdzenie" : " rdzeni")) + (fast > 100_000 ? String.format(" · %.1f GHz", fast / 1e6) : ""));

        var memory = new android.app.ActivityManager.MemoryInfo();
        a.getSystemService(android.app.ActivityManager.class).getMemoryInfo(memory);
        long ram = Math.max(memory.totalMem, memory.advertisedMem);
        put(b, "ram", ram);
        put(b, "ram_used", memory.totalMem - memory.availMem);
        StorageStatsManager store = a.getSystemService(StorageStatsManager.class);
        long total = store.getTotalBytes(android.os.storage.StorageManager.UUID_DEFAULT);
        put(b, "total", total);
        put(b, "used", total - store.getFreeBytes(android.os.storage.StorageManager.UUID_DEFAULT));

        Intent battery = a.registerReceiver(null, new android.content.IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (battery != null) {
            put(b, "level", battery.getIntExtra(android.os.BatteryManager.EXTRA_LEVEL, 0));
            put(b, "cycles", Math.max(0, battery.getIntExtra(android.os.BatteryManager.EXTRA_CYCLE_COUNT, 0)));
        }
        long held = capacity(a);
        put(b, "capacity", held);
        // leafyd reads what only root may: how much a full charge still holds.
        String told = "";
        try { told = java.nio.file.Files.readString(new java.io.File(a.getFilesDir(), "battery").toPath()).trim(); } catch (java.io.IOException e) { /* Not told by this phone. */ }
        String health = health(a, told, held);
        put(b, "health", health.replace("~", ""));
        put(b, "health_guess", health.startsWith("~") ? "1" : "");

        var screen = a.getSystemService(android.hardware.display.DisplayManager.class).getDisplay(android.view.Display.DEFAULT_DISPLAY);
        float best = 0;
        int w = 0, h = 0;
        for (var m : screen.getSupportedModes()) { best = Math.max(best, m.getRefreshRate()); if (m.getPhysicalWidth() >= w) { w = m.getPhysicalWidth(); h = m.getPhysicalHeight(); } }
        put(b, "screen", Math.round(best) + " Hz");
        put(b, "screen_more", w + " × " + h);
        return b.toString();
    }

    /** What a new battery of this phone holds, in mAh; 0: nobody knows. */
    public static long capacity(android.content.Context c) {
        try {
            Class<?> p = Class.forName("com.android.internal.os.PowerProfile");
            return Math.round((double) p.getMethod("getBatteryCapacity").invoke(p.getConstructor(android.content.Context.class).newInstance(c)));
        } catch (ReflectiveOperationException e) {
            android.util.Log.w("leafy", "battery", e);
            return 0;
        }
    }

    /** Per cent of what it held when new; "~94" when worked out from the charge in it now, nothing when that cannot be done. */
    public static String health(android.content.Context c, String told, long held) {
        if (told.matches("[0-9]{1,3}")) return told;
        var of = c.getSystemService(android.os.BatteryManager.class);
        int now = of.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CHARGE_COUNTER), level = of.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CAPACITY);
        // µAh over mAh. Near empty a small mistake grows too much.
        long k = held > 100 && level >= 60 && now > 0 ? Math.round(now * 10.0 / level / held) : 0;
        return k >= 40 && k <= 115 ? "~" + Math.min(100, k) : "";
    }

    private static boolean plain(String id) { return id != null && id.matches("[A-Za-z0-9_.]{1,200}"); }

    private static void put(StringBuilder b, String key, Object v) { b.append(key).append('\t').append(f(String.valueOf(v))).append('\n'); }

    @Override
    String ask(String verb, String arg) throws Exception {
        if (verb.equals("walls")) {
            String[] q = arg.split(" ", 2);
            return (String) Class.forName("org.leafy.settings.Walls").getMethod("ask", android.content.Context.class, String.class, String.class).invoke(null, a.getApplicationContext(), q[0], q[1]);
        }
        if (verb.equals("phone")) return phone();
        if (verb.equals("phonego")) { go(arg); return ""; }
        if (verb.equals("app")) return plain(arg) ? tell(arg) : "";
        String[] w = arg.split(" ");
        if (!verb.equals("go") || w.length != 2 || !plain(w[1])) return "";
        Uri u = Uri.parse("package:" + w[1]);
        Intent i = switch (w[0]) {
            case "open" -> a.getPackageManager().getLaunchIntentForPackage(w[1]);
            case "uninstall" -> new Intent(Intent.ACTION_DELETE, u);
            case "notes" -> new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, w[1]);
            case "links" -> new Intent(Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS, u);
            case "battery" -> new Intent("android.settings.VIEW_ADVANCED_POWER_USAGE_DETAIL", u);
            case "android" -> new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, u).putExtra("org.leafy.android", true);
            default -> null;
        };
        if (i != null) a.runOnUiThread(() -> {
            try {
                a.startActivity(i);
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", "go", e);
            }
        });
        return "";
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        // A clock of the lock screen on the wallpaper of now; the hook that draws it there draws it here.
        if (verb.equals("clock")) return (byte[]) Class.forName("org.leafy.settings.Hands").getMethod("clock", android.content.Context.class, String.class).invoke(null, a.getApplicationContext(), arg);
        if (verb.equals("wallpic")) return (byte[]) Class.forName("org.leafy.settings.Walls").getMethod("picture", android.content.Context.class, String.class).invoke(null, a.getApplicationContext(), arg);
        if (!verb.equals("icon") || !plain(arg)) return null;
        Drawable d = a.getPackageManager().getApplicationIcon(arg);
        int px = Math.round(72 * a.getResources().getDisplayMetrics().density);
        Bitmap b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888);
        d.setBounds(0, 0, px, px);
        d.draw(new Canvas(b));
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        b.compress(Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    private String tell(String id) throws Exception {
        PackageManager pm = a.getPackageManager();
        StringBuilder b = new StringBuilder();
        PackageInfo p;
        try {
            p = pm.getPackageInfo(id, PackageManager.GET_PERMISSIONS);
        } catch (PackageManager.NameNotFoundException e) {
            try {
                pm.getApplicationInfo(id, PackageManager.MATCH_UNINSTALLED_PACKAGES);
                return "gone\t1\nback\t1\n";
            } catch (PackageManager.NameNotFoundException f) {
                return "gone\t1\n";
            }
        }
        ApplicationInfo ai = p.applicationInfo;
        put(b, "name", ai.loadLabel(pm));
        put(b, "version", p.versionName == null ? "" : p.versionName);
        put(b, "system", (ai.flags & ApplicationInfo.FLAG_SYSTEM) != 0 ? 1 : 0);
        put(b, "off", ai.enabled ? 0 : 1);
        put(b, "stopped", (ai.flags & ApplicationInfo.FLAG_STOPPED) != 0 ? 1 : 0);
        put(b, "opens", pm.getLaunchIntentForPackage(id) != null ? 1 : 0);
        // Whatever has an icon may go, but for the two that bring the rest back.
        put(b, "leaves", pm.getLaunchIntentForPackage(id) != null && !id.equals("com.android.settings") && !id.equals("org.leafy.settings") && !id.equals("org.leafy.store") ? 1 : 0);
        // Without these there is no way back.
        put(b, "keep", java.util.Set.of("android", "com.android.settings", "com.android.systemui", "org.leafy.settings", "org.leafy.store").contains(id) ? 1 : 0);
        put(b, "sdk", ai.targetSdkVersion);
        put(b, "since", android.text.format.DateFormat.getMediumDateFormat(a).format(p.lastUpdateTime));
        TreeSet<String> given = new TreeSet<>();
        for (int i = 0; p.requestedPermissions != null && i < p.requestedPermissions.length; i++) {
            if ((p.requestedPermissionsFlags[i] & PackageInfo.REQUESTED_PERMISSION_GRANTED) == 0) continue;
            String group = group(p.requestedPermissions[i]);
            try {
                if (group != null && pm.getPermissionInfo(p.requestedPermissions[i], 0).getProtection() == PermissionInfo.PROTECTION_DANGEROUS) given.add(pm.getPermissionGroupInfo("android.permission-group." + group, 0).loadLabel(pm).toString());
            } catch (PackageManager.NameNotFoundException e) {
                // A permission of an app that is not here.
            }
        }
        put(b, "perms", String.join(", ", given));
        try {
            String from = pm.getInstallSourceInfo(id).getInstallingPackageName();
            if (from != null) put(b, "from", pm.getApplicationInfo(from, 0).loadLabel(pm));
        } catch (PackageManager.NameNotFoundException e) {
            // The one that installed it is gone.
        }
        AppOpsManager ops = a.getSystemService(AppOpsManager.class);
        if (ops.unsafeCheckOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), a.getPackageName()) != AppOpsManager.MODE_ALLOWED) return b.toString();
        put(b, "counts", 1);
        try {
            StorageStats s = a.getSystemService(StorageStatsManager.class).queryStatsForPackage(ai.storageUuid, id, Process.myUserHandle());
            put(b, "app", s.getAppBytes());
            put(b, "data", Math.max(0, s.getDataBytes() - s.getCacheBytes()));
            put(b, "cache", s.getCacheBytes());
        } catch (RuntimeException | java.io.IOException e) {
            android.util.Log.w("leafy", "size", e);
        }
        Calendar day = Calendar.getInstance();
        for (int f : new int[] {Calendar.HOUR_OF_DAY, Calendar.MINUTE, Calendar.SECOND, Calendar.MILLISECOND}) day.set(f, 0);
        long now = System.currentTimeMillis(), from = day.getTimeInMillis();
        UsageStats u = a.getSystemService(UsageStatsManager.class).queryAndAggregateUsageStats(from, now).get(id);
        put(b, "today", u == null || u.getLastTimeUsed() < from ? 0 : u.getTotalTimeInForeground());
        day.set(Calendar.DAY_OF_MONTH, 1);
        long sent = 0;
        try (NetworkStats n = a.getSystemService(NetworkStatsManager.class).queryDetailsForUid(ConnectivityManager.TYPE_MOBILE, null, day.getTimeInMillis(), now, ai.uid)) {
            NetworkStats.Bucket c = new NetworkStats.Bucket();
            while (n.hasNextBucket()) {
                n.getNextBucket(c);
                sent += c.getRxBytes() + c.getTxBytes();
            }
        } catch (RuntimeException e) {
            android.util.Log.w("leafy", "data", e);
        }
        put(b, "mobile", sent);
        return b.toString();
    }

    /** Android no longer says which group a permission is in. */
    private static String group(String p) {
        String n = p.substring(p.lastIndexOf('.') + 1);
        if (!p.startsWith("android.permission.")) return null;
        return switch (n) {
            case "CAMERA" -> "CAMERA";
            case "RECORD_AUDIO" -> "MICROPHONE";
            case "ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION" -> "LOCATION";
            case "READ_CONTACTS", "WRITE_CONTACTS", "GET_ACCOUNTS" -> "CONTACTS";
            case "READ_CALENDAR", "WRITE_CALENDAR" -> "CALENDAR";
            case "READ_CALL_LOG", "WRITE_CALL_LOG" -> "CALL_LOG";
            case "CALL_PHONE", "READ_PHONE_STATE", "READ_PHONE_NUMBERS", "ANSWER_PHONE_CALLS" -> "PHONE";
            case "SEND_SMS", "READ_SMS", "RECEIVE_SMS", "RECEIVE_MMS" -> "SMS";
            case "BODY_SENSORS" -> "SENSORS";
            case "ACTIVITY_RECOGNITION" -> "ACTIVITY_RECOGNITION";
            case "BLUETOOTH_CONNECT", "BLUETOOTH_SCAN", "NEARBY_WIFI_DEVICES" -> "NEARBY_DEVICES";
            case "POST_NOTIFICATIONS" -> "NOTIFICATIONS";
            case "READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO" -> "READ_MEDIA_VISUAL";
            case "READ_MEDIA_AUDIO" -> "READ_MEDIA_AURAL";
            default -> null;
        };
    }
}
