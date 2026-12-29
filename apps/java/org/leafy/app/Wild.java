package org.leafy.app;

import android.os.Build;
import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.json.JSONArray;
import org.json.JSONObject;

/** Places where anyone puts files: itch.io, Game Jolt, releases on GitHub,
 *  GitLab and Codeberg. Nobody checks them there, so what comes from here goes
 *  through the page that shows what an app may do before it is installed. */
final class Wild {
    static final int ITCH = 4, JOLT = 5, GIT = 6, ROOT = 7, XPOSED = 8;
    private static final String MODULES = "https://raw.githubusercontent.com/Magisk-Modules-Alt-Repo/json-v2/main/json/modules.json", HOOKS = "https://backup.modules.lsposed.org/modules.json";
    private static final String WHO = "Mozilla/5.0 (Android 17; Mobile) LeafyStore";

    /** Where the file is, its hash or "", its size or 0. */
    record Found(String url, String sha256, long size) {}

    private static String call(String url, String cookie, String form, List<String> cookies) throws IOException {
        HttpURLConnection c = (HttpURLConnection) URI.create(url).toURL().openConnection();
        c.setConnectTimeout(15_000);
        c.setReadTimeout(30_000);
        c.setRequestProperty("User-Agent", WHO);
        if (cookie != null) c.setRequestProperty("Cookie", cookie);
        if (form != null) {
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type", form.startsWith("{") ? "application/json" : "application/x-www-form-urlencoded");
            try (var o = c.getOutputStream()) { o.write(form.getBytes(StandardCharsets.UTF_8)); }
        }
        int n = c.getResponseCode();
        if (n != 200) throw new IOException(c.getURL().getHost() + ": HTTP " + n);
        if (cookies != null) for (String s : c.getHeaderFields().getOrDefault("Set-Cookie", List.of())) cookies.add(s.split(";")[0]);
        try (var i = c.getInputStream()) { return new String(i.readAllBytes(), StandardCharsets.UTF_8); }
    }

    private static String get(String url) throws IOException { return call(url, null, null, null); }

    private static String in(String text, String pattern) {
        Matcher m = Pattern.compile(pattern, Pattern.DOTALL).matcher(text);
        return m.find() && m.group(1) != null ? m.group(1) : "";
    }

    private static String fold(String t) { return java.text.Normalizer.normalize(t, java.text.Normalizer.Form.NFD).replaceAll("\\p{M}", "").toLowerCase(); }

    private static String plain(String html) { return android.text.Html.fromHtml(html, 0).toString().replace('\uFFFC', ' ').trim(); }

    /** The way the store's lists have it; the place itself stands for the file's address. */
    private static String row(String id, String name, String about, String icon, String version, long size, long changed, String licence, String source, int repo, String... page) {
        List<Object> f = new ArrayList<>(List.of(id, name, about, icon, "", version, 1, size, id, "", 36, "", "", changed, licence, source, repo, 0, 0));
        f.addAll(List.of(page));
        return Part.row(f.toArray());
    }

    private static <T> List<T> all(List<Callable<T>> work) throws Exception {
        ExecutorService pool = Executors.newFixedThreadPool(6);
        try {
            List<T> out = new ArrayList<>();
            Exception last = null;
            for (Future<T> f : pool.invokeAll(work)) try { out.add(f.get()); } catch (java.util.concurrent.ExecutionException e) { last = (Exception) e.getCause(); }
            if (out.isEmpty() && last != null) throw last;
            return out;
        } finally { pool.shutdown(); }
    }

    static String find(String words) throws Exception {
        String q = URLEncoder.encode(words, StandardCharsets.UTF_8);
        return String.join("", all(List.of(() -> itches(q), () -> jolts(q))));
    }

    static String info(String id) throws Exception {
        String at = id.substring(id.indexOf(':') + 1);
        return id.startsWith("itch:") ? itch(at) : id.startsWith("jolt:") ? jolt(at) : git(at);
    }

    /** Modules for root and for Xposed, from the lists their makers send them to. */
    static String modules(int repo) throws Exception {
        StringBuilder b = new StringBuilder();
        if (repo == ROOT) {
            JSONArray all = new JSONObject(get(MODULES)).getJSONArray("modules");
            for (int i = 0; i < all.length(); i++) {
                JSONObject m = all.getJSONObject(i), last = null;
                JSONArray v = m.optJSONArray("versions");
                // Their numbers are not always in order; the time is.
                for (int k = 0; v != null && k < v.length(); k++) if (last == null || v.getJSONObject(k).optDouble("timestamp") >= last.optDouble("timestamp")) last = v.getJSONObject(k);
                if (last == null || !last.optString("zipUrl").startsWith("https://magisk-modules-alt-repo.github.io/")) continue;
                JSONObject track = m.optJSONObject("track");
                b.append(module("mod:" + m.getString("id"), m.optString("name"), m.optString("description"), last.optString("version"), last.optLong("size", m.optLong("size")), last.getString("zipUrl"), (long) last.optDouble("timestamp"), text(m, "license"), track == null ? "" : text(track, "source").replaceAll("\\.git$", ""), ROOT, m.optString("description"), text(m, "author")));
            }
            return b.toString();
        }
        JSONArray all = new JSONArray(get(HOOKS));
        for (int i = 0; i < all.length(); i++) {
            JSONObject m = all.getJSONObject(i), file = null;
            JSONArray r = m.optJSONArray("releases");
            if (m.optBoolean("hide") || r == null || r.length() == 0) continue;
            JSONArray files = r.getJSONObject(0).optJSONArray("releaseAssets");
            for (int k = 0; files != null && k < files.length() && file == null; k++) if (files.getJSONObject(k).optString("name").endsWith(".apk")) file = files.getJSONObject(k);
            if (file == null || !file.optString("downloadUrl").startsWith("https://github.com/Xposed-Modules-Repo/")) continue;
            // The number of the version stands before the name: 14-1.3.
            String tag = r.getJSONObject(0).optString("tagName");
            JSONArray who = m.optJSONArray("collaborators");
            JSONObject by = who == null || who.length() == 0 ? new JSONObject() : who.getJSONObject(0);
            String about = text(m, "summary");
            b.append(module(m.getString("name"), m.optString("description", m.getString("name")), about, tag.replaceFirst("^\\d+-", ""), file.optLong("size"), file.getString("downloadUrl"), java.time.Instant.parse(r.getJSONObject(0).getString("publishedAt")).getEpochSecond(), "", text(m, "url"), XPOSED, about, text(by, "name").isEmpty() ? text(by, "login") : text(by, "name")));
        }
        return b.toString();
    }

    private static String text(JSONObject o, String k) { return o.isNull(k) ? "" : o.optString(k); }

    private static String module(String id, String name, String about, String version, long size, String file, long changed, String licence, String source, int repo, String page, String who) {
        return Part.row(id, name, about, "", "", version, 1, size, file, "", 36, "", "", changed, licence, source, repo, 0, 0, page, "", "", who);
    }

    static Found file(String id) throws Exception {
        if (id.startsWith("https://magisk-modules-alt-repo.github.io/") || id.startsWith("https://github.com/Xposed-Modules-Repo/")) return new Found(id, "", 0);
        String at = id.substring(id.indexOf(':') + 1);
        if (id.startsWith("itch:")) {
            List<String> cookies = new ArrayList<>();
            String page = call(at, null, null, cookies);
            warned(page);
            String token = plain(in(page, "name=\"csrf_token\" value=\"([^\"]+)"));
            // Its files have numbers only on the page behind "download".
            if (!page.contains("data-upload_id")) {
                JSONObject d;
                try {
                    d = new JSONObject(call(at + "/download_url", String.join("; ", cookies), "csrf_token=" + URLEncoder.encode(token, StandardCharsets.UTF_8), null));
                } catch (IOException e) {
                    d = new JSONObject();
                }
                if (!d.optString("url").startsWith("https://")) throw new IOException(Part.say("The author asks for money first; fetch it in a browser", "Autor najpierw pyta o wpłatę; pobierz ją w przeglądarce"));
                page = call(d.getString("url"), String.join("; ", cookies), null, null);
            }
            String up = upload(page);
            JSONObject a = new JSONObject(call(at + "/file/" + in(up, "data-upload_id=\"(\\d+)"), String.join("; ", cookies), "csrf_token=" + URLEncoder.encode(token, StandardCharsets.UTF_8), null));
            if (!a.has("url")) throw new IOException(Part.say("itch.io did not give the file", "itch.io nie wydał pliku"));
            return new Found(a.getString("url"), "", size(up));
        }
        if (id.startsWith("jolt:")) {
            JSONObject b = build(overview(at));
            if (b == null) throw new IOException(Part.say("There is no file for Android", "Nie ma pliku na Androida"));
            String t = call("https://gamejolt.com/site-api/web/discover/games/builds/get-download-url/" + b.getLong("id"), null, "{}", null);
            return new Found(new JSONObject(t).getJSONObject("payload").getString("url"), "", b.getJSONObject("primary_file").optLong("filesize"));
        }
        JSONObject f = release(at).getJSONObject("leafy");
        return new Found(f.getString("url"), f.optString("sha256"), f.optLong("size"));
    }

    // ---- itch.io: its pages, as a browser without an account gets them ----

    private static String itches(String q) throws IOException {
        StringBuilder b = new StringBuilder();
        String s = get("https://itch.io/search?type=games&platform=android&q=" + q);
        for (String cell : s.split("(?=<div class=\"game_cell)")) {
            // Only what costs nothing and says it is for Android.
            if (!cell.contains("icon-android") || cell.contains("price_value")) continue;
            String url = in(cell, "class=\"title game_link\" href=\"([^\"]+)"), url2 = url.isEmpty() ? in(cell, "href=\"(https://[^\"]+\\.itch\\.io/[^\"]+)") : url;
            if (!url2.matches("https://[\\w-]+\\.itch\\.io/[\\w-]+")) continue;
            b.append(row("itch:" + url2, plain(in(cell, "class=\"title game_link\"[^>]*>([^<]*)")), plain(in(cell, "class=\"game_text\"[^>]*>([^<]*)")), in(cell, "data-lazy_src=\"([^\"]+)"), "", 0, 0, "", url2, ITCH));
        }
        return b.toString();
    }

    private static void warned(String page) throws IOException {
        if (page.contains("content_warning")) throw new IOException(Part.say("It warns of its contents (for adults); it opens only in a browser", "Ma ostrzeżenie o treści (dla dorosłych); otworzysz ją tylko w przeglądarce"));
    }

    /** The piece of a page about its file for Android. */
    private static String upload(String page) throws IOException {
        for (String u : page.split("(?=<div class=\"upload\">)")) if (u.contains("icon-android") && in(u, "class=\"name\"[^>]*title=\"([^\"]+)|$").toLowerCase().matches(".*\\.(apk|apks|xapk)")) return u;
        throw new IOException(Part.say("There is no file for Android", "Nie ma pliku na Androida"));
    }

    private static long size(String upload) {
        Matcher m = Pattern.compile("file_size\"><span>([\\d.]+) (kB|MB|GB)").matcher(upload);
        return m.find() ? (long) (Double.parseDouble(m.group(1)) * switch (m.group(2)) { case "kB" -> 1e3; case "MB" -> 1e6; default -> 1e9; }) : 0;
    }

    private static String itch(String url) throws IOException {
        String p = get(url), up = "";
        warned(p);
        // A page may tell of its files only after "download".
        if (p.contains("<div class=\"upload\">")) up = upload(p);
        StringBuilder pics = new StringBuilder();
        String shots = in(p, "class=\"screenshot_list\">(.*?)</div>");
        Matcher m = Pattern.compile("href=\"(https://[^\"\\s]+)\"").matcher(shots);
        while (m.find()) pics.append(m.group(1)).append(' ');
        return row("itch:" + url, plain(in(p, "class=\"game_title\"[^>]*>([^<]+)")), plain(in(p, "name=\"twitter:description\" content=\"([^\"]*)")), in(p, "property=\"og:image\" content=\"([^\"]+)"),
                in(up, "version_name\">(?:Version )?([^<]+)"), size(up), 0, "", url, ITCH,
                plain(in(p, "formatted_description user_formatted\">(.*?)</div>")), "", pics.toString().trim(), in(url, "https://([\\w-]+)\\."));
    }

    // ---- Game Jolt: what its own site asks its server ----

    private static JSONObject overview(String id) throws Exception {
        if (!id.matches("\\d+")) throw new IOException(id);
        return new JSONObject(get("https://gamejolt.com/site-api/web/discover/games/overview/" + id)).getJSONObject("payload");
    }

    private static JSONObject build(JSONObject o) {
        JSONArray l = o.optJSONArray("builds");
        for (int i = 0; l != null && i < l.length(); i++) {
            JSONObject f = l.optJSONObject(i).optJSONObject("primary_file");
            if (f != null && f.optString("filename").toLowerCase().endsWith(".apk")) return l.optJSONObject(i);
        }
        return null;
    }

    private static String version(JSONObject o, JSONObject b) {
        JSONArray l = o.optJSONArray("releases");
        for (int i = 0; l != null && i < l.length(); i++) if (l.optJSONObject(i).optLong("id") == b.optLong("game_release_id")) return l.optJSONObject(i).optString("version_number");
        return "";
    }

    private static String jolts(String q) throws Exception {
        List<Callable<String>> look = new ArrayList<>();
        // It marks no games for Android: those with files of "another" kind are asked about.
        for (String more : new String[] {"", "+android"}) {
            JSONArray l = new JSONObject(get("https://gamejolt.com/site-api/web/search/games?q=" + q + more)).getJSONObject("payload").getJSONArray("games");
            for (int i = 0; i < l.length() && look.size() < 24; i++) {
                JSONObject g = l.getJSONObject(i), can = g.optJSONObject("compatibility");
                if (can == null || !can.optBoolean("os_other") || g.optBoolean("has_adult_content")) continue;
                // It fills its answers up with whatever is liked: a word must be there.
                String title = fold(g.optString("title"));
                boolean fits = false;
                for (String w : fold(java.net.URLDecoder.decode(q, StandardCharsets.UTF_8)).split("\\s+")) fits |= w.length() > 2 && title.contains(w);
                if (!fits) continue;
                look.add(() -> { JSONObject o = overview(g.getString("id")), b = build(o); return b == null ? "" : jolt(g, o, b); });
            }
        }
        java.util.Set<String> once = new java.util.LinkedHashSet<>(look.isEmpty() ? List.of() : all(look));
        return String.join("", once);
    }

    private static String jolt(JSONObject g, JSONObject o, JSONObject b) {
        StringBuilder pics = new StringBuilder();
        JSONArray m = o.optJSONArray("mediaItems");
        for (int i = 0; m != null && i < m.length() && i < 6; i++) { String u = m.optJSONObject(i).optString("img_thumbnail"); if (u.startsWith("https://") && !u.contains(" ")) pics.append(u).append(' '); }
        String about = plain(o.optString("metaDescription"));
        return row("jolt:" + g.optString("id"), g.optString("title"), about.isEmpty() ? g.optJSONObject("developer").optString("display_name") : about, g.optString("img_thumbnail"), version(o, b), b.optJSONObject("primary_file").optLong("filesize"),
                b.optLong("updated_on"), "", "https://gamejolt.com/games/" + g.optString("path") + "/" + g.optString("id"), JOLT, about, "", pics.toString().trim(), g.optJSONObject("developer").optString("display_name"));
    }

    private static String jolt(String id) throws Exception {
        JSONObject g = new JSONObject(get("https://gamejolt.com/site-api/web/discover/games/" + id)).getJSONObject("payload").getJSONObject("game"), o = overview(id), b = build(o);
        if (b == null) throw new IOException(Part.say("There is no file for Android", "Nie ma pliku na Androida"));
        return jolt(g, o, b);
    }

    // ---- Releases: at is host/owner/project ----

    /** How well a file suits this phone; the least is the best, below 0 not at all. */
    private static int suits(String name) {
        String n = name.toLowerCase();
        if (!n.endsWith(".apk")) return -1;
        String abi = Build.SUPPORTED_ABIS[0];
        String[][] kinds = {{"arm64-v8a", "arm64", "aarch64"}, {"armeabi-v7a", "armv7", "arm32", "armeabi"}, {"x86_64", "x64"}, {"x86", "i686"}};
        int mine = -1, its = -1;
        for (int k = 0; k < kinds.length; k++) {
            if (kinds[k][0].equals(abi)) mine = k;
            for (String w : kinds[k]) if (its < 0 && n.contains(w)) its = k;
        }
        if (its >= 0 && its != mine) return -1;
        return (its == mine && its >= 0 ? 0 : n.contains("universal") ? 1 : 2) + (n.contains("foss") || n.contains("fdroid") ? 0 : 3) + (n.contains("debug") ? 20 : 0);
    }

    /** The newest release with a file for this phone, which stands under "leafy". */
    private static JSONObject release(String at) throws Exception {
        String[] p = at.split("/");
        String base = switch (p[0]) {
            case "github.com" -> "https://api.github.com/repos/" + p[1] + "/" + p[2] + "/releases?per_page=8";
            case "gitlab.com" -> "https://gitlab.com/api/v4/projects/" + p[1] + "%2F" + p[2] + "/releases?per_page=8";
            default -> "https://" + p[0] + "/api/v1/repos/" + p[1] + "/" + p[2] + "/releases?limit=8";
        };
        JSONArray l = new JSONArray(get(base));
        // Finished ones first, then whatever there is.
        for (int pass = 0; pass < 2; pass++) for (int i = 0; i < l.length(); i++) {
            JSONObject r = l.getJSONObject(i);
            if (pass == 0 && r.optBoolean("prerelease")) continue;
            JSONArray files = p[0].equals("gitlab.com") ? r.getJSONObject("assets").optJSONArray("links") : r.optJSONArray("assets");
            JSONObject best = null;
            int good = Integer.MAX_VALUE;
            for (int k = 0; files != null && k < files.length(); k++) {
                JSONObject f = files.getJSONObject(k);
                int s = suits(f.optString("name").toLowerCase().endsWith(".apk") ? f.optString("name") : f.optString("url"));
                if (s >= 0 && s < good) { good = s; best = f; }
            }
            if (best == null) continue;
            String url = best.optString("browser_download_url", best.optString("direct_asset_url", best.optString("url"))), sum = best.isNull("digest") ? "" : best.optString("digest");
            return r.put("leafy", new JSONObject().put("url", url).put("size", best.optLong("size")).put("sha256", sum.startsWith("sha256:") ? sum.substring(7) : ""));
        }
        throw new IOException(Part.say("None of its releases has an apk for this phone", "Żadne wydanie nie ma pliku apk na ten telefon"));
    }

    private static String git(String at) throws Exception {
        String[] p = at.split("/");
        JSONObject r = release(at), f = r.getJSONObject("leafy");
        boolean lab = p[0].equals("gitlab.com");
        JSONObject a = new JSONObject(get(switch (p[0]) {
            case "github.com" -> "https://api.github.com/repos/" + p[1] + "/" + p[2];
            case "gitlab.com" -> "https://gitlab.com/api/v4/projects/" + p[1] + "%2F" + p[2] + "?license=true";
            default -> "https://" + p[0] + "/api/v1/repos/" + p[1] + "/" + p[2];
        }));
        JSONObject own = a.optJSONObject("owner"), by = a.optJSONObject("license");
        String icon = lab ? a.isNull("avatar_url") ? "" : a.optString("avatar_url") : own == null || !own.optString("type", "Organization").equals("Organization") ? "" : own.optString("avatar_url");
        long when = 0;
        try { when = java.time.OffsetDateTime.parse(r.optString(lab ? "released_at" : "published_at")).toInstant().toEpochMilli(); } catch (java.time.DateTimeException e) { /* No day, then. */ }
        String news = r.isNull(lab ? "description" : "body") ? "" : r.optString(lab ? "description" : "body");
        return row("git:" + at, a.optString("name"), a.isNull("description") ? "" : a.optString("description"), icon, r.optString("tag_name").replaceFirst("^[vV](?=\\d)", ""), f.optLong("size"), when,
                by == null ? "" : by.optString("spdx_id", by.optString("nickname", "")), "https://" + at, GIT, "", news.replaceAll("[#*`>]", "").trim(), "", p[1]);
    }

    /** host/owner/project out of an address, or null. */
    static String project(String url) {
        Matcher m = Pattern.compile("^(?:https?://)?(?:www\\.)?(github\\.com|gitlab\\.com|codeberg\\.org|gitea\\.com)/([\\w.-]+)/([\\w.-]+?)(?:\\.git)?(?:[/?#].*)?$").matcher(url.trim());
        return m.matches() ? m.group(1) + "/" + m.group(2) + "/" + m.group(3) : null;
    }
}
