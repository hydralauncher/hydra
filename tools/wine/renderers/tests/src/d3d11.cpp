// D3D11: every shader stage, drawn offscreen and read back.
#include "common.h"
#include <d3d11_4.h>
#include <dxgi1_6.h>
#include "../shaders/bytecode.h"

struct vertex
{
    float x, y;
    float color[4];
    float u, v;
};
struct constants
{
    float tint[4];
    float offset[2];
    float depth, pad;
};

static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11Texture2D *target, *readback;
static ID3D11RenderTargetView *rtv;
static ID3D11DepthStencilView *dsv;
static ID3D11Buffer *cb;

static ID3D11Buffer *buffer(const void *data, UINT size, UINT bind, UINT stride = 0, D3D11_USAGE usage = D3D11_USAGE_DEFAULT)
{
    D3D11_BUFFER_DESC desc = {size, usage, bind, usage == D3D11_USAGE_STAGING ? (UINT)D3D11_CPU_ACCESS_READ : 0,
            stride ? (UINT)D3D11_RESOURCE_MISC_BUFFER_STRUCTURED : 0, stride};
    D3D11_SUBRESOURCE_DATA init = {data};
    ID3D11Buffer *b = nullptr;
    device->CreateBuffer(&desc, data ? &init : nullptr, &b);
    return b;
}

static void begin(float depth = 0.5f, float alpha = 1)
{
    const float clear[4] = {0, 0, 0.2f, 1};
    constants c = {{1, 1, 1, alpha}, {0, 0}, depth, 0};
    context->UpdateSubresource(cb, 0, nullptr, &c, 0, 0);
    context->OMSetRenderTargets(1, &rtv, dsv);
    context->OMSetDepthStencilState(nullptr, 0);
    context->ClearRenderTargetView(rtv, clear);
    context->ClearDepthStencilView(dsv, D3D11_CLEAR_DEPTH, 1, 0);
}

template <typename expect_fn>
static void end(const char *name, int tolerance, expect_fn expect)
{
    context->CopyResource(readback, target);
    D3D11_MAPPED_SUBRESOURCE map;
    if (!check_hr(name, context->Map(readback, 0, D3D11_MAP_READ, 0, &map)))
        return;
    check_picture(name, (const BYTE *)map.pData, map.RowPitch, tolerance, expect);
    context->Unmap(readback, 0);
}

static void compute()
{
    ID3D11ComputeShader *cs = nullptr;
    if (!check_hr("compute", device->CreateComputeShader(cs_5_0_main, sizeof cs_5_0_main, nullptr, &cs)))
        return;
    UINT data[compute_count], zero[compute_count] = {};
    for (UINT i = 0; i < compute_count; ++i)
        data[i] = compute_input(i);
    ID3D11Buffer *input = buffer(data, sizeof data, D3D11_BIND_SHADER_RESOURCE, 4);
    ID3D11Buffer *output = buffer(zero, sizeof zero, D3D11_BIND_UNORDERED_ACCESS, 4);
    ID3D11Buffer *counter = buffer(zero, 16, D3D11_BIND_UNORDERED_ACCESS, 4);
    D3D11_TEXTURE2D_DESC desc = {8, compute_count / 8, 1, 1, DXGI_FORMAT_R32_UINT, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS, 0, 0};
    ID3D11Texture2D *image = nullptr, *image_read = nullptr;
    device->CreateTexture2D(&desc, nullptr, &image);
    desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    device->CreateTexture2D(&desc, nullptr, &image_read);
    ID3D11ShaderResourceView *srv = nullptr;
    ID3D11UnorderedAccessView *uavs[3] = {}, *none[3] = {};
    device->CreateShaderResourceView(input, nullptr, &srv);
    device->CreateUnorderedAccessView(output, nullptr, &uavs[0]);
    device->CreateUnorderedAccessView(counter, nullptr, &uavs[1]);
    device->CreateUnorderedAccessView(image, nullptr, &uavs[2]);
    context->CSSetShader(cs, nullptr, 0);
    context->CSSetShaderResources(0, 1, &srv);
    context->CSSetUnorderedAccessViews(0, 3, uavs, nullptr);
    context->Dispatch(compute_count / 64, 1, 1);
    context->CSSetUnorderedAccessViews(0, 3, none, nullptr);
    ID3D11Buffer *output_read = buffer(nullptr, sizeof zero, 0, 0, D3D11_USAGE_STAGING);
    ID3D11Buffer *counter_read = buffer(nullptr, 16, 0, 0, D3D11_USAGE_STAGING);
    context->CopyResource(output_read, output);
    context->CopyResource(counter_read, counter);
    context->CopyResource(image_read, image);
    D3D11_MAPPED_SUBRESOURCE a, b, c;
    if (check_hr("compute", context->Map(output_read, 0, D3D11_MAP_READ, 0, &a))
            && check_hr("compute", context->Map(counter_read, 0, D3D11_MAP_READ, 0, &b))
            && check_hr("compute", context->Map(image_read, 0, D3D11_MAP_READ, 0, &c)))
        check_compute("compute", (UINT *)a.pData, (UINT *)b.pData, (BYTE *)c.pData, c.RowPitch);
}

