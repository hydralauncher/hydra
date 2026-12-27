// D3D11: what the calls of a frame take on the thread that makes them, in ns. A 32-bit
// renderer is x86 code that FEX translates, so this is where its price shows. The times
// are only told, not judged: they mean nothing on a busy Mac.
#include "common.h"
#include <d3d11.h>
#include "../shaders/bytecode.h"

static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11Query *fence;
enum { size = 64, rounds = 15, calls = 3000 };

static void drain()
{
    BOOL done;
    context->End(fence);
    while (context->GetData(fence, &done, sizeof done, 0) == S_FALSE)
        Sleep(0);
}

template <class F> static void measure(const char *name, F call)
{
    double times[rounds];
    for (double &time : times)
    {
        drain();
        double begun = now_us();
        for (int i = 0; i < calls; ++i)
            call(i);
        time = (now_us() - begun) * 1000 / calls;
    }
    drain();
    qsort(times, rounds, sizeof *times, [](const void *a, const void *b) {
        double x = *(const double *)a, y = *(const double *)b;
        return (x > y) - (x < y);
    });
    metric(name, times[rounds / 2], "ns", "info");
}

template <class T> static bool buffer(T &result, UINT bytes, D3D11_USAGE usage, UINT bind, UINT access = 0)
{
    static const char zero[4096] = {};
    const D3D11_BUFFER_DESC desc = {bytes, usage, bind, access, 0, 0};
    const D3D11_SUBRESOURCE_DATA init = {zero};
    return check_hr("buffer", device->CreateBuffer(&desc, &init, &result));
}

