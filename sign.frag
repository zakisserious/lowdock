#version 440

// One of the desktop's plain icons, all in one colour: only its shape is taken from the picture.
// Rebuild sign.frag.qsb after editing:
//   /usr/lib/qt6/bin/qsb --glsl "100 es,120,150,300 es" --hlsl 50 --msl 12 -o sign.frag.qsb sign.frag

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec4 ink;
};

layout(binding = 1) uniform sampler2D source;

void main()
{
    fragColor = ink * texture(source, qt_TexCoord0).a * qt_Opacity;
}
