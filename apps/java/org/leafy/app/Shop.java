package org.leafy.app;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.PermissionInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Build;
import android.util.JsonReader;
import android.util.JsonToken;
import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.DigestInputStream;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.Map;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import org.json.JSONArray;
import org.json.JSONObject;

/** The store and the installer: F-Droid's signed lists, Leafy's own apps, files from anywhere. */
final class Shop extends Part {
    /** Address, and the fingerprint of whoever signs the list. */
    private static final String[][] REPOS = {
        {"https://f-droid.org/repo", "43238d512c1e5eb2d6569f4a3afbf5523418b82e0a3ed1552770abb9a9c9ccab"},
        {"https://apt.izzysoft.de/fdroid/repo", "3bf0d6abfeae2f401707b6d966be743bf0eee49c2561b9ba39073711f628937a"},
        {"https://repo.microg.org/fdroid/repo", "9bd06727e62796c0130eb6dab39b73157451582cbd138e86c468acc395d14165"},
    };
    /** More of them, for the person to add with one tap. */
    private static final String[][] MORE = {
        {"Guardian Project", "https://guardianproject.info/fdroid/repo", "b7c2eefd8dac7806af67dfcd92eb18126bc08312a7f2d6f3862e46013c7a6135", "Tor Browser, Orbot", "Tor Browser, Orbot"},
        {"IronFox", "https://fdroid.ironfoxoss.org/fdroid/repo", "c5e291b5a571f9c8cd9a9799c2c94e02ec9703948893f2ca756d67b94204f904", "A hardened Firefox", "Utwardzony Firefox"},
        {"Molly", "https://molly.im/fdroid/foss/fdroid/repo", "5198daef37fc23c14d5ee32305b2af45787bd7df2034de33ad302bdb3446df74", "Signal with more protection", "Signal z dodatkową ochroną"},
        {"SimpleX Chat", "https://app.simplex.chat/fdroid/repo", "9f358ff284d1f71656a2bfaf0e005deae6aa14143720e089f11ff2ddcfeb01ba", "Chat without accounts", "Komunikator bez kont"},
        {"Session", "https://fdroid.getsession.org/fdroid/repo", "db0e5297eb65cc22d6bd93c869943bdcfcb6a07dc69a48a0dd8c7ba698ec04e6", "Chat without a phone number", "Komunikator bez numeru telefonu"},
        {"Threema Libre", "https://releases.threema.ch/fdroid/repo", "5734e753899b25775d90fe85362a49866e05ac4f83c05bef5a92880d2910639e", "Paid Swiss chat", "Płatny szwajcarski komunikator"},
        {"Briar", "https://briarproject.org/fdroid/repo", "1fb874bee7276d28ecb2c9b06e8a122ec4bcb4008161436ce474c257cbf49bd6", "Chat that works without a network", "Komunikator działający bez sieci"},
        {"Bitwarden", "https://mobileapp.bitwarden.com/fdroid/repo", "bc54ea6fd1cd5175bcccc47c561c5726e1c3ed7e686b6db4b18bac843a3efe6c", "Passwords", "Hasła"},
        {"FUTO", "https://app.futo.org/fdroid/repo", "39d47869d29cbfce4691d9f7e6946a7b6d7e6ff4883497e6e675744ecdfa6d6d", "Grayjay, voice input", "Grayjay, pisanie głosem"},
        {"Brave", "https://brave-browser-apk-release.s3.brave.com/fdroid/repo", "3c60de135aa19ec949e998469c908f7171885c1e2805f39eb403ddb0f37b4bd2", "Browser", "Przeglądarka"},
        {"NewPipe", "https://archive.newpipe.net/fdroid/repo", "e2402c78f9b97c6c89e97db914a2751fda1d02fe2039cc0897a462bdb57e7501", "Newest versions sooner", "Najnowsze wersje szybciej"},
        {"Collabora Office", "https://www.collaboraoffice.com/downloads/fdroid/repo", "573258c84e149b5f4d9299e7434b2b69a8410372921d4ae586ba91ec767892cc", "Documents", "Dokumenty"},
        {"KDE", "https://cdn.kde.org/android/stable-releases/fdroid/repo", "13784ba6c80ff4e2181e55c56f961eed5844cea16870d3b38d58780b85e1158f", "Apps of KDE", "Aplikacje KDE"},
        {"NetHunter", "https://store.nethunter.com/repo", "fe7a23dfc003a1cf2d2add2469b9c0c49b206ba5dc9edd6563b3b7eb6a8f5fab", "Tools for testing security", "Narzędzia do testów bezpieczeństwa"},
    };
    /** Added ones have numbers from here on. */
    private static final int OWN = 10;

    /** Number → address, fingerprint, name of the lists that are followed. */
    private java.util.TreeMap<Integer, String[]> repos() {
        java.util.TreeMap<Integer, String[]> m = new java.util.TreeMap<>();
        for (int i = 0; i < REPOS.length; i++) m.put(i, REPOS[i]);
        try { for (String l : java.nio.file.Files.readAllLines(in("repos").toPath())) { String[] f = l.split("\t"); if (f.length > 3) m.put(Integer.parseInt(f[0]), new String[] {f[1], f[2], f[3]}); } } catch (java.io.IOException e) { /* None were added. */ }
        return m;
    }

    private void keep(java.util.TreeMap<Integer, String[]> m) throws java.io.IOException {
        StringBuilder b = new StringBuilder();
        for (var e : m.tailMap(OWN).entrySet()) b.append(row(e.getKey(), e.getValue()[0], e.getValue()[1], e.getValue()[2]));
        java.nio.file.Files.writeString(in("repos").toPath(), b);
    }

    /** Projects that are followed for their releases, and the package each turned out to be. */
    private synchronized java.util.TreeMap<String, String> gits() {
        java.util.TreeMap<String, String> m = new java.util.TreeMap<>();
        try { for (String l : java.nio.file.Files.readAllLines(in("gits").toPath())) { String[] f = l.split("\t", -1); m.put(f[0], f.length > 1 ? f[1] : ""); } } catch (java.io.IOException e) { /* None. */ }
        return m;
    }

