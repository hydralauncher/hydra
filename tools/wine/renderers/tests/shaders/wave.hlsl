// SM6: wave operations, whose totals do not depend on the wave size, and 64-bit integers.
RWStructuredBuffer<uint> output : register(u0);

[numthreads(64, 1, 1)]
void cs_main(uint index : SV_GroupIndex)
{
    uint old;
    // Before the branch, in which one lane alone is active.
    uint lanes = WaveActiveCountBits(true);
    uint sum = WaveActiveSum(index);
    if (WaveIsFirstLane())
    {
        InterlockedAdd(output[0], lanes, old);
        InterlockedAdd(output[1], sum, old);
    }
    uint64_t wide = (uint64_t)(index + 1) * 0x100000001ull;
    InterlockedAdd(output[2], (uint)(wide >> 32), old);
    InterlockedMax(output[3], WaveGetLaneCount(), old);
}
