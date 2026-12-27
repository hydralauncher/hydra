// Direct3D 9 in a window that nobody sees (native/surface.m), so that it needs no
// screen: presents, resizes, and does it again with a second device. What a renderer
// asks of its window on macOS's main thread, late and by itself, ends the program here
// if it goes wrong. run.py compares what was presented with what native/glass.m saw.
#include "common.h"
#include "present.h"

static const UINT quarters[4] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff};

static bool show(presenter *api, const char *name, int step, UINT width, UINT height)
{
    UINT colors[5] = {quarters[0], quarters[1], quarters[2], quarters[3], (UINT)(20 + step * 50) << 16 | 0x8000 | (UINT)(240 - step * 50)};
    HRESULT hr = S_OK;
    // Longer than a renderer waits between two looks at its window.
    for (int i = 0; i < 20 && SUCCEEDED(hr); ++i, Sleep(10))
        if (SUCCEEDED(hr = api->draw(width, height, colors, nullptr)) && SUCCEEDED(hr = api->present(1)))
            hr = api->drain();
    if (!check(name, SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
        return false;
    char key[64];
    snprintf(key, sizeof key, "shown.%s", name);
    // Direct3D 9 stretches a picture to its window, whose size stays here.
    info(key, "any %06x,%06x,%06x,%06x,%06x", colors[0], colors[1], colors[2], colors[3], colors[4]);
    return true;
}

int main(int argc, char **argv)
{
    start("swapchain-d3d9", argc, argv);
    if (!check("surface", LoadLibraryA("hydrasurface.dll") && LoadLibraryA("hydraglass.dll"), "error %lu", GetLastError()))
        return finish(3);
    WNDCLASSA type = {};
    type.lpfnWndProc = DefWindowProcA, type.lpszClassName = "HydraUnseen";
    RegisterClassA(&type);
    for (int i = 0; i < 2; ++i)
    {
        HWND window = CreateWindowExA(0, type.lpszClassName, "", WS_OVERLAPPEDWINDOW, 0, 0, 320, 240, nullptr, nullptr, nullptr, nullptr);
        presenter *api = present_d3d9();
        HRESULT hr = api->start(window, 320, 240);
        if (!check(i ? "start_second" : "start_first", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
            return finish(3);
        show(api, i ? "second" : "first", 2 * i, 320, 240);
        hr = api->resize(400, 300);
        if (check(i ? "resize_second" : "resize_first", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", api->error, (unsigned long)hr))
            show(api, i ? "second_resized" : "first_resized", 2 * i + 1, 400, 300);
    }
    Sleep(200); // for the last frame to be looked at
    return finish(0);
}
