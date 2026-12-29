// Leafy's sound effects as one of Android's own: a library the phone's audio
// service loads (legacy effect interface, C ABI). Everything that plays goes
// through `run`; settings come as one block of floats from the hooks.
//
// SPDX-License-Identifier: GPL-3.0-or-later
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// ------------------------------------------------------- Android's interface

typedef struct { uint32_t a; uint16_t b, c, d; uint8_t e[6]; } Uuid;
typedef struct { Uuid type, uuid; uint32_t api, flags; uint16_t cpu, memory; char name[64], maker[64]; } Descriptor;
typedef struct { size_t frames; union { void *raw; float *f32; int16_t *s16; }; } Buffer;
typedef struct { Buffer buffer; uint32_t rate, channels; struct { void *get, *release, *cookie; } provider; uint8_t format, access; uint16_t mask; } Side;
typedef struct { Side in, out; } Config;
typedef struct Interface Interface;
typedef const Interface **Handle;
struct Interface {
    int32_t (*process)(Handle, Buffer *, Buffer *);
    int32_t (*command)(Handle, uint32_t, uint32_t, void *, uint32_t *, void *);
    int32_t (*descriptor)(Handle, Descriptor *);
    int32_t (*reverse)(Handle, Buffer *, Buffer *);
};
typedef struct {
    uint32_t tag, version;
    const char *name, *maker;
    int32_t (*create)(const Uuid *, int32_t, int32_t, Handle *);
    int32_t (*release)(Handle);
    int32_t (*descriptor)(const Uuid *, Descriptor *);
} Library;

enum { INIT, SET_CONFIG, RESET, ENABLE, DISABLE, SET_PARAM, SET_DEFERRED, COMMIT, GET_PARAM, SET_DEVICE, SET_VOLUME, SET_MODE, GET_CONFIG = 14 };
enum { STEREO = 3, FLOAT = 5, S16 = 1, ACCUMULATE = 2 };

// 1eaf0001-5f58-4c45-8146-59414f535001, of a type of its own (…5000).
static const Descriptor ABOUT = {
    {0x1eaf0000, 0x5f58, 0x4c45, 0x8146, {0x59, 0x41, 0x4f, 0x53, 0x50, 0x00}},
    {0x1eaf0001, 0x5f58, 0x4c45, 0x8146, {0x59, 0x41, 0x4f, 0x53, 0x50, 0x01}},
    2 << 16, 0, 0, 64, "Leafy FX", "LeafyAOSP"};

// ---------------------------------------------------------------- settings

enum { TONES = 10, CHUNK = 64, LOOK = 96, ROOMS = 8 };

/// In this order from the hooks; a shorter block leaves the rest as it is.
typedef struct {
    float tone[TONES]; // dB
    float bass, clear; // 0..1
    float width;       // 0 mono, 1 as recorded, 2 twice as wide
    float cross;       // 0..1: headphones as speakers
    float voice;       // 1: the phone's own speakers are playing
    float gain;        // dB
    float even;        // 0..1
    float side;        // -1..1
    float deep;        // 0..1: bass small speakers cannot play, by its overtones
    float tube;        // 0..1
    float words;       // -1..1: singing quieter or louder
    float room, size;  // 0..1
    float spin;        // 0..1: around the head
    float swap;        // 1: left and right the other way
} Settings;
enum { COUNT = sizeof(Settings) / sizeof(float) };

typedef struct { float b0, b1, b2, a1, a2, z[2][2]; } Biquad;

typedef struct {
    const Interface *own;
    Config config;
    int on, stale;
    float rate;
    Settings want, now;
    Biquad tone[TONES], bass, clear, voice[3], low[2], over[2], mid[2], keep, wide;
    float env, squeeze;
    // Crossfeed: what the far ear hears is later and duller.
    float far[2][64], dull[2];
    float *lines, *early;
    int at[ROOMS], tail, pre;
    float damp[ROOMS], dc[2], dcin[2];
    float turn;
    // The limiter looks ahead.
    float ahead[LOOK][2], peak[LOOK], duck;
    int slot;
} Fx;

