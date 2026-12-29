package org.leafy.app;

import android.content.ContentValues;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.provider.MediaStore;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Music that is not on the phone: free albums of the Internet Archive, radio
 * stations, and one's own server (Navidrome and others that speak Subsonic).
 * Its songs have numbers below zero.
 */
final class Net {
    /** One song: {@code small} is lighter, {@code best} without loss when there is one. */
    record Song(long id, String title, String artist, String album, long ms, int track, int year, long albumId, String note, String art, String small, String best, long smallSize, long bestSize) {
        boolean live() { return ms == 0 && note.startsWith("radio"); }
        String line() { return Part.row(id, title, artist, album, ms, track, year, "", 0, albumId, note, art, small, best, smallSize, bestSize); }
        static Song of(String line) {
            String[] f = line.split("\t", -1);
            return f.length < 16 ? null : new Song(Long.parseLong(f[0]), f[1], f[2], f[3], Long.parseLong(f[4]), Integer.parseInt(f[5]), Integer.parseInt(f[6]), Long.parseLong(f[9]), f[10], f[11], f[12], f[13], Long.parseLong(f[14]), Long.parseLong(f[15]));
        }
    }

    private static final String[] RADIO = {"https://de1.api.radio-browser.info", "https://de2.api.radio-browser.info", "https://fi1.api.radio-browser.info"};
    private static Net one;
    private final Context c;
    private final SharedPreferences server;
    /** All seen since the start; those played or put somewhere stay in a file. */
    private final Map<Long, Song> seen = new java.util.concurrent.ConcurrentHashMap<>();
    private final Map<Long, Song> kept = new LinkedHashMap<>();

    static synchronized Net of(Context c) {
        if (one == null) one = new Net(c.getApplicationContext());
        return one;
    }

    private Net(Context c) {
        this.c = c;
        server = c.getSharedPreferences("server", 0);
        try {
            for (String l : Files.readAllLines(file().toPath())) {
                Song s = Song.of(l);
                if (s != null) { kept.put(s.id, s); seen.put(s.id, s); }
            }
        } catch (IOException | RuntimeException e) {
            // None yet.
        }
    }

    private File file() { return new File(c.getFilesDir(), "net-songs"); }

    Song get(long id) { return seen.get(id); }

    synchronized String all() {
        StringBuilder b = new StringBuilder();
        for (Song s : kept.values()) b.append(s.line());
        return b.toString();
    }

    synchronized void keep(List<Long> ids) {
        boolean any = false;
        for (long id : ids) if (id < 0 && !kept.containsKey(id) && seen.get(id) != null) { kept.put(id, seen.get(id)); any = true; }
        if (!any) return;
        var i = kept.keySet().iterator();
        while (kept.size() > 3000 && i.hasNext()) { i.next(); i.remove(); }
        try { Files.writeString(file().toPath(), all()); } catch (IOException e) { android.util.Log.w("leafy", e); }
    }

