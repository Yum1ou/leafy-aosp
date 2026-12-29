package org.leafy.hooks;

import android.content.om.FabricatedOverlay;
import android.os.Bundle;
import android.util.TypedValue;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Android's palette made the way Leafy makes its own (leafy-core/color.rs),
 * out of the same colour of the wallpaper: one system, one set of colours.
 */
final class Hues {
    private static final double[] ALL = {0, 21, 51, 121, 151, 191, 271, 321, 360};

    private final Entry x;
    private final ClassLoader cl;
    private Class<?> palette, hct;
    private Method make, tone;
    private volatile Object controller;
    /** What the palette of the call now running is made from; 0: not in it. */
    private final ThreadLocal<Integer> seed = new ThreadLocal<>();
    private String made;

    Hues(Entry x, ClassLoader cl) { this.x = x; this.cl = cl; }

    void install() throws Throwable {
        String m = "com.google.ux.material.libmonet.";
        palette = cl.loadClass(m + "palettes.TonalPalette");
        hct = cl.loadClass(m + "hct.Hct");
        make = Entry.find(palette, "fromHueAndChroma", double.class, double.class);
        tone = Entry.find(palette, "tone", int.class);
        Class<?> c = cl.loadClass("com.android.systemui.theme.ThemeOverlayController"), scheme = cl.loadClass("com.android.systemui.monet.ColorScheme");
        Constructor<?> shades = cl.loadClass("com.android.systemui.monet.TonalPalette").getDeclaredConstructor(palette);
        shades.setAccessible(true);
        for (Constructor<?> k : c.getDeclaredConstructors()) x.after(k, (self, a, r) -> controller = self);
        x.around(Entry.find(c, "createOverlays", int.class), k -> {
            int s = (int) k.getArg(0) | 0xff000000;
            seed.set(s);
            made = wish();
            tell(s);
            try {
                return k.proceed();
            } finally {
                seed.remove();
            }
        });
        for (Constructor<?> k : scheme.getDeclaredConstructors()) x.after(k, (self, a, r) -> {
            Integer s = seed.get();
            if (s == null) return;
            Object[] p = palettes(s);
            Object d = Entry.field(scheme, "mMaterialScheme").get(self);
            String[] there = {"primaryPalette", "secondaryPalette", "tertiaryPalette", "neutralPalette", "neutralVariantPalette"}, here = {"mAccent1", "mAccent2", "mAccent3", "mNeutral1", "mNeutral2"};
            for (int i = 0; i < 5; i++) {
                Entry.field(d.getClass(), there[i]).set(d, p[i]);
                Entry.field(scheme, here[i]).set(self, shades.newInstance(p[i]));
            }
        });
        x.after(Entry.find(c, "assignColorsToOverlay", FabricatedOverlay.class, List.class), (self, a, r) -> {
            Integer s = seed.get();
            if (s == null) return;
            // Who asks Android for more contrast gets Android's.
            Object d = Entry.field(scheme, "mMaterialScheme").get(Entry.field(c, "mDarkColorScheme").get(self));
            if (Entry.field(d.getClass(), "contrastLevel").getDouble(d) != 0) return;
            java.util.Set<String> names = new java.util.HashSet<>();
            for (Object o : (List<?>) a[1]) names.add((String) Entry.field(o.getClass(), "first").get(o));
            for (boolean light : new boolean[] {false, true}) for (var e : roles(s, light).entrySet()) {
                if (!names.contains(e.getKey())) continue;
                ((FabricatedOverlay) a[0]).setResourceValue("android:color/system_" + e.getKey() + (light ? "_light" : "_dark"), TypedValue.TYPE_INT_COLOR_ARGB8, e.getValue(), null);
            }
        });
        Prefs.onChange(() -> {
            if (controller == null || made != null && made.equals(wish())) return;
            made = wish();
            x.quiet(() -> Entry.find(c, "reevaluateSystemTheme", boolean.class).invoke(controller, true));
        });
    }

    private static String wish() {
        return Prefs.get("color.style") + number("color.vividness") + number("color.background") + number("color.lightness") + Prefs.on("color.amoled");
    }

    private static float number(String k) { return Math.max(0, Math.min(2, Prefs.number(k, 1))); }

