package org.leafy.hooks;

import android.app.ActivityManager;
import android.app.ActivityOptions;
import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.IntentSender;
import android.content.pm.ActivityInfo;
import android.os.Handler;
import android.os.SystemClock;
import android.os.UserHandle;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/** Apps that open only to a finger, a face or the phone's PIN. Asked for in the
 *  same place where Android itself puts a screen before an app; whoever comes
 *  another way (recent apps, back) meets the question over the app. */
final class Locks {
    private static final String US = "org.leafy.settings", SCREEN = US + ".Lock";
    private static final Set<String> NEVER = Set.of("android", "com.android.systemui", "org.leafy.home", "com.android.launcher3");

    private final Entry x;
    private final ClassLoader cl;
    /** Opened ones, and when each was left; 0: it is in front. */
    private final Map<String, Long> open = new ConcurrentHashMap<>();
    private volatile Context c;
    private Handler main;
    private long asked;
    private String askedFor = "", let = "";
    private long letAt;

    Locks(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void start(Context c) {
        this.c = c;
        main = new Handler(c.getMainLooper());
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) { open.clear(); }
        }, new IntentFilter(Intent.ACTION_SCREEN_OFF));
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) {
                String app = i.getStringExtra("app");
                if (app == null) return;
                open.put(app, 0L);
                // The home screen may flash by before it opens; that is not leaving it.
                let = app;
                letAt = SystemClock.elapsedRealtime();
                IntentSender to = i.getParcelableExtra("to", IntentSender.class);
                int task = i.getIntExtra("task", -1);
                x.quiet(() -> {
                    if (to != null) c.startIntentSender(to, null, 0, 0, 0, ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle());
                    else if (task >= 0) c.getSystemService(ActivityManager.class).moveTaskToFront(task, 0);
                });
            }
        }, new IntentFilter("org.leafy.UNLOCKED"), "org.leafy.permission.INSIDE", null, Context.RECEIVER_EXPORTED);
    }

    /** Those told to be locked, and those hidden behind the lock. */
    private static String all() { return (Prefs.get("apps.lock") + " " + Prefs.get("home.secret")).trim(); }

    private static boolean secret(String app) { return app != null && !Prefs.get("home.secret").isBlank() && List.of(Prefs.get("home.secret").split("[ ,]+")).contains(app); }

    private boolean shut(String app, String name) {
        Context c = this.c;
        String all = all();
        if (c == null || all.isBlank() || app == null || NEVER.contains(app) || SCREEN.equals(name) || !Other.owner()) return false;
        // Settings open with them, or anybody could take the lock away there.
        if (!app.equals(US) && !app.equals("com.android.settings") && !List.of(all.split("[ ,]+")).contains(app)) return false;
        if (app.equals(let) && SystemClock.elapsedRealtime() - letAt < 3000 && open.containsKey(app)) return false;
        Long left = open.get(app);
        if (left != null && (left == 0 || switch (Prefs.get("apps.lock_for")) { case "now" -> false; case "minute" -> SystemClock.elapsedRealtime() - left < 60_000; default -> true; })) return false;
        long id = android.os.Binder.clearCallingIdentity();
        try {
            // Without a PIN there is nothing to ask for; a call can always be taken.
            if (!c.getSystemService(KeyguardManager.class).isDeviceSecure()) return false;
            var t = c.getSystemService(android.telecom.TelecomManager.class);
            return !(t != null && app.equals(t.getDefaultDialerPackage()) && t.isInCall());
        } catch (RuntimeException e) {
            return true;
        } finally {
            android.os.Binder.restoreCallingIdentity(id);
        }
    }

    private static Intent question(String app) {
        return new Intent().setClassName(US, SCREEN).putExtra("app", app).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK | Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS);
    }

    private void ask(String app, int task) {
        main.post(() -> x.quiet(() -> {
            long now = SystemClock.elapsedRealtime();
            if (app.equals(askedFor) && now - asked < 400) return;
            asked = now;
            askedFor = app;
            Entry.find(Context.class, "startActivityAsUser", Intent.class, UserHandle.class).invoke(c, question(app).putExtra("task", task).addFlags(Intent.FLAG_ACTIVITY_NO_ANIMATION), UserHandle.getUserHandleForUid(android.os.Process.myUid()));
        }));
    }

    void install() throws Throwable {
        Class<?> before = cl.loadClass("com.android.server.wm.ActivityStartInterceptor"), supervisor = cl.loadClass("com.android.server.wm.ActivityTaskSupervisor");
        Field info = Entry.field(before, "mAInfo"), intent = Entry.field(before, "mIntent"), found = Entry.field(before, "mRInfo"), type = Entry.field(before, "mResolvedType"), pid = Entry.field(before, "mCallingPid"), uid = Entry.field(before, "mCallingUid"),
            realPid = Entry.field(before, "mRealCallingPid"), realUid = Entry.field(before, "mRealCallingUid"), user = Entry.field(before, "mUserId"), flags = Entry.field(before, "mStartFlags"), by = Entry.field(before, "mSupervisor");
        Method keep = Entry.find(before, "createIntentSenderForOriginalIntent", int.class, int.class);
        Method find = Entry.find(supervisor, "resolveIntent", Intent.class, String.class, int.class, int.class, int.class, int.class);
        Method resolve = Entry.find(supervisor, "resolveActivity", Intent.class, android.content.pm.ResolveInfo.class, int.class, cl.loadClass("android.app.ProfilerInfo"));
        for (Method m : before.getDeclaredMethods()) if (m.getName().equals("intercept")) x.around(m, k -> {
            Object done = k.proceed();
            Object self = k.getThisObject();
            if (Boolean.TRUE.equals(done) || !(info.get(self) instanceof ActivityInfo a) || !shut(a.packageName, a.name)) return done;
            // Within the app itself: it is open already, or the question comes over it.
            if (uid.getInt(self) == a.applicationInfo.uid && a.applicationInfo.uid != android.os.Process.SYSTEM_UID) return done;
            // (FLAG_CANCEL_CURRENT | FLAG_ONE_SHOT | FLAG_IMMUTABLE)
            Intent q = question(a.packageName).putExtra("to", (IntentSender) keep.invoke(self, uid.getInt(self), 0x54000000));
            intent.set(self, q);
            pid.setInt(self, realPid.getInt(self));
            uid.setInt(self, realUid.getInt(self));
            type.set(self, null);
            Object s = by.get(self), r = find.invoke(s, q, null, user.getInt(self), 0, realUid.getInt(self), realPid.getInt(self));
            found.set(self, r);
            info.set(self, resolve.invoke(s, q, r, flags.getInt(self), null));
            return true;
        });

        Class<?> record = cl.loadClass("com.android.server.wm.ActivityRecord"), state = cl.loadClass("com.android.server.wm.ActivityRecord$State");
        Field app = Entry.field(record, "packageName"), what = Entry.field(record, "mActivityComponent");
        Method task = Entry.find(record, "getTask");
        Field number = Entry.field(cl.loadClass("com.android.server.wm.Task"), "mTaskId");
        x.after(Entry.find(record, "setState", state, String.class), (self, a, r) -> {
            if (all().isBlank() || !"RESUMED".equals(String.valueOf(a[0]))) return;
            String p = (String) app.get(self), name = ((ComponentName) what.get(self)).getClassName();
            if (SCREEN.equals(name)) return;
            long now = SystemClock.elapsedRealtime();
            if (shut(p, name)) {
                Object t = task.invoke(self);
                ask(p, t == null ? -1 : number.getInt(t));
                return;
            }
            open.replaceAll((k, v) -> k.equals(p) ? (Long) 0L : v == 0 ? (Long) now : v);
        });
        // In recent apps: its icon, not what was on the screen.
        x.around(Entry.find(record, "shouldUseAppThemeSnapshot"), k -> {
            Object done = k.proceed();
            String p = (String) app.get(k.getThisObject());
            return Boolean.TRUE.equals(done) || !all().isBlank() && List.of(all().split("[ ,]+")).contains(p) ? (Object) true : done;
        });
        // Hidden behind the lock: not in recent apps at all.
        Class<?> tasks = cl.loadClass("com.android.server.wm.Task");
        Field first = Entry.field(tasks, "realActivity");
        x.around(Entry.find(cl.loadClass("com.android.server.wm.RecentTasks"), "isVisibleRecentTask", tasks), k -> {
            Object done = k.proceed();
            return Boolean.TRUE.equals(done) && first.get(k.getArg(0)) instanceof ComponentName n && secret(n.getPackageName()) ? (Object) false : done;
        });
    }
}
