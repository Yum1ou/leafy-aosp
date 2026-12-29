package org.leafy.app;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Person;
import android.app.RemoteInput;
import android.content.BroadcastReceiver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.provider.Telephony;
import android.telephony.SmsManager;
import android.telephony.SmsMessage;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Messages: SMS and MMS in Android's own store. */
final class Texts extends Part {
    private static final String[] NEEDS = {Manifest.permission.READ_SMS, Manifest.permission.SEND_SMS, Manifest.permission.RECEIVE_SMS, Manifest.permission.READ_CONTACTS, Manifest.permission.POST_NOTIFICATIONS, Manifest.permission.READ_PHONE_STATE};
    static volatile Texts now;
    /** The conversation on the screen: it needs no notification. */
    static volatile String shown = "";

    private final android.database.ContentObserver watch = new android.database.ContentObserver(new android.os.Handler(android.os.Looper.getMainLooper())) {
        @Override public void onChange(boolean self) { if (a != null) a.tell("changed\n"); }
    };
    private boolean watching;

    @Override
    String start(Intent i) {
        now = this;
        if (i.hasExtra("thread")) return "thread " + i.getStringExtra("thread");
        Uri u = i.getData();
        String text = i.getStringExtra(Intent.EXTRA_TEXT);
        if (text == null) text = i.getStringExtra("sms_body");
        if (u != null && u.getScheme() != null && u.getScheme().matches("sms|smsto|mms|mmsto")) {
            String to = Uri.decode(u.getEncodedSchemeSpecificPart());
            int q = to.indexOf('?');
            if (q >= 0) {
                if (text == null) text = Uri.parse("x://x" + to.substring(q)).getQueryParameter("body");
                to = to.substring(0, q);
            }
            return "to " + to + "\n" + (text == null ? "" : text);
        }
        if (Intent.ACTION_SEND.equals(i.getAction())) {
            Uri pic = i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
            if (pic != null) given = pic;
            return "share " + (text == null ? "" : text);
        }
        return null;
    }

    private Uri given;

    @Override
    void stop() {
        if (now == this) now = null;
        shown = "";
        if (watching) a.getContentResolver().unregisterContentObserver(watch);
    }

