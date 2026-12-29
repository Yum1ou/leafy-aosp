package org.leafy.app;

import android.app.PendingIntent;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.provider.Telephony;
import android.telephony.SmsManager;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** MMS as it goes over the air (OMA MMS encapsulation over WSP), written and
 *  read here because Android keeps its own code for this to itself. */
final class Mms {
    static final String GOT = "org.leafy.messages.GOT", WENT = "org.leafy.messages.WENT";

    static final class Piece {
        String type = "";
        byte[] data = {};
    }

    static final class Pdu {
        int kind;
        String place = "", from = "", id = "", subject = "";
        List<String> to = new ArrayList<>();
        long date;
        List<Piece> pieces = new ArrayList<>();
    }

    // ---------------------------------------------------------------- writing

    private static void number(ByteArrayOutputStream o, long v) {
        int n = 1;
        while (n < 9 && v >> (7 * n) != 0) n++;
        for (int i = n - 1; i >= 0; i--) o.write((int) (v >> (7 * i) & 0x7f) | (i > 0 ? 0x80 : 0));
    }

    private static void text(ByteArrayOutputStream o, String s) {
        byte[] b = s.getBytes(StandardCharsets.UTF_8);
        if (b.length > 0 && (b[0] & 0x80) != 0) o.write(0x7f);
        o.writeBytes(b);
        o.write(0);
    }

    private static void length(ByteArrayOutputStream o, int n) {
        if (n < 31) {
            o.write(n);
        } else {
            o.write(31);
            number(o, n);
        }
    }

