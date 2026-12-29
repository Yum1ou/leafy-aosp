// cc -O2 -o t test.c -lm && ./t
#include "fx.c"
#include <stdio.h>
static Fx *fx; static Handle h; static int bad;
static void ok(int c, const char *s) { printf("%s %s\n", c ? "ok  " : "FAIL", s); bad |= !c; }
static void fresh(Settings s) {
    if (h) release(h);
    create(&ABOUT.uuid, 0, 0, &h); fx = (Fx *)h; uint32_t n = 4; int32_t r;
    char b[16 + sizeof s]; uint32_t head[4] = {0, 4, sizeof s, 0}; memcpy(b, head, 16); memcpy(b + 16, &s, sizeof s);
    command(h, SET_PARAM, sizeof b, b, &n, &r); command(h, ENABLE, 0, 0, &n, &r);
}
/// Loudness of both sides for a tone of `f` with `l` and `r`; the peak too.
static void tone(float f, float l, float r, float *ol, float *or_, float *peak) {
    static float p[96000]; for (int i = 0; i < 48000; i++) { float v = sinf(6.2831853f * f * i / 48000); p[2 * i] = v * l; p[2 * i + 1] = v * r; }
    Buffer b = {48000, {p}}; process(h, &b, &b); double a = 0, c = 0; *peak = 0;
    for (int i = 24000; i < 48000; i++) { a += p[2 * i] * p[2 * i]; c += p[2 * i + 1] * p[2 * i + 1]; }
    for (int i = 0; i < 96000; i++) *peak = fmaxf(*peak, fabsf(p[i]));
    *ol = sqrt(a / 12000); *or_ = sqrt(c / 12000);
}
int main(void) {
    Settings z = {.width = 1}; float l, r, p;
    ok(sizeof(Descriptor) == 172 && sizeof(Config) == 2 * sizeof(Side) && COUNT == 25, "sizes");
    fresh(z); tone(1000, .5, .25, &l, &r, &p); ok(fabsf(l - .5f) < .002f && fabsf(r - .25f) < .002f, "untouched when nothing is set");
    Settings s = z; s.tone[5] = 6; fresh(s); tone(1000, .1, .1, &l, &r, &p); ok(fabsf(20 * log10f(l / .1f) - 3) < .3f, "band: +6 dB less 3 of headroom");
    s = z; s.gain = 12; fresh(s); tone(200, .9, .9, &l, &r, &p); ok(p < 1 && l > .85f, "loud and never clipped");
    s = z; s.cross = 1; fresh(s); tone(300, .5, 0, &l, &r, &p); ok(r > .08f && r < l * .8f, "the far ear hears it too");
    float dark = r / l; tone(8000, .5, 0, &l, &r, &p); ok(r / l < dark, "the head's shadow");
    s = z; s.width = 0; fresh(s); tone(500, .5, 0, &l, &r, &p); ok(fabsf(l - r) < .01f, "mono");
    s = z; s.width = 2; fresh(s); tone(1000, .3, .2, &l, &r, &p); ok(l - r > .13f, "wider");
    s = z; s.words = -1; fresh(s); tone(1000, .4, .4, &l, &r, &p); ok(l < .12f, "voices down"); 
    s = z; s.room = 1; s.size = 1; s.cross = 1; s.tube = 1; s.deep = 1; s.even = 1; s.spin = 1; s.bass = 1; s.clear = 1; s.gain = 12; fresh(s);
    for (int i = 0; i < 20; i++) tone(60 + 400 * i, .9, .7, &l, &r, &p); ok(p < 1 && isfinite(l) && l > .01f, "all at once stays whole");
    float q[2 * 48000] = {0}; Buffer b = {48000, {q}}; for (int i = 0; i < 12; i++) { memset(q, 0, sizeof q); process(h, &b, &b); }
    p = 0; for (int i = 0; i < 96000; i++) p = fmaxf(p, fabsf(q[i])); ok(p < 1e-3f, "the room falls silent");
    s = z; s.even = 1; fresh(s); tone(500, .02, .02, &l, &r, &p); float quiet = l / .02f; tone(500, .8, .8, &l, &r, &p); ok(quiet > 2.5f && l < .6f, "quiet up, loud down");
    return bad;
}