int main(int argc, char **argv)
{
    start("calls", argc, argv);
    const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    if (!check_hr("create", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    const D3D11_QUERY_DESC event = {D3D11_QUERY_EVENT, 0};
    device->CreateQuery(&event, &fence);

    const D3D11_TEXTURE2D_DESC desc = {size, size, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE, 0, 0};
    ID3D11Texture2D *texture = nullptr;
    ID3D11RenderTargetView *target = nullptr;
    ID3D11ShaderResourceView *pictures[4] = {};
    device->CreateTexture2D(&desc, nullptr, &texture);
    bool made = check_hr("target", device->CreateRenderTargetView(texture, nullptr, &target));
    for (ID3D11ShaderResourceView *&picture : pictures)
    {
        device->CreateTexture2D(&desc, nullptr, &texture);
        made &= check_hr("texture", device->CreateShaderResourceView(texture, nullptr, &picture));
    }
    ID3D11Buffer *constants[2] = {}, *fixed = nullptr, *vertices[2] = {}, *indices = nullptr;
    for (ID3D11Buffer *&b : constants)
        made &= buffer(b, 256, D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER, D3D11_CPU_ACCESS_WRITE);
    for (ID3D11Buffer *&b : vertices)
        made &= buffer(b, 4096, D3D11_USAGE_DEFAULT, D3D11_BIND_VERTEX_BUFFER);
    made &= buffer(indices, 4096, D3D11_USAGE_DEFAULT, D3D11_BIND_INDEX_BUFFER)
            && buffer(fixed, 256, D3D11_USAGE_DEFAULT, D3D11_BIND_CONSTANT_BUFFER);

    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *shaders[2] = {};
    ID3D11InputLayout *layout = nullptr;
    const D3D11_INPUT_ELEMENT_DESC elements[] = {{"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 8, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 24, D3D11_INPUT_PER_VERTEX_DATA, 0}};
    made &= check_hr("shader", device->CreateVertexShader(vs_5_0_main, sizeof vs_5_0_main, nullptr, &vs))
            && check_hr("layout", device->CreateInputLayout(elements, 3, vs_5_0_main, sizeof vs_5_0_main, &layout));
    for (ID3D11PixelShader *&shader : shaders)
        made &= check_hr("shader", device->CreatePixelShader(ps_5_0_texture, sizeof ps_5_0_texture, nullptr, &shader));
    if (!made)
        return finish(1);
    D3D11_SAMPLER_DESC sampler_desc = {D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP};
    sampler_desc.ComparisonFunc = D3D11_COMPARISON_NEVER;
    ID3D11SamplerState *sampler = nullptr;
    device->CreateSamplerState(&sampler_desc, &sampler);
    D3D11_BLEND_DESC blend_desc = {};
    ID3D11BlendState *blends[2] = {};
    for (int i = 0; i < 2; ++i)
    {
        blend_desc.RenderTarget[0] = {i, D3D11_BLEND_ONE, D3D11_BLEND_ZERO, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE, D3D11_BLEND_ZERO,
                D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL};
        device->CreateBlendState(&blend_desc, &blends[i]);
    }

    const UINT stride = 32, offset = 0;
    const D3D11_VIEWPORT viewport = {0, 0, size, size, 0, 1};
    context->OMSetRenderTargets(1, &target, nullptr);
    context->RSSetViewports(1, &viewport);
    context->IASetInputLayout(layout);
    context->IASetVertexBuffers(0, 1, vertices, &stride, &offset);
    context->IASetIndexBuffer(indices, DXGI_FORMAT_R16_UINT, 0);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    context->VSSetShader(vs, nullptr, 0);
    context->PSSetShader(shaders[0], nullptr, 0);
    context->VSSetConstantBuffers(0, 1, &constants[0]);
    context->PSSetConstantBuffers(0, 1, &constants[1]);
    context->PSSetSamplers(0, 1, &sampler);
    context->PSSetShaderResources(0, 1, pictures);
    auto rewrite = [&](ID3D11Buffer *b) {
        D3D11_MAPPED_SUBRESOURCE map;
        if (SUCCEEDED(context->Map(b, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
            context->Unmap(b, 0);
    };
    // Both pipelines first, so that no time holds a compiler's.
    for (ID3D11PixelShader *shader : shaders)
    {
        context->PSSetShader(shader, nullptr, 0);
        context->DrawIndexed(3, 0, 0);
    }
    drain();

    static const char data[256] = {};
    measure("set_texture_ns", [&](int i) { context->PSSetShaderResources(0, 1, &pictures[i & 3]); });
    measure("set_constant_buffer_ns", [&](int i) { context->VSSetConstantBuffers(0, 1, &constants[i & 1]); });
    measure("set_vertex_buffer_ns", [&](int i) { context->IASetVertexBuffers(0, 1, &vertices[i & 1], &stride, &offset); });
    measure("set_shader_ns", [&](int i) { context->PSSetShader(shaders[i & 1], nullptr, 0); });
    measure("set_blend_state_ns", [&](int i) { context->OMSetBlendState(blends[i & 1], nullptr, ~0u); });
    context->OMSetBlendState(blends[0], nullptr, ~0u);
    measure("update_256_bytes_ns", [&](int) { context->UpdateSubresource(fixed, 0, nullptr, data, 0, 0); });
    measure("draw_ns", [&](int) { context->DrawIndexed(3, 0, 0); });
    measure("map_and_draw_ns", [&](int) { rewrite(constants[0]); context->DrawIndexed(3, 0, 0); });
    measure("set_shader_and_draw_ns", [&](int i) { context->PSSetShader(shaders[i & 1], nullptr, 0); context->DrawIndexed(3, 0, 0); });
    // A draw as engines make it: two constant buffers written, vertices, indices, four
    // textures with samplers, and with every fourth one other shaders and states.
    measure("typical_draw_ns", [&](int i) {
        if (!(i & 3))
        {
            context->VSSetShader(vs, nullptr, 0);
            context->PSSetShader(shaders[i >> 2 & 1], nullptr, 0);
            context->OMSetBlendState(blends[0], nullptr, ~0u);
        }
        rewrite(constants[0]);
        rewrite(constants[1]);
        context->VSSetConstantBuffers(0, 1, &constants[0]);
        context->PSSetConstantBuffers(0, 1, &constants[1]);
        context->IASetVertexBuffers(0, 1, &vertices[i & 1], &stride, &offset);
        context->IASetIndexBuffer(indices, DXGI_FORMAT_R16_UINT, (i & 1) * 64);
        for (int slot = 0; slot < 4; ++slot)
        {
            context->PSSetShaderResources(slot, 1, &pictures[(i + slot) & 3]);
            context->PSSetSamplers(slot, 1, &sampler);
        }
        context->DrawIndexed(3, 0, 0);
    });
    check_hr("device", device->GetDeviceRemovedReason());
    check("calls", true);
    return finish(0);
}
