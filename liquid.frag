#version 440

// The player as a drop that comes out of the dock, and the neck between them, as one liquid with it. It is laid over
// the dock, which is drawn without it, and covers no more of that than what changes. Lit as in edge.frag, or glass as
// in glass.frag.
// Rebuild liquid.frag.qsb after editing:
//   /usr/lib/qt6/bin/qsb --glsl "100 es,120,150,300 es" --hlsl 50 --msl 12 -o liquid.frag.qsb liquid.frag

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float radius;     // of the dock's corners
    float round_;     // and of the drop's
    float goo;        // how much they pull at each other
    vec2 size;        // of the item. All places below are from its corner
    vec4 slab;        // the dock: its middle, and half its size
    vec4 drop;        // and the drop
    mat4 waves;       // how high the dock's upper edge is at 16 places from left to right
    mat4 neckA;       // four pieces of the neck, each from one place to another
    mat4 neckB;       // and the other four
    mat4 thick;       // how thick they are where they begin, in the first two columns, and where they end
    vec4 fill;        // the dock's colour
    vec4 into;        // the player's, and how far the drop has turned into that is `turned`
    float turned;
    float glassy;     // 1 for glass
    vec4 line;
    vec4 rim;         // the rim goes from this colour
    vec4 glow2;       // to this one
    vec2 origin;      // for glass, where the corner is on the picture, and which way x and y run there
    vec2 axisX;
    vec2 axisY;
    vec2 area_;      // how large the picture is
};

layout(binding = 1) uniform sampler2D backdrop;

// See glass.frag
vec3 behind(vec2 at, float spread)
{
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 18; i++) {
        float r = sqrt((float(i) + 0.5) / 18.0) * spread;
        float a = float(i) * 2.39996;
        sum += texture(backdrop, clamp((at + r * vec2(cos(a), sin(a))) / area_, 0.001, 0.999), 1.6).rgb;
    }
    return sum / 18.0;
}

vec2 part(vec4 high, vec4 t)
{
    vec4 a = min(abs(t), 2.0);
    vec4 near = 2.0 / 3.0 - a * a + a * a * a * 0.5;
    vec4 rest = 2.0 - a;
    vec4 inner = step(a, vec4(1.0));
    vec4 steep = mix(-0.5 * rest * rest, a * (1.5 * a - 2.0), inner) * sign(t);
    return vec2(dot(high, mix(rest * rest * rest / 6.0, near, inner)), dot(high, steep));
}

vec3 pure(vec4 c)
{
    return c.rgb / max(c.a, 0.001);
}

// How far a place is from something, and which way is out
vec3 box(vec2 p, vec2 halfSize, float r)
{
    vec2 q = abs(p) - halfSize + r;
    vec2 n = q.x > 0.0 && q.y > 0.0 ? normalize(q) : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    return vec3(length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r, n * vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0));
}

vec3 cone(vec2 p, vec4 ends, float r1, float r2)
{
    vec2 a = p - ends.xy;
    vec2 d = ends.zw - ends.xy;
    float far = length(d);
    float at = 0.0;
    if (far > 0.5) {
        vec2 way = d / far;
        float k = clamp((r2 - r1) / far, -0.95, 0.95);
        at = clamp((dot(a, way) + abs(a.x * way.y - a.y * way.x) * k / sqrt(1.0 - k * k)) / far, 0.0, 1.0);
    }
    vec2 n = a - d * at;
    float l = length(n);
    return vec3(l - mix(r1, r2, at), n / max(l, 0.0001));
}

// Two of them as one. The last is how much of it is the second
vec4 pour(vec3 a, vec3 b, float k)
{
    float h = clamp(0.5 + 0.5 * (a.x - b.x) / k, 0.0, 1.0);
    return vec4(mix(a.x, b.x, h) - k * h * (1.0 - h), normalize(mix(a.yz, b.yz, h) + vec2(0.0, 0.0001)), h);
}

// One piece more. `r` is how thick the neck is here: where it is thin the pieces mustn't melt together much, or it
// would get lumps
void add(inout vec3 neck, inout float r, vec2 p, vec4 ends, float r1, float r2)
{
    if (r1 <= 0.0)
        return;
    vec3 one = cone(p, ends, r1, r2);
    float thin = min(r1, r2);
    if (r < 0.0) {
        neck = one;
        r = thin;
        return;
    }
    float was = neck.x;
    neck = pour(neck, one, clamp(min(r, thin) * 0.9, 0.5, 14.0)).xyz;
    if (one.x <= was)
        r = thin;
}

