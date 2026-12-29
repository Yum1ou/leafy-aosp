package org.leafy.app;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Socket;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import org.json.JSONArray;
import org.json.JSONObject;

/** Mail itself: accounts, IMAP, SMTP and what letters are made of. */
final class Post {
    private Post() {}

    // ------------------------------------------------------------ accounts

    /** id, address, user, password, name, imap, imapPort, smtp, smtpPort; the ports say how: 993 and 465 are encrypted from the start. */
    static synchronized JSONArray accounts(Context c) {
        try {
            byte[] all = Files.readAllBytes(new File(c.getFilesDir(), "accounts").toPath());
            Cipher x = Cipher.getInstance("AES/GCM/NoPadding");
            x.init(Cipher.DECRYPT_MODE, key(), new javax.crypto.spec.GCMParameterSpec(128, all, 0, 12));
            return new JSONArray(new String(x.doFinal(all, 12, all.length - 12), StandardCharsets.UTF_8));
        } catch (java.nio.file.NoSuchFileException e) {
            return new JSONArray();
        } catch (Exception e) {
            android.util.Log.w("leafy", String.valueOf(e));
            return new JSONArray();
        }
    }

    static synchronized void keep(Context c, JSONArray a) throws Exception {
        Cipher x = Cipher.getInstance("AES/GCM/NoPadding");
        x.init(Cipher.ENCRYPT_MODE, key());
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        o.write(x.getIV());
        o.write(x.doFinal(a.toString().getBytes(StandardCharsets.UTF_8)));
        File f = new File(c.getFilesDir(), "accounts"), n = new File(c.getFilesDir(), "accounts.new");
        Files.write(n.toPath(), o.toByteArray());
        n.renameTo(f);
    }

    private static SecretKey key() throws Exception {
        java.security.KeyStore s = java.security.KeyStore.getInstance("AndroidKeyStore");
        s.load(null);
        if (s.getKey("mail", null) instanceof SecretKey k) return k;
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder("mail", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build());
        return g.generateKey();
    }

    static JSONObject account(Context c, String id) throws IOException {
        JSONArray a = accounts(c);
        for (int i = 0; i < a.length(); i++) if (a.optJSONObject(i).optString("id").equals(id)) return a.optJSONObject(i);
        throw new IOException("no account");
    }

    /** Fills in the servers of an address: Mozilla's list knows most of them. Only the domain is sent. */
    static void servers(JSONObject a) throws Exception {
        String at = a.getString("address"), domain = at.substring(at.indexOf('@') + 1).toLowerCase(Locale.ROOT);
        String user = at;
        String imap = "imap." + domain, smtp = "smtp." + domain;
        int in = 993, out = 465;
        try {
            String r = Part.get("https://autoconfig.thunderbird.net/v1.1/" + domain);
            if (r.startsWith("200\n")) {
                Matcher m = Pattern.compile("<(incoming|outgoing)Server type=\"(imap|smtp)\">(.*?)</", Pattern.DOTALL).matcher(r.replaceAll("</(hostname|port|socketType|username|authentication)>", "<|$1>").replaceAll("<!--.*?-->", ""));
                boolean gotIn = false, gotOut = false;
                while (m.find()) {
                    String b = m.group(3), type = tag(b, "socketType");
                    if (type.equals("plain")) continue;
                    if (m.group(2).equals("imap") && !gotIn) {
                        gotIn = true;
                        imap = tag(b, "hostname");
                        in = Integer.parseInt(tag(b, "port"));
                        user = tag(b, "username").replace("%EMAILADDRESS%", at).replace("%EMAILLOCALPART%", at.substring(0, at.indexOf('@'))).replace("%EMAILDOMAIN%", domain);
                    } else if (m.group(2).equals("smtp") && !gotOut) {
                        gotOut = true;
                        smtp = tag(b, "hostname");
                        out = Integer.parseInt(tag(b, "port"));
                    }
                }
            }
        } catch (IOException e) {
            // Guessed, then.
        }
        a.put("user", user).put("imap", imap).put("imapPort", in).put("smtp", smtp).put("smtpPort", out);
    }

    private static String tag(String s, String name) {
        Matcher m = Pattern.compile("<" + name + ">(.*?)<\\|", Pattern.DOTALL).matcher(s);
        return m.find() ? m.group(1).trim() : "";
    }

    /** Passwords go in the clear only to one's own house. */
    private static boolean home(Socket s) {
        java.net.InetAddress a = s.getInetAddress();
        return a.isLoopbackAddress() || a.isSiteLocalAddress();
    }

