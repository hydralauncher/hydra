// The rest of a swap chain, a factory and an output: the methods that engines call
// once and whose failure ends them, as SDL's renderers do at SetRotation. In a
// window that nobody sees (native/surface.m), so that it needs no screen.
//
// Expected is what Microsoft's documentation says. Where that is silent, the check
// is named undocumented_*. What was presented is compared by run.py with the frames
// that native/glass.m saw, as in present.cpp.
#include "common.h"
#include "present.h"
#include <dxgi1_6.h>
#include <initializer_list>

#define STRING_(x) #x
#define STRING(x) STRING_(x)
#define JOIN_(a, b) a##b
#define JOIN(a, b) JOIN_(a, b)

static bool is(const char *name, HRESULT got, HRESULT want)
{
    return check(name, got == want, "HRESULT 0x%08lx, not 0x%08lx", (unsigned long)got, (unsigned long)want);
}

static presenter *api;
static IDXGISwapChain4 *chain;

// Has five colours presented, where the picture seen has to be `width` x `height`
// with the colours `seen`. The numbers in `order` say which quarter of the back
// buffer is seen in each quarter of the picture.
static void show(const char *name, int step, UINT buffer_width, UINT buffer_height, UINT width, UINT height, const int order[4])
{
    const UINT quarters[4] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff};
    UINT colors[5] = {quarters[0], quarters[1], quarters[2], quarters[3], (UINT)(20 + step * 24) << 16 | (UINT)(240 - step * 24) << 8 | 0x80};
    HRESULT hr = S_OK;
    for (int i = 0; i < 4 && SUCCEEDED(hr); ++i)
        if (SUCCEEDED(hr = api->draw(buffer_width, buffer_height, colors, nullptr)) && SUCCEEDED(hr = api->present(1)))
            hr = api->drain();
    if (!check(name, SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
        return;
    char key[64];
    snprintf(key, sizeof key, "shown.%s", name);
    info(key, "%ux%u %06x,%06x,%06x,%06x,%06x", width, height, colors[order[0]], colors[order[1]], colors[order[2]], colors[order[3]], colors[4]);
}

static const int upright[4] = {0, 1, 2, 3};

static void rotation()
{
    DXGI_MODE_ROTATION got = DXGI_MODE_ROTATION_UNSPECIFIED;
    is("rotation_get", chain->GetRotation(&got), S_OK);
    check("rotation_default", got == DXGI_MODE_ROTATION_IDENTITY, "%d", got);
    check("rotation_get_null", FAILED(chain->GetRotation(nullptr)), "it succeeds");
    is("rotation_identity", chain->SetRotation(DXGI_MODE_ROTATION_IDENTITY), S_OK);
    show("rotation_0", 0, 320, 240, 320, 240, upright);
    // The program has turned its picture clockwise by the angle. Upright again, the
    // upper left quarter comes from where the program has put it.
    struct { const char *name; DXGI_MODE_ROTATION value; int order[4]; bool quarter; } const turns[] = {
        {"rotation_90", DXGI_MODE_ROTATION_ROTATE90, {1, 3, 0, 2}, true},
        {"rotation_180", DXGI_MODE_ROTATION_ROTATE180, {3, 2, 1, 0}, false},
        {"rotation_270", DXGI_MODE_ROTATION_ROTATE270, {2, 0, 3, 1}, true},
    };
    int step = 1;
    for (const auto &turn : turns)
    {
        char name[64];
        snprintf(name, sizeof name, "%s_set", turn.name);
        is(name, chain->SetRotation(turn.value), S_OK);
        chain->GetRotation(&got);
        snprintf(name, sizeof name, "%s_get", turn.name);
        check(name, got == turn.value, "%d", got);
        show(turn.name, step++, 320, 240, turn.quarter ? 240 : 320, turn.quarter ? 320 : 240, turn.order);
    }
    // Resizing keeps it, as Microsoft's samples expect: they set it once more afterwards.
    if (check("rotation_resize", SUCCEEDED(api->resize(400, 300)), "%s", api->error))
        show("rotation_270_resized", step++, 400, 300, 300, 400, turns[2].order);
    api->resize(320, 240);
    is("undocumented_rotation_unspecified", chain->SetRotation(DXGI_MODE_ROTATION_UNSPECIFIED), S_OK);
    show("rotation_unspecified", step++, 320, 240, 320, 240, upright);
    is("undocumented_rotation_5", chain->SetRotation((DXGI_MODE_ROTATION)5), DXGI_ERROR_INVALID_CALL);
    is("rotation_back", chain->SetRotation(DXGI_MODE_ROTATION_IDENTITY), S_OK);
    show("rotation_0_again", step++, 320, 240, 320, 240, upright);
}

static void source_size()
{
    UINT w = 0, h = 0;
    is("source_get", chain->GetSourceSize(&w, &h), S_OK);
    check("source_default", w == 320 && h == 240, "%ux%u", w, h);
    is("source_too_wide", chain->SetSourceSize(321, 240), E_INVALIDARG);
    is("source_too_high", chain->SetSourceSize(320, 241), E_INVALIDARG);
    check("source_0", FAILED(chain->SetSourceSize(0, 240)), "it succeeds");
    if (is("source_set", chain->SetSourceSize(160, 120), S_OK))
    {
        chain->GetSourceSize(&w, &h);
        check("source_kept", w == 160 && h == 120, "%ux%u", w, h);
        // Only the upper left quarter, which is red but for the corner of the middle square.
        const UINT colors[5] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff, 0x123456};
        HRESULT hr = S_OK;
        for (int i = 0; i < 4 && SUCCEEDED(hr); ++i)
            if (SUCCEEDED(hr = api->draw(320, 240, colors, nullptr)) && SUCCEEDED(hr = api->present(1)))
                hr = api->drain();
        if (check("source_part", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
            info("shown.source_part", "160x120 ff0000,ff0000,ff0000,123456,ff0000");
    }
    is("source_whole", chain->SetSourceSize(320, 240), S_OK);
    show("source_whole_again", 9, 320, 240, 320, 240, upright);
}

static void the_rest(IUnknown *device, HWND window)
{
    DXGI_RGBA color = {9, 9, 9, 9};
    is("background_get", chain->GetBackgroundColor(&color), S_OK);
    check("background_default", !color.r && !color.g && !color.b && color.a == 1, "%g %g %g %g", color.r, color.g, color.b, color.a);
    is("background_get_null", chain->GetBackgroundColor(nullptr), DXGI_ERROR_INVALID_CALL);
    color = {0.25f, 0.5f, 0.75f, 1};
    is("background_set", chain->SetBackgroundColor(&color), S_OK);
    color = {};
    chain->GetBackgroundColor(&color);
    check("background_kept", color.r == 0.25f && color.g == 0.5f && color.b == 0.75f && color.a == 1, "%g %g %g %g", color.r, color.g, color.b, color.a);
    is("background_null", chain->SetBackgroundColor(nullptr), E_INVALIDARG);
    color.g = 1.5f;
    is("background_range", chain->SetBackgroundColor(&color), E_INVALIDARG);

    IDXGIOutput *output = (IDXGIOutput *)8;
    is("restrict_none", chain->GetRestrictToOutput(&output), S_OK);
    check("restrict_none_null", !output, "%p", output);
    is("restrict_null", chain->GetRestrictToOutput(nullptr), E_INVALIDARG);
    void *core = (void *)8;
    check("core_window", FAILED(chain->GetCoreWindow(IID_IUnknown, &core)) && !core, "%p", core);
    is("core_window_null", chain->GetCoreWindow(IID_IUnknown, nullptr), DXGI_ERROR_INVALID_CALL);
    DXGI_MATRIX_3X2_F matrix = {1, 0, 0, 1, 0, 0};
    is("matrix_set", chain->SetMatrixTransform(&matrix), DXGI_ERROR_INVALID_CALL);
    is("matrix_get", chain->GetMatrixTransform(&matrix), DXGI_ERROR_INVALID_CALL);

    IDXGIFactory6 *factory = nullptr;
    IDXGIAdapter1 *adapter = nullptr;
    if (!check_hr("factory", chain->GetParent(IID_PPV_ARGS(&factory))))
        return;
    is("adapters_null", factory->EnumAdapters1(0, nullptr), DXGI_ERROR_INVALID_CALL);
    is("warp_null", factory->EnumWarpAdapter(IID_IDXGIAdapter, nullptr), DXGI_ERROR_INVALID_CALL);
    DWORD first = 0, second = 0;
    HANDLE event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    is("stereo_window", factory->RegisterStereoStatusWindow(window, WM_APP, &first), S_OK);
    is("stereo_event", factory->RegisterStereoStatusEvent(event, &second), S_OK);
    check("stereo_cookies", first != second, "both are %lu", first);
    factory->UnregisterStereoStatus(first), factory->UnregisterStereoStatus(second);

    output = nullptr;
    if (!check_hr("adapter", factory->EnumAdapters1(0, &adapter)) || !check_hr("output", adapter->EnumOutputs(0, &output)))
        return;
    DXGI_OUTPUT_DESC desc = {};
    output->GetDesc(&desc);
    DEVMODEW mode = {};
    mode.dmSize = sizeof mode;
    EnumDisplaySettingsW(desc.DeviceName, ENUM_CURRENT_SETTINGS, &mode);
    check("output_rotation", desc.Rotation == (DXGI_MODE_ROTATION)(mode.dmDisplayOrientation + 1), "%d with an orientation of %lu", desc.Rotation, mode.dmDisplayOrientation);
    const double period = 1e6 / (mode.dmDisplayFrequency > 1 ? mode.dmDisplayFrequency : 60), begun = now_us();
    const int waits = 60;
    HRESULT hr = S_OK;
    for (int i = 0; i < waits; ++i)
        hr = SUCCEEDED(hr) ? output->WaitForVBlank() : hr;
    const double each = (now_us() - begun) / waits;
    metric("vblank_us", each, "us", "info");
    check("vblank", SUCCEEDED(hr) && each > period * 0.9 && each < period * 1.3, "HRESULT 0x%08lx, %.0f us each at %.0f us a refresh", (unsigned long)hr, each, period);

    // Two more swap chains: one bound to an output, one of the old kind.
    IDXGISwapChain1 *other = nullptr;
    DXGI_SWAP_CHAIN_DESC1 chain_desc;
    chain->GetDesc1(&chain_desc);
    HWND second_window = CreateWindowExA(0, "HydraSwapChain", "", WS_OVERLAPPEDWINDOW, 0, 0, 320, 240, nullptr, nullptr, nullptr, nullptr);
    if (check_hr("bound_create", factory->CreateSwapChainForHwnd(device, second_window, &chain_desc, nullptr, output, &other)))
    {
        IDXGIOutput *bound = nullptr;
        is("restrict_get", other->GetRestrictToOutput(&bound), S_OK);
        check("restrict_same", bound == output, "%p, not %p", bound, output);
        if (bound)
            bound->Release();
        other->Release(), other = nullptr;
    }
    // Direct3D 12 has no bitblt model at all.
    if (strcmp(STRING(API), "d3d11"))
        skip("bitblt_rotation", "D3D12 has only flip-model swap chains");
    else
    {
        chain_desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD, chain_desc.BufferCount = 1, chain_desc.Flags = 0;
        if (check_hr("bitblt_create", factory->CreateSwapChainForHwnd(device, second_window, &chain_desc, nullptr, nullptr, &other)))
        {
            is("bitblt_rotation", other->SetRotation(DXGI_MODE_ROTATION_IDENTITY), DXGI_ERROR_INVALID_CALL);
            other->Release();
        }
    }
    output->Release(), adapter->Release(), factory->Release();
}

int main(int argc, char **argv)
{
    start("swapchain-" STRING(API), argc, argv);
    if (!check("surface", LoadLibraryA("hydrasurface.dll") && LoadLibraryA("hydraglass.dll"), "error %lu", GetLastError()))
        return finish(3);
    WNDCLASSA type = {};
    type.lpfnWndProc = DefWindowProcA, type.lpszClassName = "HydraSwapChain";
    RegisterClassA(&type);
    HWND window = CreateWindowExA(0, type.lpszClassName, "", WS_OVERLAPPEDWINDOW, 0, 0, 320, 240, nullptr, nullptr, nullptr, nullptr);
    api = JOIN(present_, API)();
    HRESULT hr = api->start(window, 320, 240);
    if (!check("start", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
        return finish(3);
    if (!check_hr("swap_chain_4", api->swap_chain()->QueryInterface(IID_PPV_ARGS(&chain))))
        return finish(3);
    rotation();
    source_size();
    the_rest(api->owner(), window);
    Sleep(200); // for the last frame to be looked at
    return finish(0);
}
