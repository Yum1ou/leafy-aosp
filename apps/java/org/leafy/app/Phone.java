package org.leafy.app;

import android.Manifest;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.provider.CallLog;
import android.telecom.TelecomManager;

/** The phone: contacts, the log and calls (which live in Calls). */
final class Phone extends Part {
    private static final String[] NEEDS = {Manifest.permission.READ_CONTACTS, Manifest.permission.WRITE_CONTACTS, Manifest.permission.READ_CALL_LOG,
        Manifest.permission.WRITE_CALL_LOG, Manifest.permission.CALL_PHONE, Manifest.permission.POST_NOTIFICATIONS, Manifest.permission.READ_PHONE_STATE};
    static volatile Phone now;

    private final android.database.ContentObserver watch = new android.database.ContentObserver(new android.os.Handler(android.os.Looper.getMainLooper())) {
        @Override public void onChange(boolean self) {
            People.forget();
            if (a != null) a.tell("changed\n");
        }
    };
    private boolean watching;

    @Override
    String start(Intent i) {
        now = this;
        String act = i.getAction() == null ? "" : i.getAction();
        if (i.hasExtra("call")) {
            // A call comes over everything, the lock screen too.
            a.setShowWhenLocked(true);
            a.setTurnScreenOn(true);
            new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(Calls::seen, 400);
            return "call";
        }
        Uri u = i.getData();
        if (Answer.picks(i)) {
            String of = i.getType() == null && u != null ? a.getContentResolver().getType(u) : String.valueOf(i.getType());
            return "pick " + (of == null ? "" : of.contains("phone") ? "phone" : of.contains("email") ? "mail" : "");
        }
        Uri file = act.equals(Intent.ACTION_SEND) ? i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class) : u;
        if (file != null && i.getType() != null && i.getType().matches("text/(x-)?vcard|text/directory")) {
            i.setType(null);
            look(file);
            return "people";
        }
        if (act.equals(Intent.ACTION_DIAL) || act.equals(Intent.ACTION_VIEW) || act.equals(Intent.ACTION_CALL_BUTTON)) {
            if (u != null && "tel".equals(u.getScheme())) return "dial " + Uri.decode(u.getEncodedSchemeSpecificPart());
            if (u != null && String.valueOf(u).startsWith("content://com.android.contacts/contacts")) {
                String[] id = {""};
                each(a, u, new String[] {"_id"}, null, null, null, q -> id[0] = q.getString(0));
                return "person " + id[0];
            }
            if ("vnd.android.cursor.dir/calls".equals(i.getType())) return "recent";
            return "dial ";
        }
        if (act.equals(Intent.ACTION_INSERT) || act.equals(Intent.ACTION_INSERT_OR_EDIT) || act.equals("com.android.contacts.action.SHOW_OR_CREATE_CONTACT")) {
            String number = i.getStringExtra("phone");
            if (number == null && u != null) number = u.getSchemeSpecificPart();
            return "new " + (number == null ? "" : number);
        }
        return null;
    }

    @Override
    void stop() {
        if (now == this) now = null;
        if (watching) a.getContentResolver().unregisterContentObserver(watch);
    }

    @Override
    byte[] bytes(String verb, String arg) throws Exception { return People.photo(a, arg, verb.equals("photo_big")); }

    @Override
    String ask(String verb, String arg) throws Exception {
        TelecomManager t = a.getSystemService(TelecomManager.class);
        switch (verb) {
            case "ready": {
                String ok = need(!arg.isEmpty(), NEEDS);
                if (!ok.isEmpty() && !watching) {
                    watching = true;
                    a.getContentResolver().registerContentObserver(CallLog.Calls.CONTENT_URI, true, watch);
                    a.getContentResolver().registerContentObserver(android.provider.ContactsContract.AUTHORITY_URI, true, watch);
                }
                return ok;
            }
            case "role": return role(!arg.isEmpty(), "android.app.role.DIALER");
            case "people": return People.all(a);
            case "log": {
                StringBuilder b = new StringBuilder();
                Uri few = CallLog.Calls.CONTENT_URI.buildUpon().appendQueryParameter("limit", "400").build();
                each(a, few, new String[] {"_id", "number", "type", "date", "duration", "new", "name", "geocoded_location"}, null, null, "date desc", q -> {
                    String[] who = People.who(a, q.getString(1));
                    b.append(row(q.getLong(0), q.getString(1), who[0].isEmpty() ? q.getString(6) : who[0], who[1], q.getInt(2), q.getLong(3), q.getLong(4), q.getInt(5), q.getString(7)));
                });
                return b.toString();
            }
            case "seen":
                t.cancelMissedCallsNotification();
                Calls.missed(a, 0, "");
                return "";
            case "call": {
                Bundle x = new Bundle();
                if (need(true, Manifest.permission.CALL_PHONE).isEmpty()) return "";
                t.placeCall(Uri.fromParts("tel", arg, null), x);
                return "1";
            }
            case "voicemail":
                t.placeCall(Uri.fromParts("voicemail", "", null), null);
                return "";
            case "forget":
                // One entry, all of a number, or everything.
                if (arg.isEmpty()) a.getContentResolver().delete(CallLog.Calls.CONTENT_URI, null, null);
                else a.getContentResolver().delete(CallLog.Calls.CONTENT_URI, "_id in (" + arg.replaceAll("[^0-9,]", "") + ")", null);
                return "";
            case "picked": {
                // The contact; or one of its numbers or addresses.
                String[] p = arg.split("\t", 2);
                Uri[] of = {null};
                if (p.length < 2) of[0] = android.provider.ContactsContract.Contacts.getLookupUri(a.getContentResolver(), android.content.ContentUris.withAppendedId(android.provider.ContactsContract.Contacts.CONTENT_URI, Long.parseLong(arg)));
                else each(a, android.provider.ContactsContract.Data.CONTENT_URI, new String[] {"_id"}, "contact_id=? and data1=?", p, null, q -> of[0] = android.content.ContentUris.withAppendedId(android.provider.ContactsContract.Data.CONTENT_URI, q.getLong(0)));
                if (of[0] != null) Answer.give(a, of[0]);
                return "";
            }
            case "star": People.star(a, arg.substring(1), arg.charAt(0) == '+'); return "";
            case "delete": People.delete(a, arg); return "";
            case "save": return People.save(a, arg.split("\n", -1));
            case "message": open(new Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", arg, null))); return "";
            case "mail": open(new Intent(Intent.ACTION_SENDTO, Uri.fromParts("mailto", arg, null))); return "";
            case "share": {
                Uri u = Uri.withAppendedPath(android.provider.ContactsContract.Contacts.CONTENT_VCARD_URI, Uri.encode(arg));
                open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/x-vcard").putExtra(Intent.EXTRA_STREAM, u), null));
                return "";
            }
            case "blocked": return android.provider.BlockedNumberContract.canCurrentUserBlockNumbers(a) && android.provider.BlockedNumberContract.isBlocked(a, arg) ? "1" : "";
            case "block": {
                android.content.ContentValues v = new android.content.ContentValues();
                v.put("original_number", arg.substring(1));
                Uri all = android.provider.BlockedNumberContract.BlockedNumbers.CONTENT_URI;
                if (arg.charAt(0) == '+') a.getContentResolver().insert(all, v);
                else android.provider.BlockedNumberContract.unblock(a, arg.substring(1));
                return "";
            }
            case "photo": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*"), 20)); face = arg; return "";
            case "cards": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"text/x-vcard", "text/vcard", "text/directory"}), 21)); return "";
            case "keep": a.runOnUiThread(() -> a.startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("text/x-vcard").putExtra(Intent.EXTRA_TITLE, say("Contacts", "Kontakty") + ".vcf"), 22)); return "";
            case "add": {
                java.util.List<Cards.One> all = cards;
                cards = java.util.List.of();
                new Thread(() -> a.tell("added\n" + People.add(a, all))).start();
                return "";
            }
            case "calls": return Calls.list(a);
            case "over": a.runOnUiThread(() -> { a.setShowWhenLocked(false); a.setTurnScreenOn(false); }); return "";
            default: return Calls.act(verb, arg);
        }
    }

    private String face = "";

    /** A new photo for the contact that is open. */
    /** People read from a file, before the user says yes. */
    private volatile java.util.List<Cards.One> cards = java.util.List.of();

    private void look(Uri file) {
        new Thread(() -> {
            try (java.io.InputStream in = a.getContentResolver().openInputStream(file)) {
                byte[] b = in.readNBytes(64 << 20);
                cards = Cards.read(b);
            } catch (Exception e) {
                android.util.Log.w("leafy", "cards", e);
                cards = java.util.List.of();
            }
            a.tell("cards\n" + cards.size());
        }).start();
    }

    @Override
    void result(int code, Intent data) {
        if (data != null && data.getData() != null && code == 21) look(data.getData());
        if (data != null && data.getData() != null && code == 22) new Thread(() -> {
            try {
                People.all(a, data.getData());
                a.tell("kept\n1");
            } catch (Exception e) {
                android.util.Log.w("leafy", "keep", e);
                a.tell("kept\n0");
            }
        }).start();
        if (code != 20 || data == null || data.getData() == null) return;
        new Thread(() -> {
            try {
                byte[] b = picture(a, data.getData(), 720);
                long[] raw = {-1};
                each(a, android.provider.ContactsContract.RawContacts.CONTENT_URI, new String[] {"_id"}, "contact_id=? and deleted=0", new String[] {face}, "_id desc", q -> raw[0] = q.getLong(0));
                if (raw[0] < 0) return;
                Uri to = Uri.withAppendedPath(android.content.ContentUris.withAppendedId(android.provider.ContactsContract.RawContacts.CONTENT_URI, raw[0]), "display_photo");
                try (java.io.OutputStream out = a.getContentResolver().openOutputStream(to, "rw")) { out.write(b); }
                a.tell("changed\n");
            } catch (Exception e) {
                android.util.Log.w("leafy", e);
            }
        }).start();
    }
}
