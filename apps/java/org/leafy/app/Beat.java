package org.leafy.app;

import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.ShortBuffer;

/** The music studio's sound files: Android's own coders read and write them. */
final class Beat extends Part {
    private static final int RATE = 48_000, LONGEST = 120;

    @Override
    byte[] bytes(String verb, String arg) throws Exception { return verb.equals("pcm") ? pcm(arg) : null; }

    @Override
    String ask(String verb, String arg) throws Exception {
        if (!verb.equals("pack")) return "";
        String[] f = arg.split("\t");
        File out = new File(f[1]), part = new File(out.getParentFile(), "." + out.getName() + ".part");
        try {
            pack(new File(f[0]), part, f[1].endsWith(".flac"));
            return part.renameTo(out) ? "1" : "";
        } finally {
            part.delete();
        }
    }

    /** Any sound Android can read, as 16-bit stereo at the studio's rate. */
    private static byte[] pcm(String path) throws Exception {
        MediaExtractor x = new MediaExtractor();
        MediaCodec c = null;
        try {
            x.setDataSource(path);
            MediaFormat f = null;
            for (int i = 0; i < x.getTrackCount() && f == null; i++) if (x.getTrackFormat(i).getString(MediaFormat.KEY_MIME).startsWith("audio/")) { x.selectTrack(i); f = x.getTrackFormat(i); }
            if (f == null) return null;
            f.setInteger(MediaFormat.KEY_PCM_ENCODING, android.media.AudioFormat.ENCODING_PCM_16BIT);
            c = MediaCodec.createDecoderByType(f.getString(MediaFormat.KEY_MIME));
            c.configure(f, null, null, 0);
            c.start();
            ByteArrayOutputStream raw = new ByteArrayOutputStream();
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            boolean fed = false;
            int rate = f.getInteger(MediaFormat.KEY_SAMPLE_RATE), ways = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
            boolean floats = false;
            while (true) {
                int i = fed ? -1 : c.dequeueInputBuffer(5_000);
                if (i >= 0) {
                    int n = x.readSampleData(c.getInputBuffer(i), 0);
                    fed = n < 0 || x.getSampleTime() > LONGEST * 1_000_000L;
                    c.queueInputBuffer(i, 0, fed ? 0 : n, Math.max(0, x.getSampleTime()), fed ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                    x.advance();
                }
                int o = c.dequeueOutputBuffer(b, 5_000);
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    MediaFormat now = c.getOutputFormat();
                    rate = now.getInteger(MediaFormat.KEY_SAMPLE_RATE);
                    ways = now.getInteger(MediaFormat.KEY_CHANNEL_COUNT);
                    floats = now.getInteger(MediaFormat.KEY_PCM_ENCODING, android.media.AudioFormat.ENCODING_PCM_16BIT) == android.media.AudioFormat.ENCODING_PCM_FLOAT;
                } else if (o >= 0) {
                    ByteBuffer d = c.getOutputBuffer(o).order(ByteOrder.nativeOrder());
                    d.position(b.offset).limit(b.offset + b.size);
                    if (floats) {
                        ByteBuffer s = ByteBuffer.allocate(d.remaining() / 2).order(ByteOrder.nativeOrder());
                        while (d.remaining() >= 4) s.putShort((short) (Math.max(-1, Math.min(1, d.getFloat())) * 32767));
                        raw.write(s.array(), 0, s.position());
                    } else {
                        byte[] all = new byte[d.remaining()];
                        d.get(all);
                        raw.write(all);
                    }
                    c.releaseOutputBuffer(o, false);
                    if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
                }
            }
            ShortBuffer in = ByteBuffer.wrap(raw.toByteArray()).order(ByteOrder.nativeOrder()).asShortBuffer();
            int frames = in.remaining() / ways, made = (int) Math.min((long) frames * RATE / rate, (long) LONGEST * RATE);
            ByteBuffer out = ByteBuffer.allocate(made * 4).order(ByteOrder.LITTLE_ENDIAN);
            for (int i = 0; i < made; i++) {
                double at = (double) i * rate / RATE;
                int p = (int) at, q = Math.min(p + 1, frames - 1);
                for (int side = 0; side < 2; side++) {
                    int w = Math.min(side, ways - 1);
                    out.putShort((short) (in.get(p * ways + w) * (1 - (at - p)) + in.get(q * ways + w) * (at - p)));
                }
            }
            return out.array();
        } finally {
            if (c != null) c.release();
            x.release();
        }
    }

    /** Our own WAV (a 44-byte head, 16 bits, stereo) as FLAC or AAC. */
    private static void pack(File wav, File to, boolean flac) throws Exception {
        String kind = flac ? "audio/flac" : "audio/mp4a-latm";
        MediaFormat f = MediaFormat.createAudioFormat(kind, RATE, 2);
        f.setInteger(MediaFormat.KEY_BIT_RATE, 256_000);
        if (flac) f.setInteger(MediaFormat.KEY_FLAC_COMPRESSION_LEVEL, 6);
        else f.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
        MediaCodec c = MediaCodec.createEncoderByType(kind);
        MediaMuxer m = flac ? null : new MediaMuxer(to.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        try (RandomAccessFile in = new RandomAccessFile(wav, "r"); OutputStream out = flac ? new FileOutputStream(to) : null) {
            c.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            c.start();
            in.seek(44);
            MediaCodec.BufferInfo b = new MediaCodec.BufferInfo();
            long sent = 0;
            boolean fed = false;
            int track = -1;
            while (true) {
                int i = fed ? -1 : c.dequeueInputBuffer(5_000);
                if (i >= 0) {
                    ByteBuffer d = c.getInputBuffer(i);
                    byte[] part = new byte[Math.min(d.capacity(), 16384) & ~3];
                    int n = in.read(part);
                    fed = n <= 0;
                    if (!fed) d.put(part, 0, n);
                    c.queueInputBuffer(i, 0, Math.max(0, n), sent / 4 * 1_000_000 / RATE, fed ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                    sent += Math.max(0, n);
                }
                int o = c.dequeueOutputBuffer(b, 5_000);
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED && m != null) {
                    track = m.addTrack(c.getOutputFormat());
                    m.start();
                } else if (o >= 0) {
                    ByteBuffer d = c.getOutputBuffer(o);
                    boolean head = (b.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0;
                    if (b.size > 0 && m != null && !head) m.writeSampleData(track, d, b);
                    if (b.size > 0 && out != null) {
                        byte[] all = new byte[b.size];
                        d.position(b.offset);
                        d.get(all);
                        out.write(all);
                    }
                    c.releaseOutputBuffer(o, false);
                    if ((b.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
                }
            }
            if (m != null) m.stop();
        } finally {
            c.release();
            if (m != null) m.release();
        }
    }
}
