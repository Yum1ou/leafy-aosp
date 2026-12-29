package org.leafy.app;

import android.content.Context;
import android.content.res.Configuration;
import android.os.Bundle;
import android.net.Uri;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

/** Hands the system's colours and the Leafy settings to an app, as LeafyUI's own config file. */
public final class Look {
    /** Settings of LeafyAOSP that LeafyUI's apps know, and what they are called there. */
    private static final String[][] KEYS = {
        {"theme", "radius", "shape.radius", "28"},
        {"theme", "smoothing", "shape.smoothing", "0.8"},
        {"theme", "sharp", "shape.sharp", "false"},
        {"theme", "vividness", "color.vividness", "1"},
        {"theme", "bg_saturation", "color.background", "1"},
        {"theme", "bg_lightness", "color.lightness", "1"},
        {"theme", "amoled", "color.amoled", "false"},
        {"theme", "palette", "color.palette", ""},
        {"theme", "scheme", "color.style", "expressive"},
        {"theme", "motion_speed", "anim.speed", "1"},
        {"theme", "smooth_typing", "anim.typing", "true"},
        {"theme", "panel_open", "anim.panel", "slide"},
        {"theme", "animations", "anim.enabled", "true"},
        {"theme", "motion", "anim.motion", "spring"},
        {"theme", "motion_curve", "anim.curve", "0.12 0.38 0.68 0.92 1.06 1.08 1.04 1.01"},
        {"theme", "home_icon", "home.icon", "1"},
        {"theme", "icon_color", "home.icon_color", "accent"},
        {"theme", "plate_color", "home.plate_color", "container"},
        {"theme", "home_dock", "home.dock", "1"},
        {"theme", "home_cols", "home.cols", "4"},
        {"theme", "home_rows", "home.rows", "0"},
        {"theme", "home_labels", "home.labels", "true"},
        {"theme", "home_locked", "home.locked", "false"},
        {"theme", "widget_bg", "home.widgets", "glass"},
        {"theme", "drawer_icon", "home.drawer_icon", "1"},
        {"theme", "drawer_cols", "home.drawer_cols", "0"},
        {"theme", "drawer_labels", "home.drawer_labels", "true"},
        {"theme", "drawer_fill", "home.drawer_fill", "0.6"},
        {"theme", "drawer_style", "home.drawer_style", "categories"},
        {"theme", "drawer_search", "home.drawer_search", "top"},
        {"glass", "opacity", "glass.window_opacity", "0.72"},
        {"glass", "border", "glass.rim", "0"},
        {"glass", "refraction", "glass.refraction", "0"},
        {"glass", "dispersion", "glass.dispersion", "0"},
        {"glass", "thickness", "glass.thickness", "14"},
        {"glass", "noise", "glass.noise", "0.03"},
    };

    static Bundle settings(Context c) {
        try {
            Bundle b = c.getContentResolver().call(Uri.parse("content://org.leafy.settings"), "all", null, null);
            if (b != null) return b;
        } catch (RuntimeException e) {
            // LeafyAOSP is not installed: the app looks after itself.
        }
        return Bundle.EMPTY;
    }

    /** Fetches the picture that lies behind the app; false when Android is to blur by itself. */
    public static boolean ground(Context c, Bundle set) {
        boolean clear = set.getString("glass.lens", "glow").equals("clear") && !set.getString("glass.refraction", "0").matches("0(\\.0*)?");
        ground(c, clear ? set.getString("glass.ground", "") : "", "ground-clear");
        return ground(c, set.getString("glass.ground", ""), "ground");
    }

    private static boolean ground(Context c, String want, String name) {
        File f = new File(c.getCacheDir(), name + ".png"), mark = new File(c.getCacheDir(), name + ".txt");
        try {
            if (want.isEmpty()) { f.delete(); mark.delete(); return false; }
            if (f.exists() && mark.exists() && java.nio.file.Files.readString(mark.toPath()).equals(want)) return true;
            File part = new File(c.getCacheDir(), name + ".new");
            try (java.io.InputStream in = c.getContentResolver().openInputStream(Uri.parse("content://org.leafy.settings/" + name)); FileOutputStream out = new FileOutputStream(part)) { in.transferTo(out); }
            part.renameTo(f);
            java.nio.file.Files.writeString(mark.toPath(), want);
            return true;
        } catch (java.io.IOException | RuntimeException e) {
            android.util.Log.w("leafy", "ground: " + e);
            f.delete();
            return false;
        }
    }

    /** The picture of {@link #ground} as a window's own ground. */
    public static android.graphics.drawable.Drawable behind(Context c) {
        android.graphics.drawable.BitmapDrawable d = new android.graphics.drawable.BitmapDrawable(c.getResources(), new File(c.getCacheDir(), "ground.png").getPath());
        d.setGravity(android.view.Gravity.FILL);
        return d;
    }

