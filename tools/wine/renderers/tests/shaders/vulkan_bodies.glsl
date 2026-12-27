#version 460
// Every kind of sample that the emulation of samplers can touch, through plain samplers only. All of
// them run in each draw, and the draw picks four to write.
layout(push_constant) uniform Push { uint first; uint which; };
layout(set = 0, binding = 0) uniform texture2D flat_picture;
layout(set = 0, binding = 1) uniform texture2DArray layers;
layout(set = 0, binding = 2) uniform textureCube cube;
layout(set = 0, binding = 3) uniform texture3D block;
layout(set = 0, binding = 4) uniform texture2D depth_picture;
layout(set = 0, binding = 5) uniform sampler samplers[6];
layout(set = 0, binding = 6) uniform samplerShadow compare;
#if STAGE == 0
layout(location = 0) out vec3 at;
void main() {
    gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1);
    at = vec3(gl_Position.xy * vec2(1.7, 2.9), gl_Position.x * 0.6 - gl_Position.y);
}
#else
#if STAGE == 1
layout(location = 0) in vec3 at;
layout(location = 0) out vec4 colors[4];
#else
// No implicit levels in compute shaders: those samples take a level or gradients
layout(local_size_x = 8, local_size_y = 8) in;
layout(set = 0, binding = 7) buffer Results { vec4 results[]; };
vec4 colors[4];
#define texture(s, p) textureLod(s, p, 0.6)
#define BIASED(s, p, b) textureLod(s, p, b)
#define OFFSET(s, p, o) textureLodOffset(s, p, 0.6, o)
#endif
#ifndef BIASED
#define BIASED(s, p, b) texture(s, p, b)
#define OFFSET(s, p, o) textureOffset(s, p, o)
#endif
void main() {
#if STAGE == 2
    vec2 position = (vec2(gl_GlobalInvocationID.xy) + 0.5) / 128 - 1;
    vec3 at = vec3(position * vec2(1.7, 2.9), position.x * 0.6 - position.y);
#endif
    vec4 r[20];
    vec2 uv = at.xy + sin(at.yx * 3) * 0.2;
    r[0] = texture(sampler2D(flat_picture, samplers[0]), uv);
    r[1] = texture(sampler2D(flat_picture, samplers[which]), uv);
    r[2] = BIASED(sampler2D(flat_picture, samplers[which]), uv, 0.75);
    r[3] = textureLod(sampler2D(flat_picture, samplers[which]), uv, 1.3);
    r[4] = textureGrad(sampler2D(flat_picture, samplers[which]), uv, vec2(0.02, 0.01), vec2(0.005, 0.07));
    r[5] = OFFSET(sampler2D(flat_picture, samplers[which]), uv, ivec2(3, -2));
    r[6] = textureGather(sampler2D(flat_picture, samplers[which]), uv, 1);
    r[7] = texture(sampler2DArray(layers, samplers[which]), vec3(uv, at.z * 2));
    r[8] = textureLod(sampler2DArray(layers, samplers[which]), vec3(uv, 1), 0.5);
    r[9] = texture(samplerCube(cube, samplers[which]), at);
    r[10] = textureLod(samplerCube(cube, samplers[which]), at.zxy, 1.5);
    r[11] = textureGrad(samplerCube(cube, samplers[which]), at, vec3(0.03, 0, 0.01), vec3(0, 0.05, 0.02));
    r[12] = texture(sampler3D(block, samplers[which]), at);
    r[13] = textureLod(sampler3D(block, samplers[which]), at, 0.25);
    r[14] = vec4(texture(sampler2DShadow(depth_picture, compare), vec3(uv, 0.5)));
    r[15] = vec4(textureLod(sampler2DShadow(depth_picture, compare), vec3(uv, 0.4), 1.0));
    r[16] = textureGather(sampler2DShadow(depth_picture, compare), uv, 0.6);
    // One whose place comes from another, and one in a branch
    r[17] = texture(sampler2D(flat_picture, samplers[which]), r[1].xy + r[7].zw);
    r[18] = r[0].x > 0.5 ? textureLod(sampler2D(flat_picture, samplers[which]), r[12].xy, 0) : r[3];
    r[19] = texture(sampler2D(depth_picture, samplers[which]), uv);
    for (uint i = 0; i < 4; ++i) colors[i] = r[first + i];
#if STAGE == 2
    for (uint i = 0; i < 4; ++i) results[(i * 256 + gl_GlobalInvocationID.y) * 256 + gl_GlobalInvocationID.x] = colors[i];
#endif
}
#endif
