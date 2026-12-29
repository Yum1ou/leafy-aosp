package org.leafy.hooks;

import android.app.AlarmManager;
import android.app.KeyguardManager;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.usb.UsbManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.util.Log;
import java.util.HashSet;
import java.util.Set;

/** Ways into the phone that close by themselves: the USB port, Wi-Fi and Bluetooth nobody uses. */
final class Guard {
    private static final String USB_STATE = "android.hardware.usb.action.USB_STATE";
    private final Entry x;
    private final Context c;
    private final Handler work;
    private final AlarmManager alarms;
    private final KeyguardManager keys;
    private final Set<Network> nets = new HashSet<>();
    private boolean cable, shut;
    private String wifiAfter = "", blueAfter = "";
    private final AlarmManager.OnAlarmListener wifiOff = this::wifiOff, blueOff = this::blueOff;

    Guard(Entry x, Context c) {
        this.x = x;
        this.c = c;
        HandlerThread t = new HandlerThread("leafy-guard");
        t.start();
        work = Entry.steady(t.getLooper());
        alarms = c.getSystemService(AlarmManager.class);
        keys = c.getSystemService(KeyguardManager.class);
        keys.addKeyguardLockedStateListener(work::post, on -> x.quiet(this::usb));
        IntentFilter f = new IntentFilter(USB_STATE);
        for (String s : new String[] {Intent.ACTION_USER_PRESENT, Intent.ACTION_USER_UNLOCKED, WifiManager.WIFI_STATE_CHANGED_ACTION, BluetoothAdapter.ACTION_STATE_CHANGED, BluetoothDevice.ACTION_ACL_CONNECTED, BluetoothDevice.ACTION_ACL_DISCONNECTED}) f.addAction(s);
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context c, Intent i) { x.quiet(() -> told(i)); }
        }, f, null, work);
        c.getSystemService(ConnectivityManager.class).registerNetworkCallback(new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), new ConnectivityManager.NetworkCallback() {
            @Override public void onAvailable(Network n) { nets.add(n); wifi(); }
            @Override public void onLost(Network n) { nets.remove(n); wifi(); }
        }, work);
    }

    /** The settings changed. */
    void look() {
        work.post(() -> x.quiet(() -> {
            usb();
            if (!wifiAfter.equals(Prefs.get("lock.wifi_off"))) wifi();
            if (!blueAfter.equals(Prefs.get("lock.blue_off"))) blue();
        }));
    }

    private void told(Intent i) throws Throwable {
        switch (i.getAction()) {
            case USB_STATE -> {
                cable = i.getBooleanExtra("connected", false) || i.getBooleanExtra("host_connected", false);
                usb();
            }
            case WifiManager.WIFI_STATE_CHANGED_ACTION -> wifi();
            case BluetoothAdapter.ACTION_STATE_CHANGED, BluetoothDevice.ACTION_ACL_CONNECTED, BluetoothDevice.ACTION_ACL_DISCONNECTED -> blue();
            default -> usb();
        }
    }

    /** Charging goes on; only the data lines rest. What was plugged in before the lock may stay. */
    private void usb() {
        String how = Prefs.get("lock.usb");
        boolean locked = keys.isDeviceSecure() && keys.isKeyguardLocked();
        boolean want = how.equals("never") || how.equals("locked") && locked && (shut || !cable);
        if (want == shut) return;
        shut = want;
        UsbManager m = c.getSystemService(UsbManager.class);
        int said = -1;
        try {
            // (Hidden from apps, as is the port itself.)
            for (Object p : (java.util.List<?>) Entry.find(UsbManager.class, "getPorts").invoke(m)) said = Math.max(said, (int) Entry.find(p.getClass(), "enableUsbData", boolean.class).invoke(p, !want));
        } catch (Throwable t) {
            Log.w("LeafyHooks", "usb port", t);
        }
        Log.i("LeafyHooks", "usb data " + (want ? "off" : "on") + ", ports said " + said);
        // A phone whose port cannot do it: at least it shows nothing of itself.
        if (said != 0) x.quiet(() -> {
            if (want) Entry.find(UsbManager.class, "setCurrentFunctions", long.class).invoke(m, 0L);
            else Entry.find(UsbManager.class, "resetUsbGadget").invoke(m);
        });
    }

    private void later(String key, AlarmManager.OnAlarmListener what, boolean idle) {
        alarms.cancel(what);
        int min = 0;
        try { min = Integer.parseInt(Prefs.get(key)); } catch (NumberFormatException ignored) { }
        if (idle && min > 0) alarms.setExact(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + min * 60_000L, "leafy:" + key, what, work);
    }

    private void wifi() {
        wifiAfter = Prefs.get("lock.wifi_off");
        later("lock.wifi_off", wifiOff, nets.isEmpty() && c.getSystemService(WifiManager.class).isWifiEnabled());
    }

    private void wifiOff() {
        WifiManager m = c.getSystemService(WifiManager.class);
        if (nets.isEmpty() && m.isWifiEnabled()) {
            Log.i("LeafyHooks", "wi-fi off, unused");
            m.setWifiEnabled(false);
        }
    }

    private BluetoothAdapter radio() {
        // (It refuses the system unless it says on whose behalf.)
        BluetoothManager m = c.createAttributionContext("leafy").getSystemService(BluetoothManager.class);
        return m == null ? null : m.getAdapter();
    }

    /** Watches and other low energy things count too, so each one is asked. */
    private boolean alone(BluetoothAdapter a) {
        try {
            for (BluetoothDevice d : a.getBondedDevices()) if ((boolean) Entry.find(BluetoothDevice.class, "isConnected").invoke(d)) return false;
            return true;
        } catch (Throwable t) {
            return false;
        }
    }

    private void blue() {
        blueAfter = Prefs.get("lock.blue_off");
        BluetoothAdapter a = radio();
        later("lock.blue_off", blueOff, a != null && a.isEnabled() && alone(a));
    }

    private void blueOff() {
        BluetoothAdapter a = radio();
        if (a != null && a.isEnabled() && alone(a)) {
            Log.i("LeafyHooks", "bluetooth off, unused");
            a.disable();
        }
    }
}
