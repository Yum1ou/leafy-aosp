package org.leafy.app;

import android.content.Intent;
import android.net.Uri;
import android.view.View;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.widget.FrameLayout;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONObject;

/** The mail app's Android half: letters are shown by a WebView that runs nothing and loads nothing by itself. */
final class Letters extends Part {
    private WebView page;
    private volatile Post.Letter now;
    private volatile boolean pictures;
    private final List<Object[]> files = new ArrayList<>();
    private String colours = "#eee #aac dark";

    @Override boolean over() { return true; }

    @Override
    String start(Intent i) {
        Uri u = i.getData();
        if (u != null && "leafymail".equals(u.getScheme())) return "read " + u.getSchemeSpecificPart();
        if (u != null && "mailto".equals(u.getScheme())) {
            android.net.MailTo m = android.net.MailTo.parse(u.toString());
            return "write\t" + f(m.getTo()) + "\t" + f(m.getCc()) + "\t" + f(m.getSubject()) + "\t" + f(m.getBody());
        }
        String act = String.valueOf(i.getAction());
        if (!act.startsWith(Intent.ACTION_SEND)) return null;
        List<Uri> l = new ArrayList<>();
        if (act.equals(Intent.ACTION_SEND_MULTIPLE)) { List<Uri> m = i.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri.class); if (m != null) l.addAll(m); }
        else if (i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class) != null) l.add(i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class));
        new Thread(() -> { for (Uri x : l) attach(x); }).start();
        String[] to = i.getStringArrayExtra(Intent.EXTRA_EMAIL);
        return "write\t" + (to == null ? "" : f(String.join(", ", to))) + "\t\t" + f(i.getStringExtra(Intent.EXTRA_SUBJECT)) + "\t" + f(i.getStringExtra(Intent.EXTRA_TEXT));
    }

    @Override
    void under(FrameLayout root) {
        page = new WebView(a);
        page.setBackgroundColor(0);
        page.setVisibility(View.GONE);
        android.webkit.WebSettings s = page.getSettings();
        s.setJavaScriptEnabled(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setBlockNetworkLoads(true);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        page.setWebViewClient(new android.webkit.WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest q) {
                String k = String.valueOf(q.getUrl().getScheme());
                if (q.hasGesture() && (k.equals("http") || k.equals("https") || k.equals("mailto") || k.equals("tel"))) open(new Intent(Intent.ACTION_VIEW, q.getUrl()));
                return true;
            }
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest q) {
                Uri u = q.getUrl();
                Post.Letter l = now;
                if ("cid".equals(u.getScheme()) && l != null) for (Post.Piece p : l.more) if (p.id.equals(u.getSchemeSpecificPart()) && p.type.startsWith("image/")) return new WebResourceResponse(p.type, null, new ByteArrayInputStream(p.data));
                return pictures && "https".equals(u.getScheme()) ? null : new WebResourceResponse("text/plain", "utf-8", new ByteArrayInputStream(new byte[0]));
            }
        });
        root.addView(page, 0, new FrameLayout.LayoutParams(1, 1));
    }

    @Override void shown(boolean on) { if (on) new Thread(() -> Post.watch(a)).start(); }
    @Override void stop() { page.destroy(); new Thread(Post::hangUp).start(); }

    @Override
    String ask(String verb, String arg) throws Exception {
        try {
            return does(verb, arg);
        } catch (Post.Refused e) {
            return "!" + f(e.getMessage());
        } catch (javax.net.ssl.SSLException e) {
            return "!" + say("The server could not prove who it is", "Serwer nie potwierdził, kim jest");
        } catch (java.net.UnknownHostException e) {
            return "!" + say("No network, or no such server", "Brak sieci albo nie ma takiego serwera");
        } catch (java.io.IOException e) {
            return "!" + say("No connection to the server", "Brak połączenia z serwerem");
        }
    }

    private String does(String verb, String arg) throws Exception {
        String[] p = arg.split("\n", -1);
        switch (verb) {
            case "accounts": {
                JSONArray l = Post.accounts(a);
                StringBuilder b = new StringBuilder();
                for (int i = 0; i < l.length(); i++) b.append(row(l.getJSONObject(i).getString("id"), l.getJSONObject(i).getString("address"), l.getJSONObject(i).optString("name")));
                return b.toString();
            }
            case "guess": { JSONObject o = new JSONObject().put("address", arg); Post.servers(o); return row(o.getString("user"), o.getString("imap") + ":" + o.getInt("imapPort"), o.getString("smtp") + ":" + o.getInt("smtpPort")); }
            // address, password, name, user, imap:port, smtp:port
            case "add": {
                String[] in = p[4].split(":"), out = p[5].split(":");
                JSONObject o = new JSONObject().put("id", Long.toString(System.currentTimeMillis(), 36)).put("address", p[0]).put("password", p[1]).put("name", p[2]).put("user", p[3])
                    .put("imap", in[0]).put("imapPort", in.length > 1 ? Integer.parseInt(in[1]) : 993).put("smtp", out[0]).put("smtpPort", out.length > 1 ? Integer.parseInt(out[1]) : 465);
                try (Post.Imap i = new Post.Imap(o)) { i.select("INBOX"); a.getSharedPreferences("seen", 0).edit().putLong(o.getString("id"), i.uidNext).apply(); }
                JSONArray l = Post.accounts(a);
                for (int i = l.length() - 1; i >= 0; i--) if (l.getJSONObject(i).getString("address").equals(p[0])) l.remove(i);
                Post.keep(a, l.put(o));
                Post.watch(a);
                need(true, android.Manifest.permission.POST_NOTIFICATIONS);
                return "";
            }
            case "forget": {
                JSONArray l = Post.accounts(a);
                for (int i = l.length() - 1; i >= 0; i--) if (l.getJSONObject(i).getString("id").equals(arg)) l.remove(i);
                Post.keep(a, l);
                Post.hangUp();
                File[] kept = new File(a.getCacheDir(), "mail").listFiles((d, n) -> n.startsWith(arg + "-"));
                if (kept != null) for (File f : kept) f.delete();
                Post.watch(a);
                return "";
            }
            case "folders": {
                File f = cache(p[0] + "-folders");
                if (p.length > 1 && f.exists()) return Files.readString(f.toPath());
                StringBuilder b = new StringBuilder();
                for (String[] x : Post.with(a, p[0], null, Post.Imap::folders)) b.append(row((Object[]) x));
                Files.writeString(f.toPath(), b);
                return b.toString();
            }
            // account, folder, how many
            case "kept": { File f = cache(p[0] + "-" + Integer.toHexString(p[1].hashCode()) + "-list"); return f.exists() ? Files.readString(f.toPath()) : ""; }
            case "list": return Post.with(a, p[0], p[1], i -> {
                if (p[1].equals("INBOX")) a.getSharedPreferences("seen", 0).edit().putLong(p[0], i.uidNext).apply();
                String all = i.exists == 0 ? "" : String.join("", i.rows(Math.max(1, i.exists - Integer.parseInt(p[2]) + 1) + ":*", false));
                Files.writeString(cache(p[0] + "-" + Integer.toHexString(p[1].hashCode()) + "-list").toPath(), all);
                return all;
            });
            case "seek": return Post.with(a, p[0], p[1], i -> {
                byte[] w = p[2].getBytes(StandardCharsets.UTF_8);
                List<Post.Line> l = i.run("UID SEARCH CHARSET UTF-8 TEXT", w);
                List<String> n = new ArrayList<>();
                for (Post.Line x : l) if (x.text.toString().startsWith("* SEARCH")) for (String u : x.text.substring(8).trim().split(" ")) if (!u.isEmpty()) n.add(u);
                return n.isEmpty() ? "" : String.join("", i.rows(String.join(",", n.subList(Math.max(0, n.size() - 100), n.size())), true));
            });
            // account, folder, uid: from, address, to, cc, subject, date, id, chain, reply to, has far pictures; then the files
            case "read": {
                File f = cache(p[0] + "-" + Integer.toHexString(p[1].hashCode()) + "-" + Long.parseLong(p[2]));
                byte[] all;
                if (f.exists()) all = Files.readAllBytes(f.toPath());
                else {
                    all = Post.with(a, p[0], p[1], i -> i.whole(p[2]));
                    Files.write(f.toPath(), all);
                    trim();
                }
                Post.Letter l = Post.letter(all);
                now = l;
                pictures = false;
                String[] from = Post.person(l.heads.getOrDefault("from", ""));
                boolean far = l.html != null && java.util.regex.Pattern.compile("(?i)(src|background)\\s*=\\s*[\"']?https?:|url\\(\\s*[\"']?https?:").matcher(l.html.text()).find();
                StringBuilder b = new StringBuilder(row(from[0], from[1], crowd(l.heads.get("to")), crowd(l.heads.get("cc")), Post.words(l.heads.get("subject")), Post.date(l.heads.get("date"), null), l.heads.getOrDefault("message-id", ""), l.heads.getOrDefault("references", ""), crowd(l.heads.get("reply-to")), far ? 1 : 0));
                for (Post.Piece x : l.more) if (x.id.isEmpty() || x.apart || !x.type.startsWith("image/")) b.append(row(l.more.indexOf(x), x.name, x.data.length, x.type));
                return b.toString();
            }
            case "colours": colours = arg; a.runOnUiThread(() -> page.setBackgroundColor(android.graphics.Color.parseColor(arg.split(" ")[3]))); if (now != null) show(); return "";
            case "pictures": pictures = true; show(); return "";
            case "show": show(); return "";
            case "hide": a.runOnUiThread(() -> { page.setVisibility(View.GONE); page.loadUrl("about:blank"); }); return "";
            case "place": {
                String[] q = arg.split(" ");
                android.graphics.Rect r = new android.graphics.Rect(Integer.parseInt(q[0]), Integer.parseInt(q[1]), Integer.parseInt(q[2]), Integer.parseInt(q[3]));
                hole = r.isEmpty() ? null : r;
                a.runOnUiThread(() -> {
                    FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) page.getLayoutParams();
                    l.leftMargin = r.left;
                    l.topMargin = r.top;
                    l.width = Math.max(1, r.width());
                    l.height = Math.max(1, r.height());
                    page.setLayoutParams(l);
                    page.setVisibility(r.isEmpty() ? View.INVISIBLE : View.VISIBLE);
                });
                return "";
            }
            // The words alone, for an answer.
            case "words": {
                Post.Letter l = now;
                if (l == null) return "";
                return l.plain != null ? l.plain.text().replace("\r", "") : l.html == null ? "" : android.text.Html.fromHtml(l.html.text().replaceAll("(?is)<(style|script|head)\\b.*?</\\1>", ""), 0).toString().replace("\uFFFC", "").replaceAll("\n{3,}", "\n\n").trim();
            }
            case "flag": Post.with(a, p[0], p[1], i -> { i.flag(p[2], p[3].startsWith("+"), p[3].substring(1)); return ""; }); return "";
            case "move": Post.with(a, p[0], p[1], i -> { i.move(p[2], p[3]); return ""; }); return "";
            case "erase": Post.with(a, p[0], p[1], i -> { i.erase(p[2]); return ""; }); return "";
            case "file": {
                Post.Piece x = now.more.get(Integer.parseInt(p[0]));
                File d = new File(a.getCacheDir(), "files");
                d.mkdirs();
                File f = new File(d, x.name.replaceAll("[/\\\\\\x00-\\x1f]", "_").replaceFirst("^\\.+", "_"));
                Files.write(f.toPath(), x.data);
                Uri u = Shared.of(a, f);
                String type = x.type.equals("application/octet-stream") ? Shared.type(f.getName()) : x.type;
                if (p[1].equals("keep")) {
                    android.content.ContentValues v = new android.content.ContentValues();
                    v.put("_display_name", f.getName());
                    v.put("mime_type", type);
                    Uri to = a.getContentResolver().insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
                    try (java.io.OutputStream o = a.getContentResolver().openOutputStream(to)) { o.write(x.data); }
                } else open(Intent.createChooser(new Intent(Intent.ACTION_VIEW).setDataAndType(u, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null));
                return "";
            }
            case "pick": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), 21)); return "";
            case "detach": synchronized (files) { if (arg.isEmpty()) files.clear(); else files.remove(Integer.parseInt(arg)); } tellFiles(); return "";
            // Files of the letter that is open go along.
            case "forward": synchronized (files) { for (Post.Piece x : now.more) if (x.id.isEmpty() || x.apart) files.add(new Object[] {x.name, x.type, x.data}); } tellFiles(); return "";
            // account, to, cc, subject, answers, chain, text…
            case "send": {
                JSONObject o = Post.account(a, p[0]);
                List<Object[]> with;
                synchronized (files) { with = new ArrayList<>(files); }
                String text = String.join("\n", java.util.Arrays.copyOfRange(p, 6, p.length));
                byte[] l = Post.write(o, p[1], p[2], p[3], text, p[4], p[5], with);
                List<String> to = new ArrayList<>();
                for (String[] x : Post.people(p[1] + "," + p[2])) {
                    if (!x[1].matches("[^\\s<>@]+@[^\\s<>@]+")) return "!" + say("This is not an address: ", "To nie jest adres: ") + x[1];
                    to.add(x[1]);
                }
                if (to.isEmpty()) return "!" + say("Nobody to send it to", "Nie ma do kogo wysłać");
                Post.send(o, to, l);
                synchronized (files) { files.clear(); }
                // Google keeps what it sends; others have to be told. The letter is gone in any case.
                try {
                    if (!o.getString("smtp").endsWith("gmail.com")) Post.with(a, p[0], null, i -> {
                        for (String[] f : i.folders()) if (f[2].equals("sent")) { i.run("APPEND " + Post.Imap.quote(f[0]) + " (\\Seen)", l); break; }
                        return "";
                    });
                } catch (java.io.IOException e) {
                    return "?" + say("Sent, but no copy was kept", "Wysłano, ale bez kopii w Wysłanych");
                }
                return "";
            }
            default: return "";
        }
    }

    private static String crowd(String s) {
        StringBuilder b = new StringBuilder();
        for (String[] p : Post.people(s == null ? "" : s)) b.append(b.length() > 0 ? ", " : "").append(p[0].isEmpty() ? p[1] : (p[0].matches("[^,;\"<>]*") ? p[0] : "\"" + p[0].replace("\"", "") + "\"") + " <" + p[1] + ">");
        return b.toString();
    }

    private File cache(String name) {
        File d = new File(a.getCacheDir(), "mail");
        d.mkdirs();
        return new File(d, name);
    }

    /** At most about 150 MB of letters is kept. */
    private void trim() {
        File[] l = new File(a.getCacheDir(), "mail").listFiles();
        if (l == null) return;
        java.util.Arrays.sort(l, java.util.Comparator.comparingLong(File::lastModified).reversed());
        long sum = 0;
        for (File f : l) if ((sum += f.length()) > 150_000_000L) f.delete();
    }

    private void show() {
        Post.Letter l = now;
        if (l == null) return;
        String[] k = colours.split(" ");
        String style = "<meta name='viewport' content='width=device-width'><style>" + (l.html != null && k[2].equals("dark") ? "body{" : ":root{color-scheme:" + k[2] + "}body{color:" + k[0] + ";") + "background:transparent;font:16px/1.5 'google-sans-flex','google-sans',sans-serif;margin:12px 18px 40px;overflow-wrap:anywhere}" + (l.html == null ? "a{color:" + k[1] + "}" : "") + "img{max-width:100%;height:auto}</style>";
        String t;
        if (l.html != null) t = style + l.html.text();
        else {
            String w = android.text.TextUtils.htmlEncode(l.plain == null ? "" : l.plain.text());
            t = style + "<div style='white-space:pre-wrap'>" + w.replaceAll("(https?://[^\\s<>]+[^\\s<>.,;:!?)])", "<a href=\"$1\">$1</a>") + "</div>";
        }
        a.runOnUiThread(() -> {
            page.getSettings().setBlockNetworkLoads(!pictures);
            // Letters made for white paper are turned dark with the theme.
            page.getSettings().setAlgorithmicDarkeningAllowed(k[2].equals("dark"));
            page.loadDataWithBaseURL(null, t, "text/html", "utf-8", null);
            page.scrollTo(0, 0);
        });
    }

    @Override
    void result(int code, Intent d) {
        if (code != 21 || d == null) return;
        List<Uri> l = new ArrayList<>();
        if (d.getClipData() != null) for (int i = 0; i < d.getClipData().getItemCount(); i++) l.add(d.getClipData().getItemAt(i).getUri());
        else if (d.getData() != null) l.add(d.getData());
        new Thread(() -> { for (Uri u : l) attach(u); }).start();
    }

    private void attach(Uri u) {
        // Only what others give us; never a file of our own.
        if (!"content".equals(u.getScheme()) || String.valueOf(u.getAuthority()).startsWith(a.getPackageName())) return;
        String[] name = {"plik"};
        each(a, u, new String[] {"_display_name"}, null, null, null, c -> { if (c.getString(0) != null) name[0] = c.getString(0); });
        String type = a.getContentResolver().getType(u);
        try (java.io.InputStream in = a.getContentResolver().openInputStream(u)) {
            byte[] all = in.readNBytes(26_000_000);
            if (all.length >= 25_000_000) { a.tell("big\n" + name[0]); return; }
            synchronized (files) { files.add(new Object[] {name[0], type == null ? "application/octet-stream" : type, all}); }
            tellFiles();
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
        }
    }

    private void tellFiles() {
        StringBuilder b = new StringBuilder("files\n");
        synchronized (files) { for (Object[] f : files) b.append(row(f[0], ((byte[]) f[2]).length)); }
        a.tell(b.toString());
    }
}
