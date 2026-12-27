// Samplers that take the least or the greatest of the texels around a point, for
// every kind of texture, and a border colour that is none of the usual ones.
// src/d3d11.cpp works the same out on the CPU, from the same numbers.
Texture2D<float> flat : register(t0);
Texture2DArray<float> layers : register(t1);
Texture3D<float> volume : register(t2);
TextureCube<float> cube : register(t3);
SamplerState least : register(s0);
SamplerState greatest : register(s1);
SamplerState bordered : register(s2);
RWStructuredBuffer<float> result : register(u0);

[numthreads(64, 1, 1)]
void cs_main(uint3 id : SV_DispatchThreadID)
{
    const uint i = id.x;
    // Never on the middle of a texel, in any mip level.
    const float3 at = (2 * ((i * uint3(13, 7, 29)) % 32) + 1) / 64.0;
    const float level = (i % 6) * 0.5;
    result[i] = flat.SampleLevel(least, at.xy, level);
    result[i + 64] = flat.SampleLevel(greatest, at.xy, level);
    result[i + 128] = layers.SampleLevel(least, float3(at.xy, i % 3), level);
    result[i + 192] = layers.SampleLevel(greatest, float3(at.xy, i % 3), level);
    result[i + 256] = volume.SampleLevel(least, at, level);
    result[i + 320] = volume.SampleLevel(greatest, at, level);

    const float2 st = (2 * ((i * uint2(13, 7)) % 16) + 17) / 32.0 - 1;
    const uint face = i % 6;
    float3 d = float3(1, -st.y, -st.x);
    if (face == 1) d = float3(-1, -st.y, st.x);
    if (face == 2) d = float3(st.x, 1, st.y);
    if (face == 3) d = float3(st.x, -1, -st.y);
    if (face == 4) d = float3(st.x, -st.y, 1);
    if (face == 5) d = float3(-st.x, -st.y, -1);
    result[i + 384] = cube.SampleLevel(least, d, (i / 6 % 3) * 0.5);
    result[i + 448] = cube.SampleLevel(greatest, d, (i / 6 % 3) * 0.5);

    result[i + 512] = flat.SampleLevel(bordered, at.xy * 2 - 0.5, 0);
}
