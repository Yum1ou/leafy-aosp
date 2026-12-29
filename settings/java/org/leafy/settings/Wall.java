package org.leafy.settings;

import android.app.WallpaperColors;
import android.app.WallpaperManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.database.ContentObserver;
import android.graphics.Bitmap;
import android.graphics.SurfaceTexture;
import android.graphics.drawable.AnimatedImageDrawable;
import android.graphics.drawable.Drawable;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.media.AudioManager;
import android.media.MediaPlayer;
import android.media.audiofx.Visualizer;
import android.opengl.GLES11Ext;
import android.opengl.GLES30;
import android.opengl.GLSurfaceView;
import android.opengl.GLUtils;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.service.wallpaper.WallpaperService;
import android.view.Choreographer;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import java.io.File;
import java.nio.file.Files;
import java.util.Map;
import java.util.TreeMap;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/** The wallpaper with something going on in front of it, or a film as one. */
public final class Wall extends WallpaperService {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    /** The picture under the effect. */
    static File base(Context c) { return new File(c.getFilesDir(), "wall.img"); }
    /** The film or moving picture somebody chose. */
    static File film(Context c) { return new File(c.getFilesDir(), "wall.film"); }

    static boolean ours(WallpaperManager m) {
        android.app.WallpaperInfo i = m.getWallpaperInfo();
        return i != null && i.getServiceName().equals(Wall.class.getName());
    }

    static Map<String, String> settings(Context c) {
        Map<String, String> v = new TreeMap<>(Defaults.ALL);
        v.putAll(Store.read(c, "leafy.conf"));
        return v;
    }

    /** The system's wallpaper as the settings want it. */
    static synchronized void sync(Context c) {
        WallpaperManager m = c.getSystemService(WallpaperManager.class);
        String want = settings(c).get("wall.effect");
        boolean on = !want.equals("none") && (!want.equals("film") || film(c).exists());
        try {
            if (on && !ours(m)) {
                // Somebody else's moving wallpaper is not a picture to put anything on.
                if (m.getWallpaperInfo() == null) {
                    Bitmap b = Ground.wallpaper(c, 1440, 3200);
                    File part = new File(c.getFilesDir(), "wall.new");
                    try (java.io.FileOutputStream out = new java.io.FileOutputStream(part)) { b.compress(Bitmap.CompressFormat.WEBP_LOSSY, 97, out); }
                    part.renameTo(base(c));
                }
                WallpaperManager.class.getMethod("setWallpaperComponent", ComponentName.class).invoke(m, new ComponentName(c, Wall.class));
            } else if (!on && ours(m)) {
                if (base(c).exists()) try (java.io.InputStream in = Files.newInputStream(base(c).toPath())) { m.setStream(in, null, true, WallpaperManager.FLAG_SYSTEM); } else m.clear(WallpaperManager.FLAG_SYSTEM);
            }
        } catch (ReflectiveOperationException | java.io.IOException | RuntimeException e) {
            android.util.Log.w("leafy", "wallpaper", e);
        }
    }

    @Override public Engine onCreateEngine() { return new Scene(); }

    @Override
    public void onDestroy() {
        super.onDestroy();
        // A new picture was chosen while an effect is on: the effect goes on over it.
        Context c = getApplicationContext();
        MAIN.postDelayed(() -> new Thread(() -> { sync(c); Hands.changed(c); }).start(), 1200);
    }

