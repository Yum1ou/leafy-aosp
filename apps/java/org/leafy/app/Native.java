package org.leafy.app;

import android.view.Surface;

/** The Rust side (apps/host/src/lib.rs). Every call only leaves a message. */
final class Native {
    static {
        try {
            System.loadLibrary("leafy");
        } catch (UnsatisfiedLinkError e) {
            // The apps of the module share one, next to the home screen.
            System.load("/system_ext/priv-app/LeafyHome/libleafy.so");
        }
    }

    static native long start(Object activity, String app, String file, String[] dirs);
    static native void stop(long app);
    /** The Clock app without its window; see Alarms. */
    static native byte[] figure(byte[] rgba, int w, int h);
    /** Frames laid over each other into one picture; see photo.rs. */
    static native long burst(int w, int h);
    static native boolean burstAdd(long burst, java.nio.ByteBuffer y, int ys, int yp, java.nio.ByteBuffer u, int us, int up, java.nio.ByteBuffer v, int vs, int vp);
    static native long burstSize(long burst);
    /** Frees the burst too. */
    static native boolean burstEnd(long burst, android.graphics.Bitmap to, float gain, float most, float blur, int turn);
    static native void burstDrop(long burst);
    static native String words(String data, String config, String song);
    static native String clock(String data, String lang, int what, String set);
    static native void surface(long app, Surface surface);
    static native void size(long app, int w, int h, float density, int l, int t, int r, int b);
    static native void touch(long app, int id, int tip, float x, float y);
    static native void text(long app, String s);
    static native void file(long app, String path);
    /** Something its Part knows happened. */
    static native void tell(long app, String what);
    static native void key(long app, int sym, boolean ctrl, boolean shift);
    static native void back(long app);
    static native void look(long app);
    /** The column on the screen that scrolls: its edges, where it stands, how far it goes. */
    static native float[] page();
    static native void pageTo(float at);
    static native void pageForget();
    static native void visible(long app, boolean on);

    private Native() {}
}