static void still(Biquad *q) { memset(q->z, 0, sizeof q->z); }
static void plain(Biquad *q) { q->b0 = 1; q->b1 = q->b2 = q->a1 = q->a2 = 0; }

static inline float step(Biquad *q, int ch, float x) {
    float *z = q->z[ch], y = q->b0 * x + z[0];
    z[0] = q->b1 * x - q->a1 * y + z[1];
    z[1] = q->b2 * x - q->a2 * y;
    return y;
}

enum Shape { PEAK, LOWSHELF, HIGHSHELF, LOWPASS, HIGHPASS };

/// Robert Bristow-Johnson's cookbook.
static void shape(Biquad *q, enum Shape s, float rate, float f, float Q, float db) {
    if (f > rate * 0.47f || ((s <= HIGHSHELF) && fabsf(db) < 0.01f)) { plain(q); return; }
    float w = 6.2831853f * f / rate, c = cosf(w), a = sinf(w) / (2 * Q), A = powf(10, db / 40), r = 2 * sqrtf(A) * a, b0, b1, b2, a0, a1, a2;
    switch (s) {
        case PEAK: b0 = 1 + a * A; b1 = -2 * c; b2 = 1 - a * A; a0 = 1 + a / A; a1 = -2 * c; a2 = 1 - a / A; break;
        case LOWSHELF: b0 = A * (A + 1 - (A - 1) * c + r); b1 = 2 * A * (A - 1 - (A + 1) * c); b2 = A * (A + 1 - (A - 1) * c - r); a0 = A + 1 + (A - 1) * c + r; a1 = -2 * (A - 1 + (A + 1) * c); a2 = A + 1 + (A - 1) * c - r; break;
        case HIGHSHELF: b0 = A * (A + 1 + (A - 1) * c + r); b1 = -2 * A * (A - 1 + (A + 1) * c); b2 = A * (A + 1 + (A - 1) * c - r); a0 = A + 1 - (A - 1) * c + r; a1 = 2 * (A - 1 - (A + 1) * c); a2 = A + 1 - (A - 1) * c - r; break;
        case LOWPASS: b1 = 1 - c; b0 = b2 = b1 / 2; a0 = 1 + a; a1 = -2 * c; a2 = 1 - a; break;
        default: b1 = -(1 + c); b0 = b2 = -b1 / 2; a0 = 1 + a; a1 = -2 * c; a2 = 1 - a;
    }
    q->b0 = b0 / a0; q->b1 = b1 / a0; q->b2 = b2 / a0; q->a1 = a1 / a0; q->a2 = a2 / a0;
}

static const float HZ[TONES] = {31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000};
// Lengths of the room's lines at 48 kHz; no two share a factor.
static const int LINE[ROOMS] = {1123, 1301, 1493, 1709, 1931, 2137, 2341, 2557};
enum { LONGEST = 2557 * 2 * 4 + 8, EARLY = 4096 * 4 };

static void shapes(Fx *x) {
    const Settings *s = &x->now;
    float r = x->rate;
    for (int i = 0; i < TONES; i++) shape(&x->tone[i], PEAK, r, HZ[i], 1.41f, s->tone[i]);
    shape(&x->bass, LOWSHELF, r, 100, 0.707f, s->bass * 9);
    shape(&x->clear, HIGHSHELF, r, 7000, 0.707f, s->clear * 7);
    // As the desktop does with a tablet's speakers: less box, more words, some air.
    shape(&x->voice[0], PEAK, r, 480, 1, -2.5f * s->voice);
    shape(&x->voice[1], PEAK, r, 3000, 0.9f, 2 * s->voice);
    shape(&x->voice[2], HIGHSHELF, r, 9000, 0.707f, 3 * s->voice);
    shape(&x->low[0], LOWPASS, r, 110, 0.707f, 0);
    shape(&x->low[1], HIGHPASS, r, 35, 0.707f, 0);
    shape(&x->over[0], HIGHPASS, r, 110, 0.707f, 0);
    shape(&x->over[1], LOWPASS, r, 520, 0.707f, 0);
    shape(&x->mid[0], HIGHPASS, r, 180, 0.707f, 0);
    shape(&x->mid[1], LOWPASS, r, 6500, 0.707f, 0);
    shape(&x->wide, HIGHPASS, r, 160, 0.707f, 0);
}

