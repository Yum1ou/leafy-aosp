package org.leafy.app;

import android.app.ActivityOptions;
import android.app.WallpaperColors;
import android.app.WallpaperManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ApplicationInfo;
import android.content.pm.LauncherActivityInfo;
import android.content.pm.LauncherApps;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Process;
import android.os.UserHandle;
import android.provider.MediaStore;
import android.provider.Settings;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import java.nio.ByteBuffer;
import java.util.List;

/** The home screen: MainActivity's surface over a sharp wallpaper, and what a launcher asks of Android. */
public final class Home extends MainActivity {
    private LauncherApps launcher;
    private boolean glass;
    private float blur;
    private final LauncherApps.Callback watch = new LauncherApps.Callback() {
        @Override public void onPackageRemoved(String p, UserHandle u) { news("apps"); }
        @Override public void onPackageAdded(String p, UserHandle u) { news("apps"); }
        @Override public void onPackageChanged(String p, UserHandle u) { news("apps"); }
        @Override public void onPackagesAvailable(String[] p, UserHandle u, boolean r) { news("apps"); }
        @Override public void onPackagesUnavailable(String[] p, UserHandle u, boolean r) { news("apps"); }
    };

    private static java.lang.ref.WeakReference<Home> me = new java.lang.ref.WeakReference<>(null);
    static void pinned(String id) {
        Home h = me.get();
        if (h != null) { h.news("apps"); h.news("pin " + id); }
    }

    /** The shortcuts apps have put on the home screen (pages, chats, games of an emulator). */
    private List<android.content.pm.ShortcutInfo> pins(String of) {
        try {
            LauncherApps.ShortcutQuery q = new LauncherApps.ShortcutQuery().setQueryFlags(LauncherApps.ShortcutQuery.FLAG_MATCH_PINNED);
            if (of != null) q.setPackage(of);
            List<android.content.pm.ShortcutInfo> l = launcher.hasShortcutHostPermission() ? launcher.getShortcuts(q, Process.myUserHandle()) : null;
            return l == null ? List.of() : l;
        } catch (RuntimeException e) {
            return List.of();
        }
    }

    /** Its name without what our lists are cut at. */
    static String key(android.content.pm.ShortcutInfo s) { return s.getId().replaceAll("[ \t\n]", "\u00a0"); }

    private android.content.pm.ShortcutInfo pin(String id) {
        for (android.content.pm.ShortcutInfo s : pins(id.substring(4, id.indexOf('/')))) if (id.endsWith("/" + key(s))) return s;
        return null;
    }

    void news(String what) { if (app != 0) Native.file(app, what); }

    @Override
    protected void onCreate(Bundle state) {
        launcher = getSystemService(LauncherApps.class);
        super.onCreate(state);
        me = new java.lang.ref.WeakReference<>(this);
        guests = new Guests(this);
        Bundle first = Look.settings(this);
        modules = first.getString("root.icons", "");
        behind(first);
        ((android.view.ViewGroup) pane.getParent()).addView(guests);
        launcher.registerCallback(watch);
        getContentResolver().registerContentObserver(Uri.parse("content://org.leafy.settings"), true, new android.database.ContentObserver(new android.os.Handler(getMainLooper())) {
            @Override public void onChange(boolean self) {
                // Also what Look does not write (the icons) has to be seen.
                Bundle set = Look.settings(Home.this);
                Look.write(Home.this, set, config);
                again();
                behind(set);
                // Icons of modules come and go with a setting.
                String now = set.getString("root.icons", "");
                if (!now.equals(modules)) { modules = now; news("apps"); }
            }
        });
    }

    private String modules = "";

    private void again() {
        config.setLastModified(System.currentTimeMillis());
        if (app != 0) Native.look(app);
    }

    private final java.util.concurrent.ExecutorService fetch = java.util.concurrent.Executors.newSingleThreadExecutor();
    private String behind = "";

    /** The blurred wallpaper for widgets and the dock, when it is another one. */
    private void behind(Bundle set) {
        String now = set.getString("glass.ground", "");
        if (now.equals(behind)) return;
        behind = now;
        fetch.execute(() -> {
            Look.ground(this, set);
            runOnUiThread(this::again);
        });
    }

    private Guests guests;
    /** Leafy's moving wallpaper spares its strength behind an app. */
    @Override
    public void onWindowFocusChanged(boolean on) {
        super.onWindowFocusChanged(on);
        if (on) try {
            getSystemService(android.app.WallpaperManager.class).sendWallpaperCommand(getWindow().getDecorView().getWindowToken(), "org.leafy.home", 0, 0, 0, null);
        } catch (RuntimeException e) {
            // Only slower or faster, then.
        }
    }

