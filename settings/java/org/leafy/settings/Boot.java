package org.leafy.settings;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.Movie;
import android.graphics.Paint;
import android.graphics.Path;
import android.media.MediaMetadataRetriever;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipOutputStream;

/** What the phone shows while it starts, as Android's own archive of frames. leafyd puts it in its place. */
final class Boot {
    private static final int MOST = 120;

    static File file(Context c, boolean own) { return new File(c.getFilesDir(), own ? "boot-own.zip" : "boot-leafy.zip"); }

    /** The archive must not be pressed: Android reads the frames where they lie. */
    private static final class Pack implements AutoCloseable {
        private final File to, part;
        private final ZipOutputStream z;

        Pack(File to, int w, int h, int fps, String parts) throws IOException {
            this.to = to;
            part = new File(to.getPath() + ".new");
            z = new ZipOutputStream(new FileOutputStream(part));
            z.setMethod(ZipOutputStream.STORED);
            add("desc.txt", (w + " " + h + " " + fps + "\n" + parts + "\n").getBytes(StandardCharsets.US_ASCII));
        }

        private void add(String name, byte[] b) throws IOException {
            ZipEntry e = new ZipEntry(name);
            CRC32 k = new CRC32();
            k.update(b);
            e.setSize(b.length);
            e.setCompressedSize(b.length);
            e.setCrc(k.getValue());
            z.putNextEntry(e);
            z.write(b);
            z.closeEntry();
        }

        void frame(int part, int n, Bitmap b, boolean photo) throws IOException {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            b.compress(photo ? Bitmap.CompressFormat.JPEG : Bitmap.CompressFormat.PNG, 90, o);
            add(String.format(java.util.Locale.ROOT, "part%d/%04d.%s", part, n, photo ? "jpg" : "png"), o.toByteArray());
        }

        void done() throws IOException {
            z.close();
            if (!part.renameTo(to)) throw new IOException("boot animation");
        }

        @Override public void close() throws IOException {
            z.close();
            part.delete();
        }
    }

    /** Leafy's sign on its grid of 24. */
    private static Path leaf() {
        Path p = new Path();
        p.moveTo(6.05f, 8.05f);
        p.rCubicTo(-2.73f, 2.73f, -2.73f, 7.15f, -.02f, 9.88f);
        p.rCubicTo(1.47f, -3.4f, 4.09f, -6.24f, 7.36f, -7.93f);
        p.rCubicTo(-2.71f, 2.45f, -4.8f, 5.67f, -6.08f, 9.41f);
        p.cubicTo(10.32f, 21.77f, 14.7f, 21.1f, 17.6f, 17.6f);
        p.cubicTo(21.9f, 12.24f, 21, 3, 21, 3);
        p.rCubicTo(0, 0, -9.24f, -.9f, -14.95f, 5.05f);
        p.close();
        return p;
    }

    /** The leaf grows from its stem, then sways until the phone is ready. */
    static void leafy(Context c) throws IOException {
        android.util.DisplayMetrics d = c.getResources().getDisplayMetrics();
        int side = Math.min(d.widthPixels, d.heightPixels) * 2 / 5 / 2 * 2;
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(c.getColor(android.R.color.system_accent1_300));
        p.setStyle(Paint.Style.FILL_AND_STROKE);
        p.setStrokeWidth(1.2f);
        p.setStrokeJoin(Paint.Join.ROUND);
        Path leaf = leaf();
        try (Pack z = new Pack(file(c, false), side, side, 60, "c 1 0 part0\np 0 0 part1")) {
            Bitmap b = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
            Canvas k = new Canvas(b);
            for (int part = 0; part < 2; part++) {
                int n = part == 0 ? 54 : 150;
                for (int i = 0; i < n; i++) {
                    double t = i / 60.0;
                    // A spring: past its size once, and there.
                    float size = part == 0 ? (float) (1 - Math.exp(-7.5 * t) * (Math.cos(9 * t) + 7.5 / 9 * Math.sin(9 * t))) : 1;
                    if (part == 0 && i == 0) size = 0;
                    float turn = part == 0 ? -50 * (1 - Math.min(1.05f, size)) : (float) (Math.sin(2 * Math.PI * i / n) * 5);
                    b.eraseColor(Color.TRANSPARENT);
                    k.save();
                    k.scale(side / 30f, side / 30f);
                    k.translate(3, 3);
                    k.rotate(turn, 6.5f, 19);
                    k.scale(size, size, 6.5f, 19);
                    if (size > 0.004f) k.drawPath(leaf, p);
                    k.restore();
                    z.frame(part, i, b, false);
                }
            }
            z.done();
        }
    }