static void silence(Fx *x) {
    Biquad *all = x->tone;
    for (int i = 0; i < TONES; i++) still(&all[i]);
    still(&x->bass); still(&x->clear); still(&x->wide);
    for (int i = 0; i < 3; i++) still(&x->voice[i]);
    for (int i = 0; i < 2; i++) { still(&x->low[i]); still(&x->over[i]); still(&x->mid[i]); }
    memset(x->far, 0, sizeof x->far); memset(x->dull, 0, sizeof x->dull); memset(x->damp, 0, sizeof x->damp);
    memset(x->ahead, 0, sizeof x->ahead); memset(x->peak, 0, sizeof x->peak); memset(x->dc, 0, sizeof x->dc); memset(x->dcin, 0, sizeof x->dcin);
    if (x->lines) memset(x->lines, 0, ROOMS * LONGEST * sizeof(float));
    if (x->early) memset(x->early, 0, EARLY * sizeof(float));
    x->env = x->squeeze = 0;
    x->duck = 1;
}

/// Towards what is wanted, a little with every chunk: nothing clicks.
static void glide(Fx *x) {
    float *now = (float *)&x->now;
    const float *want = (const float *)&x->want;
    int moved = 0;
    for (int i = 0; i < COUNT; i++) {
        if (now[i] == want[i]) continue;
        moved = 1;
        now[i] = fabsf(want[i] - now[i]) < 0.002f ? want[i] : now[i] + (want[i] - now[i]) * 0.12f;
    }
    if (moved || x->stale) shapes(x);
    x->stale = 0;
}

static int nothing(const Settings *s) {
    if (s->bass || s->clear || s->width != 1 || s->cross || s->voice || s->gain || s->even || s->side || s->deep || s->tube || s->words || s->room || s->spin || s->swap) return 0;
    for (int i = 0; i < TONES; i++) if (s->tone[i]) return 0;
    return 1;
}


