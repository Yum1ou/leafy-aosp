package org.leafy.app;

import android.Manifest;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.graphics.ImageFormat;
import android.graphics.Matrix;
import android.graphics.RectF;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CameraMetadata;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.CaptureResult;
import android.hardware.camera2.TotalCaptureResult;
import android.hardware.camera2.params.MeteringRectangle;
import android.hardware.camera2.params.OutputConfiguration;
import android.hardware.camera2.params.SessionConfiguration;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.media.MediaActionSound;
import android.media.MediaRecorder;
import android.net.Uri;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.ParcelFileDescriptor;
import android.provider.MediaStore;
import android.util.Range;
import android.util.Size;
import android.view.MotionEvent;
import android.view.OrientationEventListener;
import android.view.ScaleGestureDetector;
import android.view.Surface;
import android.view.TextureView;
import android.widget.FrameLayout;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/** The camera itself; what is around the picture is drawn in Rust. */
final class Lens extends Part implements TextureView.SurfaceTextureListener {
    private TextureView view;
    private CameraManager man;
    private final HandlerThread thread = new HandlerThread("lens");
    private Handler h;
    private String id = "";
    private CameraCharacteristics about;
    private CameraDevice cam;
    private CameraCaptureSession session;
    private CaptureRequest.Builder look;
    private ImageReader still, raws;
    /** still, night, portrait, pro or movie. */
    private String mode = "still";
    /** Lay frames together; whether this camera takes it, and whether it does now. */
    private boolean hdr = true, plain, layers, wantsRaw;
    /** Pro: the sensor's speed, the time in ns, how near in dioptres, the light's colour; 0 and −1: by itself. */
    private int iso, white;
    private long time;
    private float near = -1;
    /** Film: 1 as it is, over 1 so many times faster, 0 slow motion. */
    private int pace = 1;
    private Shots shots;
    private final java.util.ArrayDeque<Shots.Shot> going = new java.util.ArrayDeque<>();
    private boolean more;
    private volatile TotalCaptureResult seen, rawTold;
    private Image rawPicture;
    private MediaRecorder rec;
    private Uri film;
    private ParcelFileDescriptor filmFile;
    private Size shown = new Size(1440, 1080);
    private boolean scan, front, movie, opening, visible, filming;
    private int flash, turned, light;
    private float zoom = 1;
    Uri last;
    Intent wanted;
    private MeteringRectangle[] at;
    private MediaActionSound sound;
    private OrientationEventListener turn;
    private ScaleGestureDetector pinch;
    private android.graphics.Rect frame = new android.graphics.Rect();

