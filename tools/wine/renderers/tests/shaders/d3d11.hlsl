// D3D11: graphics stages. The compute shaders are in compute.hlsl.
cbuffer constants : register(b0)
{
    float4 tint;
    float2 offset;
    float depth;
    float pad;
};
Texture2D<float4> tex : register(t0);
SamplerState samp : register(s0);

struct vs_in
{
    float2 position : POSITION;
    float4 color : COLOR;
    float2 uv : TEXCOORD;
};
struct vs_out
{
    float4 position : SV_Position;
    float4 color : COLOR;
    float2 uv : TEXCOORD;
};

vs_out vs_main(vs_in i)
{
    vs_out o;
    o.position = float4(i.position + offset, depth, 1);
    o.color = i.color;
    o.uv = i.uv;
    return o;
}

float4 ps_color(vs_out i) : SV_Target
{
    return i.color * tint;
}

float4 ps_texture(vs_out i) : SV_Target
{
    return tex.Sample(samp, i.uv) * tint;
}

// A point becomes a quad of a quarter of the target.
[maxvertexcount(4)]
void gs_main(point vs_out input[1], inout TriangleStream<vs_out> stream)
{
    vs_out o = input[0];
    float2 c = input[0].position.xy;
    o.position = float4(c + float2(-0.5, -0.5), depth, 1);
    stream.Append(o);
    o.position = float4(c + float2(-0.5, 0.5), depth, 1);
    stream.Append(o);
    o.position = float4(c + float2(0.5, -0.5), depth, 1);
    stream.Append(o);
    o.position = float4(c + float2(0.5, 0.5), depth, 1);
    stream.Append(o);
}

struct patch_constants
{
    float edges[3] : SV_TessFactor;
    float inside : SV_InsideTessFactor;
};

patch_constants hs_constants(InputPatch<vs_out, 3> p)
{
    patch_constants o;
    o.edges[0] = o.edges[1] = o.edges[2] = 4;
    o.inside = 4;
    return o;
}

[domain("tri")]
[partitioning("integer")]
[outputtopology("triangle_cw")]
[outputcontrolpoints(3)]
[patchconstantfunc("hs_constants")]
vs_out hs_main(InputPatch<vs_out, 3> p, uint i : SV_OutputControlPointID)
{
    return p[i];
}

[domain("tri")]
vs_out ds_main(patch_constants c, float3 w : SV_DomainLocation, const OutputPatch<vs_out, 3> p)
{
    vs_out o;
    o.position = p[0].position * w.x + p[1].position * w.y + p[2].position * w.z;
    // The green of a vertex is where it lies, so that a tessellator that gives
    // wrong coordinates shows in the picture.
    o.color = p[0].color * w.x + p[1].color * w.y + p[2].color * w.z;
    o.uv = 0;
    return o;
}