// What shaders/filter.hlsl samples: whole numbers, which R16_FLOAT holds exactly.
static float filter_texel(int slice, int level, int x, int y)
{
    return (float)(((UINT)(slice * 64 + level * 1024 + y * 8 + x + 1) * 2654435761u >> 12) % 1000);
}

static USHORT half_of(float v)
{
    if (!v)
        return 0;
    int e = 0;
    while (v >= 2)
        v /= 2, ++e;
    return (USHORT)((e + 15) << 10 | (int)((v - 1) * 1024));
}

static int clamped(int v, int size) { return v < 0 ? 0 : v >= size ? size - 1 : v; }

// The least or greatest texel that a linear filter gives any weight.
static float reduced(bool greatest, float u, float v, float w, int slice, bool volume, float lod)
{
    float all = greatest ? -1.0f : 1e9f;
    for (int level = (int)lod; level < lod + 1; ++level)
    {
        const int size = 8 >> level;
        const int x = (int)(u * size + 0.5f) - 1, y = (int)(v * size + 0.5f) - 1, z = (int)(w * size + 0.5f) - 1;
        for (int c = 0; c < (volume ? 8 : 4); ++c)
        {
            float t = filter_texel(volume ? clamped(z + (c >> 2), size) : slice, level, clamped(x + (c & 1), size), clamped(y + (c >> 1 & 1), size));
            all = greatest == (t > all) ? t : all;
        }
    }
    return all;
}