    @Override
    String start(Intent i) {
        // Over the lock screen, without unlocking anything.
        a.setShowWhenLocked("android.media.action.STILL_IMAGE_CAMERA_SECURE".equals(i.getAction()));
        String act = String.valueOf(i.getAction());
        a.setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_PORTRAIT);
        movie = act.equals(MediaStore.ACTION_VIDEO_CAPTURE) || act.equals(MediaStore.INTENT_ACTION_VIDEO_CAMERA);
        if (movie) mode = "movie";
        wanted = act.equals(MediaStore.ACTION_IMAGE_CAPTURE) || act.equals(MediaStore.ACTION_VIDEO_CAPTURE) ? i : null;
        scan = act.equals("com.google.zxing.client.android.SCAN");
        return scan ? "scan" : movie ? "movie" : null;
    }

    @Override
    void under(FrameLayout root) {
        man = a.getSystemService(CameraManager.class);
        thread.start();
        shots = new Shots(a, this);
        h = new Handler(thread.getLooper());
        view = new TextureView(a);
        view.setSurfaceTextureListener(this);
        root.addView(view, 0, new FrameLayout.LayoutParams(1, 1));
        sound = new MediaActionSound();
        sound.load(MediaActionSound.SHUTTER_CLICK);
        a.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        turn = new OrientationEventListener(a) {
            @Override public void onOrientationChanged(int o) {
                if (o < 0) return;
                int t = (o + 45) / 90 * 90 % 360;
                if (t != turned) { turned = t; a.tell("turn\n" + t); }
            }
        };
        pinch = new ScaleGestureDetector(a, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
            @Override public boolean onScale(ScaleGestureDetector d) {
                zoom(zoom * d.getScaleFactor());
                a.tell("zoom\n" + zoom);
                return true;
            }
        });
    }

    @Override boolean over() { return true; }
    @Override boolean touch(MotionEvent e) { pinch.onTouchEvent(e); return e.getPointerCount() > 1; }
    @Override void shown(boolean on) {
        visible = on;
        level();
        h.post(this::where);
        if (on) { turn.enable(); h.post(this::openCamera); h.postDelayed(codes, 900); }
        else { h.removeCallbacks(codes); turn.disable(); h.post(() -> { endFilm(true); shut(); }); }
    }
    @Override void stop() { h.post(() -> { shut(); thread.quitSafely(); shots.stop(); }); sound.release(); }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "may": return need(!arg.isEmpty(), Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO);
            case "open": h.post(this::openCamera); return "";
            case "place": {
                // Where the picture stands on the screen.
                String[] p = arg.split(" ");
                android.graphics.Rect r = new android.graphics.Rect(Integer.parseInt(p[0]), Integer.parseInt(p[1]), Integer.parseInt(p[2]), Integer.parseInt(p[3]));
                a.runOnUiThread(() -> {
                    frame = r;
                    FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) view.getLayoutParams();
                    l.leftMargin = r.left;
                    l.topMargin = r.top;
                    l.width = r.width();
                    l.height = r.height();
                    view.setLayoutParams(l);
                    fit();
                });
                return "";
            }
            case "mode": h.post(() -> { mode = arg; movie = arg.equals("movie"); again(true); }); return "";
            case "hdr": h.post(() -> { hdr = arg.equals("1"); again(true); }); return "";
            case "raw": h.post(() -> { wantsRaw = arg.equals("1"); again(true); }); return "";
            case "pace": h.post(() -> pace = Integer.parseInt(arg)); return "";
            case "pro": {
                String[] p = arg.split(" ");
                h.post(() -> {
                    switch (p[0]) {
                        case "iso" -> iso = Math.round(Float.parseFloat(p[1]));
                        case "time" -> time = (long) (Double.parseDouble(p[1]) * 1e9);
                        case "near" -> near = Float.parseFloat(p[1]);
                        case "white" -> white = Integer.parseInt(p[1]);
                    }
                    again();
                });
                return "";
            }
            case "flip": h.post(() -> { front = !front; zoom = 1; plain = false; shut(); openCamera(); }); return "";
            case "flash": h.post(() -> { flash = Integer.parseInt(arg); again(); }); return "";
            case "zoom": zoom(Float.parseFloat(arg)); return "";
            case "light": h.post(() -> { light = Integer.parseInt(arg); again(); }); return "";
            case "focus": {
                String[] p = arg.split(" ");
                h.post(() -> focus(Float.parseFloat(p[0]), Float.parseFloat(p[1])));
                return "";
            }
            case "shoot": h.post(this::shoot); return "";
            case "film": h.post(() -> { if (filming) endFilm(false); else startFilm(); }); return "";
            case "code": {
                if (code.matches("(?is)wifi:.*")) wifi(code);
                else open(new Intent(Intent.ACTION_VIEW, Uri.parse(code)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return "";
            }
            case "wanted": return wanted == null ? "" : "1";
            case "sets": {
                StringBuilder b = new StringBuilder();
                for (String k : SETS) b.append(k).append(' ').append(set(k)).append('\n');
                return b.toString();
            }
            case "set": {
                String[] p = arg.split(" ");
                kept().edit().putInt(p[0], Integer.parseInt(p[1])).apply();
                if (p[0].equals("place") && p[1].equals("1")) need(true, Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION);
                if (p[0].equals("level")) level();
                if (p[0].equals("shape")) h.post(() -> again(true));
                h.post(this::where);
                return "";
            }
            case "glow": {
                // The screen lights the face.
                a.runOnUiThread(() -> { android.view.WindowManager.LayoutParams l = a.getWindow().getAttributes(); l.screenBrightness = arg.equals("1") ? 1 : -1; a.getWindow().setAttributes(l); });
                return "";
            }
            case "last": {
                if (locked()) return taken == null ? "" : taken.toString();
                if (last == null && need(false, Manifest.permission.READ_MEDIA_IMAGES).isEmpty() == false) newest();
                return last == null ? "" : last.toString();
            }
            case "show": {
                Uri last = locked() ? taken : this.last;
                if (last == null) return "";
                a.runOnUiThread(() -> { if (locked()) a.getSystemService(android.app.KeyguardManager.class).requestDismissKeyguard(a, null); });
                open(new Intent(Intent.ACTION_VIEW).setDataAndType(last, a.getContentResolver().getType(last)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
                return "";
            }
            default: return "";
        }
    }

    /** What can be set, and how it is at first. */
    private static final String[] SETS = {"shape", "quality", "strip", "place", "mirror", "lamp", "size", "rate", "codec", "steady", "voice", "sounds", "level", "grid"};

    private android.content.SharedPreferences kept() { return a.getSharedPreferences("camera", 0); }

    int set(String k) {
        return kept().getInt(k, switch (k) { case "quality", "strip", "lamp", "size", "steady", "voice", "sounds" -> 1; default -> 0; });
    }

    private boolean locked() { return a.getSystemService(android.app.KeyguardManager.class).isKeyguardLocked(); }

    /** Taken over the lock screen: only these are shown there. */
    private Uri taken;

    void took(Uri u) { last = u; taken = locked() ? u : null; }

    /** Where the phone is, only when pictures shall say it. */
    volatile android.location.Location here;

    private void where() {
        here = null;
        if (set("place") == 0 || !visible || !may(a, Manifest.permission.ACCESS_COARSE_LOCATION)) return;
        android.location.LocationManager m = a.getSystemService(android.location.LocationManager.class);
        try {
            for (String p : m.getProviders(true)) {
                android.location.Location l = m.getLastKnownLocation(p);
                if (l != null && (here == null || l.getTime() > here.getTime())) here = l;
            }
            String p = m.isProviderEnabled("fused") ? "fused" : "gps";
            m.getCurrentLocation(p, null, h::post, l -> { if (l != null) here = l; });
        } catch (SecurityException | IllegalArgumentException e) {
            // No place, then.
        }
    }

    private final android.hardware.SensorEventListener lean = new android.hardware.SensorEventListener() {
        private float x, y, said = 999;
        @Override public void onSensorChanged(android.hardware.SensorEvent e) {
            x += (e.values[0] - x) * 0.25f;
            y += (e.values[1] - y) * 0.25f;
            // Lying flat it has no horizon.
            float d = Math.hypot(x, y) < 3 ? 999 : (float) Math.toDegrees(Math.atan2(x, y));
            if (Math.abs(d - said) < 0.25f) return;
            said = d;
            a.tell("lean\n" + d);
        }
        @Override public void onAccuracyChanged(android.hardware.Sensor s, int n) {}
    };

    private void level() {
        android.hardware.SensorManager m = a.getSystemService(android.hardware.SensorManager.class);
        m.unregisterListener(lean);
        android.hardware.Sensor g = m.getDefaultSensor(android.hardware.Sensor.TYPE_ACCELEROMETER);
        if (visible && set("level") == 1 && g != null) m.registerListener(lean, g, 66_000, h);
    }

    private String code = "";

    /** Looks for a QR code in what is seen now. */
    private final Runnable codes = new Runnable() {
        @Override public void run() {
            if (!visible) return;
            h.postDelayed(this, scan ? 250 : 800);
            if (cam == null || movie || !view.isAvailable()) return;
            int w = 720, t = frame.width() > 0 ? 720 * frame.height() / frame.width() : 960;
            android.graphics.Bitmap b = view.getBitmap(w, t);
            String s = b == null ? null : Qr.read(b);
            if (b != null) b.recycle();
            if (s == null ? code.isEmpty() : s.equals(code)) return;
            code = s == null ? "" : s;
            if (scan && s != null) a.runOnUiThread(() -> { a.setResult(android.app.Activity.RESULT_OK, new Intent().putExtra("SCAN_RESULT", s).putExtra("SCAN_RESULT_FORMAT", "QR_CODE")); a.finish(); });
            else a.tell("code\n" + code);
        }
    };

    /** WIFI:S:name;T:WPA;P:password;; */
    private void wifi(String s) {
        java.util.Map<String, String> f = new java.util.HashMap<>();
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("([STPH]):((?:\\\\.|[^;\\\\])*);").matcher(s.substring(5));
        while (m.find()) f.put(m.group(1), m.group(2).replaceAll("\\\\(.)", "$1"));
        android.net.wifi.WifiNetworkSuggestion.Builder b = new android.net.wifi.WifiNetworkSuggestion.Builder().setSsid(f.getOrDefault("S", "")).setIsHiddenSsid("true".equals(f.get("H")));
        String kind = f.getOrDefault("T", ""), pass = f.getOrDefault("P", "");
        if (kind.equalsIgnoreCase("SAE")) b.setWpa3Passphrase(pass);
        else if (!pass.isEmpty()) b.setWpa2Passphrase(pass);
        open(new Intent(android.provider.Settings.ACTION_WIFI_ADD_NETWORKS).putParcelableArrayListExtra(android.provider.Settings.EXTRA_WIFI_NETWORK_LIST, new ArrayList<>(List.of(b.build()))));
    }

    private void newest() {
        long[] first = {0};
        each(a, MediaStore.Images.Media.EXTERNAL_CONTENT_URI, new String[] {"_id"}, "relative_path like 'DCIM/Camera%'", null, "date_added desc", q -> { if (first[0] == 0) first[0] = q.getLong(0); });
        if (first[0] > 0) last = ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, first[0]);
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        Uri last = locked() ? taken : this.last;
        if (last == null) return null;
        android.graphics.Bitmap b = a.getContentResolver().loadThumbnail(last, new Size(200, 200), null);
        int s = Math.min(b.getWidth(), b.getHeight());
        return png(android.graphics.Bitmap.createBitmap(b, (b.getWidth() - s) / 2, (b.getHeight() - s) / 2, s, s));
    }

    // ------------------------------------------------------------ camera

    private void openCamera() {
        if (cam != null || opening || !visible || view.getSurfaceTexture() == null || !may(a, Manifest.permission.CAMERA)) return;
        try {
            id = "";
            for (String s : man.getCameraIdList()) {
                Integer face = man.getCameraCharacteristics(s).get(CameraCharacteristics.LENS_FACING);
                if (face != null && (face == CameraMetadata.LENS_FACING_FRONT) == front) { id = s; break; }
            }
            if (id.isEmpty()) {
                if (man.getCameraIdList().length == 0) { a.tell("none\n"); return; }
                id = man.getCameraIdList()[0];
                front = false;
            }
            about = man.getCameraCharacteristics(id);
            opening = true;
            man.openCamera(id, new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice c) { opening = false; cam = c; if (visible) begin(); else shut(); }
                @Override public void onDisconnected(CameraDevice c) { opening = false; c.close(); if (cam == c) cam = null; }
                @Override public void onError(CameraDevice c, int e) { opening = false; c.close(); if (cam == c) cam = null; a.tell("error\n" + e); }
            }, h);
        } catch (CameraAccessException | SecurityException e) {
            opening = false;
            a.tell("error\n0");
        }
    }

    private void shut() {
        if (session != null) session.close();
        session = null;
        if (cam != null) cam.close();
        cam = null;
        readers();
        forget();
    }

    private void readers() {
        if (rawPicture != null) rawPicture.close();
        rawPicture = null;
        // Frames still being laid together live in them a little longer.
        for (ImageReader r : new ImageReader[] {still, raws}) if (r != null) h.postDelayed(r::close, shots.busy.get() > 0 ? 20_000 : 0);
        still = raws = null;
    }

    /** The same camera with other pictures coming from it. */
    private void again(boolean all) {
        if (cam == null) { openCamera(); return; }
        forget();
        begin();
    }

    private boolean wide() { return movie || set("shape") == 1; }

    private static boolean shape(Size s, boolean wide) {
        float r = (float) Math.max(s.getWidth(), s.getHeight()) / Math.min(s.getWidth(), s.getHeight());
        return Math.abs(r - (wide ? 16f / 9 : 4f / 3)) < 0.03f;
    }

    /** The largest of the right shape, at most so many pixels high. */
    private static Size best(Size[] all, boolean wide, int most) {
        Size b = null, any = null;
        for (Size s : all) {
            if (s.getHeight() > most) continue;
            long n = (long) s.getWidth() * s.getHeight();
            if (any == null || n > (long) any.getWidth() * any.getHeight()) any = s;
            if (shape(s, wide) && (b == null || n > (long) b.getWidth() * b.getHeight())) b = s;
        }
        return b != null ? b : any != null ? any : all[0];
    }

    private void begin() {
        try {
            StreamConfigurationMap map = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            shown = best(map.getOutputSizes(SurfaceTexture.class), wide(), 1440);
            Size full = best(map.getOutputSizes(ImageFormat.JPEG), wide(), 100_000);
            SurfaceTexture t = view.getSurfaceTexture();
            if (t == null) return;
            t.setDefaultBufferSize(shown.getWidth(), shown.getHeight());
            Surface s = new Surface(t);
            readers();
            boolean raw = wantsRaw && !movie && can(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_RAW) && !plain;
            // A flash, one's own numbers or a sensor's picture: the camera's single one.
            layers = !movie && !raw && !plain && !mode.equals("pro") && (hdr || !mode.equals("still"));
            Size many = layers ? frames(map.getOutputSizes(ImageFormat.YUV_420_888)) : null;
            if (many == null) layers = false;
            still = layers ? ImageReader.newInstance(many.getWidth(), many.getHeight(), ImageFormat.YUV_420_888, most() + 2) : ImageReader.newInstance(full.getWidth(), full.getHeight(), ImageFormat.JPEG, 3);
            still.setOnImageAvailableListener(r -> { Image i = r.acquireNextImage(); if (i != null) came(i); }, h);
            List<Surface> to = new ArrayList<>(List.of(s, still.getSurface()));
            if (raw) {
                Size[] sizes = map.getOutputSizes(ImageFormat.RAW_SENSOR);
                raws = ImageReader.newInstance(sizes[0].getWidth(), sizes[0].getHeight(), ImageFormat.RAW_SENSOR, 3);
                raws.setOnImageAvailableListener(r -> { Image i = r.acquireNextImage(); if (i != null) raw(i, null); }, h);
                to.add(raws.getSurface());
            }
            look = cam.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            look.addTarget(s);
            connect(to, null);
            Range<Float> z = about.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE);
            Range<Integer> e = about.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE);
            Boolean f = about.get(CameraCharacteristics.FLASH_INFO_AVAILABLE);
            a.tell("ready\n" + (z == null ? "1 1" : z.getLower() + " " + z.getUpper()) + " " + (Boolean.TRUE.equals(f) ? 1 : 0) + " " + (e == null ? 0 : e.getUpper()) + " " + (man.getCameraIdList().length > 1 ? 1 : 0) + " " + (front ? 1 : 0) + known(map));
            a.runOnUiThread(this::fit);
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
        }
    }

    /** Frames to lay together: the largest of up to 16 million points. */
    private Size frames(Size[] all) {
        Size b = null;
        if (all != null) for (Size s : all) {
            long n = (long) s.getWidth() * s.getHeight();
            if (n <= 16_500_000 && shape(s, wide()) && (b == null || n > (long) b.getWidth() * b.getHeight())) b = s;
        }
        return b;
    }

    /** Its numbers for the Pro mode: raw, iso from and to, seconds from and to, the nearest focus, slow motion. */
    private String known(StreamConfigurationMap map) {
        Range<Long> t = about.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE);
        Range<Integer> i = about.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE);
        Float n = about.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE);
        boolean own = can(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR) && t != null && i != null;
        return " " + (can(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_RAW) ? 1 : 0) + (own ? " " + i.getLower() + " " + i.getUpper() + " " + t.getLower() / 1e9 + " " + t.getUpper() / 1e9 : " 0 0 0 0") + " " + (n == null ? 0 : n) + " " + (slow(map) == null ? 0 : 1);
    }

    /** The largest picture it takes 120 times a second or more, and how often. */
    private Object[] slow(StreamConfigurationMap map) {
        if (!can(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_CONSTRAINED_HIGH_SPEED_VIDEO)) return null;
        Object[] b = null;
        for (Size s : map.getHighSpeedVideoSizes()) for (Range<Integer> r : map.getHighSpeedVideoFpsRangesFor(s)) {
            if (r.getLower() < 120 || !r.getLower().equals(r.getUpper()) || s.getHeight() > 1080) continue;
            if (b == null || s.getHeight() * 1000 + r.getUpper() > ((Size) b[0]).getHeight() * 1000 + ((Range<Integer>) b[1]).getUpper()) b = new Object[] {s, r};
        }
        return b;
    }

    private void connect(List<Surface> to, Runnable then) throws CameraAccessException {
        List<OutputConfiguration> out = new ArrayList<>();
        for (Surface s : to) out.add(new OutputConfiguration(s));
        CaptureRequest.Builder mine = look;
        cam.createCaptureSession(new SessionConfiguration(fast == null ? SessionConfiguration.SESSION_REGULAR : SessionConfiguration.SESSION_HIGH_SPEED, out, h::post, new CameraCaptureSession.StateCallback() {
            @Override public void onConfigured(CameraCaptureSession c) {
                // Another one was asked for in the meantime.
                if (look != mine) return;
                session = c; again(); if (then != null) then.run(); }
            @Override public void onConfigureFailed(CameraCaptureSession c) {
                // Not all of it at once on this phone: only the camera's own picture, then.
                if (!movie && !plain) { plain = true; begin(); } else a.tell("error\n1");
            }
        }));
    }

    private void dress(CaptureRequest.Builder b) {
        b.set(CaptureRequest.CONTROL_AF_MODE, at != null ? CaptureRequest.CONTROL_AF_MODE_AUTO : movie ? CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO : CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
        b.set(CaptureRequest.CONTROL_AE_MODE, movie || flash == 0 ? CaptureRequest.CONTROL_AE_MODE_ON : flash == 1 ? CaptureRequest.CONTROL_AE_MODE_ON_AUTO_FLASH : CaptureRequest.CONTROL_AE_MODE_ON_ALWAYS_FLASH);
        b.set(CaptureRequest.FLASH_MODE, movie && flash > 0 ? CaptureRequest.FLASH_MODE_TORCH : CaptureRequest.FLASH_MODE_OFF);
        b.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, light);
        Range<Float> z = about.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE);
        if (z != null) b.set(CaptureRequest.CONTROL_ZOOM_RATIO, z.clamp(zoom));
        if (at != null) {
            b.set(CaptureRequest.CONTROL_AF_REGIONS, at);
            b.set(CaptureRequest.CONTROL_AE_REGIONS, at);
        }
        if (mode.equals("pro")) {
            if (iso > 0 || time > 0) {
                CaptureResult r = seen;
                Long t = r == null ? null : r.get(CaptureResult.SENSOR_EXPOSURE_TIME);
                Integer i = r == null ? null : r.get(CaptureResult.SENSOR_SENSITIVITY);
                b.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_OFF);
                b.set(CaptureRequest.SENSOR_EXPOSURE_TIME, time > 0 ? time : t == null ? 16_000_000L : t);
                b.set(CaptureRequest.SENSOR_SENSITIVITY, iso > 0 ? iso : i == null ? 200 : i);
                b.set(CaptureRequest.SENSOR_FRAME_DURATION, Math.max(time, 33_000_000L));
            }
            if (near >= 0) {
                b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_OFF);
                b.set(CaptureRequest.LENS_FOCUS_DISTANCE, near);
            }
            if (white > 0) b.set(CaptureRequest.CONTROL_AWB_MODE, new int[] {CaptureRequest.CONTROL_AWB_MODE_INCANDESCENT, CaptureRequest.CONTROL_AWB_MODE_FLUORESCENT, CaptureRequest.CONTROL_AWB_MODE_DAYLIGHT, CaptureRequest.CONTROL_AWB_MODE_CLOUDY_DAYLIGHT}[Math.min(4, white) - 1]);
        }
        int[] steady = about.get(CameraCharacteristics.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES);
        if (movie && steady != null && set("steady") == 1) for (int m : steady) if (m == CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_ON) b.set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, m);
    }

    private Range<Integer> fast;

    /** What the camera chose by itself, for the next picture. */
    private final CameraCaptureSession.CaptureCallback watch = new CameraCaptureSession.CaptureCallback() {
        @Override public void onCaptureCompleted(CameraCaptureSession s, CaptureRequest r, TotalCaptureResult t) {
            Integer m = t.get(CaptureResult.CONTROL_AE_MODE);
            if (seen == null || m != null && m != CaptureResult.CONTROL_AE_MODE_OFF) seen = t;
        }
    };

    private void again() {
        if (session == null || look == null) return;
        try {
            dress(look);
            if (session instanceof android.hardware.camera2.CameraConstrainedHighSpeedCaptureSession f) {
                look.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, fast);
                f.setRepeatingBurst(f.createHighSpeedRequestList(look.build()), null, h);
                return;
            }
            session.setRepeatingRequest(look.build(), watch, h);
        } catch (CameraAccessException | IllegalStateException | IllegalArgumentException e) {
            // Being shut.
        }
    }

    private void zoom(float z) {
        Range<Float> r = about == null ? null : about.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE);
        zoom = r == null ? 1 : r.clamp(z);
        h.post(this::again);
    }

    /** x and y in the picture as it is seen, 0…1. */
    private void focus(float x, float y) {
        if (session == null) return;
        Integer regions = about.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF);
        int o = about.get(CameraCharacteristics.SENSOR_ORIENTATION);
        android.graphics.Rect all = about.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE);
        if (front) x = 1 - x;
        float sx = o == 90 ? y : o == 270 ? 1 - y : x, sy = o == 90 ? 1 - x : o == 270 ? x : y;
        int side = Math.min(all.width(), all.height()) / 8;
        int cx = Math.max(0, Math.min(all.width() - side, (int) (sx * all.width()) - side / 2)), cy = Math.max(0, Math.min(all.height() - side, (int) (sy * all.height()) - side / 2));
        at = new MeteringRectangle[] {new MeteringRectangle(cx, cy, side, side, 900)};
        if (regions == null || regions == 0) at = null;
        again();
        if (at == null) return;
        try {
            look.set(CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AF_TRIGGER_START);
            session.capture(look.build(), null, h);
        } catch (CameraAccessException | IllegalStateException e) {
            // Being shut.
        }
        look.set(CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AF_TRIGGER_IDLE);
        h.removeCallbacks(loose);
        h.postDelayed(loose, 4000);
    }

    private final Runnable loose = () -> { at = null; again(); };

    private int upright() {
        int o = about.get(CameraCharacteristics.SENSOR_ORIENTATION);
        return front ? (o - turned + 360) % 360 : (o + turned) % 360;
    }

    /** Frames in a series: as many as the memory holds at once. */
    private int most() {
        android.app.ActivityManager.MemoryInfo m = new android.app.ActivityManager.MemoryInfo();
        a.getSystemService(android.app.ActivityManager.class).getMemoryInfo(m);
        return m.totalMem < 3_300_000_000L ? 4 : m.totalMem < 6_500_000_000L ? 6 : 8;
    }

    private boolean can(int what) {
        int[] all = about.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES);
        if (all != null) for (int c : all) if (c == what) return true;
        return false;
    }

    private static boolean in(int[] all, int what) {
        if (all != null) for (int c : all) if (c == what) return true;
        return false;
    }

    private void shoot() {
        // One is being taken: this one follows it.
        if (!going.isEmpty() || shots.busy.get() > 2) { more = true; return; }
        if (session == null || still == null) return;
        try {
            Shots.Shot s = new Shots.Shot();
            s.turn = upright();
            s.ready = !layers;
            List<CaptureRequest> all = new ArrayList<>();
            int n = s.ready || flash == 2 ? 1 : most();
            CaptureRequest.Builder b = cam.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE);
            b.addTarget(still.getSurface());
            if (raws != null) b.addTarget(raws.getSurface());
            dress(b);
            b.set(CaptureRequest.JPEG_ORIENTATION, s.turn);
            b.set(CaptureRequest.JPEG_QUALITY, (byte) new int[] {85, 95, 100}[set("quality")]);
            s.mirror = front && set("mirror") == 1;
            if (layers) {
                // Cleaning and sharpening is ours: the camera's would take away what the frames have in common.
                b.set(CaptureRequest.NOISE_REDUCTION_MODE, in(about.get(CameraCharacteristics.NOISE_REDUCTION_AVAILABLE_NOISE_REDUCTION_MODES), CaptureRequest.NOISE_REDUCTION_MODE_MINIMAL) ? CaptureRequest.NOISE_REDUCTION_MODE_MINIMAL : CaptureRequest.NOISE_REDUCTION_MODE_FAST);
                b.set(CaptureRequest.EDGE_MODE, CaptureRequest.EDGE_MODE_OFF);
                if (mode.equals("night")) s.most = 3;
                if (mode.equals("portrait")) s.blur = 0.7f;
                if (flash == 0) expose(b, s);
            }
            s.left = n;
            for (int i = 0; i < n; i++) all.add(b.build());
            going.add(s);
            shots.begin();
            if (mode.equals("night")) a.tell("hold\n1");
            CameraCaptureSession.CaptureCallback heard = new CameraCaptureSession.CaptureCallback() {
                boolean first = true;
                @Override public void onCaptureStarted(CameraCaptureSession c, CaptureRequest r, long t, long k) { if (first) { play(MediaActionSound.SHUTTER_CLICK); a.tell("click\n"); } first = false; }
                @Override public void onCaptureCompleted(CameraCaptureSession c, CaptureRequest r, TotalCaptureResult t) { if (s.told == null) s.told = t; raw(null, t); }
                @Override public void onCaptureFailed(CameraCaptureSession c, CaptureRequest r, android.hardware.camera2.CaptureFailure f) { came(null); }
            };
            if (n == 1) session.capture(all.get(0), heard, h); else session.captureBurst(all, heard, h);
        } catch (CameraAccessException | IllegalStateException | IllegalArgumentException e) {
            android.util.Log.w("leafy", String.valueOf(e));
            forget();
        }
    }

    private void play(int what) { if (set("sounds") == 1) sound.play(what); }

    /** By day darker, so that the sky stays; at night longer than the preview could. */
    private void expose(CaptureRequest.Builder b, Shots.Shot s) {
        CaptureResult r = seen;
        Range<Long> times = about.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE);
        Range<Integer> isos = about.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE);
        Long t = r == null ? null : r.get(CaptureResult.SENSOR_EXPOSURE_TIME);
        Integer iso = r == null ? null : r.get(CaptureResult.SENSOR_SENSITIVITY);
        if (!can(CameraMetadata.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR) || t == null || iso == null || times == null || isos == null || t <= 0 || iso <= 0) return;
        double all = (double) t * iso;
        long to;
        int as;
        if (mode.equals("night")) {
            // A tenth of a second is what a hand holds.
            to = times.clamp(Math.max(t, 100_000_000L));
            as = isos.clamp((int) Math.round(Math.max(all * 1.4 / to, isos.getLower())));
        } else if (iso <= 500) {
            to = times.clamp(t / 2);
            as = isos.clamp((int) Math.round(all / 2 / to));
        } else return;
        b.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_OFF);
        b.set(CaptureRequest.SENSOR_EXPOSURE_TIME, to);
        b.set(CaptureRequest.SENSOR_SENSITIVITY, as);
        b.set(CaptureRequest.SENSOR_FRAME_DURATION, to);
        Integer boost = r.get(CaptureResult.CONTROL_POST_RAW_SENSITIVITY_BOOST);
        if (boost != null) b.set(CaptureRequest.CONTROL_POST_RAW_SENSITIVITY_BOOST, boost);
        s.gain = (float) Math.max(1, Math.min(4, all / ((double) to * as)));
    }

    /** A frame, or that one was lost. */
    private void came(Image i) {
        Shots.Shot s = going.peek();
        if (s == null) { if (i != null) i.close(); return; }
        boolean last = --s.left <= 0;
        if (last) going.remove();
        if (s.ready && i != null) shots.jpeg(i, s); else shots.frame(s, i, last);
        if (!last) return;
        a.tell("hold\n0");
        if (more) { more = false; h.post(this::shoot); }
    }

    /** The camera is gone while frames were on their way. */
    private void forget() {
        while (!going.isEmpty()) { Shots.Shot s = going.remove(); shots.frame(s, null, true); }
        more = false;
        a.tell("hold\n0");
    }

    /** The sensor's picture and what is known about it come one by one. */
    private void raw(Image i, TotalCaptureResult r) {
        if (raws == null) { if (i != null) i.close(); return; }
        if (i != null) { if (rawPicture != null) rawPicture.close(); rawPicture = i; }
        if (r != null) rawTold = r;
        if (rawPicture == null || rawTold == null) return;
        Long t = rawTold.get(CaptureResult.SENSOR_TIMESTAMP);
        if (t == null || t != rawPicture.getTimestamp()) return;
        shots.raw(rawPicture, about, rawTold, upright());
        rawPicture = null;
        rawTold = null;
    }

    private void startFilm() {
        if (cam == null || filming) return;
        try {
            Uri to = wanted == null ? null : wanted.getParcelableExtra(MediaStore.EXTRA_OUTPUT, Uri.class);
            film = to;
            if (film == null) {
                ContentValues v = new ContentValues();
                v.put(MediaStore.MediaColumns.DISPLAY_NAME, Shots.name("VID_") + ".mp4");
                v.put(MediaStore.MediaColumns.MIME_TYPE, "video/mp4");
                v.put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera");
                v.put(MediaStore.MediaColumns.IS_PENDING, 1);
                film = a.getContentResolver().insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, v);
            }
            filmFile = a.getContentResolver().openFileDescriptor(film, "rw");
            StreamConfigurationMap map = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            Size size = best(map.getOutputSizes(MediaRecorder.class), true, new int[] {720, 1080, 2160}[set("size")]);
            Object[] quick = pace == 0 ? slow(map) : null;
            fast = quick == null ? null : (Range<Integer>) quick[1];
            if (quick != null) size = (Size) quick[0];
            boolean voice = pace == 1 && set("voice") == 1 && may(a, Manifest.permission.RECORD_AUDIO);
            rec = new MediaRecorder(a);
            if (voice) rec.setAudioSource(MediaRecorder.AudioSource.CAMCORDER);
            rec.setVideoSource(MediaRecorder.VideoSource.SURFACE);
            rec.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
            rec.setOutputFile(filmFile.getFileDescriptor());
            rec.setVideoSize(size.getWidth(), size.getHeight());
            boolean sixty = set("rate") == 1 && pace == 1 && map.getOutputMinFrameDuration(MediaRecorder.class, size) <= 16_700_000L, dense = set("codec") == 1;
            rec.setVideoFrameRate(sixty ? 60 : 30);
            if (pace > 1) rec.setCaptureRate(30.0 / pace);
            if (fast != null) rec.setCaptureRate(fast.getUpper());
            rec.setVideoEncodingBitRate(size.getWidth() * size.getHeight() * (dense ? 5 : 8) * (sixty ? 3 : 2) / 2);
            rec.setVideoEncoder(dense ? MediaRecorder.VideoEncoder.HEVC : MediaRecorder.VideoEncoder.H264);
            android.location.Location l = here;
            if (l != null) rec.setLocation((float) l.getLatitude(), (float) l.getLongitude());
            if (voice) {
                rec.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
                rec.setAudioSamplingRate(48000);
                rec.setAudioEncodingBitRate(192000);
                rec.setAudioChannels(2);
            }
            rec.setOrientationHint(upright());
            rec.prepare();
            if (fast != null) { view.getSurfaceTexture().setDefaultBufferSize(size.getWidth(), size.getHeight()); shown = size; a.runOnUiThread(this::fit); }
            Surface s = new Surface(view.getSurfaceTexture());
            look = cam.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
            look.addTarget(s);
            look.addTarget(rec.getSurface());
            if (sixty) for (Range<Integer> f : about.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)) if (f.getLower() == 60 && f.getUpper() == 60) look.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, f);
            filming = true;
            connect(List.of(s, rec.getSurface()), () -> {
                try {
                    rec.start();
                    play(MediaActionSound.START_VIDEO_RECORDING);
                    a.tell("filming\n1");
                } catch (RuntimeException e) {
                    endFilm(true);
                }
            });
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            endFilm(true);
            a.tell("error\n3");
        }
    }

    private void endFilm(boolean quiet) {
        if (!filming && rec == null) return;
        filming = false;
        boolean good = true;
        try { rec.stop(); } catch (RuntimeException e) { good = false; }
        if (rec != null) rec.release();
        rec = null;
        try { if (filmFile != null) filmFile.close(); } catch (java.io.IOException e) { /* Closed already. */ }
        if (!quiet) play(MediaActionSound.STOP_VIDEO_RECORDING);
        if (wanted != null && good) {
            Uri u = film;
            a.runOnUiThread(() -> { a.setResult(android.app.Activity.RESULT_OK, new Intent().setData(u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); a.finish(); });
        } else if (wanted == null && film != null) {
            ContentValues v = new ContentValues();
            v.put(MediaStore.MediaColumns.IS_PENDING, 0);
            if (good) { a.getContentResolver().update(film, v, null, null); took(film); }
            else a.getContentResolver().delete(film, null, null);
        }
        fast = null;
        a.tell("filming\n0");
        if (cam != null && visible) begin();
    }

    /** The preview fills its frame without being stretched. */
    private void fit() {
        int w = frame.width(), t = frame.height();
        if (w == 0 || t == 0) return;
        // The buffer comes upright, stretched over the view: undo the stretch.
        float bw = shown.getHeight(), bh = shown.getWidth();
        float k = Math.max(w / bw, t / bh);
        Matrix m = new Matrix();
        m.setScale(bw * k / w, bh * k / t, w / 2f, t / 2f);
        view.setTransform(m);
    }

    @Override public void onSurfaceTextureAvailable(SurfaceTexture s, int w, int t) { h.post(this::openCamera); }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture s, int w, int t) { fit(); }
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture s) { return true; }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture s) {}
    @Override boolean key(int code) {
        if (code != android.view.KeyEvent.KEYCODE_VOLUME_DOWN && code != android.view.KeyEvent.KEYCODE_VOLUME_UP && code != android.view.KeyEvent.KEYCODE_CAMERA) return false;
        a.tell("shutter\n");
        return true;
    }
}
