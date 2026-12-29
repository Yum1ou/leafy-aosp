package org.leafy.app;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.provider.CalendarContract;
import android.provider.CalendarContract.Calendars;
import android.provider.CalendarContract.Events;
import android.provider.CalendarContract.Instances;
import android.provider.CalendarContract.Reminders;

/** The calendar in Android's own store, which other apps and accounts fill too. */
final class Dates extends Part {
    private final android.database.ContentObserver watch = new android.database.ContentObserver(new android.os.Handler(android.os.Looper.getMainLooper())) {
        @Override public void onChange(boolean self) { if (a != null) a.tell("changed\n"); }
    };
    private boolean watching;

    @Override
    String start(Intent i) {
        Uri u = i.getData();
        if (u != null && String.valueOf(u.getPath()).startsWith("/events/")) return "event " + u.getLastPathSegment() + " " + i.getLongExtra("beginTime", 0);
        if (u != null && String.valueOf(u.getPath()).startsWith("/time/")) return "day " + u.getLastPathSegment();
        if (Intent.ACTION_INSERT.equals(i.getAction()) || Intent.ACTION_EDIT.equals(i.getAction())) {
            return "new " + i.getLongExtra("beginTime", 0) + " " + i.getLongExtra("endTime", 0) + "\n" + f(i.getStringExtra("title")) + "\n" + f(i.getStringExtra("eventLocation")) + "\n" + f(i.getStringExtra("description"));
        }
        return null;
    }

    @Override void stop() { if (watching) a.getContentResolver().unregisterContentObserver(watch); }

    private static Uri own(Uri u) {
        return u.buildUpon().appendQueryParameter(CalendarContract.CALLER_IS_SYNCADAPTER, "true").appendQueryParameter(Calendars.ACCOUNT_NAME, "Leafy").appendQueryParameter(Calendars.ACCOUNT_TYPE, CalendarContract.ACCOUNT_TYPE_LOCAL).build();
    }

    @Override
    String ask(String verb, String arg) throws Exception {
        android.content.ContentResolver r = a.getContentResolver();
        switch (verb) {
            case "ready": {
                String ok = need(!arg.isEmpty(), Manifest.permission.READ_CALENDAR, Manifest.permission.WRITE_CALENDAR, Manifest.permission.POST_NOTIFICATIONS);
                if (!ok.isEmpty() && !watching) {
                    watching = true;
                    r.registerContentObserver(CalendarContract.CONTENT_URI, true, watch);
                }
                return ok;
            }
            case "calendars": {
                StringBuilder b = new StringBuilder();
                Each one = q -> b.append(row(q.getLong(0), q.getString(1), q.getInt(2) & 0xffffff, q.getInt(3), q.getInt(4) >= 500 ? 1 : 0, q.getString(5)));
                String[] cols = {"_id", "calendar_displayName", "calendar_color", "visible", "calendar_access_level", "account_name"};
                each(a, Calendars.CONTENT_URI, cols, null, null, "_id", one);
                if (!b.toString().contains("\t1\t")) {
                    // Nowhere to write: one that stays on this phone.
                    ContentValues v = new ContentValues();
                    v.put(Calendars.ACCOUNT_NAME, "Leafy");
                    v.put(Calendars.ACCOUNT_TYPE, CalendarContract.ACCOUNT_TYPE_LOCAL);
                    v.put(Calendars.NAME, "Leafy");
                    v.put(Calendars.CALENDAR_DISPLAY_NAME, say("On this phone", "W telefonie"));
                    v.put(Calendars.CALENDAR_COLOR, 0xff5b8def);
                    v.put(Calendars.CALENDAR_ACCESS_LEVEL, Calendars.CAL_ACCESS_OWNER);
                    v.put(Calendars.OWNER_ACCOUNT, "Leafy");
                    v.put(Calendars.VISIBLE, 1);
                    v.put(Calendars.SYNC_EVENTS, 1);
                    r.insert(own(Calendars.CONTENT_URI), v);
                    b.setLength(0);
                    each(a, Calendars.CONTENT_URI, cols, null, null, "_id", one);
                }
                return b.toString();
            }
            case "show": {
                ContentValues v = new ContentValues();
                v.put("visible", arg.charAt(0) == '+' ? 1 : 0);
                r.update(ContentUris.withAppendedId(Calendars.CONTENT_URI, Long.parseLong(arg.substring(1))), v, null, null);
                return "";
            }
            case "between": {
                String[] p = arg.split(" ");
                Uri u = Instances.CONTENT_URI.buildUpon().appendPath(p[0]).appendPath(p[1]).build();
                StringBuilder b = new StringBuilder();
                each(a, u, new String[] {"event_id", "title", "begin", "end", "allDay", "displayColor", "eventLocation", "calendar_id", "rrule"}, "visible=1", null, "begin, end desc", q ->
                    b.append(row(q.getLong(0), q.getString(1), q.getLong(2), q.getLong(3), q.getInt(4), q.getInt(5) & 0xffffff, q.getString(6), q.getLong(7), q.getString(8))));
                return b.toString();
            }
            case "event": {
                StringBuilder b = new StringBuilder();
                long id = Long.parseLong(arg);
                each(a, ContentUris.withAppendedId(Events.CONTENT_URI, id), new String[] {"title", "eventLocation", "description", "dtstart", "dtend", "allDay", "rrule", "calendar_id", "eventColor", "duration"}, null, null, null, q -> {
                    long from = q.getLong(3), to = q.getLong(4);
                    if (to == 0) to = from + (q.getString(9) == null ? 3_600_000 : span(q.getString(9)));
                    b.append(row(q.getString(0), q.getString(1), q.getString(2), from, to, q.getInt(5), q.getString(6), q.getLong(7), q.isNull(8) ? "" : String.valueOf(q.getInt(8) & 0xffffff)).stripTrailing());
                });
                b.append('\n');
                each(a, Reminders.CONTENT_URI, new String[] {"minutes"}, "event_id=?", new String[] {arg}, "minutes", q -> b.append(q.getInt(0)).append(' '));
                return b.toString();
            }
            case "save": {
                // id, title, place, notes, from, to, all day, rule, calendar, colour, reminder
                String[] l = arg.split("\n", -1);
                ContentValues v = new ContentValues();
                boolean whole = l[6].equals("1");
                v.put("title", l[1]);
                v.put("eventLocation", l[2]);
                v.put("description", l[3].replace('\u2028', '\n'));
                v.put("dtstart", Long.parseLong(l[4]));
                v.put("allDay", whole ? 1 : 0);
                v.put("eventTimezone", whole ? "UTC" : java.util.TimeZone.getDefault().getID());
                if (l[7].isEmpty()) {
                    v.put("dtend", Long.parseLong(l[5]));
                    v.putNull("rrule");
                    v.putNull("duration");
                } else {
                    long s = (Long.parseLong(l[5]) - Long.parseLong(l[4])) / 1000;
                    v.put("rrule", l[7]);
                    v.put("duration", whole ? "P" + s / 86400 + "D" : "P" + s + "S");
                    v.putNull("dtend");
                }
                if (l[9].isEmpty()) v.putNull("eventColor"); else v.put("eventColor", 0xff000000 | Integer.parseInt(l[9]));
                long id;
                if (l[0].isEmpty()) {
                    v.put("calendar_id", Long.parseLong(l[8]));
                    id = ContentUris.parseId(r.insert(Events.CONTENT_URI, v));
                } else {
                    id = Long.parseLong(l[0]);
                    r.update(ContentUris.withAppendedId(Events.CONTENT_URI, id), v, null, null);
                }
                r.delete(Reminders.CONTENT_URI, "event_id=?", new String[] {String.valueOf(id)});
                if (!l[10].isEmpty()) {
                    ContentValues w = new ContentValues();
                    w.put("event_id", id);
                    w.put("minutes", Integer.parseInt(l[10]));
                    w.put("method", Reminders.METHOD_ALERT);
                    r.insert(Reminders.CONTENT_URI, w);
                }
                return String.valueOf(id);
            }
            case "delete": r.delete(ContentUris.withAppendedId(Events.CONTENT_URI, Long.parseLong(arg)), null, null); return "";
            case "skip": {
                // One of a row of repeating ones.
                String[] p = arg.split(" ");
                ContentValues v = new ContentValues();
                v.put("originalInstanceTime", Long.parseLong(p[1]));
                v.put("eventStatus", Events.STATUS_CANCELED);
                r.insert(ContentUris.withAppendedId(Events.CONTENT_EXCEPTION_URI, Long.parseLong(p[0])), v);
                return "";
            }
            case "map": open(new Intent(Intent.ACTION_VIEW, Uri.parse("geo:0,0?q=" + Uri.encode(arg)))); return "";
            default: return "";
        }
    }