    final class Scene extends Engine implements GLSurfaceView.Renderer, SensorEventListener, Choreographer.FrameCallback {
        private View view;
        private final float[][] touch = new float[4][];
        private int next;
        private volatile Map<String, String> set = settings(Wall.this);
        private volatile boolean fresh = true;
        private boolean seen, saver;
        private float tiltX, tiltY, wantX, wantY;
        private volatile float bass, high;
        private float bassNow, highNow;
        private Visualizer ear;
        private long born = SystemClock.uptimeMillis(), last;
        private int program, picture, filmTex;
        private float w = 1, h = 1, picW = 1, picH = 1;
        private String kind = "";
        private SurfaceTexture filmFrom;
        private MediaPlayer player;
        private AnimatedImageDrawable gif;
        private Surface gifTo;
        private final float[] turn = new float[16];
        private final ContentObserver watch = new ContentObserver(MAIN) {
            @Override public void onChange(boolean self) {
                Map<String, String> now = settings(Wall.this);
                boolean other = !now.get("wall.effect").equals(set.get("wall.effect"));
                set = now;
                if (other) fresh = true;
                if (saver) beat();
                senses();
            }
        };
        private final BroadcastReceiver power = new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) { saver = c.getSystemService(PowerManager.class).isPowerSaveMode(); beat(); }
        };

        /** Saving stops it, unless the user wants it to go on. */
        private boolean resting() { return saver && !"false".equals(set.get("saver.wall")); }

        /** GLSurfaceView draws where its holder says; here that is the wallpaper. */
        final class View extends GLSurfaceView {
            View() { super(Wall.this); }
            @Override public SurfaceHolder getHolder() { return Scene.this.getSurfaceHolder(); }
            void end() { super.onDetachedFromWindow(); }
        }

        @Override
        public void onCreate(SurfaceHolder s) {
            super.onCreate(s);
            view = new View();
            view.setEGLContextClientVersion(3);
            view.setEGLConfigChooser(8, 8, 8, 0, 0, 0);
            view.setPreserveEGLContextOnPause(true);
            view.setRenderer(this);
            view.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
            setTouchEventsEnabled(true);
            setOffsetNotificationsEnabled(false);
            getContentResolver().registerContentObserver(Store.URI, true, watch);
            registerReceiver(power, new IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED));
            saver = getSystemService(PowerManager.class).isPowerSaveMode();
        }

        @Override
        public void onDestroy() {
            getContentResolver().unregisterContentObserver(watch);
            unregisterReceiver(power);
            seen = false;
            onAmbientModeChanged(false, 0);
            senses();
            stopFilm();
            view.end();
            super.onDestroy();
        }

        private boolean told;

        @Override
        public void onVisibilityChanged(boolean on) {
            seen = on;
            senses();
            // Android keeps the colours it once heard, over restarts and updates of ours.
            if (on && !told) { told = true; notifyColorsChanged(); }
            if (on) { view.onResume(); view.requestRender(); beat(); } else view.onPause();
            if (player != null) try { if (on) player.start(); else player.pause(); } catch (IllegalStateException e) { /* Not ready yet. */ }
            if (gif != null) { if (on) gif.start(); else gif.stop(); }
        }

        /** The always-on display: slowly, and only while the phone is moved or music plays. */
        private volatile boolean ambient;
        private boolean awake;
        private long stirred;
        private float[] pull;
        private PowerManager.WakeLock hold;
        private final SensorEventListener moved = new SensorEventListener() {
            @Override public void onSensorChanged(SensorEvent e) {
                float[] v = e.values.clone();
                if (pull != null && Math.abs(v[0] - pull[0]) + Math.abs(v[1] - pull[1]) + Math.abs(v[2] - pull[2]) > 0.6f) stir();
                if (pull == null) pull = v;
                else for (int i = 0; i < 3; i++) pull[i] += (v[i] - pull[i]) * 0.3f;
            }
            @Override public void onAccuracyChanged(Sensor s, int a) {}
        };
        /** Wakes the phone by itself, where there is such a sensor. */
        private final android.hardware.TriggerEventListener picked = new android.hardware.TriggerEventListener() {
            @Override public void onTrigger(android.hardware.TriggerEvent e) { stir(); }
        };
        private final AudioManager.AudioPlaybackCallback plays = new AudioManager.AudioPlaybackCallback() {
            @Override public void onPlaybackConfigChanged(java.util.List<android.media.AudioPlaybackConfiguration> all) { if (!all.isEmpty()) stir(); }
        };

        /** Android's own call; not in what apps are built with. */
        public void onAmbientModeChanged(boolean on, long takes) {
            boolean want = on && on("aod.wall") && on("aod.wall_moves");
            if (ambient == want) return;
            ambient = want;
            SensorManager m = getSystemService(SensorManager.class);
            AudioManager a = getSystemService(AudioManager.class);
            if (want) {
                pull = null;
                Sensor s = m.getDefaultSensor(Sensor.TYPE_ACCELEROMETER);
                if (s != null) m.registerListener(moved, s, SensorManager.SENSOR_DELAY_NORMAL);
                a.registerAudioPlaybackCallback(plays, MAIN);
                stir();
            } else {
                m.unregisterListener(moved);
                for (int t : TRIGGERS) if (m.getDefaultSensor(t) != null) m.cancelTriggerSensor(picked, m.getDefaultSensor(t));
                a.unregisterAudioPlaybackCallback(plays);
                still();
                beat();
            }
        }

        private static final int[] TRIGGERS = {Sensor.TYPE_MOTION_DETECT, Sensor.TYPE_SIGNIFICANT_MOTION};

        private void stir() {
            stirred = SystemClock.uptimeMillis();
            if (!ambient || awake) return;
            awake = true;
            if (hold == null) hold = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "leafy:wallpaper");
            tell(true);
            beat();
        }

        /** True as long as there is a reason to move. */
        private boolean lively() {
            long now = SystemClock.uptimeMillis();
            if (now - stirred < 4000) {
                if (!hold.isHeld() || now % 5000 < 60) hold.acquire(10_000);
                return true;
            }
            if (getSystemService(AudioManager.class).isMusicActive()) {
                stirred = now - 2000;
                return true;
            }
            still();
            SensorManager m = getSystemService(SensorManager.class);
            for (int t : TRIGGERS) if (m.getDefaultSensor(t) != null) m.requestTriggerSensor(picked, m.getDefaultSensor(t));
            return false;
        }

        private void still() {
            if (hold != null && hold.isHeld()) hold.release();
            if (!awake) return;
            awake = false;
            tell(false);
        }

        /** The screen of a sleeping phone shows what changes only when asked to. */
        private void tell(boolean on) { sendBroadcast(new Intent("org.leafy.AOD").setPackage("com.android.systemui").putExtra("on", on)); }

        private boolean on(String k) { return "true".equals(set.get(k)); }
        private float number(String k) { try { return Float.parseFloat(set.get(k)); } catch (RuntimeException e) { return 1; } }

        /** Only what is wanted listens, and only while it can be seen. */
        private void senses() {
            SensorManager m = getSystemService(SensorManager.class);
            m.unregisterListener(this);
            Sensor g = m.getDefaultSensor(Sensor.TYPE_GRAVITY);
            if (seen && on("wall.tilt") && g != null) m.registerListener(this, g, SensorManager.SENSOR_DELAY_UI);
            boolean hear = seen && on("wall.music") && checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED;
            if (hear && ear == null) {
                try {
                    ear = new Visualizer(0);
                    ear.setCaptureSize(256);
                    ear.setDataCaptureListener(new Visualizer.OnDataCaptureListener() {
                        @Override public void onWaveFormDataCapture(Visualizer v, byte[] b, int rate) {}
                        @Override public void onFftDataCapture(Visualizer v, byte[] f, int rate) {
                            float low = 0, top = 0;
                            for (int i = 1; i < 5; i++) low = Math.max(low, (float) Math.hypot(f[2 * i], f[2 * i + 1]));
                            for (int i = 12; i < 60; i++) top = Math.max(top, (float) Math.hypot(f[2 * i], f[2 * i + 1]));
                            bass = Math.min(1, low / 110);
                            high = Math.min(1, top / 60);
                        }
                    }, Math.min(20_000, Visualizer.getMaxCaptureRate()), false, true);
                    ear.setEnabled(true);
                } catch (RuntimeException e) {
                    ear = null;
                }
            } else if (!hear && ear != null) {
                ear.release();
                ear = null;
                bass = high = 0;
            }
        }

        @Override public void onSensorChanged(SensorEvent e) { wantX = Math.max(-1, Math.min(1, -e.values[0] / 6)); wantY = Math.max(-1, Math.min(1, (e.values[1] - 6) / 6)); }
        @Override public void onAccuracyChanged(Sensor s, int a) {}

        @Override
        public void onTouchEvent(MotionEvent e) {
            if (!on("wall.touch") || e.getActionMasked() != MotionEvent.ACTION_DOWN && e.getActionMasked() != MotionEvent.ACTION_MOVE) return;
            float[] prev = touch[(next + 3) % 4];
            float now = (SystemClock.uptimeMillis() - born) / 1000f;
            // A finger that moves leaves a trail, not a carpet.
            if (e.getActionMasked() == MotionEvent.ACTION_MOVE && prev != null && now - prev[2] < 0.12f) return;
            touch[next] = new float[] {e.getX(), e.getY(), now};
            next = (next + 1) % 4;
        }

        private boolean beating;
        private void beat() {
            if (beating || !seen) return;
            beating = true;
            Choreographer.getInstance().postFrameCallback(this);
        }

        private volatile boolean under;
        private volatile boolean locked;
        private float gain = 1;
        private long asked;

        /** Leafy's apps and home screen say which of them stands in front. */
        @Override
        public android.os.Bundle onCommand(String action, int x, int y, int z, android.os.Bundle extras, boolean answer) {
            if (action.startsWith("org.leafy.")) under = action.endsWith("app");
            return null;
        }

        @Override
        public void doFrame(long nanos) {
            beating = false;
            if (!seen || ambient && !lively()) return;
            long now = nanos / 1_000_000;
            if (under && now - asked > 1000) {
                asked = now;
                locked = getSystemService(android.app.KeyguardManager.class).isKeyguardLocked();
            }
            // Behind the blur of an app few frames are enough.
            float most = number("wall.fps");
            long gap = (long) (1000 / Math.max(10, under && !locked ? Math.min(most, number("wall.apps_fps")) : most));
            if (ambient) gap = Math.max(gap, (long) (1000 / Math.max(10, number("aod.fps"))));
            if (now - last >= gap - 3) { last = now; view.requestRender(); }
            // Saving: a picture that stands still.
            if (!resting()) beat();
        }

        @Override
        public WallpaperColors onComputeColors() {
            try {
                Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(base(Wall.this)), (d, i, s) -> { d.setTargetSampleSize(8); d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE); });
                WallpaperColors c = WallpaperColors.fromBitmap(b);
                // The home screen reads this bit: dark icons go where the status bar lies on something bright.
                Bitmap few = Bitmap.createScaledBitmap(Bitmap.createBitmap(b, 0, 0, b.getWidth(), Math.max(1, b.getHeight() / 24)), 16, 2, true).copy(Bitmap.Config.ARGB_8888, false);
                float sum = 0;
                for (int i = 0; i < 32; i++) sum += few.getColor(i % 16, i / 16).luminance();
                return new WallpaperColors(c.getPrimaryColor(), c.getSecondaryColor(), c.getTertiaryColor(), c.getColorHints() | (sum / 32 > 0.45f ? 1 << 16 : 0));
            } catch (java.io.IOException | RuntimeException e) {
                return null;
            }
        }

        // ------------------------------------------------------------ on the GL thread

        @Override
        public void onSurfaceCreated(GL10 x, EGLConfig c) {
            program = 0;
            picture = filmTex = 0;
            fresh = true;
        }

        @Override public void onSurfaceChanged(GL10 x, int width, int height) { w = width; h = height; GLES30.glViewport(0, 0, width, height); }

        private void stopFilm() {
            if (player != null) player.release();
            if (gif != null) gif.stop();
            if (gifTo != null) gifTo.release();
            if (filmFrom != null) filmFrom.release();
            player = null; gif = null; gifTo = null; filmFrom = null;
        }

        private int shader(int type, String text) {
            int s = GLES30.glCreateShader(type);
            GLES30.glShaderSource(s, text);
            GLES30.glCompileShader(s);
            int[] ok = {0};
            GLES30.glGetShaderiv(s, GLES30.GL_COMPILE_STATUS, ok, 0);
            if (ok[0] == 0) android.util.Log.e("leafy", "wall: " + GLES30.glGetShaderInfoLog(s));
            return s;
        }

        private void prepare() {
            fresh = false;
            kind = set.get("wall.effect");
            boolean film = kind.equals("film");
            String theirs = Effects.desktop(Wall.this, kind.equals("snow") || kind.equals("rain") || kind.equals("stars") || kind.equals("fireflies") || kind.equals("aurora") || kind.equals("shapes") || kind.equals("dots") ? "" : kind);
            if (program != 0) GLES30.glDeleteProgram(program);
            program = GLES30.glCreateProgram();
            GLES30.glAttachShader(program, shader(GLES30.GL_VERTEX_SHADER, "#version 300 es\nvoid main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0); }"));
            GLES30.glAttachShader(program, shader(GLES30.GL_FRAGMENT_SHADER, theirs != null ? theirs : Effects.text(kind)));
            GLES30.glLinkProgram(program);
            int[] t = {0};
            MAIN.post(() -> { if (!film) stopFilm(); });
            if (film) {
                GLES30.glGenTextures(1, t, 0);
                filmTex = t[0];
                GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, filmTex);
                GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR);
                GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR);
                SurfaceTexture s = filmFrom = new SurfaceTexture(filmTex);
                MAIN.post(() -> play(s));
                return;
            }
            try {
                Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(base(Wall.this)), (d, i, s) -> d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE));
                picW = b.getWidth();
                picH = b.getHeight();
                if (picture != 0) GLES30.glDeleteTextures(1, new int[] {picture}, 0);
                GLES30.glGenTextures(1, t, 0);
                picture = t[0];
                GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, picture);
                GLUtils.texImage2D(GLES30.GL_TEXTURE_2D, 0, b, 0);
                GLES30.glGenerateMipmap(GLES30.GL_TEXTURE_2D);
                GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR_MIPMAP_LINEAR);
                GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_MIRRORED_REPEAT);
                GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_MIRRORED_REPEAT);
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "wall", e);
            }
        }

        /** A film without its sound, or a GIF, WebP and the like. */
        private void play(SurfaceTexture to) {
            File f = film(Wall.this);
            try {
                Drawable d = android.graphics.ImageDecoder.decodeDrawable(android.graphics.ImageDecoder.createSource(f));
                picW = d.getIntrinsicWidth();
                picH = d.getIntrinsicHeight();
                to.setDefaultBufferSize((int) picW, (int) picH);
                gifTo = new Surface(to);
                d.setBounds(0, 0, (int) picW, (int) picH);
                Runnable[] draw = {null};
                draw[0] = () -> {
                    if (gifTo == null || !gifTo.isValid()) return;
                    android.graphics.Canvas c = gifTo.lockHardwareCanvas();
                    c.drawColor(0xff000000);
                    d.draw(c);
                    gifTo.unlockCanvasAndPost(c);
                    if (gif != null) MAIN.postDelayed(draw[0], seen ? 33 : 500);
                };
                if (d instanceof AnimatedImageDrawable a) { gif = a; a.setRepeatCount(AnimatedImageDrawable.REPEAT_INFINITE); a.start(); }
                draw[0].run();
                return;
            } catch (java.io.IOException | RuntimeException e) {
                // A film, then.
            }
            try {
                player = new MediaPlayer();
                player.setDataSource(f.getPath());
                player.setSurface(new Surface(to));
                player.setLooping(true);
                player.setVolume(0, 0);
                player.setOnVideoSizeChangedListener((p, vw, vh) -> { if (vw > 0 && vh > 0) { picW = vw; picH = vh; } });
                player.setOnPreparedListener(p -> { if (seen) p.start(); });
                player.prepareAsync();
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("leafy", "film", e);
            }
        }

        @Override
        public void onDrawFrame(GL10 x) {
            if (fresh || program == 0) prepare();
            boolean film = kind.equals("film");
            GLES30.glUseProgram(program);
            GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
            if (film) {
                if (filmFrom == null) return;
                try { filmFrom.updateTexImage(); filmFrom.getTransformMatrix(turn); } catch (RuntimeException e) { return; }
                GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, filmTex);
                GLES30.glUniformMatrix4fv(at("u_turn"), 1, false, turn, 0);
            } else GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, picture);
            float now = (SystemClock.uptimeMillis() - born) / 1000f;
            tiltX += (wantX - tiltX) * 0.08f;
            tiltY += (wantY - tiltY) * 0.08f;
            bassNow += (bass - bassNow) * (bass > bassNow ? 0.5f : 0.12f);
            highNow += (high - highNow) * (high > highNow ? 0.5f : 0.15f);
            GLES30.glUniform1i(at("u_pic"), 0);
            GLES30.glUniform2f(at("u_size"), w, h);
            GLES30.glUniform2f(at("u_pic_size"), picW, picH);
            // Hours of running must not eat the digits.
            GLES30.glUniform1f(at("u_time"), now % 3600 * Math.max(0.05f, number("wall.speed")));
            gain += ((under && !locked ? Math.max(1, number("wall.apps_gain")) : 1) - gain) * 0.15f;
            GLES30.glUniform1f(at("u_gain"), gain);
            GLES30.glUniform1f(at("u_amount"), number("wall.amount"));
            // The figure in front of the lock screen's clock is a still picture.
            boolean tilts = on("wall.tilt") && !on("lock.depth");
            GLES30.glUniform2f(at("u_tilt"), tilts ? tiltX : 0, tilts ? tiltY : 0);
            GLES30.glUniform2f(at("u_loud"), bassNow, highNow);
            float[] t = new float[12];
            for (int i = 0; i < 4; i++) {
                float[] p = touch[i];
                t[3 * i] = p == null ? 0 : p[0];
                t[3 * i + 1] = p == null ? 0 : p[1];
                t[3 * i + 2] = p == null || now - p[2] > 4 ? -1 : now - p[2];
            }
            GLES30.glUniform3fv(at("u_touch"), 4, t, 0);
            int[] hues = {android.R.color.system_accent1_200, android.R.color.system_accent2_300, android.R.color.system_accent3_200};
            float[] c = new float[9];
            for (int i = 0; i < 3; i++) {
                int v = getColor(hues[i]);
                for (int k = 0; k < 3; k++) c[3 * i + k] = (v >> 16 - 8 * k & 255) / 255f;
            }
            GLES30.glUniform3fv(at("u_hue"), 3, c, 0);
            GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3);
        }

        private int at(String name) { return GLES30.glGetUniformLocation(program, name); }
    }
}
