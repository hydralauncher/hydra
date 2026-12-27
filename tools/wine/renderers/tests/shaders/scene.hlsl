// The speed scenes, for D3D11 and D3D12. Every picture can be worked out
// exactly, so that a renderer is not fast by drawing something else.
//
// The number 1234.5678 is a mark: the program puts another number in its place,
// which makes a shader no cache has seen before.
cbuffer per_draw : register(b0)
{
    float4 rect; // left, top, width, height in clip space
    float4 color;
    float4 zero; // 0, which the compilers cannot know
};
Texture2D picture : register(t0);
SamplerState point_sampler : register(s0);

struct varyings
{
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

varyings vs_main(float2 corner : POSITION)
{
    varyings o;
    o.position = float4(rect.x + corner.x * rect.z, rect.y - corner.y * rect.w, 0.5, 1);
    o.uv = corner;
    return o;
}

float4 ps_plain(varyings i) : SV_Target { return color * picture.Sample(point_sampler, i.uv); }

// Work for the shader compilers, of four shapes. It ends up multiplied by zero.
float4 finish(float4 work, float2 uv) { return color * picture.Sample(point_sampler, uv) + frac(work * 1234.5678) * zero; }

float4 ps_noise(varyings i) : SV_Target
{
    float4 sum = 0;
    float2 p = i.uv * 57.3;
    for (int n = 0; n < 6; ++n)
    {
        float2 cell = floor(p), f = frac(p);
        f = f * f * (3 - 2 * f);
        float4 h = frac(sin(float4(cell.x, cell.x + 1, cell.x, cell.x + 1) * 12.9898 + float4(cell.yy, cell.yy + 1) * 78.233) * 43758.5453);
        sum += lerp(lerp(h.x, h.y, f.x), lerp(h.z, h.w, f.x), f.y) * exp2(-n);
        p = p * 2.02 + sum.xy;
    }
    return finish(sum, i.uv);
}

float4 ps_light(varyings i) : SV_Target
{
    float3 normal = normalize(float3(i.uv * 2 - 1, 1.5)), view = normalize(float3(i.uv, 2)), sum = 0;
    for (int n = 0; n < 8; ++n)
    {
        float3 light = normalize(float3(sin(n * 1.7), cos(n * 2.4), 1.2));
        float3 h = normalize(light + view);
        float nl = saturate(dot(normal, light)), nh = saturate(dot(normal, h)), vh = saturate(dot(view, h)), nv = saturate(dot(normal, view)) + 0.001;
        float r = 0.1 + 0.1 * n, a = r * r, d = nh * nh * (a * a - 1) + 1, k = (r + 1) * (r + 1) / 8;
        float g = nl / (nl * (1 - k) + k) * nv / (nv * (1 - k) + k);
        float3 f = 0.04 + 0.96 * pow(1 - vh, 5);
        sum += (a * a / (3.14159 * d * d + 0.0001) * g * f / (4 * nl * nv + 0.001) + 0.3) * nl;
    }
    return finish(float4(sum / (1 + sum), 1), i.uv);
}

float4 ps_blur(varyings i) : SV_Target
{
    float4 sum = 0;
    float total = 0;
    for (int y = -2; y <= 2; ++y)
        for (int x = -2; x <= 2; ++x)
        {
            float w = exp(-(x * x + y * y) / 4.0);
            sum += picture.Sample(point_sampler, i.uv + float2(x, y) / 512) * w;
            total += w;
        }
    return finish(sum / total, i.uv);
}

float4 ps_branches(varyings i) : SV_Target
{
    float3 p = float3(i.uv * 4 - 2, 3);
    float4 sum = 0;
    [loop] for (int n = 0; n < 24; ++n)
    {
        float d = length(p) - 1;
        if (d < 0.01) { sum.x += 0.1; p.x += 0.5; }
        else if (d < 0.5) { sum.y += d; p = p.yzx * 1.1; }
        else if (d > 1000) { sum.z += 0.01; p *= 0.25; }
        else { sum.w += sin(p.x) * cos(p.y); p -= normalize(p) * d * 0.5; }
        if (sum.w > 20) break;
    }
    return finish(sum, i.uv);
}

cbuffer rounds : register(b0) { uint round_count; };
RWStructuredBuffer<uint> values : register(u0);

[numthreads(64, 1, 1)]
void cs_mix(uint3 id : SV_DispatchThreadID)
{
    uint v = values[id.x];
    for (uint n = 0; n < round_count; ++n)
    {
        v ^= v << 13;
        v ^= v >> 17;
        v ^= v << 5;
        v = v * 2654435761u + n;
    }
    values[id.x] = v;
}
