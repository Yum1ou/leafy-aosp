package org.leafy.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.FileNotFoundException;

/** Files of this app, readable by whoever gets their address with leave to read it. */
public final class Shared extends ContentProvider {
    static Uri of(Context c, File f) {
        String root = c.getDataDir().getPath(), out = android.os.Environment.getExternalStorageDirectory().getPath();
        // The shared storage under a name of its own.
        if (f.getPath().startsWith(out + "/")) return new Uri.Builder().scheme("content").authority(c.getPackageName() + ".files").path("/storage" + f.getPath().substring(out.length())).build();
        return new Uri.Builder().scheme("content").authority(c.getPackageName() + ".files").path(f.getPath().substring(root.length())).build();
    }

    private File file(Uri u) throws FileNotFoundException {
        try {
            String path = u.getPath();
            boolean out = path.startsWith("/storage/");
            File root = (out ? android.os.Environment.getExternalStorageDirectory() : getContext().getDataDir()).getCanonicalFile();
            File f = new File(root, out ? path.substring(8) : path).getCanonicalFile();
            if (f.toPath().startsWith(root.toPath())) return f;
        } catch (java.io.IOException e) {
            // As if it was not there.
        }
        throw new FileNotFoundException();
    }

    @Override public boolean onCreate() { return true; }
    @Override public ParcelFileDescriptor openFile(Uri u, String mode) throws FileNotFoundException { return ParcelFileDescriptor.open(file(u), ParcelFileDescriptor.parseMode(mode)); }
    @Override public String getType(Uri u) { return type(String.valueOf(u.getLastPathSegment())); }

    static String type(String n) {
        if (n.matches("(?i).*\\.(xapk|apks|apkm)")) return "application/apks";
        String t = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(n.substring(n.lastIndexOf('.') + 1).toLowerCase());
        return t == null ? "application/octet-stream" : t;
    }
    @Override public Cursor query(Uri u, String[] cols, String s, String[] a, String o) {
        try {
            File f = file(u);
            MatrixCursor c = new MatrixCursor(new String[] {"_display_name", "_size"});
            c.addRow(new Object[] {f.getName(), f.length()});
            return c;
        } catch (FileNotFoundException e) {
            return null;
        }
    }
    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
