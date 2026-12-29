package org.leafy.hooks;

import android.app.Activity;
import android.app.Dialog;
import android.content.res.Resources;
import android.graphics.drawable.Drawable;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;

/**
 * The system's own questions on glass: what lies behind the window is blurred
 * and its background covers only as much as the setting says.
 */
final class Glass {
    /** Volume and the power menu have their own. */
    private static final String[] NOT = {"VolumeDialog", "Screenshot", "ScreenRecord", "InputMethod"};

    private final Entry x;

    Glass(Entry x) { this.x = x; }

    void install() {
        x.part("glass of dialogs", () -> x.after(Entry.find(Dialog.class, "show"), (self, a, r) -> put(((Dialog) self).getWindow(), self.getClass().getName())));
        x.part("glass of questions", () -> x.after(Entry.find(Activity.class, "onPostResume"), (self, a, r) -> {
            Window w = ((Activity) self).getWindow();
            if (w.isFloating() || w.getAttributes().format == android.graphics.PixelFormat.TRANSLUCENT || translucent(w)) put(w, self.getClass().getName());
        }));
    }

    /** The little words at the bottom of the screen; only in Android's interface. */
    void toasts(ClassLoader cl) throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.toast.SystemUIToast");
        for (var k : c.getDeclaredConstructors()) x.after(k, (self, a, r) -> {
            float cover = Prefs.number("glass.panel_opacity", 1), dp = Resources.getSystem().getDisplayMetrics().density;
            int blur = Math.round(Prefs.number("glass.blur", 24) * dp);
            if (!Prefs.get("glass.asks").equals("leafy") || !(Entry.field(c, "mToastView").get(self) instanceof View v)) return;
            v.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
                @Override public void onViewAttachedToWindow(View v) {
                    x.quiet(() -> {
                        float corner = Prefs.on("shape.sharp") ? 0 : 24 * dp;
                        glass(v, Asks.card(v.getContext(), blur == 0 ? 1 : cover, corner), corner, blur);
                        ink(v);
                    });
                }
                @Override public void onViewDetachedFromWindow(View v) {}
            });
        });
    }

    /** The question for a finger, a face or the PIN: before a locked app, a payment, the locked pictures. */
    void who(ClassLoader cl) throws Throwable {
        Class<?> c = cl.loadClass("com.android.systemui.biometrics.AuthContainerView");
        x.after(Entry.find(c, "onAttachedToWindow"), (self, a, r) -> {
            float cover = Prefs.number("glass.panel_opacity", 1), dp = Resources.getSystem().getDisplayMetrics().density;
            int blur = Math.round(Prefs.number("glass.blur", 24) * dp);
            ViewGroup all = (ViewGroup) self;
            int id = all.getResources().getIdentifier("panel", "id", "com.android.systemui");
            View panel = id == 0 ? null : all.findViewById(id);
            if (panel == null || cover >= 1 || blur == 0 || !Prefs.get("glass.asks").equals("leafy")) return;
            // Its colour and shape come only with what is shown in it.
            Drawable[] mine = {null};
            all.getViewTreeObserver().addOnPreDrawListener(() -> {
                Drawable own = panel.getBackground();
                if (own == null || own == mine[0]) return true;
                x.quiet(() -> {
                    android.graphics.Outline o = new android.graphics.Outline();
                    if (panel.getOutlineProvider() != null) panel.getOutlineProvider().getOutline(panel, o);
                    float corner = o.getRadius() > 0 ? o.getRadius() : Prefs.number("shape.radius", 28) * dp;
                    thin(own, cover);
                    glass(panel, own, corner, blur);
                    Drawable mist = ((android.graphics.drawable.LayerDrawable) panel.getBackground()).getDrawable(0);
                    // It stands on the edge of the screen.
                    if (panel.getBottom() >= all.getHeight()) Entry.find(mist.getClass(), "setCornerRadius", float.class, float.class, float.class, float.class).invoke(mist, corner, corner, 0f, 0f);
                    panel.setElevation(0);
                    mine[0] = panel.getBackground();
                });
                return true;
            });
        });
    }

    private static void ink(View v) {
        boolean dark = (v.getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        if (v instanceof android.widget.TextView t) t.setTextColor(Asks.ink(v.getContext(), dark));
        if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) ink(g.getChildAt(i));
    }

    private static boolean translucent(Window w) {
        android.content.res.TypedArray t = w.getContext().obtainStyledAttributes(new int[] {android.R.attr.windowIsTranslucent});
        boolean is = t.getBoolean(0, false);
        t.recycle();
        return is;
    }

    private void put(Window w, String name) {
        for (String n : NOT) if (name.contains(n)) return;
        if (w == null || !Prefs.get("glass.asks").equals("leafy")) return;
        float cover = Prefs.number("glass.panel_opacity", 1);
        float dp = Resources.getSystem().getDisplayMetrics().density;
        int blur = Math.round(Prefs.number("glass.blur", 24) * dp);
        View decor = w.getDecorView();
        decor.post(() -> x.quiet(() -> {
            View ask = Asks.find(decor);
            if (ask != null) {
                if (behind.containsKey(ask)) return;
                behind.put(ask, true);
                float corner = Prefs.on("shape.sharp") ? 0 : 32 * dp;
                glass(ask, Asks.card(ask.getContext(), blur == 0 ? 1 : cover, corner), corner, blur);
                Asks.dress(ask);
                return;
            }
            if (name.endsWith(".ResolverActivity")) {
                Asks.sheet(decor, blur == 0 ? 1 : cover, b -> glass(x, decor, b, blur));
                return;
            }
            if (cover >= 1 || blur == 0) return;
            if (w.isFloating() && seen(decor.getBackground())) {
                thin(decor.getBackground(), cover);
                w.setBackgroundBlurRadius(blur);
                return;
            }
            // The window is as large as the screen: the card in it is a view.
            View card = card((ViewGroup) decor, 0);
            if (card == null || behind.containsKey(card)) return;
            behind.put(card, true);
            android.graphics.Outline o = new android.graphics.Outline();
            Drawable own = card.getBackground();
            own.getOutline(o);
            float corner = o.getRadius() > 0 ? o.getRadius() : Prefs.number("shape.radius", 28) * dp;
            thin(own, cover);
            glass(card, own, corner, blur);
        }));
    }

    private final java.util.Map<View, Boolean> behind = java.util.Collections.synchronizedMap(new java.util.WeakHashMap<>());

    /** {@code own} over a blur of what is behind the window. */
    private void glass(View card, Drawable own, float corner, int blur) throws Throwable {
        int[] pad = {card.getPaddingLeft(), card.getPaddingTop(), card.getPaddingRight(), card.getPaddingBottom()};
        Drawable b = glass(x, card, corner, blur);
        card.setBackground(new android.graphics.drawable.LayerDrawable(new Drawable[] {b, own}));
        card.setPadding(pad[0], pad[1], pad[2], pad[3]);
    }

    static Drawable glass(Entry x, View in, float corner, int blur) {
        try {
            Object root = Entry.find(View.class, "getViewRootImpl").invoke(in);
            Drawable b = (Drawable) Entry.find(root.getClass(), "createBackgroundBlurDrawable").invoke(root);
            Entry.find(b.getClass(), "setBlurRadius", int.class).invoke(b, blur);
            Entry.find(b.getClass(), "setCornerRadius", float.class).invoke(b, corner);
            return b;
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    static boolean seen(Drawable d) {
        return d != null && d.getOpacity() != android.graphics.PixelFormat.TRANSPARENT && !(d instanceof android.graphics.drawable.ColorDrawable c && c.getAlpha() == 0);
    }

    private static void thin(Drawable d, float cover) { d.mutate().setAlpha(Math.round(255 * Math.max(0.05f, cover))); }

    /** The outermost view that has a background and is not the whole screen. */
    private static View card(ViewGroup g, int deep) {
        for (int i = 0; i < g.getChildCount(); i++) {
            View v = g.getChildAt(i);
            if (v.getVisibility() != View.VISIBLE) continue;
            boolean whole = v.getHeight() >= g.getResources().getDisplayMetrics().heightPixels * 0.95f;
            if (!whole && v.getHeight() > 0 && seen(v.getBackground())) return v;
            if (v instanceof ViewGroup in && deep < 12) {
                View c = card(in, deep + 1);
                if (c != null) return c;
            }
        }
        return null;
    }
}
