package org.leafy.hooks;

import android.view.View;
import android.view.ViewGroup;
import java.lang.reflect.Method;
import java.util.WeakHashMap;

/**
 * Other ways for the recent apps to lie. The card in the middle stays exactly
 * where Android has it, so gestures and opening keep meeting it; the others are
 * moved on top of whatever the launcher does with them.
 */
final class Recent {
    /** What is added to a card's own place. */
    private static final class Lie { float x, y, scale = 1, turn, lean, z; }

    private final Entry x;
    private final ClassLoader cl;
    private final WeakHashMap<View, Lie> lies = new WeakHashMap<>();

    Recent(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void install() throws Throwable {
        Class<?> all = cl.loadClass("com.android.quickstep.views.RecentsView"), card = cl.loadClass("com.android.quickstep.views.TaskView");
        Method atX = Entry.find(card, "applyTranslationX"), atY = Entry.find(card, "applyTranslationY"), size = Entry.find(card, "applyScale");
        x.after(atX, (self, a, r) -> {
            Lie l = lies.get(self);
            if (l != null) ((View) self).setTranslationX(((View) self).getTranslationX() + l.x);
        });
        x.after(atY, (self, a, r) -> {
            Lie l = lies.get(self);
            if (l != null) ((View) self).setTranslationY(((View) self).getTranslationY() + l.y);
        });
        x.after(size, (self, a, r) -> {
            Lie l = lies.get(self);
            if (l == null) return;
            ((View) self).setScaleX(((View) self).getScaleX() * l.scale);
            ((View) self).setScaleY(((View) self).getScaleY() * l.scale);
        });
        Entry.After lay = (self, a, r) -> {
            ViewGroup v = (ViewGroup) self;
            String how = Prefs.get("anim.recents");
            boolean flat = how.isEmpty() || how.equals("flat") || v.getWidth() > v.getHeight();
            for (int i = 0; i < v.getChildCount(); i++) {
                View c = v.getChildAt(i);
                if (!card.isInstance(c) || c.getWidth() == 0) continue;
                Lie l = lies.get(c);
                if (flat && l == null) continue;
                if (l == null) lies.put(c, l = new Lie());
                Lie now = new Lie();
                if (!flat) place(now, how, (c.getLeft() + c.getWidth() / 2f - v.getScrollX() - v.getWidth() / 2f) / c.getWidth(), c.getWidth());
                if (now.x == l.x && now.y == l.y && now.scale == l.scale && now.turn == l.turn && now.lean == l.lean && now.z == l.z) continue;
                l.x = now.x; l.y = now.y; l.scale = now.scale; l.turn = now.turn; l.lean = now.lean; l.z = now.z;
                atX.invoke(c);
                atY.invoke(c);
                size.invoke(c);
                c.setRotation(l.turn);
                c.setRotationY(l.lean);
                c.setTranslationZ(l.z);
                if (flat) lies.remove(c);
            }
        };
        // The app one came from is shown alive, by a surface that does not know of our
        // places: a picture of it takes over as soon as the cards are moved.
        java.lang.reflect.Field alive = Entry.field(all, "mRecentsAnimationController"), still = Entry.field(all, "mOverviewStateEnabled");
        Method picture = Entry.find(all, "switchToScreenshot", Runnable.class), end = Entry.find(all, "finishRecentsAnimation", boolean.class, Runnable.class);
        x.before(Entry.find(all, "onPageBeginTransition"), (self, a, r) -> {
            String how = Prefs.get("anim.recents");
            if (how.isEmpty() || how.equals("flat") || !still.getBoolean(self) || alive.get(self) == null) return;
            picture.invoke(self, (Runnable) () -> x.quiet(() -> { if (alive.get(self) != null) end.invoke(self, true, null); }));
        });
        x.after(Entry.find(all, "onScrollChanged", int.class, int.class, int.class, int.class), lay);
        x.after(Entry.find(all, "onLayout", boolean.class, int.class, int.class, int.class, int.class), lay);
        x.after(Entry.find(all, "updateCurveProperties"), lay);
    }

    /** `d`: how many cards from the middle; the older the more to the left. */
    private static void place(Lie l, String how, float d, float w) {
        float far = Math.abs(d), to = d * w;
        switch (how) {
            case "deck" -> {
                // The older lie under the newer, each showing a little less.
                if (d < 0) {
                    to = -w * 0.3f * (1 - (float) Math.exp(d * 1.1f));
                    l.scale = 1 - 0.16f * (1 - (float) Math.exp(d * 0.6f));
                }
                l.z = d;
            }
            case "fan" -> {
                // On the rim of a wheel far below.
                float rim = 2.6f * w, a = Math.max(-0.9f, Math.min(0.9f, d * w / rim));
                to = rim * (float) Math.sin(a);
                l.y = rim * (1 - (float) Math.cos(a));
                l.turn = (float) Math.toDegrees(a);
                l.z = -far;
            }
            case "covers" -> {
                l.lean = -48 * Math.max(-1, Math.min(1, d));
                to = Math.signum(d) * w * (far < 1 ? 0.66f * far : 0.66f + 0.3f * (far - 1));
                l.scale = 1 - 0.12f * Math.min(1, far);
                l.z = -far;
            }
            case "depth" -> {
                l.scale = 1 - 0.2f * Math.min(1.5f, far);
                to = d * w * 0.86f;
                l.z = -far;
            }
            default -> { }
        }
        l.x = to - d * w;
    }
}