static void filters()
{
    D3D11_FEATURE_DATA_D3D11_OPTIONS1 options = {};
    device->CheckFeatureSupport(D3D11_FEATURE_D3D11_OPTIONS1, &options, sizeof options);
    if (!options.MinMaxFiltering)
    {
        skip("filter_minmax", "the device does not offer it");
        return;
    }
    ID3D11ComputeShader *cs = nullptr;
    if (!check_hr("filter_minmax", device->CreateComputeShader(cs_5_0_filter, sizeof cs_5_0_filter, nullptr, &cs)))
        return;

    // 2D, three layers, a cube, and a volume whose slices are the layers' texels.
    static USHORT texels[8][4][64];
    D3D11_SUBRESOURCE_DATA init[8 * 4], deep[4];
    for (int slice = 0; slice < 8; ++slice)
        for (int level = 0; level < 4; ++level)
        {
            const int size = 8 >> level;
            for (int i = 0; i < size * size; ++i)
                texels[slice][level][i] = half_of(filter_texel(slice, level, i % size, i / size));
            init[slice * 4 + level] = {texels[slice][level], (UINT)size * 2, 0};
        }
    static USHORT volumes[4][512];
    for (int level = 0; level < 4; ++level)
    {
        const int size = 8 >> level;
        for (int z = 0; z < size; ++z)
            memcpy(volumes[level] + z * size * size, texels[z][level], size * size * 2);
        deep[level] = {volumes[level], (UINT)size * 2, (UINT)(size * size * 2)};
    }
    ID3D11ShaderResourceView *views[4] = {};
    const UINT slices[] = {1, 3, 0, 6};
    for (int i = 0; i < 4; ++i)
    {
        ID3D11Texture2D *t = nullptr;
        ID3D11Texture3D *v = nullptr;
        D3D11_TEXTURE2D_DESC desc = {8, 8, 4, slices[i], DXGI_FORMAT_R16_FLOAT, {1, 0}, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0,
                i == 3 ? (UINT)D3D11_RESOURCE_MISC_TEXTURECUBE : 0};
        D3D11_TEXTURE3D_DESC volume = {8, 8, 8, 4, DXGI_FORMAT_R16_FLOAT, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0, 0};
        if (!check_hr("filter_minmax", i == 2 ? device->CreateTexture3D(&volume, deep, &v) : device->CreateTexture2D(&desc, init, &t))
                || !check_hr("filter_minmax", device->CreateShaderResourceView(i == 2 ? (ID3D11Resource *)v : t, nullptr, &views[i])))
            return;
    }
    const float border = 300;
    ID3D11SamplerState *samplers[3] = {};
    const D3D11_FILTER kinds[] = {D3D11_FILTER_MINIMUM_MIN_MAG_MIP_LINEAR, D3D11_FILTER_MAXIMUM_MIN_MAG_MIP_LINEAR, D3D11_FILTER_MIN_MAG_MIP_LINEAR};
    for (int i = 0; i < 3; ++i)
    {
        const D3D11_TEXTURE_ADDRESS_MODE mode = i == 2 ? D3D11_TEXTURE_ADDRESS_BORDER : D3D11_TEXTURE_ADDRESS_CLAMP;
        const D3D11_SAMPLER_DESC desc = {kinds[i], mode, mode, mode, 0, 1, D3D11_COMPARISON_NEVER, {border, border, border, border}, 0, D3D11_FLOAT32_MAX};
        if (!check_hr("filter_minmax", device->CreateSamplerState(&desc, &samplers[i])))
            return;
    }
    const int count = 64 * 9;
    static float zero[count];
    ID3D11Buffer *output = buffer(zero, sizeof zero, D3D11_BIND_UNORDERED_ACCESS, 4), *read = buffer(nullptr, sizeof zero, 0, 0, D3D11_USAGE_STAGING);
    ID3D11UnorderedAccessView *uav = nullptr, *none = nullptr;
    device->CreateUnorderedAccessView(output, nullptr, &uav);
    context->CSSetShader(cs, nullptr, 0);
    context->CSSetShaderResources(0, 4, views);
    context->CSSetSamplers(0, 3, samplers);
    context->CSSetUnorderedAccessViews(0, 1, &uav, nullptr);
    context->Dispatch(1, 1, 1);
    context->CSSetUnorderedAccessViews(0, 1, &none, nullptr);
    context->CopyResource(read, output);
    D3D11_MAPPED_SUBRESOURCE map;
    if (!check_hr("filter_minmax", context->Map(read, 0, D3D11_MAP_READ, 0, &map)))
        return;
    const float *got = (const float *)map.pData;
    static const char *const names[] = {"filter_minmax_2d", "filter_minmax_array", "filter_minmax_3d", "filter_minmax_cube"};
    for (int kind = 0; kind < 4; ++kind)
    {
        int bad = 0, at = 0;
        float wanted = 0;
        for (int n = 0; n < 128; ++n)
        {
            const int i = n % 64;
            const float u = (2 * (i * 13 % 32) + 1) / 64.0f, v = (2 * (i * 7 % 32) + 1) / 64.0f, w = (2 * (i * 29 % 32) + 1) / 64.0f;
            const float want = kind == 3 ? reduced(n >= 64, (2 * (i * 13 % 16) + 17) / 64.0f, (2 * (i * 7 % 16) + 17) / 64.0f, 0, i % 6, false, i / 6 % 3 * 0.5f)
                    : reduced(n >= 64, u, v, w, kind == 1 ? i % 3 : 0, kind == 2, i % 6 * 0.5f);
            if (got[kind * 128 + n] != want && !bad++)
                at = n, wanted = want;
        }
        check(names[kind], !bad, "%d of 128 samples are wrong, first %d: %g, not %g", bad, at, got[kind * 128 + at], wanted);
    }
    int bad = 0, at = 0;
    double wanted = 0;
    for (int i = 0; i < 64; ++i)
    {
        // In texels, and moved so that no coordinate is negative.
        const double x = ((2 * (i * 13 % 32) + 1) / 32.0 - 0.5) * 8 + 7.5, y = ((2 * (i * 7 % 32) + 1) / 32.0 - 0.5) * 8 + 7.5;
        double want = 0;
        for (int c = 0; c < 4; ++c)
        {
            const int tx = (int)x - 8 + (c & 1), ty = (int)y - 8 + (c >> 1);
            const double fx = x - (int)x, fy = y - (int)y;
            const float t = tx < 0 || ty < 0 || tx > 7 || ty > 7 ? border : filter_texel(0, 0, tx, ty);
            want += t * (c & 1 ? fx : 1 - fx) * (c >> 1 ? fy : 1 - fy);
        }
        const double off = got[512 + i] - want;
        if ((off > 1 || off < -1) && !bad++)
            at = i, wanted = want;
    }
    check("border_color", !bad, "%d of 64 samples are wrong, first %d: %g, not %g", bad, at, got[512 + at], wanted);
}

