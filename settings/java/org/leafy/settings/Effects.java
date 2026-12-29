package org.leafy.settings;

/** What the moving wallpaper is painted with: one common part, one for each effect. */
final class Effects {
    private static final String COMMON = """
        uniform vec2 u_size, u_pic_size, u_tilt, u_loud;
        uniform float u_time, u_amount, u_gain;
        uniform vec3 u_touch[4], u_hue[3];
        out vec4 frag;
        const float TAU = 6.2831853;
        float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
        vec2 hash2(vec2 p) { return vec2(hash(p), hash(p + 71.7)); }
        float noise(vec2 p) {
          vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
          return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
        }
        float fbm(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 4; i++) { s += a * noise(p); p = p * 2.03 + 17.; a *= .5; } return s; }
        mat2 spin(float a) { float s = sin(a), c = cos(a); return mat2(c, -s, s, c); }
        // The picture covers the screen; it hangs a little loose, for the tilt.
        vec3 pic(vec2 p) {
          vec2 q = p - .5 * u_size;
          q = q / 1.05 + u_tilt * u_size.x * .022;
          float k = max(u_size.x / u_pic_size.x, u_size.y / u_pic_size.y);
          vec2 uv = q / (u_pic_size * k) + .5;
          return LOOK(uv);
        }
        // The same, already blurred.
        vec3 pic(vec2 p, float level) {
          vec2 q = (p - .5 * u_size) / 1.05 + u_tilt * u_size.x * .022;
          return SOFTER(q / (u_pic_size * max(u_size.x / u_pic_size.x, u_size.y / u_pic_size.y)) + .5, level);
        }
        // Where fingers touched, rings run outwards and bend what is under them.
        vec2 rings(vec2 p) {
          vec2 off = vec2(0);
          for (int i = 0; i < 4; i++) {
            float t = u_touch[i].z;
            if (t < 0.) continue;
            vec2 d = p - u_touch[i].xy; float l = length(d) + .001, r = t * u_size.x * .55, w = u_size.x * .07;
            float x = (l - r) / w;
            off += d / l * exp(-x * x) * sin(x * 3.) * u_size.x * .02 * exp(-t * 1.6);
          }
          return off;
        }
        // How near a finger is, or was a moment ago.
        vec2 push(vec2 p, float reach) {
          vec2 off = vec2(0);
          for (int i = 0; i < 4; i++) {
            float t = u_touch[i].z;
            if (t < 0.) continue;
            vec2 d = p - u_touch[i].xy; float l = length(d) + .001;
            off += d / l * exp(-l * l / (reach * reach)) * exp(-t * 1.5) * min(t * 6., 1.);
          }
          return off;
        }
        """;

