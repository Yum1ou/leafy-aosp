package org.leafy.app;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.ContentUris;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.AudioMixerAttributes;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMetadata;
import android.media.MediaPlayer;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.Size;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Music: the library Android keeps, and a player that goes on without the window. */
final class Music extends Part {
    private static volatile Music front;
    private static final java.util.concurrent.ExecutorService LOADS = java.util.concurrent.Executors.newSingleThreadExecutor();

    @Override
    String start(Intent i) {
        front = this;
        Uri u = i.getData();
        if (Intent.ACTION_VIEW.equals(i.getAction()) && u != null) {
            long id = song(a, u);
            if (id > 0) Player.of(a).run(() -> Player.of(a).set(List.of(id), 0));
            return "playing";
        }
        return i.getBooleanExtra("playing", false) ? "playing" : null;
    }

    @Override void stop() { if (front == this) front = null; }

    static void news() {
        Music m = front;
        if (m != null) m.a.tell("state\n");
    }

    /** The library's number of a file another app gives. */
    private static long song(Context c, Uri u) {
        if ("media".equals(u.getAuthority())) try { return ContentUris.parseId(u); } catch (RuntimeException e) { return 0; }
        long[] id = {0};
        String[] name = {null, null};
        each(c, u, new String[] {"_display_name", "_size"}, null, null, null, q -> { name[0] = q.getString(0); name[1] = q.getString(1); });
        if (name[0] != null) each(c, MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, new String[] {"_id"}, "_display_name=? and _size=?", name, null, q -> id[0] = q.getLong(0));
        return id[0];
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        Player p = Player.of(a);
        switch (verb) {
            case "may": return need(!arg.isEmpty(), Manifest.permission.READ_MEDIA_AUDIO, Manifest.permission.POST_NOTIFICATIONS);
            case "songs": {
                StringBuilder b = new StringBuilder();
                each(a, MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, new String[] {"_id", "title", "artist", "album", "duration", "track", "year", "_data", "date_added", "album_id", "disc_number"}, "is_music!=0", null, "title", q -> {
                    String artist = q.getString(2);
                    b.append(row(q.getLong(0), q.getString(1), "<unknown>".equals(artist) ? "" : artist, q.getString(3), q.getLong(4), parse(q.getString(10)) * 1000 + q.getInt(5) % 1000, q.getInt(6), q.getString(7), q.getLong(8), q.getLong(9)));
                });
                return b + Net.of(a).all();
            }
            // Of the network: the source and the words; an album; the server.
            case "netfind": { String[] f = arg.split("\t", 2); return Net.told(() -> Net.of(a).find(f[0], f[1])); }
            case "netalbum": return Net.told(() -> Net.of(a).album(arg));
            case "netkeep": Net.of(a).keep(List.of(Long.parseLong(arg))); return "";
            case "netserver": {
                if (arg.isEmpty()) return Net.of(a).server();
                String[] f = arg.split("\t", -1);
                return Net.told(() -> Net.of(a).server(f[0], f[1], f[2]));
            }
            case "netload": {
                LOADS.execute(() -> {
                    try {
                        Net.of(a).load(Long.parseLong(arg), n -> a.tell("net\n" + arg + "\t" + n));
                        a.tell("net\n" + arg + "\tdone");
                        a.tell("library\n");
                    } catch (Exception e) {
                        android.util.Log.w("leafy", String.valueOf(e));
                        a.tell("net\n" + arg + "\t!" + f(String.valueOf(e.getMessage())));
                    }
                });
                return "";
            }
            case "scan": android.media.MediaScannerConnection.scanFile(a, new String[] {"/sdcard/Music", "/sdcard/Download"}, null, (f, u) -> a.tell("library\n")); return "";
            case "play": {
                // "index id id id"
                String[] f = arg.split(" ");
                List<Long> ids = new ArrayList<>();
                for (int i = 1; i < f.length; i++) ids.add(Long.parseLong(f[i]));
                p.run(() -> p.set(ids, Integer.parseInt(f[0])));
                return "";
            }
            case "add": p.run(() -> { p.queue.add(Long.parseLong(arg)); p.follow(); p.keep(); news(); }); return "";
            case "after": p.run(() -> { p.queue.add(Math.min(p.at + 1, p.queue.size()), Long.parseLong(arg)); p.follow(); p.keep(); news(); }); return "";
            case "drop": p.run(() -> p.drop(Integer.parseInt(arg))); return "";
            case "jump": p.run(() -> p.jump(Integer.parseInt(arg))); return "";
            case "toggle": p.run(() -> { if (p.playing()) p.pause(); else p.resume(); }); return "";
            case "next": p.run(() -> p.step(1, true)); return "";
            case "prev": p.run(p::previous); return "";
            case "seek": p.run(() -> p.seek(Long.parseLong(arg))); return "";
            case "shuffle": p.run(p::shuffle); return "";
            case "repeat": p.run(p::repeat); return "";
            case "loved":
                if (arg.isEmpty()) return p.loved();
                p.run(() -> p.loved(arg.equals("0") ? "" : arg));
                return "";
            case "sleep": p.run(() -> p.sleep(Integer.parseInt(arg))); return "";
            case "state": return p.state();
            case "queue": {
                StringBuilder b = new StringBuilder();
                synchronized (p) { for (long id : p.queue) b.append(id).append(' '); }
                return b.toString().trim();
            }
            case "get": return get(arg);
            case "share": {
                Uri u = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, Long.parseLong(arg));
                open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("audio/*").putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null));
                return "";
            }
            case "delete": {
                android.app.PendingIntent ask = MediaStore.createDeleteRequest(a.getContentResolver(), List.of(ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, Long.parseLong(arg))));
                a.runOnUiThread(() -> { try { a.startIntentSenderForResult(ask.getIntentSender(), 9, null, 0, 0, 0); } catch (Exception e) { /* Nothing to ask with. */ } });
                return "";
            }
            // Address, tab, album and artist: what a public catalogue knows of the song.
            case "covers": {
                String[] of = arg.split("\n", 2);
                StringBuilder b = new StringBuilder();
                for (String[] f : covers(of[0], of.length > 1 ? of[1] : "")) b.append(f[0]).append('\t').append(f[1]).append(" — ").append(f[2]).append('\n');
                return b.toString();
            }
            case "webcover": {
                java.io.File f = new java.io.File(a.getCacheDir(), "cover.jpg");
                java.nio.file.Files.write(f.toPath(), load(arg));
                return f.getPath();
            }
            case "clip": {
                var clip = a.getSystemService(android.content.ClipboardManager.class).getPrimaryClip();
                return clip == null || clip.getItemCount() == 0 ? "" : clip.getItemAt(0).coerceToText(a).toString();
            }
            // A copy to work on: the song itself is only touched when the copy is good.
            case "edit": {
                Uri u = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, Long.parseLong(arg));
                java.io.File copy = new java.io.File(a.getCacheDir(), "edited-" + arg);
                try (var in = a.getContentResolver().openInputStream(u); var out = new java.io.FileOutputStream(copy)) { in.transferTo(out); }
                return copy.getPath();
            }
            case "edited": {
                List<Uri> all = new ArrayList<>();
                for (String id : arg.split(" ")) all.add(ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, Long.parseLong(id)));
                changed = all;
                android.app.PendingIntent ask = MediaStore.createWriteRequest(a.getContentResolver(), all);
                a.runOnUiThread(() -> { try { a.startIntentSenderForResult(ask.getIntentSender(), 10, null, 0, 0, 0); } catch (Exception e) { a.tell("refused\n" + e.getMessage()); } });
                return "";
            }
            case "cover":
                dressed = arg;
                a.runOnUiThread(() -> { try { a.startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE), 11); } catch (Exception e) { a.tell("refused\n" + e.getMessage()); } });
                return "";
            default: return "";
        }
    }

    private List<Uri> changed;
    private String dressed;

    @Override
    void result(int code, Intent data) {
        if (code == 10 && changed != null) {
            List<Uri> all = changed;
            changed = null;
            new Thread(() -> {
                List<String> paths = new ArrayList<>();
                for (Uri u : all) {
                java.io.File copy = new java.io.File(a.getCacheDir(), "edited-" + ContentUris.parseId(u));
                if (a.checkUriPermission(u, android.os.Process.myPid(), android.os.Process.myUid(), Intent.FLAG_GRANT_WRITE_URI_PERMISSION) != android.content.pm.PackageManager.PERMISSION_GRANTED) { copy.delete(); continue; }
                try (var in = new java.io.FileInputStream(copy); var out = a.getContentResolver().openOutputStream(u, "rwt")) {
                    in.transferTo(out);
                } catch (Exception e) {
                    a.tell("refused\n" + e.getMessage());
                    return;
                }
                copy.delete();
                try (var c = a.getContentResolver().query(u, new String[] {MediaStore.Audio.Media.DATA}, null, null, null)) { if (c != null && c.moveToFirst()) paths.add(c.getString(0)); }
                }
                var left = new java.util.concurrent.atomic.AtomicInteger(paths.size());
                if (!paths.isEmpty()) android.media.MediaScannerConnection.scanFile(a, paths.toArray(new String[0]), null, (p, n) -> { if (left.decrementAndGet() == 0) a.tell("changed\n"); });
            }).start();
        } else if (code == 11 && data != null && data.getData() != null) {
            Uri from = data.getData();
            String id = dressed;
            new Thread(() -> {
                try {
                    Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(a.getContentResolver(), from), (d, i, s) -> {
                        d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
                        float k = Math.min(1, 1200f / Math.max(i.getSize().getWidth(), i.getSize().getHeight()));
                        d.setTargetSize(Math.max(1, Math.round(i.getSize().getWidth() * k)), Math.max(1, Math.round(i.getSize().getHeight() * k)));
                    });
                    java.io.File f = new java.io.File(a.getCacheDir(), "cover.jpg");
                    try (var out = new java.io.FileOutputStream(f)) { b.compress(Bitmap.CompressFormat.JPEG, 92, out); }
                    a.tell("cover\n" + id + "\n" + f.getPath());
                } catch (Exception e) {
                    a.tell("refused\n" + e.getMessage());
                }
            }).start();
        }
    }

    private static int parse(String s) { try { return Integer.parseInt(s.split("/")[0].trim()); } catch (RuntimeException e) { return 0; } }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        int side = verb.equals("big") ? 900 : 160;
        Bitmap b = arg.contains(":") ? Net.of(a).art(arg, side) : art(a, Long.parseLong(arg), side);
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        b.compress(Bitmap.CompressFormat.JPEG, 92, out);
        return out.toByteArray();
    }

    private static final java.util.Set<Long> NONE = java.util.concurrent.ConcurrentHashMap.newKeySet();

    static byte[] load(String url) throws java.io.IOException {
        var u = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
        u.setConnectTimeout(8000);
        u.setReadTimeout(15000);
        try (var in = u.getInputStream()) { return in.readNBytes(8 << 20); }
    }

    /** Up to six: the picture's address, the album, the artist. Only of this artist. */
    static List<String[]> covers(String title, String artist) throws Exception {
        String first = artist.split("[;/]")[0].trim();
        String t = new String(load("https://itunes.apple.com/search?media=music&entity=song&limit=20&term=" + java.net.URLEncoder.encode(title + " " + first, "UTF-8")), java.nio.charset.StandardCharsets.UTF_8);
        var all = new org.json.JSONObject(t).getJSONArray("results");
        List<String[]> out = new ArrayList<>();
        java.util.Set<String> had = new java.util.HashSet<>();
        for (int i = 0; i < all.length() && out.size() < 6; i++) {
            var o = all.getJSONObject(i);
            String who = o.optString("artistName"), art = o.optString("artworkUrl100"), album = o.optString("collectionName");
            boolean same = !first.isEmpty() && (who.toLowerCase().contains(first.toLowerCase()) || first.toLowerCase().contains(who.toLowerCase()));
            if (same && !art.isEmpty() && had.add(album)) out.add(new String[] {art.replace("100x100bb", "1000x1000bb"), album.replace('\t', ' '), who.replace('\t', ' ')});
        }
        return out;
    }

    /** A song without a cover gets one from the network, as it gets its words; the file stays as it is. */
    private static Bitmap missing(Context c, long id, int side) {
        java.io.File f = new java.io.File(c.getFilesDir(), "covers/" + id + ".jpg");
        try {
            if (!f.exists()) {
                java.io.File set = new java.io.File(c.getFilesDir(), "config/music");
                boolean off = set.exists() && java.nio.file.Files.readAllLines(set.toPath()).contains("net 0");
                if (off || Looper.getMainLooper().isCurrentThread() || !NONE.add(id)) return null;
                String title = "", artist = "", album = "";
                try (var q = c.getContentResolver().query(ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id), new String[] {"title", "artist", "album"}, null, null, null)) {
                    if (q != null && q.moveToFirst()) { title = q.getString(0); artist = q.getString(1); album = q.getString(2); }
                }
                if (title == null || artist == null || artist.isEmpty() || artist.equals(MediaStore.UNKNOWN_STRING)) return null;
                List<String[]> all = covers(title, artist);
                if (all.isEmpty()) return null;
                String[] best = all.get(0);
                for (String[] x : all) if (x[1].equalsIgnoreCase(album)) { best = x; break; }
                f.getParentFile().mkdirs();
                java.nio.file.Files.write(f.toPath(), load(best[0]));
            }
            var o = new android.graphics.BitmapFactory.Options();
            o.inSampleSize = Math.max(1, 1000 / Math.max(side, 1));
            return android.graphics.BitmapFactory.decodeFile(f.getPath(), o);
        } catch (Exception e) {
            // Asked again when the app starts anew.
            return null;
        }
    }

    static Bitmap art(Context c, long id, int side) throws Exception {
        if (id < 0) {
            Net.Song s = Net.of(c).get(id);
            if (s == null) throw new java.io.IOException("unknown");
            return Net.of(c).art(s.art(), side);
        }
        Bitmap b;
        try {
            b = c.getContentResolver().loadThumbnail(ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id), new Size(side, side), null);
        } catch (java.io.IOException e) {
            b = missing(c, id, side);
            if (b == null) throw e;
        }
        if (b.getWidth() == b.getHeight()) return b;
        int s = Math.min(b.getWidth(), b.getHeight());
        return Bitmap.createBitmap(b, (b.getWidth() - s) / 2, (b.getHeight() - s) / 2, s, s);
    }

    /** One for the whole process. Everything runs on the main thread. */
    static final class Player {
        private static Player one;
        final Context c;
        final Handler h = new Handler(Looper.getMainLooper());
        final AudioManager am;
        final MediaSession session;
        final List<Long> queue = new ArrayList<>();
        /** The order before shuffling; null: not shuffled. */
        private List<Long> plain;
        int at, repeat;
        private MediaPlayer now, then;
        private int thenAt = -1;
        private boolean ready, want, focus, lost;
        /** The song going out while the next one comes in. */
        private MediaPlayer leaving;
        /** How long they overlap, in ms; 0: one after another without a gap. */
        private long over;
        private float loud = 1;
        private long from;
        private String sound = "";
        private boolean exact;
        private final SharedPreferences kept;
        private String title = "", artist = "", album = "";
        private Bitmap cover;
        private final Runnable nap = () -> pause();
        private static final AudioAttributes AS_MUSIC = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
        private final AudioFocusRequest ask;
        private final BroadcastReceiver unplugged = new BroadcastReceiver() { @Override public void onReceive(Context x, Intent i) { lost = false; pause(); } };
        private boolean listening;

        static synchronized Player of(Context c) {
            if (one == null) one = new Player(c.getApplicationContext());
            return one;
        }

        private Player(Context c) {
            this.c = c;
            am = c.getSystemService(AudioManager.class);
            kept = c.getSharedPreferences("player", 0);
            ask = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(AS_MUSIC).setOnAudioFocusChangeListener(this::focus, h).build();
            for (String s : kept.getString("queue", "").split(" ")) if (!s.isEmpty()) queue.add(Long.parseLong(s));
            String p = kept.getString("plain", "");
            if (!p.isEmpty()) {
                plain = new ArrayList<>();
                for (String s : p.split(" ")) plain.add(Long.parseLong(s));
            }
            at = Math.min(kept.getInt("at", 0), Math.max(0, queue.size() - 1));
            from = kept.getLong("from", 0);
            repeat = kept.getInt("repeat", 0);
            session = new MediaSession(c, "Leafy");
            session.setCallback(new MediaSession.Callback() {
                @Override public void onPlay() { resume(); }
                @Override public void onPause() { pause(); }
                @Override public void onStop() { pause(); }
                @Override public void onSkipToNext() { step(1, true); }
                @Override public void onSkipToPrevious() { previous(); }
                @Override public void onSeekTo(long ms) { seek(ms); }
                @Override public void onCustomAction(String what, android.os.Bundle b) {
                    switch (what) {
                        case "org.leafy.shuffle" -> shuffle();
                        case "org.leafy.repeat" -> repeat();
                        case "org.leafy.like" -> love();
                        default -> { return; }
                    }
                    if (!queue.isEmpty()) told();
                }
            }, h);
            session.setSessionActivity(PendingIntent.getActivity(c, 0, new Intent(c, MainActivity.class).putExtra("playing", true), PendingIntent.FLAG_IMMUTABLE));
        }

        void run(Runnable r) { h.post(() -> { synchronized (this) { r.run(); } }); }

        boolean playing() { return want; }

        private Uri uri(int i) throws java.io.IOException { return queue.get(i) < 0 ? Net.of(c).play(queue.get(i)) : ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, queue.get(i)); }

        void set(List<Long> ids, int i) {
            queue.clear();
            queue.addAll(ids);
            boolean mixed = plain != null;
            plain = null;
            at = i;
            from = 0;
            if (mixed) mix();
            want = true;
            load();
        }

        private void mix() {
            plain = new ArrayList<>(queue);
            if (queue.isEmpty()) return;
            Long first = queue.remove(at);
            fair();
            queue.add(0, first);
            at = 0;
        }

        /** Shuffled as one would by hand: favourites a bit sooner, what played lately and what was
         *  skipped later, and hardly ever the same artist or album twice in a row. */
        private void fair() {
            List<String> lately = List.of(kept.getString("lately", "").split(" ")), skipped = List.of(kept.getString("skipped", "").split(" "));
            java.util.Set<String> liked = java.util.Set.of(java.util.Arrays.stream(loved().split(" ")).distinct().toArray(String[]::new));
            // In a short list everything played lately.
            List<String> recent = lately.subList(Math.max(0, lately.size() - Math.min(60, queue.size() / 3)), lately.size());
            java.util.Map<Long, Double> turn = new java.util.HashMap<>();
            for (Long id : queue) {
                String s = String.valueOf(id);
                double weight = (liked.contains(s) ? 1.6 : 1) * (recent.contains(s) ? .2 : 1) * (skipped.contains(s) ? .5 : 1);
                turn.put(id, -Math.log(1 - Math.random()) / weight);
            }
            queue.sort(java.util.Comparator.comparing(turn::get));
            java.util.Map<Long, String[]> who = new java.util.HashMap<>();
            if (queue.stream().anyMatch(i -> i > 0)) Part.each(c, MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, new String[] {"_id", "artist", "album"}, "is_music!=0", null, null, q -> who.put(q.getLong(0), new String[] {String.valueOf(q.getString(1)), String.valueOf(q.getString(2))}));
            java.util.LinkedList<Long> left = new java.util.LinkedList<>(queue);
            queue.clear();
            String[] last = {artist, album};
            while (!left.isEmpty()) {
                int best = 0, least = 9, i = 0;
                for (Long id : left) {
                    if (i >= 16 || least == 0) break;
                    String[] w = who.get(id);
                    int same = w == null ? 0 : (w[0].equals(last[0]) ? 2 : 0) + (w[1].equals(last[1]) ? 1 : 0);
                    if (same < least) { least = same; best = i; }
                    i++;
                }
                Long id = left.remove(best);
                last = who.getOrDefault(id, new String[] {"", ""});
                queue.add(id);
            }
        }

        /** Keeps the last hundred of them. */
        private void note(String list, long id) {
            List<String> all = new ArrayList<>(List.of(kept.getString(list, "").split(" ")));
            all.removeIf(s -> s.isEmpty() || s.equals(String.valueOf(id)));
            all.add(String.valueOf(id));
            kept.edit().putString(list, String.join(" ", all.subList(Math.max(0, all.size() - 100), all.size()))).apply();
        }

        void shuffle() {
            if (plain == null) mix();
            else {
                Long id = queue.isEmpty() ? null : queue.get(at);
                queue.clear();
                queue.addAll(plain);
                plain = null;
                at = Math.max(0, queue.indexOf(id));
            }
            follow();
            keep();
            news();
        }

        void repeat() {
            repeat = (repeat + 1) % 3;
            follow();
            keep();
            news();
        }

        /** The numbers of the favourites; {@code "-"}: the app has not told them yet. */
        String loved() { return kept.getString("loved", "-"); }

        void loved(String all) {
            kept.edit().putString("loved", all).apply();
            if (!queue.isEmpty()) state(session);
        }

        private boolean liked() { return !queue.isEmpty() && (" " + loved() + " ").contains(" " + queue.get(at) + " "); }

        private void love() {
            String id = " " + queue.get(at) + " ", all = " " + loved().replace("-", "") + " ";
            kept.edit().putString("loved", (liked() ? all.replace(id, " ") : all + id.trim()).trim()).apply();
            Music m = front;
            if (m != null) m.a.tell("loved\n");
        }

        private PlaybackState.CustomAction extra(String what, String en, String pl, int icon, int on) {
            android.os.Bundle b = new android.os.Bundle();
            b.putInt("org.leafy.on", on);
            return new PlaybackState.CustomAction.Builder("org.leafy." + what, say(en, pl), icon).setExtras(b).build();
        }

        void drop(int i) {
            if (i < 0 || i >= queue.size() || i == at) return;
            queue.remove(i);
            if (i < at) at--;
            follow();
            keep();
            news();
        }

        void jump(int i) {
            if (i < 0 || i >= queue.size()) return;
            at = i;
            from = 0;
            want = true;
            load();
        }

        void step(int by, boolean asked) {
            if (queue.isEmpty()) return;
            if (asked && by > 0 && want && position() < 30_000) note("skipped", queue.get(at));
            else if (position() > 30_000) note("lately", queue.get(at));
            int n = at + by;
            if (n >= queue.size() || n < 0) {
                if (repeat == 0 && !asked) { want = false; from = 0; at = 0; load(); return; }
                n = Math.floorMod(n, queue.size());
            }
            jump(n);
        }

        void previous() {
            if (position() > 4000) seek(0); else step(-1, true);
        }

        void seek(long ms) {
            if (now != null && ready) now.seekTo(ms, MediaPlayer.SEEK_CLOSEST); else from = ms;
            told();
        }

        void sleep(int minutes) {
            h.removeCallbacks(nap);
            if (minutes > 0) h.postDelayed(nap, minutes * 60_000L);
        }

        private void drop(MediaPlayer p) { if (p != null) p.release(); }

        private void load() {
            alone();
            drop(now);
            drop(then);
            now = then = null;
            thenAt = -1;
            ready = false;
            if (queue.isEmpty()) return;
            about();
            try {
                now = make(at);
                now.setOnPreparedListener(p -> {
                    if (p != now) return;
                    ready = true;
                    if (from > 0) p.seekTo(from, MediaPlayer.SEEK_CLOSEST);
                    from = 0;
                    if (want) resume(); else told();
                    follow();
                });
                now.prepareAsync();
            } catch (Exception e) {
                android.util.Log.w("leafy", e);
                broken();
            }
            keep();
            told();
        }

        private int misses;

        /** A file that cannot be played is passed over, not all of them forever. */
        private void broken() {
            if (++misses < Math.min(5, queue.size()) && want) h.postDelayed(() -> step(1, false), 300);
            else { want = false; told(); }
        }

        private MediaPlayer make(int i) throws Exception {
            MediaPlayer p = new MediaPlayer();
            p.setAudioAttributes(AS_MUSIC);
            p.setWakeMode(c, android.os.PowerManager.PARTIAL_WAKE_LOCK);
            if (queue.get(i) < 0) p.setDataSource(c, uri(i), java.util.Map.of("User-Agent", "LeafyAOSP/0.1")); else p.setDataSource(c, uri(i));
            p.setOnCompletionListener(x -> {
                if (x != now) return;
                if (then != null && thenAt >= 0) {
                    // The next one is playing already, without a gap.
                    drop(now);
                    now = then;
                    note("lately", queue.get(at));
                    at = thenAt;
                    then = null;
                    thenAt = -1;
                    // With songs that overlap it was only ready.
                    if (want && !now.isPlaying()) now.start();
                    about();
                    keep();
                    told();
                    follow();
                } else if (repeat == 2 || live(at)) jump(at);
                else step(1, false);
            });
            p.setOnErrorListener((x, w, e) -> { if (x == now) broken(); return true; });
            return p;
        }

        private boolean live(int i) {
            Net.Song s = queue.get(i) < 0 ? Net.of(c).get(queue.get(i)) : null;
            return s != null && s.live();
        }

        /** Get the next song ready, to follow without a gap. */
        void follow() {
            if (then != null) { if (now != null && ready) now.setNextMediaPlayer(null); drop(then); then = null; thenAt = -1; }
            if (now == null || !ready || queue.isEmpty()) return;
            int n = repeat == 2 ? at : at + 1;
            if (n >= queue.size()) { if (repeat == 0) return; n = 0; }
            // The card is set for one rate: another one needs a fresh start.
            if (exact) return;
            int next = n;
            over = repeat == 2 || queue.size() < 2 ? 0 : Math.min(overlap() * 1000L, now.getDuration() / 3);
            // The radio after this one would only be listened to in vain.
            if (live(n)) return;
            try {
                MediaPlayer p = make(n);
                p.setOnPreparedListener(x -> {
                    if (then != x || now == null) return;
                    if (over == 0) now.setNextMediaPlayer(x);
                    thenAt = next;
                    plan();
                });
                then = p;
                p.prepareAsync();
            } catch (Exception e) {
                then = null;
            }
        }

        private int overlap() {
            try { return Math.round(Float.parseFloat(Look.settings(c).getString("sound.overlap", "0"))); } catch (RuntimeException e) { return 0; }
        }

        private final Runnable cross = () -> run(this::cross);

        /** When the next song is to come in. */
        private void plan() {
            h.removeCallbacks(cross);
            if (over > 0 && want && ready && now != null && then != null && thenAt >= 0) h.postDelayed(cross, Math.max(0, now.getDuration() - now.getCurrentPosition() - over));
        }

        private void cross() {
            if (over == 0 || !want || !ready || now == null || then == null || thenAt < 0 || !now.isPlaying()) return;
            long left = now.getDuration() - now.getCurrentPosition();
            if (left > over + 250) { plan(); return; }
            alone();
            long whole = Math.max(200, Math.min(over, left)), since = android.os.SystemClock.uptimeMillis();
            leaving = now;
            now = then;
            note("lately", queue.get(at));
            at = thenAt;
            then = null;
            thenAt = -1;
            now.setVolume(0, 0);
            now.start();
            MediaPlayer out = leaving, in = now;
            h.post(new Runnable() {
                @Override public void run() {
                    synchronized (Player.this) {
                        if (leaving != out || now != in) return;
                        double k = Math.min(1, (android.os.SystemClock.uptimeMillis() - since) / (double) whole) * Math.PI / 2;
                        // As loud together as each of them alone.
                        float up = loud * (float) Math.sin(k), down = loud * (float) Math.cos(k);
                        in.setVolume(up, up);
                        if (k >= Math.PI / 2 - 1e-6) { alone(); return; }
                        out.setVolume(down, down);
                        h.postDelayed(this, 40);
                    }
                }
            });
            about();
            keep();
            told();
            follow();
        }

        /** Only the song that is on; the one going out ends here. */
        private void alone() {
            if (leaving == null) return;
            drop(leaving);
            leaving = null;
            if (now != null) now.setVolume(loud, loud);
        }

        void resume() {
            want = true;
            lost = false;
            if (now == null) { load(); return; }
            if (!focus) focus = am.requestAudioFocus(ask) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focus) { want = false; told(); return; }
            if (!ready) return;
            misses = 0;
            loud = 1;
            now.setVolume(1, 1);
            now.start();
            session.setActive(true);
            if (!listening) { c.registerReceiver(unplugged, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)); listening = true; }
            told();
        }

        void pause() {
            want = false;
            alone();
            if (now != null && ready && now.isPlaying()) now.pause();
            keep();
            told();
        }

        private void focus(int change) {
            switch (change) {
                case AudioManager.AUDIOFOCUS_GAIN:
                    focus = true;
                    loud = 1;
                    if (now != null && leaving == null) now.setVolume(1, 1);
                    if (lost) resume();
                    break;
                case AudioManager.AUDIOFOCUS_LOSS: focus = false; pause(); break;
                case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT: { boolean was = want; pause(); lost = was; break; }
                case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK: loud = .25f; if (now != null && leaving == null) now.setVolume(loud, loud); break;
                default:
            }
        }

        long position() { return now != null && ready ? now.getCurrentPosition() : from; }

        /** id, playing, position, length, shuffled, repeat, place, count, how it sounds. */
        synchronized String state() {
            if (queue.isEmpty()) return "";
            long len = 0, pos = from;
            try { if (now != null && ready) { len = Math.max(0, now.getDuration()); pos = now.getCurrentPosition(); } } catch (RuntimeException e) { /* Between two songs. */ }
            return row(queue.get(at), want ? 1 : 0, pos, len, plain != null ? 1 : 0, repeat, at, queue.size(), sound).stripTrailing();
        }

        void keep() {
            Net.of(c).keep(new ArrayList<>(queue));
            StringBuilder b = new StringBuilder(), o = new StringBuilder();
            for (long id : queue) b.append(id).append(' ');
            if (plain != null) for (long id : plain) o.append(id).append(' ');
            kept.edit().putString("queue", b.toString().trim()).putString("plain", o.toString().trim()).putInt("at", at).putInt("repeat", repeat).putLong("from", position()).apply();
        }

        /** What the song is, for Android's own controls, and the way to the card. */
        private void about() {
            title = artist = album = "";
            long id = queue.get(at);
            if (id < 0) { distant(id); return; }
            Uri file = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id);
            Part.each(c, file, new String[] {"title", "artist", "album"}, null, null, null, q -> {
                title = q.getString(0);
                artist = "<unknown>".equals(q.getString(1)) ? "" : q.getString(1);
                album = q.getString(2);
            });
            try { cover = art(c, queue.get(at), 600); } catch (Exception e) { cover = null; }
            sound = "";
            exact = false;
            MediaExtractor x = new MediaExtractor();
            try {
                x.setDataSource(c, file, null);
                MediaFormat f = x.getTrackFormat(0);
                int rate = f.getInteger(MediaFormat.KEY_SAMPLE_RATE), bits = f.getInteger("bits-per-sample", 0);
                // (The extractor calls FLAC raw: it unpacks it itself.)
                String kind = String.valueOf(c.getContentResolver().getType(file)).replaceFirst("audio/(x-)?", "").replace("mp4a-latm", "AAC").replace("mp4", "M4A").replace("mpeg", "MP3").toUpperCase();
                int kbps = f.getInteger(MediaFormat.KEY_BIT_RATE, 0) / 1000;
                sound = kind + (bits > 0 ? " · " + bits + " bit" : kbps > 0 ? " · " + kbps + " kb/s" : "") + " · " + String.format("%.1f kHz", rate / 1000f).replace(".0 ", " ").replace(",0 ", " ");
                exact = straight(rate);
                if (exact) sound += " · bit-perfect";
            } catch (Exception e) {
                // No label, then.
            } finally {
                x.release();
            }
        }

        /** The same of a song that comes over the network; its cover follows. */
        private void distant(long id) {
            cover = null;
            exact = false;
            Net.Song s = Net.of(c).get(id);
            if (s == null) { sound = ""; return; }
            title = s.title();
            artist = s.artist();
            album = s.album();
            sound = Net.of(c).sound(id);
            for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) if (d.getType() == AudioDeviceInfo.TYPE_USB_DEVICE || d.getType() == AudioDeviceInfo.TYPE_USB_HEADSET) am.clearPreferredMixerAttributes(AS_MUSIC, d);
            new Thread(() -> {
                try {
                    Bitmap b = art(c, id, 600);
                    run(() -> { if (!queue.isEmpty() && queue.get(at) == id) { cover = b; told(); } });
                } catch (Exception e) {
                    // Without a picture, then.
                }
            }, "leafy-cover").start();
        }

        /** A USB card gets the song's own samples, past Android's mixer, when it can. */
        private boolean straight(int rate) {
            for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
                if (d.getType() != AudioDeviceInfo.TYPE_USB_DEVICE && d.getType() != AudioDeviceInfo.TYPE_USB_HEADSET) continue;
                AudioMixerAttributes best = null;
                for (AudioMixerAttributes m : am.getSupportedMixerAttributes(d)) {
                    if (m.getMixerBehavior() != AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT || m.getFormat().getSampleRate() != rate) continue;
                    // MediaPlayer gives 16 bits.
                    if (best == null || m.getFormat().getEncoding() == android.media.AudioFormat.ENCODING_PCM_16BIT) best = m;
                }
                if (best != null) return am.setPreferredMixerAttributes(AS_MUSIC, d, best);
                am.clearPreferredMixerAttributes(AS_MUSIC, d);
            }
            return false;
        }

        private boolean felt;

        /** Songs in the phone only: one from the network would be fetched twice. */
        private void feel() {
            boolean on = !queue.isEmpty() && queue.get(at) >= 0 && Pulse.on(c);
            if (!on && !felt) return;
            felt = on;
            try { Pulse.of(c).follow(now, queue.isEmpty() ? -1 : queue.get(at), on ? uri(at) : null, on && want && ready); } catch (java.io.IOException e) { /* Not one from the phone. */ }
        }

        void told() {
            plan();
            news();
            feel();
            if (queue.isEmpty()) return;
            MediaMetadata.Builder m = new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title).putString(MediaMetadata.METADATA_KEY_ARTIST, artist).putString(MediaMetadata.METADATA_KEY_ALBUM, album)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, now != null && ready ? Math.max(live(at) ? -1 : 0, now.getDuration()) : 0);
            if (!sound.isEmpty()) m.putString(Tone.KEY, sound);
            if (cover != null) m.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover);
            session.setMetadata(m.build());
            state(session);
            if (want) try { c.startForegroundService(new Intent(c, Stage.class)); } catch (RuntimeException e) { android.util.Log.w("leafy", String.valueOf(e)); }
            else if (Stage.now != null) Stage.now.rest();
        }

        private void state(MediaSession session) {
            session.setPlaybackState(new PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO)
                .setState(want ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, position(), 1)
                .addCustomAction(extra("shuffle", "Shuffle", "Losowo", android.R.drawable.ic_menu_sort_by_size, plain != null ? 1 : 0))
                .addCustomAction(extra("like", "Favourite", "Ulubione", android.R.drawable.btn_star, liked() ? 1 : 0))
                .addCustomAction(extra("repeat", "Repeat", "Powtarzanie", android.R.drawable.ic_menu_rotate, repeat)).build());
        }

        Notification card() {
            c.getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("music", say("Playing now", "Teraz gra"), NotificationManager.IMPORTANCE_LOW));
            return new Notification.Builder(c, "music").setSmallIcon(icon(c)).setContentTitle(title).setContentText(artist).setLargeIcon(cover).setContentIntent(session.getController().getSessionActivity()).setOngoing(want)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .addAction(act("prev", android.R.drawable.ic_media_previous, say("Previous", "Poprzedni")))
                .addAction(want ? act("pause", android.R.drawable.ic_media_pause, say("Pause", "Wstrzymaj")) : act("play", android.R.drawable.ic_media_play, say("Play", "Odtwórz")))
                .addAction(act("next", android.R.drawable.ic_media_next, say("Next", "Następny")))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2)).build();
        }

        private Notification.Action act(String what, int icon, String text) {
            return new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource("android", icon), text, PendingIntent.getForegroundService(c, 0, new Intent(c, Stage.class).setAction(what), PendingIntent.FLAG_IMMUTABLE)).build();
        }
    }

    /** Keeps the music on when the window is gone. */
    public static final class Stage extends Service {
        static Stage now;

        @Override public android.os.IBinder onBind(Intent i) { return null; }

        @Override
        public int onStartCommand(Intent i, int flags, int id) {
            now = this;
            Player p = Player.of(this);
            startForeground(1, p.card(), android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            switch (i == null || i.getAction() == null ? "" : i.getAction()) {
                case "prev" -> p.run(p::previous);
                case "next" -> p.run(() -> p.step(1, true));
                case "play" -> p.run(p::resume);
                case "pause" -> p.run(p::pause);
                default -> { if (!p.playing()) rest(); }
            }
            return START_NOT_STICKY;
        }

        /** Paused: the card stays, but can be swiped away. */
        void rest() {
            getSystemService(NotificationManager.class).notify(1, Player.of(this).card());
            stopForeground(STOP_FOREGROUND_DETACH);
        }

        @Override public void onTaskRemoved(Intent i) { if (!Player.of(this).playing()) { getSystemService(NotificationManager.class).cancel(1); stopSelf(); } }
        @Override public void onDestroy() { now = null; super.onDestroy(); }
    }
}
