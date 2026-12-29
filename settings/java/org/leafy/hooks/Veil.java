package org.leafy.hooks;

import android.content.Context;
import android.hardware.biometrics.BiometricManager.Authenticators;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.View;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.WeakHashMap;

/**
 * Notifications of the chosen apps say only whose they are, also while the
 * phone is unlocked. A tap asks who it is; a few seconds later they are
 * covered again.
 */
final class Veil implements org.leafy.app.Shade.Cover {
    private final Entry x;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Map<View, Boolean> rows = new WeakHashMap<>();
    private final Map<String, Long> open = new java.util.concurrent.ConcurrentHashMap<>();
    private volatile List<String> apps = List.of();
    private Field entry, sensitive, showing, front;
    private Method note, hide, height;
    private Object manager;
    private boolean asking;
    volatile Runnable turned;

    Veil(Entry x) { this.x = x; }

    static boolean covers(String app) { return app != null && Arrays.asList(Prefs.get("apps.veil").split("[ ,]+")).contains(app); }

    @Override public boolean covered(String app) { return app != null && apps.contains(app) && open.getOrDefault(app, 0L) < SystemClock.elapsedRealtime(); }

    private String app(Object row) throws ReflectiveOperationException {
        Object e = entry.get(row);
        return e != null && note.invoke(e) instanceof android.service.notification.StatusBarNotification s ? s.getPackageName() : null;
    }

    void install(ClassLoader cl) throws Throwable {
        // No outline around the one a keyboard stands on.
        x.part("outline of notifications", () -> {
            Class<?> ground = cl.loadClass("com.android.systemui.statusbar.notification.row.NotificationBackgroundView");
            Field all = Entry.field(ground, "mBackground");
            Map<Object, Boolean> bare = new WeakHashMap<>();
            x.before(Entry.find(ground, "onDraw", android.graphics.Canvas.class), (self, a, r) -> {
                if (!(all.get(self) instanceof android.graphics.drawable.LayerDrawable l) || bare.put(l, true) != null) return;
                int id = ((View) self).getResources().getIdentifier("notification_focus_overlay", "id", "com.android.systemui");
                if (id != 0 && l.findDrawableByLayerId(id) != null) l.findDrawableByLayerId(id).setAlpha(0);
            });
        });
        String n = "com.android.systemui.statusbar.notification.";
        Class<?> row = cl.loadClass(n + "row.ExpandableNotificationRow"), who = cl.loadClass("com.android.systemui.statusbar.NotificationLockscreenUserManagerImpl"), one = cl.loadClass(n + "collection.NotificationEntry");
        entry = Entry.field(row, "mEntryAdapter");
        sensitive = Entry.field(row, "mSensitive");
        front = Entry.field(row, "mPublicLayout");
        showing = Entry.field(row, "mHideSensitiveForIntrinsicHeight");
        note = Entry.find(cl.loadClass(n + "collection.EntryAdapter"), "getSbn");
        hide = Entry.find(row, "setHideSensitive", boolean.class, boolean.class, long.class, long.class);
        height = Entry.find(row, "notifyHeightChanged", String.class, boolean.class);
        Field sbn = Entry.field(one, "mSbn");
        for (var c : who.getDeclaredConstructors()) x.after(c, (self, a, r) -> manager = self);
        // Without this nobody makes the covered version of it.
        x.around(Entry.find(who, "getRedactionType", one), k -> {
            Object r = k.proceed();
            return !apps.isEmpty() && Integer.valueOf(0).equals(r) && sbn.get(k.getArg(0)) instanceof android.service.notification.StatusBarNotification s && apps.contains(s.getPackageName()) ? 1 : r;
        });
        x.around(hide, k -> {
            if (apps.isEmpty()) return k.proceed();
            View v = (View) k.getThisObject();
            String app = app(v);
            if (app == null || !apps.contains(app)) return k.proceed();
            rows.put(v, true);
            if (!covered(app)) return k.proceed();
            sensitive.setBoolean(v, true);
            showing.setBoolean(v, true);
            Object r = k.proceed(new Object[] {true, k.getArg(1), k.getArg(2), k.getArg(3)});
            x.quiet(() -> padlock(v));
            return r;
        });
        x.around(Entry.find(row, "shouldShowPublic"), k -> !apps.isEmpty() && covered(app(k.getThisObject())) ? true : k.proceed());
        x.around(Entry.find(cl.loadClass(n + "NotificationClicker"), "onClick", View.class), k -> {
            View v = (View) k.getArg(0);
            if (apps.isEmpty() || !row.isInstance(v)) return k.proceed();
            String app = app(v);
            // While the phone is locked its own question comes first.
            if (!covered(app) || v.getContext().getSystemService(android.app.KeyguardManager.class).isKeyguardLocked()) return k.proceed();
            ask(v.getContext(), app);
            return null;
        });
    }

