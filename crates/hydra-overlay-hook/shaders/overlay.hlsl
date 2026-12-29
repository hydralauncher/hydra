cbuffer Constants : register(b0)
{
    // 0: sRGB as is, 1: linear, 2: linear scRGB, 3: HDR10 (PQ, BT.2020)
    float encoding;
    // Overlay white: in scRGB units for 2, as a share of 10000 nits for 3
    float white;
    float2 padding;
};

Texture2D overlay : register(t0);
SamplerState linear_clamp : register(s0);

struct VertexOutput
{
    float4 position : SV_POSITION;
    float2 uv : TEXCOORD0;
};

VertexOutput vertex_main(uint id : SV_VertexID)
{
    VertexOutput output;
    float2 uv = float2((id << 1) & 2, id & 2);
    output.position = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    output.uv = uv;
    return output;
}

float3 srgb_to_linear(float3 color)
{
    return color <= 0.04045 ? color / 12.92 : pow(max((color + 0.055) / 1.055, 0.0), 2.4);
}

float3 bt709_to_bt2020(float3 color)
{
    return float3(
        dot(color, float3(0.6274, 0.3293, 0.0433)),
        dot(color, float3(0.0691, 0.9195, 0.0114)),
        dot(color, float3(0.0164, 0.0880, 0.8956)));
}

float3 linear_to_pq(float3 color)
{
    float3 powered = pow(max(color, 0.0), 0.1593017578125);
    return pow((0.8359375 + 18.8515625 * powered) / (1.0 + 18.6875 * powered), 78.84375);
}

float4 pixel_main(VertexOutput input) : SV_TARGET
{
    float4 color = overlay.Sample(linear_clamp, input.uv);
    if (encoding > 0.5)
    {
        color.rgb = srgb_to_linear(color.rgb);
    }
    if (encoding > 2.5)
    {
        color.rgb = linear_to_pq(bt709_to_bt2020(color.rgb) * white);
    }
    else if (encoding > 1.5)
    {
        color.rgb *= white;
    }
    return color;
}
