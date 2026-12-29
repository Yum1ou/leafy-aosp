package org.leafy.hooks;

import android.app.Application;
import android.content.Context;
import io.github.libxposed.api.XposedModule;
import io.github.libxposed.api.XposedModuleInterface;
import java.lang.reflect.Executable;
import java.lang.reflect.Field;
import java.lang.reflect.Method;

/**
 * LeafyAOSP inside Android's own processes. Every hook stands alone: when a
 * version of Android has no such method, that one setting does nothing and the
 * rest goes on.
 */
public final class Entry extends XposedModule {
    static final String TAG = "LeafyHooks";

    private static boolean there;

    interface Around { Object run(io.github.libxposed.api.XposedInterface.Chain c) throws Throwable; }
    interface After { void run(Object self, Object[] args, Object result) throws Throwable; }
    interface Setup { void run() throws Throwable; }

    @Override
    public void onPackageReady(XposedModuleInterface.PackageReadyParam p) {
        ClassLoader cl = p.getClassLoader();
        // A change of theme makes Android "load" the package again, with an
        // empty class loader: only the one with the code counts, once.
        // Any other app was let in by the user, to be put on glass.
        if (!there && p.isFirstPackage() && !p.getPackageName().matches("(com\\.(google\\.)?android|org\\.leafy|android)(\\..*)?")) {
            there = true;
            whenStarted(c -> new Tint(this).begin(c));
            return;
        }
        if (there || !has(cl, switch (p.getPackageName()) {
            case "com.android.systemui" -> "com.android.systemui.statusbar.phone.PhoneStatusBarView";
            case "com.android.settings" -> "com.android.settings.homepage.SettingsHomepageActivity";
            case "com.android.launcher3" -> "com.android.launcher3.BubbleTextView";
            // One process holds many of Android's stores: only these two count.
            case "com.android.providers.contacts" -> "com.android.providers.contacts.ContactsProvider2";
            case "com.android.providers.media.module", "com.google.android.providers.media.module" -> "com.android.providers.media.MediaProvider";
            case "com.android.permissioncontroller", "com.android.packageinstaller", "com.android.intentresolver" -> "java.lang.Object";
            default -> "none";
        })) return;
        there = true;
        switch (p.getPackageName()) {
            case "com.android.systemui" -> {
                // Its other processes (screenshots, crop) show none of this.
                if (!"com.android.systemui".equals(Application.getProcessName())) return;
                whenStarted(c -> Prefs.start(c, true));
                new SystemUi(this, cl).install();
            }
            case "com.android.settings" -> {
                whenStarted(c -> Prefs.start(c, true));
                part("search", new Pages(this)::install);
                part("battery", () -> new Cell(this).install(cl));
                part("gauges", () -> new Gauge(this).install(cl));
                new Glass(this).install();
            }
            case "com.android.launcher3" -> {
                Home home = new Home(this, cl);
                whenStarted(c -> {
                    Prefs.start(c, true);
                    home.started();
                });
                home.install();
            }
            case "com.android.providers.contacts", "com.android.providers.media.module", "com.google.android.providers.media.module" -> {
                whenStarted(c -> Prefs.start(c, false));
                new Fake(this).install(cl, p.getPackageName());
            }
            // The rest of the scope only asks questions.
            default -> {
                whenStarted(c -> Prefs.start(c, true));
                new Glass(this).install();
            }
        }
    }

    @Override
    public void onSystemServerStarting(XposedModuleInterface.SystemServerStartingParam p) {
        new Core(this, p.getClassLoader()).install();
    }

    private static boolean has(ClassLoader cl, String name) {
        try {
            Class.forName(name, false, cl);
            return true;
        } catch (ClassNotFoundException e) {
            return false;
        }
    }

    private void whenStarted(java.util.function.Consumer<Context> f) {
        part("start", () -> before(find(android.app.Instrumentation.class, "callApplicationOnCreate", Application.class), (self, a, r) -> f.accept((Context) a[0])));
    }

    /** Set one thing up; what goes wrong in it stays in it. */
    void part(String name, Setup s) {
        try {
            s.run();
        } catch (Throwable t) {
            log(android.util.Log.WARN, TAG, name + ": not in this Android", t);
        }
    }

    void around(Executable m, Around f) {
        hook(m).intercept(f::run);
    }

    void before(Executable m, After f) {
        hook(m).intercept(c -> {
            quiet(() -> f.run(c.getThisObject(), c.getArgs().toArray(), null));
            return c.proceed();
        });
    }

    void after(Executable m, After f) {
        hook(m).intercept(c -> {
            Object r = c.proceed();
            quiet(() -> f.run(c.getThisObject(), c.getArgs().toArray(), r));
            return r;
        });
    }

    /** A fault of ours must never be a fault of Android's. */
    void quiet(Setup s) {
        try {
            s.run();
        } catch (Throwable t) {
            log(android.util.Log.WARN, TAG, "hook", t);
        }
    }

    /** A hand whose mistakes stay in the log: in the system server any other would take the whole phone down. */
    static android.os.Handler steady(android.os.Looper l) {
        return new android.os.Handler(l) {
            @Override public void dispatchMessage(android.os.Message m) {
                try {
                    super.dispatchMessage(m);
                } catch (Throwable t) {
                    android.util.Log.w(TAG, "hook", t);
                }
            }
        };
    }

    /** By name and, when given, parameters; looks through the parents. */
    static Method find(Class<?> c, String name, Class<?>... args) throws NoSuchMethodException {
        for (Class<?> k = c; k != null; k = k.getSuperclass()) {
            for (Method m : k.getDeclaredMethods()) {
                if (m.getName().equals(name) && (args.length == 0 || java.util.Arrays.equals(m.getParameterTypes(), args))) {
                    m.setAccessible(true);
                    return m;
                }
            }
        }
        throw new NoSuchMethodException(c.getName() + "." + name);
    }

    static Field field(Class<?> c, String name) throws NoSuchFieldException {
        for (Class<?> k = c; k != null; k = k.getSuperclass()) {
            try {
                Field f = k.getDeclaredField(name);
                f.setAccessible(true);
                return f;
            } catch (NoSuchFieldException e) {
                // Maybe its parent's.
            }
        }
        throw new NoSuchFieldException(c.getName() + "." + name);
    }
}