static void run(Fx *x, float *p, int n) {
    glide(x);
    const Settings s = x->now;
    const float r = x->rate / 48000;
    float top = 0;
    for (int i = 0; i < TONES; i++) top = fmaxf(top, s.tone[i]);
    top = fmaxf(top, fmaxf(s.bass * 9, s.clear * 7));
    // Half of what is raised is taken off first; the limiter minds the rest.
    const float before = powf(10, (s.gain - top * 0.5f) / 20);
    const float left = s.side > 0 ? 1 - s.side : 1, right = s.side < 0 ? 1 + s.side : 1;
    const int filters = !nothing(&s);
    const float up = expf(-1 / (0.004f * x->rate)), down = expf(-1 / (0.16f * x->rate)), mend = expf(-1 / (0.08f * x->rate));
    const int far = (int)(14 * r + 0.5f);
    const float length = 0.55f + 1.45f * s.size, back = 0.68f + 0.2f * s.size, dull = 0.45f - 0.2f * s.size;
    x->turn = fmodf(x->turn + n / x->rate / 9, 1); // once in nine seconds
    const float where = sinf(x->turn * 6.2831853f) * s.spin;
    for (int i = 0; i < n; i++) {
        float l = p[2 * i] * before, q = p[2 * i + 1] * before;
        if (!isfinite(l) || !isfinite(q)) l = q = 0;
        if (s.swap > 0) { float t = l; l += (q - l) * s.swap; q += (t - q) * s.swap; }
        if (filters) {
            for (int k = 0; k < TONES; k++) if (s.tone[k]) { l = step(&x->tone[k], 0, l); q = step(&x->tone[k], 1, q); }
            if (s.bass) { l = step(&x->bass, 0, l); q = step(&x->bass, 1, q); }
            if (s.clear) { l = step(&x->clear, 0, l); q = step(&x->clear, 1, q); }
            if (s.voice) for (int k = 0; k < 3; k++) { l = step(&x->voice[k], 0, l); q = step(&x->voice[k], 1, q); }
        }
        if (s.deep) {
            // The ear adds the missing bass by itself when it hears its overtones.
            float d = step(&x->low[1], 0, step(&x->low[0], 0, (l + q) * 0.5f));
            float h = tanhf(4 * d) + 1.2f * fabsf(tanhf(3 * d));
            h = step(&x->over[1], 0, step(&x->over[0], 0, h)) * 0.5f * s.deep;
            l += h; q += h;
        }
        if (s.words) {
            float m = step(&x->mid[1], 0, step(&x->mid[0], 0, (l + q) * 0.5f)) * (s.words < 0 ? s.words : s.words * 0.8f);
            l += m; q += m;
        }
        if (s.width != 1) {
            // Wider only above the bass: down there it would only get thinner.
            float m = (l + q) * 0.5f, d = (l - q) * 0.5f;
            if (s.width < 1) d *= s.width;
            else d += step(&x->wide, 0, d) * (s.width - 1) * 1.4f;
            l = m + d; q = m - d;
        }
        if (s.tube) {
            // Even overtones, as a valve bent to one side makes them.
            float k = 1 + 2.5f * s.tube, bias = 0.22f * s.tube, zero = tanhf(bias);
            float a = (tanhf(l * k + bias) - zero) / k, b = (tanhf(q * k + bias) - zero) / k;
            x->dc[0] = a - x->dcin[0] + 0.9995f * x->dc[0]; x->dcin[0] = a;
            x->dc[1] = b - x->dcin[1] + 0.9995f * x->dc[1]; x->dcin[1] = b;
            l += (x->dc[0] - l) * s.tube; q += (x->dc[1] - q) * s.tube;
        }
        if (s.even) {
            float e = fmaxf(fabsf(l), fabsf(q)), c = e > x->env ? up : down;
            x->env = e + (x->env - e) * c;
            // Above -28 dB pressed together, and all of it lifted.
            float db = 20 * log10f(x->env + 1e-6f), over = fmaxf(0, db + 28);
            float g = powf(10, s.even * (11 - over * 0.62f) / 20);
            l *= g; q *= g;
        }
        if (s.spin) {
            float a = 1 - 0.75f * fmaxf(0, where), b = 1 + 0.75f * fminf(0, where), m = (l + q) * 0.5f * fabsf(where);
            l = l * (1 - fabsf(where)) + m; q = q * (1 - fabsf(where)) + m;
            l *= a; q *= b;
        }
        if (s.cross) {
            int at = x->tail & 63;
            // The far ear: a third of a millisecond later, behind the head's shadow.
            x->dull[0] += (l - x->dull[0]) * 0.088f / r; x->dull[1] += (q - x->dull[1]) * 0.088f / r;
            x->far[0][at] = x->dull[0]; x->far[1][at] = x->dull[1];
            float a = x->far[1][(at - far) & 63], b = x->far[0][(at - far) & 63], g = 0.62f * s.cross, k = 1 / (1 + 0.45f * s.cross);
            l = (l + a * g) * k; q = (q + b * g) * k;
        }
        if ((s.room || s.cross) && x->early) {
            // The walls: first single ones, then a room's own ringing.
            float *e = x->early;
            int at = x->pre;
            e[at * 2] = l; e[at * 2 + 1] = q;
            float first = 0.16f * s.cross + 0.32f * s.room;
            #define WALL(ch, ms) line2(e, at, (int)((ms) * 48 * r * (0.6f + 0.8f * s.size)), ch)
            #define line2(b, at, back, ch) b[(((at) - (back)) & (EARLY / 2 - 1)) * 2 + (ch)]
            float a = WALL(1, 7.3f) * 0.8f + WALL(0, 13.1f) * 0.55f - WALL(1, 21.7f) * 0.4f;
            float b = WALL(0, 7.9f) * 0.8f + WALL(1, 14.3f) * 0.55f - WALL(0, 20.3f) * 0.4f;
            x->pre = (at + 1) & (EARLY / 2 - 1);
            float ringl = 0, ringr = 0;
            if (s.room && x->lines) {
                float o[ROOMS], sum = 0;
                for (int k = 0; k < ROOMS; k++) {
                    int len = (int)(LINE[k] * r * length);
                    float *ln = x->lines + k * LONGEST;
                    if (x->at[k] >= len) x->at[k] = 0;
                    float v = ln[x->at[k]];
                    x->damp[k] += (v - x->damp[k]) * (1 - dull);
                    o[k] = x->damp[k];
                    sum += o[k];
                }
                sum *= 2.0f / ROOMS;
                for (int k = 0; k < ROOMS; k++) {
                    float in = (k & 1 ? b : a) * 0.5f + (o[k] - sum) * back;
                    x->lines[k * LONGEST + x->at[k]] = fabsf(in) < 1e-15f ? 0 : in;
                    x->at[k]++;
                    if (k & 1) ringr += o[k]; else ringl += o[k];
                }
            }
            l += a * first + ringl * 0.42f * s.room; q += b * first + ringr * 0.42f * s.room;
        }
        x->tail++;
        l *= left; q *= right;
        // Never over the edge: the loudest of the next two milliseconds counts.
        float loud = fmaxf(fabsf(l), fabsf(q));
        int slot = x->slot;
        float ol = x->ahead[slot][0], oq = x->ahead[slot][1];
        x->ahead[slot][0] = l; x->ahead[slot][1] = q; x->peak[slot] = loud;
        x->slot = (slot + 1) % LOOK;
        x->squeeze = fmaxf(loud, x->squeeze * (1 - 1.0f / (LOOK * 24)));
        float want = x->squeeze > 0.94f ? 0.94f / x->squeeze : 1;
        x->duck = want < x->duck ? fmaxf(want, x->duck + (want - x->duck) * (5.0f / LOOK)) : want + (x->duck - want) * mend;
        l = ol * x->duck; q = oq * x->duck;
        p[2 * i] = l > 0.999f ? 0.999f : l < -0.999f ? -0.999f : l;
        p[2 * i + 1] = q > 0.999f ? 0.999f : q < -0.999f ? -0.999f : q;
    }
}

