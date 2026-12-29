package org.leafy.app;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothSocket;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioManager;
import android.os.Handler;
import android.os.ParcelUuid;
import android.util.Log;
import android.view.KeyEvent;
import java.io.IOException;
import java.lang.reflect.Constructor;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Predicate;

/**
 * Headphones that say more than Android asks for: the battery of each one and
 * of the case, noise control, whether they are in the ears. What they tell of
 * the battery goes into Android's own notes, so its pages show it too.
 */
final class Buds {
    private static final String APPLE = "74ec2172-0bad-4d01-8f77-997b2be0722a", NOTHING = "aeac4a03-dff5-498f-843a-34487cf133eb", FAST = "df21fe2c-2515-4fdb-8886-f12c4d67927c";
    private final Context c;
    private final Handler work;
    private final Runnable news;
    private final Predicate<String> on;
    private final Map<String, Line> lines = new ConcurrentHashMap<>();
    private boolean paused;

    private final class Line extends Thread {
        final BluetoothDevice d;
        final BudsTalk talk;
        final String uuid;
        volatile BluetoothSocket s;
        volatile boolean over;
        private boolean said;

        Line(BluetoothDevice d, String uuid, BudsTalk talk) {
            super("leafy-buds");
            this.d = d;
            this.uuid = uuid;
            this.talk = talk;
        }

        @Override public void run() {
            // They are busy with the sound at first.
            for (int i = 0; i < 4 && !over; i++) {
                try {
                    Thread.sleep(i == 0 ? 1500 : 5000);
                    BluetoothSocket s = this.s = uuid.equals(APPLE) ? l2cap(d, uuid, 0x1001) : d.createRfcommSocketToServiceRecord(java.util.UUID.fromString(uuid));
                    s.connect();
                    for (byte[] b : talk.hello()) say(b);
                    byte[] b = new byte[2048];
                    int n;
                    while (!over && (n = s.getInputStream().read(b)) >= 0) {
                        int worn = talk.worn;
                        boolean heard;
                        synchronized (talk) { heard = talk.hear(b, n); }
                        if (heard) work.post(() -> told(this, worn));
                    }
                } catch (InterruptedException e) {
                    break;
                } catch (Exception e) {
                    Log.i("leafy", "headphones: " + e);
                } finally {
                    close();
                }
            }
            lines.remove(d.getAddress(), this);
            work.post(news);
        }

        void say(byte[] b) throws IOException {
            BluetoothSocket s = this.s;
            if (b == null || s == null) return;
            synchronized (talk) { s.getOutputStream().write(b); s.getOutputStream().flush(); }
        }

        void close() {
            try { if (s != null) s.close(); } catch (IOException e) { /* Closed, then. */ }
        }
    }

