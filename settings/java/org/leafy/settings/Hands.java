package org.leafy.settings;

import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

/** What the settings pages ask of Android (called by name from MainActivity). */
public final class Hands {
    /** A value was written: whoever watches reads it now. */
    public static void changed(Context c) {
        c.getContentResolver().notifyChange(Store.URI, null);
        new Thread(() -> { Wall.sync(c.getApplicationContext()); Update.plan(c.getApplicationContext()); }).start();
    }

    /** Which film is the wallpaper. */
    public static void boot(Context c) { c.startActivity(new android.content.Intent(c, Pick.class).putExtra("boot", true).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)); }
    public static void film(Context c) { c.startActivity(new android.content.Intent(c, Pick.class).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)); }

    private static android.graphics.Bitmap under;
    private static String underOf = "";

    /** {@code style width height} → a PNG. */
    public static synchronized byte[] clock(Context c, String what) throws Exception {
        String[] p = what.split(" ");
        int w = Integer.parseInt(p[1]), h = Integer.parseInt(p[2]);
        var m = c.getSystemService(android.app.WallpaperManager.class);
        int which = m.getWallpaperId(android.app.WallpaperManager.FLAG_LOCK) >= 0 ? android.app.WallpaperManager.FLAG_LOCK : android.app.WallpaperManager.FLAG_SYSTEM;
        String now = which + " " + m.getWallpaperId(which) + " " + w + " " + h;
        if (!now.equals(underOf)) {
            under = Ground.wallpaper(c, w, h, which);
            underOf = now;
        }
        var b = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888);
        var to = new android.graphics.Canvas(b);
        if (p.length < 4) to.drawBitmap(under, (w - under.getWidth()) / 2f, (h - under.getHeight()) / 2f, null);
        if (p[0].equals("none")) {
            var alone = new java.io.ByteArrayOutputStream();
            b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 92, alone);
            return alone.toByteArray();
        }
        var hint = m.getWallpaperColors(which);
        boolean dark = hint != null && (hint.getColorHints() & android.app.WallpaperColors.HINT_SUPPORTS_DARK_TEXT) != 0;
        var at = new android.graphics.Rect(w / 10, h / 10, w - w / 10, h * 6 / 10);
        if (p.length > 7) at.set(Integer.parseInt(p[4]), Integer.parseInt(p[5]), Integer.parseInt(p[6]), Integer.parseInt(p[7]));
        if (p[0].startsWith("phone")) {
            // Android's own: hours over minutes in one colour.
            var paint = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
            paint.setTypeface(android.graphics.Typeface.create(android.graphics.Typeface.SANS_SERIF, 400, false));
            paint.setColor(c.getColor(dark ? android.R.color.system_accent1_600 : android.R.color.system_accent1_100));
            paint.setTextAlign(android.graphics.Paint.Align.CENTER);
            paint.setTextSize(h * .27f);
            var t = java.time.LocalTime.now();
            to.drawText(String.format("%02d", t.getHour()), w / 2f, h * .33f, paint);
            to.drawText(String.format("%02d", t.getMinute()), w / 2f, h * .56f, paint);
        } else {
            var f = new org.leafy.hooks.Face();
            f.put(c, p[0], at, new android.graphics.Matrix(), 1, dark, true);
            java.util.Map<String, String> set = Wall.settings(c);
            if ("true".equals(set.get("lock.clock_glass"))) {
                File g = Ground.file(c, set, which);
                if (g != null) f.glass(android.graphics.BitmapFactory.decodeFile(g.getPath()), w, h, 1 - Math.max(.3f, Float.parseFloat(set.get("glass.panel_opacity"))));
            }
            f.draw(to);
        }
        var out = new java.io.ByteArrayOutputStream();
        b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    /** The lock screen's clock alone: {@code face, w, h, on something light}. */
    static byte[] face(Context c, java.util.List<String> p) {
        String style = Wall.settings(c).getOrDefault("lock.clock", "phone");
        int w = Integer.parseInt(p.get(1)), h = Integer.parseInt(p.get(2));
        if (style.startsWith("phone") || w < 8 || h < 8) return null;
        var b = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888);
        var f = new org.leafy.hooks.Face();
        boolean tall = h > w * .7f;
        var at = tall ? new android.graphics.Rect(0, 0, w, h) : new android.graphics.Rect(0, 0, w, h);
        f.put(c, style, at, new android.graphics.Matrix(), 1, p.get(3).equals("1"), tall);
        f.draw(new android.graphics.Canvas(b));
        // Small ones stand on the left there; here in the middle.
        int from = w, to = -1;
        int[] row = new int[w];
        for (int y = 0; y < h; y++) {
            b.getPixels(row, 0, w, 0, y, w, 1);
            for (int x = 0; x < from; x++) if (row[x] >>> 24 > 8) from = x;
            for (int x = w - 1; x > to; x--) if (row[x] >>> 24 > 8) to = x;
        }
        if (to >= from) {
            var mid = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888);
            new android.graphics.Canvas(mid).drawBitmap(b, (w - from - to) / 2f, 0, null);
            b = mid;
        }
        var out = new java.io.ByteArrayOutputStream();
        b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    public static void update(Context c, String what) { Update.act(c, what); }

    /** The phone's own picker, without asking which. */
    public static void wallpaper(Context c) {
        var i = new android.content.Intent(android.content.Intent.ACTION_SET_WALLPAPER).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        for (var r : c.getPackageManager().queryIntentActivities(i, 0)) {
            String p = r.activityInfo.packageName;
            if (p.contains("wallpaper") && !p.contains("live")) i.setClassName(p, r.activityInfo.name);
        }
        try {
            c.startActivity(i);
        } catch (android.content.ActivityNotFoundException e) {
            android.util.Log.w("leafy", e);
        }
    }

    /** The app when it is here, else its page in the store. */
    public static void shop(Context c, String id) {
        var i = c.getPackageManager().getLaunchIntentForPackage(id);
        if (i == null) i = new android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse("market://details?id=" + id)).setPackage("org.leafy.store");
        try {
            c.startActivity(i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (android.content.ActivityNotFoundException e) {
            android.util.Log.w("leafy", e);
        }
    }

    /** {@code key<TAB>pin} */
    public static void secret(Context c, String text) {
        int i = text.indexOf('\t');
        new Thread(() -> {
            Store.secret(c, text.substring(0, i), text.substring(i + 1));
            changed(c);
        }).start();
    }

    /** A module's own page: that of its icon, else the one it has only for Xposed's managers. */
    public static void openModule(Context c, String id) {
        var pm = c.getPackageManager();
        var i = pm.getLaunchIntentForPackage(id);
        if (i == null) for (var r : pm.queryIntentActivities(own(id), 0)) i = own(id).setClassName(id, r.activityInfo.name);
        if (i != null) c.startActivity(i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private static android.content.Intent own(String id) { return new android.content.Intent(android.content.Intent.ACTION_MAIN).addCategory("de.robv.android.xposed.category.MODULE_SETTINGS").setPackage(id); }

    public static void uninstall(Context c, String id) {
        c.startActivity(new android.content.Intent(android.content.Intent.ACTION_DELETE, android.net.Uri.parse("package:" + id)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    /** A zip with a module for root. */
    public static void module(Context c) { c.startActivity(new android.content.Intent(c, Pick.class).putExtra("module", true).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)); }

    private static void write(Context c, String name, CharSequence text) throws IOException {
        File f = new File(c.getFilesDir(), name + ".tsv"), part = new File(c.getFilesDir(), name + ".new");
        Files.write(part.toPath(), text.toString().getBytes(StandardCharsets.UTF_8));
        Files.move(part.toPath(), f.toPath(), StandardCopyOption.ATOMIC_MOVE);
    }

    /** What a module says of itself: name, about, version, the apps it is for, whether it has an icon, a page. */
    private static String said(PackageManager pm, ApplicationInfo a) {
        String about = "", scope = "", version = "";
        try (var z = new java.util.zip.ZipFile(a.sourceDir)) {
            var e = z.getEntry("META-INF/xposed/scope.list");
            if (e != null) scope = new String(z.getInputStream(e).readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            android.util.Log.w("leafy", e);
        }
        try {
            var res = pm.getResourcesForApplication(a);
            if (a.metaData != null) {
                Object d = a.metaData.get("xposeddescription"), l = a.metaData.get("xposedscope");
                about = d instanceof Integer n ? res.getString(n) : d == null ? "" : d.toString();
                if (scope.isEmpty()) scope = l instanceof Integer n ? String.join(" ", res.getStringArray(n)) : l == null ? "" : l.toString().replace(';', ' ');
            }
            version = String.valueOf(pm.getPackageInfo(a.packageName, 0).versionName);
        } catch (PackageManager.NameNotFoundException | android.content.res.Resources.NotFoundException e) {
            android.util.Log.w("leafy", e);
        }
        if (about.isEmpty() && a.loadDescription(pm) != null) about = a.loadDescription(pm).toString();
        // Older ones call the system "android"; Vector knows it as "system".
        scope = scope.replaceAll("[\\s,]+", " ").trim().replaceAll("(^| )android( |$)", "$1system$2");
        boolean icon = pm.getLaunchIntentForPackage(a.packageName) != null;
        return String.join("\t", a.packageName, a.loadLabel(pm).toString().replaceAll("[\t\n]", " "), about.replaceAll("\\s+", " ").trim(), version, scope, icon ? "1" : "0", icon || !pm.queryIntentActivities(own(a.packageName), 0).isEmpty() ? "1" : "0") + "\n";
    }

    /** Every app as {@code id<TAB>name<TAB>1 for the system's}. */
    public static void listApps(Context c) {
        new Thread(() -> {
            PackageManager pm = c.getPackageManager();
            StringBuilder s = new StringBuilder(), x = new StringBuilder();
            for (ApplicationInfo a : pm.getInstalledApplications(PackageManager.GET_META_DATA)) {
                if (org.leafy.hooks.Mods.is(a)) x.append(said(pm, a));
                String name = a.loadLabel(pm).toString().replaceAll("[\t\n]", " ");
                s.append(a.packageName).append('\t').append(name).append('\t').append((a.flags & ApplicationInfo.FLAG_SYSTEM) != 0 ? 1 : 0).append('\n');
            }
            try {
                write(c, "xposed", x);
                write(c, "apps", s);
            } catch (IOException e) {
                android.util.Log.w("leafy", e);
            }
        }).start();
    }

    private Hands() {}
}