// ---------------------------------------------------------------- the glue

static int32_t process(Handle h, Buffer *in, Buffer *out) {
    Fx *x = (Fx *)h;
    if (!x || !in || !out || !in->raw || !out->raw) return -EINVAL;
    if (!x->on) return -ENODATA;
    size_t n = in->frames < out->frames ? in->frames : out->frames;
    float work[CHUNK * 2];
    int whole = x->config.in.format == S16, add = x->config.out.access == ACCUMULATE;
    for (size_t done = 0; done < n; done += CHUNK) {
        int now = n - done < CHUNK ? (int)(n - done) : CHUNK;
        for (int i = 0; i < now * 2; i++) work[i] = whole ? in->s16[done * 2 + i] / 32768.0f : in->f32[done * 2 + i];
        run(x, work, now);
        for (int i = 0; i < now * 2; i++) {
            size_t at = done * 2 + i;
            if (whole) {
                float v = work[i] * 32767 + (add ? out->s16[at] : 0);
                out->s16[at] = v > 32767 ? 32767 : v < -32768 ? -32768 : (int16_t)v;
            } else out->f32[at] = add ? out->f32[at] + work[i] : work[i];
        }
    }
    return 0;
}

static int32_t configure(Fx *x, const Config *c) {
    if (c->in.rate != c->out.rate || c->in.channels != STEREO || c->out.channels != STEREO || c->in.format != c->out.format) return -EINVAL;
    if (c->in.format != FLOAT && c->in.format != S16) return -EINVAL;
    if (c->in.rate < 8000 || c->in.rate > 192000) return -EINVAL;
    x->config = *c;
    x->rate = c->in.rate;
    x->stale = 1;
    silence(x);
    return 0;
}

