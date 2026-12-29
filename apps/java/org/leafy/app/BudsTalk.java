package org.leafy.app;

import java.io.ByteArrayOutputStream;
import java.util.Arrays;

/**
 * What headphones say and understand, by maker. Only bytes here: who carries
 * them is {@link Buds}.
 */
abstract class BudsTalk {
    static final int OFF = 1, QUIET = 2, OUTSIDE = 4, ADAPTIVE = 8;

    /** In per cent; -1: not known or not there. Left, right, case. */
    final int[] level = {-1, -1, -1};
    final boolean[] charging = new boolean[3];
    /** The modes it has, those that can be chosen from here, and the one now. */
    int modes, settable, mode;
    /** How many are in the ears; -1: it does not tell. */
    int worn = -1;

    /** Sent when the line opens. */
    abstract byte[][] hello();
    /** Bytes as they came; {@code true}: something changed. */
    abstract boolean hear(byte[] b, int n);
    /** The words for another mode, or null. */
    abstract byte[] ask(int mode);

    static byte[] hex(String s) {
        String[] p = s.trim().split("\\s+");
        byte[] b = new byte[p.length];
        for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(p[i], 16);
        return b;
    }

    boolean battery(int i, int percent, boolean on) {
        if (percent > 100) percent = -1;
        if (level[i] == percent && charging[i] == on) return false;
        level[i] = percent;
        charging[i] = on;
        return true;
    }

    boolean mode(int m) {
        if (m == 0 || mode == m) return false;
        mode = m;
        return true;
    }

    /** Apple's own, over L2CAP: AirPods and newer Beats. Each packet comes whole. */
    static final class Apple extends BudsTalk {
        private static final int[] CODES = {OFF, QUIET, OUTSIDE, ADAPTIVE};

        @Override byte[][] hello() {
            return new byte[][] {
                hex("00 00 04 00 01 00 02 00 00 00 00 00 00 00 00 00"),
                // What the listener can do: without it there is no adaptive mode.
                hex("04 00 04 00 4d 00 ff 00 00 00 00 00 00 00"),
                hex("04 00 04 00 0f 00 ff ff ff ff")};
        }

        @Override boolean hear(byte[] b, int n) {
            if (n < 7 || b[0] != 4 || b[1] != 0 || b[2] != 4 || b[3] != 0 || b[5] != 0) return false;
            boolean news = false;
            switch (b[4]) {
                case 0x04 -> {
                    for (int i = 0, at = 7; i < (b[6] & 255) && at + 5 <= n; i++, at += 5) {
                        int which = switch (b[at]) { case 4 -> 0; case 2 -> 1; case 8 -> 2; default -> -1; };
                        if (which >= 0) news |= battery(which, b[at + 3] == 4 || b[at + 3] == 0 ? -1 : b[at + 2] & 255, b[at + 3] == 1);
                    }
                }
                case 0x06 -> {
                    if (n < 8) return false;
                    int in = (b[6] == 0 ? 1 : 0) + (b[7] == 0 ? 1 : 0);
                    news = in != worn;
                    worn = in;
                }
                case 0x09 -> {
                    if (n < 8) return false;
                    int had = modes;
                    if (b[6] == 0x0d && b[7] >= 1 && b[7] <= 4) {
                        modes |= OFF | QUIET | OUTSIDE;
                        if (b[7] == 4) modes |= ADAPTIVE;
                        news = mode(CODES[b[7] - 1]);
                    } else if (b[6] == 0x28) modes |= ADAPTIVE;
                    // Hearing speech alone says nothing: those that do it have all the modes.
                    if (modes == ADAPTIVE) modes = OFF | QUIET | OUTSIDE | ADAPTIVE;
                    settable = modes;
                    news |= had != modes;
                }
                default -> { }
            }
            return news;
        }

        @Override byte[] ask(int m) {
            for (int i = 0; i < 4; i++) if (CODES[i] == m) return new byte[] {4, 0, 4, 0, 9, 0, 0x0d, (byte) (i + 1), 0, 0, 0};
            return null;
        }
    }

    /** One stream of bytes in which messages may lie across two reads. */
    abstract static class Stream extends BudsTalk {
        private byte[] kept = new byte[0];

        /** The length of the message at the start; 0: more is needed; -1: not a message, one byte goes. */
        abstract int size(byte[] b);
        abstract boolean message(byte[] b, int n);

        @Override boolean hear(byte[] b, int n) {
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            all.write(kept, 0, kept.length);
            all.write(b, 0, n);
            byte[] now = all.toByteArray();
            boolean news = false;
            while (now.length > 0) {
                int size = size(now);
                if (size == 0 || size > now.length) break;
                if (size > 0) news |= message(now, size);
                now = Arrays.copyOfRange(now, Math.max(1, size), now.length);
            }
            kept = now.length > 4096 ? new byte[0] : now;
            return news;
        }
    }

