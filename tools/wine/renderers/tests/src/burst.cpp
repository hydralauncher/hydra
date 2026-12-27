// D3D11: what a game's frames look like while shaders that no cache holds are compiled.
// Calm frames first, then one with --burst new pixel shaders, as after a loading screen,
// then --frames with --each new ones, as when walking into a new place.
//
// The main thread and --helpers others have work of a fixed length in each frame, which
// needs nothing but a CPU. How much longer it takes is the time that they were kept off
// the CPU: they look at the clock all the time, and a step in it is a time when others ran.
//
// --beside starts threads that never wait for a frame, like those that load a game's data.
// The same --seed gives the same shaders, so that a second run finds them in the caches.
#include "common.h"
#include "fresh.h"
#include <d3d11_4.h>
#include "../shaders/bytecode.h"

enum { shapes = 4, columns = 32, rows = 32, latency = 2, most_helpers = 32, most_frames = 1024 };
static const code sources[shapes] = {CODE(scene_noise), CODE(scene_light), CODE(scene_blur), CODE(scene_branches)};
static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11Buffer *constants;

// Takes `us` of the CPU, and returns how long other threads had it meanwhile. A step of
// 30 us or more in the clock is one: interrupts are shorter.
static double work(double us, double *longest)
{
    double before = now_us(), on = 0, off = 0;
    while (on < us)
    {
        double now = now_us(), step = now - before;
        before = now;
        if (step < 30)
            on += step;
        else
        {
            off += step;
            if (step > *longest)
                *longest = step;
        }
    }
    return off;
}

struct helper
{
    HANDLE thread, go, done;
    double work_us, off, longest;
};
static helper helpers[most_helpers];
static volatile LONG quit;

static DWORD WINAPI help(void *data)
{
    helper *self = (helper *)data;
    while (WaitForSingleObject(self->go, INFINITE) == WAIT_OBJECT_0 && !quit)
    {
        self->off += work(self->work_us, &self->longest);
        SetEvent(self->done);
    }
    return 0;
}

static DWORD WINAPI go_on(void *data)
{
    helper *self = (helper *)data;
    while (!quit)
        self->off += work(self->work_us, &self->longest);
    return 0;
}

