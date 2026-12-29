package org.leafy.app;

import android.Manifest;
import android.location.Location;
import android.location.LocationManager;

/** Weather: the network and, when allowed, roughly where the phone is. */
final class Sky extends Part {
    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "get": return get(arg);
            case "may": return need(!arg.isEmpty(), Manifest.permission.ACCESS_COARSE_LOCATION);
            case "where": {
                LocationManager m = a.getSystemService(LocationManager.class);
                Location best = null;
                for (String p : m.getProviders(true)) {
                    Location l = m.getLastKnownLocation(p);
                    if (l != null && (best == null || l.getTime() > best.getTime())) best = l;
                }
                if (best == null || System.currentTimeMillis() - best.getTime() > 30 * 60_000L) {
                    java.util.concurrent.ArrayBlockingQueue<Location> q = new java.util.concurrent.ArrayBlockingQueue<>(4);
                    for (String p : m.getProviders(true)) {
                        if (p.equals("passive")) continue;
                        try {
                            m.getCurrentLocation(p, null, a.getMainExecutor(), l -> { if (l != null) q.offer(l); });
                        } catch (SecurityException e) {
                            // Only the exact one: not asked for.
                        }
                    }
                    Location now = q.poll(20, java.util.concurrent.TimeUnit.SECONDS);
                    if (now != null) best = now;
                }
                if (best == null) return "";
                String name = "";
                try {
                    java.util.List<android.location.Address> l = new android.location.Geocoder(a).getFromLocation(best.getLatitude(), best.getLongitude(), 1);
                    if (l != null && !l.isEmpty() && l.get(0).getLocality() != null) name = l.get(0).getLocality();
                } catch (Exception e) {
                    // Phones without Google have no names of places.
                }
                // A town is enough: about a kilometre.
                return String.format(java.util.Locale.ROOT, "%.2f\t%.2f\t%s", best.getLatitude(), best.getLongitude(), f(name));
            }
            default: return "";
        }
    }
}