// Games ask for their display again and again, some in every frame. Each time makes a new
// output object, whose description must be the same and should cost little.
static void outputs(IDXGIAdapter1 *adapter)
{
    const unsigned times = 300;
    DXGI_OUTPUT_DESC1 first = {}, desc = {};
    unsigned differ = 0;
    LARGE_INTEGER frequency, start, end;
    QueryPerformanceFrequency(&frequency);
    double total = 0, longest = 0;
    for (unsigned i = 0; i <= times; ++i)
    {
        QueryPerformanceCounter(&start);
        IDXGIOutput *output = nullptr;
        IDXGIOutput6 *output6 = nullptr;
        HRESULT hr = adapter->EnumOutputs(0, &output);
        if (hr == DXGI_ERROR_NOT_FOUND)
            return info("output", "none");
        if (SUCCEEDED(hr))
            hr = output->QueryInterface(__uuidof(IDXGIOutput6), (void **)&output6);
        if (SUCCEEDED(hr))
            hr = output6->GetDesc1(i ? &desc : &first);
        if (output6)
            output6->Release();
        if (output)
            output->Release();
        QueryPerformanceCounter(&end);
        if (FAILED(hr))
            return (void)check_hr("output_description", hr);
        if (!i)
            continue; // the first may read the display's profile
        const double us = (end.QuadPart - start.QuadPart) * 1e6 / frequency.QuadPart;
        total += us;
        longest = us > longest ? us : longest;
        const size_t values = offsetof(DXGI_OUTPUT_DESC1, DesktopCoordinates); // what follows the name's end is not set
        differ += wcscmp(first.DeviceName, desc.DeviceName)
                || memcmp((BYTE *)&first + values, (BYTE *)&desc + values, sizeof desc - values);
        if (!(i % 50))
            Sleep(20); // some seconds of a game, in short
    }
    info("output", "%ls, %u bits, colour space %d, red %.4f %.4f, green %.4f %.4f, blue %.4f %.4f, white %.4f %.4f, "
            "%g to %g nits, %g over the whole screen", first.DeviceName, first.BitsPerColor, first.ColorSpace,
            first.RedPrimary[0], first.RedPrimary[1], first.GreenPrimary[0], first.GreenPrimary[1], first.BluePrimary[0],
            first.BluePrimary[1], first.WhitePoint[0], first.WhitePoint[1], first.MinLuminance, first.MaxLuminance,
            first.MaxFullFrameLuminance);
    info("output_description_us", "%.1f on average, %.1f at most", total / times, longest);
    check("output_description", !differ, "%u of %u differ from the first", differ, times);
}