    /** Where the arrow is: there is nothing to unfold before it is known who asks. */
    private void padlock(View row) throws ReflectiveOperationException {
        if (!(front.get(row) instanceof View v)) return;
        int id = v.getResources().getIdentifier("expand_button_icon", "id", "android");
        if (id != 0 && v.findViewById(id) instanceof android.widget.ImageView i && !(i.getDrawable() instanceof org.leafy.app.Padlock))
            i.setImageDrawable(new org.leafy.app.Padlock(Math.round(14 * v.getResources().getDisplayMetrics().density), i.getImageTintList() == null ? 0xffffffff : i.getImageTintList().getDefaultColor()));
    }

    void started() {
        Prefs.onChange(() -> {
            List<String> now = Prefs.get("apps.veil").isEmpty() ? List.of() : Arrays.asList(Prefs.get("apps.veil").split("[ ,]+"));
            if (now.equals(apps)) return;
            apps = now;
            main.post(() -> {
                for (View v : rows.keySet()) x.quiet(() -> show(v, covered(app(v))));
                if (manager != null) x.quiet(() -> Entry.find(manager.getClass(), "notifyNotificationStateChanged").invoke(manager));
            });
        });
    }

    private void show(View v, boolean cover) throws ReflectiveOperationException {
        boolean locked = v.getContext().getSystemService(android.app.KeyguardManager.class).isKeyguardLocked();
        if (!cover && locked) return;
        sensitive.setBoolean(v, cover);
        showing.setBoolean(v, cover);
        hide.invoke(v, cover, true, 0L, 250L);
        height.invoke(v, "leafy", true);
    }

    @Override public void ask(Context c, String app) {
        if (asking) return;
        if (!c.getSystemService(android.app.KeyguardManager.class).isDeviceSecure()) { shown(app); return; }
        boolean pl = c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
        String name = app;
        try { name = c.getPackageManager().getApplicationLabel(c.getPackageManager().getApplicationInfo(app, 0)).toString(); } catch (android.content.pm.PackageManager.NameNotFoundException e) { /* Its id will do. */ }
        var b = new BiometricPrompt.Builder(c).setTitle(name).setSubtitle(pl ? "Prywatne powiadomienia" : "Private notifications").setConfirmationRequired(false).setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK | Authenticators.DEVICE_CREDENTIAL);
        x.quiet(() -> Entry.find(BiometricPrompt.Builder.class, "setAllowBackgroundAuthentication", boolean.class).invoke(b, true));
        asking = true;
        try {
            b.build().authenticate(new android.os.CancellationSignal(), c.getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
                @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult r) { asking = false; shown(app); }
                @Override public void onAuthenticationError(int code, CharSequence why) { asking = false; }
            });
        } catch (RuntimeException e) {
            asking = false;
            throw e;
        }
    }

    private void shown(String app) {
        long time = Math.round(Prefs.number("apps.veil_for", 8) * 1000);
        open.put(app, SystemClock.elapsedRealtime() + time);
        turn(app);
        main.postDelayed(() -> turn(app), time + 20);
    }

    private void turn(String app) {
        if (turned != null) turned.run();
        for (View v : List.copyOf(rows.keySet())) x.quiet(() -> { if (app.equals(app(v))) show(v, covered(app)); });
    }
}
