package org.leafy.app;

import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.PixelFormat;
import android.graphics.drawable.GradientDrawable;
import android.inputmethodservice.InputMethodService;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.ImageView;
import android.widget.PopupWindow;
import java.io.File;
import java.util.Locale;

/** LeafyUI's keyboard as Android's. Words typed stay on the phone, and only when they may; nothing is sent. */
public final class Keyboard extends InputMethodService implements SurfaceHolder.Callback {
    private static final float HEIGHT = 252;
    private long app;
    private Keys keys;
    private File config;
    private int w, h, bottom;
    private float size = 1;
    private int strip;
    private boolean gap = true, faces, offers, clips = true, tools, digits;
    /** Copied lately, the newest first: only in memory, for an hour. */
    private final java.util.ArrayList<String> past = new java.util.ArrayList<>();
    private final java.util.HashMap<String, Long> when = new java.util.HashMap<>();
    private String code, copied;
    private long codeAt, copiedAt, usedAt;
    private boolean watched;
    private PopupWindow over;
    private ImageView letter;

    @Override
    public void onCreate() {
        super.onCreate();
        config = new File(getFilesDir(), "config/leafyui/leafy.conf");
        Look.write(this, Look.settings(this), config);
        String locale = Locale.getDefault().toLanguageTag().replace('-', '_') + ".UTF-8";
        String files = getFilesDir().getPath(), cache = getCacheDir().getPath();
        app = Native.start(this, "keyboard", "", new String[] {files, files + "/config", files + "/data", cache, cache, cache, locale, java.util.TimeZone.getDefault().getID()});
        // Only Android's own bars know of codes in messages.
        registerReceiver(codes, new android.content.IntentFilter("org.leafy.keyboard.CODE"), "android.permission.STATUS_BAR_SERVICE", null, RECEIVER_EXPORTED);
        getSystemService(android.content.ClipboardManager.class).addPrimaryClipChangedListener(clip);
    }

    private final android.content.BroadcastReceiver codes = new android.content.BroadcastReceiver() {
        @Override
        public void onReceive(android.content.Context c, android.content.Intent i) {
            code = i.getStringExtra("code");
            codeAt = System.currentTimeMillis();
            chip();
        }
    };
    private final android.content.ClipboardManager.OnPrimaryClipChangedListener clip = () -> { recall(true); chip(); };

