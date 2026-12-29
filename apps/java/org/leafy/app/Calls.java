package org.leafy.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Person;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.telecom.Call;
import android.telecom.CallAudioState;
import android.telecom.InCallService;
import android.telecom.VideoProfile;

/** Android hands every call here while Leafy's phone is the phone. */
public final class Calls extends InCallService {
    private static volatile Calls now;
    private static final String ANSWER = "org.leafy.phone.ANSWER", END = "org.leafy.phone.END";

    private final Call.Callback watch = new Call.Callback() {
        @Override public void onStateChanged(Call c, int state) { told(); }
        @Override public void onDetailsChanged(Call c, Call.Details d) { told(); }
        @Override public void onConferenceableCallsChanged(Call c, java.util.List<Call> l) { told(); }
        @Override public void onChildrenChanged(Call c, java.util.List<Call> l) { told(); }
    };

    @Override public void onCreate() { super.onCreate(); now = this; }
    @Override public void onDestroy() { now = null; super.onDestroy(); }

    @Override
    public void onCallAdded(Call c) {
        c.registerCallback(watch);
        told();
        // One that rings announces itself; one we make is wanted on the screen.
        if (state(c) != Call.STATE_RINGING) startActivity(window(this));
    }

    @Override
    public void onCallRemoved(Call c) {
        c.unregisterCallback(watch);
        told();
    }

    @Override public void onCallAudioStateChanged(CallAudioState s) { told(); }
    @Override public void onSilenceRinger() { told(); }

    private static int state(Call c) { return c.getDetails().getState(); }

    private static Intent window(Context c) {
        return new Intent(c, MainActivity.class).putExtra("call", true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_NO_USER_ACTION);
    }

