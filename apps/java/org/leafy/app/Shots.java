package org.leafy.app;

import android.content.ContentValues;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Matrix;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CaptureResult;
import android.hardware.camera2.DngCreator;
import android.hardware.camera2.TotalCaptureResult;
import android.media.ExifInterface;
import android.media.Image;
import android.net.Uri;
import android.provider.MediaStore;
import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;

/** From the camera's frames to a picture in the gallery; see photo.rs. */
final class Shots {
    /** Frames of one press of the shutter. */
    static final class Shot {
        int left, turn;
        /** How much darker than right it was taken, how much brighter it may get, how strongly the background blurs. */
        float gain = 1, most = 1.5f, blur;
        /** The camera's own picture, not frames to lay together. */
        boolean ready;
        /** As in a mirror. */
        boolean mirror;
        volatile TotalCaptureResult told;
        private long burst;
    }

    private final MainActivity a;
    private final Lens lens;
    private final ExecutorService work = Executors.newSingleThreadExecutor(r -> new Thread(() -> { android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DISPLAY); r.run(); }, "shots"));
    /** Pictures being made. */
    final AtomicInteger busy = new AtomicInteger();

    Shots(MainActivity a, Lens lens) { this.a = a; this.lens = lens; }

    void begin() { a.tell("busy\n" + busy.incrementAndGet()); }
    private void end() { a.tell("busy\n" + busy.decrementAndGet()); }

    static String name(String kind) { return kind + new java.text.SimpleDateFormat("yyyyMMdd_HHmmss_SSS", java.util.Locale.ROOT).format(new java.util.Date()); }

    /** The next frame of a shot; the last one makes the picture. `i` null: the camera lost it. */
    void frame(Shot s, Image i, boolean last) {
        work.execute(() -> {
            if (i != null) try (i) {
                if (s.burst == 0) s.burst = Native.burst(i.getWidth(), i.getHeight());
                Image.Plane[] p = i.getPlanes();
                Native.burstAdd(s.burst, p[0].getBuffer(), p[0].getRowStride(), p[0].getPixelStride(), p[1].getBuffer(), p[1].getRowStride(), p[1].getPixelStride(), p[2].getBuffer(), p[2].getRowStride(), p[2].getPixelStride());
            } catch (RuntimeException | OutOfMemoryError e) {
                android.util.Log.w("leafy", String.valueOf(e));
            }
            if (last) try { develop(s); } finally { end(); }
        });
    }

    private void develop(Shot s) {
        long burst = s.burst;
        s.burst = 0;
        if (burst == 0) { a.tell("error\n2"); return; }
        Bitmap b = null;
        try {
            long size = Native.burstSize(burst);
            b = Bitmap.createBitmap((int) (size >> 32), (int) size, Bitmap.Config.ARGB_8888);
            long from = android.os.SystemClock.elapsedRealtime();
            boolean good = Native.burstEnd(burst, b, s.gain, s.most, s.blur, s.turn);
            burst = 0;
            if (!good) { a.tell("error\n2"); return; }
            android.util.Log.i("leafy", "a picture of " + b.getWidth() + "×" + b.getHeight() + " made in " + (android.os.SystemClock.elapsedRealtime() - from) + " ms");
            File f = new File(a.getCacheDir(), "shot.jpg");
            try (OutputStream o = new FileOutputStream(f)) { b.compress(Bitmap.CompressFormat.JPEG, new int[] {85, 95, 100}[lens.set("quality")], o); }
            b.recycle();
            about(f, s, true);
            deliver(Files.readAllBytes(f.toPath()), s.turn);
            f.delete();
        } catch (Exception | OutOfMemoryError e) {
            if (burst != 0) Native.burstDrop(burst);
            android.util.Log.w("leafy", e);
            a.tell("error\n2");
        }
    }

    private static int exif(int turn, boolean mirror) {
        if (mirror) return turn == 90 ? ExifInterface.ORIENTATION_TRANSVERSE : turn == 180 ? ExifInterface.ORIENTATION_FLIP_VERTICAL : turn == 270 ? ExifInterface.ORIENTATION_TRANSPOSE : ExifInterface.ORIENTATION_FLIP_HORIZONTAL;
        return turn == 90 ? ExifInterface.ORIENTATION_ROTATE_90 : turn == 180 ? ExifInterface.ORIENTATION_ROTATE_180 : turn == 270 ? ExifInterface.ORIENTATION_ROTATE_270 : ExifInterface.ORIENTATION_NORMAL;
    }

    /** Which side is up, and only when wished: the time, the phone and the place. */
    private void about(File f, Shot s, boolean new_) throws java.io.IOException {
        ExifInterface e = new ExifInterface(f);
        e.setAttribute(ExifInterface.TAG_ORIENTATION, String.valueOf(exif(s.turn, s.mirror)));
        android.location.Location l = lens.here;
        if (l != null && lens.set("place") == 1) {
            e.setAttribute(ExifInterface.TAG_GPS_LATITUDE, degrees(l.getLatitude()));
            e.setAttribute(ExifInterface.TAG_GPS_LATITUDE_REF, l.getLatitude() < 0 ? "S" : "N");
            e.setAttribute(ExifInterface.TAG_GPS_LONGITUDE, degrees(l.getLongitude()));
            e.setAttribute(ExifInterface.TAG_GPS_LONGITUDE_REF, l.getLongitude() < 0 ? "W" : "E");
        }
        if (lens.set("strip") == 1 || !new_) { e.saveAttributes(); return; }
        String now = new java.text.SimpleDateFormat("yyyy:MM:dd HH:mm:ss", java.util.Locale.ROOT).format(new java.util.Date());
        e.setAttribute(ExifInterface.TAG_DATETIME, now);
        e.setAttribute(ExifInterface.TAG_DATETIME_ORIGINAL, now);
        e.setAttribute(ExifInterface.TAG_MAKE, android.os.Build.MANUFACTURER);
        e.setAttribute(ExifInterface.TAG_MODEL, android.os.Build.MODEL);
        CaptureResult r = s.told;
        if (r != null) {
            Long t = r.get(CaptureResult.SENSOR_EXPOSURE_TIME);
            Integer iso = r.get(CaptureResult.SENSOR_SENSITIVITY);
            Float open = r.get(CaptureResult.LENS_APERTURE), far = r.get(CaptureResult.LENS_FOCAL_LENGTH);
            if (t != null) e.setAttribute(ExifInterface.TAG_EXPOSURE_TIME, String.valueOf(t / 1e9));
            if (iso != null) e.setAttribute(ExifInterface.TAG_ISO_SPEED_RATINGS, String.valueOf(iso));
            if (open != null) e.setAttribute(ExifInterface.TAG_F_NUMBER, String.valueOf(open));
            if (far != null) e.setAttribute(ExifInterface.TAG_FOCAL_LENGTH, Math.round(far * 1000) + "/1000");
        }
        e.saveAttributes();
    }

    private static String degrees(double d) {
        d = Math.abs(d);
        int g = (int) d, m = (int) ((d - g) * 60);
        return g + "/1," + m + "/1," + Math.round(((d - g) * 60 - m) * 60 * 1000) + "/1000";
    }

    /** A JPEG without its notes; the colour profile stays. */
    static byte[] bare(byte[] j) {
        java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream(j.length);
        o.write(j, 0, 2);
        int at = 2;
        while (at + 4 <= j.length && j[at] == (byte) 0xff) {
            int kind = j[at + 1] & 0xff, n = 2 + ((j[at + 2] & 0xff) << 8 | j[at + 3] & 0xff);
            if (kind == 0xda || at + n > j.length) break;
            boolean profile = kind == 0xe2 && n > 15 && new String(j, at + 4, 11, java.nio.charset.StandardCharsets.ISO_8859_1).equals("ICC_PROFILE");
            boolean note = kind >= 0xe1 && kind <= 0xef && kind != 0xee || kind == 0xfe;
            if (!note || profile) o.write(j, at, n);
            at += n;
        }
        o.write(j, at, j.length - at);
        return o.toByteArray();
    }

    /** The camera's own JPEG. */
    void jpeg(Image i, Shot s) {
        byte[] b;
        try (i) {
            java.nio.ByteBuffer from = i.getPlanes()[0].getBuffer();
            b = new byte[from.remaining()];
            from.get(b);
        }
        work.execute(() -> { try {
            File f = new File(a.getCacheDir(), "own.jpg");
            Files.write(f.toPath(), lens.set("strip") == 1 ? bare(b) : b);
            // Turned by the camera itself or by its note: that note comes back.
            int way = new ExifInterface(new java.io.ByteArrayInputStream(b)).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1);
            int turn = way == 6 ? 90 : way == 3 ? 180 : way == 8 ? 270 : 0;
            Shot t = new Shot();
            t.turn = turn;
            t.mirror = s.mirror;
            about(f, t, false);
            deliver(Files.readAllBytes(f.toPath()), turn);
            f.delete();
        } catch (Exception e) { android.util.Log.w("leafy", e); a.tell("error\n2"); } finally { end(); } });
    }

    /** What the sensor itself saw, for a computer's darkroom. */
    void raw(Image i, CameraCharacteristics c, TotalCaptureResult r, int turn) {
        work.execute(() -> {
            try (i; DngCreator d = new DngCreator(c, r)) {
                d.setOrientation(exif(turn, false));
                put(name("IMG_") + ".dng", "image/x-adobe-dng", o -> d.writeImage(o, i));
            } catch (Exception e) {
                android.util.Log.w("leafy", e);
                a.tell("error\n2");
            }
        });
    }

    private interface Write { void to(OutputStream o) throws java.io.IOException; }

    private Uri put(String name, String kind, Write w) throws java.io.IOException {
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        v.put(MediaStore.MediaColumns.MIME_TYPE, kind);
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera");
        v.put(MediaStore.MediaColumns.IS_PENDING, 1);
        Uri u = a.getContentResolver().insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
        try (OutputStream o = a.getContentResolver().openOutputStream(u)) {
            w.to(o);
        } catch (java.io.IOException | RuntimeException e) {
            a.getContentResolver().delete(u, null, null);
            throw e;
        }
        v.clear();
        v.put(MediaStore.MediaColumns.IS_PENDING, 0);
        a.getContentResolver().update(u, v, null, null);
        return u;
    }

    private void deliver(byte[] jpeg, int turn) throws java.io.IOException {
        Intent wanted = lens.wanted;
        if (wanted == null) {
            lens.took(put(name("IMG_") + ".jpg", "image/jpeg", o -> o.write(jpeg)));
            a.tell("saved\n");
            return;
        }
        Uri to = wanted.getParcelableExtra(MediaStore.EXTRA_OUTPUT, Uri.class);
        Intent back = new Intent();
        if (to != null) {
            try (OutputStream o = a.getContentResolver().openOutputStream(to)) { o.write(jpeg); }
        } else {
            BitmapFactory.Options small = new BitmapFactory.Options();
            small.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, small);
            small.inJustDecodeBounds = false;
            small.inSampleSize = Integer.highestOneBit(Math.max(1, small.outWidth / 400));
            Bitmap b = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length, small);
            Matrix m = new Matrix();
            m.setRotate(turn);
            back.putExtra("data", Bitmap.createBitmap(b, 0, 0, b.getWidth(), b.getHeight(), m, true));
        }
        a.runOnUiThread(() -> { a.setResult(android.app.Activity.RESULT_OK, back); a.finish(); });
    }

    void stop() { work.shutdown(); }
}
