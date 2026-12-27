#version 460
#extension GL_KHR_shader_subgroup_basic : require
#extension GL_KHR_shader_subgroup_vote : require
#extension GL_KHR_shader_subgroup_ballot : require
#extension GL_KHR_shader_subgroup_arithmetic : require
#extension GL_KHR_shader_subgroup_shuffle : require
#extension GL_KHR_shader_subgroup_shuffle_relative : require
#extension GL_KHR_shader_subgroup_clustered : require
#extension GL_KHR_shader_subgroup_quad : require
// The rules of subgroups, one bit each, that hold whatever invocations share one. Every
// stage adds itself to a count and its bits to an AND. STAGE says which stage this is.
layout(set = 0, binding = 0) buffer Result { uint r[]; };

uint bits;
int at;
void rule(bool ok) { bits |= ok ? 1u << at : 0u; ++at; }

void rules(uint seed)
{
    const uint id = gl_SubgroupInvocationID, size = gl_SubgroupSize;
    const uvec4 here = subgroupBallot(true);
    const uint n = subgroupBallotBitCount(here), low = subgroupBallotFindLSB(here), high = subgroupBallotFindMSB(here);
    const float x = float(seed % 97u) + 0.5;
    const vec4 v = vec4(x, -x, x * 2.0, 1.0);
    bits = 0u, at = 0;
    rule(size == 32u && id < size);
    rule(subgroupBallotBitExtract(here, id) && subgroupInverseBallot(here) && !subgroupInverseBallot(uvec4(0)));
    rule(here.yzw == uvec3(0) && n >= 1u && n <= size);
    rule(low <= id && id <= high && high < size);
    rule(subgroupElect() == (id == low) && subgroupBroadcastFirst(id) == low);
    rule(subgroupAdd(1u) == n);
    rule(subgroupMin(id) == low && subgroupMax(id) == high);
    rule(subgroupExclusiveAdd(1u) == subgroupBallotExclusiveBitCount(here) && subgroupInclusiveAdd(1u) == subgroupBallotInclusiveBitCount(here));
    rule(subgroupInclusiveAdd(id) == subgroupExclusiveAdd(id) + id);
    // The first gets the value that changes nothing
    rule(id != low || (subgroupExclusiveAdd(7u) == 0u && subgroupExclusiveMul(7u) == 1u && subgroupExclusiveAnd(7u) == ~0u && subgroupExclusiveOr(7u) == 0u));
    rule(id != low || (subgroupExclusiveMin(7) == 0x7fffffff && subgroupExclusiveMax(7) == 0x80000000 && subgroupExclusiveMin(7u) == ~0u && subgroupExclusiveMax(7u) == 0u));
    rule(id != low || (isinf(subgroupExclusiveMin(x)) && isinf(subgroupExclusiveMax(x)) && subgroupExclusiveAdd(v) == vec4(0)));
    rule(id != low || (subgroupExclusiveAnd(false) && !subgroupExclusiveOr(true) && !subgroupExclusiveXor(true)));
    rule(subgroupInclusiveMin(v) == min(v, subgroupExclusiveMin(v)) && subgroupInclusiveMax(v) == max(v, subgroupExclusiveMax(v)));
    rule(subgroupMin(x) <= x && subgroupMax(x) >= x && all(greaterThanEqual(subgroupMax(v), v)));
    rule(subgroupAll(true) && !subgroupAny(false) && subgroupAny(id == low) && subgroupAll(id <= high));
    rule(subgroupAllEqual(5u) && subgroupAllEqual(vec2(1.0, 2.0)) && subgroupAllEqual(id) == (n == 1u) && subgroupAllEqual(true));
    rule(subgroupShuffle(v, id) == v && subgroupShuffleXor(seed, 0u) == seed && subgroupShuffleUp(seed, 0u) == seed && subgroupShuffleDown(seed, 0u) == seed);
    rule(subgroupShuffle(id, low) == low && subgroupBroadcast(id + 3u, gl_SubgroupSize - 32u) >= 3u);
    const uvec4 eq = gl_SubgroupEqMask, ge = gl_SubgroupGeMask, gt = gl_SubgroupGtMask, le = gl_SubgroupLeMask, lt = gl_SubgroupLtMask;
    rule(eq == uvec4(1u << id, 0, 0, 0) && lt.x == (1u << id) - 1u && le.x == (lt.x | eq.x));
    rule(ge.x == ~lt.x && gt.x == ~le.x && ge.yzw == uvec3(0) && gt.yzw == uvec3(0) && le.yzw == uvec3(0) && lt.yzw == uvec3(0));
    const uint four = subgroupClusteredAdd(1u, 4u);
    rule(four >= 1u && four <= 4u && four <= n && subgroupClusteredAdd(1u, 32u) == n && subgroupClusteredMax(id, 4u) >= id);
    rule(subgroupBallot(false) == uvec4(0) && subgroupBallot(id == low) == uvec4(1u << low, 0, 0, 0));
    // No rule for the results, which may name invocations that are not there
    const uint quad = subgroupQuadSwapHorizontal(seed) + subgroupQuadSwapVertical(seed) + subgroupQuadSwapDiagonal(seed) + subgroupQuadBroadcast(seed, 0u);
    subgroupBarrier();
    subgroupMemoryBarrier();
    subgroupMemoryBarrierBuffer();
    atomicOr(r[31], quad);
    atomicAdd(r[STAGE * 4], 1u);
    atomicAnd(r[STAGE * 4 + 1], bits);
    atomicMax(r[STAGE * 4 + 2], n);
    atomicAdd(r[STAGE * 4 + 3], subgroupElect() ? n : 0u);
}

