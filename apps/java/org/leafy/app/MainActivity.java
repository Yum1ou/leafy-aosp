package org.leafy.app;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;

/** The window of one LeafyUI app: a see-through surface over the blurred wallpaper. */
public class MainActivity extends Activity implements SurfaceHolder.Callback {
    long app;
    Pane pane;
    File config;
    private Part part;
    private int w, h;
    private Insets bars = Insets.NONE;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (this instanceof Answer one && one.passed()) return;
        config = new File(getFilesDir(), "config/leafyui/leafy.conf");
        Look.write(this, Look.settings(this), config);
        glass();
        getWindow().setDecorFitsSystemWindows(false);
        pane = new Pane();
        android.widget.FrameLayout root = new android.widget.FrameLayout(this);
        root.addView(pane);
        setContentView(root);
        pane.requestFocus();
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(0, () -> { if (app != 0) Native.back(app); });
        String name = "";
        boolean edits = Intent.ACTION_EDIT.equals(getIntent().getAction());
        String page = "";
        boolean files = false;
        try {
            Bundle meta = getPackageManager().getActivityInfo(getComponentName(), PackageManager.GET_META_DATA).metaData;
            name = meta.getString("app", "");
            files = meta.getBoolean("files");
            page = meta.getString("page", "");
        } catch (PackageManager.NameNotFoundException e) {
            finish();
        }
        String home = files ? Environment.getExternalStorageDirectory().getPath() : new File(getFilesDir(), "home").getPath();
        new File(home).mkdirs();
        String locale = getResources().getConfiguration().getLocales().get(0).toLanguageTag().replace('-', '_') + ".UTF-8";
        String[] dirs = {home, sub("config"), sub("data"), getCacheDir().getPath(), getCacheDir().getPath(), getCacheDir().getPath(), locale, java.util.TimeZone.getDefault().getID()};
        part = Part.of(name, this);
        if (part != null) {
            String at = part.start(getIntent());
            if (at != null) page = at;
            part.under(root);
        }
        File film = new File(getApplicationInfo().nativeLibraryDir, "libffmpeg.so");
        if (film.exists()) {
            // Programs may only lie among the libraries; here it gets its name back.
            File bin = new File(getFilesDir(), "bin"), link = new File(bin, "ffmpeg");
            bin.mkdirs();
            link.delete();
            try {
                android.system.Os.symlink(film.getPath(), link.getPath());
                android.system.Os.setenv("PATH", bin + ":" + System.getenv("PATH"), true);
            } catch (android.system.ErrnoException e) {
                android.util.Log.w("leafy", "ffmpeg", e);
            }
        }
        app = Native.start(this, name, page.isEmpty() ? (Answer.picks(getIntent()) ? name.equals("gallery") ? "pick:" : "" : (edits && name.equals("gallery") ? "edit:" : "") + given(getIntent())) : page, dirs);
        if (files && !Environment.isExternalStorageManager()) {
            startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName())));
        }
        sizes();
    }

    private String sub(String name) {
        File f = new File(getFilesDir(), name);
        f.mkdirs();
        return f.getPath();
    }

    /** Leafy's moving wallpaper spares its strength behind an app. */
    @Override
    public void onWindowFocusChanged(boolean on) {
        super.onWindowFocusChanged(on);
        if (on && (getWindow().getAttributes().flags & WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER) != 0) try {
            getSystemService(android.app.WallpaperManager.class).sendWallpaperCommand(getWindow().getDecorView().getWindowToken(), "org.leafy.app", 0, 0, 0, null);
        } catch (RuntimeException e) {
            // Only slower or faster, then.
        }
    }

    /** The wallpaper, blurred by the system as strongly as Settings say. */
    void glass() {
        if (part != null && part.solid()) return;
        Window win = getWindow();
        win.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        android.os.Bundle set = Look.settings(this);
        boolean ground = Look.ground(this, set);
        // A page of the browser lies between the glass and what we draw.
        if (ground && part != null && part.over()) win.setBackgroundDrawable(Look.behind(this));
        if (ground) win.clearFlags(WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER | WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
        else win.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER | WindowManager.LayoutParams.FLAG_BLUR_BEHIND);
        WindowManager.LayoutParams p = win.getAttributes();
        float dp = getResources().getDisplayMetrics().density;
        float radius = 24;
        try {
            radius = Float.parseFloat(set.getString("glass.blur", "24"));
        } catch (NumberFormatException e) {
            // Keep the usual one.
        }
        p.setBlurBehindRadius(ground ? 0 : Math.round(radius * dp));
        p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        win.setAttributes(p);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        win.getDecorView().post(() -> win.getInsetsController().setSystemBarsAppearance(dark ? 0 : light, light));
    }

    /** A file another app opened with this one: as a path, for documents a copy. */
    private String given(Intent i) {
        Uri uri = i == null ? null : i.getData();
        if (uri == null && i != null) uri = i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        if (uri == null) return "";
        if ("file".equals(uri.getScheme())) return uri.getPath();
        if (Environment.isExternalStorageManager()) {
            // One of the phone's own pictures: itself, not a copy.
            String own = null;
            if ((getPackageName() + ".files").equals(uri.getAuthority()) && String.valueOf(uri.getPath()).startsWith("/storage/")) own = Environment.getExternalStorageDirectory().getPath() + uri.getPath().substring(8);
            else if ("media".equals(uri.getAuthority())) try (android.database.Cursor c = getContentResolver().query(uri, new String[] {"_data"}, null, null, null)) {
                if (c != null && c.moveToFirst()) own = c.getString(0);
            } catch (RuntimeException e) {
                // A copy, then.
            }
            if (own != null && new File(own).canRead()) return own;
        }
        String name = "file";
        try (android.database.Cursor c = getContentResolver().query(uri, new String[] {"_display_name"}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) name = new File(c.getString(0)).getName();
        } catch (RuntimeException e) {
            // Not every app tells the name.
        }
        File dir = new File(getFilesDir(), "home/Documents");
        dir.mkdirs();
        File f = new File(dir, name);
        try (InputStream in = getContentResolver().openInputStream(uri); OutputStream out = new java.io.FileOutputStream(f)) {
            in.transferTo(out);
            return f.getPath();
        } catch (java.io.IOException | RuntimeException e) {
            android.util.Log.w("leafy", e);
            return "";
        }
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        String f = "";
        try {
            f = getPackageManager().getActivityInfo(i.getComponent(), PackageManager.GET_META_DATA).metaData.getString("page", "");
        } catch (PackageManager.NameNotFoundException | NullPointerException e) {
            // Started without a name: no page then.
        }
        if (part != null) {
            setIntent(i);
            String at = part.start(i);
            if (at == null && !f.isEmpty()) at = f;
            if (at != null) tell("open\n" + at);
            return;
        }
        if (f.isEmpty()) f = given(i);
        if (f.isEmpty()) return;
        if (Intent.ACTION_EDIT.equals(i.getAction()) && getPackageName().endsWith(".gallery")) tell("over\nretouch\n" + f); else if (app != 0) Native.file(app, f);
    }

    String installed(String unused) {
        StringBuilder b = new StringBuilder();
        for (android.content.pm.ApplicationInfo a : getPackageManager().getInstalledApplications(PackageManager.MATCH_UNINSTALLED_PACKAGES)) b.append(a.packageName).append('\n');
        return b.toString();
    }

    /** Free and all of the shared storage, in bytes. */
    String room(String unused) {
        android.os.StatFs s = new android.os.StatFs(Environment.getExternalStorageDirectory().getPath());
        return s.getAvailableBytes() + " " + s.getTotalBytes();
    }

    /** A file came or went: the other apps should see it. */
    void fresh(String path) { android.media.MediaScannerConnection.scanFile(getApplicationContext(), new String[] {path}, null, null); }

    void shareThis(String path) { new Thread(() -> give(clean(path)), "share").start(); }

    /** A copy that does not tell where the picture was taken or by whose camera, when it would. */
    private String clean(String path) {
        if (!path.matches("(?i).*\\.(jpe?g|png|webp|hei[cf]|avif)")) return path;
        File out = null;
        try {
            android.os.Bundle set = getContentResolver().call(Uri.parse("content://org.leafy.settings"), "all", null, null);
            if (set != null && "false".equals(set.getString("look.share_clean"))) return path;
            String[] tags = {"GPSLatitude", "GPSLongitude", "GPSLatitudeRef", "GPSLongitudeRef", "GPSAltitude", "GPSAltitudeRef", "GPSTimeStamp", "GPSDateStamp", "GPSProcessingMethod", "GPSAreaInformation",
                "GPSImgDirection", "GPSImgDirectionRef", "GPSDestLatitude", "GPSDestLongitude", "ImageUniqueID", "UserComment", "Artist", "Xmp"};
            var was = new android.media.ExifInterface(path);
            boolean tells = false;
            for (String t : tags) tells |= was.getAttribute(t) != null;
            if (!tells) return path;
            File dir = new File(getCacheDir(), "shared");
            dir.mkdirs();
            for (File f : dir.listFiles()) if (f.lastModified() < System.currentTimeMillis() - 3600_000) f.delete();
            boolean plain = path.matches("(?i).*\\.(jpe?g|png|webp)");
            String name = new File(path).getName();
            out = new File(dir, plain ? name : name.substring(0, name.lastIndexOf('.')) + ".jpg");
            if (plain) {
                java.nio.file.Files.copy(new File(path).toPath(), out.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                var now = new android.media.ExifInterface(out.getPath());
                for (String t : tags) now.setAttribute(t, null);
                now.saveAttributes();
                if (new android.media.ExifInterface(out.getPath()).getAttribute("GPSLatitude") == null) return out.getPath();
            }
            // These cannot be rewritten in place: the picture alone, turned as it should be.
            android.graphics.Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(new File(path)), (d, i, s) -> d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE));
            try (var to = new java.io.FileOutputStream(out)) { b.compress(name.matches("(?i).*\\.png") ? android.graphics.Bitmap.CompressFormat.PNG : name.matches("(?i).*\\.webp") ? android.graphics.Bitmap.CompressFormat.WEBP_LOSSY : android.graphics.Bitmap.CompressFormat.JPEG, 95, to); }
            return out.getPath();
        } catch (java.io.IOException | RuntimeException e) {
            android.util.Log.w("leafy", "clean", e);
            if (out == null) return path;
            out.delete();
            boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
            runOnUiThread(() -> android.widget.Toast.makeText(this, pl ? "Uwaga: miejsce zostało w tym zdjęciu" : "Careful: this picture still tells its place", android.widget.Toast.LENGTH_LONG).show());
            return path;
        }
    }

    private void give(String path) {
        Uri u = Shared.of(this, new File(path));
        Intent i = new Intent(Intent.ACTION_SEND).setType(Shared.type(path)).putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        i.setClipData(android.content.ClipData.newRawUri("", u));
        runOnUiThread(() -> startActivity(Intent.createChooser(i, null)));
    }

    /** Before the gallery's locked space. */
    void vault() {
        boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
        runOnUiThread(() -> {
            if (!getSystemService(android.app.KeyguardManager.class).isDeviceSecure()) {
                android.widget.Toast.makeText(this, pl ? "Najpierw ustaw PIN lub hasło telefonu" : "First set the phone's PIN or password", android.widget.Toast.LENGTH_LONG).show();
                return;
            }
            new android.hardware.biometrics.BiometricPrompt.Builder(this).setTitle(pl ? "Zablokowana przestrzeń" : "Locked space").setSubtitle(pl ? "Zdjęcia stąd są tylko w Galerii i znikną razem z nią" : "Pictures in it are only in Gallery, and go away with it").setConfirmationRequired(false)
                .setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_WEAK | android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL).build()
                .authenticate(new android.os.CancellationSignal(), getMainExecutor(), new android.hardware.biometrics.BiometricPrompt.AuthenticationCallback() {
                    @Override public void onAuthenticationSucceeded(android.hardware.biometrics.BiometricPrompt.AuthenticationResult r) { if (app != 0) Native.tell(app, "over\nvaulted\n"); }
                });
        });
    }

    /** Nothing of it in screenshots and recent apps. */
    void secret(boolean on) {
        runOnUiThread(() -> { if (on) getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE); else getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE); });
    }

    void wallThis(String path) {
        Uri u = Shared.of(this, new File(path));
        Intent i = new Intent(Intent.ACTION_ATTACH_DATA).setDataAndType(u, Shared.type(path)).putExtra("mimeType", Shared.type(path)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        runOnUiThread(() -> startActivity(Intent.createChooser(i, null)));
    }

    private void sizes() {
        if (app != 0 && w > 0) Native.size(app, w, h, getResources().getDisplayMetrics().density, bars.left, bars.top, bars.right, bars.bottom);
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        glass();
        if (Look.write(this, Look.settings(this), config) && app != 0) Native.look(app);
        sizes();
    }

    @Override protected void onStart() { super.onStart(); if (app != 0) Native.visible(app, true); }
    @Override protected void onStop() { if (app != 0) Native.visible(app, false); super.onStop(); }

    @Override
    protected void onResume() {
        super.onResume();
        if (part != null) part.shown(true);
        glass();
        if (Look.write(this, Look.settings(this), config) && app != 0) Native.look(app);
    }

    @Override
    protected void onDestroy() {
        if (part != null) part.stop();
        long a = app;
        app = 0;
        if (a != 0) Native.stop(a);
        super.onDestroy();
    }

    @Override public void onTrimMemory(int level) { super.onTrimMemory(level); if (part != null) part.trim(level); }

    @Override protected void onPause() { if (part != null) part.shown(false); super.onPause(); }

    // The app's Java half.
    String part(String line) {
        int cut = line.indexOf('\n');
        try {
            String r = part == null ? "" : part.ask(line.substring(0, cut), line.substring(cut + 1));
            return r == null ? "" : r;
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            return "";
        }
    }

    byte[] partBytes(String line) {
        int cut = line.indexOf('\n');
        try {
            return part == null ? null : part.bytes(line.substring(0, cut), line.substring(cut + 1));
        } catch (Exception e) {
            return null;
        }
    }

    void tell(String what) {
        runOnUiThread(() -> { if (app != 0) Native.tell(app, what); });
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] got) {
        super.onRequestPermissionsResult(code, names, got);
        tell("allowed\n");
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (part != null) part.result(code, result == RESULT_OK ? data : null);
        tell("allowed\n");
    }

    @Override public void surfaceCreated(SurfaceHolder s) {}
    @Override public void surfaceDestroyed(SurfaceHolder s) { if (app != 0) Native.surface(app, null); }

    @Override
    public void surfaceChanged(SurfaceHolder s, int format, int width, int height) {
        w = width;
        h = height;
        // As fast as the display can.
        s.getSurface().setFrameRate(0, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT);
        if (app != 0) Native.surface(app, s.getSurface());
        sizes();
    }

    // What the app asks for, from its own thread.
    void feel(String what) { Feel.play(this, what); }
    void leave() { runOnUiThread(() -> { if (isTaskRoot()) moveTaskToBack(true); else finish(); }); }

    private volatile boolean hidden, digits;

    /** How round the screen's corners are, in pixels. */
    String corner(String what) {
        android.view.RoundedCorner c = getDisplay() == null ? null : getDisplay().getRoundedCorner(android.view.RoundedCorner.POSITION_TOP_LEFT);
        return String.valueOf(c == null ? 0 : c.getRadius());
    }

    /** The field in use shows dots: a keyboard shall not learn from it. */
    void fieldHidden(boolean on) {
        hidden = on;
        runOnUiThread(() -> getSystemService(InputMethodManager.class).restartInput(pane));
    }

    /** Said before {@code fieldHidden}: only digits belong there. */
    void fieldDigits(boolean on) { digits = on; }

    void setKeyboard(boolean on) {
        runOnUiThread(() -> {
            InputMethodManager m = getSystemService(InputMethodManager.class);
            if (on) {
                pane.requestFocus();
                m.showSoftInput(pane, 0);
            } else {
                m.hideSoftInputFromWindow(pane.getWindowToken(), 0);
            }
        });
    }

    void setFull(boolean on) {
        runOnUiThread(() -> {
            WindowInsetsController c = getWindow().getInsetsController();
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            if (on) c.hide(WindowInsets.Type.systemBars()); else c.show(WindowInsets.Type.systemBars());
        });
    }

    byte[] emoji(String s) { return Look.emoji(s); }

    String iconShape(String unused) { return Look.settings(this).getString("home.shape", "circle"); }

    /** {@code name side}: one of the shapes of icons, filled. */
    byte[] shape(String what) {
        String[] w = what.split(" ");
        int d = Integer.parseInt(w[1]);
        android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(d, d, android.graphics.Bitmap.Config.ARGB_8888);
        android.graphics.Paint p = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        p.setColor(-1);
        new android.graphics.Canvas(b).drawPath(Look.shape(w[0], d), p);
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    void copy(String text) {
        getSystemService(android.content.ClipboardManager.class).setPrimaryClip(android.content.ClipData.newPlainText("", text));
    }

    String paste(String unused) {
        android.content.ClipData d = getSystemService(android.content.ClipboardManager.class).getPrimaryClip();
        return d == null || d.getItemCount() == 0 ? "" : String.valueOf(d.getItemAt(0).coerceToText(this));
    }

    String zoneMinutes(String zone) {
        java.util.TimeZone z = java.util.TimeZone.getTimeZone(zone);
        return String.valueOf(z.getOffset(System.currentTimeMillis()) / 60_000);
    }

    String zones(String unused) { return String.join("\n", java.util.TimeZone.getAvailableIDs()); }

    /** The name people know an app by. */
    String label(String app) {
        try {
            PackageManager m = getPackageManager();
            return String.valueOf(m.getApplicationLabel(m.getApplicationInfo(app, 0)));
        } catch (PackageManager.NameNotFoundException e) {
            return "";
        }
    }

    byte[] film(String path, int side) {
        try (android.media.MediaMetadataRetriever r = new android.media.MediaMetadataRetriever()) {
            r.setDataSource(path);
            android.graphics.Bitmap b = r.getScaledFrameAtTime(-1, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC, side * 2, side * 2);
            if (b == null) return null;
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 90, out);
            return out.toByteArray();
        } catch (java.io.IOException | RuntimeException e) {
            return null;
        }
    }

    void alarms() {
        runOnUiThread(() -> {
            if (checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) requestPermissions(new String[] {android.Manifest.permission.POST_NOTIFICATIONS}, 0);
        });
        Alarms.plan(getApplicationContext());
    }

    // The Settings app's own (org.leafy.settings.Hands, only in its APK).
    void changed() {
        hands("changed", null);
        runOnUiThread(() -> {
            glass();
            if (Look.write(this, Look.settings(this), config) && app != 0) Native.look(app);
        });
    }
    void wallpaper() { hands("wallpaper", null); }
    void film() { hands("film", null); }
    void module() { hands("module", null); }
    void openModule(String id) { hands("openModule", id); }
    void uninstall(String id) { hands("uninstall", id); }
    void listApps() { hands("listApps", null); }
    void update(String what) { hands("update", what); }
    void shop(String id) { hands("shop", id); }
    void secret(String text) { hands("secret", text); }

    private void hands(String name, String text) {
        try {
            Class<?> c = Class.forName("org.leafy.settings.Hands");
            if (text == null) c.getMethod(name, android.content.Context.class).invoke(null, getApplicationContext());
            else c.getMethod(name, android.content.Context.class, String.class).invoke(null, getApplicationContext(), text);
        } catch (ReflectiveOperationException e) {
            android.util.Log.w("leafy", e);
        }
    }

    /** A file or a page, in the app Android has for it. */
    void openThis(String what) {
        if (what.startsWith("https://")) { openUrl(what); return; }
        File f = new File(what);
        Uri u = Shared.of(this, f);
        String type = Shared.type(f.getName());
        if (this instanceof Answer && Answer.picks(getIntent())) {
            if (Answer.fits(getIntent(), type)) Answer.give(this, u);
            else runOnUiThread(() -> android.widget.Toast.makeText(this, Part.say("The app asked for another kind of file", "Aplikacja prosi o inny rodzaj pliku"), android.widget.Toast.LENGTH_SHORT).show());
            return;
        }
        Intent i = new Intent(Intent.ACTION_VIEW).setDataAndType(u, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        // Ours first; Android asks only about what we have nothing for.
        for (android.content.pm.ResolveInfo r : getPackageManager().queryIntentActivities(i, 0)) {
            if (r.activityInfo.packageName.startsWith("org.leafy.")) { i.setPackage(r.activityInfo.packageName); break; }
        }
        runOnUiThread(() -> {
            try {
                startActivity(i);
            } catch (RuntimeException e) {
                // Nobody knows the kind: let the person choose.
                try { startActivity(Intent.createChooser(new Intent(i).setDataAndType(u, "*/*"), null)); } catch (RuntimeException x) { android.util.Log.w("leafy", String.valueOf(x)); }
            }
        });
    }

    void openUrl(String url) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", e);
            }
        });
    }

    final class Pane extends SurfaceView {
        /** What the keyboard is still composing, already typed into the app. */
        private String composing = "";
        /** What was typed since the cursor stood still; the rest of the text only the app knows. */
        private final StringBuilder tail = new StringBuilder();
        private int count;

        private void typed(int gone, String s) {
            tail.setLength(tail.offsetByCodePoints(tail.length(), -Math.min(gone, tail.codePointCount(0, tail.length()))));
            tail.append(s);
            if (tail.length() > 400) tail.delete(0, 200);
            tell();
        }

        /** Somewhere else in the text: nothing is known of what is before, but it is not a new sentence. */
        private void lost() {
            tail.setLength(0);
            tail.append(',');
        }

        private void tell() {
            count++;
            getSystemService(InputMethodManager.class).updateSelection(this, count, count, -1, -1);
        }

        Pane() {
            super(MainActivity.this);
            getHolder().setFormat(PixelFormat.TRANSLUCENT);
            setZOrderOnTop(true);
            getHolder().addCallback(MainActivity.this);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setDefaultFocusHighlightEnabled(false);
            setScrollCaptureCallback(new Strip(this, () -> app));
            setScrollCaptureHint(SCROLL_CAPTURE_HINT_INCLUDE);
        }

        @Override
        public WindowInsets onApplyWindowInsets(WindowInsets i) {
            Insets now = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            if (!now.equals(bars)) {
                bars = now;
                sizes();
            }
            return WindowInsets.CONSUMED;
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (app == 0) return false;
            if (part != null && part.touch(e)) {
                for (int p = 0; p < e.getPointerCount(); p++) Native.touch(app, e.getPointerId(p), 3, e.getX(p), e.getY(p));
                return true;
            }
            // Where something of Android's shows through, the finger is its.
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN && part != null && part.hole != null && part.hole.contains((int) e.getX(), (int) e.getY())) return false;
            int i = e.getActionIndex();
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    if (tail.length() > 0) { lost(); tell(); }
                    requestUnbufferedDispatch(e);
                case MotionEvent.ACTION_POINTER_DOWN:
                    Native.touch(app, e.getPointerId(i), 0, e.getX(i), e.getY(i));
                    break;
                case MotionEvent.ACTION_MOVE:
                    for (int p = 0; p < e.getPointerCount(); p++) Native.touch(app, e.getPointerId(p), 1, e.getX(p), e.getY(p));
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    Native.touch(app, e.getPointerId(i), 2, e.getX(i), e.getY(i));
                    break;
                case MotionEvent.ACTION_CANCEL:
                    for (int p = 0; p < e.getPointerCount(); p++) Native.touch(app, e.getPointerId(p), 3, e.getX(p), e.getY(p));
                    break;
                default:
            }
            return true;
        }

        @Override
        public boolean onKeyDown(int code, KeyEvent e) {
            if (part != null && part.key(code)) return true;
            if (app == 0 || code == KeyEvent.KEYCODE_BACK || e.isSystem()) return super.onKeyDown(code, e);
            int sym = switch (code) {
                case KeyEvent.KEYCODE_DEL -> 0xff08;
                case KeyEvent.KEYCODE_TAB -> 0xff09;
                case KeyEvent.KEYCODE_ENTER -> 0xff0d;
                case KeyEvent.KEYCODE_ESCAPE -> 0xff1b;
                case KeyEvent.KEYCODE_MOVE_HOME -> 0xff50;
                case KeyEvent.KEYCODE_DPAD_LEFT -> 0xff51;
                case KeyEvent.KEYCODE_DPAD_UP -> 0xff52;
                case KeyEvent.KEYCODE_DPAD_RIGHT -> 0xff53;
                case KeyEvent.KEYCODE_DPAD_DOWN -> 0xff54;
                case KeyEvent.KEYCODE_PAGE_UP -> 0xff55;
                case KeyEvent.KEYCODE_PAGE_DOWN -> 0xff56;
                case KeyEvent.KEYCODE_MOVE_END -> 0xff57;
                case KeyEvent.KEYCODE_FORWARD_DEL -> 0xffff;
                default -> 0;
            };
            if (sym != 0) {
                if (sym == 0xff08) typed(1, ""); else { lost(); if (sym == 0xff0d) tail.append('\n'); tell(); }
                Native.key(app, sym, e.isCtrlPressed(), e.isShiftPressed());
                return true;
            }
            int c = e.isCtrlPressed() ? e.getUnicodeChar(0) : e.getUnicodeChar();
            if (c == 0) return super.onKeyDown(code, e);
            if (e.isCtrlPressed()) Native.key(app, c, true, e.isShiftPressed());
            else Native.text(app, new String(Character.toChars(c)));
            return true;
        }

        @Override public boolean onCheckIsTextEditor() { return true; }

        /** Turn {@code composing} into {@code now} with as few keys as it takes. */
        private void retype(String now) {
            if (app == 0) return;
            int same = 0;
            while (same < Math.min(composing.length(), now.length()) && composing.charAt(same) == now.charAt(same)) same++;
            if (same > 0 && Character.isHighSurrogate(now.charAt(same - 1))) same--;
            typed(composing.codePointCount(same, composing.length()), now.substring(same));
            for (int i = composing.codePointCount(same, composing.length()); i > 0; i--) Native.key(app, 0xff08, false, false);
            if (same < now.length()) Native.text(app, now.substring(same));
            composing = now;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo out) {
            composing = "";
            tail.setLength(0);
            if (hidden && digits) out.inputType = EditorInfo.TYPE_CLASS_NUMBER | EditorInfo.TYPE_NUMBER_VARIATION_PASSWORD;
            else if (hidden) out.inputType = EditorInfo.TYPE_CLASS_TEXT | EditorInfo.TYPE_TEXT_VARIATION_PASSWORD;
            else out.inputType = EditorInfo.TYPE_CLASS_TEXT | EditorInfo.TYPE_TEXT_FLAG_MULTI_LINE | EditorInfo.TYPE_TEXT_FLAG_AUTO_CORRECT | EditorInfo.TYPE_TEXT_FLAG_CAP_SENTENCES;
            out.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_ACTION_NONE;
            return new BaseInputConnection(this, false) {
                /** Select all, cut, copy… from a keyboard: our fields know them as keys. */
                @Override public boolean performContextMenuAction(int id) {
                    int c = id == android.R.id.selectAll ? 'a' : id == android.R.id.cut ? 'x' : id == android.R.id.copy ? 'c' : id == android.R.id.paste || id == android.R.id.pasteAsPlainText ? 'v'
                        : id == android.R.id.undo ? 'z' : id == android.R.id.redo ? 'y' : 0;
                    if (c == 0 || app == 0) return false;
                    finishComposingText();
                    lost();
                    tell();
                    Native.key(app, c, true, false);
                    return true;
                }

                @Override public boolean setComposingText(CharSequence s, int at) { retype(s.toString()); return true; }
                @Override public CharSequence getTextBeforeCursor(int n, int flags) { return tail.substring(Math.max(0, tail.length() - n)); }
                @Override public boolean finishComposingText() { composing = ""; return true; }
                @Override public boolean commitText(CharSequence s, int at) { retype(s.toString()); composing = ""; return true; }
                @Override public boolean deleteSurroundingText(int before, int after) {
                    // Counted in halves of characters; the app deletes whole ones.
                    int n = before <= tail.length() ? tail.codePointCount(tail.length() - before, tail.length()) : before;
                    typed(n, "");
                    for (int i = 0; app != 0 && i < n; i++) Native.key(app, 0xff08, false, false);
                    for (int i = 0; app != 0 && i < after; i++) Native.key(app, 0xffff, false, false);
                    return true;
                }
            };
        }
    }

    /** Between these two heights the edges belong to the app, not to "back"
     *  (Android allows 200 dp of it); empty: nowhere. */
    public void edges(String at) {
        runOnUiThread(() -> {
            android.view.View v = getWindow().getDecorView();
            if (at.isEmpty()) {
                v.setSystemGestureExclusionRects(java.util.List.of());
                return;
            }
            String[] n = at.split(" ");
            v.setSystemGestureExclusionRects(java.util.List.of(new android.graphics.Rect(0, Integer.parseInt(n[0]), v.getWidth(), Integer.parseInt(n[1]))));
        });
    }
}
