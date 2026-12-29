package org.leafy.app;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.media.MediaPlayer;
import android.media.MediaRecorder;
import java.io.File;

/** The recorder: it records in a service, so it goes on with the screen off. */
final class Voice extends Part {
    private MediaPlayer play;

    private static File dir(Context c) {
        File d = new File(c.getFilesDir(), "home/Recordings");
        d.mkdirs();
        return d;
    }

    private static File in(Context c, String name) { return new File(dir(c), new File(name).getName()); }

    @Override void stop() { quiet(); }

    private void quiet() {
        if (play != null) play.release();
        play = null;
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "may": return need(!arg.isEmpty(), Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS);
            case "record":
                quiet();
                a.startForegroundService(new Intent(a, Tape.class).setAction("start").putExtra("name", arg));
                return "";
            case "pause": a.startService(new Intent(a, Tape.class).setAction("pause")); return "";
            case "end": a.startService(new Intent(a, Tape.class).setAction("end")); return "";
            case "drop_current": a.startService(new Intent(a, Tape.class).setAction("drop")); return "";
            case "state": return Tape.state();
            case "list": {
                StringBuilder b = new StringBuilder();
                File[] all = dir(a).listFiles((d, n) -> n.endsWith(".m4a"));
                if (all == null) return "";
                java.util.Arrays.sort(all, (x, y) -> Long.compare(y.lastModified(), x.lastModified()));
                for (File x : all) {
                    if (Tape.busy(x)) continue;
                    long ms = 0;
                    try (android.media.MediaMetadataRetriever r = new android.media.MediaMetadataRetriever()) {
                        r.setDataSource(x.getPath());
                        ms = Long.parseLong(r.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION));
                    } catch (Exception e) {
                        // Cut short: still shown, so that it can be deleted.
                    }
                    b.append(row(x.getName(), x.lastModified(), ms, x.length()));
                }
                return b.toString();
            }
            case "play":
                quiet();
                play = new MediaPlayer();
                play.setDataSource(in(a, arg).getPath());
                play.setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).setContentType(android.media.AudioAttributes.CONTENT_TYPE_SPEECH).build());
                play.prepare();
                play.start();
                return "";
            case "toggle":
                if (play != null) { if (play.isPlaying()) play.pause(); else play.start(); }
                return "";
            case "seek": if (play != null) play.seekTo(Long.parseLong(arg), MediaPlayer.SEEK_CLOSEST); return "";
            case "speed": if (play != null) play.setPlaybackParams(play.getPlaybackParams().setSpeed(Float.parseFloat(arg))); return "";
            case "at": return play == null ? "" : play.getCurrentPosition() + "\t" + (play.isPlaying() ? 1 : 0);
            case "quiet": quiet(); return "";
            case "rename": {
                String[] p = arg.split("\n", 2);
                String to = p[1].replaceAll("[/\\\\:*?\"<>|\\x00-\\x1f]", " ").trim();
                if (to.isEmpty() || in(a, to + ".m4a").exists()) return "";
                return in(a, p[0]).renameTo(in(a, to + ".m4a")) ? "1" : "";
            }
            case "delete": quiet(); in(a, arg).delete(); return "";
            case "share": {
                android.net.Uri u = Shared.of(a, in(a, arg));
                Intent i = new Intent(Intent.ACTION_SEND).setType("audio/mp4").putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                i.setClipData(android.content.ClipData.newRawUri("", u));
                open(Intent.createChooser(i, null));
                return "";
            }
            default: return "";
        }
    }

    public static final class Tape extends Service {
        private static volatile Tape now;
        private MediaRecorder rec;
        private File file;
        private boolean held;
        private long since, before;

        static boolean busy(File f) { Tape t = now; return t != null && f.equals(t.file); }

        /** Milliseconds so far, held, the loudest since the last question. */
        static String state() {
            Tape t = now;
            if (t == null || t.rec == null) return "";
            int loud = 0;
            try { loud = t.held ? 0 : t.rec.getMaxAmplitude(); } catch (RuntimeException e) { /* Not yet. */ }
            return (t.before + (t.held ? 0 : System.currentTimeMillis() - t.since)) + "\t" + (t.held ? 1 : 0) + "\t" + loud;
        }

        @Override public android.os.IBinder onBind(Intent i) { return null; }

        @Override
        public int onStartCommand(Intent i, int flags, int id) {
            String act = i == null ? "" : String.valueOf(i.getAction());
            try {
                switch (act) {
                    case "start":
                        if (rec != null) break;
                        now = this;
                        file = in(this, i.getStringExtra("name") + ".m4a");
                        tell();
                        rec = new MediaRecorder(this);
                        rec.setAudioSource(MediaRecorder.AudioSource.MIC);
                        rec.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
                        rec.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
                        rec.setAudioSamplingRate(48000);
                        rec.setAudioEncodingBitRate(160000);
                        rec.setOutputFile(file);
                        rec.prepare();
                        rec.start();
                        since = System.currentTimeMillis();
                        break;
                    case "pause":
                        if (rec == null) break;
                        if (held) { rec.resume(); since = System.currentTimeMillis(); }
                        else { rec.pause(); before += System.currentTimeMillis() - since; }
                        held = !held;
                        tell();
                        break;
                    case "drop":
                    case "end": {
                        File f = file;
                        finish();
                        if (act.equals("drop") && f != null) f.delete();
                        break;
                    }
                    default: if (rec == null) stopSelf();
                }
            } catch (Exception e) {
                android.util.Log.w("leafy", e);
                finish();
            }
            return START_NOT_STICKY;
        }

        private void finish() {
            try { if (rec != null) rec.stop(); } catch (RuntimeException e) { if (file != null) file.delete(); }
            if (rec != null) rec.release();
            rec = null;
            now = null;
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
        }

        @Override public void onDestroy() { if (rec != null) finish(); super.onDestroy(); }

        private void tell() {
            NotificationManager n = getSystemService(NotificationManager.class);
            n.createNotificationChannel(new NotificationChannel("tape", say("Recording", "Nagrywanie"), NotificationManager.IMPORTANCE_LOW));
            PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE);
            Notification.Builder b = new Notification.Builder(this, "tape").setSmallIcon(icon(this)).setContentTitle(held ? say("Paused", "Wstrzymane") : say("Recording", "Nagrywanie")).setContentIntent(open).setOngoing(true)
                .setUsesChronometer(!held).setWhen(System.currentTimeMillis() - before)
                .addAction(new Notification.Action.Builder(null, held ? say("Go on", "Wznów") : say("Pause", "Wstrzymaj"), PendingIntent.getService(this, 1, new Intent(this, Tape.class).setAction("pause"), PendingIntent.FLAG_IMMUTABLE)).build())
                .addAction(new Notification.Action.Builder(null, say("Finish", "Zakończ"), PendingIntent.getService(this, 2, new Intent(this, Tape.class).setAction("end"), PendingIntent.FLAG_IMMUTABLE)).build());
            startForeground(1, b.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
        }
    }
}