    // ---------------------------------------------------------------- IMAP

    /** An answer's line; what came as data stands in it as \u0001number\u0001. */
    static final class Line {
        final StringBuilder text = new StringBuilder();
        final List<byte[]> data = new ArrayList<>();
        /** A name or text after `key`: quoted, bare or as data. */
        byte[] after(String key) {
            int i = text.toString().toUpperCase(Locale.ROOT).indexOf(key.toUpperCase(Locale.ROOT));
            if (i < 0) return null;
            i += key.length();
            while (i < text.length() && text.charAt(i) == ' ') i++;
            if (i >= text.length()) return null;
            char q = text.charAt(i);
            if (q == '\u0001') return data.get(Integer.parseInt(text.substring(i + 1, text.indexOf("\u0001", i + 1))));
            StringBuilder b = new StringBuilder();
            if (q == '"') for (i++; i < text.length() && text.charAt(i) != '"'; i++) { if (text.charAt(i) == '\\') i++; b.append(text.charAt(i)); }
            else for (; i < text.length() && " )".indexOf(text.charAt(i)) < 0; i++) b.append(text.charAt(i));
            return b.toString().getBytes(StandardCharsets.ISO_8859_1);
        }
    }

    static final class Imap implements AutoCloseable {
        private Socket s;
        private InputStream in;
        private OutputStream out;
        private int n;
        String caps = "", folder = "";
        long exists, uidNext;
        final String id;

        Imap(JSONObject a) throws IOException {
            id = a.optString("id");
            String host = a.optString("imap");
            int port = a.optInt("imapPort", 993);
            boolean safe = port == 993;
            if (safe) s = Part.tls(null, host, port);
            else {
                s = new Socket();
                s.connect(new java.net.InetSocketAddress(host, port), 15_000);
            }
            wire();
            read();
            if (!safe) {
                caps = String.join(" ", texts(run("CAPABILITY"))).toUpperCase(Locale.ROOT);
                if (caps.contains("STARTTLS")) {
                    run("STARTTLS");
                    s = Part.tls(s, host, port);
                    wire();
                } else if (!home(s)) throw new IOException(Part.say("The server does not encrypt", "Serwer nie szyfruje połączenia"));
            }
            run("LOGIN " + quote(a.optString("user", a.optString("address"))) + " " + quote(a.optString("password")));
            caps = String.join(" ", texts(run("CAPABILITY"))).toUpperCase(Locale.ROOT);
        }

        private void wire() throws IOException {
            s.setSoTimeout(40_000);
            in = new BufferedInputStream(s.getInputStream(), 1 << 16);
            out = s.getOutputStream();
        }

        boolean alive() {
            try { run("NOOP"); return true; } catch (IOException e) { close(); return false; }
        }

        @Override public void close() { try { s.close(); } catch (IOException e) { /* Closed. */ } }

        static String quote(String t) throws IOException {
            if (t.indexOf('\r') >= 0 || t.indexOf('\n') >= 0) throw new IOException("bad text");
            return "\"" + t.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
        }

        private Line read() throws IOException {
            Line l = new Line();
            while (true) {
                int from = l.text.length();
                for (int c; (c = in.read()) != '\n'; ) {
                    if (c < 0) throw new IOException("closed");
                    if (c != '\r') l.text.append((char) c);
                }
                Matcher m = Pattern.compile("\\{(\\d+)\\}$").matcher(l.text);
                if (!m.find(from)) return l;
                int size = Integer.parseInt(m.group(1));
                if (size > 60_000_000) throw new IOException("too big");
                l.text.setLength(m.start());
                l.text.append('\u0001').append(l.data.size()).append('\u0001');
                byte[] d = in.readNBytes(size);
                if (d.length < size) throw new IOException("closed");
                l.data.add(d);
            }
        }

        synchronized List<Line> run(String command) throws IOException { return run(command, null); }

        synchronized List<Line> run(String command, byte[] data) throws IOException {
            String t = "a" + ++n;
            out.write((t + " " + command + (data == null ? "" : " {" + data.length + "}") + "\r\n").getBytes(StandardCharsets.UTF_8));
            List<Line> all = new ArrayList<>();
            while (true) {
                Line l = read();
                String x = l.text.toString();
                if (x.startsWith("+") && data != null) {
                    out.write(data);
                    out.write("\r\n".getBytes());
                    data = null;
                    continue;
                }
                if (x.startsWith(t + " ")) {
                    if (x.startsWith(t + " OK")) return all;
                    throw new Refused(x.substring(t.length() + 1).replaceFirst("^(NO|BAD) (\\[[^]]*] )?", ""));
                }
                all.add(l);
            }
        }

