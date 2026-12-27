// SM6. A Gather without an offset has it undefined in DXIL from Mesa's compiler,
// which Godot uses. DXC writes 0 there, so here a variable that is never set makes it.
// No other Gather here: one with an offset keeps Metal's compiler from crashing.
Texture2D<float> image : register(t0);
SamplerState nearest : register(s0);
RWStructuredBuffer<float4> output : register(u0);

[numthreads(1, 1, 1)]
void cs_main()
{
    int2 none;
    output[0] = image.Gather(nearest, 0.5, none);
    float one = image[uint2(1, 0)];
    output[1] = float4(sin(one), cos(one), tan(one), 0);
}
