// A game in short, for before_after.py: a frame takes the CPU 4 to 7 ms, now and then
// 12, and the GPU 6 to 9, vertical sync is on, and each frame asks for its display, as
// Unity does. When its frames were shown is read from native/glass.m's record.
//
//   pace-d3d11 --layers calibrate      without a window: what makes the GPU take 7.5 ms
//   pace-d3d11 --layers <n> [--frames <n>] [--window no]
#include "common.h"
#include <d3d11_4.h>
#include <dxgi1_6.h>
#include "../shaders/bytecode.h"

static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11RenderTargetView *scene;
static ID3D11Query *done;

// The same numbers in every run, 0 to 1.
static double pseudo(unsigned n)
{
    n = (n ^ 61) ^ (n >> 16), n *= 9, n ^= n >> 4, n *= 0x27d4eb2d, n ^= n >> 15;
    return (n & 0xffff) / 65536.0;
}

static void draw(UINT layers)
{
    const D3D11_VIEWPORT all = {0, 0, 1920, 1080, 0, 1};
    context->RSSetViewports(1, &all);
    context->OMSetRenderTargets(1, &scene, nullptr);
    context->DrawInstanced(4, layers, 0, 0);
}

static void drain()
{
    context->End(done);
    context->Flush();
    while (context->GetData(done, nullptr, 0, 0) == S_FALSE)
        SwitchToThread();
}

