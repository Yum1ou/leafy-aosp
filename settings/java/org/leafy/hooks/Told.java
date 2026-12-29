package org.leafy.hooks;

import android.content.AttributionSource;
import android.os.Binder;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * What the chosen apps hear when they ask the phone about cables, developer
 * options and helpers: the answer of a phone where nobody touched any of it.
 * The things themselves work as they did.
 */
final class Told {
    private final Entry x;

    Told(Entry x) { this.x = x; }

    private static boolean one(String list, String app) {
        String all = Prefs.get(list);
        return !all.isEmpty() && app != null && Arrays.asList(all.split("[ ,]+")).contains(app);
    }

    /** The list a question belongs to, and the answer. */
    private static String[] of(String name) {
        return switch (name) {
            case "adb_enabled" -> new String[] {"fake.adb", "0"};
            case "adb_wifi_enabled" -> new String[] {"fake.adb_wifi", "0"};
            case "development_settings_enabled" -> new String[] {"fake.dev", "0"};
            case "package_verifier_enable", "package_verifier_user_consent" -> new String[] {"fake.verifier", "1"};
            case "verifier_verify_adb_installs" -> new String[] {"fake.verifier_usb", "1"};
            case "accessibility_enabled", "enabled_accessibility_services" -> new String[] {"fake.access", null};
            default -> null;
        };
    }

    void install(ClassLoader cl) throws Throwable {
        x.around(Entry.find(Class.forName("android.content.ContentProvider$Transport"), "call", AttributionSource.class, String.class, String.class, String.class, Bundle.class), k -> {
            if (!"settings".equals(k.getArg(1)) || !(k.getArg(3) instanceof String name) || !(k.getArg(2) instanceof String how) || !how.startsWith("GET_") || Binder.getCallingUid() % 100000 < 10000) return k.proceed();
            String[] say = of(name);
            String app = say == null ? null : ((AttributionSource) k.getArg(0)).getPackageName();
            if (say == null || !one(say[0], app)) return k.proceed();
            // Asked for real first: Android checks who is asking.
            Bundle real = (Bundle) k.proceed();
            String value = say[1];
            if (value == null) {
                // Its own helper it may know of.
                String on = name.equals("accessibility_enabled") ? "" : real == null ? "" : real.getString("value", "");
                List<String> own = new ArrayList<>();
                for (String s : on.split(":")) if (s.startsWith(app + "/")) own.add(s);
                value = name.equals("accessibility_enabled") ? "0" : String.join(":", own);
            }
            Bundle b = new Bundle();
            b.putString("value", value);
            return b;
        });
        // What was copied is only for the one it is pasted into; the keyboard pastes it there by itself.
        x.part("told of the clipboard", () -> {
            for (var m : cl.loadClass("com.android.server.clipboard.ClipboardService").getDeclaredMethods())
                if (m.getName().equals("clipboardAccessAllowed")) x.around(m, k -> Integer.valueOf(29).equals(k.getArg(0)) && one("fake.clip", (String) k.getArg(1)) ? false : k.proceed());
        });
        x.part("told of helpers", () -> x.around(Entry.find(cl.loadClass("com.android.server.accessibility.AccessibilityManagerService"), "getEnabledAccessibilityServiceList"), k -> {
            Object r = k.proceed();
            int uid = Binder.getCallingUid();
            if (Prefs.get("fake.access").isEmpty() || uid % 100000 < 10000 || !(r instanceof List<?> all)) return r;
            String app = null;
            long id = Binder.clearCallingIdentity();
            try {
                String[] names = Prefs.context.getPackageManager().getPackagesForUid(uid);
                if (names != null) for (String n : names) if (one("fake.access", n)) app = n;
            } finally { Binder.restoreCallingIdentity(id); }
            if (app == null) return r;
            List<Object> own = new ArrayList<>();
            for (Object s : all) if (((android.accessibilityservice.AccessibilityServiceInfo) s).getId().startsWith(app + "/")) own.add(s);
            return own;
        }));
    }
}
