package org.leafy.hooks;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.os.SystemClock;
import android.view.View;
import java.lang.reflect.Field;
import java.lang.reflect.Proxy;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.WeakHashMap;

/** Every typed digit pops in as a shape: those, their order and their spring are the desktop's (pass_shapes.rs, lock.rs). */
final class PinShapes {
    private static final long POP = 260;
    private static final Path[] KIND = new Path[6];
    private final Entry x;

    PinShapes(Entry x) { this.x = x; }

    /** The i-th one in a square of 20 by 20. */
    private static Path kind(int i) {
        int k = (i * 5 + 2) % 6;
        if (KIND[k] != null) return KIND[k];
        Path p = new Path();
        switch (k) {
            case 0 -> p.addCircle(10, 10, 9, Path.Direction.CW);
            case 1 -> p.addRoundRect(1, 1, 19, 19, 6, 6, Path.Direction.CW);
            case 2 -> {
                for (int a = 0; a < 80; a++) {
                    double t = a / 80. * 2 * Math.PI, r = 8.2 + 1.7 * Math.cos(5 * t);
                    float px = (float) (10 + r * Math.sin(t)), py = (float) (10 - r * Math.cos(t));
                    if (a == 0) p.moveTo(px, py); else p.lineTo(px, py);
                }
                p.close();
            }
            case 3 -> {
                p.addRoundRect(3, 3, 17, 17, 3.5f, 3.5f, Path.Direction.CW);
                var m = new android.graphics.Matrix();
                m.setRotate(45, 10, 10);
                p.transform(m);
            }
            case 4 -> {
                for (int a = 0; a < 4; a++) { Path one = new Path(); one.addCircle(a % 2 == 0 ? 5.8f : 14.2f, a < 2 ? 5.8f : 14.2f, 5, Path.Direction.CW); p.op(one, Path.Op.UNION); }
                Path mid = new Path();
                mid.addCircle(10, 10, 4, Path.Direction.CW);
                p.op(mid, Path.Op.UNION);
            }
            default -> p.addRoundRect(0, 4, 20, 16, 6, 6, Path.Direction.CW);
        }
        return KIND[k] = p;
    }

    /** Past its size and back. */
    private static float pop(long age) {
        float t = Math.min(1, age / (float) POP) - 1;
        return Math.max(0, 1 + t * t * (3.2f * t + 2.2f));
    }

    void lock(ClassLoader cl) throws Throwable {
        Class<?> field = cl.loadClass("com.android.keyguard.PasswordTextView"), one = cl.loadClass("com.android.keyguard.PasswordTextView$CharState");
        Field all = Entry.field(field, "mTextChars"), ink = Entry.field(field, "mDrawPaint"), dot = Entry.field(one, "currentDotSizeFactor"), wide = Entry.field(one, "currentWidthFactor");
        Map<View, Map<Object, Long>> since = new WeakHashMap<>();
        x.around(Entry.find(field, "onDraw", Canvas.class), k -> {
            View v = (View) k.getThisObject();
            var chars = (List<?>) all.get(v);
            Map<Object, Long> at = since.computeIfAbsent(v, w -> new IdentityHashMap<>());
            at.keySet().removeIf(o -> { for (Object c : chars) if (c == o) return false; return true; });
            if (chars.isEmpty()) return k.proceed();
            // Android's own shapes, there when it confirms the PIN by itself.
            if (v instanceof android.view.ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) if (g.getChildAt(i).getVisibility() == View.VISIBLE) g.getChildAt(i).setVisibility(View.INVISIBLE);
            Canvas c = (Canvas) k.getArg(0);
            float dp = v.getResources().getDisplayMetrics().density, unit = 20 * dp, gap = 6 * dp, sum = -gap;
            for (Object o : chars) sum += (unit + gap) * wide.getFloat(o);
            float left = (v.getWidth() - sum) / 2;
            long now = SystemClock.uptimeMillis();
            boolean more = false;
            int seen = 0;
            for (Object o : chars) {
                // (One on its way out takes no place any more.)
                if (wide.getFloat(o) < .05f && dot.getFloat(o) < .5f) { more = true; continue; }
                int i = seen++;
                long age = now - at.computeIfAbsent(o, w -> now);
                float w = wide.getFloat(o), n = age < POP + 140 ? pop(age) : dot.getFloat(o);
                more |= age < POP + 140;
                c.save();
                c.translate(left + (unit * w - unit * n) / 2, (v.getHeight() - unit * n) / 2);
                c.scale(n * dp, n * dp);
                c.drawPath(kind(i), (Paint) ink.get(v));
                c.restore();
                left += (unit + gap) * w;
            }
            if (more) v.postInvalidateOnAnimation();
            return null;
        });
    }

