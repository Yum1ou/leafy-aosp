package org.leafy.hooks;

import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.content.pm.SigningInfo;
import android.os.Binder;
import java.lang.reflect.Method;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Base64;
import java.util.HexFormat;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/** Apps that only look whether Google Play is here find it; microG, when it is
 *  here, is taken for the real one. Nothing answers in place of Google. */
final class Play {
    private static final String STORE = "com.android.vending", SERVICES = "com.google.android.gms", FRAME = "com.google.android.gsf";
    /** The certificate of Google's own apps: public, in each of them. */
    private static final String GOOGLE =
        "MIIEQzCCAyugAwIBAgIJAMLgh0ZkSjCNMA0GCSqGSIb3DQEBBAUAMHQxCzAJBgNVBAYTAlVTMRMwEQYDVQQIEwpDYWxpZm9ybmlhMRYwFAYDVQQHEw1Nb3VudGFpbiBWaWV3MRQwEgYDVQQKEwtHb2" +
        "9nbGUgSW5jLjEQMA4GA1UECxMHQW5kcm9pZDEQMA4GA1UEAxMHQW5kcm9pZDAeFw0wODA4MjEyMzEzMzRaFw0zNjAxMDcyMzEzMzRaMHQxCzAJBgNVBAYTAlVTMRMwEQYDVQQIEwpDYWxpZm9ybmlh" +
        "MRYwFAYDVQQHEw1Nb3VudGFpbiBWaWV3MRQwEgYDVQQKEwtHb29nbGUgSW5jLjEQMA4GA1UECxMHQW5kcm9pZDEQMA4GA1UEAxMHQW5kcm9pZDCCASAwDQYJKoZIhvcNAQEBBQADggENADCCAQgCgg" +
        "EBAKtWLgDYO6IIrgqWbxJOKdoR8qtW0I9Y4sypEwPpt1TTcvZApxsdyxMJZ2JORland2qSGT2y5b+3JKkedxiLDmpHpDsz2WCbdxgxRczfey5YZnTJ4VZbH0xqWVW/8lGmPav5xVwnIiJS6HXk+BVK" +
        "ZF+JcWjAsb/GEuq/eFdpuzSqeYTcfi6idkyugwfYwXFU1+5fZKUaRKYCwkkFQVfcAs1fXA5V+++FGfvjJ/CxURaSxaBvGdGDhfXE28LWuT9ozCl5xw4Yq5OGazvV24mZVSoOO0yZ31j7kYvtwYK6Ne" +
        "ADwbSxDdJEqO4k//0zOHKrUiGYXtqw/A0LFFtqoZKFjnkCAQOjgdkwgdYwHQYDVR0OBBYEFMd9jMIhF1Ylmn/Tgt9r45jk14alMIGmBgNVHSMEgZ4wgZuAFMd9jMIhF1Ylmn/Tgt9r45jk14aloXik" +
        "djB0MQswCQYDVQQGEwJVUzETMBEGA1UECBMKQ2FsaWZvcm5pYTEWMBQGA1UEBxMNTW91bnRhaW4gVmlldzEUMBIGA1UEChMLR29vZ2xlIEluYy4xEDAOBgNVBAsTB0FuZHJvaWQxEDAOBgNVBAMTB0" +
        "FuZHJvaWSCCQDC4IdGZEowjTAMBgNVHRMEBTADAQH/MA0GCSqGSIb3DQEBBAUAA4IBAQBt0lLO74UwLDYKqs6Tm8/yzKkEu116FmH4rkaymUIE0P9KaMftGlMexFlaYjzmB2OxZyl6euNXEsQH8gjw" +
        "yxCUKRJNexBiGcCEyj6z+a1fuHHvkiaai+KL8W1EyNmgjmyy8AW7P+LLlkR+ho5zEHatRbM/YAnqGcFh5iZBqpknHf1SKMXFh4dd239FJ1jWYfbMDMy3NS5CTMQ2XFI1MvcyUTdZPErjQfTbQe3aDQ" +
        "sQcafEQPD+nqActifKZ0Np0IS9L9kR/wbNvyz6ENwPiTrjV2KRkEjH78ZMcUQXg0L3BYHJ3lc69Vs5Ddf9uUGGMYldX3WfMBEmh/9iFBDAaTCK";
    /** Who signs microG. */
    private static final String MICROG = "9bd06727e62796c0130eb6dab39b73157451582cbd138e86c468acc395d14165";
    private final Entry x;
    private final ClassLoader cl;
    private final Signature google = new Signature(Base64.getDecoder().decode(GOOGLE));
    /** Apps of the user's, by number; the system, stores and Leafy are told the truth. */
    private final Map<Integer, String> names = new ConcurrentHashMap<>();
    private Method namesOf, infoOf;

    Play(Entry x, ClassLoader cl) {
        this.x = x;
        this.cl = cl;
    }