// A maximum latency of 0 stands for the default, 3.
static void frame_latency()
{
    IDXGIDevice1 *dxgi = nullptr;
    if (!check_hr("frame_latency", device->QueryInterface(__uuidof(IDXGIDevice1), (void **)&dxgi)))
        return;
    UINT one = 0, standard = 0;
    dxgi->SetMaximumFrameLatency(1);
    dxgi->GetMaximumFrameLatency(&one);
    dxgi->SetMaximumFrameLatency(0);
    dxgi->GetMaximumFrameLatency(&standard);
    dxgi->Release();
    check("frame_latency", one == 1 && standard == 3, "1 gives %u, and 0 gives %u, not 3", one, standard);
}

int main(int argc, char **argv)
{
    start("d3d11", argc, argv);
    IDXGIFactory1 *factory = nullptr;
    IDXGIAdapter1 *adapter = nullptr;
    if (!check_hr("create", CreateDXGIFactory1(__uuidof(IDXGIFactory1), (void **)&factory))
            || !check_hr("create", factory->EnumAdapters1(0, &adapter)))
        return finish(3);
    DXGI_ADAPTER_DESC1 id = {};
    adapter->GetDesc1(&id);
    info("adapter", "%ls (%04x:%04x, %llu MB)", id.Description, id.VendorId, id.DeviceId,
            (unsigned long long)id.DedicatedVideoMemory >> 20);

    const D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0};
    D3D_FEATURE_LEVEL level = {};
    HRESULT hr = D3D11CreateDevice(adapter, D3D_DRIVER_TYPE_UNKNOWN, nullptr, 0, levels, ARRAYSIZE(levels),
            D3D11_SDK_VERSION, &device, &level, &context);
    if (FAILED(hr))
    {
        check_hr("create", hr);
        return finish(3);
    }
    check("create", true);
    info("feature_level", "%d_%d", level >> 12, (level >> 8) & 15);
    check("feature_level_11_0", level >= D3D_FEATURE_LEVEL_11_0, "%#x", level);
    outputs(adapter);
    frame_latency();

    D3D11_TEXTURE2D_DESC desc = {target_size, target_size, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET, 0, 0};
    if (!check_hr("target", device->CreateTexture2D(&desc, nullptr, &target)))
        return finish(1);
    device->CreateRenderTargetView(target, nullptr, &rtv);
    desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    device->CreateTexture2D(&desc, nullptr, &readback);
    desc = {target_size, target_size, 1, 1, DXGI_FORMAT_D24_UNORM_S8_UINT, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_DEPTH_STENCIL, 0, 0};
    ID3D11Texture2D *depth = nullptr;
    if (check_hr("depth_format", device->CreateTexture2D(&desc, nullptr, &depth)))
        device->CreateDepthStencilView(depth, nullptr, &dsv);
    cb = buffer(nullptr, sizeof(constants), D3D11_BIND_CONSTANT_BUFFER);

    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *ps_color = nullptr, *ps_texture = nullptr;
    ID3D11GeometryShader *gs = nullptr;
    ID3D11HullShader *hs = nullptr;
    ID3D11DomainShader *ds = nullptr;
    ID3D11InputLayout *layout = nullptr;
    const D3D11_INPUT_ELEMENT_DESC elements[] = {{"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 8, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 24, D3D11_INPUT_PER_VERTEX_DATA, 0}};
    if (!check_hr("shaders", device->CreateVertexShader(vs_5_0_main, sizeof vs_5_0_main, nullptr, &vs))
            || !check_hr("shaders", device->CreatePixelShader(ps_5_0_color, sizeof ps_5_0_color, nullptr, &ps_color))
            || !check_hr("shaders", device->CreatePixelShader(ps_5_0_texture, sizeof ps_5_0_texture, nullptr, &ps_texture))
            || !check_hr("input_layout", device->CreateInputLayout(elements, 3, vs_5_0_main, sizeof vs_5_0_main, &layout)))
        return finish(1);

    const vertex vertices[] = {
            {-1, 1, {1, 0, 0, 1}, 0, 0}, {1, 1, {0, 1, 0, 1}, 1, 0}, {-1, -1, {0, 0, 1, 1}, 0, 1}, // the triangle
            {-1, 1, {1, 0, 0, 1}, 0, 0}, {1, 1, {1, 0, 0, 1}, 1, 0}, {-1, -1, {1, 0, 0, 1}, 0, 1}, {1, -1, {1, 0, 0, 1}, 1, 1}, // a red quad
            {-1, 1, {0, 1, 0, 1}, 0, 0}, {0, 1, {0, 1, 0, 1}, 1, 0}, {-1, -1, {0, 1, 0, 1}, 0, 1}, {0, -1, {0, 1, 0, 1}, 1, 1}, // the left half, green
            {0, 0, {1, 1, 0, 1}, 0, 0}, // a point
            {-1, 1, {0, 1, 0, 1}, 0, 0}, {1, 1, {0, 0, 1, 1}, 1, 0}, {-1, -1, {1, 0, 0, 1}, 0, 1}, // the triangle in other colours, for draws that do not start at 0
    };
    ID3D11Buffer *vb = buffer(vertices, sizeof vertices, D3D11_BIND_VERTEX_BUFFER);
    const WORD index_data[] = {0, 1, 2, 0};
    ID3D11Buffer *ib = buffer(index_data, sizeof index_data, D3D11_BIND_INDEX_BUFFER);
    UINT stride = sizeof(vertex), zero = 0;
    D3D11_RASTERIZER_DESC raster_desc = {D3D11_FILL_SOLID, D3D11_CULL_NONE};
    raster_desc.DepthClipEnable = TRUE;
    ID3D11RasterizerState *raster = nullptr;
    device->CreateRasterizerState(&raster_desc, &raster);
    D3D11_VIEWPORT viewport = {0, 0, target_size, target_size, 0, 1};
    context->RSSetState(raster);
    context->RSSetViewports(1, &viewport);
    context->IASetInputLayout(layout);
    context->IASetVertexBuffers(0, 1, &vb, &stride, &zero);
    context->IASetIndexBuffer(ib, DXGI_FORMAT_R16_UINT, 0);
    context->VSSetShader(vs, nullptr, 0);
    context->VSSetConstantBuffers(0, 1, &cb);
    context->PSSetConstantBuffers(0, 1, &cb);
    context->GSSetConstantBuffers(0, 1, &cb);
    auto expect_triangle = [](int x, int y) { return triangle_pixel(x, y, 0.5); };
    auto expect_other_triangle = [](int x, int y) {
        rgba p = triangle_pixel(x, y, 0.5);
        return x + y + 1 >= target_size ? p : rgba{p.b, p.r, p.g, p.a};
    };

    begin();
    end("clear", 0, [](int, int) { return background; });

    begin();
    context->PSSetShader(ps_color, nullptr, 0);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    context->Draw(3, 0);
    end("triangle", 1, expect_triangle);

    begin();
    context->DrawIndexed(3, 0, 0);
    end("triangle_indexed", 1, expect_triangle);

    D3D11_TEXTURE2D_DESC tex_desc = {2, 2, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0, 0};
    D3D11_SUBRESOURCE_DATA init = {texels, 8};
    ID3D11Texture2D *texture = nullptr;
    ID3D11ShaderResourceView *srv = nullptr;
    ID3D11SamplerState *sampler = nullptr;
    device->CreateTexture2D(&tex_desc, &init, &texture);
    device->CreateShaderResourceView(texture, nullptr, &srv);
    D3D11_SAMPLER_DESC sampler_desc = {D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP,
            D3D11_TEXTURE_ADDRESS_CLAMP, 0, 1, D3D11_COMPARISON_NEVER, {}, 0, D3D11_FLOAT32_MAX};
    device->CreateSamplerState(&sampler_desc, &sampler);
    begin();
    context->PSSetShader(ps_texture, nullptr, 0);
    context->PSSetShaderResources(0, 1, &srv);
    context->PSSetSamplers(0, 1, &sampler);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    context->Draw(4, 3);
    end("texture_point", 0, texture_pixel);
    context->PSSetShader(ps_color, nullptr, 0);

    // The nearer half first; the quad behind it must lose there.
    begin(0.25f);
    context->Draw(4, 7);
    constants c = {{1, 1, 1, 1}, {0, 0}, 0.75f, 0};
    context->UpdateSubresource(cb, 0, nullptr, &c, 0, 0);
    context->Draw(4, 3);
    end("depth", 0, [](int x, int) { return x < 32 ? rgba{0, 255, 0, 255} : rgba{255, 0, 0, 255}; });

    D3D11_BLEND_DESC blend_desc = {};
    blend_desc.RenderTarget[0] = {TRUE, D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE,
            D3D11_BLEND_ZERO, D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL};
    ID3D11BlendState *blend = nullptr;
    device->CreateBlendState(&blend_desc, &blend);
    begin(0.5f, 0.5f);
    context->OMSetBlendState(blend, nullptr, ~0u);
    context->Draw(4, 3);
    end("blend", 1, [](int, int) { return rgba{128, 0, 26, 128}; });
    context->OMSetBlendState(nullptr, nullptr, ~0u);

    ID3D11Query *query = nullptr;
    D3D11_QUERY_DESC query_desc = {D3D11_QUERY_OCCLUSION, 0};
    if (check_hr("occlusion_query", device->CreateQuery(&query_desc, &query)))
    {
        begin();
        context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context->Begin(query);
        context->Draw(3, 0);
        context->End(query);
        UINT64 samples = 0;
        DWORD start = GetTickCount();
        while ((hr = context->GetData(query, &samples, sizeof samples, 0)) == S_FALSE && GetTickCount() - start < 5000)
            Sleep(1);
        check("occlusion_query", hr == S_OK && samples == 2016, "HRESULT 0x%08lx, %llu samples, not 2016", (unsigned long)hr,
                (unsigned long long)samples);
    }

    if (check_hr("geometry_shader", device->CreateGeometryShader(gs_5_0_main, sizeof gs_5_0_main, nullptr, &gs)))
    {
        begin();
        context->GSSetShader(gs, nullptr, 0);
        context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_POINTLIST);
        context->Draw(1, 11);
        end("geometry_shader", 0, [](int x, int y) {
            return x >= 16 && x < 48 && y >= 16 && y < 48 ? rgba{255, 255, 0, 255} : background;
        });
        context->GSSetShader(nullptr, nullptr, 0);
    }

    if (check_hr("tessellation", device->CreateHullShader(hs_5_0_main, sizeof hs_5_0_main, nullptr, &hs))
            && check_hr("tessellation", device->CreateDomainShader(ds_5_0_main, sizeof ds_5_0_main, nullptr, &ds)))
    {
        begin();
        context->HSSetShader(hs, nullptr, 0);
        context->DSSetShader(ds, nullptr, 0);
        context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_3_CONTROL_POINT_PATCHLIST);
        context->Draw(3, 12);
        end("tessellation", 1, expect_other_triangle);
        context->HSSetShader(nullptr, nullptr, 0);
        context->DSSetShader(nullptr, nullptr, 0);
    }
    compute();
    filters();
    return finish(0);
}