    private void recall(boolean changed) {
        if (!tools) { past.clear(); when.clear(); }
        else {
            long now = System.currentTimeMillis();
            past.removeIf(t -> now - when.getOrDefault(t, 0L) > 3_600_000);
            android.content.ClipboardManager m = getSystemService(android.content.ClipboardManager.class);
            android.content.ClipDescription d = m.getPrimaryClipDescription();
            // Emptied by the settings or the user: this is forgotten too.
            if (d == null) { if (changed && !mine) past.clear(); if (changed) mine = false; }
            else if (d.hasMimeType("text/*") && now - d.getTimestamp() < 3_600_000 && !(d.getExtras() != null && d.getExtras().getBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE))) {
                android.content.ClipData all = m.getPrimaryClip();
                CharSequence t = all == null || all.getItemCount() == 0 ? null : all.getItemAt(0).getText();
                if (t != null && !t.toString().isBlank() && t.length() < 100_000 && !Long.valueOf(d.getTimestamp()).equals(gone)) {
                    past.remove(t.toString());
                    past.add(0, t.toString());
                    when.put(t.toString(), d.getTimestamp());
                    while (past.size() > 10) past.remove(past.size() - 1);
                }
            }
            when.keySet().retainAll(past);
        }
        if (app == 0) return;
        StringBuilder all = new StringBuilder("past ");
        for (String t : past) {
            String s = t.strip().replaceAll("[\\s\\x1f]+", " ");
            all.append(s.length() > 80 ? s.substring(0, 80) : s).append('\u001f');
        }
        Native.file(app, all.toString());
    }

    /** The time of the copied text that was told to be forgotten. */
    private Long gone = 0L;
    /** Emptied from here: the rest stays. */
    private boolean mine;

    /** One of the quick things over the keys. */
    void tool(String what) {
        ui(() -> {
            InputConnection c = getCurrentInputConnection();
            if (what.startsWith("forget ")) {
                int i = Integer.parseInt(what.substring(7));
                if (i >= past.size()) return;
                String t = past.remove(i);
                android.content.ClipboardManager m = getSystemService(android.content.ClipboardManager.class);
                android.content.ClipData now = m.getPrimaryClip();
                if (now != null && now.getItemCount() > 0 && t.contentEquals(String.valueOf(now.getItemAt(0).getText()))) {
                    gone = now.getDescription().getTimestamp();
                    mine = true;
                    m.clearPrimaryClip();
                }
                recall(false);
                chip();
                return;
            }
            if (c == null) return;
            if (what.startsWith("past ")) {
                int i = Integer.parseInt(what.substring(5));
                if (i < past.size()) c.commitText(past.get(i), 1);
                return;
            }
            switch (what) {
                case "left" -> sendDownUpKeyEvents(KeyEvent.KEYCODE_DPAD_LEFT);
                case "right" -> sendDownUpKeyEvents(KeyEvent.KEYCODE_DPAD_RIGHT);
                case "all" -> menu(c, android.R.id.selectAll, KeyEvent.KEYCODE_A);
                case "cut" -> menu(c, android.R.id.cut, KeyEvent.KEYCODE_X);
                case "copy" -> menu(c, android.R.id.copy, KeyEvent.KEYCODE_C);
                case "paste" -> menu(c, android.R.id.paste, KeyEvent.KEYCODE_V);
                case "undo" -> menu(c, android.R.id.undo, KeyEvent.KEYCODE_Z);
                case "redo" -> menu(c, android.R.id.redo, KeyEvent.KEYCODE_Y);
                default -> {}
            }
        });
    }

    /** As from the field's own menu; fields without one know the keys. */
    private static void menu(InputConnection c, int id, int key) {
        if (c.performContextMenuAction(id)) return;
        long t = android.os.SystemClock.uptimeMillis();
        int ctrl = KeyEvent.META_CTRL_ON | KeyEvent.META_CTRL_LEFT_ON, soft = KeyEvent.FLAG_SOFT_KEYBOARD | KeyEvent.FLAG_KEEP_TOUCH_MODE;
        for (int a : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) c.sendKeyEvent(new KeyEvent(t, t, a, key, 0, ctrl, android.view.KeyCharacterMap.VIRTUAL_KEYBOARD, 0, soft));
    }

    /** What was copied, or a code from a message, for a few minutes; the row for it only while there is one. */
    private void chip() {
        if (app == 0) return;
        String kind = "", text = "";
        copied = null;
        if (clips) {
            long now = System.currentTimeMillis();
            if (code != null && now - codeAt < 300_000 && codeAt > usedAt) {
                kind = "code";
                text = copied = code;
            } else {
                android.content.ClipboardManager m = getSystemService(android.content.ClipboardManager.class);
                android.content.ClipDescription d = m.getPrimaryClipDescription();
                if (d != null && now - d.getTimestamp() < 180_000 && d.getTimestamp() > usedAt && (d.hasMimeType("text/*"))) {
                    android.content.ClipData all = m.getPrimaryClip();
                    CharSequence t = all == null || all.getItemCount() == 0 ? null : all.getItemAt(0).getText();
                    if (t != null && !t.toString().isBlank()) {
                        kind = "clip";
                        copied = t.toString();
                        boolean hidden = d.getExtras() != null && d.getExtras().getBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE);
                        text = hidden ? "••••••" : copied.strip().replaceAll("\\s+", " ");
                        if (text.length() > 80) text = text.substring(0, 80);
                    }
                }
            }
        }
        Native.file(app, "chip " + (kind.isEmpty() ? "" : kind + " " + text));
        rows();
    }

    private void rows() {
        int s = (offers || copied != null ? 44 : 0) + (faces ? 42 : 0) + (tools ? 42 : 0);
        if (s == strip) return;
        strip = s;
        tell(false);
        if (keys != null) keys.requestLayout();
    }

    private boolean learns;

    private void tell(boolean forget) {
        Native.file(app, "keys " + size + " " + strip + " " + (offers ? 1 : 0) + " " + (learns ? 1 : 0) + " " + (forget ? 1 : 0) + " " + (faces ? 1 : 0) + " " + (tools ? 1 : 0) + " " + (digits ? 1 : 0));
    }

    void paste() {
        ui(() -> {
            InputConnection c = getCurrentInputConnection();
            if (c != null && copied != null) c.commitText(copied, 1);
            usedAt = System.currentTimeMillis();
            chip();
        });
    }

    /** {@code N<TAB>word}: in place of the N last characters. */
    void swap(String what) {
        ui(() -> {
            InputConnection c = getCurrentInputConnection();
            if (c == null) return;
            int t = what.indexOf('\t'), n = Integer.parseInt(what.substring(0, t));
            c.beginBatchEdit();
            if (n > 0) c.deleteSurroundingText(n, 0);
            c.commitText(what.substring(t + 1), 1);
            c.endBatchEdit();
        });
    }

    @Override
    public void onDestroy() {
        unregisterReceiver(codes);
        getSystemService(android.content.ClipboardManager.class).removePrimaryClipChangedListener(clip);
        long a = app;
        app = 0;
        if (a != 0) Native.stop(a);
        super.onDestroy();
    }

    @Override
    public View onCreateInputView() {
        glass();
        keys = new Keys();
        return keys;
    }

    private void glass() {
        Window win = getWindow().getWindow();
        float dp = getResources().getDisplayMetrics().density;
        // Only its shape matters: the blur behind takes it.
        GradientDrawable back = new GradientDrawable();
        back.setColor(Color.TRANSPARENT);
        back.setCornerRadius(28 * dp);
        win.setBackgroundDrawable(back);
        float radius = 24;
        try {
            radius = Float.parseFloat(Look.settings(this).getString("glass.blur", "24"));
        } catch (NumberFormatException e) {
            // Keep the usual one.
        }
        win.setBackgroundBlurRadius(Math.round(radius * dp));
        win.setDecorFitsSystemWindows(false);
        // Android adds its strip when it likes and shows it again after changes.
        View d = win.getDecorView();
        if (!watched) d.getViewTreeObserver().addOnPreDrawListener(() -> {
            bare(d);
            return true;
        });
        watched = true;
    }

    /** No strip with a globe and an arrow under the keys. */
    private static void bare(View v) {
        if (!(v instanceof ViewGroup g)) return;
        for (int i = 0; i < g.getChildCount(); i++) {
            View c = g.getChildAt(i);
            if (c.getClass().getName().contains("NavigationBar")) {
                if (c.getVisibility() != View.GONE) c.setVisibility(View.GONE);
            }
            else bare(c);
        }
    }

    @Override
    public void onWindowShown() {
        super.onWindowShown();
        bare(getWindow().getWindow().getDecorView());
        if (app != 0) Native.visible(app, true);
    }

    @Override
    public void onWindowHidden() {
        super.onWindowHidden();
        if (over != null) over.dismiss();
        if (app != 0) Native.visible(app, false);
    }

    @Override public boolean onEvaluateFullscreenMode() { return false; }

    @Override
    public void onStartInputView(EditorInfo e, boolean again) {
        super.onStartInputView(e, again);
        if (app == 0) return;
        android.os.Bundle set = Look.settings(this);
        if (Look.write(this, set, config)) Native.look(app);
        Native.file(app, "cover " + set.getString("glass.keyboard_opacity", "0.25"));
        int type = e.inputType & InputType.TYPE_MASK_CLASS, kind = e.inputType & InputType.TYPE_MASK_VARIATION;
        String name = switch (type) {
            case InputType.TYPE_CLASS_NUMBER, InputType.TYPE_CLASS_DATETIME -> "digits";
            case InputType.TYPE_CLASS_PHONE -> "phone";
            default -> switch (kind) {
                case InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> "email";
                case InputType.TYPE_TEXT_VARIATION_URI -> "url";
                case InputType.TYPE_TEXT_VARIATION_PASSWORD, InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD, InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD -> "password";
                default -> "text";
            };
        };
        try {
            size = Float.parseFloat(set.getString("keys.size", "1"));
        } catch (NumberFormatException x) {
            size = 1;
        }
        gap = !"false".equals(set.getString("keys.gap"));
        clips = !"false".equals(set.getString("keys.clip"));
        offers = !"false".equals(set.getString("keys.words")) && name.equals("text") && type == InputType.TYPE_CLASS_TEXT && (e.inputType & InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS) == 0;
        faces = !"false".equals(set.getString("keys.emoji")) && name.equals("text") && type == InputType.TYPE_CLASS_TEXT;
        boolean may = !"false".equals(set.getString("keys.learn"));
        learns = may && (e.imeOptions & EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) == 0;
        tools = "true".equals(set.getString("keys.tools"));
        digits = "true".equals(set.getString("keys.digits")) && !name.equals("digits") && !name.equals("phone");
        strip = -1;
        recall(false);
        chip();
        tell(!may);
        if (keys != null) { keys.requestLayout(); keys.requestApplyInsets(); }
        int caps = InputType.TYPE_TEXT_FLAG_CAP_SENTENCES | InputType.TYPE_TEXT_FLAG_CAP_WORDS | InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS;
        Native.file(app, name + ((e.inputType & caps) != 0 ? " 1 " : " 0 ") + before());
    }

    @Override
    public void onUpdateSelection(int a, int b, int from, int to, int x, int y) {
        super.onUpdateSelection(a, b, from, to, x, y);
        if (app != 0) Native.file(app, "same 0 " + before());
    }

    private String before() {
        InputConnection c = getCurrentInputConnection();
        CharSequence s = c == null ? null : c.getTextBeforeCursor(48, 0);
        return s == null ? "" : s.toString();
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        if (app != 0 && Look.write(this, Look.settings(this), config)) Native.look(app);
    }

    // What the keys ask for, from their own thread.
    private void ui(Runnable r) { getMainExecutor().execute(r); }
    void feel(String what) { Feel.play(this, what); }
    void leave() { ui(() -> requestHideSelf(0)); }
    byte[] emoji(String s) { return Look.emoji(s); }
    void finish() {}
    void setKeyboard(boolean on) {}
    void setFull(boolean on) {}

    void pop(byte[] rgba, int pw, int ph, int x, int y) {
        ui(() -> {
            if (keys == null || keys.getWindowToken() == null) return;
            if (rgba.length == 0) {
                if (letter != null) letter.setImageDrawable(null);
                return;
            }
            if (over == null) {
                letter = new ImageView(this);
                over = new PopupWindow(letter);
                over.setTouchable(false);
                over.setClippingEnabled(false);
                over.setAnimationStyle(0);
            }
            android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(pw, ph, android.graphics.Bitmap.Config.ARGB_8888);
            b.copyPixelsFromBuffer(java.nio.ByteBuffer.wrap(rgba));
            letter.setImageBitmap(b);
            int[] at = new int[2];
            keys.getLocationInWindow(at);
            if (!over.isShowing()) {
                over.setWidth(pw);
                over.setHeight(ph);
                over.showAtLocation(keys, android.view.Gravity.NO_GRAVITY, at[0] + x, at[1] + y);
            } else over.update(at[0] + x, at[1] + y, pw, ph);
        });
    }

    void typed(String s) {
        ui(() -> {
            InputConnection c = getCurrentInputConnection();
            if (c != null) c.commitText(s, 1);
        });
    }

    void erase() {
        ui(() -> {
            InputConnection c = getCurrentInputConnection();
            if (c == null) return;
            CharSequence chosen = c.getSelectedText(0);
            if (chosen != null && chosen.length() > 0) c.commitText("", 1);
            // A key where there is no text to ask about (terminals, games).
            else if (getCurrentInputEditorInfo().inputType == InputType.TYPE_NULL) sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL);
            else {
                // A whole emoji at once, not half of one.
                CharSequence t = c.getTextBeforeCursor(16, 0);
                if (t == null || t.length() == 0) { sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL); return; }
                android.icu.text.BreakIterator b = android.icu.text.BreakIterator.getCharacterInstance();
                b.setText(t.toString());
                int end = b.last(), start = b.previous();
                c.deleteSurroundingText(end - Math.max(start, 0), 0);
            }
        });
    }

    void enter() {
        ui(() -> {
            if (!sendDefaultEditorAction(true)) {
                InputConnection c = getCurrentInputConnection();
                if (c == null) return;
                if (getCurrentInputEditorInfo().inputType == InputType.TYPE_NULL) sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER);
                else c.commitText("\n", 1);
            }
        });
    }

    private void sizes() {
        if (app != 0 && w > 0) Native.size(app, w, h, getResources().getDisplayMetrics().density, 0, 0, 0, bottom);
    }

    @Override public void surfaceCreated(SurfaceHolder s) {}
    @Override public void surfaceDestroyed(SurfaceHolder s) { if (app != 0) Native.surface(app, null); }

    @Override
    public void surfaceChanged(SurfaceHolder s, int format, int width, int height) {
        w = width;
        h = height;
        if (app != 0) Native.surface(app, s.getSurface());
        sizes();
    }

    private final class Keys extends SurfaceView {
        Keys() {
            super(Keyboard.this);
            getHolder().setFormat(PixelFormat.TRANSLUCENT);
            setZOrderOnTop(true);
            getHolder().addCallback(Keyboard.this);
        }

        @Override
        protected void onMeasure(int width, int height) {
            int own = Math.round((HEIGHT + 208 * (size - 1) + strip + (digits ? 52 * size + 8 : 0)) * getResources().getDisplayMetrics().density) + bottom;
            setMeasuredDimension(MeasureSpec.getSize(width), own);
        }

        @Override
        public WindowInsets onApplyWindowInsets(WindowInsets i) {
            // The gesture handle's own height; none when it is hidden.
            android.graphics.Insets b = i.getInsets(WindowInsets.Type.navigationBars());
            int own = gap ? b.bottom : 0;
            if (own != bottom) {
                bottom = own;
                requestLayout();
                sizes();
            }
            return WindowInsets.CONSUMED;
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (app == 0) return false;
            int i = e.getActionIndex();
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    requestUnbufferedDispatch(e);
                case MotionEvent.ACTION_POINTER_DOWN:
                    Native.touch(app, e.getPointerId(i), 0, e.getX(i), e.getY(i));
                    break;
                case MotionEvent.ACTION_MOVE:
                    for (int p = 0; p < e.getPointerCount(); p++) Native.touch(app, e.getPointerId(p), 1, e.getX(p), e.getY(p));
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    Native.touch(app, e.getPointerId(i), 2, e.getX(i), e.getY(i));
                    break;
                case MotionEvent.ACTION_CANCEL:
                    for (int p = 0; p < e.getPointerCount(); p++) Native.touch(app, e.getPointerId(p), 3, e.getX(p), e.getY(p));
                    break;
                default:
            }
            return true;
        }
    }
}