    /** Nothing's and CMF's: 55, control, command, length, number, words, sum. */
    static final class Nothing extends Stream {
        private int number;

        private byte[] say(int command, int... words) {
            byte[] b = new byte[10 + words.length];
            b[0] = 0x55;
            b[1] = 0x60;
            b[2] = 0x01;
            b[3] = (byte) command;
            b[4] = (byte) (command >> 8);
            b[5] = (byte) words.length;
            b[7] = (byte) (number = number % 250 + 1);
            for (int i = 0; i < words.length; i++) b[8 + i] = (byte) words[i];
            int sum = sum(b, b.length - 2);
            b[b.length - 2] = (byte) sum;
            b[b.length - 1] = (byte) (sum >> 8);
            return b;
        }

        static int sum(byte[] b, int n) {
            int c = 0xffff;
            for (int i = 0; i < n; i++) {
                c ^= b[i] & 255;
                for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? c >> 1 ^ 0xa001 : c >> 1;
            }
            return c;
        }

        @Override byte[][] hello() { return new byte[][] {say(0xc007), say(0xc01e)}; }

        @Override int size(byte[] b) {
            if (b[0] != 0x55) return -1;
            if (b.length < 8) return 0;
            int n = (b[5] & 255) + ((b[6] & 255) << 8);
            return n > 1024 ? -1 : 8 + n + ((b[1] & 0x20) != 0 ? 2 : 0);
        }

        @Override boolean message(byte[] b, int all) {
            int n = (b[5] & 255) + ((b[6] & 255) << 8);
            // (An answer comes with the top bit of its question gone.)
            switch ((b[3] & 255 | (b[4] & 255) << 8) | 0x8000) {
                case 0xe001, 0xc007 -> {
                    if (n < 1) return false;
                    boolean[] told = new boolean[3];
                    boolean news = false;
                    for (int i = 0; i < b[8] && 10 + 2 * i < 8 + n; i++) {
                        int which = b[9 + 2 * i] - 2, v = b[10 + 2 * i];
                        if (which < 0 || which > 2) continue;
                        told[which] = true;
                        news |= battery(which, v & 0x7f, (v & 0x80) != 0);
                    }
                    for (int i = 0; i < 3; i++) if (!told[i]) news |= battery(i, -1, false);
                    return news;
                }
                case 0xe003, 0xc01e -> {
                    if (n < 2 || b[8] != 1) return false;
                    int m = switch (b[9]) { case 1, 2, 3 -> QUIET; case 4 -> ADAPTIVE; case 5 -> OFF; case 7 -> OUTSIDE; default -> 0; };
                    if (m == 0) return false;
                    int had = modes;
                    modes |= OFF | QUIET | OUTSIDE | m;
                    settable = modes;
                    return mode(m) | had != modes;
                }
                default -> { return false; }
            }
        }

        @Override byte[] ask(int m) {
            int code = switch (m) { case QUIET -> 1; case ADAPTIVE -> 4; case OFF -> 5; case OUTSIDE -> 7; default -> 0; };
            return code == 0 ? null : say(0xf00f, 1, code, 0);
        }
    }

    /** Google's Fast Pair, spoken by many makers. Only listened to: another mode takes a key that Google's own pairing leaves. */
    static final class Fast extends Stream {
        @Override byte[][] hello() { return new byte[][] {{0x08, 0x11, 0, 0}}; }

        @Override int size(byte[] b) { return b.length < 4 ? 0 : 4 + ((b[2] & 255) << 8) + (b[3] & 255); }

        @Override boolean message(byte[] b, int all) {
            if (b[0] == 3 && b[1] == 3 && all >= 7) {
                boolean news = false;
                for (int i = 0; i < 3; i++) news |= battery(i, (b[4 + i] & 0x7f) == 0x7f ? -1 : b[4 + i] & 0x7f, (b[4 + i] & 0x80) != 0);
                return news;
            }
            if (b[0] == 8 && b[1] == 0x13 && all >= 8) {
                int had = modes;
                modes = bits(b[5]);
                return mode(bits(b[7])) | had != modes;
            }
            return false;
        }

        private static int bits(byte b) { return ((b & 0x80) != 0 ? OUTSIDE : 0) | ((b & 0x40) != 0 ? ADAPTIVE : 0) | ((b & 0x20) != 0 ? OFF : 0) | ((b & 0x08) != 0 ? QUIET : 0); }

        @Override byte[] ask(int m) { return null; }
    }
}
