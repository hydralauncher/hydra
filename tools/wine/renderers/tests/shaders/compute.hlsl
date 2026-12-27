// Compute for D3D11 and D3D12. `counter` checks atomics, `group` the barrier and
// the shared memory, `image` typed stores.
StructuredBuffer<uint> input : register(t0);
RWStructuredBuffer<uint> output : register(u0);
RWStructuredBuffer<uint> counter : register(u1);
RWTexture2D<uint> image : register(u2);
groupshared uint shared_values[64];

[numthreads(64, 1, 1)]
void cs_main(uint3 id : SV_DispatchThreadID, uint index : SV_GroupIndex, uint3 group : SV_GroupID)
{
    uint old;
    shared_values[index] = input[id.x];
    GroupMemoryBarrierWithGroupSync();
    // The mirrored element of the group, which another thread wrote.
    output[id.x] = shared_values[63 - index] * 3 + (id.x ^ 0x55);
    InterlockedAdd(counter[0], id.x, old);
    InterlockedMax(counter[1], input[id.x], old);
    image[uint2(index % 8, index / 8 + group.x * 8)] = id.x * 1000;
}
