package org.leafy.app;

import android.content.ContentValues;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.SurfaceTexture;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMetadataRetriever;
import android.media.MediaMuxer;
import android.net.Uri;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLExt;
import android.opengl.EGLSurface;
import android.opengl.GLES11Ext;
import android.opengl.GLES20;
import android.provider.MediaStore;
import android.view.Surface;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/** Makes films and pictures small enough to be sent. */
final class Squeeze extends Part {
    private Uri from;
    private File done;
    private volatile boolean stop, plain;

    /** A coder for `kind`, made by software when the chip's failed before. */
    private MediaCodec coder(String kind, boolean out) throws java.io.IOException {
        if (plain) for (MediaCodecInfo i : new android.media.MediaCodecList(android.media.MediaCodecList.REGULAR_CODECS).getCodecInfos())
            if (i.isEncoder() == out && i.isSoftwareOnly() && java.util.List.of(i.getSupportedTypes()).contains(kind)) return MediaCodec.createByCodecName(i.getName());
        return out ? MediaCodec.createEncoderByType(kind) : MediaCodec.createDecoderByType(kind);
    }


    @Override
    String start(Intent i) {
        Uri u = i.getData() != null ? i.getData() : i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        if (u == null) return null;
        from = u;
        return "file";
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "pick": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"video/*", "image/*"}), 5)); return "";
            case "about": return about();
            case "go": {
                String[] p = arg.split(" ");
                stop = plain = false;
                new Thread(() -> run(Long.parseLong(p[0]), Integer.parseInt(p[1]), p[2].equals("1"))).start();
                return "";
            }
            case "stop": stop = true; return "";
            case "share": {
                open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType(Shared.type(done.getName())).putExtra(Intent.EXTRA_STREAM, Shared.of(a, done)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null));
                return "";
            }
            case "keep": {
                boolean film = done.getName().endsWith(".mp4");
                ContentValues v = new ContentValues();
                v.put(MediaStore.MediaColumns.DISPLAY_NAME, done.getName());
                v.put(MediaStore.MediaColumns.MIME_TYPE, film ? "video/mp4" : "image/jpeg");
                v.put(MediaStore.MediaColumns.RELATIVE_PATH, film ? "Movies/Leafy" : "Pictures/Leafy");
                Uri u = a.getContentResolver().insert(film ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI : MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
                try (OutputStream o = a.getContentResolver().openOutputStream(u)) { java.nio.file.Files.copy(done.toPath(), o); }
                return "1";
            }
            default: return "";
        }
    }

    @Override void result(int code, Intent data) { if (code == 5 && data != null && data.getData() != null) { from = data.getData(); a.tell("open\nfile"); } }

    private boolean film() { String t = a.getContentResolver().getType(from); return t != null && t.startsWith("video/"); }

    /** name, size, film?, width, height, milliseconds. */
    private String about() throws Exception {
        String[] name = {"film"};
        long[] size = {0};
        each(a, from, new String[] {"_display_name", "_size"}, null, null, null, c -> { name[0] = c.getString(0); size[0] = c.getLong(1); });
        if (!film()) {
            android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
            o.inJustDecodeBounds = true;
            try (java.io.InputStream in = a.getContentResolver().openInputStream(from)) { android.graphics.BitmapFactory.decodeStream(in, null, o); }
            return row(name[0], size[0], 0, o.outWidth, o.outHeight, 0).stripTrailing();
        }
        try (MediaMetadataRetriever r = new MediaMetadataRetriever()) {
            r.setDataSource(a, from);
            String w = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH), h = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT), t = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION);
            boolean side = "90".equals(t) || "270".equals(t);
            return row(name[0], size[0], 1, side ? h : w, side ? w : h, r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)).stripTrailing();
        }
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        if (!film()) return picture(a, from, 900);
        try (MediaMetadataRetriever r = new MediaMetadataRetriever()) {
            r.setDataSource(a, from);
            return png(r.getScaledFrameAtTime(1_000_000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 900, 900));
        }
    }

    private void run(long most, int tall, boolean quiet) {
        try {
            String[] f = about().split("\t");
            String name = f[0].replaceAll("\\.[^.]*$", "").replaceAll("[/\\\\]", "_");
            done = new File(a.getCacheDir(), name + (film() ? "_s.mp4" : "_s.jpg"));
            if (film()) {
                // A little under, for the container; once more when the coder took more than it was given.
                double aim = most * 0.955;
                for (int i = 0; i < 3; i++) {
                    try {
                        film((long) aim, tall, quiet, i);
                    } catch (IllegalStateException e) {
                        // The chip's own coder would not take this film: Android's then.
                        if (plain) throw e;
                        android.util.Log.w("leafy", String.valueOf(e));
                        plain = true;
                        film((long) aim, tall, quiet, i);
                    }
                    if (stop) { done.delete(); return; }
                    if (done.length() <= most) break;
                    aim *= most * 0.94 / done.length();
                }
            } else image(most, tall);
            a.tell("done\n" + done.length());
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            a.tell("trouble\n" + e.getMessage());
        }
    }

    private void image(long most, int tall) throws Exception {
        Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(a.getContentResolver(), from), (d, i, s) -> d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE));
        if (tall > 0 && Math.min(b.getWidth(), b.getHeight()) > tall) { float k = tall / (float) Math.min(b.getWidth(), b.getHeight()); b = Bitmap.createScaledBitmap(b, Math.round(b.getWidth() * k), Math.round(b.getHeight() * k), true); }
        while (true) {
            byte[] best = null;
            for (int lo = 35, hi = 95; lo <= hi; ) {
                int q = (lo + hi) / 2;
                ByteArrayOutputStream o = new ByteArrayOutputStream();
                b.compress(Bitmap.CompressFormat.JPEG, q, o);
                if (o.size() <= most) { best = o.toByteArray(); lo = q + 1; } else hi = q - 1;
            }
            if (best != null) { java.nio.file.Files.write(done.toPath(), best); return; }
            b = Bitmap.createScaledBitmap(b, Math.max(1, b.getWidth() * 3 / 4), Math.max(1, b.getHeight() * 3 / 4), true);
        }
    }

    // ------------------------------------------------------------ film

    private static int number(MediaFormat f, String k, int or) { return f.containsKey(k) ? f.getInteger(k) : or; }

    private static int track(MediaExtractor x, String kind) {
        for (int i = 0; i < x.getTrackCount(); i++) if (x.getTrackFormat(i).getString(MediaFormat.KEY_MIME).startsWith(kind)) return i;
        return -1;
    }

    private void film(long most, int tall, boolean quiet, int round) throws Exception {
        MediaExtractor v = new MediaExtractor(), s = new MediaExtractor();
        v.setDataSource(a, from, null);
        s.setDataSource(a, from, null);
        int vt = track(v, "video/"), st = quiet ? -1 : track(s, "audio/");
        v.selectTrack(vt);
        MediaFormat in = v.getTrackFormat(vt);
        int w = in.getInteger(MediaFormat.KEY_WIDTH), h = in.getInteger(MediaFormat.KEY_HEIGHT), turn = number(in, MediaFormat.KEY_ROTATION, 0);
        long us = in.getLong(MediaFormat.KEY_DURATION);
        int fps = Math.min(60, Math.max(10, number(in, MediaFormat.KEY_FRAME_RATE, 30)));
        double seconds = Math.max(0.5, us / 1e6);
        int voice = st < 0 ? 0 : (int) Math.max(32_000, Math.min(128_000, most * 8 / seconds * 0.12));
        long rate = Math.max(60_000, (long) (most * 8 / seconds) - voice);
        // As many points as the bits can feed.
        double k = Math.min(1, Math.sqrt(rate / (0.055 * w * h * fps)));
        if (tall > 0) k = Math.min(k, tall / (double) Math.min(w, h));
        k = Math.max(k, Math.min(1, 144.0 / Math.min(w, h)));
        int ow = Math.max(16, (int) Math.round(w * k / 16) * 16), oh = Math.max(16, (int) Math.round(h * k / 16) * 16);
        // More bits than the film itself had would be for nothing.
        rate = Math.min(rate, (long) (ow * (double) oh * fps * 0.16));
        MediaMuxer mux = new MediaMuxer(done.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        MediaCodec out = null, dec = null;
        Gl gl = null;
        try {
            mux.setOrientationHint(turn);
            // The sound goes first into a file of its own in memory order: its format has to be known before the muxer starts.
            java.util.List<Bit> sound = new java.util.ArrayList<>();
            MediaFormat sf = st < 0 ? null : sound(s, st, voice, sound);
            MediaFormat f = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, ow, oh);
            f.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
            f.setInteger(MediaFormat.KEY_BIT_RATE, (int) Math.min(rate, 40_000_000));
            f.setInteger(MediaFormat.KEY_FRAME_RATE, fps);
            f.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 4);
            f.setInteger(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR);
            out = coder(MediaFormat.MIMETYPE_VIDEO_AVC, true);
            out.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            gl = new Gl(out.createInputSurface(), ow, oh);
            out.start();
            in.setInteger(MediaFormat.KEY_ROTATION, 0);
            dec = coder(in.getString(MediaFormat.KEY_MIME), false);
            dec.configure(in, gl.surface, null, 0);
            dec.start();
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            boolean fed = false, read = false;
            int to = -1, so = -1, told = -1;
            while (!stop) {
                if (!fed) {
                    int i = dec.dequeueInputBuffer(2000);
                    if (i >= 0) {
                        int n = v.readSampleData(dec.getInputBuffer(i), 0);
                        if (n < 0) { dec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); fed = true; }
                        else { dec.queueInputBuffer(i, 0, n, v.getSampleTime(), 0); v.advance(); }
                    }
                }
                if (!read) {
                    int i = dec.dequeueOutputBuffer(b, 2000);
                    if (i >= 0) {
                        boolean show = b.size > 0;
                        dec.releaseOutputBuffer(i, show);
                        if (show) {
                            gl.draw(b.presentationTimeUs * 1000);
                            int p = (int) Math.min(99, b.presentationTimeUs * 100 / Math.max(1, us));
                            if (p != told) { told = p; a.tell("at\n" + p + " " + round); }
                        }
                        if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) { read = true; out.signalEndOfInputStream(); }
                    }
                }
                for (int i; (i = out.dequeueOutputBuffer(b, 0)) != MediaCodec.INFO_TRY_AGAIN_LATER; ) {
                    if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                        to = mux.addTrack(out.getOutputFormat());
                        if (sf != null) so = mux.addTrack(sf);
                        mux.start();
                        for (Bit x : sound) mux.writeSampleData(so, ByteBuffer.wrap(x.data), x.info);
                    } else if (i >= 0) {
                        if (b.size > 0 && (b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) mux.writeSampleData(to, out.getOutputBuffer(i), b);
                        out.releaseOutputBuffer(i, false);
                        if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) { mux.stop(); return; }
                    }
                }
            }
        } finally {
            if (dec != null) dec.release();
            if (gl != null) gl.end();
            if (out != null) out.release();
            v.release();
            s.release();
            try { mux.release(); } catch (IllegalStateException e) { /* Nothing was written. */ }
        }
    }

    private record Bit(byte[] data, MediaCodec.BufferInfo info) {}

    /** The film's sound as AAC of `rate`; its format, and the pieces. */
    private MediaFormat sound(MediaExtractor x, int track, int rate, java.util.List<Bit> into) throws Exception {
        x.selectTrack(track);
        MediaFormat in = x.getTrackFormat(track);
        MediaCodec dec = MediaCodec.createDecoderByType(in.getString(MediaFormat.KEY_MIME)), out = null;
        MediaFormat made = null;
        try {
            dec.configure(in, null, null, 0);
            dec.start();
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            boolean fed = false;
            int channels = 2, hz = 44100;
            while (!stop) {
                if (!fed) {
                    int i = dec.dequeueInputBuffer(1000);
                    if (i >= 0) {
                        int n = x.readSampleData(dec.getInputBuffer(i), 0);
                        if (n < 0) { dec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); fed = true; }
                        else { dec.queueInputBuffer(i, 0, n, x.getSampleTime(), 0); x.advance(); }
                    }
                }
                int i = dec.dequeueOutputBuffer(b, 1000);
                if (i >= 0) {
                    if (out == null) {
                        MediaFormat pcm = dec.getOutputFormat();
                        channels = pcm.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
                        hz = pcm.getInteger(MediaFormat.KEY_SAMPLE_RATE);
                        MediaFormat f = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, hz, channels);
                        f.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
                        f.setInteger(MediaFormat.KEY_BIT_RATE, rate);
                        out = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC);
                        out.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
                        out.start();
                    }
                    ByteBuffer d = dec.getOutputBuffer(i);
                    boolean last = (b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
                    long t = b.presentationTimeUs;
                    d.position(b.offset);
                    d.limit(b.offset + b.size);
                    while (d.hasRemaining() || last) {
                        int j = out.dequeueInputBuffer(1000);
                        made = drain(out, into, made);
                        if (j < 0) continue;
                        ByteBuffer e = out.getInputBuffer(j);
                        int n = Math.min(e.remaining(), d.remaining()), end = d.limit();
                        d.limit(d.position() + n);
                        e.put(d);
                        d.limit(end);
                        boolean ends = last && !d.hasRemaining();
                        out.queueInputBuffer(j, 0, n, t, ends ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                        t += n * 500_000L / channels / hz;
                        if (ends) break;
                    }
                    dec.releaseOutputBuffer(i, false);
                    if (last) {
                        while (!stop && (into.isEmpty() || (into.get(into.size() - 1).info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) == 0)) made = drain(out, into, made);
                        into.removeIf(z -> z.data.length == 0);
                        return made;
                    }
                }
                if (out != null) made = drain(out, into, made);
            }
            return made;
        } finally {
            dec.release();
            if (out != null) out.release();
        }
    }

    private static MediaFormat drain(MediaCodec out, java.util.List<Bit> into, MediaFormat made) {
        MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
        for (int i; (i = out.dequeueOutputBuffer(b, 0)) != MediaCodec.INFO_TRY_AGAIN_LATER; ) {
            if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) made = out.getOutputFormat();
            else if (i >= 0) {
                if ((b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) {
                    byte[] d = new byte[b.size];
                    ByteBuffer from = out.getOutputBuffer(i);
                    from.position(b.offset);
                    from.get(d);
                    MediaCodec.BufferInfo c = new MediaCodec.BufferInfo();
                    c.set(0, b.size, b.presentationTimeUs, b.flags);
                    into.add(new Bit(d, c));
                }
                out.releaseOutputBuffer(i, false);
            }
        }
        return made;
    }

    /** Draws the decoder's frames, scaled, into the coder. */
    private static final class Gl implements SurfaceTexture.OnFrameAvailableListener {
        final Surface surface;
        private final SurfaceTexture tex;
        private final EGLDisplay d;
        private final EGLContext c;
        private final EGLSurface s;
        private final Surface to;
        private final int program;
        private final Semaphore ready = new Semaphore(0);
        private final android.os.HandlerThread hear = new android.os.HandlerThread("frames");
        private final java.nio.FloatBuffer quad = ByteBuffer.allocateDirect(32).order(ByteOrder.nativeOrder()).asFloatBuffer();

        Gl(Surface to, int w, int h) {
            this.to = to;
            d = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
            EGL14.eglInitialize(d, new int[1], 0, new int[1], 0);
            EGLConfig[] cfg = new EGLConfig[1];
            EGL14.eglChooseConfig(d, new int[] {EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGLExt.EGL_RECORDABLE_ANDROID, 1, EGL14.EGL_NONE}, 0, cfg, 0, 1, new int[1], 0);
            c = EGL14.eglCreateContext(d, cfg[0], EGL14.EGL_NO_CONTEXT, new int[] {EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE}, 0);
            s = EGL14.eglCreateWindowSurface(d, cfg[0], to, new int[] {EGL14.EGL_NONE}, 0);
            EGL14.eglMakeCurrent(d, s, s, c);
            program = GLES20.glCreateProgram();
            for (Object[] p : new Object[][] {{GLES20.GL_VERTEX_SHADER, "attribute vec2 a; uniform mat4 m; varying vec2 u; void main() { gl_Position = vec4(a, 0., 1.); u = (m * vec4(a * .5 + .5, 0., 1.)).xy; }"},
                {GLES20.GL_FRAGMENT_SHADER, "#extension GL_OES_EGL_image_external : require\nprecision mediump float; varying vec2 u; uniform samplerExternalOES t; void main() { gl_FragColor = texture2D(t, u); }"}}) {
                int x = GLES20.glCreateShader((int) p[0]);
                GLES20.glShaderSource(x, (String) p[1]);
                GLES20.glCompileShader(x);
                GLES20.glAttachShader(program, x);
            }
            GLES20.glBindAttribLocation(program, 0, "a");
            GLES20.glLinkProgram(program);
            int[] t = new int[1];
            GLES20.glGenTextures(1, t, 0);
            GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, t[0]);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
            GLES20.glViewport(0, 0, w, h);
            quad.put(new float[] {-1, -1, 1, -1, -1, 1, 1, 1}).position(0);
            hear.start();
            tex = new SurfaceTexture(t[0]);
            tex.setOnFrameAvailableListener(this, new android.os.Handler(hear.getLooper()));
            surface = new Surface(tex);
        }

        @Override public void onFrameAvailable(SurfaceTexture x) { ready.release(); }

        void draw(long ns) throws InterruptedException {
            if (!ready.tryAcquire(3, TimeUnit.SECONDS)) throw new IllegalStateException("no frame");
            float[] m = new float[16];
            tex.updateTexImage();
            tex.getTransformMatrix(m);
            GLES20.glUseProgram(program);
            GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(program, "m"), 1, false, m, 0);
            GLES20.glEnableVertexAttribArray(0);
            GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 0, quad);
            GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4);
            EGLExt.eglPresentationTimeANDROID(d, s, ns);
            EGL14.eglSwapBuffers(d, s);
        }

        void end() {
            surface.release();
            tex.release();
            hear.quitSafely();
            EGL14.eglMakeCurrent(d, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
            EGL14.eglDestroySurface(d, s);
            EGL14.eglDestroyContext(d, c);
            to.release();
        }
    }
}
