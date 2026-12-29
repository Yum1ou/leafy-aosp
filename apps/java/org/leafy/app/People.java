package org.leafy.app;

import android.content.ContentProviderOperation;
import android.content.ContentUris;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.ContactsContract;
import android.provider.ContactsContract.CommonDataKinds.Email;
import android.provider.ContactsContract.CommonDataKinds.Phone;
import android.provider.ContactsContract.CommonDataKinds.StructuredName;
import android.provider.ContactsContract.Contacts;
import android.provider.ContactsContract.Data;
import android.provider.ContactsContract.RawContacts;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;

/** Contacts, for the phone and for messages. */
final class People {
    private static final Map<String, String[]> NAMES = new HashMap<>();

    static void forget() { synchronized (NAMES) { NAMES.clear(); } }

    /** id, lookup key, name, starred, has a photo, then "type;label;number" and "@type;label;address" fields. */
    static String all(Context c) {
        Map<Long, StringBuilder> rows = new java.util.LinkedHashMap<>();
        Part.each(c, Contacts.CONTENT_URI, new String[] {"_id", "lookup", "display_name", "starred", "photo_id"}, null, null, "sort_key", q ->
            rows.put(q.getLong(0), new StringBuilder(Part.row(q.getLong(0), q.getString(1), q.getString(2), q.getInt(3), q.isNull(4) ? 0 : 1).trim())));
        Part.each(c, Data.CONTENT_URI, new String[] {"contact_id", "mimetype", "data1", "data2", "data3"}, "mimetype in (?,?)",
            new String[] {Phone.CONTENT_ITEM_TYPE, Email.CONTENT_ITEM_TYPE}, "is_super_primary desc, _id", q -> {
                StringBuilder b = rows.get(q.getLong(0));
                if (b == null || q.getString(2) == null) return;
                boolean mail = q.getString(1).equals(Email.CONTENT_ITEM_TYPE);
                CharSequence label = mail ? Email.getTypeLabel(c.getResources(), q.getInt(3), q.getString(4)) : Phone.getTypeLabel(c.getResources(), q.getInt(3), q.getString(4));
                b.append('\t').append(mail ? "@" : "").append(q.getInt(3)).append(';').append(Part.f(label.toString()).replace(';', ',')).append(';').append(Part.f(q.getString(2)));
            });
        StringBuilder out = new StringBuilder();
        for (StringBuilder b : rows.values()) out.append(b).append('\n');
        return out.toString();
    }

    /** Name and contact id of a number: {"", ""} when nobody has it. */
    static String[] who(Context c, String number) {
        if (number == null || number.isEmpty()) return new String[] {"", ""};
        synchronized (NAMES) {
            String[] known = NAMES.get(number);
            if (known != null) return known;
        }
        String[] found = {"", ""};
        Part.each(c, Uri.withAppendedPath(ContactsContract.PhoneLookup.CONTENT_FILTER_URI, Uri.encode(number)), new String[] {"display_name", "_id"}, null, null, null, q -> {
            found[0] = q.getString(0) == null ? "" : q.getString(0);
            found[1] = String.valueOf(q.getLong(1));
        });
        synchronized (NAMES) { NAMES.put(number, found); }
        return found;
    }

    static byte[] photo(Context c, String id, boolean big) throws Exception {
        try (InputStream in = Contacts.openContactPhotoInputStream(c.getContentResolver(), ContentUris.withAppendedId(Contacts.CONTENT_URI, Long.parseLong(id)), big)) {
            return in == null ? null : in.readAllBytes();
        }
    }

    static void star(Context c, String id, boolean on) {
        android.content.ContentValues v = new android.content.ContentValues();
        v.put("starred", on ? 1 : 0);
        c.getContentResolver().update(ContentUris.withAppendedId(Contacts.CONTENT_URI, Long.parseLong(id)), v, null, null);
    }

    static void delete(Context c, String key) { c.getContentResolver().delete(Uri.withAppendedPath(Contacts.CONTENT_LOOKUP_URI, Uri.encode(key)), null, null); }

    /** Lines: contact id (empty: a new one), name, then "type;number" and "@type;address". Returns the id. */
    static String save(Context c, String[] l) throws Exception {
        ArrayList<ContentProviderOperation> ops = new ArrayList<>();
        long raw = -1;
        if (!l[0].isEmpty()) {
            try (Cursor q = c.getContentResolver().query(RawContacts.CONTENT_URI, new String[] {"_id"}, "contact_id=? and deleted=0", new String[] {l[0]}, "_id")) {
                if (q != null && q.moveToFirst()) raw = q.getLong(0);
            }
        }
        if (raw < 0) {
            ops.add(ContentProviderOperation.newInsert(RawContacts.CONTENT_URI).withValue("account_type", null).withValue("account_name", null).build());
        } else {
            // Numbers of every raw contact are shown as one list: what stays is written to the first.
            ops.add(ContentProviderOperation.newDelete(Data.CONTENT_URI).withSelection("contact_id=? and mimetype in (?,?)", new String[] {l[0], Phone.CONTENT_ITEM_TYPE, Email.CONTENT_ITEM_TYPE}).build());
            ops.add(ContentProviderOperation.newDelete(Data.CONTENT_URI).withSelection("raw_contact_id=? and mimetype=?", new String[] {String.valueOf(raw), StructuredName.CONTENT_ITEM_TYPE}).build());
        }
        for (int i = 1; i < l.length; i++) {
            if (l[i].isEmpty()) continue;
            ContentProviderOperation.Builder b = ContentProviderOperation.newInsert(Data.CONTENT_URI);
            if (raw < 0) b.withValueBackReference("raw_contact_id", 0); else b.withValue("raw_contact_id", raw);
            if (i == 1) {
                b.withValue("mimetype", StructuredName.CONTENT_ITEM_TYPE).withValue("data1", l[i]);
            } else {
                boolean mail = l[i].startsWith("@");
                String[] p = l[i].substring(mail ? 1 : 0).split(";", 2);
                b.withValue("mimetype", mail ? Email.CONTENT_ITEM_TYPE : Phone.CONTENT_ITEM_TYPE).withValue("data1", p[1]).withValue("data2", Integer.parseInt(p[0]));
            }
            ops.add(b.build());
        }
        android.content.ContentProviderResult[] done = c.getContentResolver().applyBatch(ContactsContract.AUTHORITY, ops);
        forget();
        if (raw < 0) raw = ContentUris.parseId(done[0].uri);
        String[] id = {""};
        Part.each(c, ContentUris.withAppendedId(RawContacts.CONTENT_URI, raw), new String[] {"contact_id"}, null, null, null, q -> id[0] = q.getString(0));
        return id[0];
    }