    /** A message to send: numbers, its pieces. */
    static byte[] write(String id, String[] to, List<Piece> pieces) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        o.write(0x8c); o.write(0x80);                  // M-Send.req
        o.write(0x98); text(o, id);                    // transaction
        o.write(0x8d); o.write(0x92);                  // version 1.2
        o.write(0x89); o.write(1); o.write(0x81);      // from: put in by the network
        for (String n : to) {
            o.write(0x97);
            text(o, n.contains("@") ? n : n.replaceAll("[^0-9+*#]", "") + "/TYPE=PLMN");
        }
        o.write(0x8a); o.write(0x80);                  // personal
        o.write(0x86); o.write(0x81);                  // no delivery report
        o.write(0x90); o.write(0x81);                  // no read report
        o.write(0x84); o.write(0xa3);                  // multipart/mixed
        number(o, pieces.size());
        int i = 0;
        for (Piece p : pieces) {
            String name = "p" + i++;
            ByteArrayOutputStream type = new ByteArrayOutputStream();
            ByteArrayOutputStream inner = new ByteArrayOutputStream();
            text(inner, p.type);
            if (p.type.startsWith("text/")) { inner.write(0x81); inner.write(0xea); }   // utf-8
            inner.write(0x85); text(inner, name);
            length(type, inner.size());
            type.writeBytes(inner.toByteArray());
            type.write(0x8e); text(type, name);        // content-location
            number(o, type.size());
            number(o, p.data.length);
            o.writeBytes(type.toByteArray());
            o.writeBytes(p.data);
        }
        return o.toByteArray();
    }

    /** The answer the network waits for after a message was fetched. */
    static byte[] thanks(String id) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        o.write(0x8c); o.write(0x83);
        o.write(0x98); text(o, id);
        o.write(0x8d); o.write(0x92);
        o.write(0x95); o.write(0x81);
        return o.toByteArray();
    }

    // ---------------------------------------------------------------- reading

    private static final String[] TYPES = {"*/*", "text/*", "text/html", "text/plain", "text/x-hdml", "text/x-ttml", "text/x-vCalendar", "text/x-vCard", "text/vnd.wap.wml", "text/vnd.wap.wmlscript",
        "application/vnd.wap.wta-event", "multipart/*", "multipart/mixed", "multipart/form-data", "multipart/byteranges", "multipart/alternative", "application/*", "application/java-vm",
        "application/x-www-form-urlencoded", "application/x-hdmlc", "application/vnd.wap.wmlc", "application/vnd.wap.wmlscriptc", "application/vnd.wap.wta-eventc", "application/vnd.wap.uaprof",
        "application/vnd.wap.wtls-ca-certificate", "application/vnd.wap.wtls-user-certificate", "application/x-x509-ca-cert", "application/x-x509-user-cert", "image/*", "image/gif", "image/jpeg", "image/tiff",
        "image/png", "image/vnd.wap.wbmp", "application/vnd.wap.multipart.*", "application/vnd.wap.multipart.mixed", "application/vnd.wap.multipart.form-data", "application/vnd.wap.multipart.byteranges",
        "application/vnd.wap.multipart.alternative", "application/xml", "text/xml", "application/vnd.wap.wbxml"};

    private static final class In {
        final byte[] b;
        int at;
        In(byte[] b) { this.b = b; }
        boolean more() { return at < b.length; }
        int peek() { return at < b.length ? b[at] & 0xff : 0; }
        int next() {
            if (at >= b.length) throw new IllegalArgumentException("cut short");
            return b[at++] & 0xff;
        }
        long number() {
            long v = 0;
            for (int i = 0; i < 9; i++) {
                int c = next();
                v = v << 7 | c & 0x7f;
                if ((c & 0x80) == 0) break;
            }
            return v;
        }
        int length() {
            int c = next();
            return c == 31 ? (int) Math.min(number(), b.length) : c;
        }
        long whole() {
            long v = 0;
            for (int n = Math.min(next(), 8); n > 0; n--) v = v << 8 | next();
            return v;
        }
        String text() {
            if (peek() == 0x7f || peek() == '"') at++;
            int from = at;
            while (at < b.length && b[at] != 0) at++;
            String s = new String(b, from, at - from, StandardCharsets.UTF_8);
            at++;
            return s;
        }
        /** Text that may say its character set. */
        String said() {
            int c = peek();
            if (c == 0 || c > 31) return text();
            int end = length() + at;
            long set = 106;
            if (peek() >= 0x80) set = next() & 0x7f;
            else if (peek() < 31) set = whole();
            int from = at;
            while (at < b.length && b[at] != 0) at++;
            String s = new String(b, from, Math.max(0, at - from), set == 106 ? StandardCharsets.UTF_8 : set == 1000 || set == 1015 ? StandardCharsets.UTF_16 : StandardCharsets.ISO_8859_1);
            at = Math.max(at, end);
            return s;
        }
        String type() {
            int c = peek();
            if (c >= 0x80) return named(next() & 0x7f);
            if (c > 31) return text();
            int end = length() + at;
            String t = peek() >= 0x80 ? named(next() & 0x7f) : peek() > 31 ? text() : named((int) whole());
            at = end;
            return t;
        }
        private static String named(int i) { return i < TYPES.length ? TYPES[i] : "application/octet-stream"; }
        /** Over a value we have no use for. */
        void skip() {
            int c = peek();
            if (c >= 0x80) at++;
            else if (c > 31 || c == 0) text();
            else at = length() + at;
        }
    }

    private static String bare(String address) {
        int cut = address.indexOf("/TYPE=");
        return cut < 0 ? address : address.substring(0, cut);
    }

    static Pdu read(byte[] data) {
        Pdu p = new Pdu();
        In i = new In(data);
        while (i.more()) {
            int field = i.next();
            switch (field) {
                case 0x8c: p.kind = i.next(); break;
                case 0x98: p.id = i.text(); break;
                case 0x83: p.place = i.text(); break;
                case 0x96: p.subject = i.said(); break;
                case 0x97: p.to.add(bare(i.said())); break;
                case 0x85: p.date = i.whole(); break;
                case 0x89: {
                    int end = i.length() + i.at;
                    if (i.next() == 0x80) p.from = bare(i.said());
                    i.at = end;
                    break;
                }
                case 0x84: {
                    i.type();
                    if (!i.more()) break;
                    for (long n = Math.min(i.number(), 64); n > 0 && i.more(); n--) {
                        int head = (int) i.number(), body = (int) i.number();
                        int from = i.at;
                        Piece one = new Piece();
                        one.type = i.type();
                        i.at = from + head;
                        if (head < 0 || body < 0 || i.at + body > data.length) return p;
                        one.data = Arrays.copyOfRange(data, i.at, i.at + body);
                        i.at += body;
                        p.pieces.add(one);
                    }
                    return p;
                }
                default: i.skip();
            }
        }
        return p;
    }

    // ---------------------------------------------------------------- Android

    /** Android's MMS service reads and writes the file through this. */
    public static final class Files extends android.content.ContentProvider {
        @Override public boolean onCreate() { return true; }
        @Override public android.os.ParcelFileDescriptor openFile(Uri u, String mode) throws java.io.FileNotFoundException {
            return android.os.ParcelFileDescriptor.open(file(getContext(), u), android.os.ParcelFileDescriptor.parseMode(mode));
        }
        @Override public android.database.Cursor query(Uri u, String[] a, String b, String[] c, String d) { return null; }
        @Override public String getType(Uri u) { return "application/vnd.wap.mms-message"; }
        @Override public Uri insert(Uri u, ContentValues v) { return null; }
        @Override public int delete(Uri u, String s, String[] a) { return 0; }
        @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
    }

    private static File file(Context c, Uri u) {
        File dir = new File(c.getCacheDir(), "mms");
        dir.mkdirs();
        return new File(dir, new File(String.valueOf(u.getLastPathSegment())).getName());
    }

    private static Uri fresh(String name) { return Uri.parse("content://org.leafy.messages.mms/" + name); }

    private static PendingIntent back(Context c, String act, Uri data, String more) {
        return PendingIntent.getBroadcast(c, 0, new Intent(act, data).setClass(c, Texts.In.class).putExtra("more", more), PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    static void send(Context c, long thread, String[] to, String words, Uri picture) throws Exception {
        List<Piece> all = new ArrayList<>();
        Piece pic = new Piece();
        // Networks take about 300 kB; smaller until it fits.
        for (int side = 1600; side > 200; side = side * 2 / 3) {
            pic.data = Part.picture(c, picture, side);
            if (pic.data.length < 280_000) break;
        }
        pic.type = pic.data.length > 3 && pic.data[1] == 'P' ? "image/png" : "image/jpeg";
        all.add(pic);
        if (!words.isEmpty()) {
            Piece t = new Piece();
            t.type = "text/plain";
            t.data = words.getBytes(StandardCharsets.UTF_8);
            all.add(t);
        }
        String id = "T" + Long.toHexString(System.currentTimeMillis());
        Uri at = keep(c, thread, 4, 128, System.currentTimeMillis() / 1000, "", to, "", id, all);
        Uri f = fresh(id);
        try (OutputStream o = new java.io.FileOutputStream(file(c, f))) { o.write(write(id, to, all)); }
        c.grantUriPermission("com.android.mms.service", f, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        c.getSystemService(SmsManager.class).sendMultimediaMessage(c, f, null, null, back(c, WENT, at, ""));
    }

    static void went(Context c, Intent i, int result) {
        ContentValues v = new ContentValues();
        v.put("msg_box", result == android.app.Activity.RESULT_OK ? 2 : 5);
        c.getContentResolver().update(i.getData(), v, null, null);
    }

    /** Into Android's store. */
    private static Uri keep(Context c, long thread, int box, int kind, long date, String from, String[] to, String place, String id, List<Piece> all) throws Exception {
        ContentValues v = new ContentValues();
        v.put("thread_id", thread);
        v.put("msg_box", box);
        v.put("m_type", kind);
        v.put("date", date);
        v.put("read", box == 1 ? 0 : 1);
        v.put("seen", box == 1 ? 0 : 1);
        v.put("tr_id", id);
        if (!place.isEmpty()) v.put("ct_l", place);
        v.put("ct_t", "application/vnd.wap.multipart.mixed");
        Uri at = c.getContentResolver().insert(Uri.parse("content://mms"), v);
        String m = at.getLastPathSegment();
        parts(c, m, all);
        for (String n : box == 1 ? new String[] {from} : to) {
            ContentValues w = new ContentValues();
            w.put("address", n);
            w.put("charset", 106);
            w.put("type", box == 1 ? 137 : 151);
            c.getContentResolver().insert(Uri.parse("content://mms/" + m + "/addr"), w);
        }
        return at;
    }

    private static void parts(Context c, String m, List<Piece> all) throws Exception {
        int seq = 0;
        for (Piece p : all) {
            ContentValues w = new ContentValues();
            w.put("ct", p.type);
            w.put("seq", seq++);
            boolean words = p.type.startsWith("text/plain");
            if (words) {
                w.put("text", new String(p.data, StandardCharsets.UTF_8));
                w.put("chset", 106);
            }
            Uri part = c.getContentResolver().insert(Uri.parse("content://mms/" + m + "/part"), w);
            if (!words && part != null) try (OutputStream o = c.getContentResolver().openOutputStream(part)) { o.write(p.data); }
        }
    }

    /** The network says there is one. */
    static void pushed(Context c, byte[] data) {
        try {
            Pdu p = read(data);
            if (p.kind != 0x82 || p.place.isEmpty()) return;
            long thread = Telephony.Threads.getOrCreateThreadId(c, p.from.isEmpty() ? "?" : p.from);
            Uri at = keep(c, thread, 1, 130, System.currentTimeMillis() / 1000, p.from, new String[0], p.place, p.id, new ArrayList<>());
            fetch(c, Long.parseLong(at.getLastPathSegment()));
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
        }
    }

    static void fetch(Context c, long id) throws Exception {
        String[] place = {""};
        Uri at = Uri.parse("content://mms/" + id);
        Part.each(c, at, new String[] {"ct_l"}, null, null, null, q -> place[0] = q.getString(0));
        if (place[0] == null || place[0].isEmpty()) return;
        Uri f = fresh("in" + id);
        file(c, f).createNewFile();
        c.grantUriPermission("com.android.mms.service", f, Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        c.getSystemService(SmsManager.class).downloadMultimediaMessage(c, place[0], f, null, back(c, GOT, at, "in" + id));
    }

    static void got(Context c, Intent i, int result) {
        if (result != android.app.Activity.RESULT_OK) return;
        File f = file(c, fresh(i.getStringExtra("more")));
        try {
            Pdu p = read(java.nio.file.Files.readAllBytes(f.toPath()));
            String m = i.getData().getLastPathSegment();
            parts(c, m, p.pieces);
            ContentValues v = new ContentValues();
            v.put("m_type", 132);
            c.getContentResolver().update(i.getData(), v, null, null);
            String words = Part.say("Picture", "Obraz");
            for (Piece x : p.pieces) if (x.type.startsWith("text/plain")) words = new String(x.data, StandardCharsets.UTF_8);
            String[] thread = {""};
            Part.each(c, i.getData(), new String[] {"thread_id"}, null, null, null, q -> thread[0] = q.getString(0));
            Texts.notify(c, thread[0], p.from, words);
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
        } finally {
            f.delete();
        }
    }

    private Mms() {}
}