    /** The desktop's own effects, from its own files: drawn over the picture, or the picture drawn another way. */
    static String desktop(android.content.Context c, String kind) {
        for (String file : new String[] {"wallfx", "walllook"}) try (var in = c.getAssets().open(file + ".glsl")) {
            String[] all = new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8).split("\n//@ ");
            for (int i = 1; i < all.length; i++) {
                int cut = all[i].indexOf('\n');
                if (!all[i].substring(0, cut).trim().equals(kind)) continue;
                boolean over = file.equals("wallfx");
                StringBuilder b = new StringBuilder(DESK);
                // Fingers move all of them the same way.
                b.append(COMMON, COMMON.indexOf("// Where fingers"), COMMON.length());
                b.append(over ? "#define R (vec2(u_size.x / u_size.y, 1.) * 1080.)\n#define u_ptr " + (kind.equals("warp") ? "(vec2(u_size.x / u_size.y, 1.) * 540.)" : "vec2(-9999.)") + "\n" : "#define R (vec2(u_size.x / u_size.y, 1.) * 1080.)\n#define u_ptr (R * vec2(.5, .42))\n");
                for (String l : all[0].split("\n")) if (!l.matches("(#|//|uniform|varying|precision|vec3 at\\(|vec2 R;).*")) b.append(l).append('\n');
                String body = all[i].substring(cut + 1);
                // Its own drawing takes the screen's size as an argument of the same name.
                if (over) b.append("#undef R\n").append(body).append("\nvec3 fx(vec2 p) { vec2 S = vec2(u_size.x / u_size.y, 1.) * 1080.; vec4 o = fx_").append(kind).append("(p / u_size * S, S) * u_k; return pic(p) * (1. - clamp(o.a, 0., 1.)) + o.rgb; }\n");
                else b.append(body).append("\nvec3 fx(vec2 p) { return mix(pic(p), look(p / u_size), min(u_k, 1.)); }\n");
                return b.append("void main() { vec2 p = vec2(gl_FragCoord.x, u_size.y - gl_FragCoord.y); vec3 a = pic(p); vec2 q = p + rings(p) - push(p, u_size.x * .25) * u_size.x * .08; frag = vec4(clamp(a + (fx(q) - a) * u_gain, 0., 1.), 1); }\n").toString();
            }
        } catch (java.io.IOException e) {
            android.util.Log.w("leafy", "effects", e);
        }
        return null;
    }

    private static final String DESK = """
        #version 300 es
        precision highp float;
        uniform sampler2D u_pic;
        uniform vec2 u_size, u_pic_size, u_tilt, u_loud;
        uniform float u_time, u_amount, u_gain;
        uniform vec3 u_hue[3], u_touch[4];
        out vec4 frag;
        #define texture2D texture
        #define u_acc u_hue[0]
        #define u_acc2 u_hue[2]
        #define u_ink vec3(1.)
        #define u_beat u_loud.x
        #define u_k clamp(u_amount * 1.8, 0., 1.4)
        #define u_slow u_ptr
        #define u_clock vec4(0.)
        #define u_tail0 vec4(-9999.)
        #define u_tail1 vec4(-9999.)
        #define u_lo mix(vec4(u_loud.x), vec4(u_loud.y), vec4(0., .14, .28, .42))
        #define u_hi mix(vec4(u_loud.x), vec4(u_loud.y), vec4(.57, .71, .85, 1.))
        vec3 pic(vec2 p) {
          vec2 q = (p - .5 * u_size) / 1.05 + u_tilt * u_size.x * .022;
          float k = max(u_size.x / u_pic_size.x, u_size.y / u_pic_size.y);
          return texture(u_pic, q / (u_pic_size * k) + .5).rgb;
        }
        vec3 at(vec2 uv) { return pic(clamp(uv, 0., 1.) * u_size); }
        """;

    static String text(String kind) {
        boolean film = kind.equals("film");
        String head = "#version 300 es\n" + (film ? "#extension GL_OES_EGL_image_external_essl3 : require\n" : "") + "precision highp float;\n"
            + (film ? "uniform samplerExternalOES u_pic; uniform mat4 u_turn;\n#define LOOK(uv) texture(u_pic, (u_turn * vec4(uv.x, 1. - uv.y, 0., 1.)).xy).rgb\n#define SOFTER(uv, l) LOOK((uv))\n" : "uniform sampler2D u_pic;\n#define LOOK(uv) texture(u_pic, uv).rgb\n#define SOFTER(uv, l) textureLod(u_pic, uv, l).rgb\n");
        String body = switch (kind) {
            // Flakes in layers, the near ones large and soft.
            case "snow" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  float s = 0.;
                  for (int i = 0; i < 7; i++) {
                    float f = float(i), k = mix(26., 5., f / 6.), side = u_size.x / k;
                    vec2 q = p + push(p, u_size.x * .25) * -u_size.x * .1;
                    q.y -= u_time * side * mix(1.1, .75, f / 6.) * (1. + u_loud.x * .15);
                    q.x -= u_tilt.x * u_size.x * .12 * (f + 1.) / 7. + sin(u_time * .4 + f * 2.) * side * .35;
                    vec2 cell = floor(q / side), in_ = fract(q / side) - .5, r = hash2(cell + f * 31.);
                    if (hash(cell * 1.7 + f) > u_amount * .8) continue;
                    vec2 at = (r - .5) * .6 + vec2(sin(u_time * (1. + r.x) + r.y * TAU) * .12, 0.);
                    float size = mix(.09, .2, r.y);
                    s += smoothstep(size, size * mix(.25, .05, 1. - f / 6.), length(in_ - at)) * mix(.45, .85, r.x) * mix(.6, 1., f / 6.);
                  }
                  return mix(c, vec3(1), min(s, 1.) * .9);
                }""";
            // Drops on the glass: each one a small lens, some of them running.
            case "rain" -> """
                vec3 drops(vec2 p, float k, float run) {
                  float side = u_size.x / k;
                  vec2 q = p / side;
                  q.y -= u_time * run * .35;
                  vec2 cell = floor(q * vec2(1., .5)); 
                  float lane = hash(vec2(cell.x, 7.));
                  q.y -= u_time * run * lane * .6;
                  cell = floor(q * vec2(1., .5));
                  vec2 r = hash2(cell + k);
                  if (hash(cell + 3.3) > u_amount * .75) return vec3(0);
                  vec2 f = (fract(q * vec2(1., .5)) - .5) * vec2(1., 2.);
                  float t = fract(u_time * .12 * (run + .3) + r.x);
                  vec2 at = vec2((r.x - .5) * .5 + sin(q.y * 2.5 + r.y * 6.) * .05 * run, (r.y - .5) * .7);
                  vec2 d = f - at;
                  float size = mix(.1, .26, r.y) * smoothstep(0., .15, t) * smoothstep(1., .8, t);
                  // Heavier below.
                  d.y *= d.y < 0. ? .72 : 1.15;
                  float l = length(d) / max(size, .001);
                  float m = smoothstep(1., .82, l);
                  float tail = run * smoothstep(size * .55, 0., abs(d.x)) * smoothstep(-.9, 0., d.y) * step(d.y, 0.) * .35;
                  return vec3(d / max(size, .001) * m + vec2(d.x * 4. * tail, 0.), max(m, tail));
                }
                vec3 fx(vec2 p) {
                  p += rings(p);
                  vec3 a = drops(p, 7., 1.), b = drops(p + 91., 13., .55), c = drops(p + 37., 28., 0.);
                  vec2 n = a.xy + b.xy + c.xy * .7; float m = clamp(a.z + b.z + c.z, 0., 1.);
                  vec3 far = pic(p) * .86, in_ = pic(p - n * u_size.x * .09);
                  vec3 col = mix(far, in_ * 1.06, m);
                  float light = pow(max(dot(normalize(vec3(n, .6)), normalize(vec3(-.4, -.6, .7))), 0.), 22.);
                  // Far off, thin threads fall.
                  vec2 q = vec2(p.x + p.y * .06 - u_tilt.x * p.y * .2, p.y);
                  float lane = floor(q.x / (u_size.x * .006)), y = q.y / u_size.y + hash(vec2(lane, 1.)) * 9. - u_time * mix(1.3, 2.2, hash(vec2(lane, 2.)));
                  float th = step(1. - .1 * u_amount, hash(vec2(lane, floor(y)))) * smoothstep(.3, 0., abs(fract(y) - .3)) * .13;
                  return col + light * m * .55 + th;
                }""";
            // Material's soft shapes, turning as they float.
            // The same shapes without glass.
            case "soft" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  int n = int(4. + u_amount * 10.);
                  for (int i = 0; i < 14; i++) {
                    if (i >= n) break;
                    float f = float(i); vec2 r = hash2(vec2(f, 3.)), v = hash2(vec2(f, 9.));
                    float size = u_size.x * mix(.12, .34, hash(vec2(f, 5.))) * (1. + u_loud.x * .3);
                    vec2 way = r * (u_size + 4. * size) + vec2(sin(u_time * .13 * (1. + v.x) + f), cos(u_time * .11 * (1. + v.y) + f * 2.)) * u_size.x * .16;
                    way.y -= u_time * u_size.y * .012 * (1. + v.x);
                    vec2 at = mod(way, u_size + 4. * size) - 2. * size + u_tilt * size * .8;
                    at += push(at, u_size.x * .3) * size * 1.4;
                    vec2 d = spin(u_time * .25 * (v.x - .5) * 2. + f) * (p - at);
                    float a = atan(d.y, d.x), k = 3. + floor(v.y * 7.), deep = mix(.05, .13, r.x);
                    float edge = size * (1. - deep + deep * cos(a * k));
                    float s = length(d) - edge;
                    float in_ = smoothstep(1.5, -1.5, s);
                    vec3 hue = u_hue[i % 3];
                    if (in_ <= 0.) continue;
                    // No glass and no edge: what is behind, blurred, and the hue.
                    vec3 under = vec3(0);
                    for (int j = 0; j < 12; j++) { float m = float(j) + .5; under += pic(p + vec2(cos(m * 2.4), sin(m * 2.4)) * sqrt(m / 12.) * u_size.x * .07, 4.); }
                    c = mix(c, mix(under / 12., hue, .5), in_ * .9);
                  }
                  return c;
                }""";
            case "shapes" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  int n = int(4. + u_amount * 10.);
                  for (int i = 0; i < 14; i++) {
                    if (i >= n) break;
                    float f = float(i); vec2 r = hash2(vec2(f, 3.)), v = hash2(vec2(f, 9.));
                    float size = u_size.x * mix(.07, .2, hash(vec2(f, 5.))) * (1. + u_loud.x * .3);
                    vec2 way = r * (u_size + 4. * size) + vec2(sin(u_time * .13 * (1. + v.x) + f), cos(u_time * .11 * (1. + v.y) + f * 2.)) * u_size.x * .16;
                    way.y -= u_time * u_size.y * .012 * (1. + v.x);
                    vec2 at = mod(way, u_size + 4. * size) - 2. * size + u_tilt * size * .8;
                    at += push(at, u_size.x * .3) * size * 1.4;
                    vec2 d = spin(u_time * .25 * (v.x - .5) * 2. + f) * (p - at);
                    float a = atan(d.y, d.x), k = 3. + floor(v.y * 7.), deep = mix(.05, .13, r.x);
                    float edge = size * (1. - deep + deep * cos(a * k));
                    float s = length(d) - edge;
                    float in_ = smoothstep(1.5, -1.5, s), rim = smoothstep(size * .1, 0., -s) * in_;
                    vec3 hue = u_hue[i % 3];
                    // Glass of the hue, with a bright edge.
                    vec3 under = pic(p - normalize(d + .001) * rim * size * .3);
                    c = mix(c, mix(under, hue, .42), in_ * .85);
                    c += rim * rim * .25 * hue;
                  }
                  return c;
                }""";
            case "fireflies" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p)) * .9;
                  for (int i = 0; i < 40; i++) {
                    float f = float(i);
                    if (f > 6. + u_amount * 34.) break;
                    vec2 r = hash2(vec2(f, 1.)), v = hash2(vec2(f, 8.));
                    vec2 at = r + .13 * vec2(sin(u_time * (.21 + v.x * .3) + f) + .5 * sin(u_time * .53 * v.y + f * 3.), cos(u_time * (.17 + v.y * .3) + f * 1.7));
                    at = fract(at) * u_size * 1.1 - .05 * u_size + u_tilt * u_size.x * .05 * (v.x + .3);
                    at += push(at, u_size.x * .28) * u_size.x * .12;
                    float glow = pow(.5 + .5 * sin(u_time * (.7 + v.x) + f * 5.), 2.) * (.65 + u_loud.x * .9);
                    float l = length(p - at) / (u_size.x * mix(.006, .013, v.y));
                    c += mix(vec3(1., .86, .45), u_hue[i % 3], .45) * glow * (exp(-l * l * .5) + .16 / (1. + l * l * .06));
                  }
                  return c;
                }""";
            case "aurora" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  vec2 q = p / u_size.x; q.x += push(p, u_size.x * .4).x * .1 + u_tilt.x * .08;
                  vec3 sum = vec3(0);
                  for (int i = 0; i < 3; i++) {
                    float f = float(i);
                    float x = q.x * 1.6 + f * 3.1, wave = fbm(vec2(x + u_time * .05, u_time * .04 + f)) * .9 + f * .13;
                    float y = q.y - wave - .12;
                    float curtain = smoothstep(-.02, .05, y) * exp(-max(y, 0.) * mix(3.5, 2., u_loud.x));
                    float thread = .6 + .4 * noise(vec2(x * 26. + wave * 9., u_time * .35 + f));
                    sum += u_hue[i] * curtain * thread * (.75 + u_loud.x * .5);
                  }
                  sum *= u_amount * 1.15;
                  return 1. - (1. - c) * (1. - clamp(sum * .8, 0., 1.));
                }""";
            // The picture through a sheet of water.
            case "waves" -> """
                float level(vec2 q) { float s = 0.; for (int i = 0; i < 5; i++) { float a = float(i) * 1.9 + .4, f = 3. + float(i) * 2.3; s += sin(dot(q, vec2(cos(a), sin(a))) * f + u_time * (.7 + float(i) * .23)) / (1.6 + float(i)); } return s; }
                vec3 fx(vec2 p) {
                  vec2 q = p / u_size.x * 2.; float e = .02;
                  vec2 g = vec2(level(q + vec2(e, 0)) - level(q - vec2(e, 0)), level(q + vec2(0, e)) - level(q - vec2(0, e))) / (2. * e);
                  g *= u_amount * (1. + u_loud.x * 1.5);
                  vec3 c = pic(p + g * u_size.x * .0032 + rings(p) * 2.);
                  float light = pow(max(0., dot(normalize(vec3(-g * .22, 1.)), normalize(vec3(-.35, -.5, .8)))), 28.);
                  return c + light * .08;
                }""";
            // A screen of dots, larger where the picture is bright.
            case "dots" -> """
                vec3 fx(vec2 p) {
                  float side = u_size.x / mix(60., 26., clamp(u_amount, 0., 1.));
                  vec2 cell = (floor(p / side) + .5) * side;
                  vec3 c = pic(cell + rings(cell) * 3.);
                  float l = dot(c, vec3(.3, .59, .11));
                  float wave = .5 + .5 * sin(length(cell - u_size * .5) / side * .45 - u_time * 2.);
                  float r = side * .5 * (.25 + .7 * sqrt(l)) * (1. + .25 * u_loud.x * wave + .06 * wave) + length(push(cell, u_size.x * .16)) * side * .35;
                  float in_ = smoothstep(1., -1., length(p - cell) - min(r, side * .62));
                  return mix(c * .1, c * 1.12, in_);
                }""";
            // Leaves, of course.
            case "leaves" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  for (int l = 0; l < 3; l++) {
                    float f = float(l), side = u_size.x / mix(6., 2.6, f / 2.);
                    vec2 q = p; q.y -= u_time * side * .42; q.x -= sin(u_time * .3 + f) * side * .4 + u_tilt.x * side * .8;
                    vec2 id = floor(q / side); vec2 r = hash2(id + f * 13.);
                    if (hash(id + f * 5.) > u_amount * .62) continue;
                    vec2 d = q - (id + .5 + (r - .5) * .35) * side;
                    d.x += sin(u_time * (.8 + r.x) + r.y * TAU) * side * .1;
                    d = spin(sin(u_time * (.7 + r.y) + r.x * TAU) * .9 + r.x * TAU) * d;
                    // It turns over as it falls.
                    float flat_ = .45 + .55 * abs(cos(u_time * (.6 + r.x * .7) + r.y * 9.)); d.x /= flat_;
                    float size = side * mix(.12, .2, r.y);
                    d /= size;
                    float w = .52 * (1. - d.y * d.y) * (1. + d.y * .25), s = abs(d.x) - w;
                    float in_ = smoothstep(.03, -.03, s) * step(abs(d.y), 1.);
                    float vein = smoothstep(.05, .0, abs(d.x)) + smoothstep(.05, 0., abs(fract((d.y + abs(d.x) * .8) * 3.) - .5) - .44) * .4;
                    vec3 hue = mix(u_hue[int(r.x * 2.99)], vec3(.38, .78, .34), .55) * (.62 + .38 * flat_);
                    c = mix(c, hue - vein * .12, in_ * mix(.72, .94, f / 2.));
                  }
                  return c;
                }""";
            case "stars" -> """
                vec3 fx(vec2 p) {
                  vec3 c = pic(p + rings(p));
                  for (int l = 0; l < 3; l++) {
                    float f = float(l), side = u_size.x / mix(16., 7., f / 2.);
                    vec2 q = p + u_tilt * u_size.x * .05 * (f + 1.) - vec2(u_time * side * .02 * (f + 1.), 0.), id = floor(q / side), r = hash2(id + f * 9.);
                    if (r.x > u_amount * .7) continue;
                    vec2 d = q - (id + .2 + .6 * hash2(id + 4.)) * side;
                    float tw = .55 + .45 * sin(u_time * (1. + r.y * 3.) + r.x * 40.) + u_loud.y * .8, s = u_size.x * mix(.0013, .0032, r.y);
                    float x = length(d) / s;
                    c += mix(vec3(1), u_hue[int(r.y * 2.99)], .4) * tw * (exp(-x * x) + .25 * exp(-abs(d.x) / s * .35) * exp(-abs(d.y) / s * 2.5) + .25 * exp(-abs(d.y) / s * .35) * exp(-abs(d.x) / s * 2.5));
                  }
                  // Now and then one falls.
                  float n = floor(u_time / 5.), t = fract(u_time / 5.) * 5.; vec2 a = hash2(vec2(n, 2.)) * u_size * vec2(1., .45), way = normalize(vec2(1., .45 + hash(vec2(n, 6.)) * .3)) * (hash(vec2(n, 7.)) > .5 ? 1. : -1.); way.y = abs(way.y);
                  vec2 d = p - a - way * t * u_size.x * 1.1; float al = dot(d, -way), ac = length(d + way * al);
                  c += step(0., al) * exp(-al / (u_size.x * .1)) * exp(-ac * ac / (u_size.x * .0024 * u_size.x * .0024)) * smoothstep(1.2, .3, t);
                  return c;
                }""";
            // Slow breathing, for those who want next to nothing.
            case "sway" -> """
                vec3 fx(vec2 p) {
                  vec2 m = u_size * .5, q = (p - m) * (1. - .02 * u_amount * (1. + sin(u_time * .35)) - .03 * u_loud.x) + m;
                  q += vec2(sin(u_time * .23), cos(u_time * .19)) * u_size.x * .012 * u_amount;
                  return pic(q + rings(p));
                }""";
            default -> "vec3 fx(vec2 p) { return pic(p + rings(p)); }";
        };
        return head + COMMON + body + "\nvoid main() { vec2 p = vec2(gl_FragCoord.x, u_size.y - gl_FragCoord.y); vec3 c = fx(p); if (u_gain > 1.01) c = clamp(mix(pic(p), c, u_gain), 0., 1.); frag = vec4(c + (hash(p) - .5) / 255., 1.); }\n";
    }

    private Effects() {}
}
