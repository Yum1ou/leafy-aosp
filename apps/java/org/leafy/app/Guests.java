package org.leafy.app;

import android.app.Activity;
import android.appwidget.AppWidgetHost;
import android.appwidget.AppWidgetHostView;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProviderInfo;
import android.content.ComponentName;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.os.Bundle;
import android.util.SizeF;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.RemoteViews;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;

/** Widgets of other apps on the home screen: views under what Rust draws, where Rust wants them. */
final class Guests extends FrameLayout {
    static final int BIND = 71, CONFIGURE = 72;
    private final Home home;
    private final AppWidgetManager all;
    private final AppWidgetHost host;
    private final HashMap<Integer, Cell> cells = new HashMap<>();
    private int asking = -1;

    Guests(Home home) {
        super(home);
        this.home = home;
        all = AppWidgetManager.getInstance(home);
        host = new AppWidgetHost(home, 1024) {
            @Override protected void onProvidersChanged() { }
        };
        setMotionEventSplittingEnabled(false);
    }

    private float dp() { return getResources().getDisplayMetrics().density; }

    void listen(boolean on) {
        try {
            if (on) host.startListening(); else host.stopListening();
        } catch (RuntimeException e) {
            // An app sent more than fits; its widget stays as it was.
            android.util.Log.w("leafy", "widgets", e);
        }
    }

    /** Those that are on no page any more. */
    void keep(String ids) {
        HashSet<String> live = new HashSet<>(List.of(ids.split(" ")));
        for (int id : host.getAppWidgetIds()) if (!live.contains(String.valueOf(id)) && id != asking) host.deleteAppWidgetId(id);
    }

    private static String line(CharSequence s) { return s == null ? "" : s.toString().replaceAll("[\t\n]", " ").trim(); }

    private int[] cells(AppWidgetProviderInfo i) {
        if (i.targetCellWidth > 0 && i.targetCellHeight > 0) return new int[] {i.targetCellWidth, i.targetCellHeight};
        float d = dp();
        return new int[] {Math.max(1, (int) Math.ceil((i.minWidth / d + 30) / 100)), Math.max(1, (int) Math.ceil((i.minHeight / d + 30) / 110))};
    }

    String offers() {
        StringBuilder s = new StringBuilder();
        for (AppWidgetProviderInfo i : all.getInstalledProvidersForProfile(android.os.Process.myUserHandle())) {
            if ((i.widgetCategory & AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN) == 0) continue;
            if ((i.widgetFeatures & AppWidgetProviderInfo.WIDGET_FEATURE_HIDE_FROM_PICKER) != 0) continue;
            int[] n = cells(i);
            s.append(i.provider.flattenToString()).append('\t').append(line(home.label(i.provider.getPackageName()))).append('\t')
                .append(line(i.loadLabel(home.getPackageManager()))).append('\t').append(n[0]).append(' ').append(n[1]).append('\n');
        }
        return s.toString();
    }

    private AppWidgetProviderInfo info(String id) {
        ComponentName n = ComponentName.unflattenFromString(id);
        for (AppWidgetProviderInfo i : all.getInstalledProvidersForPackage(n.getPackageName(), android.os.Process.myUserHandle())) if (i.provider.equals(n)) return i;
        return null;
    }

