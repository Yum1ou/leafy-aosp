package org.leafy.app;

import java.io.ByteArrayOutputStream;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.Locale;

/** Reads people out of vCard files, 2.1 to 4.0, as phones and Google write them. */
final class Cards {
    static final class One {
        String name = "", org = "", title = "", note = "", born = "";
        /** {value, Android's type} */
        final List<String[]> phones = new ArrayList<>(), mails = new ArrayList<>(), places = new ArrayList<>();
        byte[] face;

        boolean empty() { return name.isEmpty() && phones.isEmpty() && mails.isEmpty(); }
    }

    static List<One> read(byte[] file) {
        List<One> all = new ArrayList<>();
        One c = null;
        String named = "";
        for (String line : lines(new String(file, StandardCharsets.UTF_8))) {
            int at = colon(line);
            if (at < 0) continue;
            String[] how = line.substring(0, at).split(";");
            String key = how[0].substring(how[0].lastIndexOf('.') + 1).toUpperCase(Locale.ROOT), v = line.substring(at + 1), set = ("," + String.join(",", how).toUpperCase(Locale.ROOT) + ",").replace("TYPE=", "").replace("\"", "");
            if (key.equals("BEGIN")) {
                c = new One();
                named = "";
                continue;
            }
            if (c == null) continue;
            if (key.equals("END")) {
                if (c.name.isEmpty()) c.name = named;
                if (c.name.isEmpty()) c.name = c.org;
                if (!c.empty()) all.add(c);
                c = null;
                continue;
            }
            if (key.equals("PHOTO")) {
                int comma = v.startsWith("data:") ? v.indexOf(',') : -1;
                if (set.contains("ENCODING=B") || comma > 0) try {
                    c.face = Base64.getMimeDecoder().decode(v.substring(comma + 1).trim());
                } catch (IllegalArgumentException e) {
                    // A broken picture; the person is still good.
                }
                continue;
            }
            if (set.contains("QUOTED-PRINTABLE")) v = quoted(v, set);
            if (v.isBlank()) continue;
            switch (key) {
                case "FN" -> c.name = plain(v);
                case "N" -> {
                    List<String> p = parts(v);
                    StringBuilder b = new StringBuilder();
                    // Prefix, first, middle, last, suffix.
                    for (int i : new int[] {3, 1, 2, 0, 4}) if (i < p.size() && !p.get(i).isEmpty()) b.append(b.length() > 0 ? " " : "").append(p.get(i));
                    named = b.toString();
                }
                case "TEL" -> c.phones.add(new String[] {plain(v).replaceFirst("(?i)^tel:", ""), set.contains("FAX") ? "4" : set.contains(",CELL,") || set.contains(",MOBILE,") ? "2" : set.contains(",WORK,") ? "3" : set.contains(",HOME,") ? "1" : "7"});
                case "EMAIL" -> c.mails.add(new String[] {plain(v), set.contains(",WORK,") ? "2" : set.contains(",HOME,") ? "1" : "3"});
                case "ORG" -> c.org = parts(v).get(0);
                case "TITLE" -> c.title = plain(v);
                case "NOTE" -> c.note = plain(v);
                case "BDAY" -> {
                    String d = v.trim().replaceFirst("[T ].*", "");
                    if (d.matches("\\d{8}")) d = d.substring(0, 4) + "-" + d.substring(4, 6) + "-" + d.substring(6);
                    else if (d.matches("--\\d{4}")) d = "--" + d.substring(2, 4) + "-" + d.substring(4);
                    c.born = d;
                }
                case "ADR" -> {
                    List<String> p = new ArrayList<>(parts(v));
                    p.removeIf(String::isEmpty);
                    if (!p.isEmpty()) c.places.add(new String[] {String.join(", ", p), set.contains(",WORK,") ? "2" : set.contains(",HOME,") ? "1" : "3"});
                }
                default -> { }
            }
        }
        return all;
    }

    /** Long lines were cut: glued here. */
    private static List<String> lines(String text) {
        List<StringBuilder> out = new ArrayList<>();
        boolean soft = false;
        for (String l : text.split("\r\n|\n|\r")) {
            StringBuilder last = out.isEmpty() ? null : out.get(out.size() - 1);
            if (last != null && soft) {
                last.setLength(last.length() - 1);
                last.append(l);
            } else if (last != null && !l.isEmpty() && (l.charAt(0) == ' ' || l.charAt(0) == '\t')) {
                last.append(l, 1, l.length());
            } else {
                out.add(new StringBuilder(l));
            }
            StringBuilder now = out.get(out.size() - 1);
            soft = l.endsWith("=") && now.toString().toUpperCase(Locale.ROOT).contains("QUOTED-PRINTABLE");
        }
        List<String> all = new ArrayList<>();
        for (StringBuilder b : out) all.add(b.toString());
        return all;
    }

    /** Where the value starts: a colon in quotes does not count. */
    private static int colon(String l) {
        boolean in = false;
        for (int i = 0; i < l.length(); i++) {
            if (l.charAt(i) == '"') in = !in;
            if (l.charAt(i) == ':' && !in) return i;
        }
        return -1;
    }

    private static String quoted(String v, String set) {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        for (int i = 0; i < v.length(); i++) {
            char ch = v.charAt(i);
            int hex = ch == '=' ? hex(v, i + 1) : -1;
            if (hex >= 0) {
                b.write(hex);
                i += 2;
            } else {
                b.writeBytes(String.valueOf(ch).getBytes(StandardCharsets.UTF_8));
            }
        }
        Charset cs = StandardCharsets.UTF_8;
        int at = set.indexOf("CHARSET=");
        if (at >= 0) try {
            cs = Charset.forName(set.substring(at + 8, set.indexOf(',', at)));
        } catch (IllegalArgumentException e) {
            // Unknown: most are UTF-8.
        }
        return b.toString(cs);
    }

    private static int hex(String v, int at) {
        if (at + 2 > v.length()) return -1;
        int a = Character.digit(v.charAt(at), 16), b = Character.digit(v.charAt(at + 1), 16);
        return a < 0 || b < 0 ? -1 : a * 16 + b;
    }

    private static List<String> parts(String v) {
        List<String> out = new ArrayList<>();
        int from = 0;
        for (int i = 0; i <= v.length(); i++) {
            if (i < v.length() && v.charAt(i) == '\\') {
                i++;
            } else if (i == v.length() || v.charAt(i) == ';') {
                out.add(plain(v.substring(from, i)));
                from = i + 1;
            }
        }
        if (out.isEmpty()) out.add("");
        return out;
    }

    private static String plain(String v) {
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < v.length(); i++) {
            char ch = v.charAt(i);
            if (ch == '\\' && i + 1 < v.length()) {
                ch = v.charAt(++i);
                if (ch == 'n' || ch == 'N') ch = '\n';
            }
            b.append(ch);
        }
        return b.toString().trim();
    }

    private Cards() {}
}
