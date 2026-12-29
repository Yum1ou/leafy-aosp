package org.leafy.app;

import android.Manifest;
import android.app.DownloadManager;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.net.Uri;
import android.os.Environment;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.PermissionRequest;
import android.webkit.SslErrorHandler;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** The browser: pages in Android's WebView, everything around them in Rust. */
final class Web extends Part {
    private static final class Tab {
        WebView v;
        String url = "", title = "";
        Bitmap shot;
        /** Where it was, while it sleeps: history and scrolling. */
        android.os.Bundle saved;
        long seen;
        int blocked, progress = 100;
        boolean safe = true;
    }

    private final List<Tab> tabs = new ArrayList<>();
    private int at = -1;
    private FrameLayout root, page;
    private android.graphics.Rect frame = new android.graphics.Rect();
    private boolean secret, script = true, ads = true, dark = true, wide, thin = true, styled = true;
    private int ground = 0xff000000;
    private Boolean night;
    private static volatile Set<String> bad = Set.of();
    private SharedPreferences kept;
    private ValueCallback<Uri[]> files;
    private PermissionRequest asking;
    private GeolocationPermissions.Callback place;
    private String placeOf;
    private View film;
    private WebChromeClient.CustomViewCallback filmEnd;
    private String wantedUrl;
    private float dp;

    @Override boolean over() { return true; }

    @Override
    String start(Intent i) {
        secret = a instanceof Secret;
        String url = null;
        if (i.getData() != null) url = i.getDataString();
        else if (Intent.ACTION_WEB_SEARCH.equals(i.getAction())) url = "?" + i.getStringExtra("query");
        else if (Intent.ACTION_SEND.equals(i.getAction())) url = "?" + i.getStringExtra(Intent.EXTRA_TEXT);
        // Pages come from other apps: only the network's, never this app's files.
        if (url != null && !url.startsWith("?") && !url.matches("(?i)https?://.*")) url = null;
        return url != null ? "go " + url : secret ? "private" : null;
    }

    @Override
    void under(FrameLayout r) {
        root = r;
        dp = a.getResources().getDisplayMetrics().density;
        kept = a.getSharedPreferences("web", 0);
        script = kept.getBoolean("script", true);
        ads = kept.getBoolean("ads", true);
        dark = kept.getBoolean("dark", true);
        thin = kept.getBoolean("thin", true);
        styled = kept.getBoolean("m3", true);
        page = new FrameLayout(a);
        page.setVisibility(View.GONE);
        r.addView(page, 0, new FrameLayout.LayoutParams(1, 1));
        CookieManager.getInstance().setAcceptCookie(true);
        blocklist(a);
        if (!secret) {
            String[] urls = kept.getString("tabs", "").split("\n");
            for (String line : urls) {
                String[] f = line.split("\t", 2);
                if (f[0].isEmpty()) continue;
                Tab t = new Tab();
                t.url = f[0];
                t.title = f.length > 1 ? f[1] : "";
                tabs.add(t);
            }
            at = Math.min(kept.getInt("at", 0), tabs.size() - 1);
        }
        if (at >= 0) pick(at);
    }

    /** Names of advertisers and trackers, a week old at most. */
    static void blocklist(android.content.Context c) {
        if (bad.isEmpty() && c.getSharedPreferences("web", 0).getBoolean("ads", true)) new Thread(() -> names(c.getApplicationContext())).start();
    }

    private static synchronized void names(android.content.Context c) {
        File f = new File(c.getFilesDir(), "hosts");
        try {
            if (bad.isEmpty() && System.currentTimeMillis() - f.lastModified() > 7 * 86_400_000L) {
                String t = get("https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts");
                if (t.startsWith("200\n") && t.length() > 500_000) {
                    File tmp = new File(f.getPath() + ".new");
                    java.nio.file.Files.writeString(tmp.toPath(), t);
                    tmp.renameTo(f);
                }
            }
        } catch (Exception e) {
            // The old one will do.
        }
        if (!f.exists()) return;
        Set<String> s = new HashSet<>(200_000);
        try (java.util.stream.Stream<String> lines = java.nio.file.Files.lines(f.toPath())) {
            lines.forEach(l -> { if (l.startsWith("0.0.0.0 ")) { int e = l.indexOf(' ', 8); s.add(e < 0 ? l.substring(8) : l.substring(8, e)); } });
            s.remove("0.0.0.0");
            bad = s;
        } catch (Exception e) {
            // Nothing is blocked, then.
        }
    }

