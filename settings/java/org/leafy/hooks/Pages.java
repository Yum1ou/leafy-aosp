package org.leafy.hooks;

import android.app.Activity;
import android.content.res.Configuration;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.view.View;
import android.widget.TextView;

/** Android's Settings: a search field like in Leafy, not a black pill with a line around it. */
final class Pages {
    private final Entry x;

    Pages(Entry x) { this.x = x; }

    static boolean glass() { return Prefs.number("glass.window_opacity", 1) < 1 && !Prefs.get("glass.ground").isEmpty(); }

    private final java.util.Map<Activity, String> worn = new java.util.WeakHashMap<>();
    private final java.util.Map<View, android.graphics.drawable.Drawable> under = new java.util.WeakHashMap<>();

    /** The blurred wallpaper behind it, as behind Leafy's own apps. */
    private void ground(Activity c) {
        if (!glass() || c.getWindow() == null || c.getWindow().isFloating()) return;
        boolean dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        // A bar one sees through still throws its shadow, and that is black.
        View bar = view(c, "app_bar");
        if (bar != null) {
            bar.setOutlineProvider(null);
            bar.setBackground(under.get(bar));
        }
        String now = Prefs.get("glass.ground") + Prefs.get("glass.window_opacity") + dark;
        if (now.equals(worn.get(c))) return;
        android.os.Bundle set = new android.os.Bundle();
        set.putString("glass.ground", Prefs.get("glass.ground"));
        if (!org.leafy.app.Look.ground(c, set)) return;
        worn.put(c, now);
        int over = c.getColor(dark ? android.R.color.system_surface_container_dark : android.R.color.system_surface_container_light) & 0xffffff;
        c.getWindow().setBackgroundDrawable(plate(c, over));
        // Lists run under the bar with the title: it is the same ground once more.
        if (bar != null) {
            android.graphics.drawable.Drawable same = plate(c, over);
            android.graphics.drawable.Drawable mine = new android.graphics.drawable.Drawable() {
                private final int[] at = new int[2];
                @Override public void draw(android.graphics.Canvas canvas) {
                    bar.getLocationInWindow(at);
                    View all = c.getWindow().getDecorView();
                    canvas.save();
                    canvas.clipRect(getBounds());
                    canvas.translate(-at[0], -at[1]);
                    same.setBounds(0, 0, all.getWidth(), all.getHeight());
                    same.draw(canvas);
                    canvas.restore();
                }
                @Override public void setAlpha(int a) {}
                @Override public void setColorFilter(android.graphics.ColorFilter f) {}
                @Override public int getOpacity() { return android.graphics.PixelFormat.OPAQUE; }
            };
            // The first page gives its bar a background of its own as soon as it is scrolled.
            if (under.put(bar, mine) == null) bar.getViewTreeObserver().addOnPreDrawListener(() -> {
                if (bar.getBackground() != under.get(bar)) bar.setBackground(under.get(bar));
                return true;
            });
            bar.setBackground(mine);
        }
    }

    private static android.graphics.drawable.Drawable plate(Activity c, int over) {
        return new android.graphics.drawable.LayerDrawable(new android.graphics.drawable.Drawable[] {
            org.leafy.app.Look.behind(c),
            new android.graphics.drawable.ColorDrawable(over | Math.round(255 * 0.96f * Prefs.number("glass.window_opacity", 1)) << 24)}) {
            // See-through it would be taken for a dialog.
            @Override public int getOpacity() { return android.graphics.PixelFormat.OPAQUE; }
        };
    }

    void install() throws Throwable {
        x.after(Entry.find(Activity.class, "onResume"), (self, a, r) -> ground((Activity) self));
        x.after(Entry.find(Activity.class, "onPostCreate", android.os.Bundle.class), (self, a, r) -> {
            Activity c = (Activity) self;
            ground(c);
            View bar = view(c, "search_action_bar");
            if (bar == null) return;
            boolean dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
            float dp = c.getResources().getDisplayMetrics().density;
            GradientDrawable fill = new GradientDrawable();
            fill.setColor(c.getColor(dark ? android.R.color.system_surface_container_high_dark : android.R.color.system_surface_container_high_light));
            fill.setCornerRadius(Prefs.on("shape.sharp") ? 0 : 26 * dp);
            int touch = c.getColor(dark ? android.R.color.system_on_surface_dark : android.R.color.system_on_surface_light);
            bar.setBackground(new RippleDrawable(ColorStateList.valueOf(touch & 0xffffff | 0x1e000000), fill, null));
            bar.setMinimumHeight(Math.round(52 * dp));
            // The card it lies in keeps its place and loses its look.
            if (bar.getParent() instanceof View card) {
                card.setBackground(null);
                card.setForeground(null);
            }
            if (view(c, "search_bar_title") instanceof TextView t) t.setTextSize(16);
        });
    }

    private static View view(Activity c, String name) {
        int id = c.getResources().getIdentifier(name, "id", c.getPackageName());
        return id == 0 ? null : c.findViewById(id);
    }
}
