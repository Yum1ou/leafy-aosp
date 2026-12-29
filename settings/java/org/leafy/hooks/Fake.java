package org.leafy.hooks;

import android.content.ContentProvider;
import android.net.Uri;
import android.os.Bundle;
import android.os.CancellationSignal;
import java.lang.reflect.Method;

/** Apps on a list get true answers with nothing in them: no contacts, no calls, no pictures. */
final class Fake {
    private static volatile boolean late;
    private final Entry x;

    Fake(Entry x) { this.x = x; }

    void install(ClassLoader cl, String pkg) {
        boolean people = pkg.equals("com.android.providers.contacts");
        String list = people ? "fake.contacts" : "fake.files";
        String[] from = people ? new String[] {"com.android.providers.contacts.ContactsProvider2", "com.android.providers.contacts.CallLogProvider"} : new String[] {"com.android.providers.media.MediaProvider"};
        for (String name : from) x.part(name, () -> {
            Class<?> c = cl.loadClass(name);
            // Asked with conditions that nothing meets, so the columns stay right.
            for (Method m : c.getDeclaredMethods()) {
                if (!m.getName().equals("query")) continue;
                Class<?>[] p = m.getParameterTypes();
                if ((p.length == 5 || p.length == 6 && p[5] == CancellationSignal.class) && p[2] == String.class && p[3] == String[].class) x.around(m, k -> {
                    if (!on(k.getThisObject(), list)) return k.proceed();
                    Object[] a = k.getArgs().toArray();
                    a[2] = none((String) a[2]);
                    return k.proceed(a);
                });
                if (p.length == 4 && p[0] == Uri.class && p[2] == Bundle.class) x.around(m, k -> {
                    if (!on(k.getThisObject(), list)) return k.proceed();
                    Object[] a = k.getArgs().toArray();
                    // Its own pictures stay its own.
                    Bundle b = a[2] == null ? new Bundle() : new Bundle((Bundle) a[2]);
                    String mine = people ? "0" : "owner_package_name='" + ((ContentProvider) k.getThisObject()).getCallingPackage() + "'", was = b.getString("android:query-arg-sql-selection");
                    b.putString("android:query-arg-sql-selection", was == null || was.isEmpty() ? mine : "(" + mine + ") AND (" + was + ")");
                    a[2] = b;
                    return k.proceed(a);
                });
            }
        });
    }

    private static String none(String was) { return was == null || was.isEmpty() ? "0" : "(0) AND (" + was + ")"; }

    private static boolean on(Object provider, String list) {
        // Who asks first may be the reason this process started: the list comes a moment later.
        for (int i = 0; i < 150 && !Prefs.settled && !late; i++) android.os.SystemClock.sleep(10);
        late = true;
        String all = Prefs.get(list);
        if (all.isEmpty()) return false;
        String who = ((ContentProvider) provider).getCallingPackage();
        if (who == null) return false;
        for (String a : all.split(",")) if (a.trim().equals(who)) return true;
        return false;
    }
}