    /** A green (152) or a red (22), turned a little towards the theme, as phone.rs has them (OKLCH). */
    private int tone(double hue) {
        boolean dark = (getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        android.graphics.Color p = android.graphics.Color.valueOf(getColor(dark ? android.R.color.system_primary_dark : android.R.color.system_primary_light));
        double r = line(p.red()), g = line(p.green()), b = line(p.blue());
        double l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b), m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b), s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
        double to = Math.toDegrees(Math.atan2(.0259040371 * l + .7827717662 * m - .8086757660 * s, 1.9779984951 * l - 2.4285922050 * m + .4505937099 * s));
        double way = ((to - hue + 540) % 360 + 360) % 360 - 180, h = Math.toRadians(hue + Math.max(-12, Math.min(12, way / 2)));
        double light = dark ? .76 : .52, x = .125 * Math.cos(h), y = .125 * Math.sin(h);
        l = Math.pow(light + .3963377774 * x + .2158037573 * y, 3);
        m = Math.pow(light - .1055613458 * x - .0638541728 * y, 3);
        s = Math.pow(light - .0894841775 * x - 1.2914855480 * y, 3);
        return android.graphics.Color.rgb(bent(4.0767416621 * l - 3.3077115913 * m + .2309699292 * s), bent(-1.2684380046 * l + 2.6097574011 * m - .3413193965 * s), bent(-.0041960863 * l - .7034186147 * m + 1.7076147010 * s));
    }

    private static double line(double c) { return c <= .04045 ? c / 12.92 : Math.pow((c + .055) / 1.055, 2.4); }

    private static float bent(double c) { return (float) Math.max(0, Math.min(1, c <= .0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - .055)); }

    private static String pretty(String number) { return number.replaceFirst("^(\\+48)?(\\d{3})(\\d{3})(\\d{3})$", "$1 $2 $3 $4").trim(); }

    private static String number(Call c) {
        Uri h = c.getDetails().getHandle();
        return h == null ? "" : Uri.decode(h.getEncodedSchemeSpecificPart());
    }

    private static String name(Context x, Call c) {
        if (c.getDetails().hasProperty(Call.Details.PROPERTY_CONFERENCE)) return Part.say("Conference", "Konferencja");
        String n = People.who(x, number(c))[0];
        if (!n.isEmpty()) return n;
        String told = c.getDetails().getCallerDisplayName();
        if (told != null && !told.isEmpty()) return told;
        return number(c).isEmpty() ? Part.say("Private number", "Numer zastrzeżony") : number(c);
    }

    /** The window with the call came to the front: no need to announce it over itself. */
    static void seen() {
        Calls s = now;
        if (s != null) s.told();
    }

    /** A photo in the shape of the home screen's icons. */
    private android.graphics.drawable.Icon shaped(byte[] photo) {
        android.graphics.Bitmap from = android.graphics.BitmapFactory.decodeByteArray(photo, 0, photo.length);
        int d = 256;
        android.graphics.Bitmap to = android.graphics.Bitmap.createBitmap(d, d, android.graphics.Bitmap.Config.ARGB_8888);
        android.graphics.BitmapShader ink = new android.graphics.BitmapShader(from, android.graphics.Shader.TileMode.CLAMP, android.graphics.Shader.TileMode.CLAMP);
        android.graphics.Matrix m = new android.graphics.Matrix();
        float k = (float) d / Math.min(from.getWidth(), from.getHeight());
        m.setScale(k, k);
        m.postTranslate((d - from.getWidth() * k) / 2, (d - from.getHeight() * k) / 2);
        ink.setLocalMatrix(m);
        android.graphics.Paint p = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG | android.graphics.Paint.FILTER_BITMAP_FLAG);
        p.setShader(ink);
        new android.graphics.Canvas(to).drawPath(Look.shape(Look.settings(this).getString("home.shape", "circle"), d), p);
        return android.graphics.drawable.Icon.createWithBitmap(to);
    }

    /** The picture in the notification trembles too. */
    private void shaken(boolean on) {
        sendBroadcast(new Intent("org.leafy.phone.SHAKES").setPackage("com.android.systemui").addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY).putExtra("on", on));
    }

    private boolean asked;

    /** While it rings, the system says when the phone vibrates: an app may not know. */
    private void shakes(boolean ringing) {
        if (ringing == asked) return;
        asked = ringing;
        if (!ringing) shaken(false);
        android.os.Messenger back = new android.os.Messenger(new android.os.Handler(getMainLooper(), m -> {
            Phone p = Phone.now;
            boolean on = m.what == 1 && asked;
            if (p != null) p.a.tell("shakes\n" + (on ? 1 : 0));
            shaken(on);
            return true;
        }));
        sendBroadcast(new Intent("org.leafy.phone.RINGS").setPackage("android").addFlags(Intent.FLAG_RECEIVER_FOREGROUND | Intent.FLAG_RECEIVER_REGISTERED_ONLY).putExtra("on", ringing).putExtra("back", back));
    }

    /** Tell the window and keep the notification true. */
    private void told() {
        Phone p = Phone.now;
        if (p != null) p.a.tell("call\n");
        NotificationManager n = getSystemService(NotificationManager.class);
        Call ring = null, live = null;
        for (Call c : getCalls()) {
            if (state(c) == Call.STATE_RINGING) ring = c;
            else if (state(c) != Call.STATE_DISCONNECTED && c.getParent() == null) live = c;
        }
        Call c = ring != null ? ring : live;
        shakes(ring != null);
        if (c == null) {
            stopForeground(STOP_FOREGROUND_REMOVE);
            n.cancel(1);
            return;
        }
        NotificationChannel in = new NotificationChannel("ring", Part.say("Incoming calls", "Połączenia przychodzące"), NotificationManager.IMPORTANCE_HIGH);
        // Telecom plays the ringtone.
        in.setSound(null, null);
        in.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
        n.createNotificationChannel(in);
        n.createNotificationChannel(new NotificationChannel("call", Part.say("Calls", "Połączenia"), NotificationManager.IMPORTANCE_LOW));
        boolean loud = ring != null && !(p != null && p.a.hasWindowFocus());
        PendingIntent show = PendingIntent.getActivity(this, 0, window(this), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent end = PendingIntent.getBroadcast(this, 1, new Intent(END).setClass(this, Buttons.class), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent yes = PendingIntent.getBroadcast(this, 2, new Intent(ANSWER).setClass(this, Buttons.class), PendingIntent.FLAG_IMMUTABLE);
        // A number alone is said once, in groups as people read it. (With no text at all Android writes one of its own.)
        String number = number(c), nice = pretty(number);
        if (nice.equals(number)) nice = android.telephony.PhoneNumberUtils.formatNumber(number, getSystemService(android.telephony.TelephonyManager.class).getNetworkCountryIso().toUpperCase());
        if (nice == null) nice = number;
        String shown = name(this, c);
        boolean bare = shown.equals(number);
        if (bare) shown = nice;
        Person.Builder who = new Person.Builder().setName(shown).setImportant(true);
        String id = People.who(this, number(c))[1];
        try {
            byte[] b = id.isEmpty() ? null : People.photo(this, id, false);
            if (b != null) who.setIcon(shaped(b));
        } catch (Exception e) {
            // No photo then.
        }
        Notification.Builder b = new Notification.Builder(this, loud ? "ring" : "call").setSmallIcon(Part.icon(this)).setContentIntent(show).setOngoing(true).setCategory(Notification.CATEGORY_CALL)
            // The colours of the buttons on the whole screen.
            .setStyle((ring != null ? Notification.CallStyle.forIncomingCall(who.build(), end, yes).setAnswerButtonColorHint(tone(152)) : Notification.CallStyle.forOngoingCall(who.build(), end)).setDeclineButtonColorHint(tone(22)));
        // (A call may only be announced by a notification that could fill the screen.)
        if (ring != null) b.setFullScreenIntent(show, loud).setContentText(bare ? "" : nice);
        else if (c.getDetails().getConnectTimeMillis() > 0) b.setUsesChronometer(true).setWhen(c.getDetails().getConnectTimeMillis());
        try {
            startForeground(1, b.build());
        } catch (RuntimeException e) {
            n.notify(1, b.build());
        }
    }

    /** Android counts the missed calls and tells whoever is the phone. */
    public static final class Missed extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            if (!android.telecom.TelecomManager.ACTION_SHOW_MISSED_CALLS_NOTIFICATION.equals(i.getAction())) return;
            missed(c, i.getIntExtra(android.telecom.TelecomManager.EXTRA_NOTIFICATION_COUNT, 0), i.getStringExtra(android.telecom.TelecomManager.EXTRA_NOTIFICATION_PHONE_NUMBER));
        }
    }

    /** `all` calls were missed since somebody last looked; `number` when it is known whose. */
    static void missed(Context c, int all, String number) {
        NotificationManager n = c.getSystemService(NotificationManager.class);
        if (all == 0) {
            n.cancel(2);
            return;
        }
        n.createNotificationChannel(new NotificationChannel("missed", Part.say("Missed calls", "Nieodebrane połączenia"), NotificationManager.IMPORTANCE_DEFAULT));
        PendingIntent show = PendingIntent.getActivity(c, 3, new Intent(c, MainActivity.class).setAction(Intent.ACTION_VIEW).setType("vnd.android.cursor.dir/calls").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE);
        boolean open = c.getSystemService(android.os.UserManager.class).isUserUnlocked();
        String from = open && all == 1 && number != null && !number.isEmpty() ? People.who(c, number)[0] : "";
        if (from.isEmpty() && all == 1 && number != null) from = pretty(number);
        n.notify(2, new Notification.Builder(c, "missed").setSmallIcon(Part.icon(c)).setContentTitle(all == 1 ? Part.say("Missed call", "Nieodebrane połączenie") : Part.say("Missed calls: ", "Nieodebrane połączenia: ") + all).setContentText(from).setContentIntent(show).setAutoCancel(true).build());
    }

    /** First the sound's line, then one a call: id, number, name, contact, state, since, can hold, can merge, in a conference. */
    static String list(Context x) {
        Calls s = now;
        if (s == null) return "";
        CallAudioState au = s.getCallAudioState();
        StringBuilder b = new StringBuilder();
        b.append(au == null ? "0\t1\t1\t\n" : Part.row(au.isMuted() ? 1 : 0, au.getRoute(), au.getSupportedRouteMask(), ""));
        for (Call c : s.getCalls()) {
            Call.Details d = c.getDetails();
            String num = number(c);
            b.append(Part.row(System.identityHashCode(c), num, name(x, c), People.who(x, num)[1], state(c), d.getConnectTimeMillis(), d.can(Call.Details.CAPABILITY_HOLD) || d.can(Call.Details.CAPABILITY_SUPPORT_HOLD) ? 1 : 0,
                c.getConferenceableCalls().isEmpty() && !d.can(Call.Details.CAPABILITY_MERGE_CONFERENCE) ? 0 : 1, c.getParent() != null ? 1 : 0));
        }
        return b.toString();
    }

    /** `arg`: a call's id, maybe more after a space. */
    @SuppressWarnings("deprecation")
    static String act(String verb, String arg) {
        Calls s = now;
        if (s == null) return "";
        String[] p = arg.split(" ", 2);
        Call c = null;
        for (Call x : s.getCalls()) if (p[0].equals(String.valueOf(System.identityHashCode(x)))) c = x;
        switch (verb) {
            case "mute": s.setMuted(p[0].equals("1")); return "";
            case "route": s.setAudioRoute(Integer.parseInt(p[0])); return "";
        }
        if (c == null) return "";
        switch (verb) {
            case "answer": c.answer(VideoProfile.STATE_AUDIO_ONLY); break;
            case "end": if (state(c) == Call.STATE_RINGING) c.reject(false, null); else c.disconnect(); break;
            case "refuse": c.reject(true, p.length > 1 ? p[1] : ""); break;
            case "hold": if (state(c) == Call.STATE_HOLDING) c.unhold(); else c.hold(); break;
            case "tone": c.playDtmfTone(p[1].charAt(0)); break;
            case "quiet": c.stopDtmfTone(); break;
            case "merge":
                if (!c.getConferenceableCalls().isEmpty()) c.conference(c.getConferenceableCalls().get(0)); else c.mergeConference();
                break;
            default:
        }
        return "";
    }

    /** The buttons of the notification. */
    public static final class Buttons extends BroadcastReceiver {
        @Override
        public void onReceive(Context x, Intent i) {
            Calls s = now;
            if (s == null) return;
            Call ring = null, live = null;
            for (Call c : s.getCalls()) {
                if (state(c) == Call.STATE_RINGING) ring = c; else live = c;
            }
            if (ANSWER.equals(i.getAction())) {
                if (ring != null) ring.answer(VideoProfile.STATE_AUDIO_ONLY);
                x.startActivity(window(x));
            } else if (ring != null) {
                ring.reject(false, null);
            } else if (live != null) {
                live.disconnect();
            }
        }
    }
}
