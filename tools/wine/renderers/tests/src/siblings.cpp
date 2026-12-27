// D3D11: pixel shaders that are used with a float target first and with an 8-bit one
// some seconds later. DXMT needs another variant of the shader for that, and should
// have it by then (dxmt/0011).
#include "common.h"
#include "fresh.h"
#include <d3d11.h>
#include "../shaders/bytecode.h"

#ifndef COUNT
#define COUNT 16
#endif
enum { shapes = 4, count = COUNT };
static const code sources[shapes] = {CODE(scene_noise), CODE(scene_light), CODE(scene_blur), CODE(scene_branches)};
static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11Texture2D *readback;
static ID3D11Buffer *constants;
static ID3D11Query *fence;

struct target
{
    ID3D11Texture2D *texture;
    ID3D11RenderTargetView *view;
};
static target floats, bytes;
static ID3D11DepthStencilView *depth, *depths[2];

static bool make(target &t, DXGI_FORMAT format)
{
    D3D11_TEXTURE2D_DESC desc = {target_size, target_size, 1, 1, format, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
    return check_hr("target", device->CreateTexture2D(&desc, nullptr, &t.texture))
            && check_hr("target", device->CreateRenderTargetView(t.texture, nullptr, &t.view));
}

// From the draw call until the GPU is done with it, in ms.
static double draw(const target &t, ID3D11PixelShader *ps, const float *tint)
{
    const float clear[4] = {}, data[12] = {-1, 1, 2, 2, tint[0], tint[1], tint[2], 1};
    context->OMSetRenderTargets(1, &t.view, depth);
    context->ClearRenderTargetView(t.view, clear);
    context->ClearDepthStencilView(depth, D3D11_CLEAR_DEPTH, 1, 0);
    context->UpdateSubresource(constants, 0, nullptr, data, 0, 0);
    context->PSSetShader(ps, nullptr, 0);
    double begun = now_us();
    context->Draw(4, 0);
    context->End(fence);
    BOOL done;
    while (context->GetData(fence, &done, sizeof done, 0) == S_FALSE && now_us() - begun < 2e7)
        Sleep(0);
    return (now_us() - begun) / 1000;
}

static double median(double *times, int from)
{
    double sorted[count / 2];
    memcpy(sorted, times + from, sizeof sorted);
    qsort(sorted, count / 2, sizeof *sorted, [](const void *a, const void *b) {
        double x = *(const double *)a, y = *(const double *)b;
        return (x > y) - (x < y);
    });
    return sorted[count / 4];
}

int main(int argc, char **argv)
{
    start("siblings", argc, argv);
    const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    if (!check_hr("create", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    if (!make(floats, DXGI_FORMAT_R16G16B16A16_FLOAT) || !make(bytes, DXGI_FORMAT_R8G8B8A8_UNORM))
        return finish(1);
    D3D11_TEXTURE2D_DESC desc = {target_size, target_size, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ, 0};
    device->CreateTexture2D(&desc, nullptr, &readback);
    desc = {target_size, target_size, 1, 1, DXGI_FORMAT_D32_FLOAT, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_DEPTH_STENCIL, 0, 0};
    ID3D11Texture2D *depth_texture = nullptr, *white = nullptr;
    device->CreateTexture2D(&desc, nullptr, &depth_texture);
    device->CreateDepthStencilView(depth_texture, nullptr, &depths[0]);
    desc.Format = DXGI_FORMAT_D24_UNORM_S8_UINT;
    device->CreateTexture2D(&desc, nullptr, &depth_texture);
    device->CreateDepthStencilView(depth_texture, nullptr, &depths[1]);
    depth = depths[0];
    const UINT texel = ~0u;
    const D3D11_SUBRESOURCE_DATA init = {&texel, 4};
    desc = {1, 1, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0, 0};
    device->CreateTexture2D(&desc, &init, &white);
    ID3D11ShaderResourceView *picture = nullptr;
    device->CreateShaderResourceView(white, nullptr, &picture);
    const float corner_data[8] = {0, 0, 1, 0, 0, 1, 1, 1};
    const D3D11_SUBRESOURCE_DATA corner_init = {corner_data};
    D3D11_BUFFER_DESC buffer = {sizeof corner_data, D3D11_USAGE_IMMUTABLE, D3D11_BIND_VERTEX_BUFFER, 0, 0, 0};
    ID3D11Buffer *corners = nullptr;
    device->CreateBuffer(&buffer, &corner_init, &corners);
    buffer = {48, D3D11_USAGE_DEFAULT, D3D11_BIND_CONSTANT_BUFFER, 0, 0, 0};
    device->CreateBuffer(&buffer, nullptr, &constants);
    const D3D11_QUERY_DESC event = {D3D11_QUERY_EVENT, 0};
    device->CreateQuery(&event, &fence);
    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *plain = nullptr, *shaders[count] = {};
    ID3D11InputLayout *layout = nullptr;
    const D3D11_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0};
    if (!check_hr("shaders", device->CreateVertexShader(scene_vs, sizeof scene_vs, nullptr, &vs))
            || !check_hr("shaders", device->CreateInputLayout(&element, 1, scene_vs, sizeof scene_vs, &layout))
            || !check_hr("shaders", device->CreatePixelShader(scene_plain, sizeof scene_plain, nullptr, &plain)))
        return finish(1);
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    for (int i = 0; i < count; ++i)
    {
        const BYTE *copy = variant(sources[i % shapes], 1.5f + (float)(now.dwLowDateTime / 10000 % 60000) + i / 64.0f);
        if (!check("fresh", copy != nullptr) || !check_hr("shaders", device->CreatePixelShader(copy, sources[i % shapes].size, nullptr, &shaders[i])))
            return finish(1);
    }
    D3D11_RASTERIZER_DESC raster_desc = {D3D11_FILL_SOLID, D3D11_CULL_NONE};
    raster_desc.DepthClipEnable = TRUE;
    ID3D11RasterizerState *raster = nullptr;
    device->CreateRasterizerState(&raster_desc, &raster);
    const UINT stride = 8, offset = 0;
    const D3D11_VIEWPORT viewport = {0, 0, target_size, target_size, 0, 1};
    context->RSSetState(raster);
    context->RSSetViewports(1, &viewport);
    context->IASetInputLayout(layout);
    context->IASetVertexBuffers(0, 1, &corners, &stride, &offset);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    context->VSSetShader(vs, nullptr, 0);
    context->VSSetConstantBuffers(0, 1, &constants);
    context->PSSetConstantBuffers(0, 1, &constants);
    context->PSSetShaderResources(0, 1, &picture);

    // Every other group of shaders blends, which changes nothing here, and has another depth
    // buffer with the 8-bit target, so that its pipeline is not the one that was made early.
    D3D11_BLEND_DESC blend_desc = {};
    blend_desc.RenderTarget[0] = {TRUE, D3D11_BLEND_ONE, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE,
            D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL};
    ID3D11BlendState *blend = nullptr;
    device->CreateBlendState(&blend_desc, &blend);

    // Half of the shaders are drawn with before the first 8-bit target is seen, half after it.
    double first[count], second[count], same = 0, other = 0;
    const float white_tint[3] = {1, 1, 1};
    draw(floats, plain, white_tint);
    for (int i = 0; i < count; ++i)
    {
        context->OMSetBlendState(i / shapes % 2 ? blend : nullptr, nullptr, ~0u);
        first[i] = draw(floats, shaders[i], white_tint);
        context->OMSetBlendState(nullptr, nullptr, ~0u);
        if (i == count / 2 - 1)
            draw(bytes, plain, white_tint);
    }
    Sleep(4000);
    int wrong = 0;
    for (int i = 0; i < count; ++i)
    {
        const rgba want = {i * 15, 255 - i * 15, 77, 255};
        const float tint[3] = {want.r / 255.0f, want.g / 255.0f, want.b / 255.0f};
        context->OMSetBlendState(i / shapes % 2 ? blend : nullptr, nullptr, ~0u);
        depth = depths[i / shapes % 2];
        second[i] = draw(bytes, shaders[i], tint);
        double &longest = i / shapes % 2 ? other : same;
        longest = second[i] > longest ? second[i] : longest;
        context->CopyResource(readback, bytes.texture);
        D3D11_MAPPED_SUBRESOURCE map;
        if (!check_hr("picture", context->Map(readback, 0, D3D11_MAP_READ, 0, &map)))
            break;
        const BYTE *p = (const BYTE *)map.pData + 20 * map.RowPitch + 80;
        wrong += p[0] != want.r || p[1] != want.g || p[2] != want.b || p[3] != want.a;
        context->Unmap(readback, 0);
    }
    metric("same_pipeline_longest_ms", same, "ms", "lower");
    metric("other_pipeline_longest_ms", other, "ms", "lower");
    check("picture", !wrong, "%d of %d pictures are wrong", wrong, count);
    const char *const names[] = {"before", "after"};
    for (int half = 0; half < 2; ++half)
    {
        double a = median(first, half * count / 2), b = median(second, half * count / 2);
        char name[48];
        snprintf(name, sizeof name, "float_target_%s_ms", names[half]);
        metric(name, a, "ms", "info");
        snprintf(name, sizeof name, "8bit_target_%s_ms", names[half]);
        metric(name, b, "ms", "lower");
        snprintf(name, sizeof name, "sibling_ready_%s", names[half]);
        check(name, b < a / 3, "%.1f ms with the 8-bit target, after %.1f ms with the float one", b, a);
    }
    return finish(0);
}
