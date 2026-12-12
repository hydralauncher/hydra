cbuffer Constants : register(b0)
{
    float srgb_output;
    float3 padding;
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

float4 pixel_main(VertexOutput input) : SV_TARGET
{
    float4 color = overlay.Sample(linear_clamp, input.uv);
    if (srgb_output > 0.5)
    {
        color.rgb = srgb_to_linear(color.rgb);
    }
    return color;
}
