package org.leafy.hooks;

import android.app.ActivityManager;
import android.app.KeyguardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.os.UserHandle;
import android.os.UserManager;
import android.provider.Settings;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * Another phone behind another PIN: a second user of Android with apps,
 * pictures and a lock of its own. Its PIN typed on the owner's lock screen
 * opens it; the owner's PIN typed on its lock screen, or a restart, leads back.
 */
final class Other {
    /** Which user it is and the PIN it was locked with: "10 123456". */
    private static final File KEPT = new File("/data/system/leafy-other");

    private final Entry x;
    private volatile Object service;
    private volatile int user = -1;
    private String was = "";
    private boolean busy;

    Other(Entry x) {
        this.x = x;
        try {
            String[] s = Files.readString(KEPT.toPath()).trim().split(" ");
            user = Integer.parseInt(s[0]);
            was = s.length > 1 ? s[1] : "";
        } catch (IOException | NumberFormatException e) {
            // There is none.
        }
    }

    boolean is(int id) { return id >= 10 && id == user; }
    boolean ready() { return user >= 10; }
    static boolean owner() { return current() == 0; }

    private static int current() {
        try { return (int) Entry.find(ActivityManager.class, "getCurrentUser").invoke(null); } catch (ReflectiveOperationException e) { return 0; }
    }

    private void keep() throws IOException {
        Files.writeString(KEPT.toPath(), user + " " + was);
        Files.setPosixFilePermissions(KEPT.toPath(), PosixFilePermissions.fromString("rw-------"));
    }

    void install(ClassLoader cl) throws Throwable {
        x.around(Entry.find(cl.loadClass("com.android.server.am.UserController$Injector"), "showUserSwitchingDialog"), k -> {
            if (!ready()) return k.proceed();
            // No window that would tell of the change.
            ((Runnable) k.getArg(5)).run();
            return null;
        });
    }

    void started(Context c) {
        Prefs.onChange(() -> new Thread(() -> x.quiet(() -> match(c)), "leafy-other").start());
    }

    /** Made when a PIN for it is set, gone when that is taken away. */
    private synchronized void match(Context c) throws ReflectiveOperationException, IOException {
        if (!Prefs.settled) return;
        boolean want = !Prefs.secret("secret.other").isEmpty();
        UserManager m = c.getSystemService(UserManager.class);
        if (want == ready()) return;
        if (!want) {
            if (is(current())) return;
            Entry.find(UserManager.class, "removeUser", int.class).invoke(m, user);
            KEPT.delete();
            user = -1;
            was = "";
            return;
        }
        Object made = Entry.find(UserManager.class, "createUser", String.class, String.class, int.class).invoke(m, m.getUserName(), "android.os.usertype.full.SECONDARY", 0);
        if (made == null) {
            boolean pl = c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
            new Handler(Looper.getMainLooper()).post(() -> android.widget.Toast.makeText(c, pl ? "Ten system nie pozwala na drugą przestrzeń" : "This system allows no second space", android.widget.Toast.LENGTH_LONG).show());
            return;
        }
        user = Entry.field(made.getClass(), "id").getInt(made);
        keep();
        dress(c);
    }

