// D3D9: SM2 and SM3 pairs.
float4x4 transform : register(c0);
float4 tint : register(c0);
sampler2D tex : register(s0);

struct vs_out
{
    float4 position : POSITION;
    float4 color : COLOR0;
    float2 uv : TEXCOORD0;
};

vs_out vs_main(float4 position : POSITION, float4 color : COLOR0, float2 uv : TEXCOORD0)
{
    vs_out o;
    o.position = mul(position, transform);
    o.color = color;
    o.uv = uv;
    return o;
}

float4 ps_color(float4 color : COLOR0) : COLOR0
{
    return color * tint;
}

float4 ps_texture(float4 color : COLOR0, float2 uv : TEXCOORD0) : COLOR0
{
    return tex2D(tex, uv) * tint;
}

// SM3 only: a loop with a gradient-free fetch and a branch on an interpolant.
float4 ps_loop(float4 color : COLOR0, float2 uv : TEXCOORD0) : COLOR0
{
    float4 sum = 0;
    for (int i = 0; i < 4; ++i)
        sum += tex2Dlod(tex, float4(uv.x, 0.125 + 0.25 * i, 0, 0));
    if (uv.x > 0.5)
        return sum * 0.25;
    return float4(uv.x, 1, 0, 1);
}
