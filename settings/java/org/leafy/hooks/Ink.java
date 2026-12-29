package org.leafy.hooks;

import android.R.color;
import android.app.WallpaperColors;
import android.content.Context;
import android.graphics.Bitmap;
import java.util.List;

/** The colours of a card: the wallpaper's on glass; without glass a player takes those of the
 *  cover, as Android's own does. */
record Ink(int ink, int soft, int tint, int onTint, int second, int onSecond, int plate) {
    private static Bitmap of;
    private static boolean at;
    private static Ink made;

    static Ink of(Context c, boolean night, Bitmap cover) {
        if (cover != null && !Notes.glassy()) {
            if (cover == of && night == at) { if (made != null) return made; }
            else {
                of = cover;
                at = night;
                try {
                    made = from(c.getClassLoader(), cover, night);
                } catch (ReflectiveOperationException | RuntimeException e) {
                    android.util.Log.w(Entry.TAG, "a cover's colours", e);
                    made = null;
                }
                if (made != null) return made;
            }
        }
        return new Ink(c.getColor(night ? color.system_neutral1_100 : color.system_neutral1_900), c.getColor(night ? color.system_neutral2_200 : color.system_neutral2_700),
            c.getColor(night ? color.system_accent1_200 : color.system_accent1_600), c.getColor(night ? color.system_accent1_800 : color.system_accent1_0),
            c.getColor(night ? color.system_accent2_700 : color.system_accent2_100), c.getColor(night ? color.system_accent2_100 : color.system_accent2_900),
            c.getColor(night ? color.system_neutral1_900 : color.system_neutral1_50));
    }

    /** SystemUI's own maker of palettes, in the style it has for covers. */
    private static Ink from(ClassLoader cl, Bitmap cover, boolean night) throws ReflectiveOperationException {
        Class<?> scheme = cl.loadClass("com.android.systemui.monet.ColorScheme"), tones = cl.loadClass("com.android.systemui.monet.TonalPalette");
        // android.content.theming.ThemeStyle, which has no names at run time.
        final int content = 6;
        var make = scheme.getDeclaredConstructor(WallpaperColors.class, boolean.class, int.class);
        make.setAccessible(true);
        Object s = make.newInstance(WallpaperColors.fromBitmap(cover), night, content);
        List<?> keys = (List<?>) Entry.field(tones, "SHADE_KEYS").get(null);
        java.lang.reflect.Field all = Entry.field(tones, "allShades");
        interface Pick { int of(String palette, int shade) throws ReflectiveOperationException; }
        Pick p = (palette, shade) -> (Integer) ((List<?>) all.get(Entry.field(scheme, palette).get(s))).get(keys.indexOf(shade)) | 0xff000000;
        return night
            ? new Ink(p.of("mNeutral1", 100), p.of("mNeutral2", 200), p.of("mAccent1", 200), p.of("mAccent1", 800), p.of("mAccent2", 700), p.of("mAccent2", 100), p.of("mAccent2", 800))
            : new Ink(p.of("mNeutral1", 900), p.of("mNeutral2", 700), p.of("mAccent1", 600), p.of("mAccent1", 0), p.of("mAccent2", 200), p.of("mAccent2", 900), p.of("mAccent2", 100));
    }
}