        static List<String> texts(List<Line> l) {
            List<String> o = new ArrayList<>();
            for (Line x : l) o.add(x.text.toString());
            return o;
        }

        void select(String f) throws IOException {
            for (Line l : run("SELECT " + quote(f))) {
                Matcher m = Pattern.compile("^\\* (\\d+) EXISTS").matcher(l.text);
                if (m.find()) exists = Long.parseLong(m.group(1));
                m = Pattern.compile("UIDNEXT (\\d+)").matcher(l.text);
                if (m.find()) uidNext = Long.parseLong(m.group(1));
            }
            folder = f;
        }

        /** path, name, what it is for. */
        List<String[]> folders() throws IOException {
            List<String[]> all = new ArrayList<>();
            for (Line l : run("LIST \"\" \"*\"")) {
                Matcher m = Pattern.compile("^\\* LIST \\(([^)]*)\\) (\"(?:\\\\?.)\"|NIL) ").matcher(l.text);
                if (!m.find()) continue;
                String flags = m.group(1).toLowerCase(Locale.ROOT);
                if (flags.contains("\\noselect") || flags.contains("\\nonexistent")) continue;
                byte[] raw = l.after(m.group());
                if (raw == null) continue;
                String path = new String(raw, StandardCharsets.UTF_8), d = m.group(2).equals("NIL") ? "/" : m.group(2).replaceAll("^\"\\\\?|\"$", "");
                String name = utf7(path), low = name.toLowerCase(Locale.ROOT);
                name = name.substring(name.lastIndexOf(d) + 1);
                low = low.substring(low.lastIndexOf(d) + 1);
                String kind = path.equalsIgnoreCase("INBOX") ? "inbox"
                    : flags.contains("\\sent") ? "sent" : flags.contains("\\drafts") ? "drafts" : flags.contains("\\trash") ? "trash" : flags.contains("\\junk") ? "spam"
                    : flags.contains("\\archive") ? "archive" : flags.contains("\\all") ? "all" : flags.contains("\\flagged") ? "star" : "";
                if (kind.isEmpty() && !flags.contains("\\important")) {
                    if (low.matches("sent|sent (items|messages|mail)|wysłane|elementy wysłane")) kind = "sent";
                    else if (low.matches("drafts?|szkice|robocze|kopie robocze")) kind = "drafts";
                    else if (low.matches("trash|kosz|deleted( (items|messages))?|bin")) kind = "trash";
                    else if (low.matches("spam|junk( e-?mail)?|niechciane")) kind = "spam";
                    else if (low.matches("archives?|archiwum")) kind = "archive";
                }
                all.add(new String[] {path, name, kind});
            }
            return all;
        }

        /** Rows of the messages in `which` (a range of numbers, or of uids). */
        List<String> rows(String which, boolean uids) throws IOException {
            List<String> all = new ArrayList<>();
            for (Line l : run((uids ? "UID " : "") + "FETCH " + which + " (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM TO SUBJECT DATE CONTENT-TYPE)])")) {
                byte[] uid = l.after("UID "), head = l.after("(FROM TO SUBJECT DATE CONTENT-TYPE)]");
                if (uid == null || head == null) continue;
                Matcher m = Pattern.compile("FLAGS \\(([^)]*)\\)", Pattern.CASE_INSENSITIVE).matcher(l.text);
                String flags = m.find() ? m.group(1).toLowerCase(Locale.ROOT) : "";
                Map<String, String> h = heads(new String(head, StandardCharsets.ISO_8859_1));
                byte[] when = l.after("INTERNALDATE "), size = l.after("RFC822.SIZE ");
                String[] from = person(h.getOrDefault("from", "")), to = person(h.getOrDefault("to", ""));
                all.add(Part.row(new String(uid), flags.contains("\\seen") ? 1 : 0, flags.contains("\\flagged") ? 1 : 0, flags.contains("\\answered") ? 1 : 0, from[0], from[1], to[0].isEmpty() ? to[1] : to[0],
                    words(h.getOrDefault("subject", "")), date(h.get("date"), when), size == null ? 0 : new String(size), h.getOrDefault("content-type", "").toLowerCase(Locale.ROOT).contains("multipart/mixed") ? 1 : 0));
            }
            java.util.Collections.reverse(all);
            return all;
        }

