package org.leafy.hooks;

import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Outline;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;

/** Android's question about a permission, drawn as Leafy's own cards and rows are. */
final class Asks {
    private final Context c;
    private final float dp;
    private final boolean dark;
    private String made = "";

    private Asks(Context c) {
        this.c = c;
        dp = c.getResources().getDisplayMetrics().density;
        dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    /** The card of such a question, or nothing when this is something else. */
    static View find(View decor) {
        Context c = decor.getContext();
        int id = c.getResources().getIdentifier("grant_dialog", "id", c.getPackageName());
        return id == 0 ? null : decor.findViewById(id);
    }

    static int ink(Context c, boolean dark) { return c.getColor(dark ? android.R.color.system_neutral1_100 : android.R.color.system_neutral1_900); }

    static Drawable card(Context c, float cover, float corner) {
        boolean dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        GradientDrawable g = new GradientDrawable();
        g.setColor(c.getColor(dark ? android.R.color.system_neutral1_900 : android.R.color.system_neutral1_50) & 0xffffff | Math.round(255 * cover) << 24);
        g.setCornerRadius(corner);
        float rim = Prefs.number("glass.rim", 0) * c.getResources().getDisplayMetrics().density;
        if (rim > 0) g.setStroke(Math.max(1, Math.round(rim)), Color.argb(dark ? 60 : 130, 255, 255, 255));
        return g;
    }

    static void dress(View card) {
        Asks a = new Asks(card.getContext());
        a.all((ViewGroup) card);
        // For the next permission the same window is filled again.
        card.addOnLayoutChangeListener((v, l, t, r, b, x0, y0, x1, y1) -> v.post(() -> a.all((ViewGroup) card)));
    }

    private void all(ViewGroup card) {
        List<Button> rows = new ArrayList<>();
        gather(card, rows);
        StringBuilder now = new StringBuilder();
        for (Button b : rows) now.append(b.getId()).append(b.getText()).append(';');
        TextView say = card.findViewById(id("permission_message"));
        if (say != null) now.append(say.getText());
        if (rows.isEmpty() || now.toString().equals(made)) return;
        made = now.toString();
        ImageView icon = card.findViewById(id("permission_icon"));
        if (icon != null) {
            GradientDrawable plate = new GradientDrawable();
            plate.setShape(GradientDrawable.OVAL);
            plate.setColor(c.getColor(dark ? android.R.color.system_accent1_700 : android.R.color.system_accent1_100));
            icon.setBackground(plate);
            icon.setImageTintList(ColorStateList.valueOf(c.getColor(dark ? android.R.color.system_accent1_100 : android.R.color.system_accent1_700)));
            int in = px(14);
            icon.setPadding(in, in, in, in);
            icon.setScaleType(ImageView.ScaleType.FIT_CENTER);
            ViewGroup.LayoutParams p = icon.getLayoutParams();
            p.width = p.height = px(56);
            icon.setLayoutParams(p);
        }
        if (say != null) {
            say.setTextSize(20);
            say.setTextColor(ink(c, dark));
            say.setGravity(Gravity.CENTER);
        }
        float round = Prefs.on("shape.sharp") ? 0 : px(24), small = Prefs.on("shape.sharp") ? 0 : px(6);
        for (int i = 0; i < rows.size(); i++) {
            Button b = rows.get(i);
            boolean first = i == 0 && rows.size() > 1;
            float up = i == 0 ? round : small, down = i == rows.size() - 1 ? round : small;
            GradientDrawable g = new GradientDrawable();
            g.setColor(first ? c.getColor(dark ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600) : ink(c, dark) & 0xffffff | (dark ? 0x1f : 0x14) << 24);
            g.setCornerRadii(new float[] {up, up, up, up, down, down, down, down});
            b.setBackground(new RippleDrawable(ColorStateList.valueOf(ink(c, dark) & 0xffffff | 0x30000000), g, null));
            b.setBackgroundTintList(null);
            b.setAllCaps(false);
            b.setTextSize(16);
            b.setTextColor(first ? c.getColor(dark ? android.R.color.system_accent1_800 : android.R.color.system_accent1_0) : ink(c, dark));
            b.setStateListAnimator(null);
            b.setElevation(0);
            b.setMinHeight(px(54));
            b.setMinimumHeight(px(54));
            if (b.getLayoutParams() instanceof LinearLayout.LayoutParams p) {
                p.topMargin = i == 0 ? 0 : px(3);
                p.bottomMargin = 0;
                b.setLayoutParams(p);
            }
        }
    }

    /** Which app is to open it: one sheet of glass, rows with room, two pills. */
    static void sheet(View decor, float cover, java.util.function.Function<Float, Drawable> blur) {
        ViewGroup panel = decor.findViewById(android.R.id.content);
        int id = decor.getResources().getIdentifier("contentPanel", "id", "android");
        View found = decor.findViewById(id);
        if (found instanceof ViewGroup g) panel = g;
        if (panel.getBackground() instanceof Sheet) return;
        Asks a = new Asks(decor.getContext());
        float corner = Prefs.on("shape.sharp") ? 0 : a.px(32);
        ViewGroup all = panel;
        Sheet s = new Sheet(all, blur.apply(corner), card(a.c, cover, corner), Math.round(corner));
        all.setBackground(s);
        all.setWillNotDraw(false);
        // Whole at once: closed by half it hides its last rows behind the buttons.
        try {
            Entry.find(all.getClass(), "setCollapsed", boolean.class).invoke(all, false);
        } catch (ReflectiveOperationException e) {
            // Then a pull opens it.
        }
        all.getViewTreeObserver().addOnPreDrawListener(() -> {
            a.bare(all);
            a.buttons(all);
            a.above(all);
            s.move();
            return true;
        });
    }

    /** One background for all parts, from the highest of them down. */
    private static final class Sheet extends android.graphics.drawable.LayerDrawable {
        private final ViewGroup all;
        private final int below;
        private int top = -1;

        Sheet(ViewGroup all, Drawable blur, Drawable tint, int below) {
            super(new Drawable[] {blur, tint});
            this.all = all;
            this.below = below;
        }

        void move() {
            int t = all.getHeight();
            for (int i = 0; i < all.getChildCount(); i++) {
                View v = all.getChildAt(i);
                if (v.getVisibility() == View.VISIBLE && v.getHeight() > 0) t = Math.min(t, Math.round(v.getY()));
            }
            if (t == top) return;
            top = t;
            // Its lower corners are under the edge of the screen.
            setLayerInset(0, 0, t, 0, -below);
            setLayerInset(1, 0, t, 0, -below);
            super.onBoundsChange(getBounds());
            invalidateSelf();
        }
    }

    private void bare(ViewGroup g) {
        for (int i = 0; i < g.getChildCount(); i++) {
            View v = g.getChildAt(i);
            if (v instanceof Button) continue;
            if (v.getClass() == View.class && v.getHeight() <= px(2)) {
                if (v.getAlpha() != 0) v.setAlpha(0);
                continue;
            }
            if (Glass.seen(v.getBackground()) && v.getWidth() >= g.getWidth() && !(g instanceof android.widget.AbsListView)) {
                int[] p = {v.getPaddingLeft(), v.getPaddingTop(), v.getPaddingRight(), v.getPaddingBottom()};
                v.setBackground(null);
                v.setPadding(p[0], p[1], p[2], p[3]);
            }
            if (g instanceof android.widget.AbsListView) {
                if (!(v.getBackground() instanceof android.graphics.drawable.InsetDrawable)) {
                    int[] had = {v.getPaddingTop(), v.getPaddingBottom()};
                    GradientDrawable on = new GradientDrawable(), all = new GradientDrawable();
                    float round = Prefs.on("shape.sharp") ? 0 : px(20);
                    on.setColor(ink(c, dark) & 0xffffff | 0x24000000);
                    on.setCornerRadius(round);
                    all.setColor(0xffffffff);
                    all.setCornerRadius(round);
                    android.graphics.drawable.StateListDrawable s = new android.graphics.drawable.StateListDrawable();
                    s.addState(new int[] {android.R.attr.state_activated}, on);
                    s.addState(new int[] {}, new android.graphics.drawable.ColorDrawable(0));
                    v.setBackground(new android.graphics.drawable.InsetDrawable(new RippleDrawable(ColorStateList.valueOf(ink(c, dark) & 0xffffff | 0x30000000), s, all), px(12), px(2), px(12), px(2)));
                    v.setPadding(px(20), had[0], px(20), had[1]);
                    ((android.widget.AbsListView) g).setSelector(new android.graphics.drawable.ColorDrawable(0));
                }
                // Android's rows begin at the very edge.
                if (v.getPaddingLeft() != px(20)) v.setPadding(px(20), v.getPaddingTop(), px(20), v.getPaddingBottom());
            } else if (v instanceof ViewGroup in) bare(in);
        }
    }

    /** The list ends where the buttons begin. */
    private void above(ViewGroup g) {
        android.widget.AbsListView list = g.findViewById(c.getResources().getIdentifier("resolver_list", "id", "android"));
        View bar = g.findViewById(c.getResources().getIdentifier("button_bar", "id", "android"));
        if (list == null) return;
        if (bar != null && bar.isShown() && bar.getHeight() > 0) {
            // Half open too, nothing shows between the buttons.
            int[] a = new int[2], b = new int[2];
            list.getLocationInWindow(a);
            bar.getLocationInWindow(b);
            android.graphics.Rect cut = new android.graphics.Rect(0, 0, list.getWidth(), Math.max(0, b[1] - a[1]));
            if (!cut.equals(list.getClipBounds())) list.setClipBounds(cut);
        }
    }

    private void buttons(ViewGroup g) {
        for (String n : new String[] {"button_once", "button_always"}) {
            Button b = g.findViewById(c.getResources().getIdentifier(n, "id", "android"));
            if (b == null || b.getBackground() instanceof RippleDrawable r && r.getNumberOfLayers() == 1 && r.getId(0) == 7) continue;
            boolean first = n.equals("button_always");
            GradientDrawable d = new GradientDrawable();
            int quiet = ink(c, dark) & 0xffffff | (dark ? 0x1f : 0x14) << 24;
            d.setColor(new ColorStateList(new int[][] {{-android.R.attr.state_enabled}, {}}, new int[] {quiet, first ? c.getColor(dark ? android.R.color.system_accent1_200 : android.R.color.system_accent1_600) : quiet}));
            d.setCornerRadius(Prefs.on("shape.sharp") ? 0 : px(24));
            RippleDrawable r = new RippleDrawable(ColorStateList.valueOf(ink(c, dark) & 0xffffff | 0x30000000), d, null);
            r.setId(0, 7);
            b.setBackground(r);
            b.setBackgroundTintList(null);
            b.setAllCaps(false);
            b.setTextSize(15);
            int on = first ? c.getColor(dark ? android.R.color.system_accent1_800 : android.R.color.system_accent1_0) : ink(c, dark);
            b.setTextColor(new ColorStateList(new int[][] {{-android.R.attr.state_enabled}, {}}, new int[] {ink(c, dark) & 0xffffff | 0x80000000, on}));
            b.setPadding(px(24), 0, px(24), 0);
            b.setMinHeight(px(48));
            b.setMinimumHeight(px(48));
            if (b.getLayoutParams() instanceof LinearLayout.LayoutParams p) {
                p.setMarginStart(px(6));
                p.setMarginEnd(first ? px(10) : 0);
                p.topMargin = p.bottomMargin = px(6);
                p.height = px(48);
                b.setLayoutParams(p);
            }
        }
    }

    private void gather(ViewGroup g, List<Button> out) {
        for (int i = 0; i < g.getChildCount(); i++) {
            View v = g.getChildAt(i);
            if (v.getVisibility() != View.VISIBLE) continue;
            if (v instanceof Button b && !(v instanceof android.widget.CompoundButton)) out.add(b);
            else if (v instanceof ViewGroup in) gather(in, out);
        }
    }

    private int id(String name) { return c.getResources().getIdentifier(name, "id", c.getPackageName()); }
    private int px(float v) { return Math.round(v * dp); }
}
