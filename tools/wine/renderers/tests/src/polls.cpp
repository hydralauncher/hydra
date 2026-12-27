// D3D11: a game that asks for the answers of earlier frames' queries between its draws,
// as those do that leave out what was hidden the frame before. Each time the GPU has not
// answered yet, D3D11 may send what is recorded, which ends the render pass.
//
// The answers must be right, and come: also when a query is polled right after its End,
// with nothing else drawn, and when only its poll could have sent it.
#include "common.h"
#include <d3d11.h>
#include "../shaders/bytecode.h"

enum { size = 1024, draws = 48, ages = 4, frames = 90, layers = 3 };
static ID3D11Device *device;
static ID3D11DeviceContext *context;

static int by_size(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

// The width of draw n's rectangle, whose height is 16.
static int width_of(int n) { return 16 + n * 8; }

template <typename T>
static bool answer(ID3D11Query *query, T *data)
{
    for (double end = now_us() + 5e6; now_us() < end;)
    {
        HRESULT hr = context->GetData(query, data, sizeof *data, 0);
        if (hr != S_FALSE)
            return hr == S_OK;
    }
    return false;
}

int main(int argc, char **argv)
{
    start("polls", argc, argv);
    const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    if (!check_hr("create", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    const D3D11_TEXTURE2D_DESC desc = {size, size, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
    ID3D11Texture2D *target = nullptr, *white = nullptr;
    ID3D11RenderTargetView *view = nullptr;
    if (!check_hr("target", device->CreateTexture2D(&desc, nullptr, &target)) || !check_hr("target", device->CreateRenderTargetView(target, nullptr, &view)))
        return finish(1);
    const UINT texel = ~0u;
    const D3D11_SUBRESOURCE_DATA init = {&texel, 4};
    const D3D11_TEXTURE2D_DESC small = {1, 1, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0, 0};
    device->CreateTexture2D(&small, &init, &white);
    ID3D11ShaderResourceView *picture = nullptr;
    device->CreateShaderResourceView(white, nullptr, &picture);
    const float corner_data[8] = {0, 0, 1, 0, 0, 1, 1, 1};
    const D3D11_SUBRESOURCE_DATA corner_init = {corner_data};
    D3D11_BUFFER_DESC buffer = {sizeof corner_data, D3D11_USAGE_IMMUTABLE, D3D11_BIND_VERTEX_BUFFER, 0, 0, 0};
    ID3D11Buffer *corners = nullptr, *constants = nullptr;
    device->CreateBuffer(&buffer, &corner_init, &corners);
    buffer = {48, D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER, D3D11_CPU_ACCESS_WRITE, 0, 0};
    device->CreateBuffer(&buffer, nullptr, &constants);
    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *plain = nullptr, *heavy = nullptr;
    ID3D11InputLayout *layout = nullptr;
    const D3D11_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0};
    if (!check_hr("shaders", device->CreateVertexShader(scene_vs, sizeof scene_vs, nullptr, &vs))
            || !check_hr("shaders", device->CreateInputLayout(&element, 1, scene_vs, sizeof scene_vs, &layout))
            || !check_hr("shaders", device->CreatePixelShader(scene_plain, sizeof scene_plain, nullptr, &plain))
            || !check_hr("shaders", device->CreatePixelShader(scene_noise, sizeof scene_noise, nullptr, &heavy)))
        return finish(1);
    D3D11_RASTERIZER_DESC raster_desc = {D3D11_FILL_SOLID, D3D11_CULL_NONE};
    raster_desc.DepthClipEnable = TRUE;
    ID3D11RasterizerState *raster = nullptr;
    device->CreateRasterizerState(&raster_desc, &raster);
    const UINT stride = 8, offset = 0;
    const D3D11_VIEWPORT viewport = {0, 0, size, size, 0, 1};
    const float clear[4] = {};
    context->RSSetState(raster);
    context->RSSetViewports(1, &viewport);
    context->IASetInputLayout(layout);
    context->IASetVertexBuffers(0, 1, &corners, &stride, &offset);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    context->VSSetShader(vs, nullptr, 0);
    context->VSSetConstantBuffers(0, 1, &constants);
    context->PSSetConstantBuffers(0, 1, &constants);
    context->PSSetShaderResources(0, 1, &picture);
    context->OMSetRenderTargets(1, &view, nullptr);
    auto draw = [&](int width, int height, ID3D11PixelShader *ps) {
        const float data[12] = {-1, 1, width * 2.0f / size, height * 2.0f / size, 1, 1, 1, 1};
        D3D11_MAPPED_SUBRESOURCE map;
        if (SUCCEEDED(context->Map(constants, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
        {
            memcpy(map.pData, data, sizeof data);
            context->Unmap(constants, 0);
        }
        context->PSSetShader(ps, nullptr, 0);
        context->Draw(4, 0);
    };

    static ID3D11Query *hidden[ages][draws], *passed[ages];
    const D3D11_QUERY_DESC occlusion = {D3D11_QUERY_OCCLUSION, 0}, event = {D3D11_QUERY_EVENT, 0}, stamp = {D3D11_QUERY_TIMESTAMP, 0};
    for (int a = 0; a < ages; ++a)
    {
        device->CreateQuery(&event, &passed[a]);
        for (int n = 0; n < draws; ++n)
            if (!check_hr("queries", device->CreateQuery(&occlusion, &hidden[a][n])))
                return finish(1);
    }
    static double times[frames];
    int wrong = 0, late = 0, polls = 0, unfinished = 0;
    double last = now_us();
    for (int f = 0; f < frames; ++f)
    {
        const int now = f % ages, before = (f + ages - 1) % ages;
        // The oldest frame has to be done before its queries are used again.
        BOOL done = FALSE;
        if (f >= ages && !answer(passed[now], &done))
            ++late;
        for (int n = 0; f >= ages && n < draws; ++n)
        {
            UINT64 pixels = 0;
            if (!answer(hidden[now][n], &pixels))
                ++late;
            else if (pixels != (UINT64)width_of(n) * 16)
                ++wrong;
        }
        context->ClearRenderTargetView(view, clear);
        for (int i = 0; i < layers; ++i)
            draw(size, size, heavy);
        for (int n = 0; n < draws; ++n)
        {
            if (f)
            {
                UINT64 pixels = 0;
                ++polls;
                HRESULT hr = context->GetData(hidden[before][n], &pixels, sizeof pixels, 0);
                if (hr == S_FALSE)
                    ++unfinished;
                else if (hr != S_OK || pixels != (UINT64)width_of(n) * 16)
                    ++wrong;
            }
            context->Begin(hidden[now][n]);
            draw(width_of(n), 16, plain);
            context->End(hidden[now][n]);
        }
        context->End(passed[now]);
        context->Flush();
        double end = now_us();
        times[f] = (end - last) / 1000;
        last = end;
    }
    qsort(times, frames, sizeof *times, by_size);
    check("answers", !wrong, "%d are wrong", wrong);
    check("answers_come", !late, "%d did not", late);
    metric("frame_ms", times[frames / 2], "ms", "lower");
    metric("p95_ms", times[frames * 95 / 100], "ms", "lower");
    metric("polls", polls / (double)frames, "/frame", "info");
    metric("unfinished_polls", unfinished / (double)frames, "/frame", "info");

    // Nothing but the poll sends these.
    ID3D11Query *alone = nullptr, *mark = nullptr, *time = nullptr;
    device->CreateQuery(&occlusion, &alone);
    device->CreateQuery(&event, &mark);
    device->CreateQuery(&stamp, &time);
    UINT64 pixels = 0, first = 0, second = 0;
    BOOL set = FALSE;
    context->Begin(alone);
    draw(32, 32, plain);
    context->End(alone);
    check("poll_sends_occlusion", answer(alone, &pixels) && pixels == 1024, "%llu", (unsigned long long)pixels);
    draw(32, 32, plain);
    context->End(mark);
    check("poll_sends_event", answer(mark, &set) && set);
    context->End(time);
    check("poll_sends_timestamp", answer(time, &first) && first);
    // In a frame that goes on: the first query was sent, the second not.
    context->Begin(alone);
    draw(64, 64, plain);
    context->End(alone);
    context->Flush();
    draw(64, 64, plain);
    context->End(time);
    check("sent_answers", answer(alone, &pixels) && pixels == 4096, "%llu", (unsigned long long)pixels);
    check("later_answers", answer(time, &second) && second >= first, "%llu, then %llu", (unsigned long long)first, (unsigned long long)second);
    // Ended by a command list.
    ID3D11DeviceContext *deferred = nullptr;
    ID3D11CommandList *commands = nullptr;
    if (check_hr("deferred", device->CreateDeferredContext(0, &deferred)))
    {
        deferred->Begin(alone);
        deferred->End(alone);
        deferred->End(mark);
        if (check_hr("deferred", deferred->FinishCommandList(FALSE, &commands)))
        {
            context->ExecuteCommandList(commands, TRUE);
            check("deferred_occlusion", answer(alone, &pixels) && !pixels, "%llu", (unsigned long long)pixels);
            check("deferred_event", answer(mark, &set) && set);
        }
    }
    return finish(0);
}
