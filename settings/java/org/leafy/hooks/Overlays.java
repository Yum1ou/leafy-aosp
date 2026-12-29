package org.leafy.hooks;

import android.content.Context;
import android.content.om.FabricatedOverlay;
import android.content.om.OverlayManager;
import android.content.res.Configuration;
import android.util.TypedValue;
import java.lang.reflect.Method;

/**
 * Colours, corners and the shape of icons in what is not ours: Android's own
 * way of a theme, made by its interface. Gone with a restart if we are.
 */
final class Overlays {
    private static final String[] HUES = {"blue", "blue_variant", "cyan", "green", "grey", "orange", "pink", "purple", "red", "yellow"};

    static final String DOZE = "com.android.systemui/com.android.systemui.doze.DozeService";

    private final Entry x;
    private String made = "";

    Overlays(Entry x) { this.x = x; }

    void refresh(Context c) {
        boolean dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        int plate = c.getColor(dark ? android.R.color.system_accent1_700 : android.R.color.system_accent1_100);
        int sign = c.getColor(dark ? android.R.color.system_accent1_100 : android.R.color.system_accent1_700);
        boolean sharp = Prefs.on("shape.sharp"), one = !Prefs.get("look.settings_icons").equals("colour");
        float corner = sharp ? 0 : Prefs.number("shape.radius", 28);
        String shape = Prefs.get("home.shape"), now = plate + " " + sign + " " + one + " " + corner + " " + shape + " " + Prefs.get("aod.on") + " " + Prefs.on("lock.hold") + " " + Pages.glass() + dark;
        int row = c.getColor(dark ? android.R.color.system_surface_container_low_dark : android.R.color.system_surface_container_low_light) & 0xffffff;
        if (now.equals(made) || shape.isEmpty()) return;
        made = now;
        new Thread(() -> x.quiet(() -> {
            FabricatedOverlay system = new FabricatedOverlay("LeafySystem", "android");
            system.setResourceValue("android:string/config_icon_mask", TypedValue.TYPE_STRING, mask(shape), null);
            for (String d : new String[] {"config_dialogCornerRadius", "config_bottomDialogCornerRadius"}) system.setResourceValue("android:dimen/" + d, corner, TypedValue.COMPLEX_UNIT_DIP, null);
            put(c, system, true);
            FabricatedOverlay shots = new FabricatedOverlay("LeafyShots", "com.android.systemui");
            for (String k : new String[] {"config_screenshotEditor", "config_preferredScreenshotEditor"}) shots.setResourceValue("com.android.systemui:string/" + k, TypedValue.TYPE_STRING, "org.leafy.gallery/org.leafy.app.MainActivity", null);
            put(c, shots, c.getPackageManager().getLaunchIntentForPackage("org.leafy.gallery") != null);
            FabricatedOverlay hold = new FabricatedOverlay("LeafyHold", "com.android.systemui");
            hold.setResourceValue("com.android.systemui:bool/long_press_keyguard_customize_lockscreen_enabled", TypedValue.TYPE_INT_BOOLEAN, 1, null);
            put(c, hold, Prefs.on("lock.hold"));
            // For phones whose makers left the always-on display out.
            String[] doze = {""};
            x.quiet(() -> doze[0] = c.getResources().getString(c.getResources().getIdentifier("config_dozeComponent", "string", "android")));
            FabricatedOverlay always = new FabricatedOverlay("LeafyAlways", "android");
            always.setResourceValue("android:bool/config_dozeAlwaysOnDisplayAvailable", TypedValue.TYPE_INT_BOOLEAN, 1, null);
            if (doze[0].isEmpty() || doze[0].equals(DOZE)) always.setResourceValue("android:string/config_dozeComponent", TypedValue.TYPE_STRING, DOZE, null);
            put(c, always, Prefs.get("aod.on").equals("on"));
            FabricatedOverlay pages = new FabricatedOverlay("LeafySettings", "com.android.settings");
            for (String h : HUES) {
                pages.setResourceValue("com.android.settings:color/homepage_" + h + "_bg", TypedValue.TYPE_INT_COLOR_ARGB8, plate, null);
                pages.setResourceValue("com.android.settings:color/homepage_" + h + "_fg", TypedValue.TYPE_INT_COLOR_ARGB8, sign, null);
            }
            put(c, pages, one);
            // The ground is drawn by the window itself, see Pages; rows let it through.
            FabricatedOverlay clear = new FabricatedOverlay("LeafyPages", "com.android.settings");
            for (String p : new String[] {"settingslib_materialColor", "materialColor"}) {
                clear.setResourceValue("com.android.settings:color/" + p + "SurfaceContainer", TypedValue.TYPE_INT_COLOR_ARGB8, row, null);
                clear.setResourceValue("com.android.settings:color/" + p + "SurfaceBright", TypedValue.TYPE_INT_COLOR_ARGB8, row | 0x8c000000, null);
            }
            put(c, clear, Pages.glass());
        }), "leafy-overlays").start();
    }

    /** One transaction each: one Android does not know must not take the other along. */
    private void put(Context c, FabricatedOverlay o, boolean on) {
        x.quiet(() -> {
            Class<?> k = Class.forName("android.content.om.OverlayManagerTransaction$Builder");
            var make = k.getDeclaredConstructor();
            make.setAccessible(true);
            Object b = make.newInstance();
            Entry.find(FabricatedOverlay.class, "setOwningPackage", String.class).invoke(o, c.getPackageName());
            Entry.find(k, "registerFabricatedOverlay").invoke(b, o);
            Entry.find(k, "setEnabled", android.content.om.OverlayIdentifier.class, boolean.class, int.class).invoke(b, o.getIdentifier(), on, android.os.Process.myUid() / 100000);
            OverlayManager m = c.getSystemService(OverlayManager.class);
            Method commit = null;
            for (Method n : OverlayManager.class.getDeclaredMethods()) if (n.getName().equals("commit")) commit = n;
            commit.setAccessible(true);
            Method build = Entry.find(k, "build");
            commit.invoke(m, build.invoke(b));
        });
    }

    /** The shape of the home screen's icons as Android writes it, on a field of 100. */
    private static String mask(String shape) {
        if (shape.equals("circle")) return "M50,0A50,50,0,1,1,50,100A50,50,0,1,1,50,0";
        android.graphics.PathMeasure m = new android.graphics.PathMeasure(org.leafy.app.Look.shape(shape, 100), true);
        StringBuilder s = new StringBuilder();
        float[] at = new float[2];
        for (int i = 0; i < 200; i++) {
            m.getPosTan(m.getLength() * i / 200, at, null);
            s.append(i == 0 ? 'M' : 'L').append(String.format(java.util.Locale.ROOT, "%.2f,%.2f", at[0], at[1]));
        }
        return s.append('Z').toString();
    }
}
