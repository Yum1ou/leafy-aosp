package org.leafy.app;

import android.Manifest;
import android.app.Activity;
import android.app.DownloadManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.view.View;
import android.view.WindowInsets;
import android.webkit.CookieManager;
import android.webkit.PermissionRequest;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.ByteArrayInputStream;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/** A page as an app of its own: no bar around it, the glass behind it. */
public final class Site extends Activity {
    private FrameLayout root;
    private final ArrayDeque<WebView> pages = new ArrayDeque<>();
    private ValueCallback<Uri[]> files;
    private PermissionRequest asking;
    private View film;
    private WebChromeClient.CustomViewCallback filmEnd;
    private String home;
    private boolean clear;

    static SharedPreferences kept(android.content.Context c) { return c.getSharedPreferences("sites", 0); }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        home = getIntent().getDataString();
        if (home == null || !home.startsWith("https://")) { finish(); return; }
        clear = kept(this).getBoolean("clear " + home, true);
        Web.blocklist(this);
        root = new FrameLayout(this);
        getWindow().setDecorFitsSystemWindows(false);
        setContentView(root);
        root.setOnApplyWindowInsetsListener((v, i) -> {
            android.graphics.Insets b = film != null ? android.graphics.Insets.NONE : i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.ime() | WindowInsets.Type.displayCutout());
            v.setPadding(b.left, b.top, b.right, b.bottom);
            return WindowInsets.CONSUMED;
        });
        String name = getIntent().getStringExtra("name");
        setTaskDescription(new android.app.ActivityManager.TaskDescription.Builder().setLabel(name == null ? Uri.parse(home).getHost() : name).build());
        WebView v = page();
        if (state == null || v.restoreState(state) == null) v.loadUrl(home);
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
    }

    private void back() {
        WebView v = pages.peek();
        if (film != null) filmEnd.onCustomViewHidden();
        else if (v != null && v.canGoBack()) v.goBack();
        else if (pages.size() > 1) drop(v);
        else moveTaskToBack(true);
    }

    private void drop(WebView v) {
        if (pages.size() < 2 || !pages.remove(v)) return;
        root.removeView(v);
        v.destroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        Bundle set = Look.settings(this);
        boolean dark = (getResources().getConfiguration().uiMode & 48) == 32;
        android.graphics.drawable.Drawable g = new ColorDrawable(dark ? 0xff121316 : 0xfff7f7fa);
        if (clear && Look.ground(this, set)) {
            // The same shade as over the other apps' glass.
            float shade = .72f;
            try { shade = Float.parseFloat(set.getString("glass.window_opacity", ".72")); } catch (NumberFormatException e) { /* The usual one. */ }
            int base = getColor(dark ? android.R.color.system_neutral1_900 : android.R.color.system_neutral1_50);
            g = new android.graphics.drawable.LayerDrawable(new android.graphics.drawable.Drawable[] {Look.behind(this), new ColorDrawable(Color.argb(Math.round(shade * 255), Color.red(base), Color.green(base), Color.blue(base)))});
        }
        getWindow().setBackgroundDrawable(g);
        int light = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        getWindow().getDecorView().post(() -> getWindow().getInsetsController().setSystemBarsAppearance(dark ? 0 : light, light));
        for (WebView v : pages) v.onResume();
    }

    @Override protected void onPause() { CookieManager.getInstance().flush(); super.onPause(); }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); if (!pages.isEmpty()) pages.getLast().saveState(b); }
    @Override protected void onDestroy() { for (WebView v : pages) v.destroy(); pages.clear(); super.onDestroy(); }

    /** The names before the last two or three parts do not count: accounts.x.com is x.com. */
    static String site(String host) {
        if (host == null) return "";
        String[] p = host.split("\\.");
        int n = p.length > 2 && p[p.length - 1].length() == 2 && p[p.length - 2].length() < 4 ? 3 : 2;
        return String.join(".", java.util.Arrays.copyOfRange(p, Math.max(0, p.length - n), p.length));
    }

    private void look(WebView w) { Pages.dress(w, clear, getSharedPreferences("web", 0).getBoolean("m3", true), true); }

    private WebView page() {
        WebView v = new WebView(this);
        WebSettings s = v.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setSupportMultipleWindows(true);
        s.setJavaScriptCanOpenWindowsAutomatically(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setSafeBrowsingEnabled(false);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setAlgorithmicDarkeningAllowed(true);
        s.setUserAgentString(Web.agent(this, kept(this).getBoolean("wide " + home, false)));
        if (clear) v.setBackgroundColor(Color.TRANSPARENT);
        v.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                if (r.isForMainFrame() || !Web.blocked(r.getUrl().getHost())) return null;
                return new WebResourceResponse("text/plain", "utf-8", 204, "Blocked", java.util.Map.of(), new ByteArrayInputStream(new byte[0]));
            }
            @Override
            public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
                String k = String.valueOf(r.getUrl().getScheme());
                if (k.equals("https") || k.equals("http")) return false;
                if (r.hasGesture()) out(r.getUrl());
                return true;
            }
            @Override public void onPageCommitVisible(WebView w, String u) { look(w); }
            @Override public void onPageFinished(WebView w, String u) { look(w); }
            @Override public boolean onRenderProcessGone(WebView w, android.webkit.RenderProcessGoneDetail d) { recreate(); return true; }
        });
        v.setWebChromeClient(new WebChromeClient() {
            @Override public void onProgressChanged(WebView w, int p) { if (p > 20) look(w); }
            @Override
            public boolean onCreateWindow(WebView w, boolean dialog, boolean gesture, android.os.Message m) {
                if (!gesture) return false;
                WebView n = page();
                // A sign-in window stays here, another site's page goes to the browser.
                WebViewClient mine = n.getWebViewClient();
                n.setWebViewClient(new WebViewClient() {
                    @Override
                    public void onPageStarted(WebView x, String u, Bitmap i) {
                        x.setWebViewClient(mine);
                        String to = Uri.parse(u).getHost(), at = Uri.parse(home).getHost();
                        if (dialog || u.startsWith("about:") || site(to).equals(site(at)) || u.matches("(?i).*(oauth|login|signin|sign-in|/auth|accounts?\\.|sso|captcha).*")) return;
                        x.stopLoading();
                        drop(x);
                        out(Uri.parse(u));
                    }
                });
                ((WebView.WebViewTransport) m.obj).setWebView(n);
                m.sendToTarget();
                return true;
            }
            @Override public void onCloseWindow(WebView w) { drop(w); }
            @Override
            public boolean onShowFileChooser(WebView w, ValueCallback<Uri[]> back, FileChooserParams p) {
                if (files != null) files.onReceiveValue(null);
                files = back;
                try { startActivityForResult(p.createIntent(), 21); } catch (RuntimeException e) { files = null; return false; }
                return true;
            }
            @Override
            public void onPermissionRequest(PermissionRequest r) {
                List<String> p = new ArrayList<>();
                for (String s : r.getResources()) {
                    if (s.equals(PermissionRequest.RESOURCE_VIDEO_CAPTURE)) p.add(Manifest.permission.CAMERA);
                    if (s.equals(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) p.add(Manifest.permission.RECORD_AUDIO);
                }
                if (p.isEmpty() || !site(r.getOrigin().getHost()).equals(site(Uri.parse(home).getHost()))) { r.deny(); return; }
                String key = "may " + home + " " + String.join(",", p);
                if (kept(Site.this).getBoolean(key, false) && may(p)) { r.grant(r.getResources()); return; }
                boolean camera = p.contains(Manifest.permission.CAMERA);
                new android.app.AlertDialog.Builder(Site.this).setTitle(r.getOrigin().getHost())
                    .setMessage(camera ? Part.say("wants to use the camera", "chce użyć aparatu") : Part.say("wants to use the microphone", "chce użyć mikrofonu"))
                    .setPositiveButton(Part.say("Allow", "Zezwól"), (d, i) -> {
                        kept(Site.this).edit().putBoolean(key, true).apply();
                        if (may(p)) r.grant(r.getResources()); else { asking = r; requestPermissions(p.toArray(new String[0]), 7); }
                    }).setNegativeButton(Part.say("Don't allow", "Nie zezwalaj"), (d, i) -> r.deny()).setOnCancelListener(d -> r.deny()).show();
            }
            @Override
            public void onShowCustomView(View w, CustomViewCallback c) {
                film = w;
                filmEnd = c;
                w.setBackgroundColor(0xff000000);
                root.setPadding(0, 0, 0, 0);
                root.addView(w, new FrameLayout.LayoutParams(-1, -1));
                getWindow().getInsetsController().hide(WindowInsets.Type.systemBars());
            }
            @Override
            public void onHideCustomView() {
                if (film == null) return;
                root.removeView(film);
                film = null;
                getWindow().getInsetsController().show(WindowInsets.Type.systemBars());
                root.requestApplyInsets();
            }
        });
        v.setDownloadListener((url, agent, about, type, size) -> {
            if (!URLUtil.isNetworkUrl(url)) return;
            String name = URLUtil.guessFileName(url, about, type), c = CookieManager.getInstance().getCookie(url);
            DownloadManager.Request q = new DownloadManager.Request(Uri.parse(url)).setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED).setTitle(name).addRequestHeader("User-Agent", agent);
            if (c != null) q.addRequestHeader("Cookie", c);
            getSystemService(DownloadManager.class).enqueue(q);
            android.widget.Toast.makeText(this, Part.say("Downloading ", "Pobieranie ") + name, android.widget.Toast.LENGTH_SHORT).show();
        });
        pages.push(v);
        root.addView(v, new FrameLayout.LayoutParams(-1, -1));
        return v;
    }

    private boolean may(List<String> p) {
        for (String s : p) if (!Part.may(this, s)) return false;
        return true;
    }

    /** Somewhere else than this app: only what others open to the web themselves. */
    private void out(Uri u) {
        try {
            Intent i = "intent".equals(u.getScheme()) ? Intent.parseUri(u.toString(), Intent.URI_INTENT_SCHEME) : new Intent(Intent.ACTION_VIEW, u);
            i.addCategory(Intent.CATEGORY_BROWSABLE).setComponent(null);
            i.setSelector(null);
            i.removeFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
            startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (Exception e) {
            // Nobody takes it.
        }
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] p, int[] r) {
        if (asking == null) return;
        if (may(List.of(p))) asking.grant(asking.getResources()); else asking.deny();
        asking = null;
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (code != 21 || files == null) return;
        files.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
        files = null;
    }

    static Intent of(android.content.Context c, String url, String name) {
        return new Intent(Intent.ACTION_VIEW, Uri.parse(url)).setClass(c, Site.class).putExtra("name", name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NEW_DOCUMENT);
    }

    /** The site's own sign on a plate of its colour; null when it has none. */
    static Bitmap sign(String url) {
        String base = "https://" + Uri.parse(url).getHost();
        List<String> tries = new ArrayList<>();
        try {
            String page = Part.get(url);
            java.util.regex.Matcher m = java.util.regex.Pattern.compile("(?is)<link[^>]+rel=[\"']?(apple-touch-icon|icon|shortcut icon)[^>]*>").matcher(page);
            while (m.find()) {
                java.util.regex.Matcher h = java.util.regex.Pattern.compile("(?i)href=[\"']?([^\"' >]+)").matcher(m.group());
                if (!h.find() || h.group(1).endsWith(".svg") || h.group(1).startsWith("data:")) continue;
                String u = new java.net.URL(new java.net.URL(url), h.group(1).replace("&amp;", "&")).toString();
                if (m.group(1).startsWith("apple")) tries.add(0, u); else tries.add(u);
            }
        } catch (Exception e) {
            // The usual places, then.
        }
        tries.add(base + "/apple-touch-icon.png");
        tries.add(base + "/favicon.ico");
        Bitmap best = null;
        for (String u : tries) {
            if (!u.startsWith("https://")) continue;
            try (java.io.InputStream in = new java.net.URL(u).openStream()) {
                byte[] all = in.readNBytes(3_000_000);
                Bitmap b = android.graphics.BitmapFactory.decodeByteArray(all, 0, all.length);
                if (b != null && (best == null || b.getWidth() > best.getWidth())) best = b;
                if (best != null && best.getWidth() >= 120) break;
            } catch (Exception e) {
                // The next one.
            }
        }
        if (best == null) return null;
        int d = 432, in = d * 72 / 108;
        Bitmap b = Bitmap.createBitmap(d, d, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        int edge = best.getPixel(best.getWidth() / 2, Math.min(best.getHeight() - 1, best.getHeight() / 40 + 1));
        boolean full = Color.alpha(edge) > 250;
        c.drawColor(full ? edge : Color.WHITE);
        int side = full ? in : in * 5 / 8;
        android.graphics.Rect to = new android.graphics.Rect((d - side) / 2, (d - side) / 2, (d + side) / 2, (d + side) / 2);
        c.drawBitmap(best, null, to, new android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG | android.graphics.Paint.ANTI_ALIAS_FLAG));
        return b;
    }
}