    Buds(Context c, Handler work, Runnable news, Predicate<String> on) {
        this.c = c;
        this.work = work;
        this.news = news;
        this.on = on;
        IntentFilter f = new IntentFilter(BluetoothDevice.ACTION_ACL_CONNECTED);
        f.addAction(BluetoothDevice.ACTION_ACL_DISCONNECTED);
        f.addAction(BluetoothDevice.ACTION_UUID);
        c.registerReceiver(new BroadcastReceiver() {
            @Override public void onReceive(Context x, Intent i) {
                BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice.class);
                if (d == null) return;
                try {
                    if (BluetoothDevice.ACTION_ACL_DISCONNECTED.equals(i.getAction())) {
                        if (i.getIntExtra(BluetoothDevice.EXTRA_TRANSPORT, BluetoothDevice.TRANSPORT_BREDR) != BluetoothDevice.TRANSPORT_LE) end(d);
                    } else begin(d);
                } catch (RuntimeException e) {
                    Log.w("leafy", "headphones", e);
                }
            }
        }, f, null, work, Context.RECEIVER_EXPORTED);
        // Those that were here before.
        work.post(() -> {
            try {
                BluetoothAdapter a = c.getSystemService(BluetoothManager.class).getAdapter();
                if (a != null && a.isEnabled()) for (BluetoothDevice d : a.getBondedDevices()) if ((boolean) BluetoothDevice.class.getMethod("isConnected").invoke(d)) begin(d);
            } catch (ReflectiveOperationException | RuntimeException e) {
                Log.w("leafy", "headphones", e);
            }
        });
    }

    private void begin(BluetoothDevice d) {
        if (d.getBondState() != BluetoothDevice.BOND_BONDED || lines.containsKey(d.getAddress()) || d.getUuids() == null) return;
        String has = "";
        for (ParcelUuid u : d.getUuids()) has += u.toString().toLowerCase(java.util.Locale.ROOT) + " ";
        BudsTalk t = has.contains(APPLE) ? new BudsTalk.Apple() : has.contains(NOTHING) ? new BudsTalk.Nothing() : has.contains(FAST) ? new BudsTalk.Fast() : null;
        if (t == null) return;
        Line l = new Line(d, t instanceof BudsTalk.Apple ? APPLE : t instanceof BudsTalk.Nothing ? NOTHING : FAST, t);
        lines.put(d.getAddress(), l);
        l.start();
    }

    private void end(BluetoothDevice d) {
        Line l = lines.remove(d.getAddress());
        if (l == null) return;
        l.over = true;
        l.close();
        l.interrupt();
        paused = false;
    }

    /** Android has no open way to Apple's channel; what the way is called differs by version. */
    private static BluetoothSocket l2cap(BluetoothDevice d, String uuid, int psm) throws Exception {
        Exception last = new IOException("no way to L2CAP");
        // The plainest first; those without a device wait for others to call.
        Constructor<?>[] all = BluetoothSocket.class.getDeclaredConstructors();
        java.util.Arrays.sort(all, java.util.Comparator.comparingInt(Constructor::getParameterCount));
        for (Constructor<?> k : all) {
            Class<?>[] p = k.getParameterTypes();
            int ints = 0;
            for (Class<?> x : p) if (x == int.class) ints++;
            if (ints < 2 || ints > 3 || !java.util.Arrays.asList(p).contains(BluetoothDevice.class)) continue;
            Object[] a = new Object[p.length];
            int at = 0;
            for (int i = 0; i < p.length; i++) a[i] = p[i] == BluetoothDevice.class ? d : p[i] == ParcelUuid.class ? ParcelUuid.fromString(uuid) : p[i] == boolean.class ? (Object) true
                : p[i] == BluetoothAdapter.class ? BluetoothAdapter.getDefaultAdapter() : p[i] == int.class ? (Object) (++at == 1 ? 3 : at == ints ? psm : -1) : null;
            try {
                k.setAccessible(true);
                return (BluetoothSocket) k.newInstance(a);
            } catch (ReflectiveOperationException | RuntimeException e) {
                last = e;
            }
        }
        throw last;
    }

    private void told(Line l, int before) {
        BudsTalk t = l.talk;
        for (int i = 0; i < 3; i++) {
            String[] side = {"LEFT", "RIGHT", "CASE"};
            note(l.d, "METADATA_UNTETHERED_" + side[i] + "_BATTERY", String.valueOf(t.level[i]));
            note(l.d, "METADATA_UNTETHERED_" + side[i] + "_CHARGING", String.valueOf(t.charging[i]));
        }
        if (t.level[0] >= 0 && t.level[1] >= 0) note(l.d, "METADATA_IS_UNTETHERED_HEADSET", "true");
        String s = about(t);
        if (!l.said && !s.isEmpty()) {
            l.said = true;
            if (on.test("sound.buds_card")) android.widget.Toast.makeText(c, l.d.getAlias() + "\n" + s, android.widget.Toast.LENGTH_LONG).show();
        }
        if (before >= 0 && t.worn >= 0 && t.worn != before && on.test("sound.ears")) ears(before, t.worn);
        news.run();
    }

    /** Out of an ear: a pause. Back: on, but only what was paused here. */
    private void ears(int before, int now) {
        AudioManager a = c.getSystemService(AudioManager.class);
        if (now < before && a.isMusicActive()) {
            paused = true;
            key(a, KeyEvent.KEYCODE_MEDIA_PAUSE);
        } else if (now > before && paused) {
            paused = false;
            key(a, KeyEvent.KEYCODE_MEDIA_PLAY);
        }
    }

    private static void key(AudioManager a, int k) {
        a.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, k));
        a.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, k));
    }

    private static void note(BluetoothDevice d, String key, String value) {
        try {
            int k = BluetoothDevice.class.getField(key).getInt(null);
            byte[] now = (byte[]) BluetoothDevice.class.getMethod("getMetadata", int.class).invoke(d, k), to = value.getBytes(StandardCharsets.UTF_8);
            if (!java.util.Arrays.equals(now, to)) BluetoothDevice.class.getMethod("setMetadata", int.class, byte[].class).invoke(d, k, to);
        } catch (ReflectiveOperationException | RuntimeException e) {
            Log.w("leafy", "headphones " + key, e);
        }
    }

    /** {@code L 80% · P 75% · etui 60%}. */
    static String about(BudsTalk t) {
        boolean pl = java.util.Locale.getDefault().getLanguage().equals("pl");
        String[] names = pl ? new String[] {"L", "P", "etui"} : new String[] {"L", "R", "case"};
        StringBuilder s = new StringBuilder();
        for (int i = 0; i < 3; i++) if (t.level[i] >= 0) s.append(s.length() == 0 ? "" : " · ").append(names[i]).append(' ').append(t.level[i]).append('%').append(t.charging[i] ? " ↑" : "");
        return s.toString();
    }

    /** What is known of a device: the words, and {@code m have.settable.now}; empty: nothing. */
    String[] of(BluetoothDevice d) {
        Line l = lines.get(d.getAddress());
        if (l == null) return new String[] {"", ""};
        return new String[] {about(l.talk), l.talk.modes == 0 ? "" : "m" + l.talk.modes + "." + l.talk.settable + "." + l.talk.mode};
    }

    void mode(BluetoothDevice d, int m) {
        Line l = lines.get(d.getAddress());
        if (l != null) new Thread(() -> {
            try {
                l.say(l.talk.ask(m));
            } catch (IOException e) {
                Log.w("leafy", "headphones", e);
            }
        }, "leafy-buds-say").start();
    }
}