    /** No welcome screens, and the same apps for the everyday things. */
    private void dress(Context c) {
        UserHandle to = UserHandle.getUserHandleForUid(user * 100000);
        x.quiet(() -> {
            var put = Entry.find(Settings.Secure.class, "putStringForUser", android.content.ContentResolver.class, String.class, String.class, int.class);
            put.invoke(null, c.getContentResolver(), "user_setup_complete", "1", user);
            for (String s : new String[] {"enabled_input_methods", "default_input_method", "navigation_mode"}) {
                String v = Settings.Secure.getString(c.getContentResolver(), s);
                if (v != null) put.invoke(null, c.getContentResolver(), s, v, user);
            }
            Settings.Global.putInt(c.getContentResolver(), "user_switcher_enabled", 0);
        });
        x.quiet(() -> {
            var may = Entry.find(UserManager.class, "setUserRestriction", String.class, boolean.class, UserHandle.class);
            for (String s : new String[] {UserManager.DISALLOW_OUTGOING_CALLS, UserManager.DISALLOW_SMS}) may.invoke(c.getSystemService(UserManager.class), s, false, to);
        });
        x.quiet(() -> {
            PackageManager p = ((Context) Entry.find(Context.class, "createContextAsUser", UserHandle.class, int.class).invoke(c, to, 0)).getPackageManager();
            Intent i = new Intent(Intent.ACTION_MAIN).addCategory("android.intent.category.SETUP_WIZARD");
            for (ResolveInfo r : p.queryIntentActivities(i, 0)) p.setApplicationEnabledSetting(r.activityInfo.packageName, PackageManager.COMPONENT_ENABLED_STATE_DISABLED_USER, 0);
        });
        x.quiet(() -> {
            Object roles = c.getSystemService(Context.ROLE_SERVICE);
            var who = Entry.find(roles.getClass(), "getRoleHoldersAsUser", String.class, UserHandle.class);
            var add = Entry.find(roles.getClass(), "addRoleHolderAsUser", String.class, String.class, int.class, UserHandle.class, java.util.concurrent.Executor.class, java.util.function.Consumer.class);
            for (String r : new String[] {"HOME", "DIALER", "SMS", "BROWSER"})
                for (Object app : (List<?>) who.invoke(roles, "android.app.role." + r, Process.myUserHandle()))
                    add.invoke(roles, "android.app.role." + r, app, 0, to, c.getMainExecutor(), (java.util.function.Consumer<Boolean>) ok -> {});
        });
    }

    private static Object pin(String s) throws ReflectiveOperationException {
        return Entry.find(Class.forName("com.android.internal.widget.LockscreenCredential"), "createPinOrNone", CharSequence.class).invoke(null, s);
    }

    private boolean lock(String to) throws ReflectiveOperationException, IOException {
        if (to.equals(was)) return true;
        Class<?> k = Class.forName("com.android.internal.widget.LockscreenCredential");
        if (!(boolean) Entry.find(service.getClass(), "setLockCredential", k, k, int.class).invoke(service, pin(to), pin(was), user)) return false;
        was = to;
        keep();
        return true;
    }

    private static boolean until(long ms, java.util.concurrent.Callable<Boolean> f) {
        try {
            for (long i = 0; i < ms; i += 60) { if (f.call()) return true; Thread.sleep(60); }
        } catch (Exception e) {
            android.util.Log.w(Entry.TAG, "other", e);
        }
        return false;
    }

    /** The lock screen waits for the answer, so nothing on it says that the PIN was not the owner's. */
    void enter(Object service, String typed) {
        this.service = service;
        synchronized (this) { if (busy) return; busy = true; }
        CountDownLatch there = new CountDownLatch(1);
        new Thread(() -> {
            try {
                x.quiet(() -> {
                    Context c = Prefs.context;
                    if (!lock("")) { android.util.Log.w(Entry.TAG, "other: locked with something else"); return; }
                    turn(c, user);
                    if (!until(15_000, () -> is(current()))) return;
                    dress(c);
                    KeyguardManager k = c.getSystemService(KeyguardManager.class);
                    Object w = Entry.find(Class.forName("android.view.WindowManagerGlobal"), "getWindowManagerService").invoke(null);
                    var open = Entry.find(w.getClass(), "dismissKeyguard");
                    until(6_000, () -> { open.invoke(w, null, null); return !k.isKeyguardLocked(); });
                    there.countDown();
                    // Locked from now on as any phone: with the PIN that opened it.
                    lock(typed);
                });
            } finally {
                there.countDown();
                synchronized (Other.this) { busy = false; }
            }
        }, "leafy-other").start();
        try { there.await(12, TimeUnit.SECONDS); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }

    void back() { new Thread(() -> x.quiet(() -> turn(Prefs.context, 0)), "leafy-other").start(); }

    private static void turn(Context c, int to) throws ReflectiveOperationException {
        Entry.find(ActivityManager.class, "switchUser", int.class).invoke(c.getSystemService(ActivityManager.class), to);
    }
}