    private synchronized void keepGits(java.util.Map<String, String> m) throws java.io.IOException {
        StringBuilder b = new StringBuilder();
        m.forEach((k, v) -> b.append(row(k, v)));
        java.nio.file.Files.writeString(in("gits").toPath(), b);
    }

    /** Adds what an address leads to; says its name. */
    private String add(String what) throws Exception {
        // A game for an emulator, or an archive that may hold one.
        String file = Uri.parse(what.trim()).getLastPathSegment();
        if (what.trim().startsWith("https://") && file != null && (Rom.is(file) || file.toLowerCase().endsWith(".zip"))) {
            File f = new File(a.getCacheDir(), "game");
            try (InputStream in = dial(what.trim().replace(" ", "%20")).getInputStream(); OutputStream out = new FileOutputStream(f)) {
                in.transferTo(out);
                return "game\t" + Rom.add(a, f, file);
            } finally { f.delete(); }
        }
        String at = Wild.project(what);
        if (at != null) {
            String line = Wild.info("git:" + at);
            java.nio.file.Files.writeString(in("got-" + at.replace('/', '-')).toPath(), line);
            var g = gits();
            g.putIfAbsent("git:" + at, "");
            keepGits(g);
            return "git\t" + line.split("\t")[1];
        }
        // fdroidrepos://…, https://fdroid.link/#https://…, …?fingerprint=…
        String url = what.trim().replaceFirst("^https://fdroid\\.link/#", "").replaceFirst("^fdroidrepos?://", "https://");
        Uri u = Uri.parse(url);
        if (!"https".equals(u.getScheme()) || u.getHost() == null) throw new java.io.IOException(say("This is not the address of a repository or a project", "To nie jest adres repozytorium ani projektu"));
        String print = u.getQueryParameter("fingerprint");
        String base = url.replaceFirst("[?#].*$", "").replaceFirst("/+$", ""), name = u.getHost();
        for (String[] m : MORE) if (m[1].equals(base)) { name = m[0]; print = m[2]; }
        var all = repos();
        for (String[] r : all.values()) if (r[0].equals(base)) throw new java.io.IOException(say("It is here already", "Już tu jest"));
        // Without a fingerprint in the address the first answer is believed, and kept to.
        String signed = signer(base);
        if (print != null && !signed.equals(print.toLowerCase().replaceAll("[^0-9a-f]", ""))) throw new SecurityException(say("Signed by someone else than the address says", "Podpisał je ktoś inny, niż mówi adres"));
        int n = Math.max(OWN, all.lastKey() + 1);
        all.put(n, new String[] {base, signed, name});
        keep(all);
        work.execute(() -> sync(false));
        return "repo\t" + name;
    }

    private String signer(String base) throws Exception {
        String[] who = {""};
        entry(base, OWN - 1, who);
        return who[0];
    }

    private static volatile Shop front;
    private static volatile boolean syncing;
    private final java.util.concurrent.ExecutorService work = java.util.concurrent.Executors.newFixedThreadPool(2);
    /** What lies in a file that waits to be installed. */
    private File given;