    /** How it will look, the best the app has. */
    byte[] picture(String id) throws Exception {
        AppWidgetProviderInfo i = info(id);
        if (i == null) return null;
        int[] n = cells(i);
        float d = dp();
        int w = Math.round(Math.min(4, n[0]) * 90 * d), h = Math.round(Math.min(4, n[1]) * 100 * d);
        java.util.concurrent.FutureTask<Bitmap> draw = new java.util.concurrent.FutureTask<>(() -> {
            RemoteViews r = null;
            if (android.os.Build.VERSION.SDK_INT >= 35 && i.generatedPreviewCategories != 0) r = all.getWidgetPreview(i.provider, null, AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN);
            if (r == null && i.previewLayout != 0) r = new RemoteViews(i.provider.getPackageName(), i.previewLayout);
            if (r == null) return null;
            FrameLayout box = new FrameLayout(home);
            box.addView(r.apply(home, box));
            box.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY));
            box.layout(0, 0, w, h);
            Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
            box.draw(new Canvas(b));
            return b;
        });
        home.runOnUiThread(draw);
        Bitmap b = null;
        try {
            b = draw.get(3, java.util.concurrent.TimeUnit.SECONDS);
        } catch (java.util.concurrent.ExecutionException | java.util.concurrent.TimeoutException e) {
            android.util.Log.w("leafy", "preview", e);
        }
        if (b == null) {
            Drawable p = i.loadPreviewImage(home, 0);
            if (p == null) p = i.loadIcon(home, 0);
            if (p == null) return null;
            int pw = p.getIntrinsicWidth() > 0 ? p.getIntrinsicWidth() : w, ph = p.getIntrinsicHeight() > 0 ? p.getIntrinsicHeight() : h;
            float k = Math.min(1, 480f / Math.max(pw, ph));
            b = Bitmap.createBitmap(Math.max(1, Math.round(pw * k)), Math.max(1, Math.round(ph * k)), Bitmap.Config.ARGB_8888);
            p.setBounds(0, 0, b.getWidth(), b.getHeight());
            p.draw(new Canvas(b));
        }
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        b.compress(Bitmap.CompressFormat.PNG, 100, out);
        return out.toByteArray();
    }

    void add(String id) {
        ComponentName n = ComponentName.unflattenFromString(id);
        asking = host.allocateAppWidgetId();
        if (all.bindAppWidgetIdIfAllowed(asking, n)) { bound(); return; }
        home.startActivityForResult(new Intent(AppWidgetManager.ACTION_APPWIDGET_BIND).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, asking).putExtra(AppWidgetManager.EXTRA_APPWIDGET_PROVIDER, n), BIND);
    }

    private void bound() {
        AppWidgetProviderInfo i = all.getAppWidgetInfo(asking);
        if (i == null) { drop(); return; }
        int later = AppWidgetProviderInfo.WIDGET_FEATURE_RECONFIGURABLE | AppWidgetProviderInfo.WIDGET_FEATURE_CONFIGURATION_OPTIONAL;
        if (i.configure != null && (i.widgetFeatures & later) != later) {
            try {
                host.startAppWidgetConfigureActivityForResult(home, asking, 0, CONFIGURE, null);
                return;
            } catch (RuntimeException e) {
                android.util.Log.w("leafy", "widget", e);
            }
        }
        done();
    }

    private void done() {
        AppWidgetProviderInfo i = all.getAppWidgetInfo(asking);
        int[] n = cells(i);
        home.news("widget " + asking + " " + n[0] + " " + n[1]);
        asking = -1;
    }

    private void drop() {
        if (asking >= 0) host.deleteAppWidgetId(asking);
        asking = -1;
    }

    void result(int code, boolean ok) {
        if (asking < 0) return;
        if (!ok) drop(); else if (code == BIND) bound(); else done();
    }

    /** {@code id x y w h alpha touch} in each line; the others are not seen now. */
    void place(String what) {
        HashSet<Integer> seen = new HashSet<>();
        for (String l : what.split("\n")) {
            String[] w = l.split(" ");
            if (w.length < 7) continue;
            int id = Integer.parseInt(w[0]);
            seen.add(id);
            Cell c = cells.get(id);
            if (c == null) {
                c = new Cell(id);
                cells.put(id, c);
                addView(c);
            }
            c.put(Float.parseFloat(w[1]), Float.parseFloat(w[2]), Math.round(Float.parseFloat(w[3])), Math.round(Float.parseFloat(w[4])), Float.parseFloat(w[5]), w[6].equals("1"));
        }
        for (var e : cells.entrySet()) e.getValue().setVisibility(seen.contains(e.getKey()) ? VISIBLE : INVISIBLE);
    }

    /** One of them. A finger that swipes or holds belongs to the home screen, one that taps or scrolls a list to the widget. */
    private final class Cell extends FrameLayout {
        private final int id;
        private AppWidgetHostView view;
        private int w, h;
        private boolean touch, mine, theirs;
        private float x, y;
        private final int slop = android.view.ViewConfiguration.get(home).getScaledTouchSlop();

        Cell(int id) {
            super(home);
            this.id = id;
            AppWidgetProviderInfo i = all.getAppWidgetInfo(id);
            if (i != null) {
                view = host.createView(home.getApplicationContext(), id, i);
                view.setPadding(0, 0, 0, 0);
                addView(view, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            } else {
                android.widget.TextView t = new android.widget.TextView(home);
                t.setText(getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl") ? "Ta aplikacja zniknęła" : "This app is gone");
                t.setTextColor(0xffffffff);
                t.setGravity(android.view.Gravity.CENTER);
                addView(t);
            }
            float r = 24 * dp();
            setOutlineProvider(new android.view.ViewOutlineProvider() {
                @Override public void getOutline(View v, android.graphics.Outline o) { o.setRoundRect(0, 0, v.getWidth(), v.getHeight(), r); }
            });
            setClipToOutline(true);
        }

        void put(float x, float y, int w, int h, float alpha, boolean touch) {
            if (this.w != w || this.h != h) {
                this.w = w;
                this.h = h;
                setLayoutParams(new FrameLayout.LayoutParams(w, h));
                removeCallbacks(tell);
                postDelayed(tell, 250);
            }
            setTranslationX(x);
            setTranslationY(y);
            setAlpha(alpha);
            if (this.touch && !touch) stop();
            this.touch = touch;
        }

        private final Runnable tell = () -> {
            if (view == null) return;
            float d = dp();
            view.updateAppWidgetSize(new Bundle(), List.of(new SizeF(w / d, h / d)));
        };

        /** The widget gets no more of this finger. */
        private void stop() {
            if (theirs || view == null) return;
            theirs = true;
            long t = android.os.SystemClock.uptimeMillis();
            MotionEvent c = MotionEvent.obtain(t, t, MotionEvent.ACTION_CANCEL, 0, 0, 0);
            super.dispatchTouchEvent(c);
            c.recycle();
        }

        private void pass(MotionEvent e, int action) {
            MotionEvent c = MotionEvent.obtain(e);
            c.setAction(action);
            c.offsetLocation(getTranslationX(), getTranslationY());
            home.pane.dispatchTouchEvent(c);
            c.recycle();
        }

        @Override
        public boolean dispatchTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN -> {
                    mine = false;
                    theirs = !touch;
                    x = e.getX();
                    y = e.getY();
                }
                case MotionEvent.ACTION_MOVE -> {
                    float dx = e.getX() - x, dy = e.getY() - y;
                    if (!mine && !theirs && Math.hypot(dx, dy) > slop) {
                        if (Math.abs(dy) > Math.abs(dx) && scrolls(view, x, y, dy < 0 ? 1 : -1)) {
                            mine = true;
                            pass(e, MotionEvent.ACTION_CANCEL);
                        } else stop();
                    }
                }
                default -> { }
            }
            if (!mine) pass(e, e.getAction());
            if (!theirs && view != null) super.dispatchTouchEvent(e);
            return true;
        }

        private boolean scrolls(View v, float x, float y, int way) {
            if (v == null || x < 0 || y < 0 || x > v.getWidth() || y > v.getHeight()) return false;
            if (v.canScrollVertically(way)) return true;
            if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) {
                View c = g.getChildAt(i);
                if (scrolls(c, x - c.getLeft(), y - c.getTop(), way)) return true;
            }
            return false;
        }
    }
}