    /** True when the file changed. */
    static boolean write(Context c, Bundle set, File file) {
        boolean dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        int seed = c.getColor(android.R.color.system_accent1_500);
        StringBuilder s = new StringBuilder("[theme]\n");
        String icons = set.getString("look.icons", "full");
        boolean drawn = icons.equals("stroke") || icons.equals("solid");
        s.append("dynamic = false\nui_scale = 1\nlanguage = auto\nicon_style = ").append(drawn ? "phosphor" : "material");
        s.append("\nicon_weight = ").append(icons.equals("line") || icons.equals("stroke") ? "bold" : "fill");
        s.append("\nicon_dots = ").append(icons.equals("dots")).append('\n');
        s.append("mode = ").append(dark ? "dark" : "light").append('\n');
        s.append(String.format("seed = \"%s\"\n", set.getString("color.seed", String.format("#%06x", seed & 0xffffff))));
        String section = "theme";
        for (String[] k : KEYS) {
            if (!k[0].equals(section)) s.append("\n[").append(section = k[0]).append("]\n");
            // The home screen and the quick settings are panels, not windows of apps.
            String v = k[1].equals("opacity") && c.getPackageName().matches("org\\.leafy\\.home|com\\.android\\.systemui") ? set.getString("glass.panel_opacity", "0.4") : set.getString(k[2], k[3]);
            boolean plain = v.matches("-?[0-9.]+|true|false|[a-z_]+");
            s.append(k[1]).append(" = ").append(plain ? v : "\"" + v.replaceAll("[\"\\\\\n]", "") + "\"").append('\n');
        }
        byte[] now = s.toString().getBytes(StandardCharsets.UTF_8);
        try {
            if (file.exists() && java.util.Arrays.equals(java.nio.file.Files.readAllBytes(file.toPath()), now)) return false;
            file.getParentFile().mkdirs();
            File part = new File(file.getPath() + ".new");
            try (FileOutputStream out = new FileOutputStream(part)) { out.write(now); }
            return part.renameTo(file);
        } catch (java.io.IOException e) {
            android.util.Log.w("leafy", e);
            return false;
        }
    }

    /** One emoji as a PNG, drawn by the system. */
    static byte[] emoji(String s) {
        android.graphics.Paint p = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        if (!p.hasGlyph(s)) return null;
        p.setTextSize(104);
        android.graphics.Paint.FontMetrics m = p.getFontMetrics();
        android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(136, 128, android.graphics.Bitmap.Config.ARGB_8888);
        new android.graphics.Canvas(b).drawText(s, (136 - p.measureText(s)) / 2, (128 - m.ascent - m.descent) / 2, p);
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        b.compress(android.graphics.Bitmap.CompressFormat.PNG, 0, out);
        b.recycle();
        return out.toByteArray();
    }

    public static android.graphics.Path shape(String name, float d) {
        android.graphics.Path p = new android.graphics.Path();
        float r = d / 2;
        switch (name) {
            case "square" -> p.addRoundRect(0, 0, d, d, d * .1f, d * .1f, android.graphics.Path.Direction.CW);
            case "rounded" -> p.addRoundRect(0, 0, d, d, d * .26f, d * .26f, android.graphics.Path.Direction.CW);
            case "leaf" -> p.addRoundRect(0, 0, d, d, new float[] {r, r, d * .16f, d * .16f, r, r, d * .16f, d * .16f}, android.graphics.Path.Direction.CW);
            case "drop" -> p.addRoundRect(0, 0, d, d, new float[] {r, r, r, r, d * .14f, d * .14f, r, r}, android.graphics.Path.Direction.CW);
            case "heart" -> {
                p.moveTo(r, d * .97f);
                p.cubicTo(-d * .3f, d * .55f, d * .08f, -d * .16f, r, d * .16f);
                p.cubicTo(d * .92f, -d * .16f, d * 1.3f, d * .55f, r, d * .97f);
                p.close();
            }
            case "squircle", "flower", "sun", "clover", "hexagon", "burst" -> {
                for (int i = 0; i < 180; i++) {
                    double a = Math.PI * i / 90, c = Math.cos(a), s = Math.sin(a);
                    double k = switch (name) {
                        case "flower" -> .93 + .07 * Math.cos(8 * a);
                        case "sun" -> .955 + .045 * Math.cos(16 * a);
                        case "burst" -> .92 + .08 * (2 / Math.PI) * Math.asin(Math.cos(12 * a));
                        case "clover" -> .87 + .13 * Math.cos(4 * (a - Math.PI / 4));
                        // Six sides, their corners rounded.
                        case "hexagon" -> .955 + .045 * Math.cos(6 * (a - Math.PI / 2));
                        default -> 1 / Math.pow(Math.pow(Math.abs(c), 4.5) + Math.pow(Math.abs(s), 4.5), 1 / 4.5);
                    };
                    float x = (float) (r + r * k * c), y = (float) (r + r * k * s);
                    if (i == 0) p.moveTo(x, y); else p.lineTo(x, y);
                }
                p.close();
            }
            default -> p.addCircle(r, r, r, android.graphics.Path.Direction.CW);
        }
        return p;
    }

    private Look() {}
}
