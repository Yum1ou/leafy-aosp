package org.leafy.hooks;

import android.content.pm.ApplicationInfo;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.zip.ZipFile;

/** Which apps are Xposed modules. */
public final class Mods {
    /** By the file, whose name is another after an update. */
    private static final Map<String, Boolean> KNOWN = new ConcurrentHashMap<>();

    /** @param a with its meta-data */
    public static boolean is(ApplicationInfo a) {
        if (a == null || a.sourceDir == null || (a.flags & ApplicationInfo.FLAG_SYSTEM) != 0 || a.packageName.startsWith("org.leafy.")) return false;
        if (a.metaData != null && (a.metaData.containsKey("xposedmodule") || a.metaData.containsKey("xposedminversion"))) return true;
        return KNOWN.computeIfAbsent(a.sourceDir, f -> {
            try (ZipFile z = new ZipFile(f)) { return z.getEntry("META-INF/xposed/java_init.list") != null; } catch (java.io.IOException e) { return false; }
        });
    }

    private Mods() {}
}
