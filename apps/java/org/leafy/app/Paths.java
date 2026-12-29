package org.leafy.app;

import android.Manifest;
import android.content.Intent;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.net.Uri;
import android.speech.tts.TextToSpeech;
import java.io.File;
import java.net.URLEncoder;
import java.nio.file.Files;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** The maps' Android half: where the phone is, the services on the network, the voice. */
final class Paths extends Part implements LocationListener {
    private TextToSpeech voice;
    private volatile String tiles;
    private boolean following;

    /** geo:52.2,21.0?q=… and the like. */
    @Override
    String start(Intent i) {
        Uri u = i.getData();
        if (u == null) return null;
        String s = u.toString();
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("(-?\\d{1,3}\\.\\d+),(-?\\d{1,3}\\.\\d+)").matcher(Uri.decode(s));
        String q = s.contains("q=") ? Uri.parse("x://x?" + s.substring(s.indexOf("q=")).split("&")[0]).getQueryParameter("q") : null;
        if (m.find()) return "at " + m.group(1) + " " + m.group(2) + " " + (q == null ? "" : q.replaceAll("^[-0-9., ]*\\(?|\\)$", ""));
        return q == null || q.isEmpty() ? null : "find " + q;
    }

    @Override void stop() { if (voice != null) voice.shutdown(); a.getSystemService(LocationManager.class).removeUpdates(this); }
    @Override void shown(boolean on) { a.runOnUiThread(() -> { if (on) listen(); else if (!following) a.getSystemService(LocationManager.class).removeUpdates(this); }); }

    private void listen() {
        if (!may(a, Manifest.permission.ACCESS_COARSE_LOCATION)) return;
        LocationManager m = a.getSystemService(LocationManager.class);
        m.removeUpdates(this);
        Location best = null;
        for (String p : m.getProviders(true)) {
            try {
                Location l = m.getLastKnownLocation(p);
                if (l != null && (best == null || l.getTime() > best.getTime())) best = l;
                if (!p.equals("passive")) m.requestLocationUpdates(p, following ? 1000 : 3000, following ? 0 : 3, this);
            } catch (SecurityException | IllegalArgumentException e) {
                // Only roughly, then.
            }
        }
        if (best != null) onLocationChanged(best);
    }

    private Location last;

    @Override
    public void onLocationChanged(Location l) {
        // A cell tower does not overrule the satellites.
        if (last != null && l.getElapsedRealtimeNanos() - last.getElapsedRealtimeNanos() < 8_000_000_000L && l.getAccuracy() > last.getAccuracy() * 2) return;
        last = l;
        a.tell("here\n" + l.getLatitude() + " " + l.getLongitude() + " " + l.getAccuracy() + " " + (l.hasBearing() && l.getSpeed() > .7f ? l.getBearing() : -1) + " " + l.getSpeed());
    }
    @Override public void onProviderDisabled(String p) {}
    @Override public void onProviderEnabled(String p) {}