    /** Leafy's apps start from the same colour. */
    private void tell(int s) {
        String v = String.format("#%06x", s & 0xffffff);
        if (Prefs.context == null || v.equals(Prefs.get("color.seed"))) return;
        new Thread(() -> x.quiet(() -> Prefs.context.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "seed", v, Bundle.EMPTY))).start();
    }

    private double turned(double h, double[] from, double... turns) {
        for (int i = 0; i + 1 < from.length; i++) if (h >= from[i] && h < from[i + 1]) return h + turns[i];
        return h + turns[0];
    }

    /** Primary, secondary, tertiary, neutral, neutral variant. */
    private Object[] palettes(int s) throws Exception {
        Constructor<?> of = hct.getDeclaredConstructor(int.class);
        of.setAccessible(true);
        double h = Entry.field(hct, "hue").getDouble(of.newInstance(s));
        double[][] p = switch (Prefs.get("color.style")) {
            case "neutral" -> new double[][] {{h, 12}, {h, 8}, {h, 16}, {h, 2}, {h, 2}};
            case "vibrant" -> {
                double b = turned(h, new double[] {0, 38, 105, 140, 333, 360}, -14, 10, -14, 10, -14);
                double t = turned(h, new double[] {0, 38, 71, 105, 140, 161, 253, 333, 360}, -72, 35, 24, -24, 62, 50, 62, -72);
                yield new double[][] {{h, 74}, {b, 56}, {t, 56}, {b, 40}, {b, 36}};
            }
            case "fruit_salad" -> new double[][] {{h - 50, 48}, {h - 50, 36}, {h, 36}, {h, 10}, {h, 16}};
            case "rainbow" -> new double[][] {{h, 48}, {h, 16}, {h + 60, 24}, {h, 0}, {h, 0}};
            case "monochrome" -> new double[][] {{h, 0}, {h, 0}, {h, 0}, {h, 0}, {h, 0}};
            case "tonal_spot" -> new double[][] {{h, 36}, {h, 16}, {h + 60, 24}, {h, 6}, {h, 8}};
            default -> {
                double b = turned(h, ALL, 45, 95, 45, 20, 45, 90, 45, 45, 45), t = turned(h, ALL, 120, 120, 20, 45, 20, 15, 20, 120, 120);
                double n = turned(h, new double[] {0, 71, 124, 253, 278, 300, 360}, 10, 0, 10, 0, 10, 0);
                yield new double[][] {{h, 48}, {b, 32}, {t, 48}, {n, 26}, {n, 28}};
            }
        };
        Object[] out = new Object[5];
        for (int i = 0; i < 5; i++) out[i] = make.invoke(null, ((p[i][0] % 360) + 360) % 360, p[i][1] * number(i < 3 ? "color.vividness" : "color.background"));
        return out;
    }

    private int at(Object p, double t) throws Exception { return (int) tone.invoke(p, (int) Math.round(Math.max(0, Math.min(100, t)))); }

    /** The lightest tone that still holds the palette's colour. */
    private double vivid(Object p) throws Exception {
        Constructor<?> of = hct.getDeclaredConstructor(int.class);
        of.setAccessible(true);
        double best = 80, most = 0;
        for (int t = 90; t >= 30; t -= 3) {
            double c = Entry.field(hct, "chroma").getDouble(of.newInstance(at(p, t)));
            if (c > most + 1) { best = t; most = c; }
        }
        return best;
    }

    private double ground(double t, boolean light) {
        float k = number("color.lightness");
        if (light) return 100 - (100 - t) * k;
        return Prefs.on("color.amoled") ? Math.max(0, t - 6) * k : Math.min(36, t * k);
    }

    private Map<String, Integer> roles(int s, boolean light) throws Exception {
        Object[] p = palettes(s);
        String style = Prefs.get("color.style");
        boolean lively = !style.matches("neutral|fruit_salad|rainbow|monochrome|tonal_spot");
        Map<String, Integer> m = new LinkedHashMap<>();
        String[] names = {"primary", "secondary", "tertiary"};
        for (int i = 0; i < 3; i++) {
            double a = light ? 40 : 80, on = light ? 100 : 20;
            if (lively) {
                a = light ? Math.max(35, Math.min(48, vivid(p[i]))) : Math.max(62, Math.min(90, vivid(p[i])));
                on = a < 50 ? 100 : 8;
            }
            m.put(names[i], at(p[i], a));
            m.put("on_" + names[i], at(p[i], on));
            m.put(names[i] + "_container", at(p[i], light ? 90 : 30));
            m.put("on_" + names[i] + "_container", at(p[i], light ? 10 : 90));
        }
        double[] g = light ? new double[] {100, 96, 94, 92, 90} : lively ? new double[] {4, 14, 17, 23, 28} : new double[] {4, 10, 12, 17, 22};
        String[] rows = {"surface_container_lowest", "surface_container_low", "surface_container", "surface_container_high", "surface_container_highest"};
        for (int i = 0; i < 5; i++) m.put(rows[i], at(p[3], ground(g[i], light)));
        m.put("surface", at(p[3], ground(light ? 98 : 6, light)));
        m.put("background", m.get("surface"));
        m.put("surface_dim", at(p[3], ground(light ? 87 : 6, light)));
        m.put("surface_bright", at(p[3], ground(light ? 98 : 24, light)));
        m.put("on_surface", at(p[4], light ? 10 : 90));
        m.put("on_background", m.get("on_surface"));
        m.put("surface_variant", at(p[4], light ? 90 : 30));
        m.put("on_surface_variant", at(p[4], light ? 30 : 80));
        m.put("outline", at(p[4], light ? 50 : 60));
        m.put("outline_variant", at(p[4], light ? 80 : 30));
        m.put("inverse_surface", at(p[3], light ? 20 : 90));
        m.put("inverse_on_surface", at(p[3], light ? 95 : 20));
        m.put("inverse_primary", at(p[0], light ? 80 : 40));
        return m;
    }
}
