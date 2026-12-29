package org.leafy.app;

import android.app.Activity;
import android.content.pm.LauncherApps;
import android.os.Bundle;

/** Another app asks for an icon on the home screen: it gets one. */
public final class Pin extends Activity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        LauncherApps.PinItemRequest r = getSystemService(LauncherApps.class).getPinItemRequest(getIntent());
        if (r != null && r.isValid() && r.getRequestType() == LauncherApps.PinItemRequest.REQUEST_TYPE_SHORTCUT) {
            android.content.pm.ShortcutInfo s = r.getShortcutInfo();
            if (r.accept()) {
                Home.pinned("pin:" + s.getPackage() + "/" + Home.key(s));
                android.widget.Toast.makeText(this, Part.say("On the home screen: ", "Na ekranie głównym: ") + s.getShortLabel(), android.widget.Toast.LENGTH_SHORT).show();
            }
        }
        finish();
    }
}
