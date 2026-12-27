#version 460
// A fragment shader with samples that the emulation of samplers can touch, and one that writes depth
// too. KIND changes the text, so that each pipeline is compiled for itself.
layout(constant_id = 0) const uint KIND = 0;
layout(set = 0, binding = 0) uniform texture2D picture;
layout(set = 0, binding = 1) uniform sampler samplers[2];
#if STAGE == 0
layout(location = 0) out vec2 at;
void main() {
    gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1);
    at = gl_Position.xy * vec2(1.7, 2.9);
}
#elif STAGE == 3
layout(local_size_x = 8, local_size_y = 8) in;
layout(set = 0, binding = 2) buffer Results { vec4 results[]; };
void main() {
    vec2 uv = (vec2(gl_GlobalInvocationID.xy) / 64 - 1) * vec2(1.7, 2.9);
    vec4 color = vec4(0);
    for (uint i = 0; i < 4 + (KIND & 31); ++i)
        color = fract(color * 1.5 + textureLod(sampler2D(picture, samplers[i & 1]), uv * (1 + i) + color.xy, i * 0.3));
    results[gl_GlobalInvocationID.y * 128 + gl_GlobalInvocationID.x] = color;
}
#else
layout(location = 0) in vec2 at;
layout(location = 0) out vec4 color;
void main() {
    vec2 uv = at + sin(at.yx * 3) * 0.2;
    color = texture(sampler2D(picture, samplers[0]), uv);
    for (uint i = 0; i < 4 + (KIND & 31); ++i)
        color = fract(color * 1.5 + textureLod(sampler2D(picture, samplers[i & 1]), uv * (1 + i) + color.xy, i * 0.3));
#if STAGE == 2
    gl_FragDepth = color.x;
#endif
}
#endif