    private static long number(String key) {
        try {
            byte[] h = MessageDigest.getInstance("SHA-256").digest(key.getBytes(StandardCharsets.UTF_8));
            return -(java.nio.ByteBuffer.wrap(h).getLong() >>> 11) - 1;
        } catch (java.security.GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    // ------------------------------------------------------------ the wire

    static HttpURLConnection dial(String url) throws IOException {
        for (int i = 0; i < 6; i++) {
            HttpURLConnection h = (HttpURLConnection) new URL(url).openConnection();
            h.setConnectTimeout(12_000);
            h.setReadTimeout(25_000);
            h.setInstanceFollowRedirects(false);
            h.setRequestProperty("User-Agent", "LeafyAOSP/0.1");
            int code = h.getResponseCode();
            if (code == 200) return h;
            String to = h.getHeaderField("Location");
            h.disconnect();
            if (code / 100 != 3 || to == null) throw new IOException("HTTP " + code);
            String next = new URL(new URL(url), to).toString();
            // Never from a closed line to an open one.
            if (url.startsWith("https:") && !next.startsWith("https:")) throw new IOException("http");
            url = next;
        }
        throw new IOException("Location");
    }

    private static String text(String url) throws IOException {
        try (InputStream in = dial(url).getInputStream()) { return new String(in.readAllBytes(), StandardCharsets.UTF_8); }
    }

    private static String enc(String s) { return URLEncoder.encode(s, StandardCharsets.UTF_8); }

    /** An address with its spaces and letters written as addresses want them. */
    private static String path(String s) { return Uri.encode(s, "/"); }

    interface Work { String run() throws Exception; }

    static String told(Work w) {
        try { return "ok\n" + w.run(); } catch (java.net.UnknownHostException | java.net.ConnectException | java.net.SocketTimeoutException e) {
            return "no\n" + Part.say("No connection", "Brak połączenia");
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
            return "no\n" + Part.f(String.valueOf(e.getMessage()));
        }
    }

    // ------------------------------------------------------------ looking

    /** Albums `A key name who note cover number`, stations as songs `S …`. */
    String find(String where, String words) throws Exception {
        return switch (where) {
            case "radio" -> radio(words);
            case "server" -> albums(words);
            default -> archive(words);
        };
    }

    String album(String key) throws Exception { return key.startsWith("ia:") ? item(key.substring(3)) : record(key.substring(3)); }

    /** Lucene's own signs are not for the person's words. */
    private static String words(String s) { return s.replaceAll("[^\\p{L}\\p{N} ']", " ").trim().replaceAll("\\s+", " "); }

    private String archive(String words) throws Exception {
        words = words(words);
        // What its makers gave to all: under a free licence, or concerts whose bands allow it.
        String q = "mediatype:(audio OR etree) AND (licenseurl:*creativecommons* OR collection:etree)" + (words.isEmpty() ? " AND collection:(netlabels)" : " AND (title:(" + words + ")^4 OR creator:(" + words + ")^4 OR subject:(" + words + "))") + " AND -collection:(podcasts OR librivoxaudio OR oldtimeradio OR audio_religion OR audio_news)";
        String t = text("https://archive.org/advancedsearch.php?q=" + enc(q) + "&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=creator&fl%5B%5D=licenseurl&fl%5B%5D=year&rows=60&page=1&output=json" + (words.isEmpty() ? "&sort%5B%5D=week+desc" : ""));
        JSONArray all = new JSONObject(t).getJSONObject("response").getJSONArray("docs");
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < all.length(); i++) {
            JSONObject o = all.getJSONObject(i);
            String id = o.getString("identifier");
            b.append("A\t").append(Part.row("ia:" + id, first(o, "title"), first(o, "creator"), licence(first(o, "licenseurl")), "https://archive.org/services/img/" + id, number("ia:" + id)));
        }
        return b.toString();
    }

    private static String first(JSONObject o, String k) {
        Object v = o.opt(k);
        if (v instanceof JSONArray a) v = a.opt(0);
        return v == null || v == JSONObject.NULL ? "" : v.toString();
    }

    private static String licence(String url) {
        if (url.isEmpty()) return Part.say("shared by the band", "za zgodą zespołu");
        if (url.contains("publicdomain")) return Part.say("public domain", "domena publiczna");
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("licenses/([a-z-]+)").matcher(url);
        return m.find() ? "CC " + m.group(1).toUpperCase(Locale.ROOT) : "Creative Commons";
    }

    private static long length(String s) {
        double t = 0;
        try { for (String p : s.split(":")) t = t * 60 + Double.parseDouble(p); } catch (NumberFormatException e) { return 0; }
        return (long) (t * 1000);
    }

    private static int digits(String s) {
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("\\d+").matcher(s);
        try { return m.find() ? Integer.parseInt(m.group()) : 0; } catch (NumberFormatException e) { return 0; }
    }

    private String item(String id) throws Exception {
        JSONObject all = new JSONObject(text("https://archive.org/metadata/" + path(id)));
        JSONObject meta = all.getJSONObject("metadata");
        JSONArray files = all.getJSONArray("files");
        // One song may lie there in five shapes; they name the one they were made of.
        Map<String, List<JSONObject>> songs = new TreeMap<>();
        for (int i = 0; i < files.length(); i++) {
            JSONObject f = files.getJSONObject(i);
            String n = f.optString("name").toLowerCase(Locale.ROOT);
            if (!n.matches(".*\\.(flac|mp3|ogg|opus|m4a)") || n.endsWith("_sample.mp3") || "true".equals(f.optString("private"))) continue;
            String from = f.optString("original");
            songs.computeIfAbsent(from.matches("(?i).*\\.(flac|mp3|ogg|opus|m4a|wav|aiff?|shn)") ? from : f.optString("name"), k -> new ArrayList<>()).add(f);
        }
        String album = first(meta, "title"), who = first(meta, "creator"), note = licence(first(meta, "licenseurl")) + " · archive.org", base = "https://archive.org/download/" + path(id) + "/";
        int year = digits(first(meta, "year").isEmpty() ? first(meta, "date") : first(meta, "year"));
        StringBuilder b = new StringBuilder();
        int n = 0;
        for (var e : songs.entrySet()) {
            JSONObject best = null, small = null;
            String title = "", artist = "", track = "", len = "";
            for (JSONObject f : e.getValue()) {
                String x = f.optString("name").toLowerCase(Locale.ROOT);
                if (x.endsWith(".flac")) best = f;
                else if (small == null || worth(f) > worth(small)) small = f;
                if (title.isEmpty()) title = first(f, "title");
                if (artist.isEmpty()) artist = first(f, "creator").isEmpty() ? first(f, "artist") : first(f, "creator");
                if (track.isEmpty()) track = first(f, "track");
                if (len.isEmpty() || length(len) == 0) len = first(f, "length");
            }
            if (small == null) small = best;
            if (title.isEmpty()) title = e.getKey().replaceAll(".*/", "").replaceAll("\\.[^.]+$", "").replace('_', ' ');
            n++;
            b.append(add(new Song(number("ia:" + id + "/" + e.getKey()), title, artist.isEmpty() ? who : artist, album, Math.max(1, length(len)), digits(track) > 0 ? digits(track) % 1000 : n, year, number("ia:" + id), note, "https://archive.org/services/img/" + id,
                base + path(small.optString("name")), best == null ? "" : base + path(best.optString("name")), small.optLong("size"), best == null ? 0 : best.optLong("size"))));
        }
        return b.toString();
    }

    private static int worth(JSONObject f) {
        String k = f.optString("format");
        return k.contains("VBR MP3") || k.contains("320") ? 5 : k.contains("MP3") && !k.contains("64") ? 4 : k.contains("Ogg") ? 3 : 1;
    }

    private String add(Song s) { seen.put(s.id, s); return s.line(); }

    private String radio(String words) throws Exception {
        String q = "/json/stations/search?limit=80&hidebroken=true&is_https=true&order=clickcount&reverse=true&" + (words.isBlank() ? "countrycode=" + Locale.getDefault().getCountry() : "name=" + enc(words.trim()));
        JSONArray all = stations(q);
        // Words that name no station may name what it plays.
        if (all.length() < 5 && !words.isBlank()) {
            JSONArray more = stations(q.replace("&name=", "&tag="));
            for (int i = 0; i < more.length(); i++) all.put(more.get(i));
        }
        StringBuilder b = new StringBuilder();
        java.util.Set<String> had = new java.util.HashSet<>();
        for (int i = 0; i < all.length(); i++) {
            JSONObject o = all.getJSONObject(i);
            String url = o.optString("url_resolved"), name = o.optString("name").trim();
            if (!url.startsWith("https://") || name.isEmpty() || !had.add(url)) continue;
            String art = o.optString("favicon");
            String tags = o.optString("tags").replace(",", ", ");
            String note = "radio" + (o.optInt("bitrate") > 0 ? " · " + o.optString("codec") + " " + o.optInt("bitrate") + " kb/s" : "");
            b.append("S\t").append(add(new Song(number("radio:" + o.optString("stationuuid")), name, tags.length() > 60 ? tags.substring(0, 60) + "…" : tags, o.optString("country"), 0, 0, 0, number("radio:" + o.optString("stationuuid")), note, art.startsWith("https://") ? art : "", url, "", 0, 0)));
        }
        return b.toString();
    }

    private static JSONArray stations(String q) throws Exception {
        IOException last = null;
        for (String h : RADIO) try { return new JSONArray(text(h + q)); } catch (IOException e) { last = e; }
        throw last;
    }

    // ------------------------------------------------------------ one's own server

    /** "address\tname", or nothing. */
    String server() { return server.getString("url", "").isEmpty() ? "" : server.getString("url", "") + "\t" + server.getString("user", ""); }

    /** Kept is not the password but what the protocol makes of it. */
    String server(String url, String user, String pass) throws Exception {
        if (url.isBlank()) { server.edit().clear().apply(); return ""; }
        url = url.trim().replaceAll("/+$", "");
        if (!url.contains("://")) url = "https://" + url;
        byte[] r = new byte[9];
        new java.security.SecureRandom().nextBytes(r);
        String salt = java.util.HexFormat.of().formatHex(r), token = java.util.HexFormat.of().formatHex(MessageDigest.getInstance("MD5").digest((pass + salt).getBytes(StandardCharsets.UTF_8)));
        rest(url + "/rest/ping?" + key(user.trim(), salt, token));
        server.edit().putString("url", url).putString("user", user.trim()).putString("salt", salt).putString("token", token).apply();
        return server();
    }

    private static String key(String user, String salt, String token) { return "u=" + enc(user) + "&s=" + salt + "&t=" + token + "&v=1.13.0&c=Leafy&f=json"; }

    private String at(String what) { return server.getString("url", "") + "/rest/" + what + (what.contains("?") ? "&" : "?") + key(server.getString("user", ""), server.getString("salt", ""), server.getString("token", "")); }

    private static JSONObject rest(String url) throws Exception {
        JSONObject o = new JSONObject(text(url)).getJSONObject("subsonic-response");
        if (!"ok".equals(o.optString("status"))) throw new IOException(o.has("error") ? o.getJSONObject("error").optString("message") : "?");
        return o;
    }

    private String albums(String words) throws Exception {
        if (server().isEmpty()) return "";
        JSONObject o = words.isBlank() ? rest(at("getAlbumList2?type=newest&size=100")).optJSONObject("albumList2") : rest(at("search3?songCount=60&albumCount=40&artistCount=0&query=" + enc(words.trim()))).optJSONObject("searchResult3");
        StringBuilder b = new StringBuilder();
        JSONArray all = o == null ? null : o.optJSONArray("album");
        for (int i = 0; all != null && i < all.length(); i++) {
            JSONObject a = all.getJSONObject(i);
            b.append("A\t").append(Part.row("su:" + a.getString("id"), a.optString("name"), a.optString("artist"), a.optInt("year") > 0 ? "" + a.optInt("year") : "", "cover:" + a.optString("coverArt"), number(server.getString("url", "") + a.getString("id"))));
        }
        all = o == null ? null : o.optJSONArray("song");
        for (int i = 0; all != null && i < all.length(); i++) b.append("S\t").append(song(all.getJSONObject(i)));
        return b.toString();
    }

    private String record(String id) throws Exception {
        JSONArray all = rest(at("getAlbum?id=" + enc(id))).getJSONObject("album").optJSONArray("song");
        StringBuilder b = new StringBuilder();
        for (int i = 0; all != null && i < all.length(); i++) b.append(song(all.getJSONObject(i)));
        return b.toString();
    }

    private String song(JSONObject o) {
        String home = server.getString("url", ""), kind = o.optString("suffix").toUpperCase(Locale.ROOT);
        return add(new Song(number(home + "/" + o.optString("id")), o.optString("title"), o.optString("artist"), o.optString("album"), Math.max(1, o.optLong("duration") * 1000), o.optInt("discNumber") > 1 ? o.optInt("track") + 1000 * o.optInt("discNumber") : o.optInt("track"), o.optInt("year"),
            number(home + o.optString("albumId")), kind + (o.optInt("bitRate") > 0 ? " " + o.optInt("bitRate") + " kb/s" : "") + " · " + Uri.parse(home).getHost(), "cover:" + o.optString("coverArt"), "stream:" + o.optString("id"), "FLAC".equals(kind) ? "whole:" + o.optString("id") : "", 0, o.optLong("size")));
    }

    /** An address as it is now: those of the server are signed when asked for. */
    private String real(String u) {
        int i = u.indexOf(':');
        String id = enc(u.substring(i + 1));
        return switch (u.substring(0, Math.max(0, i))) {
            case "stream" -> at("stream?id=" + id);
            case "whole" -> at("stream?format=raw&id=" + id);
            case "cover" -> at("getCoverArt?size=900&id=" + id);
            default -> u;
        };
    }

    /** Without loss when the line costs nothing. */
    Uri play(long id) throws IOException {
        Song s = seen.get(id);
        if (s == null) throw new IOException("unknown");
        android.net.ConnectivityManager m = c.getSystemService(android.net.ConnectivityManager.class);
        return Uri.parse(real(!s.best.isEmpty() && !m.isActiveNetworkMetered() ? s.best : s.small));
    }

    String sound(long id) {
        Song s = seen.get(id);
        if (s == null || s.note.startsWith("radio")) return s == null ? "" : s.note.replaceFirst("radio( · )?", "");
        if (s.small.startsWith("stream:")) return s.note;
        android.net.ConnectivityManager m = c.getSystemService(android.net.ConnectivityManager.class);
        String u = !s.best.isEmpty() && !m.isActiveNetworkMetered() ? s.best : s.small;
        return u.substring(u.lastIndexOf('.') + 1).toUpperCase(Locale.ROOT) + " · archive.org";
    }

    // ------------------------------------------------------------ pictures

    /** Not on the main thread. */
    Bitmap art(String from, int side) throws IOException {
        if (from.isEmpty()) throw new IOException("none");
        File dir = new File(c.getCacheDir(), "net-art"), f = new File(dir, Long.toHexString(number(from)));
        byte[] b;
        if (f.exists()) b = Files.readAllBytes(f.toPath());
        else {
            try (InputStream in = dial(real(from)).getInputStream()) { b = in.readNBytes(8 << 20); }
            dir.mkdirs();
            File[] old = dir.listFiles();
            if (old != null && old.length > 400) for (File x : old) x.delete();
            Files.write(f.toPath(), b);
        }
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(b, 0, b.length, o);
        o.inSampleSize = Integer.highestOneBit(Math.max(1, Math.min(o.outWidth, o.outHeight) / side));
        o.inJustDecodeBounds = false;
        Bitmap p = BitmapFactory.decodeByteArray(b, 0, b.length, o);
        if (p == null) throw new IOException("picture");
        int s = Math.min(p.getWidth(), p.getHeight());
        return Bitmap.createBitmap(p, (p.getWidth() - s) / 2, (p.getHeight() - s) / 2, s, s);
    }

    // ------------------------------------------------------------ to the phone

    interface Far { void at(int percent); }

    /** Into Music/ARTIST/ALBUM, where the library finds it. */
    void load(long id, Far far) throws Exception {
        Song s = seen.get(id);
        if (s == null || s.live()) throw new IOException(Part.say("Radio cannot be downloaded", "Radia nie da się pobrać"));
        String from = s.best.isEmpty() ? s.small : s.best;
        long size = s.best.isEmpty() ? s.smallSize : s.bestSize;
        HttpURLConnection h = dial(real(from.replaceFirst("^stream:", "whole:")));
        if (h.getContentLengthLong() > 0) size = h.getContentLengthLong();
        String kind = String.valueOf(h.getContentType()).toLowerCase(Locale.ROOT), end = kind.contains("flac") ? "flac" : kind.contains("ogg") || kind.contains("opus") ? "ogg" : kind.contains("mp4") || kind.contains("m4a") ? "m4a" : "mp3";
        if (from.startsWith("https://archive.org/")) end = from.substring(from.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        ContentValues v = new ContentValues();
        v.put("_display_name", clean((s.track % 1000 > 0 ? String.format(Locale.ROOT, "%02d ", s.track % 1000) : "") + s.title) + "." + end);
        v.put("mime_type", switch (end) { case "flac" -> "audio/flac"; case "ogg", "opus" -> "audio/ogg"; case "m4a" -> "audio/mp4"; default -> "audio/mpeg"; });
        v.put("relative_path", "Music/" + clean(s.artist) + "/" + clean(s.album));
        v.put("is_pending", 1);
        android.content.ContentResolver r = c.getContentResolver();
        Uri to = r.insert(MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), v);
        if (to == null) throw new IOException(Part.say("No room for it", "Brak miejsca"));
        Haul.called("song" + id, s.title);
        try {
            long n = 0;
            int told = -1;
            try (InputStream in = h.getInputStream(); OutputStream out = r.openOutputStream(to)) {
                byte[] b = new byte[1 << 16];
                for (int k; (k = in.read(b)) > 0; ) {
                    out.write(b, 0, k);
                    n += k;
                    int p = (int) (n * 100 / Math.max(1, Math.max(n, size)));
                    if (p > told + 1) { told = p; far.at(p); Haul.at(c, "song" + id, p); }
                }
            }
            if (size > 0 && n < size) throw new IOException(Part.say("The connection broke", "Połączenie zerwane"));
            v.clear();
            v.put("is_pending", 0);
            r.update(to, v, null, null);
        } catch (Exception e) {
            r.delete(to, null, null);
            throw e;
        } finally {
            Haul.end("song" + id);
        }
    }

    private static String clean(String s) {
        s = s.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", " ").replaceAll("\\s+", " ").replaceAll("^[. ]+|[. ]+$", "");
        return s.isEmpty() ? "—" : s.length() > 80 ? s.substring(0, 80).trim() : s;
    }
}
