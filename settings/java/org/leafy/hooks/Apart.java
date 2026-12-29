package org.leafy.hooks;

import android.content.Context;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Apps one installed do not learn of each other, also those that ask to see
 * all or name the ones they look for. Seen as before: the system, an app's own
 * maker, what a store installed itself, and whoever has just talked to it.
 * Opening, sharing and links go through the system and work.
 */
final class Apart {
    private final Entry x;
    private volatile boolean on;
    private volatile List<String> not = List.of(), home = List.of();
    private final Map<Long, Boolean> known = new ConcurrentHashMap<>();

    Apart(Entry x) { this.x = x; }

    void install(ClassLoader cl) throws Throwable {
        Class<?> c = cl.loadClass("com.android.server.pm.AppsFilterBase"), one = cl.loadClass("com.android.server.pm.PackageSetting"), many = cl.loadClass("com.android.server.pm.SharedUserSetting");
        var id = Entry.find(one, "getAppId");
        var name = Entry.find(one, "getPackageName");
        var system = Entry.find(one, "isSystem");
        var signed = Entry.find(one, "getSigningDetails");
        var keys = Entry.find(Class.forName("android.content.pm.SigningDetails"), "getSignatures");
        var source = Entry.find(one, "getInstallSource");
        var by = Entry.field(cl.loadClass("com.android.server.pm.InstallSource"), "mInstallerPackageName");
        var all = Entry.find(many, "getPackageStates");
        var talked = Entry.find(c, "isImplicitlyQueryable", int.class, int.class);
        x.around(Entry.find(c, "shouldFilterApplication"), k -> {
            Object r = k.proceed();
            int uid = (int) k.getArg(1), app = uid % 100000;
            if (!on || Boolean.TRUE.equals(r) || app < 10000 || app > 19999 || !one.isInstance(k.getArg(3))) return r;
            Object who = k.getArg(2), whom = k.getArg(3);
            try {
                int to = (int) id.invoke(whom);
                if (to == app || to < 10000) return r;
                Boolean hide = known.get((long) app << 32 | to);
                if (hide == null) {
                    if (many.isInstance(who)) who = ((android.util.ArraySet<?>) all.invoke(who)).valueAt(0);
                    if (!one.isInstance(who)) return r;
                    String a = (String) name.invoke(who), b = (String) name.invoke(whom);
                    var mine = (Object[]) keys.invoke(signed.invoke(who));
                    hide = !(boolean) system.invoke(who) && !(boolean) system.invoke(whom) && !not.contains(a) && !home.contains(a) && !shared(a) && !shared(b)
                        && !a.equals(by.get(source.invoke(whom))) && !(mine != null && Arrays.equals(mine, (Object[]) keys.invoke(signed.invoke(whom))));
                    known.put((long) app << 32 | to, hide);
                }
                return hide && !(boolean) talked.invoke(k.getThisObject(), uid, (int) k.getArg(4) * 100000 + to) ? true : r;
            } catch (ReflectiveOperationException | RuntimeException e) {
                return r;
            }
        });
    }

    /** microG and the engine of web pages: others work through them. */
    private static boolean shared(String n) {
        return n.endsWith(".android.gms") || n.equals("com.google.android.gsf") || n.equals("com.android.vending") || n.startsWith("app.vanadium.");
    }

