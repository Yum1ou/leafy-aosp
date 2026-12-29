package org.leafy.app;

import android.content.Intent;
import android.net.Uri;
import android.view.View;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import android.widget.FrameLayout;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import org.json.JSONArray;
import org.json.JSONObject;

/** Twitch: its own player in a WebView, the chat over its plain protocol, 7TV's emotes. */
final class Streams extends Part {
    private FrameLayout root;
    private WebView player;
    private View film;
    private WebChromeClient.CustomViewCallback filmEnd;
    private volatile javax.net.ssl.SSLSocket chat;
    private volatile String channel = "";

    @Override boolean over() { return true; }

    @Override
    String start(Intent i) {
        Uri u = i.getData();
        if (u == null || u.getPathSegments().isEmpty()) return null;
        String c = u.getPathSegments().get(0).toLowerCase();
        return c.matches("[a-z0-9_]{2,25}") ? "watch " + c : null;
    }

    @Override
    void under(FrameLayout r) {
        root = r;
        player = new WebView(a);
        player.setBackgroundColor(0xff000000);
        player.setVisibility(View.GONE);
        android.webkit.WebSettings s = player.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setUserAgentString(Web.agent(a, false));
        player.setWebViewClient(new android.webkit.WebViewClient() {
            // Nothing leads out of the player.
            @Override public boolean shouldOverrideUrlLoading(WebView w, android.webkit.WebResourceRequest q) { return q.isForMainFrame(); }
        });
        player.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onShowCustomView(View w, CustomViewCallback c) {
                film = w;
                filmEnd = c;
                a.pane.setVisibility(View.GONE);
                w.setBackgroundColor(0xff000000);
                root.addView(w, new FrameLayout.LayoutParams(-1, -1));
                a.setRequestedOrientation(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
                a.getWindow().getInsetsController().hide(android.view.WindowInsets.Type.systemBars());
            }
            @Override
            public void onHideCustomView() {
                if (film == null) return;
                root.removeView(film);
                film = null;
                a.pane.setVisibility(View.VISIBLE);
                a.setRequestedOrientation(android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
                a.getWindow().getInsetsController().show(android.view.WindowInsets.Type.systemBars());
            }
        });
        r.addView(player, 0, new FrameLayout.LayoutParams(1, 1));
    }

    @Override void shown(boolean on) { if (on) player.onResume(); else player.onPause(); }
    @Override void stop() { hush(); player.destroy(); }

    private void hush() {
        javax.net.ssl.SSLSocket c = chat;
        chat = null;
        if (c != null) new Thread(() -> { try { c.close(); } catch (java.io.IOException e) { /* Closed already. */ } }).start();
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "watch": {
                channel = arg;
                hush();
                a.runOnUiThread(() -> {
                    player.setVisibility(View.VISIBLE);
                    player.loadDataWithBaseURL("https://leafy.localhost/", "<body style='margin:0;background:#000'><iframe src='https://player.twitch.tv/?channel=" + arg + "&parent=leafy.localhost&autoplay=true&muted=false' style='border:0;width:100vw;height:100vh' allow='autoplay; fullscreen' allowfullscreen></iframe>", "text/html", "utf-8", null);
                    a.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                });
                new Thread(() -> listen(arg)).start();
                return "";
            }
            case "leave":
                channel = "";
                hush();
                a.runOnUiThread(() -> { player.loadUrl("about:blank"); player.setVisibility(View.GONE); a.getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); });
                return "";
            case "place": {
                String[] p = arg.split(" ");
                android.graphics.Rect r = new android.graphics.Rect(Integer.parseInt(p[0]), Integer.parseInt(p[1]), Integer.parseInt(p[2]), Integer.parseInt(p[3]));
                hole = r.isEmpty() ? null : r;
                a.runOnUiThread(() -> {
                    FrameLayout.LayoutParams l = (FrameLayout.LayoutParams) player.getLayoutParams();
                    l.leftMargin = r.left;
                    l.topMargin = r.top;
                    l.width = Math.max(1, r.width());
                    l.height = Math.max(1, r.height());
                    player.setLayoutParams(l);
                });
                return "";
            }
            case "full": if (film != null) { a.runOnUiThread(() -> filmEnd.onCustomViewHidden()); return "1"; } return "";
            // A room's number, or nothing for everyone's: name, address.
            case "seven": {
                String r = get(arg.isEmpty() ? "https://7tv.io/v3/emote-sets/global" : "https://7tv.io/v3/users/twitch/" + arg);
                if (!r.startsWith("200\n")) return "";
                JSONObject o = new JSONObject(r.substring(4));
                if (!arg.isEmpty()) o = o.optJSONObject("emote_set");
                JSONArray all = o == null ? null : o.optJSONArray("emotes");
                StringBuilder b = new StringBuilder();
                for (int i = 0; all != null && i < all.length(); i++) {
                    JSONObject e = all.getJSONObject(i), h = e.getJSONObject("data").getJSONObject("host");
                    // A flag of one: it lies over the emote before it.
                    b.append(row(e.getString("name"), "https:" + h.getString("url") + "/2x" + (e.getJSONObject("data").optBoolean("animated") ? "_static" : "") + ".webp", e.optInt("flags") & 1));
                }
                return b.toString();
            }
            case "talk": open(new Intent(Intent.ACTION_VIEW, Uri.parse("https://www.twitch.tv/popout/" + arg + "/chat"))); return "";
            default: return "";
        }
    }

    /** Reads the chat without a name of one's own. */
    private void listen(String of) {
        for (int tries = 0; of.equals(channel) && tries < 30; tries++) {
            try (javax.net.ssl.SSLSocket s = tls(null, "irc.chat.twitch.tv", 6697)) {
                chat = s;
                OutputStream o = s.getOutputStream();
                o.write(("CAP REQ :twitch.tv/tags twitch.tv/commands\r\nNICK justinfan" + (10000 + new java.util.Random().nextInt(80000)) + "\r\nJOIN #" + of + "\r\n").getBytes(StandardCharsets.UTF_8));
                BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
                for (String l; of.equals(channel) && (l = in.readLine()) != null; ) {
                    if (l.startsWith("PING")) o.write("PONG :tmi.twitch.tv\r\n".getBytes(StandardCharsets.UTF_8));
                    else if (l.contains(" PRIVMSG ") || l.contains(" ROOMSTATE ") || l.contains(" CLEARCHAT ") || l.contains(" CLEARMSG ")) a.tell("irc\n" + l);
                }
            } catch (java.io.IOException e) {
                // Again in a while.
            }
            try { Thread.sleep(2000); } catch (InterruptedException e) { return; }
        }
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        // "live": the picture of a stream; a channel that is quiet sends elsewhere.
        String url = verb.equals("live") ? "https://static-cdn.jtvnw.net/previews-ttv/live_user_" + arg + "-440x248.jpg" : arg;
        java.net.HttpURLConnection c = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
        c.setInstanceFollowRedirects(!verb.equals("live"));
        c.setConnectTimeout(10_000);
        c.setReadTimeout(15_000);
        c.setUseCaches(false);
        if (c.getResponseCode() != 200) return null;
        byte[] all = c.getInputStream().readNBytes(4_000_000);
        android.graphics.Bitmap b = android.graphics.BitmapFactory.decodeByteArray(all, 0, all.length);
        return b == null ? null : png(b);
    }
}