void main()
{
    vec2 here = qt_TexCoord0 * size;

    // The dock, whose upper half is stretched to reach the wave
    vec2 p = here - slab.xy;
    float along = (p.x / slab.z + 1.0) * 8.5;
    vec2 wave = part(waves[0], along - vec4(1.0, 2.0, 3.0, 4.0)) + part(waves[1], along - vec4(5.0, 6.0, 7.0, 8.0))
        + part(waves[2], along - vec4(9.0, 10.0, 11.0, 12.0)) + part(waves[3], along - vec4(13.0, 14.0, 15.0, 16.0));
    float steep = wave.y * 17.0 / (2.0 * slab.z);
    float squeeze = p.y < 0.0 ? slab.w / (slab.w + wave.x) : 1.0;
    p.y *= squeeze;
    vec3 a = box(p, slab.zw, min(radius, min(slab.z, slab.w)));
    float up = p.y < 0.0 ? max(-a.z, 0.0) : 0.0;
    a.x /= mix(1.0, squeeze * sqrt(1.0 + steep * steep), up);
    a.yz = normalize(a.yz - vec2(steep * up, 0.0));

    // The drop and what hangs on it
    vec2 at = here - drop.xy;
    vec3 b = box(at, drop.zw, round_);
    vec3 neck = vec3(1000.0, 0.0, 1.0);
    float r = -1.0;
    add(neck, r, here, neckA[0], thick[0].x, thick[2].x);
    add(neck, r, here, neckA[1], thick[0].y, thick[2].y);
    add(neck, r, here, neckA[2], thick[0].z, thick[2].z);
    add(neck, r, here, neckA[3], thick[0].w, thick[2].w);
    add(neck, r, here, neckB[0], thick[1].x, thick[3].x);
    add(neck, r, here, neckB[1], thick[1].y, thick[3].y);
    add(neck, r, here, neckB[2], thick[1].z, thick[3].z);
    if (r >= 0.0)
        b = pour(b, neck, 16.0).xyz;

    // It doesn't come out on the other side of the dock, and under its own edge that stays as it was drawn
    b.x += max(p.y, 0.0) * 1.3;
    float own = smoothstep(-6.0, 12.0, a.x);
    float lies = smoothstep(-9.0, -0.5, a.x);
    vec4 both = pour(a, b, max(goo, 0.01));
    float d = both.x;
    float wet = both.w;
    vec2 n = both.yz;
    float look = wet * own;
    // Where it is only the dock, that is there already
    lies *= smoothstep(0.0, 0.04, wet);

    vec3 body;
    float solid;
    float inside;
    if (glassy > 0.5) {
        inside = smoothstep(0.6, -0.6, d);
        float t = clamp(1.0 + d / 18.0, 0.0, 1.0);
        float slope = 1.0 - sqrt(max(0.0, 1.0 - t * t));
        vec2 on = origin + axisX * here.x + axisY * here.y;
        n = axisX * n.x + axisY * n.y; // from here on, directions are the screen's
        vec2 shift = -n * slope * 34.0;
        float spread = mix(7.0, 2.45, t);
        body = vec3(behind(on + shift * 0.86, spread).r, behind(on + shift, spread).g, behind(on + shift * 1.14, spread).b);
        float grey = dot(body, vec3(0.2126, 0.7152, 0.0722));
        body = mix(vec3(grey), body, 1.35);
        // More of the tint on the drop, as there is small text on it
        float amount = mix(mix(fill.a, max(fill.a, 0.62), look), 0.78, look * turned);
        body = mix(body, mix(pure(fill), pure(into), look * turned), amount * mix(1.0, 0.55, t));
        float facing = dot(n, normalize(vec2(-0.45, -0.9)));
        body += smoothstep(-2.2, -0.9, d) * (0.10 + 0.55 * pow(max(facing, 0.0), 1.5) + 0.28 * pow(max(-facing, 0.0), 2.0)) + t * t * t * 0.07;
        body = mix(body, mix(pure(rim), pure(glow2), smoothstep(-0.9, 0.9, mix(p.x / slab.z, at.x / drop.z, look))), rim.a * 0.35 * smoothstep(-2.6, -1.0, d));
        solid = 1.0;
    } else {
        inside = smoothstep(0.5, -0.5, d);
        float border = smoothstep(-1.5, -0.5, d);
        vec3 tone = mix(pure(fill), pure(into), look * turned);
        solid = mix(mix(fill.a, max(fill.a, 0.9), look), 0.97, look * turned);
        float pale = dot(tone, vec3(0.2126, 0.7152, 0.0722));
        // From the foot of the drop down the neck it turns back into the top of the dock
        float foot = drop.y + drop.w;
        float top = slab.y - slab.w;
        float level = here.y > foot && top > foot ? 0.7 - 1.7 * min(1.0, (here.y - foot) / (top - foot)) : at.y / max(drop.w, 1.0) * 0.85 - 0.15;
        level = clamp(mix(p.y / slab.w, level, look), -1.0, 1.0);
        body = clamp(tone + mix(vec3(0.045), vec3(-0.035), level * 0.5 + 0.5) * mix(1.0, 0.8, pale), 0.0, 1.0);
        vec3 edged = mix(pure(rim), pure(glow2), smoothstep(-0.9, 0.9, mix(p.x / slab.z, at.x / max(drop.z, 1.0), look)));
        body = mix(body, edged, 0.09 * (1.0 - 0.6 * level));
        vec4 c = vec4(body * solid, solid);
        c = c * (1.0 - line.a * border) + vec4(line.rgb, line.a) * border;
        float ring = border * rim.a * (0.55 - 0.25 * level);
        c = c * (1.0 - ring) + vec4(edged, 1.0) * ring;
        float shine = smoothstep(-2.6, -1.6, d) * smoothstep(-0.6, -1.4, d) * max(-n.y, 0.0) * mix(0.14, 0.75, pale) * solid;
        c = c * (1.0 - shine) + vec4(shine);
        body = c.rgb / max(c.a, 0.001);
        solid = c.a;
    }
    float far = clamp(1.0 - max(d, 0.0) / 16.0, 0.0, 1.0);
    vec4 colour = vec4(clamp(body, 0.0, 1.0) * solid, solid) * inside;
    // The dock has a shadow of its own
    colour.a += 0.26 * far * far * far * (1.0 - inside) * wet;
    fragColor = colour * lies * qt_Opacity;
}
