package org.leafy.hooks;

import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import java.lang.reflect.Method;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.Map;
import org.leafy.app.Info;

/** Android's page about the battery: its health and what goes on in it now, next to the count of cycles. */
final class Cell {
    private final Entry x;

    Cell(Entry x) { this.x = x; }

    void install(ClassLoader cl) throws Throwable {
        Class<?> page = cl.loadClass("com.android.settings.deviceinfo.batteryinfo.BatteryInfoFragment");
        Method screen = Entry.find(page, "getPreferenceScreen"), context = Entry.find(page, "getContext");
        Class<?> row = cl.loadClass("androidx.preference.Preference");
        Handler h = new Handler(Looper.getMainLooper());
        x.after(Entry.find(page, "onResume"), (self, a, r) -> {
            if (self.getClass() != page) return;
            Runnable again = new Runnable() {
                @Override public void run() {
                    x.quiet(() -> {
                        Context c = (Context) context.invoke(self);
                        Object all = screen.invoke(self);
                        if (c == null || all == null || !(boolean) Entry.find(page, "isResumed").invoke(self)) return;
                        for (var e : facts(c).entrySet()) {
                            Object p = Entry.find(all.getClass(), "findPreference", CharSequence.class).invoke(all, "leafy_" + e.getKey());
                            if (p == null) {
                                p = row.getConstructor(Context.class).newInstance(c);
                                Entry.find(row, "setKey", String.class).invoke(p, "leafy_" + e.getKey());
                                Entry.find(row, "setTitle", CharSequence.class).invoke(p, e.getValue()[0]);
                                Entry.find(row, "setSelectable", boolean.class).invoke(p, false);
                                Entry.find(all.getClass(), "addPreference", row).invoke(all, p);
                            }
                            Entry.find(row, "setSummary", CharSequence.class).invoke(p, e.getValue()[1]);
                        }
                        h.postDelayed(this, 2000);
                    });
                }
            };
            again.run();
        });
    }

    private static String health;

    /** Key: its name and what it is now; only what this phone tells. */
    private static Map<String, String[]> facts(Context c) {
        boolean pl = c.getResources().getConfiguration().getLocales().get(0).getLanguage().equals("pl");
        Locale l = c.getResources().getConfiguration().getLocales().get(0);
        Map<String, String[]> out = new LinkedHashMap<>();
        long held = Info.capacity(c);
        if (health == null) {
            Bundle b = c.getContentResolver().call(android.net.Uri.parse("content://org.leafy.settings"), "battery", null, null);
            health = b == null ? "" : b.getString("health", "");
        }
        String k = Info.health(c, health, held);
        if (!k.isEmpty()) {
            boolean guess = k.startsWith("~");
            long full = Math.round(held * Integer.parseInt(k.replace("~", "")) / 100.0);
            out.put("health", new String[] {pl ? "Zdrowie baterii" : "Battery health", k + "%" + (held > 100 ? (pl ? " · mieści " : " · holds ") + (guess ? "~" : "") + full + (pl ? " z " : " of ") + held + " mAh" : "") + (guess ? pl ? "\nPoliczone z obecnego ładunku" : "\nWorked out from the charge in it now" : "")});
        } else if (held > 100) out.put("health", new String[] {pl ? "Pojemność nowej" : "Capacity when new", held + " mAh"});
        Intent b = c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (b == null) return out;
        float volts = b.getIntExtra("voltage", 0) / 1000f, warm = b.getIntExtra("temperature", 0) / 10f;
        if (warm != 0) out.put("warm", new String[] {pl ? "Temperatura" : "Temperature", String.format(l, "%.1f °C", warm)});
        if (volts > 1) out.put("volts", new String[] {pl ? "Napięcie" : "Voltage", String.format(l, "%.2f V", volts)});
        long flow = c.getSystemService(BatteryManager.class).getLongProperty(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW);
        if (flow != Long.MIN_VALUE && flow != 0) {
            // Some phones count in thousandths, some in millionths.
            double ma = Math.abs(flow) > 20_000 ? Math.abs(flow) / 1000.0 : Math.abs(flow);
            boolean in = b.getIntExtra("status", 0) == BatteryManager.BATTERY_STATUS_CHARGING;
            out.put("flow", new String[] {in ? pl ? "Ładowanie teraz" : "Charging now" : pl ? "Zużycie teraz" : "Use now", String.format(l, "%.0f mA · %.1f W", ma, ma * volts / 1000)});
        }
        String made = b.getStringExtra("technology");
        if (made != null && !made.isEmpty()) out.put("made", new String[] {pl ? "Rodzaj" : "Kind", made});
        return out;
    }
}