    void install() throws Throwable {
        Class<?> engine = cl.loadClass("com.android.server.pm.ComputerEngine");
        namesOf = Entry.find(engine, "getPackagesForUid", int.class);
        infoOf = Entry.find(engine, "getApplicationInfo", String.class, long.class, int.class);
        x.around(Entry.find(engine, "getPackageInfoInternal", String.class, long.class, long.class, int.class, int.class), c -> {
            String app = (String) c.getArg(0);
            Object r = c.proceed();
            if (!ours(app)) return r;
            if (r instanceof PackageInfo p) return microg(p) && ordinary(c.getThisObject(), (Integer) c.getArg(3)) != null ? signed(p, (Long) c.getArg(2)) : r;
            return pretend(c.getThisObject(), (Integer) c.getArg(3)) ? made(app, (Long) c.getArg(2)) : r;
        });
        x.around(Entry.find(engine, "getApplicationInfoInternal", String.class, long.class, int.class, int.class), c -> {
            String app = (String) c.getArg(0);
            Object r = c.proceed();
            return r == null && ours(app) && pretend(c.getThisObject(), (Integer) c.getArg(2)) ? about(app) : r;
        });
    }

    private static boolean ours(String app) { return STORE.equals(app) || SERVICES.equals(app) || FRAME.equals(app); }

    /** The name of the app that asks; null for those that must know the truth. */
    private String ordinary(Object engine, int uid) {
        if (uid % 100000 < 10000) return null;
        String n = names.computeIfAbsent(uid, u -> {
            long id = Binder.clearCallingIdentity();
            try {
                String[] all = (String[]) namesOf.invoke(engine, u);
                if (all == null || all.length == 0) return "";
                ApplicationInfo i = (ApplicationInfo) infoOf.invoke(engine, all[0], 0L, u / 100000);
                boolean system = i != null && (i.flags & ApplicationInfo.FLAG_SYSTEM) != 0;
                return system || all[0].startsWith("org.leafy.") || all[0].startsWith("org.fdroid.") || all[0].startsWith("com.aurora.") || ours(all[0]) ? "" : all[0];
            } catch (ReflectiveOperationException e) {
                return "";
            } finally {
                Binder.restoreCallingIdentity(id);
            }
        });
        return n.isEmpty() ? null : n;
    }

    private boolean pretend(Object engine, int uid) {
        if (!Prefs.on("apps.play")) return false;
        String who = ordinary(engine, uid);
        return who != null && !Arrays.asList(Prefs.get("apps.play_not").split(",")).contains(who);
    }

    private boolean microg(PackageInfo p) {
        try {
            Signature[] s = p.signatures != null ? p.signatures : p.signingInfo != null ? p.signingInfo.getApkContentsSigners() : null;
            return s != null && s.length > 0 && MICROG.equals(HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(s[0].toByteArray())));
        } catch (java.security.NoSuchAlgorithmException e) {
            return false;
        }
    }

    private PackageInfo signed(PackageInfo p, long flags) throws ReflectiveOperationException {
        if ((flags & PackageManager.GET_SIGNATURES) != 0) p.signatures = new Signature[] {google};
        if ((flags & PackageManager.GET_SIGNING_CERTIFICATES) != 0) {
            Class<?> d = Class.forName("android.content.pm.SigningDetails");
            var details = d.getDeclaredConstructor(Signature[].class, int.class);
            var info = SigningInfo.class.getDeclaredConstructor(d);
            details.setAccessible(true);
            info.setAccessible(true);
            // 3: signed as the third scheme says.
            p.signingInfo = info.newInstance(details.newInstance(new Signature[] {google}, 3));
        }
        return p;
    }

    private PackageInfo made(String app, long flags) throws ReflectiveOperationException {
        PackageInfo p = new PackageInfo();
        p.packageName = app;
        p.applicationInfo = about(app);
        p.versionName = switch (app) {
            case STORE -> "49.8.21-29 [0] [PR] 840000000";
            case SERVICES -> "26.40.34 (260400-840000000)";
            default -> "17";
        };
        p.setLongVersionCode(code(app));
        p.firstInstallTime = 1230768000000L;
        p.lastUpdateTime = System.currentTimeMillis() - 5 * 86400000L;
        return signed(p, flags);
    }

    private static long code(String app) {
        return switch (app) {
            case STORE -> 84982130L;
            case SERVICES -> 264034035L;
            default -> 37L;
        };
    }

    private static ApplicationInfo about(String app) {
        ApplicationInfo i = new ApplicationInfo();
        i.packageName = i.processName = app;
        i.enabled = true;
        i.flags = ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_INSTALLED | ApplicationInfo.FLAG_HAS_CODE | ApplicationInfo.FLAG_UPDATED_SYSTEM_APP;
        i.targetSdkVersion = 36;
        i.uid = 10199;
        try {
            Entry.field(ApplicationInfo.class, "longVersionCode").setLong(i, code(app));
        } catch (ReflectiveOperationException e) {
            // Only the package says it, then.
        }
        i.sourceDir = i.publicSourceDir = "/product/priv-app/" + (app.equals(STORE) ? "Phonesky/Phonesky" : app.equals(SERVICES) ? "PrebuiltGmsCore/PrebuiltGmsCore" : "GoogleServicesFramework/GoogleServicesFramework") + ".apk";
        i.dataDir = "/data/user/0/" + app;
        return i;
    }
}