    /** The lock screen's clock; nothing: the widget keeps its own. */
    byte[] face(String what) {
        if ("false".equals(Look.settings(this).getString("home.clock_lock"))) return null;
        try (java.io.InputStream in = getContentResolver().openInputStream(Uri.parse("content://org.leafy.settings/face/" + what))) {
            return in.readAllBytes();
        } catch (java.io.IOException | RuntimeException e) {
            return null;
        }
    }

    private boolean clock, front, told;

    /** SystemUI hides its own clock while a larger one is on the screen. */
    private void tellClock() {
        boolean now = clock && front;
        if (now == told) return;
        told = now;
        sendBroadcast(new Intent("org.leafy.home.CLOCK").setPackage("com.android.systemui").putExtra("seen", now).addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY));
    }


    void clockSeen(boolean on) { runOnUiThread(() -> { clock = on; tellClock(); }); }

    /** An empty place tapped twice. */
    void sleep() {
        if ("true".equals(Look.settings(this).getString("home.sleep"))) sendBroadcast(new Intent("org.leafy.home.SLEEP").setPackage("com.android.systemui").addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY));
    }

    @Override protected void onResume() {
        super.onResume();
        front = true;
        told = false;
        tellClock();
    }

    @Override protected void onPause() {
        front = false;
        tellClock();
        // Android's bars may have started anew since.
        tellSpots();
        super.onPause();
    }

    private long started;
    private volatile String spots = "";

    /** Where the icons are now: {@code id<TAB>x<TAB>y<TAB>w<TAB>h} in lines. */
    void spots(String all) {
        spots = all;
        tellSpots();
    }

    private void tellSpots() {
        if (!spots.isEmpty()) for (String to : new String[] {"com.android.systemui", "com.android.launcher3"}) sendBroadcast(new Intent("org.leafy.home.SPOTS").setPackage(to).putExtra("spots", spots).addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY));
    }

    /** Android's gesture asks where the window it lets go should land. */
    private void land(Intent i) {
        android.os.Bundle b = i.getBundleExtra("gesture_nav_contract_v1");
        if (b == null) return;
        ComponentName app = b.getParcelable(Intent.EXTRA_COMPONENT_NAME, ComponentName.class);
        android.os.Message back = b.getParcelable("android.intent.extra.REMOTE_CALLBACK", android.os.Message.class);
        if (app == null || back == null || back.replyTo == null) return;
        String best = null;
        for (String l : spots.split("\n")) {
            if (l.startsWith(app.flattenToString() + "\t")) { best = l; break; }
            if (best == null && l.startsWith(app.getPackageName() + "/")) best = l;
        }
        if (best == null) return;
        String[] w = best.split("\t");
        float x = Float.parseFloat(w[1]), y = Float.parseFloat(w[2]);
        android.os.Bundle say = new android.os.Bundle();
        say.putParcelable("gesture_nav_contract_icon_position", new android.graphics.RectF(x, y, x + Float.parseFloat(w[3]), y + Float.parseFloat(w[4])));
        back.setData(say);
        try {
            back.replyTo.send(back);
        } catch (android.os.RemoteException e) {
            android.util.Log.w("leafy", e);
        }
    }

    @Override protected void onStart() { super.onStart(); started = android.os.SystemClock.uptimeMillis(); guests.listen(true); }
    @Override protected void onStop() { guests.listen(false); news("left"); super.onStop(); }

    /** The finger, the face or the PIN, then the apps that are nowhere to be seen. */
    void secret() {
        runOnUiThread(() -> {
            Runnable show = () -> {
                // Asked once is enough for the one that is opened from there.
                for (String p : Look.settings(this).getString("home.secret", "").trim().split("[ ,]+")) sendBroadcast(new Intent("org.leafy.UNLOCKED").setPackage("android").putExtra("app", p).addFlags(Intent.FLAG_RECEIVER_FOREGROUND));
                news("secret");
            };
            if (!getSystemService(android.app.KeyguardManager.class).isDeviceSecure()) { show.run(); return; }
            boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
            new android.hardware.biometrics.BiometricPrompt.Builder(this).setTitle(pl ? "Ukryte aplikacje" : "Hidden apps").setConfirmationRequired(false)
                .setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_WEAK | android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL).build()
                .authenticate(new android.os.CancellationSignal(), getMainExecutor(), new android.hardware.biometrics.BiometricPrompt.AuthenticationCallback() {
                    @Override public void onAuthenticationSucceeded(android.hardware.biometrics.BiometricPrompt.AuthenticationResult r) { show.run(); }
                });
        });
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (code == Guests.BIND || code == Guests.CONFIGURE) guests.result(code, result == RESULT_OK);
        else if (code == PHOTO && result == RESULT_OK && data != null && data.getData() != null) photo(data.getData());
        else super.onActivityResult(code, result, data);
    }

    String offers(String unused) { return guests.offers(); }
    byte[] offerPicture(String id) {
        try {
            return guests.picture(id);
        } catch (Exception e) {
            android.util.Log.w("leafy", "preview", e);
            return null;
        }
    }
    void offer(String id) { runOnUiThread(() -> guests.add(id)); }
    void widgets(String what) { runOnUiThread(() -> guests.place(what)); }
    void keepWidgets(String ids) { runOnUiThread(() -> guests.keep(ids)); }

    // Pictures of apps from elsewhere.

    private static final int PHOTO = 73;
    void askPhoto() { runOnUiThread(() -> startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE), PHOTO)); }

    private void photo(Uri u) {
        new Thread(() -> {
            try {
                Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(getContentResolver(), u), (d, i, s) -> {
                    d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
                    int m = Math.min(i.getSize().getWidth(), i.getSize().getHeight());
                    if (m > 640) d.setTargetSampleSize(m / 320);
                });
                String name = Long.toHexString(System.currentTimeMillis());
                new java.io.File(getFilesDir(), "faces").mkdirs();
                try (java.io.OutputStream o = new java.io.FileOutputStream(new java.io.File(getFilesDir(), "faces/" + name))) { b.compress(Bitmap.CompressFormat.PNG, 100, o); }
                news("photo pic:" + name);
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "picture", e);
            }
        }).start();
    }

    /** Installed icon packs: {@code package<TAB>name}. */
    String packs(String unused) {
        java.util.TreeMap<String, String> found = new java.util.TreeMap<>();
        for (String a : new String[] {"org.adw.launcher.THEMES", "com.novalauncher.THEME", "com.gau.go.launcherex.theme", "app.lawnchair.icons.THEMED_ICON"})
            for (ResolveInfo r : getPackageManager().queryIntentActivities(new Intent(a), 0)) found.put(r.activityInfo.packageName, line(r.loadLabel(getPackageManager())).replace('\t', ' '));
        StringBuilder s = new StringBuilder();
        found.forEach((p, n) -> s.append(p).append('\t').append(n).append('\n'));
        return s.toString();
    }

    /** Of the pack read last: which picture is an app's, and all of them. */
    private String packOf = "";
    private final java.util.HashMap<String, String> packFor = new java.util.HashMap<>();
    private final java.util.LinkedHashSet<String> packAll = new java.util.LinkedHashSet<>();

    private synchronized void readPack(String p) {
        if (p.equals(packOf)) return;
        packOf = p;
        packFor.clear();
        packAll.clear();
        try {
            android.content.res.Resources r = getPackageManager().getResourcesForApplication(p);
            for (String file : new String[] {"appfilter", "drawable"}) {
                int id = r.getIdentifier(file, "xml", p);
                org.xmlpull.v1.XmlPullParser x;
                if (id != 0) x = r.getXml(id);
                else {
                    x = android.util.Xml.newPullParser();
                    try {
                        x.setInput(r.getAssets().open(file + ".xml"), "utf-8");
                    } catch (java.io.IOException e) {
                        continue;
                    }
                }
                for (int e = x.getEventType(); e != org.xmlpull.v1.XmlPullParser.END_DOCUMENT; e = x.next()) {
                    if (e != org.xmlpull.v1.XmlPullParser.START_TAG || !"item".equals(x.getName())) continue;
                    String d = x.getAttributeValue(null, "drawable"), c = x.getAttributeValue(null, "component");
                    if (d == null || d.isEmpty()) continue;
                    packAll.add(d);
                    if (c != null && c.startsWith("ComponentInfo{") && c.endsWith("}")) packFor.putIfAbsent(c.substring(14, c.length() - 1), d);
                }
            }
        } catch (android.content.pm.PackageManager.NameNotFoundException | org.xmlpull.v1.XmlPullParserException | java.io.IOException | RuntimeException e) {
            android.util.Log.w("leafy", "pack", e);
        }
    }

    private synchronized String fromPack(String id) {
        ComponentName n = id.startsWith("pin:") ? null : ComponentName.unflattenFromString(id);
        return n == null ? null : packFor.get(n.getPackageName() + "/" + n.getClassName());
    }

    /** {@code package<TAB>app}: names of its pictures, the app's own first. */
    synchronized String pack(String what) {
        String[] w = what.split("\t");
        readPack(w[0]);
        String mine = fromPack(w[1]);
        StringBuilder s = new StringBuilder();
        if (mine != null) s.append(mine).append('\n');
        for (String d : packAll) if (!d.equals(mine)) s.append(d).append('\n');
        return s.toString();
    }

    private Drawable packed(String p, String name) {
        try {
            android.content.res.Resources r = getPackageManager().getResourcesForApplication(p);
            int id = r.getIdentifier(name, "drawable", p);
            if (id == 0) id = r.getIdentifier(name, "mipmap", p);
            return id == 0 ? null : r.getDrawable(id, null);
        } catch (android.content.pm.PackageManager.NameNotFoundException | RuntimeException e) {
            return null;
        }
    }

    private static byte[] raw(Bitmap b) {
        ByteBuffer out = ByteBuffer.allocate(b.getByteCount());
        b.copyPixelsToBuffer(out);
        b.recycle();
        return out.array();
    }

    @Override
    protected void onDestroy() {
        launcher.unregisterCallback(watch);
        super.onDestroy();
    }

    @Override
    protected void onNewIntent(Intent i) {
        if (i.hasCategory(Intent.CATEGORY_HOME)) {
            land(i);
            // On the way back from an app the page stays as it was left.
            if (android.os.SystemClock.uptimeMillis() - started > 700) news("home");
        }
        else if (Intent.ACTION_ALL_APPS.equals(i.getAction())) news("drawer");
    }

    @Override
    void glass() {
        Window win = getWindow();
        if (!glass) win.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        glass = true;
        win.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER);
        keepWall();
        if (blur == 0) win.clearFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
        WindowManager.LayoutParams p = win.getAttributes();
        p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        win.setAttributes(p);
        bars();
    }

    /** Icons of the bars are seen on the wallpaper, and on the glass of what covers it. */
    private void bars() {
        boolean night = (getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        boolean bright = blur > 0.5f ? !night : brightTop();
        int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        Window win = getWindow();
        win.getDecorView().post(() -> win.getInsetsController().setSystemBarsAppearance(bright ? light : 0, light));
    }

    /** Is the wallpaper bright where the status bar lies? */
    private boolean brightTop() {
        WallpaperManager m = getSystemService(WallpaperManager.class);
        int id = m.getWallpaperId(WallpaperManager.FLAG_SYSTEM);
        if (id == topOf) return top;
        boolean bright = false;
        try {
            if (m.getWallpaperInfo() == null && m.getDrawable() instanceof android.graphics.drawable.BitmapDrawable d) {
                android.graphics.Bitmap b = d.getBitmap();
                android.graphics.Bitmap strip = android.graphics.Bitmap.createBitmap(b, 0, 0, b.getWidth(), Math.max(1, b.getHeight() / 24));
                android.graphics.Bitmap few = android.graphics.Bitmap.createScaledBitmap(strip, 16, 2, true).copy(android.graphics.Bitmap.Config.ARGB_8888, false);
                float sum = 0;
                for (int i = 0; i < 32; i++) sum += few.getColor(i % 16, i / 16).luminance();
                bright = sum / 32 > 0.45f;
                topOf = id;
                return top = bright;
            }
        } catch (RuntimeException e) {
            // Not allowed to see it: Android's own guess then.
        }
        try {
            WallpaperColors c = m.getWallpaperColors(WallpaperManager.FLAG_SYSTEM);
            bright = c != null && (c.getColorHints() & (m.getWallpaperInfo() != null && m.getWallpaperInfo().getPackageName().equals("org.leafy.settings") ? 1 << 16 : WallpaperColors.HINT_SUPPORTS_DARK_TEXT)) != 0;
        } catch (RuntimeException e) {
            // White then, as on most of them.
        }
        return bright;
    }

    private int topOf = -1;
    private boolean top;

    /** 0…1 of the glass's blur, over the whole wallpaper. */
    void blur(String k) {
        runOnUiThread(() -> {
            boolean was = blur > 0.5f;
            blur = Float.parseFloat(k);
            if (was != blur > 0.5f) bars();
            float radius = 24;
            try {
                radius = Float.parseFloat(Look.settings(this).getString("glass.blur", "24"));
            } catch (NumberFormatException e) {
                // Keep the usual one.
            }
            Window win = getWindow();
            int now = Math.round(radius * Float.parseFloat(k) * getResources().getDisplayMetrics().density);
            if (now > 0) win.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
            else win.clearFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
            WindowManager.LayoutParams p = win.getAttributes();
            p.setBlurBehindRadius(now);
            // SurfaceFlinger only looks again at a layer whose shade changes.
            if (now > 0) win.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            else win.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            p.dimAmount = 0.12f * blur;
            win.setAttributes(p);
        });
    }

    @Override void leave() {}

    /** {@code id<TAB>name<TAB>kind} of everything that can be started. */
    String apps(String unused) {
        StringBuilder s = new StringBuilder();
        // Android's file picker has to stay, but its icon would be a second "Files".
        boolean files = launcher.isPackageEnabled("org.leafy.files", Process.myUserHandle()), phone = launcher.isPackageEnabled("org.leafy.phone", Process.myUserHandle());
        for (LauncherActivityInfo i : launcher.getActivityList(null, Process.myUserHandle())) {
            if (files && i.getComponentName().getPackageName().equals("com.android.documentsui")) continue;
            // So do Android's phone and contacts, behind ours.
            if (phone && i.getComponentName().getPackageName().matches("com\\.android\\.(dialer|contacts)")) continue;
            String kind = switch (i.getApplicationInfo().category) {
                case ApplicationInfo.CATEGORY_GAME -> "game";
                case ApplicationInfo.CATEGORY_AUDIO -> "audio";
                case ApplicationInfo.CATEGORY_VIDEO -> "video";
                case ApplicationInfo.CATEGORY_IMAGE -> "image";
                case ApplicationInfo.CATEGORY_SOCIAL -> "social";
                case ApplicationInfo.CATEGORY_NEWS -> "news";
                case ApplicationInfo.CATEGORY_MAPS -> "maps";
                case ApplicationInfo.CATEGORY_PRODUCTIVITY -> "productivity";
                case ApplicationInfo.CATEGORY_ACCESSIBILITY -> "accessibility";
                default -> "";
            };
            s.append(i.getComponentName().flattenToString()).append('\t').append(i.getLabel().toString().replaceAll("[\t\n]", " ").trim()).append('\t').append(kind).append((i.getApplicationInfo().flags & ApplicationInfo.FLAG_SYSTEM) != 0 ? "\tsystem" : "").append('\n');
        }
        for (android.content.pm.ShortcutInfo i : pins(null)) {
            if (!i.isEnabled()) continue;
            s.append("pin:").append(i.getPackage()).append('/').append(key(i)).append('\t').append(String.valueOf(i.getShortLabel()).replaceAll("[\t\n]", " ").trim()).append("\t").append(i.getPackage().equals("org.leafy.browser") ? "social" : "").append('\n');
        }
        return s.toString();
    }

    /** The phone, messages, a browser and the camera, for a new dock. */
    String usual(String unused) {
        Intent[] ask = {
            new Intent(Intent.ACTION_DIAL), new Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:")),
            new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.org")), new Intent(MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA)};
        StringBuilder s = new StringBuilder();
        for (Intent i : ask) {
            ResolveInfo r = getPackageManager().resolveActivity(i, 0);
            if (r == null) continue;
            List<LauncherActivityInfo> l = launcher.getActivityList(r.activityInfo.packageName, Process.myUserHandle());
            if (!l.isEmpty()) s.append(l.get(0).getComponentName().flattenToString()).append('\n');
        }
        return s.toString();
    }

    private static Rect scaled(Rect r, float k) {
        int x = Math.round(r.width() * k / 2), y = Math.round(r.height() * k / 2);
        return new Rect(r.centerX() - x, r.centerY() - y, r.centerX() + x, r.centerY() + y);
    }

    private android.graphics.Typeface signs;
    private android.graphics.Typeface signs() { return signs == null ? signs = android.graphics.Typeface.createFromAsset(getAssets(), "signs.ttf") : signs; }

    /** {@code style;shape;plate;sign;size;id} as premultiplied RGBA. */
    byte[] icon(String what) {
        String[] w = what.split(";", 6);
        float sign = Float.parseFloat(w[0].substring(w[0].indexOf(':') + 1));
        boolean tinted = w[0].startsWith("tinted");
        int d = Math.round(Float.parseFloat(w[4]));
        int plate = Color.parseColor("#" + w[2]), tint = Color.parseColor("#" + w[3]);
        Drawable icon = null;
        if (w[5].startsWith("all:")) {
            // A pack for every app; those it has not keep their own.
            int cut = w[5].indexOf('/');
            readPack(w[5].substring(4, cut));
            String name = fromPack(w[5].substring(cut + 1));
            if (name != null) icon = packed(w[5].substring(4, cut), name);
            if (icon == null) w[5] = w[5].substring(cut + 1); else w[5] = "pack:";
        } else if (w[5].startsWith("pack:")) {
            int cut = w[5].indexOf('/');
            icon = packed(w[5].substring(5, cut), w[5].substring(cut + 1));
            if (icon == null) return null;
        }
        if (icon != null && !(icon instanceof AdaptiveIconDrawable)) {
            // Drawn as its maker meant it, whatever its shape.
            Bitmap b = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
            icon.setBounds(0, 0, d, d);
            icon.draw(new Canvas(b));
            return raw(b);
        }
        if (w[5].startsWith("sign:") || w[5].startsWith("pic:")) {
            Bitmap b = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
            Canvas c = new Canvas(b);
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
            p.setColor(plate);
            c.drawPath(Look.shape(w[1], d), p);
            if (w[5].startsWith("pic:")) { p.setColor(Color.BLACK); c.drawPath(Look.shape(w[1], d), p); }
            if (w[5].startsWith("sign:")) {
                p.setColor(tint);
                p.setTextSize(d * .54f * sign);
                p.setTextAlign(Paint.Align.CENTER);
                p.setTypeface(signs());
                c.drawText(new String(Character.toChars(Integer.parseInt(w[5].substring(5), 16))), d / 2f, d / 2f + d * .27f * sign, p);
            } else {
                Bitmap i = android.graphics.BitmapFactory.decodeFile(new java.io.File(getFilesDir(), "faces/" + w[5].substring(4)).getPath());
                if (i == null) return null;
                float k = (float) d / Math.min(i.getWidth(), i.getHeight());
                android.graphics.Matrix m = new android.graphics.Matrix();
                m.setScale(k, k);
                m.postTranslate((d - i.getWidth() * k) / 2, (d - i.getHeight() * k) / 2);
                p.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.SRC_IN));
                c.drawBitmap(i, m, p);
            }
            return raw(b);
        }
        if (icon == null) try {
            ComponentName n = w[5].startsWith("pin:") ? null : ComponentName.unflattenFromString(w[5]);
            if (n == null) {
                android.content.pm.ShortcutInfo s = pin(w[5]);
                icon = s == null ? null : launcher.getShortcutIconDrawable(s, 640);
                if (icon == null) return null;
            } else icon = getPackageManager().getActivityInfo(n, 0).loadIcon(getPackageManager());
        } catch (android.content.pm.PackageManager.NameNotFoundException | RuntimeException e) {
            return null;
        }
        Bitmap b = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        c.drawPath(Look.shape(w[1], d), p);
        p.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.SRC_IN));
        Bitmap in = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
        Canvas i = new Canvas(in);
        // Adaptive layers reach a quarter past each edge of what is seen.
        Rect wide = new Rect(-d / 4, -d / 4, d + d / 4, d + d / 4);
        if (icon instanceof AdaptiveIconDrawable a) {
            Drawable mono = tinted ? a.getMonochrome() : null;
            if (mono != null) {
                i.drawColor(plate);
                mono = mono.mutate();
                mono.setTint(tint);
                mono.setBounds(scaled(wide, sign));
                mono.draw(i);
            } else {
                for (Drawable l : new Drawable[] {a.getBackground(), a.getForeground()}) {
                    if (l == null) continue;
                    l.setBounds(l == a.getForeground() ? scaled(wide, sign) : wide);
                    if (l == a.getBackground()) l.mutate().setAlpha(Color.alpha(plate));
                    l.draw(i);
                }
            }
        } else {
            i.drawColor(plate);
            int m = Math.round(d * (.5f - .32f * sign));
            icon.setBounds(m, m, d - m, d - m);
            icon.draw(i);
        }
        c.drawBitmap(in, 0, 0, p);
        in.recycle();
        ByteBuffer out = ByteBuffer.allocate(d * d * 4);
        b.copyPixelsToBuffer(out);
        b.recycle();
        return out.array();
    }

    /** {@code id<TAB>x<TAB>y<TAB>w<TAB>h}: it grows out of its icon. */
    void launch(String what) {
        sendBroadcast(new Intent("org.leafy.home.SPOTS").setPackage("com.android.systemui").putExtra("starts", what).addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY));
        String[] w = what.split("\t");
        int x = Integer.parseInt(w[1]), y = Integer.parseInt(w[2]), dx = Integer.parseInt(w[3]), dy = Integer.parseInt(w[4]);
        runOnUiThread(() -> {
            try {
                ActivityOptions o = switch (Look.settings(this).getString("anim.open", "reveal")) {
                    case "zoom" -> ActivityOptions.makeScaleUpAnimation(pane, x, y, dx, dy);
                    case "fade" -> ActivityOptions.makeCustomAnimation(this, android.R.anim.fade_in, android.R.anim.fade_out);
                    case "slide" -> ActivityOptions.makeCustomAnimation(this, android.R.anim.slide_in_left, android.R.anim.slide_out_right);
                    case "none" -> ActivityOptions.makeCustomAnimation(this, 0, 0);
                    default -> ActivityOptions.makeClipRevealAnimation(pane, x, y, dx, dy);
                };
                if (w[0].startsWith("pin:")) {
                    android.content.pm.ShortcutInfo s = pin(w[0]);
                    if (s != null) launcher.startShortcut(s, new Rect(x, y, x + dx, y + dy), o.toBundle());
                    return;
                }
                launcher.startMainActivity(ComponentName.unflattenFromString(w[0]), Process.myUserHandle(), new Rect(x, y, x + dx, y + dy), o.toBundle());
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", e);
                news("apps");
            }
        });
    }

    private void go(Intent i) {
        runOnUiThread(() -> {
            try {
                startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", e);
            }
        });
    }

    private static Uri of(String id) { return Uri.fromParts("package", id.substring(id.startsWith("pin:") ? 4 : 0, id.indexOf('/')), null); }
    void info(String id) { go(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, of(id))); }
    void uninstall(String id) {
        if (id.startsWith("pin:")) {
            String p = id.substring(4, id.indexOf('/'));
            java.util.ArrayList<String> rest = new java.util.ArrayList<>();
            for (android.content.pm.ShortcutInfo s : pins(p)) if (!id.endsWith("/" + key(s))) rest.add(s.getId());
            launcher.pinShortcuts(p, rest, Process.myUserHandle());
            news("apps");
            return;
        }
        // The system's own go from their page in Settings.
        try {
            if ((getPackageManager().getApplicationInfo(of(id).getSchemeSpecificPart(), 0).flags & ApplicationInfo.FLAG_SYSTEM) != 0) {
                info(id);
                return;
            }
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            return;
        }
        go(new Intent(Intent.ACTION_DELETE, of(id)));
    }
    /** The phone's own picker without asking which; moving ones are in it too. */
    void wallpaper() {
        try {
            // Leafy's page has that picker too, and the clock with the effects.
            startActivity(new Intent().setClassName("org.leafy.settings", "org.leafy.settings.Wall").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            return;
        } catch (android.content.ActivityNotFoundException e) {
            // Without LeafyAOSP.
        }
        Intent i = new Intent(Intent.ACTION_SET_WALLPAPER);
        for (ResolveInfo r : getPackageManager().queryIntentActivities(i, 0)) {
            String p = r.activityInfo.packageName;
            if (p.contains("wallpaper") && !p.contains("live")) i.setClassName(p, r.activityInfo.name);
        }
        go(i);
    }
    private static final int WALLS = 8;
    private int kept = -1;
    private java.io.File wallDir() { return new java.io.File(getFilesDir(), "walls"); }

    /** The wallpaper of now joins the last ones; its name is what is in it. */
    private void keepWall() {
        WallpaperManager m = getSystemService(WallpaperManager.class);
        int id = m.getWallpaperId(WallpaperManager.FLAG_SYSTEM);
        if (id == kept) return;
        kept = id;
        new Thread(() -> {
            try (android.os.ParcelFileDescriptor f = m.getWallpaperFile(WallpaperManager.FLAG_SYSTEM)) {
                if (f == null) return;
                byte[] b = new java.io.FileInputStream(f.getFileDescriptor()).readAllBytes();
                java.util.zip.CRC32 c = new java.util.zip.CRC32();
                c.update(b);
                java.io.File to = new java.io.File(wallDir(), Long.toHexString(c.getValue()));
                wallDir().mkdirs();
                if (!to.exists()) java.nio.file.Files.write(to.toPath(), b);
                to.setLastModified(System.currentTimeMillis());
                java.io.File[] all = byAge();
                for (int i = WALLS; i < all.length; i++) all[i].delete();
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "wallpaper", e);
            }
        }).start();
    }

    private java.io.File[] byAge() {
        java.io.File[] all = wallDir().listFiles();
        if (all == null) return new java.io.File[0];
        java.util.Arrays.sort(all, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
        return all;
    }

    String walls(String unused) {
        StringBuilder s = new StringBuilder();
        for (java.io.File f : byAge()) s.append(f.getName()).append('\n');
        return s.toString();
    }

    byte[] wall(String name) {
        String f = new java.io.File(wallDir(), name).getPath();
        android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        android.graphics.BitmapFactory.decodeFile(f, o);
        o.inSampleSize = Math.max(1, Math.min(o.outWidth / 300, o.outHeight / 570));
        o.inJustDecodeBounds = false;
        Bitmap b = android.graphics.BitmapFactory.decodeFile(f, o);
        if (b == null) return null;
        float k = Math.max(300f / b.getWidth(), 570f / b.getHeight());
        Bitmap cut = Bitmap.createBitmap(300, 570, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(cut);
        c.translate((300 - b.getWidth() * k) / 2, (570 - b.getHeight() * k) / 2);
        c.scale(k, k);
        c.drawBitmap(b, 0, 0, new Paint(Paint.FILTER_BITMAP_FLAG));
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        cut.compress(Bitmap.CompressFormat.JPEG, 90, out);
        return out.toByteArray();
    }

    void setWall(String name) {
        new Thread(() -> {
            try (java.io.InputStream in = new java.io.FileInputStream(new java.io.File(wallDir(), name))) {
                getSystemService(WallpaperManager.class).setStream(in, null, true, WallpaperManager.FLAG_SYSTEM);
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "wallpaper", e);
            }
        }).start();
    }

    void homeSettings() { go(new Intent().setClassName("org.leafy.settings", "org.leafy.settings.Home")); }

    @SuppressWarnings("JavaReflectionMemberAccess")
    void shade() {
        runOnUiThread(() -> {
            try {
                Object bar = getSystemService("statusbar");
                bar.getClass().getMethod("expandNotificationsPanel").invoke(bar);
            } catch (ReflectiveOperationException e) {
                android.util.Log.w("leafy", e);
            }
        });
    }

    /** {@code key<TAB>value}, one of the home screen's own settings. */
    void put(String what) {
        String[] w = what.split("\t");
        Bundle b = new Bundle();
        b.putString("value", w[1]);
        try {
            getContentResolver().call(Uri.parse("content://org.leafy.settings"), "put", w[0], b);
        } catch (RuntimeException e) {
            android.util.Log.w("leafy", e);
        }
    }

    /** One click of a toy, so strong (0…1). */
    void clack(String how) {
        android.os.Vibrator v = getSystemService(android.os.Vibrator.class);
        if (v.areAllPrimitivesSupported(android.os.VibrationEffect.Composition.PRIMITIVE_TICK)) v.vibrate(android.os.VibrationEffect.startComposition().addPrimitive(android.os.VibrationEffect.Composition.PRIMITIVE_TICK, Float.parseFloat(how)).compose());
        else v.vibrate(android.os.VibrationEffect.createPredefined(android.os.VibrationEffect.EFFECT_TICK));
    }

    /** How full the memory is, 0…1. */
    String memory(String unused) {
        android.app.ActivityManager.MemoryInfo m = new android.app.ActivityManager.MemoryInfo();
        getSystemService(android.app.ActivityManager.class).getMemoryInfo(m);
        return String.valueOf(1 - (float) m.availMem / m.totalMem);
    }

    String battery(String unused) {
        Intent i = registerReceiver((BroadcastReceiver) null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (i == null) return "";
        int level = i.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) * 100 / Math.max(1, i.getIntExtra(BatteryManager.EXTRA_SCALE, 100));
        return level + (i.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0 ? " 1" : " 0");
    }

    /** Whoever plays now; only a part of the system may ask. */
    private MediaController player() {
        try {
            List<MediaController> all = getSystemService(MediaSessionManager.class).getActiveSessions(null);
            for (MediaController c : all) if (c.getPlaybackState() != null && c.getPlaybackState().isActive()) return c;
            return all.isEmpty() ? null : all.get(0);
        } catch (SecurityException e) {
            return null;
        }
    }

    /** Title, artist, 1 when it plays, how far (0…1), each in its line. */
    String playing(String unused) {
        MediaController c = player();
        MediaMetadata m = c == null ? null : c.getMetadata();
        if (m == null) return "";
        PlaybackState s = c.getPlaybackState();
        long all = m.getLong(MediaMetadata.METADATA_KEY_DURATION);
        boolean on = s != null && s.getState() == PlaybackState.STATE_PLAYING;
        long at = s == null ? 0 : s.getPosition() + (on ? (long) ((android.os.SystemClock.elapsedRealtime() - s.getLastPositionUpdateTime()) * s.getPlaybackSpeed()) : 0);
        return line(m.getText(MediaMetadata.METADATA_KEY_TITLE)) + "\n" + line(m.getText(MediaMetadata.METADATA_KEY_ARTIST)) + "\n" + (on ? 1 : 0) + "\n" + (all > 0 ? Math.min(1f, (float) at / all) : 0);
    }

    private static String line(CharSequence s) { return s == null ? "" : s.toString().replace('\n', ' '); }

    byte[] cover(String unused) {
        MediaController c = player();
        MediaMetadata m = c == null ? null : c.getMetadata();
        Bitmap b = m == null ? null : m.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
        if (b == null && m != null) b = m.getBitmap(MediaMetadata.METADATA_KEY_ART);
        if (b == null) return null;
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        Bitmap.createScaledBitmap(b, 320, 320 * b.getHeight() / b.getWidth(), true).compress(Bitmap.CompressFormat.JPEG, 92, out);
        return out.toByteArray();
    }

    void media(String what) {
        MediaController c = player();
        if (c == null) return;
        MediaController.TransportControls t = c.getTransportControls();
        switch (what) {
            case "prev" -> t.skipToPrevious();
            case "next" -> t.skipToNext();
            default -> {
                if (c.getPlaybackState() != null && c.getPlaybackState().getState() == PlaybackState.STATE_PLAYING) t.pause(); else t.play();
            }
        }
    }

    /** What Leafy apps may know of the settings, a {@code key<TAB>value} in each line. */
    String settings(String unused) {
        Bundle b = Look.settings(this);
        StringBuilder s = new StringBuilder();
        for (String k : b.keySet()) s.append(k).append('\t').append(b.getString(k)).append('\n');
        return s.toString();
    }
}