static bool prepare()
{
    const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
    if (!check_hr("create", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return false;
    const D3D11_TEXTURE2D_DESC desc = {1920, 1080, 1, 1, DXGI_FORMAT_R16G16B16A16_FLOAT, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
    ID3D11Texture2D *target = nullptr;
    ID3D11VertexShader *vs = nullptr;
    ID3D11PixelShader *ps = nullptr;
    ID3D11InputLayout *layout = nullptr;
    ID3D11Buffer *corners = nullptr, *numbers = nullptr;
    ID3D11BlendState *add = nullptr;
    const D3D11_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0};
    const float square[] = {0, 0, 1, 0, 0, 1, 1, 1}, constants[12] = {-1, 1, 2, 2, 1, 1, 1, 1};
    const D3D11_BUFFER_DESC vb = {sizeof square, D3D11_USAGE_IMMUTABLE, D3D11_BIND_VERTEX_BUFFER}, cb = {sizeof constants, D3D11_USAGE_IMMUTABLE, D3D11_BIND_CONSTANT_BUFFER};
    const D3D11_SUBRESOURCE_DATA vertices = {square}, values = {constants};
    const D3D11_QUERY_DESC event = {D3D11_QUERY_EVENT};
    // Blended, or the GPU would shade only the last layer.
    D3D11_BLEND_DESC blend = {};
    blend.RenderTarget[0] = {TRUE, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, 15};
    if (!check_hr("prepare", device->CreateTexture2D(&desc, nullptr, &target)) || !check_hr("prepare", device->CreateRenderTargetView(target, nullptr, &scene))
            || !check_hr("prepare", device->CreateVertexShader(scene_vs, sizeof scene_vs, nullptr, &vs))
            || !check_hr("prepare", device->CreatePixelShader(scene_light, sizeof scene_light, nullptr, &ps))
            || !check_hr("prepare", device->CreateInputLayout(&element, 1, scene_vs, sizeof scene_vs, &layout))
            || !check_hr("prepare", device->CreateBuffer(&vb, &vertices, &corners)) || !check_hr("prepare", device->CreateBuffer(&cb, &values, &numbers))
            || !check_hr("prepare", device->CreateBlendState(&blend, &add)) || !check_hr("prepare", device->CreateQuery(&event, &done)))
        return false;
    const UINT stride = 8, offset = 0;
    context->IASetInputLayout(layout);
    context->IASetVertexBuffers(0, 1, &corners, &stride, &offset);
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    context->VSSetShader(vs, nullptr, 0);
    context->PSSetShader(ps, nullptr, 0);
    context->VSSetConstantBuffers(0, 1, &numbers);
    context->PSSetConstantBuffers(0, 1, &numbers);
    context->OMSetBlendState(add, nullptr, ~0u);
    return true;
}

// Long enough for the GPU to reach its working clock.
static int calibrate()
{
    double ms[60];
    const UINT layers = 40;
    for (double &m : ms)
    {
        const double t = now_us();
        draw(layers);
        drain();
        m = (now_us() - t) / 1000;
    }
    double least = ms[30];
    for (int i = 30; i < 60; ++i)
        least = ms[i] < least ? ms[i] : least;
    info("layers", "%u", (UINT)(layers * 7.5 / least + 0.5));
    metric("calibration_ms", least, "ms", "info");
    return finish(0);
}

int main(int argc, char **argv)
{
    const char *given = option(argc, argv, "--layers"), *count = option(argc, argv, "--frames"), *shown = option(argc, argv, "--window");
    start("pace-d3d11", argc, argv);
    if (!given || !prepare())
        return finish(3);
    if (!strcmp(given, "calibrate"))
        return calibrate();
    const UINT layers = (UINT)atoi(given), frames = count ? (UINT)atoi(count) : 1200;
    const bool window_wanted = !shown || strcmp(shown, "no");
    if (GetEnvironmentVariableA("RENDERERS_GLASS", nullptr, 0) && !check("glass", LoadLibraryA("hydraglass.dll") != nullptr, "error %lu", GetLastError()))
        return finish(3);

    IDXGIDevice *dxgi = nullptr;
    IDXGIAdapter *adapter = nullptr;
    IDXGIFactory2 *factory = nullptr;
    IDXGISwapChain1 *chain = nullptr;
    ID3D11Texture2D *back = nullptr;
    ID3D11RenderTargetView *view = nullptr;
    device->QueryInterface(IID_PPV_ARGS(&dxgi));
    dxgi->GetAdapter(&adapter);
    adapter->GetParent(IID_PPV_ARGS(&factory));
    if (window_wanted)
    {
        WNDCLASSA type = {};
        type.lpfnWndProc = DefWindowProcA, type.hInstance = GetModuleHandleA(nullptr), type.lpszClassName = "HydraPace";
        RegisterClassA(&type);
        HWND window = CreateWindowExA(WS_EX_NOACTIVATE | WS_EX_TOPMOST, "HydraPace", "Hydra renderer test", WS_OVERLAPPEDWINDOW, 60, 90, 480, 320, nullptr, nullptr, type.hInstance, nullptr);
        ShowWindow(window, SW_SHOWNOACTIVATE);
        // As Lethal Company asks for it.
        DXGI_SWAP_CHAIN_DESC1 desc = {};
        desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM, desc.SampleDesc.Count = 1, desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        desc.BufferCount = 2, desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
        if (!check_hr("swap_chain", factory->CreateSwapChainForHwnd(device, window, &desc, nullptr, nullptr, &chain))
                || !check_hr("swap_chain", chain->GetBuffer(0, IID_PPV_ARGS(&back))) || !check_hr("swap_chain", device->CreateRenderTargetView(back, nullptr, &view)))
            return finish(3);
    }

    double lookups = 0, begun = 0;
    HRESULT hr = S_OK;
    for (UINT i = 0; i < frames && SUCCEEDED(hr); ++i)
    {
        MSG message;
        while (PeekMessageA(&message, nullptr, 0, 0, PM_REMOVE))
            DispatchMessageA(&message);
        double t = now_us();
        if (!i)
            begun = t;
        IDXGIOutput *output = nullptr;
        IDXGIOutput6 *output6 = nullptr;
        if (SUCCEEDED(chain ? chain->GetContainingOutput(&output) : adapter->EnumOutputs(0, &output)))
        {
            DXGI_OUTPUT_DESC1 desc;
            if (SUCCEEDED(output->QueryInterface(IID_PPV_ARGS(&output6))))
                output6->GetDesc1(&desc), output6->Release();
            output->Release();
        }
        lookups += now_us() - t;
        // The game's own work comes on top of the lookup, as it does in a game.
        const double work = i % 45 == 44 ? 12000 : 4000 + 3000 * pseudo(i);
        for (t = now_us(); now_us() - t < work;)
            YieldProcessor();
        draw((UINT)(layers * (0.8 + 0.4 * pseudo(i * 7 + 3))));
        if (chain)
        {
            const float color[] = {(i % 60) / 60.f, 0.3f, 0.5f, 1};
            context->ClearRenderTargetView(view, color);
            hr = chain->Present(1, 0);
        }
        else
            context->Flush();
    }
    drain();
    check_hr("present", hr);
    metric("frame_ms", (now_us() - begun) / 1000 / frames, "ms", "lower");
    metric("lookup_us", lookups / frames, "us", "lower");
    return finish(0);
}