        byte[] whole(String uid) throws IOException {
            for (Line l : run("UID FETCH " + Long.parseLong(uid) + " (BODY.PEEK[])")) {
                byte[] b = l.after("BODY[]");
                if (b != null) return b;
            }
            throw new IOException(Part.say("The message is gone", "Tej wiadomości już nie ma"));
        }

        void flag(String uids, boolean on, String flag) throws IOException { run("UID STORE " + uids(uids) + " " + (on ? "+" : "-") + "FLAGS.SILENT (" + flag + ")"); }

        void move(String uids, String to) throws IOException {
            if (caps.contains(" MOVE")) { run("UID MOVE " + uids(uids) + " " + quote(to)); return; }
            run("UID COPY " + uids(uids) + " " + quote(to));
            erase(uids);
        }

        void erase(String uids) throws IOException {
            flag(uids, true, "\\Deleted");
            // Without UIDPLUS all that are marked go; nobody but us marks them.
            run(caps.contains("UIDPLUS") ? "UID EXPUNGE " + uids(uids) : "EXPUNGE");
        }

        private static String uids(String s) throws IOException {
            if (!s.matches("\\d+(,\\d+)*")) throw new IOException("bad number");
            return s;
        }
    }

    /** The server's own "no", not a broken line. */
    static final class Refused extends IOException {
        Refused(String s) { super(s); }
    }

    private static Imap open;

    interface Work<T> { T with(Imap i) throws Exception; }

    /** One line to a server is kept; a broken one is made anew once. */
    static synchronized <T> T with(Context c, String id, String folder, Work<T> w) throws Exception {
        for (int tries = 0; ; tries++) {
            boolean old = open != null && open.id.equals(id);
            try {
                if (!old) {
                    if (open != null) open.close();
                    open = null;
                    open = new Imap(account(c, id));
                }
                if (folder != null) open.select(folder);
                return w.with(open);
            } catch (Refused e) {
                throw e;
            } catch (IOException e) {
                if (open != null) open.close();
                open = null;
                if (!old || tries > 0) throw e;
            }
        }
    }

    static synchronized void hangUp() { if (open != null) open.close(); open = null; }

    // ---------------------------------------------------------------- SMTP

    static void send(JSONObject a, List<String> to, byte[] letter) throws IOException {
        String host = a.optString("smtp");
        int port = a.optInt("smtpPort", 465);
        Socket s;
        if (port == 465) s = Part.tls(null, host, port);
        else {
            s = new Socket();
            s.connect(new java.net.InetSocketAddress(host, port), 15_000);
        }
        try {
            s.setSoTimeout(60_000);
            say(s, null, 220);
            String caps = say(s, "EHLO leafy.localhost", 250);
            if (port != 465) {
                if (caps.toUpperCase(Locale.ROOT).contains("STARTTLS")) {
                    say(s, "STARTTLS", 220);
                    s = Part.tls(s, host, port);
                    s.setSoTimeout(60_000);
                    caps = say(s, "EHLO leafy.localhost", 250);
                } else if (!home(s)) throw new IOException(Part.say("The server does not encrypt", "Serwer nie szyfruje połączenia"));
            }
            String user = a.optString("user", a.optString("address")), pass = a.optString("password");
            if (Pattern.compile("AUTH[ =].*PLAIN").matcher(caps).find()) say(s, "AUTH PLAIN " + b64("\0" + user + "\0" + pass), 235);
            else if (caps.contains("AUTH")) {
                say(s, "AUTH LOGIN", 334);
                say(s, b64(user), 334);
                say(s, b64(pass), 235);
            }
            say(s, "MAIL FROM:<" + a.optString("address") + ">", 250);
            for (String t : to) say(s, "RCPT TO:<" + t + ">", 250);
            say(s, "DATA", 354);
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            // A dot at a line's start would end the letter.
            byte last = '\n';
            for (byte b : letter) {
                if (b == '.' && last == '\n') o.write('.');
                o.write(b);
                last = b;
            }
            s.getOutputStream().write(o.toByteArray());
            say(s, "\r\n.", 250);
            try { say(s, "QUIT", 221); } catch (IOException e) { /* It is sent. */ }
        } finally {
            s.close();
        }
    }

    /** Folders' names: "Wys&AUI-ane" is "Wysłane". */
    static String utf7(String s) {
        Matcher m = Pattern.compile("&([^-]*)-").matcher(s);
        StringBuilder b = new StringBuilder();
        while (m.find()) {
            String x = m.group(1).isEmpty() ? "&" : new String(unbase(m.group(1).replace(',', '/').getBytes()), StandardCharsets.UTF_16BE);
            m.appendReplacement(b, Matcher.quoteReplacement(x));
        }
        return m.appendTail(b).toString();
    }

