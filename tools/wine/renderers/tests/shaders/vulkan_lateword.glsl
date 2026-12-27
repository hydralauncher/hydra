#version 460
// Reads a texture far outside of it, through a sampler that may be made after this was recorded: it
// has a border of its own color, which only the emulation gives. The first draw or dispatch reads
// through the other sampler, a plain one.
layout(push_constant) uniform Push { uint which; uint kind; };
layout(set = 0, binding = 0) uniform texture2D picture;
layout(set = 0, binding = 1) uniform sampler samplers[2];
#if STAGE == 0
void main() { gl_Position = vec4(gl_VertexIndex == 1 ? 3 : -1, gl_VertexIndex == 2 ? 3 : -1, 0, 1); }
#elif STAGE == 1
layout(location = 0) out vec4 color;
void main() { color = texture(sampler2D(picture, samplers[which]), vec2(-3) + gl_FragCoord.xy / 4096); }
#else
layout(local_size_x = 8, local_size_y = 8) in;
layout(set = 0, binding = 2) buffer Results { vec4 results[]; };
// With a barrier in stage 3 and with memory of the group in stage 4, the threads of a group must not
// take different bodies, so these have only one
#if STAGE == 4
shared vec4 kept[64];
#endif
void main() {
    vec4 color = textureLod(sampler2D(picture, samplers[which]), vec2(-3) + vec2(gl_GlobalInvocationID.xy) / 4096, 0);
#if STAGE == 3
    memoryBarrierBuffer();
    barrier();
#elif STAGE == 4
    kept[gl_LocalInvocationIndex] = color;
    color = kept[gl_LocalInvocationIndex];
#endif
    results[(kind * 2 + which) * 4096 + gl_GlobalInvocationID.y * 64 + gl_GlobalInvocationID.x] = color;
}
#endif