static int32_t command(Handle h, uint32_t code, uint32_t size, void *data, uint32_t *back, void *reply) {
    Fx *x = (Fx *)h;
    if (!x) return -EINVAL;
    int32_t *said = back && *back >= 4 ? (int32_t *)reply : NULL;
    switch (code) {
        case INIT: silence(x); if (!said) return -EINVAL; *said = 0; return 0;
        case SET_CONFIG: if (!said || !data || size != sizeof(Config)) return -EINVAL; *said = configure(x, data); return 0;
        case GET_CONFIG: if (!reply || !back || *back != sizeof(Config)) return -EINVAL; memcpy(reply, &x->config, sizeof(Config)); return 0;
        case RESET: silence(x); return 0;
        case ENABLE:
            if (!said) return -EINVAL;
            if (!x->on) { x->now = x->want; x->stale = 1; silence(x); }
            x->on = 1; *said = 0; return 0;
        case DISABLE: if (!said) return -EINVAL; x->on = 0; *said = 0; return 0;
        case SET_PARAM: {
            // status, size of the name, size of the value, the name (0), the value
            if (!said || !data || size < 16) return -EINVAL;
            uint32_t head[4];
            memcpy(head, data, 16);
            if (head[1] != 4 || head[3] != 0 || head[2] > size - 16 || head[2] % 4) { *said = -EINVAL; return 0; }
            Settings s = x->want;
            float v[COUNT];
            uint32_t n = head[2] / 4 < COUNT ? head[2] / 4 : COUNT;
            memcpy(v, (char *)data + 16, n * 4);
            for (uint32_t i = 0; i < n; i++) {
                float most = i < TONES ? 15 : i == 15 ? 24 : i == 12 ? 2 : 1, least = i < TONES ? -15 : i == 15 ? -24 : i == 17 || i == 20 ? -1 : 0;
                if (!isfinite(v[i])) { *said = -EINVAL; return 0; }
                ((float *)&s)[i] = v[i] > most ? most : v[i] < least ? least : v[i];
            }
            x->want = s;
            *said = 0;
            return 0;
        }
        // How it is: whether it runs, at what rate.
        case GET_PARAM: {
            if (!reply || !back || *back < 24 || size < 16) return -EINVAL;
            uint32_t head[6];
            memcpy(head, data, 16);
            head[0] = 0; head[2] = 8; head[4] = (uint32_t)x->on; head[5] = (uint32_t)x->rate;
            memcpy(reply, head, 24);
            *back = 24;
            return 0;
        }
        case SET_DEVICE: case SET_VOLUME: case SET_MODE: return 0;
        default: return -EINVAL;
    }
}

static int32_t about(Handle h, Descriptor *d) { if (!h || !d) return -EINVAL; *d = ABOUT; return 0; }
static const Interface OWN = {process, command, about, NULL};

static int32_t create(const Uuid *id, int32_t session, int32_t io, Handle *h) {
    (void)session; (void)io;
    if (!id || !h) return -EINVAL;
    if (memcmp(id, &ABOUT.uuid, sizeof *id)) return -ENOENT;
    Fx *x = calloc(1, sizeof *x);
    if (!x) return -ENOMEM;
    x->own = &OWN;
    x->lines = calloc(ROOMS * LONGEST, sizeof(float));
    x->early = calloc(EARLY, sizeof(float));
    x->want.width = x->now.width = 1;
    x->config.in.rate = x->config.out.rate = 48000;
    x->config.in.channels = x->config.out.channels = STEREO;
    x->config.in.format = x->config.out.format = FLOAT;
    x->rate = 48000;
    x->stale = 1;
    silence(x);
    *h = &x->own;
    return 0;
}

static int32_t release(Handle h) {
    Fx *x = (Fx *)h;
    if (!x) return -EINVAL;
    free(x->lines); free(x->early); free(x);
    return 0;
}

static int32_t describe(const Uuid *id, Descriptor *d) {
    if (!id || !d) return -EINVAL;
    if (memcmp(id, &ABOUT.uuid, sizeof *id)) return -ENOENT;
    *d = ABOUT;
    return 0;
}

__attribute__((visibility("default"))) Library AELI = {0x41454c54, 3 << 16, "Leafy FX", "LeafyAOSP", create, release, describe};