    /** Adds those who are not here yet; how many were added. */
    static int add(Context c, java.util.List<Cards.One> all) {
        java.util.Set<String> here = new java.util.HashSet<>();
        Part.each(c, Phone.CONTENT_URI, new String[] {"display_name", "data1"}, null, null, null, q -> here.add(key(q.getString(0), q.getString(1))));
        Part.each(c, Email.CONTENT_URI, new String[] {"display_name", "data1"}, null, null, null, q -> here.add(key(q.getString(0), q.getString(1))));
        int n = 0;
        for (Cards.One o : all) {
            boolean known = !o.phones.isEmpty() || !o.mails.isEmpty();
            for (String[] p : o.phones) known &= here.contains(key(o.name, p[0]));
            for (String[] p : o.mails) known &= here.contains(key(o.name, p[0]));
            if (known) continue;
            ArrayList<ContentProviderOperation> ops = new ArrayList<>();
            ops.add(ContentProviderOperation.newInsert(RawContacts.CONTENT_URI).withValue("account_type", null).withValue("account_name", null).build());
            if (!o.name.isEmpty()) ops.add(row(StructuredName.CONTENT_ITEM_TYPE, o.name, null));
            for (String[] p : o.phones) ops.add(row(Phone.CONTENT_ITEM_TYPE, p[0], p[1]));
            for (String[] p : o.mails) ops.add(row(Email.CONTENT_ITEM_TYPE, p[0], p[1]));
            for (String[] p : o.places) ops.add(row(ContactsContract.CommonDataKinds.StructuredPostal.CONTENT_ITEM_TYPE, p[0], p[1]));
            if (!o.org.isEmpty() || !o.title.isEmpty()) ops.add(ContentProviderOperation.newInsert(Data.CONTENT_URI).withValueBackReference("raw_contact_id", 0).withValue("mimetype", ContactsContract.CommonDataKinds.Organization.CONTENT_ITEM_TYPE).withValue("data1", o.org).withValue("data4", o.title).build());
            if (!o.note.isEmpty()) ops.add(row(ContactsContract.CommonDataKinds.Note.CONTENT_ITEM_TYPE, o.note, null));
            if (!o.born.isEmpty()) ops.add(row(ContactsContract.CommonDataKinds.Event.CONTENT_ITEM_TYPE, o.born, "3"));
            // More than this does not fit through to the other side.
            if (o.face != null && o.face.length < 400_000) ops.add(ContentProviderOperation.newInsert(Data.CONTENT_URI).withValueBackReference("raw_contact_id", 0).withValue("mimetype", ContactsContract.CommonDataKinds.Photo.CONTENT_ITEM_TYPE).withValue("data15", o.face).build());
            try {
                c.getContentResolver().applyBatch(ContactsContract.AUTHORITY, ops);
                n++;
            } catch (Exception e) {
                android.util.Log.w("leafy", "contact", e);
            }
        }
        forget();
        return n;
    }

    private static String key(String name, String value) { return name + "\t" + (value == null ? "" : value.contains("@") ? value.toLowerCase(java.util.Locale.ROOT) : value.replaceAll("[^0-9+]", "")); }

    private static ContentProviderOperation row(String kind, String value, String type) {
        ContentProviderOperation.Builder b = ContentProviderOperation.newInsert(Data.CONTENT_URI).withValueBackReference("raw_contact_id", 0).withValue("mimetype", kind).withValue("data1", value);
        if (type != null) b.withValue("data2", Integer.parseInt(type));
        return b.build();
    }

    /** Everybody, as one vCard file. */
    static void all(Context c, Uri to) throws Exception {
        java.util.List<String> keys = new ArrayList<>();
        Part.each(c, Contacts.CONTENT_URI, new String[] {"lookup"}, null, null, null, q -> keys.add(q.getString(0)));
        try (java.io.OutputStream out = c.getContentResolver().openOutputStream(to, "wt")) {
            for (String k : keys) try (InputStream in = c.getContentResolver().openInputStream(Uri.withAppendedPath(Contacts.CONTENT_VCARD_URI, Uri.encode(k)))) {
                if (in != null) in.transferTo(out);
            }
        }
    }

    private People() {}
}
