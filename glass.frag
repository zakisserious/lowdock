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

void main()
{
    vec2 p = qt_TexCoord0 * size - size * 0.5;
    vec2 halfSize = size * 0.5 - margin;
    float r = min(radius, min(halfSize.x, halfSize.y));

    vec2 q = abs(p) - halfSize + r;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r; // below 0 inside
    vec2 n = q.x > 0.0 && q.y > 0.0 ? normalize(q) : q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    n *= vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);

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
    colour = mix(colour, tint.rgb, tintAmount * mix(1.0, 0.55, t));

    // Light from the upper left, and its reflection on the far side
    float facing = dot(n, normalize(vec2(-0.45, -0.9)));
    float rim = smoothstep(-2.2, -0.9, d);
    colour += rim * (0.10 + 0.55 * pow(max(facing, 0.0), 1.5) + 0.28 * pow(max(-facing, 0.0), 2.0));
    colour += t * t * t * 0.07;
    colour += 0.05 * smoothstep(0.1, -1.0, p.y / halfSize.y);

    float inside = smoothstep(0.6, -0.6, d);
    float far = max(d - 1.0, 0.0) / max(margin, 1.0);
    float shadow = 0.30 * pow(max(0.0, 1.0 - far), 3.0) * (1.0 - inside);
    fragColor = vec4(clamp(colour, 0.0, 1.0) * inside, inside + shadow) * qt_Opacity;
}