    /** Said of an app whichever way it came in; the store says it before. */
    private void virus(Context c, String app) throws Exception {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND);
        var m = c.getPackageManager();
        var p = m.getPackageInfo(app, android.content.pm.PackageManager.GET_PERMISSIONS);
        if ((p.applicationInfo.flags & android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0) return;
        String said = org.leafy.app.Virus.look(c, p, new java.io.File(p.applicationInfo.sourceDir), null);
        if (Integer.parseInt(said.split(" ")[0]) < 4) return;
        boolean pl = c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
        String title = p.applicationInfo.loadLabel(m) + (pl ? " wygląda jak wirus" : " looks like a virus");
        String text = pl ? "Zanim ją otworzysz, upewnij się, skąd pochodzi. Dotknij, aby ją usunąć" : "Before you open it, make sure where it comes from. Tap to remove it";
        var n = c.getSystemService(android.app.NotificationManager.class);
        n.createNotificationChannel(new android.app.NotificationChannel("leafy_virus", pl ? "Podejrzane aplikacje" : "Suspicious apps", android.app.NotificationManager.IMPORTANCE_HIGH));
        var go = new android.content.Intent(android.content.Intent.ACTION_DELETE, android.net.Uri.fromParts("package", app, null)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        n.notify("leafy_virus:" + app, 1, new android.app.Notification.Builder(c, "leafy_virus").setSmallIcon(android.R.drawable.stat_sys_warning).setContentTitle(title).setContentText(text)
            .setStyle(new android.app.Notification.BigTextStyle().bigText(text)).setAutoCancel(true).setContentIntent(android.app.PendingIntent.getActivity(c, app.hashCode(), go, android.app.PendingIntent.FLAG_IMMUTABLE)).build());
    }

    void started(Context c) {
        Prefs.onChange(() -> {
            on = Prefs.on("apps.apart");
            not = Arrays.asList(Prefs.get("apps.apart_not").split("[ ,]+"));
            known.clear();
        });
        // A home screen shows all there is.
        Runnable look = () -> x.quiet(() -> {
            Object r = c.getSystemService(Context.ROLE_SERVICE);
            home = List.copyOf((List<String>) Entry.find(r.getClass(), "getRoleHoldersAsUser", String.class, android.os.UserHandle.class).invoke(r, "android.app.role.HOME", android.os.Process.myUserHandle()));
            known.clear();
        });
        look.run();
        var f = new android.content.IntentFilter(android.content.Intent.ACTION_PACKAGE_ADDED);
        f.addAction(android.content.Intent.ACTION_PACKAGE_REMOVED);
        f.addDataScheme("package");
        c.registerReceiver(new android.content.BroadcastReceiver() { @Override public void onReceive(Context c, android.content.Intent i) {
            known.clear();
            String app = i.getData() == null ? null : i.getData().getSchemeSpecificPart();
            if (app != null && Prefs.on("apps.virus") && android.content.Intent.ACTION_PACKAGE_ADDED.equals(i.getAction()) && !app.startsWith("org.leafy.")) new Thread(() -> x.quiet(() -> virus(c, app)), "leafy-virus").start();
            if (app == null || !Prefs.on("net.new_off") || !android.content.Intent.ACTION_PACKAGE_ADDED.equals(i.getAction()) || i.getBooleanExtra(android.content.Intent.EXTRA_REPLACING, false) || app.startsWith("org.leafy.")) return;
            var b = new android.os.Bundle();
            String was = Prefs.get("net.blocked");
            if (Arrays.asList(was.split("[ ,]+")).contains(app)) return;
            b.putString("value", was.isEmpty() ? app : was + "," + app);
            c.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "put", "net.blocked", b);
        } }, f);
        x.quiet(() -> {
            Object r = c.getSystemService(Context.ROLE_SERVICE);
            Class<?> l = Class.forName("android.app.role.OnRoleHoldersChangedListener");
            Object ear = java.lang.reflect.Proxy.newProxyInstance(l.getClassLoader(), new Class<?>[] {l}, (p, m, a) -> switch (m.getName()) {
                case "onRoleHoldersChanged" -> { if ("android.app.role.HOME".equals(a[0])) look.run(); yield null; }
                case "hashCode" -> System.identityHashCode(p);
                case "equals" -> p == a[0];
                default -> "leafy";
            });
            Entry.find(r.getClass(), "addOnRoleHoldersChangedListenerAsUser").invoke(r, c.getMainExecutor(), ear, android.os.Process.myUserHandle());
        });
    }
}