    private static String b64(String s) { return Base64.encodeToString(s.getBytes(StandardCharsets.UTF_8), Base64.NO_WRAP); }

    private static String say(Socket s, String line, int want) throws IOException {
        if (line != null) s.getOutputStream().write((line + "\r\n").getBytes(StandardCharsets.UTF_8));
        StringBuilder all = new StringBuilder();
        while (true) {
            StringBuilder b = new StringBuilder();
            for (int c; (c = s.getInputStream().read()) != '\n'; ) {
                if (c < 0) throw new IOException("closed");
                if (c != '\r') b.append((char) c);
            }
            all.append(b).append('\n');
            if (b.length() < 4 || b.charAt(3) != '-') {
                if (!b.toString().startsWith(String.valueOf(want))) throw new Refused(all.toString().trim());
                return all.toString();
            }
        }
    }

    // ------------------------------------------------------------- letters

    static Map<String, String> heads(String s) {
        Map<String, String> h = new HashMap<>();
        for (String l : s.replaceAll("\r?\n[ \t]+", " ").split("\r?\n")) {
            int i = l.indexOf(':');
            if (i > 0) h.putIfAbsent(l.substring(0, i).trim().toLowerCase(Locale.ROOT), l.substring(i + 1).trim());
        }
        return h;
    }

    /** =?utf-8?B?…?= and its kin; bare bytes are taken for UTF-8. */
    static String words(String s) {
        if (s == null) return "";
        s = s.replaceAll("(\\?=)\\s+(=\\?)", "$1$2");
        Matcher m = Pattern.compile("=\\?([^?*]+)(?:\\*[^?]*)?\\?([bBqQ])\\?([^?]*)\\?=").matcher(s);
        ByteArrayOutputStream run = new ByteArrayOutputStream();
        StringBuilder b = new StringBuilder();
        Charset set = null;
        int at = 0;
        while (m.find()) {
            if (m.start() > at || set != null && !set.equals(charset(m.group(1)))) {
                if (set != null) b.append(new String(run.toByteArray(), set));
                run.reset();
                b.append(plain(s.substring(at, m.start())));
            }
            set = charset(m.group(1));
            byte[] d = m.group(2).equalsIgnoreCase("B") ? unbase(m.group(3).getBytes()) : unquote(m.group(3).replace('_', ' ').getBytes(StandardCharsets.ISO_8859_1));
            // A letter cut between two pieces comes together again.
            run.write(d, 0, d.length);
            at = m.end();
        }
        if (set != null) b.append(new String(run.toByteArray(), set));
        return b.append(plain(s.substring(at))).toString();
    }

    private static String plain(String s) { return new String(s.getBytes(StandardCharsets.ISO_8859_1), StandardCharsets.UTF_8); }

    static Charset charset(String n) {
        try { return Charset.forName(n.trim().replace("\"", "")); } catch (RuntimeException e) { return StandardCharsets.UTF_8; }
    }

    static byte[] unbase(byte[] b) {
        try { return Base64.decode(b, Base64.DEFAULT); } catch (IllegalArgumentException e) { return new byte[0]; }
    }