    @Override
    String ask(String verb, String arg) throws Exception {
        String pl = polish() ? "pl" : "en";
        switch (verb) {
            case "may": { String r = need(!arg.isEmpty(), Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION); if (!r.isEmpty()) a.runOnUiThread(this::listen); return r; }
            case "follow": following = arg.equals("1"); a.runOnUiThread(() -> {
                listen();
                if (following) a.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); else a.getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            }); return "";
            // Words and the piece of the world that is seen: name, the rest, where.
            case "find": {
                String[] p = arg.split("\n");
                return places(get("https://nominatim.openstreetmap.org/search?format=jsonv2&limit=20&accept-language=" + pl + "&viewbox=" + p[1] + "&q=" + URLEncoder.encode(p[0], "UTF-8")), true);
            }
            case "what": { String[] p = arg.split(" "); return places(get("https://nominatim.openstreetmap.org/reverse?format=jsonv2&zoom=18&accept-language=" + pl + "&lat=" + p[0] + "&lon=" + p[1]), false); }
            // car, bike or foot; lon,lat;lon,lat
            case "route": {
                String[] p = arg.split(" ");
                String r = get("https://routing.openstreetmap.de/routed-" + p[0] + "/route/v1/driving/" + p[1] + "?overview=full&geometries=polyline&steps=true");
                if (!r.startsWith("200\n")) return "";
                JSONObject o = new JSONObject(r.substring(4)).getJSONArray("routes").getJSONObject(0);
                StringBuilder b = new StringBuilder(row(o.getDouble("distance"), o.getDouble("duration"), o.getString("geometry")));
                JSONArray steps = o.getJSONArray("legs").getJSONObject(0).getJSONArray("steps");
                for (int i = 0; i < steps.length(); i++) {
                    JSONObject s = steps.getJSONObject(i), m = s.getJSONObject("maneuver");
                    b.append(row(s.getDouble("distance"), m.getString("type"), m.optString("modifier"), s.optString("name"), m.optInt("exit")));
                }
                return b.toString();
            }
            case "say": {
                a.runOnUiThread(() -> {
                    if (voice != null) { voice.speak(arg, TextToSpeech.QUEUE_FLUSH, null, "n"); return; }
                    voice = new TextToSpeech(a, s -> {
                        if (s != TextToSpeech.SUCCESS || voice.setLanguage(Locale.getDefault()) < 0) { a.tell("mute\n"); return; }
                        voice.setAudioAttributes(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE).setContentType(android.media.AudioAttributes.CONTENT_TYPE_SPEECH).build());
                        voice.speak(arg, TextToSpeech.QUEUE_FLUSH, null, "n");
                    });
                });
                return "";
            }
            case "share": open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, arg), null)); return "";
            default: return "";
        }
    }

    private static String places(String r, boolean many) throws Exception {
        if (!r.startsWith("200\n")) return "";
        JSONArray all = many ? new JSONArray(r.substring(4)) : new JSONArray().put(new JSONObject(r.substring(4)));
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < all.length(); i++) {
            JSONObject o = all.getJSONObject(i);
            if (!o.has("lat")) continue;
            String whole = o.optString("display_name"), name = o.optString("name");
            if (name.isEmpty()) name = whole.split(", ")[0].matches("\\d+\\w?") && whole.contains(", ") ? whole.split(", ")[1] + " " + whole.split(", ")[0] : whole.split(", ")[0];
            b.append(row(name, whole.startsWith(name + ", ") ? whole.substring(name.length() + 2) : whole, o.getString("lat"), o.getString("lon"), o.optString("type").replace('_', ' ')));
        }
        return b.toString();
    }

    /** "z/x/y": a piece of the map, kept for a month. */
    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        File f = new File(a.getCacheDir(), "map/" + arg.replace('/', '-'));
        if (f.exists() && System.currentTimeMillis() - f.lastModified() < 30 * 86_400_000L) return Files.readAllBytes(f.toPath());
        try {
            if (tiles == null) synchronized (this) {
                if (tiles == null) {
                    String r = get("https://tiles.openfreemap.org/planet");
                    if (!r.startsWith("200\n")) throw new java.io.IOException(r);
                    tiles = new JSONObject(r.substring(4)).getJSONArray("tiles").getString(0);
                }
            }
            String[] p = arg.split("/");
            java.net.HttpURLConnection c = (java.net.HttpURLConnection) new java.net.URL(tiles.replace("{z}", p[0]).replace("{x}", p[1]).replace("{y}", p[2])).openConnection();
            c.setConnectTimeout(12_000);
            c.setReadTimeout(20_000);
            c.setRequestProperty("User-Agent", "LeafyAOSP/0.1");
            if (c.getResponseCode() == 204 || c.getResponseCode() == 404) return new byte[] {0};
            if (c.getResponseCode() != 200) return null;
            byte[] all = c.getInputStream().readAllBytes();
            f.getParentFile().mkdirs();
            File part = new File(f.getPath() + ".new" + Thread.currentThread().getId());
            Files.write(part.toPath(), all);
            part.renameTo(f);
            return all;
        } catch (java.io.IOException e) {
            // Without the network the old one is better than none.
            return f.exists() ? Files.readAllBytes(f.toPath()) : null;
        }
    }
}
