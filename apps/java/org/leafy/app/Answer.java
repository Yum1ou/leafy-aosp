package org.leafy.app;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;

/** The same window, opened by another app that waits for an answer: a file, a
 *  picture, a contact. (Android gives none to a window that has a task of its own.) */
public final class Answer extends MainActivity {
    static boolean picks(Intent i) { return i != null && (Intent.ACTION_PICK.equals(i.getAction()) || Intent.ACTION_GET_CONTENT.equals(i.getAction())); }

    /** Is it what the other app asked for? */
    static boolean fits(Intent asked, String type) {
        String[] more = asked.getStringArrayExtra(Intent.EXTRA_MIME_TYPES);
        if (more == null) more = new String[] {asked.getType()};
        for (String m : more) {
            if (m == null || m.equals("*/*") || m.startsWith("vnd.android.cursor.") || m.equalsIgnoreCase(type)) return true;
            if (m.endsWith("/*") && type.startsWith(m.substring(0, m.length() - 1))) return true;
        }
        return false;
    }

    /** Several at once: Android's own window can do that, ours cannot. */
    boolean passed() {
        Intent i = getIntent();
        if (!picks(i) || !i.getBooleanExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)) return false;
        Intent on = new Intent(i).setComponent(null).setPackage(null);
        for (var r : getPackageManager().queryIntentActivities(on, 0)) {
            if (r.activityInfo.packageName.startsWith("org.leafy.") || !r.activityInfo.exported) continue;
            startActivity(on.setClassName(r.activityInfo.packageName, r.activityInfo.name).addFlags(Intent.FLAG_ACTIVITY_FORWARD_RESULT));
            finish();
            return true;
        }
        return false;
    }

    static void give(Activity a, Uri u) {
        Intent back = new Intent().setData(u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        back.setClipData(android.content.ClipData.newRawUri("", u));
        a.runOnUiThread(() -> { a.setResult(RESULT_OK, back); a.finish(); });
    }
}
