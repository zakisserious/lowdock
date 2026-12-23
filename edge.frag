#version 440

// The dock without glass while it dances: a rounded slab with a border, whose upper edge is a wave.
// The wave is the same as in glass.frag, and as waveAt() in Dock.qml.
// Rebuild edge.frag.qsb after editing:
//   /usr/lib/qt6/bin/qsb --glsl "100 es,120,150,300 es" --hlsl 50 --msl 12 -o edge.frag.qsb edge.frag

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float radius;
    float above;      // room over the slab, for the wave
    vec2 size;        // of the item, that room included
    vec4 fill;
    vec4 line;
    mat4 waves;       // how high the upper edge is at 16 places from left to right, while the dock dances
    vec4 glow;        // light along that edge, its alpha how much
    vec4 glow2;       // its colour towards both ends
    float peak;       // the highest the wave gets
    float beside;     // more room at both ends, for a drop wider than the dock
    vec4 drop;        // a drop that comes out of the dock: its middle, from that of the dock, and half its size
    float goo;        // how much they pull at each other, or 0 without one
};

// How high the wave is and how steep, from four of its places. They are smoothed over, not passed through.
vec2 part(vec4 high, vec4 t)
{
    vec4 a = min(abs(t), 2.0);
    vec4 near = 2.0 / 3.0 - a * a + a * a * a * 0.5;
    vec4 rest = 2.0 - a;
    vec4 inner = step(a, vec4(1.0));
    vec4 steep = mix(-0.5 * rest * rest, a * (1.5 * a - 2.0), inner) * sign(t);
    return vec2(dot(high, mix(rest * rest * rest / 6.0, near, inner)), dot(high, steep));
}

// The dock and a drop beside it as one liquid. How far from both, and how much of that is the drop.
vec3 pour(float d, vec2 p, out vec2 n)
{
    vec2 at = p - drop.xy;
    float r = min(24.0, min(drop.z, drop.w));
    vec2 q = abs(at) - drop.zw + r;
    float e = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    n = q.x > 0.0 && q.y > 0.0 ? normalize(q) : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    n *= vec2(at.x < 0.0 ? -1.0 : 1.0, at.y < 0.0 ? -1.0 : 1.0);
    float h = clamp(0.5 + 0.5 * (d - e) / goo, 0.0, 1.0);
    return vec3(mix(d, e, h) - goo * h * (1.0 - h), h, e);
}

void main()
{
    vec2 halfSize = vec2(size.x - beside * 2.0, size.y - above) * 0.5;
    vec2 p = qt_TexCoord0 * size - vec2(halfSize.x + beside, halfSize.y + above);
    vec2 flat_ = p;

    // The upper half is stretched to reach the wave
    float along = (p.x / halfSize.x + 1.0) * 8.5;
    vec2 wave = part(waves[0], along - vec4(1.0, 2.0, 3.0, 4.0)) + part(waves[1], along - vec4(5.0, 6.0, 7.0, 8.0))
        + part(waves[2], along - vec4(9.0, 10.0, 11.0, 12.0)) + part(waves[3], along - vec4(13.0, 14.0, 15.0, 16.0));
    float high = wave.x;
    float steep = wave.y * 17.0 / (2.0 * halfSize.x);
    float squeeze = p.y < 0.0 ? halfSize.y / (halfSize.y + high) : 1.0;
    p.y *= squeeze;

    vec2 q = abs(p) - halfSize + radius;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius; // below 0 inside
    float up = p.y >= 0.0 ? 0.0 : q.x > 0.0 && q.y > 0.0 ? normalize(q).y : q.x > q.y ? 0.0 : 1.0;
    d /= mix(1.0, squeeze * sqrt(1.0 + steep * steep), up); // pixels again, for an even border
    float wet = 0.0;
    if (goo > 0.0) {
        vec2 m;
        vec3 both = pour(d, flat_, m);
        d = both.x;
        wet = both.y;
    }

    float inside = smoothstep(0.5, -0.5, d);
    float border = inside * smoothstep(-1.5, -0.5, d);
    vec4 colour = vec4(fill.rgb * fill.a, fill.a) * inside;
    colour = colour * (1.0 - line.a * border) + vec4(line.rgb * line.a, line.a) * border;

    // Light at the crest, fading into the dock and a little way out of it
    float crest = glow.a * up * (1.0 - wet) * (0.35 + 0.65 * clamp(high / max(peak, 1.0) * 1.6, 0.0, 1.0));
    vec3 tone = mix(glow.rgb, glow2.rgb, smoothstep(0.1, 0.95, abs(p.x) / halfSize.x));
    float light = crest * (d < 0.0 ? 0.42 * exp(d / 7.0) + 0.5 * exp(d / 1.3) : 0.42 * exp(-d / 3.0) * smoothstep(9.0, 4.0, d));
    colour = colour * (1.0 - light) + vec4(tone, 1.0) * light;
    fragColor = colour * qt_Opacity;
}