    /** A picture, a GIF, a film, or a ready archive of frames. */
    static void own(Context c, File from) throws IOException {
        byte[] head = new byte[4];
        try (var in = Files.newInputStream(from.toPath())) { in.read(head); }
        File to = file(c, true);
        if (head[0] == 'P' && head[1] == 'K') {
            try (ZipFile z = new ZipFile(from)) {
                ZipEntry d = z.getEntry("desc.txt");
                if (d == null) throw new IOException("no desc.txt");
                for (ZipEntry e : java.util.Collections.list(z.entries())) if (!e.isDirectory() && e.getMethod() != ZipEntry.STORED) throw new IOException("pressed frames");
            }
            File part = new File(to.getPath() + ".new");
            Files.copy(from.toPath(), part.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            if (!part.renameTo(to)) throw new IOException("boot animation");
            return;
        }
        android.util.DisplayMetrics d = c.getResources().getDisplayMetrics();
        int w = Math.min(d.widthPixels, d.heightPixels), h = Math.max(d.widthPixels, d.heightPixels);
        if (head[0] == 'G' && head[1] == 'I') {
            Movie m = Movie.decodeFile(from.getPath());
            if (m == null || m.width() <= 0) throw new IOException("gif");
            int fps = 25, long_ = Math.max(1, m.duration()), n = Math.min(MOST, Math.max(1, long_ * fps / 1000));
            float k = Math.min((float) Math.min(w, 720) / m.width(), (float) Math.min(h, 1280) / m.height());
            Bitmap b = Bitmap.createBitmap(Math.max(2, Math.round(m.width() * k)), Math.max(2, Math.round(m.height() * k)), Bitmap.Config.ARGB_8888);
            Canvas v = new Canvas(b);
            try (Pack z = new Pack(to, b.getWidth(), b.getHeight(), fps, "p 0 0 part0")) {
                for (int i = 0; i < n; i++) {
                    b.eraseColor(Color.BLACK);
                    v.save();
                    v.scale(k, k);
                    m.setTime(i * 1000 / fps % long_);
                    m.draw(v, 0, 0);
                    v.restore();
                    z.frame(0, i, b, true);
                }
                z.done();
            }
            return;
        }
        Bitmap still = null;
        try {
            still = ImageDecoder.decodeBitmap(ImageDecoder.createSource(from), (x, info, s) -> {
                x.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                float k = Math.min(1, Math.min((float) w / info.getSize().getWidth(), (float) h / info.getSize().getHeight()));
                x.setTargetSize(Math.max(1, (int) (info.getSize().getWidth() * k)), Math.max(1, (int) (info.getSize().getHeight() * k)));
            });
        } catch (IOException e) {
            // A film, perhaps.
        }
        if (still != null) {
            int fade = 24;
            Bitmap b = Bitmap.createBitmap(still.getWidth(), still.getHeight(), Bitmap.Config.ARGB_8888);
            Canvas v = new Canvas(b);
            Paint p = new Paint();
            try (Pack z = new Pack(to, b.getWidth(), b.getHeight(), 30, "c 1 0 part0\np 0 30 part1")) {
                for (int i = 1; i <= fade; i++) {
                    b.eraseColor(Color.BLACK);
                    float t = (float) i / fade;
                    p.setAlpha(Math.round(255 * t * t * (3 - 2 * t)));
                    v.drawBitmap(still, 0, 0, p);
                    z.frame(0, i, b, true);
                }
                z.frame(1, 0, b, true);
                z.done();
            }
            return;
        }
        try (MediaMetadataRetriever r = new MediaMetadataRetriever()) {
            r.setDataSource(from.getPath());
            long ms = Long.parseLong(r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION));
            int fps = 24, n = (int) Math.max(1, Math.min(MOST, ms * fps / 1000));
            Pack z = null;
            try {
                for (int i = 0; i < n; i++) {
                    Bitmap b = r.getScaledFrameAtTime(i * 1_000_000L / fps, MediaMetadataRetriever.OPTION_CLOSEST, Math.min(w, 720), Math.min(h, 1600));
                    if (b == null) continue;
                    if (z == null) z = new Pack(to, b.getWidth(), b.getHeight(), fps, "p 0 0 part0");
                    z.frame(0, i, b, true);
                }
                if (z == null) throw new IOException("film without pictures");
                z.done();
            } finally {
                if (z != null) z.close();
            }
        } catch (RuntimeException e) {
            throw new IOException(e);
        }
    }

    private Boot() {}
}