    private static long span(String d) {
        long all = 0, n = 0;
        for (char c : d.toCharArray()) {
            if (Character.isDigit(c)) n = n * 10 + c - '0';
            else {
                all += n * switch (c) { case 'W' -> 604800; case 'D' -> 86400; case 'H' -> 3600; case 'M' -> 60; case 'S' -> 1; default -> 0; };
                n = 0;
            }
        }
        return all * 1000;
    }

    /** Android says when a reminder's time has come. */
    public static final class Due extends BroadcastReceiver {
        @Override
        public void onReceive(Context c, Intent i) {
            NotificationManager n = c.getSystemService(NotificationManager.class);
            n.createNotificationChannel(new NotificationChannel("due", say("Reminders", "Przypomnienia"), NotificationManager.IMPORTANCE_HIGH));
            long now = System.currentTimeMillis();
            Part.each(c, CalendarContract.CalendarAlerts.CONTENT_URI, new String[] {"_id", "event_id", "title", "begin", "end", "eventLocation", "allDay"}, "state=0 and alarmTime<=? and end>?", new String[] {String.valueOf(now + 1000), String.valueOf(now)}, null, q -> {
                long id = q.getLong(1), begin = q.getLong(3);
                String when = q.getInt(6) == 1 ? say("All day", "Cały dzień") : android.text.format.DateUtils.formatDateRange(c, begin, q.getLong(4), android.text.format.DateUtils.FORMAT_SHOW_TIME);
                String place = q.getString(5);
                PendingIntent open = PendingIntent.getActivity(c, (int) id, new Intent(Intent.ACTION_VIEW, ContentUris.withAppendedId(Events.CONTENT_URI, id)).setClass(c, MainActivity.class).putExtra("beginTime", begin).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
                n.notify((int) q.getLong(0), new Notification.Builder(c, "due").setSmallIcon(icon(c)).setContentTitle(q.getString(2)).setContentText(place == null || place.isEmpty() ? when : when + " · " + place)
                    .setCategory(Notification.CATEGORY_EVENT).setContentIntent(open).setAutoCancel(true).build());
                ContentValues v = new ContentValues();
                v.put("state", 1);
                c.getContentResolver().update(ContentUris.withAppendedId(CalendarContract.CalendarAlerts.CONTENT_URI, q.getLong(0)), v, null, null);
            });
        }
    }
}
