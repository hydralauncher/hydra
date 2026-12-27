#version 460
#extension GL_KHR_shader_subgroup_basic : require
#extension GL_KHR_shader_subgroup_ballot : require
#extension GL_KHR_shader_subgroup_arithmetic : require
// Marks which draws touch which square of 4 pixels, and with which depths, the way clustered
// lighting does: the fragments of a subgroup that share a square elect one that writes. The
// squares are small, so that a subgroup has several and the loop over them takes some turns. After
// the shader cluster_render of the Godot engine 4.1 (MIT). The plain way, an atomic for each
// fragment, says what is right.
layout(push_constant) uniform Push { uint draw; };
#if STAGE == 0
layout(location = 0) out float depth;
void main()
{
    // A triangle somewhere, of some size
    const uint n = draw * 2654435761u;
    const vec2 middle = vec2(n >> 4 & 255u, n >> 12 & 255u) / 128.0 - 1.0;
    const float size = 0.1 + float(n >> 20 & 255u) / 256.0, angle = float(gl_VertexIndex) * 2.0943951 + float(n & 15u);
    gl_Position = vec4(middle + size * vec2(cos(angle), sin(angle)), 0.0, 1.0);
    depth = fract(float(draw) * 0.37) + float(gl_VertexIndex) * 0.05;
}
#else
layout(location = 0) in float depth;
// For each square a bit for each of 32 draws, then the depths of each draw: once by election, once
// plainly. Last, the fragments that found no end of the loop: they would hang the GPU without a limit.
layout(set = 0, binding = 0) buffer restrict Result { uint r[]; };
const uint columns = 128u, words = 33u, half_way = columns * columns * words;
void main()
{
    const uvec2 at = uvec2(gl_FragCoord.xy) >> 2;
    const uint square = (at.x + columns * at.y) * words, bit = 1u << (draw & 31u);
    uint z = 1u << clamp(uint(depth * 32.0), 0u, 31u);
    uint index = 1u;
    if (!gl_HelperInvocation)
    {
        atomicOr(r[half_way + square], bit);
        atomicOr(r[half_way + square + 1u + (draw & 31u)], z);
        uvec4 mask;
        uint turns = 0u;
        while (true)
        {
            if (++turns > 1000u)
            {
                atomicAdd(r[2u * half_way], 1u);
                break;
            }
            const uint first = subgroupBroadcastFirst(square);
            mask = subgroupBallot(first == square);
            if (first == square)
                break;
        }
        index = subgroupBallotExclusiveBitCount(mask);
        if (index == 0u)
            atomicOr(r[square], bit);
    }
    if (!gl_HelperInvocation)
    {
        z = subgroupOr(z);
        if (index == 0u)
            atomicOr(r[square + 1u + (draw & 31u)], z);
    }
}
#endif
