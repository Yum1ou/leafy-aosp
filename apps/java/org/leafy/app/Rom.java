package org.leafy.app;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** Games of old consoles as apps: the file goes to Download/Games, its icon to
 *  the home screen, and a tap opens it in an emulator the phone has. */
public final class Rom extends Activity {
    /** Name, ending, sign on the icon, RetroArch's core, and the emulators, the best first. */
    private record Kind(String name, String ends, String sign, String core, String... apps) {}

    private static final String LEMUROID = "com.swordfish.lemuroid", RETRO = "com.retroarch", RETRO64 = "com.retroarch.aarch64";
    private static final Kind[] KINDS = {
        new Kind("NES", "nes fds", "NES", "fceumm", RETRO64, RETRO, LEMUROID),
        new Kind("Super Nintendo", "sfc smc", "SNES", "snes9x", RETRO64, RETRO, LEMUROID),
        new Kind("Game Boy", "gb gbc", "GB", "gambatte", "it.dbtecno.pizzaboypro", "it.dbtecno.pizzaboy", RETRO64, RETRO, LEMUROID),
        new Kind("Game Boy Advance", "gba", "GBA", "mgba", "it.dbtecno.pizzaboygbapro", "it.dbtecno.pizzaboygba", RETRO64, RETRO, LEMUROID),
        new Kind("Nintendo DS", "nds", "DS", "melonds", "me.magnum.melonds", "com.dsemu.drastic", RETRO64, RETRO, LEMUROID),
        new Kind("Nintendo 3DS", "3ds cia cci", "3DS", "citra", "org.azahar_emu.azahar", "io.github.lime3ds.android", "org.citra.citra_emu"),
        new Kind("Nintendo 64", "n64 z64 v64", "N64", "mupen64plus_next_gles3", "org.mupen64plusae.v3.fzurita", RETRO64, RETRO, LEMUROID),
        new Kind("Sega", "md gen smd sms gg", "SEGA", "genesis_plus_gx", RETRO64, RETRO, LEMUROID),
        new Kind("PSP", "cso pbp", "PSP", "ppsspp", "org.ppsspp.ppssppgold", "org.ppsspp.ppsspp", RETRO64, RETRO),
        new Kind("GameCube, Wii", "gcm wbfs rvz wad", "Wii", "dolphin", "org.dolphinemu.dolphinemu"),
        new Kind("PlayStation", "chd cue", "PS1", "pcsx_rearmed", "com.github.stenzek.duckstation", RETRO64, RETRO, LEMUROID),
        new Kind("PlayStation 2", "", "PS2", "", "xyz.aethersx2.android"),
        new Kind("PlayStation 3", "pkg", "PS3", "", "aenu.aps3e", "net.rpcsx"),
        new Kind("Xbox", "xiso", "Xbox", "", "com.izzy2lost.x1box"),
        new Kind("Flash", "swf", "Flash", "", "rs.ruffle"),
        new Kind("Windows", "exe msi", "Win", "", "com.winlator", "com.winlator.cmod", "app.gamenative"),
    };