    @Override
    void result(int code, Intent data) {
        if (code == 21 && data != null && data.getData() != null) {
            given = data.getData();
            a.tell("picture\n");
        }
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception {
        if (verb.startsWith("photo_")) return People.photo(a, arg, verb.equals("photo_big"));
        if (verb.equals("given")) return given == null ? null : picture(a, given, 720);
        return picture(a, Uri.parse("content://mms/part/" + arg), 900);
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        switch (verb) {
            case "role": return role(!arg.isEmpty(), "android.app.role.SMS");
            case "ready": {
                String ok = need(!arg.isEmpty(), NEEDS);
                if (!ok.isEmpty() && !watching) {
                    watching = true;
                    a.getContentResolver().registerContentObserver(Uri.parse("content://mms-sms/"), true, watch);
                }
                return ok;
            }
            case "people": return People.all(a);
            case "threads": return threads(a);
            case "thread": return thread(a, arg);
            case "id": return String.valueOf(Telephony.Threads.getOrCreateThreadId(a, new java.util.HashSet<>(java.util.Arrays.asList(arg.split("\n")))));
            case "shown":
                shown = arg;
                if (!arg.isEmpty()) read(a, arg);
                return "";
            case "read": read(a, arg); return "";
            case "send": {
                // thread, numbers with commas, then the text.
                String[] p = arg.split("\n", 3);
                send(a, p[0], p[1].split(","), p[2]);
                return "";
            }
            case "send_picture": {
                String[] p = arg.split("\n", 3);
                Uri pic = given;
                given = null;
                if (pic != null) Mms.send(a, Long.parseLong(p[0]), p[1].split(","), p[2], pic);
                return "";
            }
            case "pick": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*"), 21)); return "";
            case "nopicture": given = null; return "";
            case "drop":
                a.getContentResolver().delete(Uri.parse(arg.startsWith("m") ? "content://mms/" + arg.substring(1) : "content://sms/" + arg.substring(1)), null, null);
                return "";
            case "drop_thread": a.getContentResolver().delete(Uri.parse("content://mms-sms/conversations/" + Long.parseLong(arg)), null, null); return "";
            case "again": {
                String[] m = {"", ""};
                each(a, Uri.parse("content://sms/" + arg.substring(1)), new String[] {"address", "body", "thread_id"}, null, null, null, q -> { m[0] = q.getString(0); m[1] = q.getString(1); });
                a.getContentResolver().delete(Uri.parse("content://sms/" + arg.substring(1)), null, null);
                if (!m[0].isEmpty()) send(a, "", new String[] {m[0]}, m[1]);
                return "";
            }
            case "fetch": Mms.fetch(a, Long.parseLong(arg.substring(1))); return "";
            case "block": {
                ContentValues v = new ContentValues();
                v.put("original_number", arg);
                a.getContentResolver().insert(android.provider.BlockedNumberContract.BlockedNumbers.CONTENT_URI, v);
                return "";
            }
            case "call": open(new Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", arg, null))); return "";
            case "link": a.openUrl(arg); return "";
            case "contact": open(new Intent("com.android.contacts.action.SHOW_OR_CREATE_CONTACT", Uri.fromParts("tel", arg, null)).putExtra("phone", arg)); return "";
            case "share": open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, arg), null)); return "";
            case "view": open(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse("content://mms/part/" + arg), "image/*").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); return "";
            default: return "";
        }
    }

    /** id, numbers with commas, names with commas, contact, last words, date, unread count, how many, last kind. */
    private static String threads(Context c) {
        Map<String, String> address = new HashMap<>();
        each(c, Uri.parse("content://mms-sms/canonical-addresses"), new String[] {"_id", "address"}, null, null, null, q -> address.put(q.getString(0), q.getString(1)));
        Map<String, Integer> unread = new HashMap<>();
        each(c, Uri.parse("content://sms/inbox"), new String[] {"thread_id"}, "read=0", null, null, q -> unread.merge(q.getString(0), 1, Integer::sum));
        each(c, Uri.parse("content://mms/inbox"), new String[] {"thread_id"}, "read=0", null, null, q -> unread.merge(q.getString(0), 1, Integer::sum));
        StringBuilder b = new StringBuilder();
        Uri all = Uri.parse("content://mms-sms/conversations?simple=true");
        each(c, all, new String[] {"_id", "recipient_ids", "snippet", "date", "message_count", "snippet_cs", "has_attachment"}, null, null, "date desc", q -> {
            if (q.getInt(4) == 0) return;
            ArrayList<String> nums = new ArrayList<>(), names = new ArrayList<>();
            String person = "";
            for (String r : String.valueOf(q.getString(1)).split(" ")) {
                String n = address.get(r);
                if (n == null) continue;
                String[] who = People.who(c, n);
                nums.add(n.replace(',', ' '));
                names.add(who[0].isEmpty() ? n : who[0].replace(',', ' '));
                person = who[1];
            }
            String words = q.getString(2);
            // An MMS subject is kept as bytes that were read as Latin-1.
            if (words != null && q.getInt(5) == 106) words = new String(words.getBytes(java.nio.charset.StandardCharsets.ISO_8859_1), java.nio.charset.StandardCharsets.UTF_8);
            if (words == null || words.isEmpty()) words = q.getInt(6) == 1 ? say("Picture", "Obraz") : "";
            b.append(row(q.getLong(0), String.join(",", nums), String.join(",", names), nums.size() == 1 ? person : "", words, q.getLong(3), unread.getOrDefault(q.getString(0), 0), q.getInt(4)));
        });
        return b.toString();
    }

    /** id, from me, date, state (0 fine, 1 on its way, 2 failed, 3 to be fetched), who, text, picture's part. */
    private static String thread(Context c, String id) {
        java.util.TreeMap<String, String> rows = new java.util.TreeMap<>();
        String[] one = {id};
        each(c, Uri.parse("content://sms"), new String[] {"_id", "type", "date", "address", "body", "status"}, "thread_id=?", one, "date desc limit 600", q -> {
            int t = q.getInt(1);
            if (t == 3) return;
            int state = t == 5 ? 2 : t == 4 || t == 6 ? 1 : 0;
            rows.put(String.format("%015d%09d", q.getLong(2), q.getLong(0)), row("s" + q.getLong(0), t == 1 ? 0 : 1, q.getLong(2), state, People.who(c, q.getString(3))[0], q.getString(4), ""));
        });
        each(c, Uri.parse("content://mms"), new String[] {"_id", "msg_box", "date", "m_type", "sub"}, "thread_id=?", one, "date desc limit 200", q -> {
            long m = q.getLong(0);
            boolean mine = q.getInt(1) != 1;
            StringBuilder text = new StringBuilder();
            String[] pic = {""};
            each(c, Uri.parse("content://mms/part"), new String[] {"_id", "ct", "text"}, "mid=?", new String[] {String.valueOf(m)}, "seq", p -> {
                String ct = String.valueOf(p.getString(1));
                if (ct.startsWith("text/plain") && p.getString(2) != null) text.append(text.length() > 0 ? "\n" : "").append(p.getString(2));
                if (ct.startsWith("image/")) pic[0] = p.getString(0);
            });
            String[] who = {""};
            if (!mine) each(c, Uri.parse("content://mms/" + m + "/addr"), new String[] {"address"}, "type=137", null, null, p -> who[0] = p.getString(0));
            int state = q.getInt(3) == 130 ? 3 : q.getInt(1) == 5 ? 2 : q.getInt(1) == 4 ? 1 : 0;
            String name = People.who(c, who[0])[0];
            rows.put(String.format("%015d%09d", q.getLong(2) * 1000, m), row("m" + m, mine ? 1 : 0, q.getLong(2) * 1000, state, name.isEmpty() ? who[0] : name, text, pic[0]));
        });
        return String.join("", rows.values());
    }

    static void read(Context c, String thread) {
        ContentValues v = new ContentValues();
        v.put("read", 1);
        v.put("seen", 1);
        String[] one = {thread};
        c.getContentResolver().update(Uri.parse("content://sms"), v, "thread_id=? and read=0", one);
        c.getContentResolver().update(Uri.parse("content://mms"), v, "thread_id=? and read=0", one);
        c.getSystemService(NotificationManager.class).cancel(thread, 1);
    }

    static void send(Context c, String thread, String[] to, String text) {
        for (String n : to) {
            ContentValues v = new ContentValues();
            v.put("address", n);
            v.put("body", text);
            v.put("date", System.currentTimeMillis());
            v.put("read", 1);
            v.put("seen", 1);
            v.put("type", 4);
            if (!thread.isEmpty() && to.length == 1) v.put("thread_id", Long.parseLong(thread));
            Uri at = c.getContentResolver().insert(Uri.parse("content://sms"), v);
            SmsManager m = c.getSystemService(SmsManager.class);
            ArrayList<String> parts = m.divideMessage(text);
            ArrayList<PendingIntent> sent = new ArrayList<>();
            for (int i = 0; i < parts.size(); i++) sent.add(PendingIntent.getBroadcast(c, (int) (System.nanoTime() & 0xffffff) + i, new Intent(In.SENT, at).setClass(c, In.class), PendingIntent.FLAG_MUTABLE));
            m.sendMultipartTextMessage(n, null, parts, sent, null);
        }
    }

    /** A code in a message that brings one. */
    static String code(String text) {
        if (!Pattern.compile("(?i)kod|code|has[łl]o|otp|pin|token|verif|weryf|autoryz|potwierd").matcher(text).find()) return "";
        Matcher m = Pattern.compile("(?<![\\d+.,])(\\d{3}[ -]?\\d{3}|\\d{4,8})(?![\\d.,]\\d|\\d)").matcher(text);
        return m.find() ? m.group(1).replaceAll("[ -]", "") : "";
    }

    static void notify(Context c, String thread, String number, String text) {
        if (thread.equals(shown) && now != null && now.a.hasWindowFocus()) return;
        if (c.getSharedPreferences("muted", 0).getBoolean(thread, false)) return;
        NotificationManager n = c.getSystemService(NotificationManager.class);
        NotificationChannel ch = new NotificationChannel("messages", say("Messages", "Wiadomości"), NotificationManager.IMPORTANCE_HIGH);
        ch.enableVibration(true);
        n.createNotificationChannel(ch);
        String[] who = People.who(c, number);
        String name = who[0].isEmpty() ? number : who[0];
        Person.Builder p = new Person.Builder().setName(name);
        try {
            byte[] b = who[1].isEmpty() ? null : People.photo(c, who[1], false);
            if (b != null) p.setIcon(android.graphics.drawable.Icon.createWithData(b, 0, b.length));
        } catch (Exception e) {
            // No photo then.
        }
        Notification.MessagingStyle style = new Notification.MessagingStyle(new Person.Builder().setName(say("Me", "Ja")).build());
        for (android.service.notification.StatusBarNotification old : n.getActiveNotifications()) {
            if (!thread.equals(old.getTag())) continue;
            android.os.Parcelable[] said = old.getNotification().extras.getParcelableArray(Notification.EXTRA_MESSAGES);
            for (Notification.MessagingStyle.Message m : Notification.MessagingStyle.Message.getMessagesFromBundleArray(said)) style.addMessage(m);
        }
        style.addMessage(text, System.currentTimeMillis(), p.build());
        int id = thread.hashCode();
        PendingIntent open = PendingIntent.getActivity(c, id, new Intent(c, MainActivity.class).putExtra("thread", thread).setData(Uri.parse("leafy:" + thread)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Intent answer = new Intent(In.REPLY, Uri.parse("leafy:" + thread)).setClass(c, In.class).putExtra("number", number);
        Notification.Action reply = new Notification.Action.Builder(null, say("Reply", "Odpowiedz"), PendingIntent.getBroadcast(c, id, answer, PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
            .addRemoteInput(new RemoteInput.Builder("text").setLabel(say("Message", "Wiadomość")).build()).setAllowGeneratedReplies(false).setSemanticAction(Notification.Action.SEMANTIC_ACTION_REPLY).build();
        PendingIntent seen = PendingIntent.getBroadcast(c, id, new Intent(In.READ, Uri.parse("leafy:" + thread)).setClass(c, In.class), PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder b = new Notification.Builder(c, "messages").setSmallIcon(icon(c)).setStyle(style).setContentIntent(open).setAutoCancel(true).setCategory(Notification.CATEGORY_MESSAGE);
        String code = code(text);
        if (!code.isEmpty()) b.addAction(new Notification.Action.Builder(null, say("Copy ", "Kopiuj ") + code, PendingIntent.getBroadcast(c, id, new Intent(In.COPY, Uri.parse("leafy:" + thread)).setClass(c, In.class).putExtra("code", code), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).build());
        n.notify(thread, 1, b.addAction(reply).addAction(new Notification.Action.Builder(null, say("Read", "Przeczytane"), seen).build()).build());
    }

    /** What comes from the network, from the notifications and about what was sent. */
    public static final class In extends BroadcastReceiver {
        static final String SENT = "org.leafy.messages.SENT", REPLY = "org.leafy.messages.REPLY", READ = "org.leafy.messages.READ", COPY = "org.leafy.messages.COPY";

        @Override
        public void onReceive(Context c, Intent i) {
            String act = String.valueOf(i.getAction());
            String thread = i.getData() == null ? "" : i.getData().getSchemeSpecificPart();
            switch (act) {
                case Telephony.Sms.Intents.SMS_DELIVER_ACTION: {
                    SmsMessage[] parts = Telephony.Sms.Intents.getMessagesFromIntent(i);
                    if (parts == null || parts.length == 0) return;
                    StringBuilder text = new StringBuilder();
                    for (SmsMessage p : parts) text.append(p.getDisplayMessageBody());
                    String from = parts[0].getDisplayOriginatingAddress();
                    ContentValues v = new ContentValues();
                    v.put("address", from);
                    v.put("body", text.toString());
                    v.put("date", System.currentTimeMillis());
                    v.put("date_sent", parts[0].getTimestampMillis());
                    v.put("read", 0);
                    v.put("seen", 0);
                    v.put("sub_id", i.getIntExtra("subscription", -1));
                    long id = Telephony.Threads.getOrCreateThreadId(c, String.valueOf(from));
                    v.put("thread_id", id);
                    c.getContentResolver().insert(Telephony.Sms.Inbox.CONTENT_URI, v);
                    Texts.notify(c, String.valueOf(id), from, text.toString());
                    return;
                }
                case Telephony.Sms.Intents.WAP_PUSH_DELIVER_ACTION: Mms.pushed(c, i.getByteArrayExtra("data")); return;
                case Mms.GOT: Mms.got(c, i, getResultCode()); return;
                case Mms.WENT: Mms.went(c, i, getResultCode()); return;
                case SENT: {
                    ContentValues v = new ContentValues();
                    v.put("type", getResultCode() == android.app.Activity.RESULT_OK ? 2 : 5);
                    c.getContentResolver().update(i.getData(), v, null, null);
                    return;
                }
                case REPLY: {
                    android.os.Bundle said = RemoteInput.getResultsFromIntent(i);
                    CharSequence text = said == null ? null : said.getCharSequence("text");
                    if (text != null && text.length() > 0) send(c, thread, new String[] {i.getStringExtra("number")}, text.toString());
                    read(c, thread);
                    return;
                }
                case READ: read(c, thread); return;
                case COPY:
                    c.getSystemService(android.content.ClipboardManager.class).setPrimaryClip(android.content.ClipData.newPlainText("", i.getStringExtra("code")));
                    read(c, thread);
                    return;
                default:
            }
        }
    }

    /** "Can't talk now" from a phone app. */
    public static final class Quick extends android.app.IntentService {
        public Quick() { super("quick"); }
        @Override
        protected void onHandleIntent(Intent i) {
            String text = i == null ? null : i.getStringExtra(Intent.EXTRA_TEXT);
            if (text == null || i.getData() == null) return;
            String to = Uri.decode(i.getData().getEncodedSchemeSpecificPart());
            send(this, String.valueOf(Telephony.Threads.getOrCreateThreadId(this, to)), new String[] {to}, text);
        }
    }
}
