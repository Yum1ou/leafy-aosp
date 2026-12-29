package org.leafy.app;

import android.os.Bundle;
import android.view.WindowManager;

/** The browser's private window: a process and a WebView folder of its own, emptied at the end. */
public final class Secret extends MainActivity {
    private static boolean set;

    @Override
    protected void onCreate(Bundle state) {
        if (!set) android.webkit.WebView.setDataDirectorySuffix("private");
        set = true;
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        super.onCreate(state);
    }
}