#if STAGE == 0
layout(local_size_x = 64) in;
void main() { rules(gl_GlobalInvocationID.x); }
#elif STAGE == 1
layout(location = 0) out vec4 colour;
void main()
{
    rules(gl_VertexIndex * 7 + 1);
    // Right only where every vertex is a subgroup of its own, as in KosmicKrisp
    vec2 p = vec2(gl_VertexIndex & 1, gl_VertexIndex >> 1 & 1);
    gl_Position = vec4(subgroupMax(p) * 2.0 - 1.0, 0.0, 1.0);
    colour = subgroupInclusiveAdd(vec4(0.2, 0.4, 0.6, 1.0));
}
#elif STAGE == 2
layout(vertices = 4) out;
layout(location = 0) in vec4 from[];
layout(location = 0) out vec4 colour[];
void main()
{
    rules(gl_InvocationID + 11);
    gl_TessLevelOuter[0] = gl_TessLevelOuter[1] = gl_TessLevelOuter[2] = gl_TessLevelOuter[3] = 4.0;
    gl_TessLevelInner[0] = gl_TessLevelInner[1] = 4.0;
    gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
    colour[gl_InvocationID] = from[gl_InvocationID];
}
#elif STAGE == 3
layout(quads) in;
layout(location = 0) in vec4 from[];
layout(location = 0) out vec4 colour;
void main()
{
    rules(uint(gl_TessCoord.x * 64.0));
    vec4 a = mix(gl_in[0].gl_Position, gl_in[1].gl_Position, gl_TessCoord.x), b = mix(gl_in[2].gl_Position, gl_in[3].gl_Position, gl_TessCoord.x);
    gl_Position = mix(a, b, gl_TessCoord.y);
    colour = from[0];
}
#elif STAGE == 4
layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(location = 0) in vec4 from[];
layout(location = 0) out vec4 colour;
void main()
{
    rules(gl_PrimitiveIDIn + 3);
    for (int i = 0; i < 3; ++i)
    {
        gl_Position = gl_in[i].gl_Position;
        colour = from[i];
        EmitVertex();
    }
}
#else
layout(location = 0) in vec4 colour;
layout(location = 0) out vec4 result;
void main() { result = colour; }
#endif