    private static String ending(String name) { return name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT); }

    private static Kind by(String name) {
        for (Kind k : KINDS) if (java.util.Arrays.asList(k.ends.split(" ")).contains(ending(name)) && name.indexOf('.') > 0) return k;
        return null;
    }

    private static Kind called(String sign) {
        for (Kind k : KINDS) if (k.sign.equals(sign)) return k;
        return null;
    }

    /** Whether an address or a file's name looks like a game of theirs. */
    static boolean is(String name) { return name != null && (by(name) != null || ending(name).equals("iso")); }

    /** A disc says itself what it is for. */
    private static Kind disc(File f) throws IOException {
        byte[] b = new byte[(int) Math.min(f.length(), 4 << 20)];
        try (RandomAccessFile r = new RandomAccessFile(f, "r")) { r.readFully(b); }
        if (b.length < 0x9000) return null;
        int gc = java.nio.ByteBuffer.wrap(b).getInt(0x1C), wii = java.nio.ByteBuffer.wrap(b).getInt(0x18);
        if (gc == 0xC2339F3D || wii == 0x5D1C9EA3) return called("Wii");
        if (new String(b, 0x800, 12, StandardCharsets.ISO_8859_1).equals("PlayStation3")) return called("PS3");
        String who = new String(b, 0x8008, 32, StandardCharsets.ISO_8859_1);
        if (who.startsWith("PSP GAME")) return called("PSP");
        if (b.length > 0x10014 && new String(b, 0x10000, 20, StandardCharsets.ISO_8859_1).equals("MICROSOFT*XBOX*MEDIA")) return called("Xbox");
        if (who.startsWith("PLAYSTATION")) return called(new String(b, StandardCharsets.ISO_8859_1).contains("BOOT2") ? "PS2" : "PS1");
        return null;
    }

    /** Keeps the file and asks for an icon; says the game's name. */
    static String add(Context c, File f, String name) throws IOException {
        File out = null;
        try {
            if (ending(name).equals("zip")) {
                try (ZipFile z = new ZipFile(f)) {
                    ZipEntry best = null;
                    for (var e = z.entries(); e.hasMoreElements(); ) { ZipEntry x = e.nextElement(); if (!x.isDirectory() && is(x.getName()) && (best == null || x.getSize() > best.getSize())) best = x; }
                    if (best == null) throw new IOException(Part.say("There is no game in it that is known here", "Nie ma w nim gry, którą tu znam"));
                    out = new File(c.getCacheDir(), "rom");
                    try (InputStream in = z.getInputStream(best); OutputStream o = new java.io.FileOutputStream(out)) { in.transferTo(o); }
                    f = out;
                    name = best.getName().substring(best.getName().lastIndexOf('/') + 1);
                }
            }
            Kind k = ending(name).equals("iso") ? disc(f) : by(name);
            if (k == null) throw new IOException(Part.say("Not a game known here", "Nie znam takiej gry"));
            String title = name.substring(0, name.lastIndexOf('.')).replaceAll("\\s*[(\\[][^)\\]]*[)\\]]", "").replace('_', ' ').trim();
            if (title.isEmpty()) title = name;
            ContentResolver r = c.getContentResolver();
            ContentValues v = new ContentValues();
            v.put(MediaStore.Downloads.DISPLAY_NAME, name);
            v.put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream");
            v.put(MediaStore.Downloads.RELATIVE_PATH, "Download/Games/" + k.name.replace(",", ""));
            v.put(MediaStore.Downloads.IS_PENDING, 1);
            Uri to = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
            if (to == null) throw new IOException(Part.say("No room for it", "Nie ma na nią miejsca"));
            try (InputStream in = new FileInputStream(f); OutputStream o = r.openOutputStream(to)) {
                in.transferTo(o);
            } catch (IOException e) {
                r.delete(to, null, null);
                throw e;
            }
            v.clear();
            v.put(MediaStore.Downloads.IS_PENDING, 0);
            r.update(to, v, null, null);
            Intent open = new Intent(Intent.ACTION_VIEW, to, c, Rom.class).putExtra("kind", k.sign);
            c.getSystemService(ShortcutManager.class).requestPinShortcut(new ShortcutInfo.Builder(c, "rom:" + to.getLastPathSegment()).setShortLabel(title).setIcon(Icon.createWithAdaptiveBitmap(sign(k.sign))).setIntent(open).build(), null);
            return title;
        } finally {
            if (out != null) out.delete();
        }
    }

    private static Bitmap sign(String text) {
        Bitmap b = Bitmap.createBitmap(216, 216, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        c.drawColor(0xff2b2f45);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(0xffdfe3ff);
        p.setTypeface(Typeface.create(Typeface.DEFAULT, 800, false));
        p.setTextAlign(Paint.Align.CENTER);
        p.setTextSize(64);
        // Inside the part every shape of icons leaves.
        p.setTextSize(Math.min(64, 64 * 118 / p.measureText(text)));
        c.drawText(text, 108, 108 - (p.ascent() + p.descent()) / 2, p);
        return b;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Kind k = called(String.valueOf(getIntent().getStringExtra("kind")));
        Uri u = getIntent().getData();
        if (k != null && u != null && !play(k, u)) lacking(k);
        finish();
    }

    private boolean play(Kind k, Uri u) {
        for (String app : k.apps) {
            try { getPackageManager().getPackageInfo(app, 0); } catch (PackageManager.NameNotFoundException e) { continue; }
            Intent i = new Intent(Intent.ACTION_VIEW).setDataAndType(u, "application/octet-stream").setPackage(app).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
            // Some are asked in their own way.
            switch (app) {
                case "org.dolphinemu.dolphinemu" -> i.setAction(Intent.ACTION_MAIN).setClassName(app, app + ".ui.main.MainActivity").putExtra("AutoStartFile", u.toString());
                case "com.github.stenzek.duckstation", "xyz.aethersx2.android" -> i.setAction(Intent.ACTION_MAIN).setClassName(app, app + ".EmulationActivity").putExtra("bootPath", u.toString());
                case "me.magnum.melonds" -> i.setAction("me.magnum.melonds.LAUNCH_ROM").setClassName(app, app + ".ui.emulator.EmulatorActivity").putExtra("uri", u.toString());
                case "rs.ruffle" -> i.setDataAndType(u, "application/x-shockwave-flash");
                case RETRO, RETRO64 -> {
                    String path = path(u);
                    if (path == null || k.core.isEmpty()) continue;
                    i = new Intent(Intent.ACTION_MAIN).setClassName(app, "com.retroarch.browser.retroactivity.RetroActivityFuture").putExtra("ROM", path)
                        .putExtra("LIBRETRO", "/data/data/" + app + "/cores/" + k.core + "_libretro_android.so").putExtra("CONFIGFILE", "/storage/emulated/0/Android/data/" + app + "/files/retroarch.cfg").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                }
                default -> {}
            }
            try {
                grantUriPermission(app, u, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(i);
                return true;
            } catch (android.content.ActivityNotFoundException | SecurityException e) {
                // It takes no files from others: opened itself, it finds the game in its folder.
                Intent own = getPackageManager().getLaunchIntentForPackage(app);
                if (own != null) {
                    android.widget.Toast.makeText(this, Part.say("Choose the folder Download/Games in it", "Wskaż w nim folder Download/Games"), android.widget.Toast.LENGTH_LONG).show();
                    startActivity(own);
                    return true;
                }
            }
        }
        return false;
    }

    private String path(Uri u) {
        try (var c = getContentResolver().query(u, new String[] {"_data"}, null, null, null)) { return c != null && c.moveToFirst() ? c.getString(0) : null; }
    }

    /** No emulator yet: the store shows one that is open, where there is one. */
    private void lacking(Kind k) {
        String open = switch (k.sign) { case "PSP" -> "org.ppsspp.ppsspp"; case "Wii" -> "org.dolphinemu.dolphinemu"; case "Flash" -> "rs.ruffle"; case "NES", "SNES", "GB", "GBA", "DS", "N64", "SEGA", "PS1" -> LEMUROID; default -> ""; };
        android.widget.Toast.makeText(this, k.name + ": " + (open.isEmpty() ? Part.say("needs an emulator: ", "potrzebny jest emulator: ") + k.apps[0] : Part.say("it needs this emulator", "potrzebny jest ten emulator")), android.widget.Toast.LENGTH_LONG).show();
        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=" + (open.isEmpty() ? k.apps[0] : open)), this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
}