    /** The same in the question about the PIN, whose dots are grounds of a round shape. */
    void question(ClassLoader cl) throws Throwable {
        Class<?> shape = cl.loadClass("androidx.compose.ui.graphics.Shape");
        var path = cl.loadClass("androidx.compose.ui.graphics.AndroidPath").getDeclaredConstructor(Path.class);
        var outline = cl.loadClass("androidx.compose.ui.graphics.Outline$Generic").getDeclaredConstructors()[0];
        path.setAccessible(true);
        outline.setAccessible(true);
        // What a drawing reads and what then changes makes it be drawn again.
        Object[] tick = {null};
        java.lang.reflect.Method[] rw = {null, null};
        x.quiet(() -> {
            for (var m : cl.loadClass("androidx.compose.runtime.SnapshotStateKt").getDeclaredMethods()) if (tick[0] == null && m.getName().startsWith("mutableStateOf")) {
                m.setAccessible(true);
                Object[] a = new Object[m.getParameterCount()];
                a[0] = 0;
                for (int i = 1; i < a.length; i++) a[i] = m.getParameterTypes()[i] == int.class ? 2 : null;
                if (a.length == 2 && m.getParameterTypes()[1] != int.class) a[1] = Entry.field(cl.loadClass("androidx.compose.runtime.StructuralEqualityPolicy"), "INSTANCE").get(null);
                tick[0] = m.invoke(null, a);
            }
            rw[0] = Entry.find(cl.loadClass("androidx.compose.runtime.State"), "getValue");
            rw[1] = Entry.find(cl.loadClass("androidx.compose.runtime.MutableState"), "setValue");
        });
        long[] born = new long[16];
        int[] at = {-1}, had = {0};
        Object[] all = new Object[16];
        for (int i = 0; i < all.length; i++) {
            int n = i;
            all[i] = Proxy.newProxyInstance(cl, new Class<?>[] {shape}, (self, m, a) -> switch (m.getName()) {
                case "equals" -> self == a[0];
                case "hashCode" -> n;
                case "toString" -> "digit " + n;
                default -> {
                    float k = 1;
                    if (tick[0] != null) { rw[0].invoke(tick[0]); k = pop(SystemClock.uptimeMillis() - born[n]); }
                    // (Compose keeps the width in the upper half of a long.)
                    float w = Float.intBitsToFloat((int) ((Long) a[0] >>> 32)), d = w * 1.25f * k;
                    var to = new android.graphics.Matrix();
                    to.setScale(d / 20, d / 20);
                    to.postTranslate((w - d) / 2, (w - d) / 2);
                    Path p = new Path();
                    kind(n).transform(to, p);
                    yield outline.newInstance(path.newInstance(p));
                }
            });
        }
        var frames = new Runnable() {
            long until;
            int n;
            @Override public void run() {
                x.quiet(() -> rw[1].invoke(tick[0], ++n));
                if (SystemClock.uptimeMillis() < until) android.view.Choreographer.getInstance().postFrameCallback(t -> run());
            }
        };
        for (var m : cl.loadClass("androidx.compose.foundation.BackgroundKt").getDeclaredMethods()) if (m.getName().startsWith("background-")) x.around(m, k -> {
            if (at[0] < 0 || android.os.Looper.myLooper() != android.os.Looper.getMainLooper()) return k.proceed();
            Object[] a = k.getArgs().toArray();
            for (int i = 0; i < a.length; i++) if (shape.isInstance(a[i])) a[i] = all[at[0]++ % all.length];
            return k.proceed(a);
        });
        for (var m : cl.loadClass("com.android.systemui.biometrics.ui.view.CredentialPinPadKt").getDeclaredMethods()) if (m.getName().equals("PinDisplay")) x.around(m, k -> {
            int n = k.getArg(0) instanceof String s ? s.length() : 0;
            long now = SystemClock.uptimeMillis();
            for (int i = had[0]; i < n && i < born.length; i++) born[i] = now;
            if (n > had[0] && tick[0] != null) {
                frames.until = now + POP + 40;
                android.view.Choreographer.getInstance().postFrameCallback(t -> frames.run());
            }
            had[0] = n;
            at[0] = 0;
            try { return k.proceed(); } finally { at[0] = -1; }
        });
    }
}