    @Override
    String start(Intent i) {
        front = this;
        whole = a.getApplicationContext();
        Uri u = i.getData();
        if (u == null && Intent.ACTION_SEND.equals(i.getAction())) u = i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        // Back from the recent apps: the file was dealt with long ago.
        if (u == null || (i.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return null;
        if ("market".equals(u.getScheme()) || "https".equals(u.getScheme())) {
            String id = u.getQueryParameter("id");
            if (id == null && u.getPath() != null && u.getPath().contains("/packages/")) id = u.getLastPathSegment();
            String q = u.getQueryParameter("q");
            return id != null ? "app " + id : q != null ? "find " + q : null;
        }
        Uri from = u;
        work.execute(() -> take(from));
        return "file";
    }

    @Override void stop() { if (front == this) front = null; }

    @Override void shown(boolean on) { if (on) a.tell("shown\n"); }

    private static volatile android.content.Context whole;

    static void say_(String what) {
        Shop s = front;
        if (s != null) s.a.tell(what);
        // The same for the notification.
        String[] p = what.split("[\n\t]", 3);
        if (whole == null || p.length < 2 || p[1].equals("given")) return;
        switch (p[0]) {
            case "load" -> Haul.at(whole, p[1], Integer.parseInt(p[2]));
            case "installing" -> Haul.at(whole, p[1], 100);
            case "done", "failed", "wild" -> Haul.end(p[1]);
            default -> {}
        }
    }

    private File in(String name) { return new File(a.getFilesDir(), name); }

    // ------------------------------------------------------------ lists

    private static HttpURLConnection dial(String url) throws Exception {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15_000);
        c.setReadTimeout(30_000);
        if (c.getResponseCode() != 200) throw new java.io.IOException("HTTP " + c.getResponseCode());
        return c;
    }

    private static String hex(byte[] b) {
        StringBuilder s = new StringBuilder();
        for (byte x : b) s.append(String.format("%02x", x));
        return s.toString();
    }

    /** The signed first page of a list; it names the file with the rest and its hash. */
    private JSONObject entry(int n) throws Exception {
        String[] r = repos().get(n), who = {""};
        JSONObject o = entry(r[0], n, who);
        if (!who[0].equals(r[1])) throw new SecurityException("signature");
        return o;
    }

    /** The same, from any address; tells who signed it. */
    private JSONObject entry(String base, int n, String[] signer) throws Exception {
        File jar = new File(a.getCacheDir(), "entry" + n + ".jar");
        try (InputStream in = dial(base + "/entry.jar").getInputStream(); OutputStream out = new FileOutputStream(jar)) { in.transferTo(out); }
        try (JarFile j = new JarFile(jar, true)) {
            JarEntry e = j.getJarEntry("entry.json");
            String text;
            // (The signature is checked while it is read.)
            try (InputStream in = j.getInputStream(e)) { text = new String(in.readAllBytes(), StandardCharsets.UTF_8); }
            java.security.cert.Certificate[] who = e.getCertificates();
            if (who == null) throw new SecurityException("signature");
            signer[0] = hex(MessageDigest.getInstance("SHA-256").digest(who[0].getEncoded()));
            return new JSONObject(text);
        }
    }

    private static Object value(JsonReader r) throws Exception {
        switch (r.peek()) {
            case BEGIN_OBJECT: {
                JSONObject o = new JSONObject();
                r.beginObject();
                while (r.hasNext()) { String k = r.nextName(); o.put(k, value(r)); }
                r.endObject();
                return o;
            }
            case BEGIN_ARRAY: {
                JSONArray l = new JSONArray();
                r.beginArray();
                while (r.hasNext()) l.put(value(r));
                r.endArray();
                return l;
            }
            case BOOLEAN: return r.nextBoolean();
            case NULL: r.nextNull(); return JSONObject.NULL;
            case NUMBER: { String s = r.nextString(); try { return Long.parseLong(s); } catch (NumberFormatException e) { return Double.parseDouble(s); } }
            default: return r.nextString();
        }
    }

    /** The text in the person's language, or the nearest there is. */
    private static Object local(JSONObject o) {
        if (o == null || o.length() == 0) return null;
        String l = java.util.Locale.getDefault().getLanguage();
        for (String k : new String[] {l, l + "-" + java.util.Locale.getDefault().getCountry(), "en-US", "en", "en-GB"}) if (o.has(k)) return o.opt(k);
        return o.opt(o.keys().next());
    }

    private static String text(JSONObject o, String k) { Object v = local(o.optJSONObject(k)); return v instanceof String s ? s : ""; }

    private void sync(boolean force) {
        if (syncing) return;
        syncing = true;
        boolean any = false;
        try {
            for (int n : repos().keySet()) {
                try { any |= sync(n, force); } catch (Exception e) { android.util.Log.w("leafy", e); say_("trouble\n" + n); }
            }
        } finally {
            syncing = false;
            say_("index\n" + (any ? 1 : 0));
        }
    }

    private boolean sync(int n, boolean force) throws Exception {
        File list = in("list" + n), about = in("about" + n), mark = in("mark" + n);
        if (!force && list.exists() && System.currentTimeMillis() - mark.lastModified() < 12 * 3_600_000L) return false;
        JSONObject index = entry(n).getJSONObject("index");
        String want = index.getString("sha256");
        if (list.exists() && mark.exists() && java.nio.file.Files.readString(mark.toPath()).equals(want)) { mark.setLastModified(System.currentTimeMillis()); return false; }
        long size = index.optLong("size", 1);
        File newList = in("list" + n + ".new"), newAbout = in("about" + n + ".new");
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        long[] seen = {0};
        try (InputStream net = new DigestInputStream(new BufferedInputStream(dial(repos().get(n)[0] + index.getString("name")).getInputStream(), 1 << 16), sha);
             InputStream counted = new java.io.FilterInputStream(net) {
                 private long told;
                 @Override public int read(byte[] b, int o, int l) throws java.io.IOException {
                     int k = super.read(b, o, l);
                     if (k > 0) { seen[0] += k; if (seen[0] - told > size / 60) { told = seen[0]; say_("sync\n" + n + " " + seen[0] * 100 / size); } }
                     return k;
                 }
             };
             java.io.Writer rows = java.nio.file.Files.newBufferedWriter(newList.toPath());
             java.io.BufferedOutputStream texts = new java.io.BufferedOutputStream(new FileOutputStream(newAbout))) {
            JsonReader r = new JsonReader(new InputStreamReader(counted, StandardCharsets.UTF_8));
            long at = 0;
            String base = repos().get(n)[0];
            r.beginObject();
            while (r.hasNext()) {
                if (!r.nextName().equals("packages")) { r.skipValue(); continue; }
                r.beginObject();
                while (r.hasNext()) {
                    String id = r.nextName();
                    JSONObject p = (JSONObject) value(r);
                    byte[] more = new byte[0];
                    String line = line(id, p, n, n < OWN ? "" : base);
                    if (line == null) continue;
                    more = more(p, n < OWN ? "" : base).getBytes(StandardCharsets.UTF_8);
                    rows.write(line + "\t" + at + "\t" + more.length + "\n");
                    texts.write(more);
                    at += more.length;
                }
                r.endObject();
            }
            r.endObject();
            // To the very last byte: the hash is of the whole file.
            counted.transferTo(OutputStream.nullOutputStream());
        }
        if (!hex(sha.digest()).equals(want)) {
            newList.delete();
            newAbout.delete();
            throw new SecurityException("hash");
        }
        newAbout.renameTo(about);
        newList.renameTo(list);
        java.nio.file.Files.writeString(mark.toPath(), want);
        return true;
    }

    /** id, name, summary, icon, categories, version name, code, size, address, hash, target, permissions, warnings, changed, licence, source, repo. */
    private static String line(String id, JSONObject p, int n, String base) throws Exception {
        JSONObject m = p.getJSONObject("metadata"), vs = p.optJSONObject("versions");
        if (vs == null) return null;
        JSONObject best = null;
        long code = -1;
        String signer = m.optString("preferredSigner");
        for (java.util.Iterator<String> i = vs.keys(); i.hasNext(); ) {
            JSONObject v = vs.getJSONObject(i.next()), f = v.getJSONObject("manifest");
            JSONObject sdk = f.optJSONObject("usesSdk");
            if (sdk != null && sdk.optInt("minSdkVersion", 1) > Build.VERSION.SDK_INT) continue;
            JSONArray abis = f.optJSONArray("nativecode");
            if (abis != null && abis.length() > 0) {
                boolean fits = false;
                for (int k = 0; k < abis.length(); k++) for (String s : Build.SUPPORTED_ABIS) fits |= s.equals(abis.getString(k));
                if (!fits) continue;
            }
            JSONObject by = f.optJSONObject("signer");
            JSONArray sums = by == null ? null : by.optJSONArray("sha256");
            if (!signer.isEmpty() && sums != null && sums.length() > 0 && !signer.equals(sums.getString(0))) continue;
            // Unfinished versions are for those who look for them.
            if (v.optJSONArray("releaseChannels") != null && v.getJSONArray("releaseChannels").length() > 0 && best != null) continue;
            long c = f.optLong("versionCode");
            if (c > code) { code = c; best = v; }
        }
        if (best == null) return null;
        JSONObject f = best.getJSONObject("manifest"), file = best.getJSONObject("file");
        StringBuilder perms = new StringBuilder();
        JSONArray ps = f.optJSONArray("usesPermission");
        for (int i = 0; ps != null && i < ps.length(); i++) perms.append(ps.getJSONObject(i).optString("name").replace("android.permission.", "")).append(' ');
        StringBuilder anti = new StringBuilder();
        for (JSONObject w : new JSONObject[] {best.optJSONObject("antiFeatures"), m.optJSONObject("antiFeatures")}) {
            if (w != null) for (java.util.Iterator<String> i = w.keys(); i.hasNext(); ) { String k = i.next(); if (anti.indexOf(k) < 0) anti.append(k).append(' '); }
        }
        JSONArray cs = m.optJSONArray("categories");
        StringBuilder cats = new StringBuilder();
        for (int i = 0; cs != null && i < cs.length(); i++) cats.append(i > 0 ? "|" : "").append(cs.getString(i));
        Object icon = local(m.optJSONObject("icon"));
        JSONObject sdk = f.optJSONObject("usesSdk");
        String name = text(m, "name");
        return row(id, name.isEmpty() ? id : name, text(m, "summary"), icon instanceof JSONObject o && !o.optString("name").isEmpty() ? base + o.optString("name") : "", cats, f.optString("versionName"), code, file.optLong("size"), base + file.optString("name"), file.optString("sha256"),
            sdk == null ? 1 : sdk.optInt("targetSdkVersion", 1), perms.toString().trim(), anti.toString().trim(), m.optLong("lastUpdated"), m.optString("license"), m.optString("sourceCode"), n).stripTrailing();
    }

    /** The long text, what is new, and pictures: read when the page opens. */
    private static String more(JSONObject p, String base) throws Exception {
        JSONObject m = p.getJSONObject("metadata");
        String about = android.text.Html.fromHtml(text(m, "description").replace("\n", "<br>"), 0).toString().trim();
        long newest = -1;
        String news = "";
        JSONObject vs = p.getJSONObject("versions");
        for (java.util.Iterator<String> i = vs.keys(); i.hasNext(); ) {
            JSONObject v = vs.getJSONObject(i.next());
            long c = v.getJSONObject("manifest").optLong("versionCode");
            if (c > newest) { newest = c; news = text(v, "whatsNew"); }
        }
        StringBuilder pics = new StringBuilder();
        JSONObject shots = m.optJSONObject("screenshots");
        Object l = shots == null ? null : local(shots.optJSONObject("phone"));
        if (l instanceof JSONArray list) for (int i = 0; i < Math.min(8, list.length()); i++) pics.append(base).append(list.getJSONObject(i).optString("name")).append(' ');
        return f(about) + "\t" + f(news.trim()) + "\t" + pics.toString().trim() + "\t" + f(m.optString("authorName"));
    }

    // ------------------------------------------------------------ apps

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "sync": work.execute(() -> sync(!arg.isEmpty())); return "";
            case "syncing": return syncing ? "1" : "";
            case "list": {
                StringBuilder b = new StringBuilder();
                for (int n : repos().keySet()) if (in("list" + n).exists()) b.append(java.nio.file.Files.readString(in("list" + n).toPath()));
                return b.toString();
            }
            case "more": {
                String[] p = arg.split(" ");
                try (RandomAccessFile f = new RandomAccessFile(in("about" + p[0]), "r")) {
                    byte[] b = new byte[Integer.parseInt(p[2])];
                    f.seek(Long.parseLong(p[1]));
                    f.readFully(b);
                    return new String(b, StandardCharsets.UTF_8);
                }
            }
            case "play": {
                File f = in("play-on");
                if (arg.equals("on")) java.nio.file.Files.writeString(f.toPath(), "1");
                if (arg.equals("off")) { f.delete(); new Play(a).forget(); }
                return f.exists() ? "1" : "";
            }
            case "playfind": return asked(() -> new Play(a).search(arg));
            case "playinfo": return asked(() -> new Play(a).details(List.of(arg.split(" "))));
            // Only what came from there is asked about there.
            case "playmine": {
                List<String> l = new ArrayList<>(mine());
                l.removeIf(id -> { try { a.getPackageManager().getPackageInfo(id, 0); return false; } catch (PackageManager.NameNotFoundException e) { return true; } });
                return l.isEmpty() ? "ok\n" : asked(() -> new Play(a).details(l));
            }
            case "playget": {
                // id, code, fingerprints of its authors
                String[] p = arg.split("\t", -1);
                work.execute(() -> pieces(p[0], Long.parseLong(p[1]), p[2]));
                return "";
            }
            case "wildfind": return asked(() -> Wild.find(arg));
            case "wildinfo": return asked(() -> Wild.info(arg));
            case "modules": return asked(() -> Wild.modules(Integer.parseInt(arg)));
            case "wildget": { String[] p = arg.split("\t"); work.execute(() -> wild(p[0], p[1])); return ""; }
            case "gits": {
                StringBuilder b = new StringBuilder();
                for (var g : gits().entrySet()) {
                    File f = in("got-" + g.getKey().substring(4).replace('/', '-'));
                    if (System.currentTimeMillis() - f.lastModified() > 6 * 3600_000L) try { java.nio.file.Files.writeString(f.toPath(), Wild.info(g.getKey())); } catch (Exception e) { android.util.Log.w("leafy", e); }
                    if (!f.exists()) continue;
                    String line = java.nio.file.Files.readString(f.toPath());
                    // Known by its package once it was installed.
                    b.append(g.getValue().isEmpty() ? line : g.getValue() + line.substring(line.indexOf('\t')));
                }
                return b.toString();
            }
            case "sources": {
                StringBuilder b = new StringBuilder();
                java.util.Set<String> have = new java.util.HashSet<>();
                for (var e : repos().tailMap(OWN).entrySet()) { have.add(e.getValue()[0]); b.append(row("own", e.getKey(), e.getValue()[2], e.getValue()[0])); }
                for (String g : gits().keySet()) b.append(row("own", g, g.substring(g.lastIndexOf('/') + 1), "https://" + g.substring(4)));
                for (String[] m : MORE) if (!have.contains(m[1])) b.append(row("more", m[1], m[0], say(m[3], m[4])));
                return b.toString();
            }
            case "add": return asked(() -> add(arg));
            case "drop": {
                if (arg.startsWith("git:")) { var g = gits(); g.remove(arg); keepGits(g); return ""; }
                var m = repos();
                int n = Integer.parseInt(arg);
                if (n >= OWN && m.remove(n) != null) { keep(m); for (String f : new String[] {"list", "about", "mark"}) in(f + n).delete(); }
                return "";
            }
            case "maker": return Build.MANUFACTURER;
            case "github": {
                // GitHub answers sixty times an hour.
                File f = in("git-" + arg.replace('/', '-'));
                if (System.currentTimeMillis() - f.lastModified() < 3 * 3600_000L) return java.nio.file.Files.readString(f.toPath());
                String t = get("https://api.github.com/repos/" + arg + "/releases/latest");
                if (t.startsWith("200\n")) java.nio.file.Files.writeString(f.toPath(), t);
                else if (f.exists()) return java.nio.file.Files.readString(f.toPath());
                return t;
            }
            case "vanadium": {
                // GrapheneOS's own list; which of its files is for this processor.
                File f = in("vanadium");
                if (System.currentTimeMillis() - f.lastModified() > 24 * 3600_000L) {
                    String t = get("https://apps.grapheneos.org/metadata.1.0.sjson");
                    if (t.startsWith("200\n")) {
                        JSONObject all = new JSONObject(t.substring(4, t.indexOf('\n', 4))).getJSONObject("packages").getJSONObject("app.vanadium.webview").getJSONObject("variants"), best = null;
                        List<String> abis = List.of(Build.SUPPORTED_ABIS);
                        for (java.util.Iterator<String> i = all.keys(); i.hasNext(); ) {
                            JSONObject v = all.getJSONObject(i.next());
                            org.json.JSONArray of = v.optJSONArray("abis");
                            if (of == null || !v.optString("channel").equals("stable") || v.optInt("minSdk") > Build.VERSION.SDK_INT) continue;
                            boolean fits = of.length() == abis.stream().filter(x -> !x.equals("armeabi")).count();
                            for (int k = 0; k < of.length(); k++) fits &= abis.contains(of.getString(k));
                            if (fits && (best == null || v.getLong("versionCode") > best.getLong("versionCode"))) best = v;
                        }
                        if (best != null) java.nio.file.Files.writeString(f.toPath(), row(best.getLong("versionCode"), best.getString("versionName"), best.getJSONArray("apkSizes").getLong(0), best.getJSONArray("apkHashes").getString(0)));
                    }
                }
                return f.exists() ? java.nio.file.Files.readString(f.toPath()).stripTrailing() : "";
            }
            case "leafy": return get("https://api.github.com/repos/Yum1ou/leafy-aosp/releases/latest");
            case "installed": {
                StringBuilder b = new StringBuilder();
                PackageManager m = a.getPackageManager();
                for (PackageInfo p : m.getInstalledPackages(0)) {
                    boolean sys = (p.applicationInfo.flags & ApplicationInfo.FLAG_SYSTEM) != 0;
                    b.append(row(p.packageName, p.getLongVersionCode(), p.versionName, sys ? 1 : 0, m.getLaunchIntentForPackage(p.packageName) != null ? 1 : 0, p.applicationInfo.loadLabel(m)));
                }
                return b.toString();
            }
            case "gone": {
                // The system's own that were uninstalled: their files are still in the phone.
                StringBuilder b = new StringBuilder();
                PackageManager m = a.getPackageManager();
                for (ApplicationInfo p : m.getInstalledApplications(PackageManager.MATCH_UNINSTALLED_PACKAGES)) {
                    if ((p.flags & ApplicationInfo.FLAG_SYSTEM) == 0 || (p.flags & ApplicationInfo.FLAG_INSTALLED) != 0 || p.icon == 0) continue;
                    // Only what one could have opened: Android keeps some of its parts from everyone.
                    if (m.queryIntentActivities(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setPackage(p.packageName), PackageManager.MATCH_UNINSTALLED_PACKAGES).isEmpty() || p.packageName.equals("com.android.privatespace")) continue;
                    b.append(p.packageName).append('\t').append(p.loadLabel(m).toString().replaceAll("[\t\n]", " ")).append('\n');
                }
                return b.toString();
            }
            case "back":
                a.getPackageManager().getPackageInstaller().installExistingPackage(arg, PackageManager.INSTALL_REASON_USER, PendingIntent.getBroadcast(a, arg.hashCode(), new Intent(a, Done.class).putExtra("id", arg), PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT).getIntentSender());
                return "";
            case "run": { Intent i = a.getPackageManager().getLaunchIntentForPackage(arg); if (i != null) open(i); return ""; }
            case "remove": open(new Intent(Intent.ACTION_DELETE, Uri.parse("package:" + arg))); return "";
            case "web": open(new Intent(Intent.ACTION_VIEW, Uri.parse(arg))); return "";
            case "may": {
                if (a.getPackageManager().canRequestPackageInstalls()) return "1";
                if (!arg.isEmpty()) a.runOnUiThread(() -> a.startActivityForResult(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + a.getPackageName())), 9));
                return "";
            }
            case "called": { String[] p = arg.split("\t", 2); Haul.called(p[0], p[1]); need(true, android.Manifest.permission.POST_NOTIFICATIONS); return ""; }
            case "get": {
                // id, address, hash, size
                String[] p = arg.split("\t");
                work.execute(() -> fetch(p[0], p[1], p[2], Long.parseLong(p[3])));
                return "";
            }
            case "given": return about();
            case "install": { File g = given; if (g != null) work.execute(() -> { try { install("given", g); } catch (Exception e) { say_("failed\ngiven\t" + f(String.valueOf(e.getMessage()))); } }); return ""; }
            default: return "";
        }
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        if (verb.equals("app")) {
            Drawable d;
            PackageManager m = a.getPackageManager();
            if (arg.isEmpty()) {
                PackageInfo p = m.getPackageArchiveInfo(base().getPath(), 0);
                p.applicationInfo.sourceDir = p.applicationInfo.publicSourceDir = base().getPath();
                d = p.applicationInfo.loadIcon(m);
            } else d = m.getApplicationInfo(arg, PackageManager.MATCH_UNINSTALLED_PACKAGES).loadIcon(m);
            Bitmap b = Bitmap.createBitmap(192, 192, Bitmap.Config.ARGB_8888);
            d.setBounds(0, 0, 192, 192);
            d.draw(new Canvas(b));
            return png(b);
        }
        // "repo path side": a picture of the list, kept once it came.
        String[] p = arg.split(" ");
        File f = new File(a.getCacheDir(), "pic_" + Integer.toHexString(p[1].hashCode()) + p[2]);
        if (!f.exists()) {
            byte[] raw;
            try (InputStream in = dial(p[1].startsWith("https://") ? p[1] + (p[1].contains("googleusercontent.com/") || p[1].contains("ggpht.com/") ? "=s" + p[2] : "") : REPOS[Integer.parseInt(p[0])][0] + p[1].replace(" ", "%20")).getInputStream()) { raw = in.readAllBytes(); }
            int side = Integer.parseInt(p[2]);
            Bitmap b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(raw)), (d, i, s) -> {
                int big = Math.max(i.getSize().getWidth(), i.getSize().getHeight());
                if (big > side) d.setTargetSize(Math.max(1, i.getSize().getWidth() * side / big), Math.max(1, i.getSize().getHeight() * side / big));
                d.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
            });
            java.nio.file.Files.write(f.toPath(), png(b));
        }
        return java.nio.file.Files.readAllBytes(f.toPath());
    }

    /** "ok" and the answer, or why there is none. */
    private static String asked(java.util.concurrent.Callable<String> what) {
        try { return "ok\n" + what.call(); } catch (java.net.UnknownHostException e) {
            return "no\n" + say("No connection", "Brak połączenia");
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            return "no\n" + f(String.valueOf(e.getMessage()));
        }
    }

    private synchronized java.util.Set<String> mine() throws java.io.IOException {
        File f = in("play-apps");
        return new java.util.TreeSet<>(f.exists() ? java.nio.file.Files.readAllLines(f.toPath()) : List.of());
    }

    /** An app from Google Play: every file has the hash Google gave, the first is signed by whom Google names. */
    private void pieces(String id, long code, String authors) {
        File dir = new File(a.getCacheDir(), "play-" + id);
        try {
            List<Play.Piece> all = new Play(a).pieces(id, code);
            String cookie = all.remove(all.size() - 1).url();
            long whole = Math.max(1, all.stream().mapToLong(Play.Piece::size).sum()), seen = 0, told = 0;
            dir.mkdirs();
            if (dir.getUsableSpace() < whole * 5 / 2) throw new java.io.IOException(say("Not enough room", "Za mało miejsca"));
            for (Play.Piece p : all) {
                boolean old = p.sha256().length == 20;
                MessageDigest sha = MessageDigest.getInstance(old ? "SHA-1" : "SHA-256");
                HttpURLConnection h = (HttpURLConnection) new URL(p.url()).openConnection();
                h.setConnectTimeout(15_000);
                h.setReadTimeout(30_000);
                if (!cookie.isEmpty()) h.setRequestProperty("Cookie", cookie);
                if (h.getResponseCode() != 200) throw new java.io.IOException("HTTP " + h.getResponseCode());
                try (InputStream in = new DigestInputStream(h.getInputStream(), sha); OutputStream out = new FileOutputStream(new File(dir, p.name()))) {
                    byte[] b = new byte[1 << 16];
                    for (int k; (k = in.read(b)) > 0; ) {
                        out.write(b, 0, k);
                        seen += k;
                        if (seen - told > whole / 50) { told = seen; say_("load\n" + id + "\t" + seen * 100 / whole); }
                    }
                }
                if (!old && p.sha256().length != 32 || !MessageDigest.isEqual(sha.digest(), p.sha256())) throw new SecurityException(say("The file is damaged", "Plik jest uszkodzony"));
            }
            PackageInfo i = a.getPackageManager().getPackageArchiveInfo(new File(dir, "base.apk").getPath(), PackageManager.GET_SIGNING_CERTIFICATES);
            if (i == null || !i.packageName.equals(id)) throw new SecurityException(say("This is another app than asked for", "To inna aplikacja niż wybrana"));
            boolean right = authors.isBlank();
            if (i.signingInfo != null) for (android.content.pm.Signature x : i.signingInfo.hasMultipleSigners() ? i.signingInfo.getApkContentsSigners() : i.signingInfo.getSigningCertificateHistory())
                right |= (" " + authors + " ").contains(" " + java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(MessageDigest.getInstance("SHA-256").digest(x.toByteArray())) + " ");
            if (!right) throw new SecurityException(say("Signed by someone else than its authors", "Podpisał ją ktoś inny niż autorzy"));
            // What games keep beside themselves goes where they look for it.
            for (Play.Piece p : all) if (p.name().endsWith(".obb")) {
                File to = new File(android.os.Environment.getExternalStorageDirectory(), "Android/obb/" + id);
                to.mkdirs();
                java.nio.file.Files.copy(new File(dir, p.name()).toPath(), new File(to, p.name()).toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            }
            synchronized (this) {
                java.util.Set<String> l = mine();
                if (l.add(id)) java.nio.file.Files.write(in("play-apps").toPath(), l);
            }
            PackageInstaller pi = a.getPackageManager().getPackageInstaller();
            int n = pi.createSession(session(id));
            try (PackageInstaller.Session s = pi.openSession(n)) {
                for (Play.Piece p : all) if (p.name().endsWith(".apk"))
                    try (InputStream in = new java.io.FileInputStream(new File(dir, p.name())); OutputStream out = s.openWrite(p.name(), 0, p.size())) { in.transferTo(out); s.fsync(out); }
                commit(s, n, id);
            }
            say_("installing\n" + id);
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            say_("failed\n" + id + "\t" + f(String.valueOf(e.getMessage())));
        } finally {
            File[] l = dir.listFiles();
            if (l != null) for (File x : l) x.delete();
            dir.delete();
        }
    }

    private static PackageInstaller.SessionParams session(String id) {
        PackageInstaller.SessionParams q = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        // Apps from here are brought up to date without asking again.
        q.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        q.setPackageSource(id.equals("given") ? PackageInstaller.PACKAGE_SOURCE_LOCAL_FILE : PackageInstaller.PACKAGE_SOURCE_STORE);
        return q;
    }

    private void commit(PackageInstaller.Session s, int n, String id) {
        s.commit(PendingIntent.getBroadcast(a, n, new Intent(a, Done.class).putExtra("id", id), PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT).getIntentSender());
    }

    private void fetch(String id, String url, String hash, long size) {
        File f = new File(a.getCacheDir(), id + ".apk");
        try {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            try (InputStream in = new DigestInputStream(url.endsWith(".gz") ? new java.util.zip.GZIPInputStream(dial(url).getInputStream(), 1 << 16) : dial(url).getInputStream(), sha); OutputStream out = new FileOutputStream(f)) {
                byte[] b = new byte[1 << 16];
                long n = 0, told = 0;
                for (int k; (k = in.read(b)) > 0; ) {
                    out.write(b, 0, k);
                    n += k;
                    if (n - told > Math.max(1, size) / 50) { told = n; say_("load\n" + id + "\t" + n * 100 / Math.max(1, size)); }
                }
            }
            // What came must be what the signed list promised.
            if (hash.length() != 64 || !hex(sha.digest()).equals(hash)) throw new SecurityException(say("The file is damaged", "Plik jest uszkodzony"));
            install(id, f);
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            say_("failed\n" + id + "\t" + f(String.valueOf(e.getMessage())));
        } finally {
            f.delete();
        }
    }

    /** Where the waiting file came from, when it is a project's release. */
    private String project = "";

    /** A file nobody checked: fetched, then shown for what it is before it goes in. */
    private void wild(String id, String from) {
        File f = new File(a.getCacheDir(), "given");
        try {
            Wild.Found w = Wild.file(from);
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            HttpURLConnection c = dial(w.url());
            long size = Math.max(1, w.size() > 0 ? w.size() : c.getContentLengthLong()), n = 0, told = 0;
            try (InputStream in = new DigestInputStream(c.getInputStream(), sha); OutputStream out = new FileOutputStream(f)) {
                byte[] b = new byte[1 << 16];
                for (int k; (k = in.read(b)) > 0; ) {
                    out.write(b, 0, k);
                    n += k;
                    if (n - told > size / 50) { told = n; say_("load\n" + id + "\t" + Math.min(100, n * 100 / size)); }
                }
            }
            if (!w.sha256().isEmpty() && !hex(sha.digest()).equals(w.sha256())) throw new SecurityException(say("The file is damaged", "Plik jest uszkodzony"));
            given = f;
            base = null;
            project = from.startsWith("git:") ? from : "";
            say_("wild\n" + id);
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            say_("failed\n" + id + "\t" + f(String.valueOf(e.getMessage())));
        }
    }

    // ------------------------------------------------------------ files

    private void take(Uri u) {
        try {
            File f = new File(a.getCacheDir(), "given");
            try (InputStream in = a.getContentResolver().openInputStream(u); OutputStream out = new FileOutputStream(f)) { in.transferTo(out); }
            String name = u.getLastPathSegment();
            try (android.database.Cursor q = a.getContentResolver().query(u, new String[] {android.provider.OpenableColumns.DISPLAY_NAME}, null, null, null)) { if (q != null && q.moveToFirst()) name = q.getString(0); } catch (RuntimeException e) { /* It has no name to tell. */ }
            boolean game = Rom.is(name);
            if (!game && name != null && name.toLowerCase().endsWith(".zip")) try (ZipFile z = new ZipFile(f)) { for (Enumeration<? extends ZipEntry> e = z.entries(); e.hasMoreElements() && !game; ) game = Rom.is(e.nextElement().getName()); game &= z.getEntry("module.prop") == null; }
            if (game) {
                String title = Rom.add(a, f, name);
                f.delete();
                a.tell("game\n" + title);
                return;
            }
            given = f;
            called = name;
            base = null;
            project = "";
        } catch (Exception e) {
            android.util.Log.w("leafy", e);
            given = null;
        }
        a.tell("given\n");
    }

    private File base;
    /** What the opened file was called. */
    private volatile String called;

    /** The main part of a file that may hold many. */
    private File base() throws Exception {
        if (base != null) return base;
        try (ZipFile z = new ZipFile(given)) {
            if (z.getEntry("AndroidManifest.xml") != null) return base = given;
            ZipEntry best = null;
            for (ZipEntry e : parts(z)) if (e.getName().equals("base.apk")) best = e;
            for (ZipEntry e : parts(z)) if (best == null || !best.getName().equals("base.apk") && !e.getName().contains("config.") && e.getSize() > best.getSize()) best = e;
            if (best == null) throw new java.io.IOException("no app inside");
            File f = new File(a.getCacheDir(), "base.apk");
            try (InputStream in = z.getInputStream(best); OutputStream out = new FileOutputStream(f)) { in.transferTo(out); }
            return base = f;
        }
    }

    private static List<ZipEntry> parts(ZipFile z) {
        List<ZipEntry> l = new ArrayList<>();
        for (Enumeration<? extends ZipEntry> e = z.entries(); e.hasMoreElements(); ) { ZipEntry x = e.nextElement(); if (x.getName().endsWith(".apk") && !x.getName().contains("/")) l.add(x); }
        return l;
    }

    /** id, name, version, code, size, target, permissions, installed version, its code, whether signed by the same. */
    private String about() throws Exception {
        if (given == null) return "";
        Map<String, String> prop = module();
        if (prop != null) return row("module:" + prop.getOrDefault("id", ""), prop.getOrDefault("name", ""), prop.getOrDefault("version", ""), 0, given.length(), 36, "", "", 0, 1, prop.getOrDefault("author", ""), prop.getOrDefault("description", "")).stripTrailing();
        PackageManager m = a.getPackageManager();
        PackageInfo p = m.getPackageArchiveInfo(base().getPath(), PackageManager.GET_PERMISSIONS | PackageManager.GET_SIGNING_CERTIFICATES);
        if (p == null) return "";
        p.applicationInfo.sourceDir = p.applicationInfo.publicSourceDir = base().getPath();
        if (!project.isEmpty()) { var g = gits(); if (g.containsKey(project)) { g.put(project, p.packageName); keepGits(g); } }
        StringBuilder perms = new StringBuilder();
        if (p.requestedPermissions != null) for (String s : p.requestedPermissions) perms.append(s.replace("android.permission.", "")).append(' ');
        String old = "", code = "";
        int same = 1;
        try {
            PackageInfo o = m.getPackageInfo(p.packageName, PackageManager.GET_SIGNING_CERTIFICATES);
            old = o.versionName;
            code = String.valueOf(o.getLongVersionCode());
            if (p.signingInfo != null && o.signingInfo != null) {
                same = 0;
                for (android.content.pm.Signature x : o.signingInfo.getApkContentsSigners()) for (android.content.pm.Signature y : p.signingInfo.getApkContentsSigners()) if (x.equals(y)) same = 1;
            }
        } catch (PackageManager.NameNotFoundException e) {
            // New here.
        }
        return row(p.packageName, p.applicationInfo.loadLabel(m), p.versionName, p.getLongVersionCode(), given.length(), p.applicationInfo.targetSdkVersion, perms.toString().trim(), old, code, same, "", "", Virus.look(a, p, base(), called)).stripTrailing();
    }

    /** What a module for root says of itself; null when the file is none. */
    private Map<String, String> module() throws java.io.IOException {
        try (ZipFile z = new ZipFile(given)) {
            ZipEntry e = z.getEntry("module.prop");
            if (e == null || z.getEntry("AndroidManifest.xml") != null) return null;
            Map<String, String> m = new java.util.HashMap<>();
            try (InputStream in = z.getInputStream(e)) {
                for (String l : new String(in.readNBytes(1 << 16), java.nio.charset.StandardCharsets.UTF_8).split("\n")) { int i = l.indexOf('='); if (i > 0) m.put(l.substring(0, i).trim(), l.substring(i + 1).trim()); }
            }
            return m;
        }
    }

    /** Leafy's Settings hand it to the root manager; what that said comes back. */
    private void root(File f) throws Exception {
        Uri to = Uri.parse("content://org.leafy.settings");
        android.os.Bundle b = new android.os.Bundle();
        try (var fd = android.os.ParcelFileDescriptor.open(f, android.os.ParcelFileDescriptor.MODE_READ_ONLY)) {
            b.putParcelable("file", fd);
            if (a.getContentResolver().call(to, "module", null, b) == null) throw new java.io.IOException(say("Leafy's Settings did not take it", "Ustawienia Leafy go nie przyjęły"));
        }
        for (int i = 0; i < 300; i++) {
            Thread.sleep(1000);
            android.os.Bundle o = a.getContentResolver().call(to, "module_log", null, null);
            String log = o == null ? "" : o.getString("log", "");
            if (log.isEmpty()) continue;
            if (log.startsWith("1")) { say_("done\ngiven"); return; }
            String last = "";
            for (String l : log.split("\n")) if (l.length() > 1 && !l.contains("***")) last = l.trim();
            throw new java.io.IOException(last);
        }
        throw new java.io.IOException(say("It takes too long; look in Settings, Kernel and root", "Trwa to za długo; zajrzyj do Ustawień, Jądro i root"));
    }

    private void install(String id, File f) throws Exception {
        if (f == given && module() != null) { root(f); return; }
        PackageInstaller pi = a.getPackageManager().getPackageInstaller();
        int n = pi.createSession(session(id));
        try (PackageInstaller.Session s = pi.openSession(n)) {
            boolean one;
            try (ZipFile z = new ZipFile(f)) {
                one = z.getEntry("AndroidManifest.xml") != null;
                if (!one) for (ZipEntry e : parts(z)) {
                    String name = e.getName();
                    // Parts for other processors only take room.
                    if (name.matches(".*config\\.(arm64_v8a|armeabi_v7a|armeabi|x86|x86_64)\\.apk")) {
                        boolean fits = false;
                        for (String abi : Build.SUPPORTED_ABIS) fits |= name.endsWith("config." + abi.replace('-', '_') + ".apk");
                        if (!fits) continue;
                    }
                    try (InputStream in = z.getInputStream(e); OutputStream out = s.openWrite(name, 0, e.getSize())) { in.transferTo(out); s.fsync(out); }
                }
            }
            if (one) try (InputStream in = new java.io.FileInputStream(f); OutputStream out = s.openWrite("base.apk", 0, f.length())) { in.transferTo(out); s.fsync(out); }
            commit(s, n, id);
        }
        say_("installing\n" + id);
    }

    public static final class Done extends BroadcastReceiver {
        @Override
        public void onReceive(Context c, Intent i) {
            String id = i.getStringExtra("id");
            int s = i.getIntExtra(PackageInstaller.EXTRA_STATUS, -1);
            if (s == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT, Intent.class);
                if (ask != null) c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } else if (s == PackageInstaller.STATUS_SUCCESS) say_("done\n" + id);
            // (A person who changed their mind needs no explaining.)
            else if (String.valueOf(i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)).contains("LeafyAOSP"))
                say_("failed\n" + id + "\t" + say("The phone turned it away: Google apps are blocked in Settings, Apps", "Telefon ją odrzucił: aplikacje Google są zablokowane w Ustawieniach, Aplikacje"));
            else say_("failed\n" + id + "\t" + (s == PackageInstaller.STATUS_FAILURE_ABORTED ? "" : f(String.valueOf(i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)))));
        }
    }
}