    static boolean blocked(String host) {
        Set<String> s = bad;
        while (host != null && !s.isEmpty()) {
            if (s.contains(host)) return true;
            int d = host.indexOf('.');
            if (d < 0 || host.indexOf('.', d + 1) < 0) return false;
            host = host.substring(d + 1);
        }
        return false;
    }

    private void dress(WebView v) {
        WebSettings s = v.getSettings();
        s.setJavaScriptEnabled(script);
        s.setDomStorageEnabled(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setSupportMultipleWindows(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setSafeBrowsingEnabled(false);
        s.setMediaPlaybackRequiresUserGesture(true);
        s.setAlgorithmicDarkeningAllowed(dark);
        s.setUserAgentString(agent(a, wide));
        v.setBackgroundColor(thin ? 0 : 0xffffffff);
        CookieManager.getInstance().setAcceptThirdPartyCookies(v, false);
    }

    /** The usual name, without the mark of an app's own window. */
    static String agent(android.content.Context c, boolean wide) {
        String agent = WebSettings.getDefaultUserAgent(c).replace("; wv", "").replaceFirst("Version/\\S+ ", "").replaceFirst("Android [^;)]+; [^)]+\\)", "Android 10; K)");
        return wide ? agent.replaceFirst("\\(Linux; Android[^)]*\\)", "(X11; Linux x86_64)").replace(" Mobile", "") : agent;
    }

    private void look(WebView v) { Pages.dress(v, thin, styled, dark); }

    private WebView make(Tab t) {
        WebView v = new WebView(a);
        dress(v);
        v.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, true);
        v.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                if (!ads || r.isForMainFrame() || !blocked(r.getUrl().getHost())) return null;
                t.blocked++;
                return new WebResourceResponse("text/plain", "utf-8", 204, "Blocked", java.util.Map.of(), new ByteArrayInputStream(new byte[0]));
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
                Uri u = r.getUrl();
                String k = String.valueOf(u.getScheme());
                if (k.equals("https")) return false;
                if (k.equals("http")) return false;
                if (!r.hasGesture() && !r.isRedirect()) return true;
                try {
                    Intent i = k.equals("intent") ? Intent.parseUri(u.toString(), Intent.URI_INTENT_SCHEME) : new Intent(Intent.ACTION_VIEW, u);
                    String other = i.getStringExtra("browser_fallback_url");
                    // Only what other apps open to the web themselves.
                    i.addCategory(Intent.CATEGORY_BROWSABLE);
                    i.setComponent(null);
                    i.setSelector(null);
                    i.removeFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
                    if (i.resolveActivity(a.getPackageManager()) != null) a.startActivity(i);
                    else if (other != null && other.startsWith("https://")) w.loadUrl(other);
                } catch (Exception e) {
                    // Nobody takes it.
                }
                return true;
            }

            @Override public void onPageCommitVisible(WebView w, String u) { look(w); }
            @Override public void onPageStarted(WebView w, String u, Bitmap icon) { t.url = u; t.blocked = 0; t.safe = u.startsWith("https:"); news(t); }
            @Override public void doUpdateVisitedHistory(WebView w, String u, boolean again) { t.url = u; news(t); }
            @Override public void onPageFinished(WebView w, String u) { t.url = u; t.title = String.valueOf(w.getTitle()); t.progress = 100; look(w); news(t); a.tell("seen\n" + f(u) + "\t" + f(t.title)); keep(); }
            @Override
            public void onReceivedError(WebView w, WebResourceRequest r, WebResourceError e) {
                if (!r.isForMainFrame()) return;
                // Asked for safely first; some old pages have only the plain way.
                String u = r.getUrl().toString();
                if (u.equals(upgraded) && u.startsWith("https://")) { upgraded = null; a.tell("plain\n" + "http://" + u.substring(8)); }
            }
            @Override public void onReceivedSslError(WebView w, SslErrorHandler h, android.net.http.SslError e) { h.cancel(); t.safe = false; a.tell("unsafe\n" + f(e.getUrl())); }
            @Override public boolean onRenderProcessGone(WebView w, android.webkit.RenderProcessGoneDetail d) { page.removeView(w); w.destroy(); t.v = null; if (cur() == t) pick(at); return true; }
        });
        v.setWebChromeClient(new WebChromeClient() {
            @Override public void onProgressChanged(WebView w, int p) { t.progress = p; if (p > 20) look(w); news(t); }
            @Override public void onReceivedTitle(WebView w, String s) { t.title = s; news(t); }
            @Override
            public boolean onCreateWindow(WebView w, boolean dialog, boolean gesture, android.os.Message m) {
                if (!gesture) return false;
                Tab n = new Tab();
                n.v = make(n);
                tabs.add(at + 1, n);
                ((WebView.WebViewTransport) m.obj).setWebView(n.v);
                m.sendToTarget();
                pick(at + 1);
                return true;
            }
            @Override public void onCloseWindow(WebView w) { for (int i = 0; i < tabs.size(); i++) if (tabs.get(i).v == w) { close(i); return; } }
            @Override
            public boolean onShowFileChooser(WebView w, ValueCallback<Uri[]> back, FileChooserParams p) {
                if (files != null) files.onReceiveValue(null);
                files = back;
                try { a.startActivityForResult(p.createIntent(), 21); } catch (RuntimeException e) { files = null; return false; }
                return true;
            }
            @Override
            public void onPermissionRequest(PermissionRequest r) {
                a.runOnUiThread(() -> { asking = r; a.tell("asks\n" + f(String.valueOf(r.getOrigin().getHost())) + "\t" + String.join(",", r.getResources())); });
            }
            @Override public void onPermissionRequestCanceled(PermissionRequest r) { if (asking == r) asking = null; }
            @Override public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback c) { place = c; placeOf = origin; a.tell("asks\n" + f(String.valueOf(Uri.parse(origin).getHost())) + "\tplace"); }
            @Override
            public void onShowCustomView(View w, CustomViewCallback c) {
                film = w;
                filmEnd = c;
                a.pane.setVisibility(View.GONE);
                w.setBackgroundColor(0xff000000);
                root.addView(w, new FrameLayout.LayoutParams(-1, -1));
                a.getWindow().getInsetsController().hide(android.view.WindowInsets.Type.systemBars());
            }
            @Override
            public void onHideCustomView() {
                if (film == null) return;
                root.removeView(film);
                film = null;
                a.pane.setVisibility(View.VISIBLE);
                a.getWindow().getInsetsController().show(android.view.WindowInsets.Type.systemBars());
            }
        });
        v.setDownloadListener((url, agent, about, type, size) -> a.tell("file\n" + f(url) + "\t" + f(URLUtil.guessFileName(url, about, type)) + "\t" + size + "\t" + f(type)));
        v.setFindListener((n, all, done) -> a.tell("found\n" + (all == 0 ? 0 : n + 1) + " " + all));
        v.setOnLongClickListener(x -> {
            WebView.HitTestResult r = v.getHitTestResult();
            int k = r.getType();
            String s = String.valueOf(r.getExtra());
            boolean link = k == WebView.HitTestResult.SRC_ANCHOR_TYPE || k == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE, img = k == WebView.HitTestResult.IMAGE_TYPE;
            if (!link && !img || !URLUtil.isNetworkUrl(s)) return false;
            a.tell((link ? "link\n" : "image\n") + f(s));
            return true;
        });
        v.setOnScrollChangeListener((x, l, top, ol, old) -> { if (Math.abs(top - old) > 2) a.tell("scroll\n" + (top - old) + " " + top); });
        return v;
    }

    private String upgraded;

    private Tab cur() { return at >= 0 && at < tabs.size() ? tabs.get(at) : null; }

    private void news(Tab t) {
        if (t != cur()) return;
        boolean b = t.v != null && t.v.canGoBack(), w = t.v != null && t.v.canGoForward();
        a.tell("page\n" + row(t.url, t.title, t.progress, b ? 1 : 0, w ? 1 : 0, t.safe ? 1 : 0, t.blocked, tabs.size()).stripTrailing());
    }

    private void shoot(Tab t) {
        if (t == null || t.v == null || t.v.getWidth() == 0) return;
        float k = 320f / t.v.getWidth();
        Bitmap b = Bitmap.createBitmap(320, Math.max(1, Math.min(480, (int) (t.v.getHeight() * k))), Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        c.drawColor(thin ? ground | 0xff000000 : 0xffffffff);
        c.scale(k, k);
        c.translate(-t.v.getScrollX(), -t.v.getScrollY());
        t.v.draw(c);
        t.shot = b;
    }

    private void pick(int i) {
        shoot(cur());
        if (cur() != null && cur().v != null) cur().v.onPause();
        page.removeAllViews();
        at = Math.max(0, Math.min(i, tabs.size() - 1));
        Tab t = cur();
        if (t == null) { at = -1; page.setVisibility(View.GONE); a.tell("page\n"); keep(); return; }
        if (t.v == null) {
            t.v = make(t);
            if ((t.saved == null || t.v.restoreState(t.saved) == null) && !t.url.isEmpty()) t.v.loadUrl(t.url);
            t.saved = null;
        }
        t.seen = android.os.SystemClock.elapsedRealtime();
        sleep(1800_000);
        page.addView(t.v, new FrameLayout.LayoutParams(-1, -1));
        t.v.onResume();
        page.setVisibility(t.url.isEmpty() && t.v.getUrl() == null ? View.GONE : View.VISIBLE);
        news(t);
        keep();
    }

    /** Pages not looked at for so long give their memory back, as do those over the count, the oldest first. */
    private void sleep(long after) {
        Tab t = cur();
        long now = android.os.SystemClock.elapsedRealtime();
        List<Tab> live = new ArrayList<>();
        for (Tab o : tabs) if (o != t && o.v != null) live.add(o);
        live.sort((x, y) -> Long.compare(y.seen, x.seen));
        android.app.ActivityManager.MemoryInfo m = new android.app.ActivityManager.MemoryInfo();
        a.getSystemService(android.app.ActivityManager.class).getMemoryInfo(m);
        int room = m.totalMem < 3_500_000_000L ? 1 : m.totalMem < 6_500_000_000L ? 3 : 5;
        for (int i = 0; i < live.size(); i++) {
            Tab o = live.get(i);
            if (i < room && now - o.seen < after) continue;
            android.os.Bundle b = new android.os.Bundle();
            if (o.v.saveState(b) != null) o.saved = b;
            o.v.destroy();
            o.v = null;
        }
    }

    private boolean plays() { return a.getSystemService(android.media.AudioManager.class).isMusicActive(); }

    @Override
    void trim(int level) {
        if (level >= android.content.ComponentCallbacks2.TRIM_MEMORY_BACKGROUND && !plays()) sleep(600_000);
    }

    private void close(int i) {
        if (i < 0 || i >= tabs.size()) return;
        Tab t = tabs.remove(i);
        if (i == at) page.removeAllViews();
        if (t.v != null) t.v.destroy();
        if (i < at) at--;
        else if (i == at) { at = -1; pick(Math.min(i, tabs.size() - 1)); return; }
        if (cur() != null) news(cur()); else a.tell("page\n");
        keep();
    }

    private void keep() {
        if (secret) return;
        StringBuilder b = new StringBuilder();
        for (Tab t : tabs) if (!t.url.isEmpty()) b.append(t.url.replace("\n", "")).append('\t').append(t.title.replace("\n", " ")).append('\n');
        kept.edit().putString("tabs", b.toString()).putInt("at", at).apply();
    }

    private void load(String url) {
        if (url.startsWith("http://")) url = "https://" + url.substring(7);
        upgraded = url;
        if (cur() == null) { tabs.add(new Tab()); at = tabs.size() - 1; pick(at); }
        page.setVisibility(View.VISIBLE);
        cur().v.loadUrl(url);
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        if (verb.equals("tabs")) {
            StringBuilder b = new StringBuilder();
            for (Tab t : tabs) b.append(row(t.url, t.title, t == cur() ? 1 : 0));
            return b.toString();
        }
        if (verb.equals("role")) return role(!arg.isEmpty(), android.app.role.RoleManager.ROLE_BROWSER);
        if (verb.equals("secret")) return secret ? "1" : "";
        if (verb.equals("sites")) {
            // The pages that are on the home screen: name, address, thin ground, as on a computer.
            StringBuilder b = new StringBuilder();
            for (android.content.pm.ShortcutInfo i : a.getSystemService(android.content.pm.ShortcutManager.class).getPinnedShortcuts())
                b.append(row(i.getShortLabel(), i.getId(), Site.kept(a).getBoolean("clear " + i.getId(), true) ? 1 : 0, Site.kept(a).getBoolean("wide " + i.getId(), false) ? 1 : 0));
            return b.toString();
        }
        if (verb.equals("options")) return (script ? 1 : 0) + " " + (ads ? 1 : 0) + " " + (dark ? 1 : 0) + " " + (wide ? 1 : 0) + " " + (thin ? 1 : 0) + " " + (styled ? 1 : 0);
        a.runOnUiThread(() -> act(verb, arg));
        return "";
    }

    private void act(String verb, String arg) {
        Tab t = cur();
        WebView v = t == null ? null : t.v;
        switch (verb) {
            case "place": {
                // Where the page stands; four zeros: nothing of it takes fingers.
                String[] p = arg.split(" ");
                android.graphics.Rect r = new android.graphics.Rect(Integer.parseInt(p[0]), Integer.parseInt(p[1]), Integer.parseInt(p[2]), Integer.parseInt(p[3]));
                hole = p[4].equals("1") ? r : null;
                if (r.equals(frame)) break;
                frame = r;
                FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) page.getLayoutParams();
                l.leftMargin = r.left;
                l.topMargin = r.top;
                l.width = r.width();
                l.height = r.height();
                page.setLayoutParams(l);
                break;
            }
            case "go": load(arg); break;
            case "plain": if (v != null) { upgraded = null; v.loadUrl(arg); } break;
            case "new": tabs.add(new Tab()); pick(tabs.size() - 1); if (!arg.isEmpty()) load(arg); break;
            case "behind": { Tab n = new Tab(); n.url = arg; tabs.add(Math.min(at + 1, tabs.size()), n); if (t != null) news(t); keep(); break; }
            case "private": {
                Intent i = new Intent().setComponent(new ComponentName(a, Secret.class)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                if (!arg.isEmpty()) i.setData(Uri.parse(arg));
                open(i);
                break;
            }
            case "pick": pick(Integer.parseInt(arg)); break;
            case "close": close(Integer.parseInt(arg)); break;
            case "shoot": shoot(t); a.tell("shots\n"); break;
            case "back": if (film != null) { filmEnd.onCustomViewHidden(); } else if (v != null && v.canGoBack()) v.goBack(); break;
            case "forward": if (v != null) v.goForward(); break;
            case "reload": if (v != null) { if (t.progress < 100) v.stopLoading(); else v.reload(); } break;
            case "home": page.setVisibility(View.GONE); break;
            case "find": if (v != null) { if (arg.isEmpty()) v.clearMatches(); else v.findAllAsync(arg); } break;
            case "next": if (v != null) v.findNext(arg.equals("1")); break;
            case "script": script = !script; kept.edit().putBoolean("script", script).apply(); redress(); break;
            case "ads": ads = !ads; kept.edit().putBoolean("ads", ads).apply(); if (ads) blocklist(a); if (v != null) v.reload(); break;
            case "dark": dark = !dark; kept.edit().putBoolean("dark", dark).apply(); redress(); break;
            case "ground":
                ground = (int) Long.parseLong(arg, 16); page.setBackgroundColor(ground);
                // Pages dressed for the other theme.
                boolean now = (a.getResources().getConfiguration().uiMode & 48) == 32;
                if (night != null && night != now) redress();
                night = now;
                break;
            case "thin": thin = !thin; kept.edit().putBoolean("thin", thin).apply(); redress(); break;
            case "m3": styled = !styled; kept.edit().putBoolean("m3", styled).apply(); redress(); break;
            case "wide": wide = !wide; redress(); break;
            case "clear": forget(); break;
            case "share": open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, arg), null)); break;
            case "copy": a.getSystemService(android.content.ClipboardManager.class).setPrimaryClip(android.content.ClipData.newPlainText("", arg)); break;
            case "print": if (v != null) a.getSystemService(android.print.PrintManager.class).print(v.getTitle(), v.createPrintDocumentAdapter(String.valueOf(v.getTitle())), null); break;
            case "pin": if (t != null) pin(t.url, t.title.isEmpty() ? String.valueOf(Uri.parse(t.url).getHost()) : t.title); break;
            case "site": { String[] f = arg.split("\t"); pin(f[1], f[0]); break; }
            case "run": { String[] f = arg.split("\t"); open(Site.of(a, f[1], f[0])); break; }
            case "flip": Site.kept(a).edit().putBoolean(arg, !Site.kept(a).getBoolean(arg, arg.startsWith("clear "))).apply(); break;
            case "download": {
                String[] f = arg.split("\t", -1);
                DownloadManager.Request q = new DownloadManager.Request(Uri.parse(f[0]));
                String name = f[1].isEmpty() ? URLUtil.guessFileName(f[0], null, null) : f[1];
                q.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name).setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED).setTitle(name);
                String c = CookieManager.getInstance().getCookie(f[0]);
                if (c != null) q.addRequestHeader("Cookie", c);
                if (v != null) q.addRequestHeader("User-Agent", v.getSettings().getUserAgentString());
                try { a.getSystemService(DownloadManager.class).enqueue(q); } catch (RuntimeException e) { android.util.Log.w("leafy", String.valueOf(e)); }
                break;
            }
            case "grant": {
                boolean yes = arg.equals("1");
                if (place != null) {
                    if (yes) need(true, Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION);
                    place.invoke(placeOf, yes, false);
                    place = null;
                } else if (asking != null) {
                    if (yes) {
                        List<String> p = new ArrayList<>();
                        for (String s : asking.getResources()) {
                            if (s.equals(PermissionRequest.RESOURCE_VIDEO_CAPTURE)) p.add(Manifest.permission.CAMERA);
                            if (s.equals(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) p.add(Manifest.permission.RECORD_AUDIO);
                        }
                        // Android asks in turn; the page tries again after that.
                        if (need(true, p.toArray(new String[0])).isEmpty()) asking.deny(); else asking.grant(asking.getResources());
                    } else asking.deny();
                    asking = null;
                }
                break;
            }
            default:
        }
    }

    /** The page as an app of its own on the home screen. */
    private void pin(String url, String name) {
        new Thread(() -> {
            Bitmap sign = Site.sign(url);
            android.graphics.drawable.Icon i = sign != null ? android.graphics.drawable.Icon.createWithAdaptiveBitmap(sign) : android.graphics.drawable.Icon.createWithResource(a, icon(a));
            a.getSystemService(android.content.pm.ShortcutManager.class).requestPinShortcut(new android.content.pm.ShortcutInfo.Builder(a, url).setShortLabel(name).setIcon(i).setIntent(Site.of(a, url, name)).build(), null);
            a.tell("sites\n");
        }).start();
    }

    private void redress() {
        for (Tab t : tabs) if (t.v != null) dress(t.v);
        if (cur() != null && cur().v != null) cur().v.reload();
    }

    private void forget() {
        CookieManager.getInstance().removeAllCookies(null);
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
        for (Tab t : tabs) if (t.v != null) { t.v.clearCache(true); t.v.clearFormData(); }
    }

    @Override
    byte[] bytes(String verb, String arg) {
        int i = Integer.parseInt(arg);
        return i < tabs.size() && tabs.get(i).shot != null ? png(tabs.get(i).shot) : null;
    }

    @Override
    void result(int code, Intent data) {
        if (code != 21 || files == null) return;
        files.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(data == null ? 0 : android.app.Activity.RESULT_OK, data));
        files = null;
    }

    @Override void shown(boolean on) {
        Tab t = cur();
        if (t != null && t.v != null) {
            if (on) { t.v.resumeTimers(); t.v.onResume(); }
            else {
                t.seen = android.os.SystemClock.elapsedRealtime();
                t.v.onPause();
                // Scripts of every page rest too, unless one of them may be playing.
                if (!plays()) t.v.pauseTimers();
            }
        }
    }

    @Override
    void stop() {
        if (secret) forget();
        for (Tab t : tabs) if (t.v != null) t.v.destroy();
        tabs.clear();
        // Its own process: gone with everything it had in memory.
        if (secret && a.isFinishing()) {
            wipe(new File(a.getDataDir(), "app_webview_private"));
            wipe(new File(a.getCacheDir(), "WebView_private"));
            new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(() -> System.exit(0), 800);
        }
    }

    private static void wipe(File f) {
        File[] in = java.nio.file.Files.isSymbolicLink(f.toPath()) ? null : f.listFiles();
        if (in != null) for (File x : in) wipe(x);
        f.delete();
    }
}
