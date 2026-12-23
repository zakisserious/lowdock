#version 440

// Liquid glass: a rounded slab over a picture of the screen. The rim bends what is behind it like a
// lens, splits the colours slightly and catches the light; the middle is softly blurred and tinted.
// Rebuild glass.frag.qsb after editing:
//   /usr/lib/qt6/bin/qsb --glsl "100 es,120,150,300 es" --hlsl 50 --msl 12 -o glass.frag.qsb glass.frag

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float radius;
    float bezel;      // width of the curved rim
    float bend;       // how far the rim displaces the picture
    float blur;
    float tintAmount;
    float margin;     // space around the slab, for its shadow
    vec2 size;        // of the item, margin included
    vec2 origin;      // where the item's top left corner is on the picture
    vec2 axisX;       // which way the item's own x and y run on the picture; the dock may be turned on
    vec2 axisY;       // its side, with names and menus turned back upright
    vec2 area;        // the picture's size
    vec4 tint;
    float above;      // more room over the slab, for the wave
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
};

layout(binding = 1) uniform sampler2D backdrop;

vec3 behind(vec2 at, float spread)
{
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 18; i++) {
        float r = sqrt((float(i) + 0.5) / 18.0) * spread;
        float a = float(i) * 2.39996;
        sum += texture(backdrop, clamp((at + r * vec2(cos(a), sin(a))) / area, 0.001, 0.999), 1.6).rgb;
    }
    return sum / 18.0;
}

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
    vec2 p = qt_TexCoord0 * size - vec2(size.x, size.y + above) * 0.5;
    vec2 flat_ = p;
    float r = min(radius, min(halfSize.x, halfSize.y));

    // The upper half is stretched to reach the wave
    float along = (p.x / halfSize.x + 1.0) * 8.5;
    vec2 wave = part(waves[0], along - vec4(1.0, 2.0, 3.0, 4.0)) + part(waves[1], along - vec4(5.0, 6.0, 7.0, 8.0))
        + part(waves[2], along - vec4(9.0, 10.0, 11.0, 12.0)) + part(waves[3], along - vec4(13.0, 14.0, 15.0, 16.0));
    float high = wave.x;
    float steep = wave.y * 17.0 / (2.0 * halfSize.x);
    float squeeze = p.y < 0.0 ? halfSize.y / (halfSize.y + high) : 1.0;
    p.y *= squeeze;

    vec2 q = abs(p) - halfSize + r;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r; // below 0 inside
    vec2 n = q.x > 0.0 && q.y > 0.0 ? normalize(q) : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    float up = p.y < 0.0 ? n.y : 0.0;
    d /= mix(1.0, squeeze * sqrt(1.0 + steep * steep), up); // pixels again
    n *= vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    n = normalize(n - vec2(steep * up, 0.0));
    float wet = 0.0;
    if (goo > 0.0) {
        vec2 m;
        vec3 both = pour(d, flat_, m);
        d = both.x;
        wet = both.y;
        n = normalize(mix(n, m, wet) + vec2(0.0, 1e-4));
    }

    // Profile of the curved rim: 0 where it meets the flat middle, 1 at the very edge
    float t = clamp(1.0 + d / bezel, 0.0, 1.0);
    float slope = 1.0 - sqrt(max(0.0, 1.0 - t * t));
    vec2 local = qt_TexCoord0 * size;
    vec2 at = origin + axisX * local.x + axisY * local.y;
    n = axisX * n.x + axisY * n.y; // from here on, directions are the screen's
    vec2 shift = -n * slope * bend;
    float spread = mix(blur, blur * 0.35, t);

    // Not worth a branch: skipping the flat middle leaves seams, as mipmaps need smooth coordinates
    vec3 colour = vec3(behind(at + shift * 0.86, spread).r, behind(at + shift, spread).g, behind(at + shift * 1.14, spread).b);

    float grey = dot(colour, vec3(0.2126, 0.7152, 0.0722));
    colour = mix(vec3(grey), colour, 1.35);
    colour = mix(colour, tint.rgb, mix(tintAmount, max(tintAmount, 0.62), wet) * mix(1.0, 0.55, t));

    // Light from the upper left, and its reflection on the far side
    float facing = dot(n, normalize(vec2(-0.45, -0.9)));
    float lip = smoothstep(-2.2, -0.9, d);
    colour += lip * (0.10 + 0.55 * pow(max(facing, 0.0), 1.5) + 0.28 * pow(max(-facing, 0.0), 2.0));
    colour += t * t * t * 0.07;
    colour += 0.05 * smoothstep(0.1, -1.0, p.y / halfSize.y);

    float crest = glow.a * up * (1.0 - wet) * (0.35 + 0.65 * clamp(high / max(peak, 1.0) * 1.6, 0.0, 1.0));
    vec3 light = mix(pure(glow), pure(glow2), smoothstep(0.1, 0.95, abs(p.x) / halfSize.x));
    colour = mix(colour, light, crest * (0.38 * exp(min(d, 0.0) / 8.0) + 0.4 * exp(min(d, 0.0) / 1.3)));

    float inside = smoothstep(0.6, -0.6, d);
    vec3 edged = mix(pure(rim), pure(glow2), smoothstep(-0.9, 0.9, p.x / halfSize.x));
    float lamp = shone(flat_, halfSize.y);
    colour = mix(colour, edged, min(1.0, rim.a * 0.35 * smoothstep(-2.6, -1.0, d) + lamp * (0.16 + 0.6 * smoothstep(-2.6, -1.0, d))));
    float far = max(d - 1.0, 0.0) / max(margin, 1.0);
    float shadow = 0.30 * pow(max(0.0, 1.0 - far), 3.0) * (1.0 - inside) * kept(flat_, halfSize, room);
    float halo = crest * (1.0 - inside) * 0.42 * exp(-max(d, 0.0) / 3.0);
    fragColor = vec4(clamp(colour, 0.0, 1.0) * inside + light * halo, inside + max(shadow, halo)) * qt_Opacity;
}
