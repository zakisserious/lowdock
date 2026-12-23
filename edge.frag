#version 440

// The dock without glass: a rounded slab, lit from above, with a shadow. While it dances its upper edge is a wave.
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
    vec4 rim;         // the first colour of its rim, which has glow2 at the other end
    vec2 room;        // from it to the edge of the window: at the sides and above, and below
    vec2 spot;        // where the pointer is, from the middle, and how much it shines
    float margin;     // space around the slab, for its shadow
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

// Colours arrive multiplied by their alpha
vec3 pure(vec4 c)
{
    return c.rgb / max(c.a, 0.001);
}

// How much of its shadow is left at a place, as it has to be gone before the edge of the window. A shadow that is cut
// off there shows as a black line on KDE
float kept(vec2 p, vec2 halfSize, vec2 room)
{
    vec2 left = vec2(room.x - max(abs(p.x) - halfSize.x, -p.y - halfSize.y), room.y - (p.y - halfSize.y));
    float corner = max(0.0, min(abs(p.x) - halfSize.x, p.y - halfSize.y)); // two edges are near there
    return clamp((min(left.x, left.y) - corner - 2.5) / 5.0, 0.0, 1.0);
}

// Light that follows the pointer, and how much of it is here
float shone(vec2 p, float high)
{
    vec2 at = (p - vec2(spot.x, high * 0.35)) / vec2(high * 1.5, high * 1.15);
    float s = max(0.0, 1.0 - dot(at, at));
    return spot.y * s * s;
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
    vec2 halfSize = vec2(size.x - beside * 2.0, size.y - above) * 0.5 - margin;
    vec2 p = qt_TexCoord0 * size - vec2(halfSize.x + beside + margin, halfSize.y + above + margin);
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
    // Lighter towards the top, with a bright edge there: strong on a light dock, a hint on a dark one
    float pale = dot(pure(fill), vec3(0.2126, 0.7152, 0.0722));
    float level = clamp(p.y / halfSize.y, -1.0, 1.0);
    vec3 body = clamp(pure(fill) + mix(vec3(0.045), vec3(-0.035), level * 0.5 + 0.5) * mix(1.0, 0.8, pale), 0.0, 1.0);
    vec3 edged = mix(pure(rim), pure(glow2), smoothstep(-0.9, 0.9, p.x / halfSize.x));
    body = mix(body, edged, 0.09 * (1.0 - 0.6 * level)); // a hint of the theme's colours, more at the top
    vec4 colour = vec4(body * fill.a, fill.a) * inside;
    colour = colour * (1.0 - line.a * border) + vec4(line.rgb, line.a) * border;
    // Its rim goes from one colour of the theme to the other
    float ring = border * rim.a * (0.55 - 0.25 * level);
    colour = colour * (1.0 - ring) + vec4(edged, 1.0) * ring;
    float lamp = shone(flat_, halfSize.y) * inside;
    colour = colour * (1.0 - lamp * 0.2) + vec4(edged, 1.0) * lamp * 0.2;
    colour = colour * (1.0 - lamp * border) + vec4(edged, 1.0) * lamp * border;
    float shine = inside * smoothstep(-2.6, -1.6, d) * smoothstep(-0.6, -1.4, d) * mix(up * (1.0 - wet), 0.6, wet) * mix(0.14, 0.75, pale) * fill.a;
    colour = colour * (1.0 - shine) + vec4(shine);
    float far = clamp(1.0 - max(d, 0.0) / max(margin, 1.0), 0.0, 1.0);
    colour.a += 0.26 * far * far * far * (1.0 - inside) * fill.a * (0.75 + 0.25 * level) * kept(flat_, halfSize, room);

    // Light at the crest, fading into the dock and a little way out of it
    float crest = glow.a * up * (1.0 - wet) * (0.35 + 0.65 * clamp(high / max(peak, 1.0) * 1.6, 0.0, 1.0));
    vec3 tone = mix(pure(glow), pure(glow2), smoothstep(0.1, 0.95, abs(p.x) / halfSize.x));
    float light = crest * (d < 0.0 ? 0.42 * exp(d / 7.0) + 0.5 * exp(d / 1.3) : 0.42 * exp(-d / 3.0) * smoothstep(9.0, 4.0, d));
    colour = colour * (1.0 - light) + vec4(tone, 1.0) * light;
    fragColor = colour * qt_Opacity;
}