static int by_size(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static void tell(const char *name, const char *what, double value)
{
    char key[64];
    snprintf(key, sizeof key, "%s_%s", name, what);
    metric(key, value, "ms", "lower");
}

static int number(int argc, char **argv, const char *name, int otherwise)
{
    const char *text = option(argc, argv, name);
    return text ? atoi(text) : otherwise;
}

int main(int argc, char **argv)
{
    start("burst", argc, argv);
    const int burst = number(argc, argv, "--burst", 64), each = number(argc, argv, "--each", 2), stream = number(argc, argv, "--frames", 60),
              helping = number(argc, argv, "--helpers", 4), beside = number(argc, argv, "--beside", 0), calm = 60;
    const double work_us = number(argc, argv, "--work", 4000);
    const int count = burst + each * stream;
    if (count > columns * rows || helping + beside > most_helpers || stream > most_frames)
        return finish(2);
    const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    if (!check_hr("create", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    ID3D11Device5 *device5 = nullptr;
    ID3D11DeviceContext4 *context4 = nullptr;
    ID3D11Fence *fence = nullptr;
    if (!check_hr("fence", device->QueryInterface(__uuidof(ID3D11Device5), (void **)&device5))
            || !check_hr("fence", context->QueryInterface(__uuidof(ID3D11DeviceContext4), (void **)&context4))
            || !check_hr("fence", device5->CreateFence(0, D3D11_FENCE_FLAG_NONE, __uuidof(ID3D11Fence), (void **)&fence)))
        return finish(1);
    HANDLE passed = CreateEventW(nullptr, FALSE, FALSE, nullptr);

    // A cell of 16x16 for each shader.
    const int size = columns * 16;
    D3D11_TEXTURE2D_DESC desc = {(UINT)size, (UINT)size, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
    ID3D11Texture2D *target = nullptr, *readback = nullptr, *white = nullptr;
    ID3D11RenderTargetView *view = nullptr;
    if (!check_hr("target", device->CreateTexture2D(&desc, nullptr, &target)) || !check_hr("target", device->CreateRenderTargetView(target, nullptr, &view)))
        return finish(1);
    desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    device->CreateTexture2D(&desc, nullptr, &readback);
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
    buffer = {48, D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER, D3D11_CPU_ACCESS_WRITE, 0, 0};
    device->CreateBuffer(&buffer, nullptr, &constants);
    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *plain = nullptr;
    ID3D11InputLayout *layout = nullptr;
    const D3D11_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0};
    if (!check_hr("shaders", device->CreateVertexShader(scene_vs, sizeof scene_vs, nullptr, &vs))
            || !check_hr("shaders", device->CreateInputLayout(&element, 1, scene_vs, sizeof scene_vs, &layout))
            || !check_hr("shaders", device->CreatePixelShader(scene_plain, sizeof scene_plain, nullptr, &plain)))
        return finish(1);
    // Numbers from 1 to 2 that no run of the last two hours has had, unless it was given the seed: a second has 1024 of them.
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    const ULONGLONG second = ((ULONGLONG)now.dwHighDateTime << 32 | now.dwLowDateTime) / 10000000, seed = number(argc, argv, "--seed", (int)(second % 8192));
    ID3D11PixelShader **shaders = (ID3D11PixelShader **)calloc(count, sizeof *shaders);
    double begun = now_us();
    for (int i = 0; i < count; ++i)
    {
        const UINT bits = 0x3f800000 | (UINT)(seed % 8192) << 10 | (UINT)i;
        float value;
        memcpy(&value, &bits, 4);
        const BYTE *copy = variant(sources[i % shapes], value);
        if (!check_hr("shaders", copy ? device->CreatePixelShader(copy, sources[i % shapes].size, nullptr, &shaders[i]) : E_FAIL))
            return finish(1);
    }
    metric("create_ms", (now_us() - begun) / 1000, "ms", "info");

    D3D11_RASTERIZER_DESC raster_desc = {D3D11_FILL_SOLID, D3D11_CULL_NONE};
    raster_desc.DepthClipEnable = TRUE;
    ID3D11RasterizerState *raster = nullptr;
    device->CreateRasterizerState(&raster_desc, &raster);
    const UINT stride = 8, offset = 0;
    const D3D11_VIEWPORT viewport = {0, 0, (float)size, (float)size, 0, 1};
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
    context->ClearRenderTargetView(view, clear);
    for (int i = helping; i < helping + beside; ++i)
    {
        helpers[i].work_us = work_us;
        helpers[i].thread = CreateThread(nullptr, 0, go_on, &helpers[i], 0, nullptr);
    }
    for (int i = 0; i < helping; ++i)
    {
        helpers[i].work_us = work_us;
        helpers[i].go = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        helpers[i].done = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        helpers[i].thread = CreateThread(nullptr, 0, help, &helpers[i], 0, nullptr);
    }

    static double times[most_frames];
    UINT64 frame = 0;
    int drawn = 0;
    auto draw = [&](int place, ID3D11PixelShader *ps) {
        const rgba want = {place * 7 % 256, 255 - place % 256, place / 256 * 60 + 15, 255};
        const float data[12] = {-1 + place % columns * 2.0f / columns, 1 - place / columns * 2.0f / rows, 2.0f / columns, 2.0f / rows,
                want.r / 255.0f, want.g / 255.0f, want.b / 255.0f, 1};
        D3D11_MAPPED_SUBRESOURCE map;
        if (SUCCEEDED(context->Map(constants, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
        {
            memcpy(map.pData, data, sizeof data);
            context->Unmap(constants, 0);
        }
        context->PSSetShader(ps, nullptr, 0);
        context->Draw(4, 0);
    };
    auto run = [&](const char *name, int frames, int first, int fresh) {
        double off = 0, longest = 0, helpers_off = 0, helpers_longest = 0, beside_off = 0, beside_longest = 0;
        for (int i = 0; i < helping + beside; ++i)
            helpers[i].off = helpers[i].longest = 0;
        phase(name, true);
        double from = now_us(), last = from;
        for (int f = 0; f < frames; ++f)
        {
            for (int i = 0; i < helping; ++i)
                SetEvent(helpers[i].go);
            off += work(work_us, &longest);
            for (int n = 0; n < 200; ++n)
                draw(drawn ? n % drawn : 0, drawn ? shaders[n % drawn] : plain);
            for (int n = f ? fresh : first; n > 0; --n, ++drawn)
                draw(drawn, shaders[drawn]);
            for (int i = 0; i < helping; ++i)
                WaitForSingleObject(helpers[i].done, INFINITE);
            context4->Signal(fence, ++frame);
            context->Flush();
            if (frame > latency)
            {
                fence->SetEventOnCompletion(frame - latency, passed);
                WaitForSingleObject(passed, 20000);
            }
            double end = now_us();
            times[f] = (end - last) / 1000;
            last = end;
        }
        // The phase ends when the last of its shaders has drawn.
        fence->SetEventOnCompletion(frame, passed);
        check("in_time", WaitForSingleObject(passed, 20000) == WAIT_OBJECT_0);
        const double total = (now_us() - from) / 1000;
        phase(name, false);
        for (int i = 0; i < helping; ++i)
        {
            helpers_off += helpers[i].off;
            helpers_longest = helpers[i].longest > helpers_longest ? helpers[i].longest : helpers_longest;
        }
        for (int i = helping; i < helping + beside; ++i)
        {
            beside_off += helpers[i].off;
            beside_longest = helpers[i].longest > beside_longest ? helpers[i].longest : beside_longest;
        }
        qsort(times, frames, sizeof *times, by_size);
        tell(name, "median_ms", times[frames / 2]);
        tell(name, "p95_ms", times[frames * 95 / 100]);
        tell(name, "longest_ms", times[frames - 1]);
        tell(name, "total_ms", total);
        tell(name, "main_off_ms", off / 1000);
        tell(name, "main_longest_off_ms", longest / 1000);
        tell(name, "helpers_off_ms", helpers_off / 1000);
        tell(name, "helpers_longest_off_ms", helpers_longest / 1000);
        if (beside)
        {
            char key[64];
            snprintf(key, sizeof key, "%s_beside_off", name);
            metric(key, beside_off / 10 / beside / total, "%", "lower");
            tell(name, "beside_longest_off_ms", beside_longest / 1000);
        }
    };
    run("calm", calm, 0, 0);
    run("burst", 8, burst, 0);
    run("stream", stream, each, each);
    run("after", calm, 0, 0);
    quit = 1;
    for (int i = 0; i < helping + beside; ++i)
    {
        if (i < helping)
            SetEvent(helpers[i].go);
        WaitForSingleObject(helpers[i].thread, INFINITE);
    }

    context->CopyResource(readback, target);
    D3D11_MAPPED_SUBRESOURCE map;
    int wrong = 0;
    if (check_hr("picture", context->Map(readback, 0, D3D11_MAP_READ, 0, &map)))
    {
        for (int i = 0; i < count; ++i)
        {
            const rgba want = {i * 7 % 256, 255 - i % 256, i / 256 * 60 + 15, 255};
            const BYTE *p = (const BYTE *)map.pData + (i / columns * 16 + 8) * map.RowPitch + (i % columns * 16 + 8) * 4;
            wrong += abs(p[0] - want.r) > 1 || abs(p[1] - want.g) > 1 || abs(p[2] - want.b) > 1 || p[3] != want.a;
        }
        context->Unmap(readback, 0);
    }
    check("picture", !wrong && drawn == count, "%d of %d cells are wrong, %d drawn", wrong, count, drawn);
    return finish(0);
}