    static byte[] unquote(byte[] b) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        for (int i = 0; i < b.length; i++) {
            if (b[i] != '=') { o.write(b[i]); continue; }
            int j = i + 1;
            while (j < b.length && (b[j] == ' ' || b[j] == '\t' || b[j] == '\r')) j++;
            if (j < b.length && b[j] == '\n') { i = j; continue; }
            int h = i + 2 < b.length ? Character.digit(b[i + 1], 16) * 16 + Character.digit(b[i + 2], 16) : -1;
            if (h >= 0 && Character.digit(b[i + 1], 16) >= 0 && Character.digit(b[i + 2], 16) >= 0) { o.write(h); i += 2; } else o.write('=');
        }
        return o.toByteArray();
    }

    /** Name and address of the first one in a list. */
    static String[] person(String s) {
        List<String[]> l = people(s);
        return l.isEmpty() ? new String[] {"", ""} : l.get(0);
    }

    static List<String[]> people(String s) {
        List<String[]> all = new ArrayList<>();
        StringBuilder b = new StringBuilder();
        boolean in = false;
        for (char c : (s + ",").toCharArray()) {
            if (c == '"') in = !in;
            if ((c == ',' || c == ';') && !in) {
                String one = b.toString().trim();
                b.setLength(0);
                Matcher m = Pattern.compile("^(.*?)<([^<>]+)>").matcher(one);
                if (m.find()) all.add(new String[] {words(m.group(1).trim().replaceAll("^\"|\"$", "").replace("\\", "")).trim(), m.group(2).trim()});
                else if (one.contains("@")) all.add(new String[] {"", one});
            } else b.append(c);
        }
        return all;
    }

    static long date(String text, byte[] server) {
        if (server != null) try {
            return new java.text.SimpleDateFormat("d-MMM-yyyy HH:mm:ss Z", Locale.US).parse(new String(server).trim()).getTime();
        } catch (java.text.ParseException e) { /* The letter's own. */ }
        if (text != null) try {
            return new java.text.SimpleDateFormat("d MMM yyyy HH:mm:ss Z", Locale.US).parse(text.replaceFirst("^\\w+,\\s*", "").replaceFirst("\\s*\\(.*", "").replace("GMT", "+0000")).getTime();
        } catch (java.text.ParseException e) { /* Nobody knows. */ }
        return 0;
    }

    static final class Piece {
        String type = "text/plain", name = "", id = "";
        Charset set = StandardCharsets.UTF_8;
        byte[] data = new byte[0];
        boolean apart;
        String text() { return new String(data, set); }
    }

    static final class Letter {
        Map<String, String> heads;
        Piece plain, html;
        final List<Piece> more = new ArrayList<>();
    }

    static Letter letter(byte[] all) {
        Letter l = new Letter();
        l.heads = heads(new String(all, 0, split(all, 0, all.length)[0], StandardCharsets.ISO_8859_1));
        take(l, all, 0, all.length, 0);
        return l;
    }

    /** Where the heads end and the body begins. */
    private static int[] split(byte[] b, int from, int to) {
        for (int i = from; i < to; i++) {
            if (b[i] != '\n') continue;
            if (i + 1 < to && b[i + 1] == '\n') return new int[] {i, i + 2};
            if (i + 2 < to && b[i + 1] == '\r' && b[i + 2] == '\n') return new int[] {i, i + 3};
        }
        return new int[] {to, to};
    }

    private static String param(String s, String name) {
        Matcher m = Pattern.compile("(?i)[;\\s]" + name + "\\*?(?:0\\*?)?=\\s*(?:\"((?:[^\"\\\\]|\\\\.)*)\"|([^;\\s]+))").matcher(s);
        if (!m.find()) return "";
        String v = m.group(1) != null ? m.group(1) : m.group(2);
        Matcher x = Pattern.compile("^([\\w-]+)'[^']*'(.*)$").matcher(v);
        if (x.find()) try { return java.net.URLDecoder.decode(x.group(2).replace("+", "%2B"), charset(x.group(1)).name()); } catch (Exception e) { /* As it is. */ }
        return words(v);
    }

    private static void take(Letter l, byte[] b, int from, int to, int deep) {
        int[] at = split(b, from, to);
        Map<String, String> h = heads(new String(b, from, at[0] - from, StandardCharsets.ISO_8859_1));
        String type = h.getOrDefault("content-type", "text/plain"), kind = type.split("[;\\s]")[0].toLowerCase(Locale.ROOT);
        if (kind.startsWith("multipart/") && deep < 12) {
            byte[] mark = ("--" + param(type, "boundary")).getBytes(StandardCharsets.ISO_8859_1);
            int start = -1;
            for (int i = at[1]; i <= to - mark.length; i++) {
                if (i > at[1] && b[i - 1] != '\n' || b[i] != '-' || !Arrays.equals(b, i, i + mark.length, mark, 0, mark.length)) continue;
                if (start >= 0) take(l, b, start, Math.max(start, i - (i > 1 && b[i - 2] == '\r' ? 2 : 1)), deep + 1);
                int e = i + mark.length;
                if (e + 1 < to && b[e] == '-' && b[e + 1] == '-') return;
                while (e < to && b[e] != '\n') e++;
                start = e + 1;
                i = e;
            }
            if (start >= 0 && start < to) take(l, b, start, to, deep + 1);
            return;
        }
        Piece p = new Piece();
        p.type = kind;
        p.set = charset(param(type, "charset").isEmpty() ? "utf-8" : param(type, "charset"));
        byte[] raw = Arrays.copyOfRange(b, Math.min(at[1], to), to);
        String how = h.getOrDefault("content-transfer-encoding", "").toLowerCase(Locale.ROOT).trim();
        p.data = how.equals("base64") ? unbase(raw) : how.equals("quoted-printable") ? unquote(raw) : raw;
        String place = h.getOrDefault("content-disposition", "");
        p.name = param(place, "filename").isEmpty() ? param(type, "name") : param(place, "filename");
        p.id = h.getOrDefault("content-id", "").replaceAll("[<>]", "");
        p.apart = place.toLowerCase(Locale.ROOT).startsWith("attachment");
        if (!p.apart && kind.equals("text/html") && l.html == null) l.html = p;
        else if (!p.apart && kind.equals("text/plain") && l.plain == null) l.plain = p;
        else {
            if (p.name.isEmpty()) p.name = kind.equals("message/rfc822") ? "wiadomosc.eml" : "zalacznik";
            l.more.add(p);
        }
    }

    private static String wrap(byte[] d) { return Base64.encodeToString(d, Base64.CRLF); }

    private static String head(String s) {
        s = s.replaceAll("[\r\n]+", " ");
        if (s.chars().allMatch(c -> c >= 32 && c < 127)) return s;
        // Pieces of at most 45 bytes, none of them cutting a letter.
        StringBuilder b = new StringBuilder(), part = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int c = s.codePointAt(i);
            part.appendCodePoint(c);
            i += Character.charCount(c);
            if (part.toString().getBytes(StandardCharsets.UTF_8).length > 40 || i >= s.length()) {
                b.append(b.length() > 0 ? "\r\n " : "").append("=?UTF-8?B?").append(b64(part.toString())).append("?=");
                part.setLength(0);
            }
        }
        return b.toString();
    }

    private static String crowd(String s) {
        StringBuilder b = new StringBuilder();
        for (String[] p : people(s)) b.append(b.length() > 0 ? ",\r\n " : "").append(p[0].isEmpty() ? "" : (p[0].matches("[\\w .-]+") ? p[0] : p[0].chars().allMatch(c -> c < 127) ? "\"" + p[0].replaceAll("[\"\\\\]", "") + "\"" : head(p[0])) + " ").append("<").append(p[1]).append(">");
        return b.toString();
    }

    /** A letter ready to go. Files: name, type, data. */
    static byte[] write(JSONObject a, String to, String cc, String subject, String text, String answers, String chain, List<Object[]> files) throws IOException {
        String domain = a.optString("address").replaceFirst(".*@", ""), b = "leafy-" + java.util.UUID.randomUUID();
        StringBuilder o = new StringBuilder();
        o.append("Date: ").append(new java.text.SimpleDateFormat("EEE, d MMM yyyy HH:mm:ss Z", Locale.US).format(new java.util.Date())).append("\r\n");
        o.append("From: ").append(crowd((a.optString("name").isEmpty() ? "" : "\"" + a.optString("name").replace("\"", "") + "\" ") + "<" + a.optString("address") + ">")).append("\r\n");
        o.append("To: ").append(crowd(to)).append("\r\n");
        if (!crowd(cc).isEmpty()) o.append("Cc: ").append(crowd(cc)).append("\r\n");
        o.append("Subject: ").append(head(subject)).append("\r\nMessage-ID: <").append(java.util.UUID.randomUUID()).append("@").append(domain).append(">\r\n");
        if (answers.matches("<[^<>\\s]+>")) o.append("In-Reply-To: ").append(answers).append("\r\nReferences: ").append((chain.replaceAll("[^\\x21-\\x7e ]", "") + " " + answers).trim().replace("> <", ">\r\n <")).append("\r\n");
        o.append("MIME-Version: 1.0\r\n");
        String body = "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n" + wrap(text.replace("\r", "").replace("\n", "\r\n").getBytes(StandardCharsets.UTF_8));
        if (files.isEmpty()) return o.append(body).toString().getBytes(StandardCharsets.US_ASCII);
        o.append("Content-Type: multipart/mixed; boundary=\"").append(b).append("\"\r\n\r\n--").append(b).append("\r\n").append(body);
        for (Object[] f : files) {
            String name = head(((String) f[0]).replaceAll("[\"\\\\]", ""));
            o.append("--").append(b).append("\r\nContent-Type: ").append(((String) f[1]).replaceAll("[^\\w/.+-]", "")).append("; name=\"").append(name).append("\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"").append(name).append("\"\r\n\r\n").append(wrap((byte[]) f[2]));
        }
        return o.append("--").append(b).append("--\r\n").toString().getBytes(StandardCharsets.US_ASCII);
    }

    // ----------------------------------------------------------- new letters

    /** Every quarter of an hour, when there is a network. */
    static void watch(Context c) {
        android.app.job.JobScheduler j = c.getSystemService(android.app.job.JobScheduler.class);
        if (accounts(c).length() == 0) { j.cancel(1); return; }
        if (j.getPendingJob(1) != null) return;
        j.schedule(new android.app.job.JobInfo.Builder(1, new android.content.ComponentName(c, Round.class)).setPeriodic(15 * 60_000L).setPersisted(true).setRequiredNetworkType(android.app.job.JobInfo.NETWORK_TYPE_ANY).build());
    }

    public static final class Round extends android.app.job.JobService {
        @Override
        public boolean onStartJob(android.app.job.JobParameters p) {
            new Thread(() -> {
                JSONArray a = accounts(this);
                for (int i = 0; i < a.length(); i++) {
                    try { look(this, a.getJSONObject(i)); } catch (Exception e) { android.util.Log.w("leafy", "mail: " + e.getClass().getSimpleName()); }
                }
                jobFinished(p, false);
            }).start();
            return true;
        }
        @Override public boolean onStopJob(android.app.job.JobParameters p) { return true; }
    }

    private static void look(Context c, JSONObject a) throws Exception {
        String id = a.getString("id");
        android.content.SharedPreferences seen = c.getSharedPreferences("seen", 0);
        long last = seen.getLong(id, -1);
        // Its own line: the one in use is somebody else's.
        try (Imap i = new Imap(a)) {
            i.select("INBOX");
            if (i.uidNext > 0) seen.edit().putLong(id, i.uidNext).apply();
            if (last < 0 || i.uidNext <= last) return;
            for (String r : i.rows(last + ":*", true)) {
                String[] f = r.trim().split("\t", -1);
                if (f[1].equals("1") || Long.parseLong(f[0]) < last) continue;
                tell(c, id, f);
            }
        }
    }

    private static void tell(Context c, String id, String[] f) {
        android.app.NotificationManager m = c.getSystemService(android.app.NotificationManager.class);
        m.createNotificationChannel(new android.app.NotificationChannel("mail", Part.say("New mail", "Nowa poczta"), android.app.NotificationManager.IMPORTANCE_DEFAULT));
        int n = (id + f[0]).hashCode();
        android.net.Uri u = android.net.Uri.parse("leafymail:" + id + "/" + f[0]);
        android.app.PendingIntent open = android.app.PendingIntent.getActivity(c, n, new android.content.Intent(android.content.Intent.ACTION_VIEW, u, c, MainActivity.class), android.app.PendingIntent.FLAG_IMMUTABLE | android.app.PendingIntent.FLAG_UPDATE_CURRENT);
        android.app.Notification.Builder b = new android.app.Notification.Builder(c, "mail").setSmallIcon(Part.icon(c)).setContentTitle(f[4].isEmpty() ? f[5] : f[4]).setContentText(f[7]).setWhen(Long.parseLong(f[8])).setShowWhen(true).setAutoCancel(true).setContentIntent(open).setGroup(id);
        for (String[] x : new String[][] {{"seen", Part.say("Read", "Przeczytane")}, {"trash", Part.say("Delete", "Usuń")}})
            b.addAction(new android.app.Notification.Action.Builder(null, x[1], android.app.PendingIntent.getBroadcast(c, n, new android.content.Intent(x[0], u, c, Act.class).putExtra("n", n), android.app.PendingIntent.FLAG_IMMUTABLE | android.app.PendingIntent.FLAG_UPDATE_CURRENT)).build());
        m.notify(n, b.build());
    }

    public static final class Act extends android.content.BroadcastReceiver {
        @Override
        public void onReceive(Context c, android.content.Intent i) {
            PendingResult r = goAsync();
            c.getSystemService(android.app.NotificationManager.class).cancel(i.getIntExtra("n", 0));
            String[] p = i.getData().getSchemeSpecificPart().split("/");
            new Thread(() -> {
                try (Imap m = new Imap(account(c, p[0]))) {
                    String to = null;
                    if ("trash".equals(i.getAction())) for (String[] f : m.folders()) if (f[2].equals("trash")) to = f[0];
                    m.select("INBOX");
                    if ("seen".equals(i.getAction())) m.flag(p[1], true, "\\Seen");
                    else if (to != null) m.move(p[1], to);
                } catch (Exception e) {
                    android.util.Log.w("leafy", "mail: " + e.getClass().getSimpleName());
                }
                r.finish();
            }).start();
        }
    }
}
