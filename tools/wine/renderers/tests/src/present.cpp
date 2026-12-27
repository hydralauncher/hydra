// Presentation in a real window: a swap chain, its pixels, resizing, vsync on
// and off, pacing, a second window, a hidden one and the switch to full screen and back.
//
// What can be asked of the API is checked here. What reached the window is
// checked by run.py, which reads native/glass.m's record of the frames handed to
// macOS and looks for each picture announced here as shown.<step>.
//
// Checks named pacing_* depend on a display that is on and unlocked.
#include "common.h"
#include "present.h"
#include <initializer_list>

#define STRING_(x) #x
#define STRING(x) STRING_(x)
#define JOIN_(a, b) a##b
#define JOIN(a, b) JOIN_(a, b)

static presenter *chain;
static HWND window;
static UINT width = 320, height = 240;
static double refresh = 60;
static bool lost; // the window was closed

static LRESULT CALLBACK procedure(HWND w, UINT message, WPARAM a, LPARAM b)
{
    if (message == WM_MOUSEACTIVATE)
        return MA_NOACTIVATE;
    if (message == WM_CLOSE)
        return lost = true, 0;
    return DefWindowProcA(w, message, a, b);
}

static void pump()
{
    MSG message;
    while (PeekMessageA(&message, nullptr, 0, 0, PM_REMOVE))
        TranslateMessage(&message), DispatchMessageA(&message);
}

// The middle square tells the steps apart (0 to 9), the quarters which way up it is.
static void colors_of(int step, UINT colors[5])
{
    const UINT quarters[4] = {0xff0000, 0x00ff00, 0x0000ff, 0xffffff};
    memcpy(colors, quarters, sizeof quarters);
    colors[4] = (UINT)(20 + step * 24) << 16 | (UINT)(240 - step * 24) << 8 | 0x80;
}

// Presents the picture of this step a few times and says what must be seen.
static bool show(const char *name, int step, int frames, UINT sync = 1)
{
    UINT colors[5], got[5] = {};
    char key[64];
    colors_of(step, colors);
    HRESULT hr = S_OK;
    for (int i = 0; i < frames && SUCCEEDED(hr); ++i)
    {
        pump();
        if (SUCCEEDED(hr = chain->draw(width, height, colors, i ? nullptr : got)))
            hr = chain->present(sync);
        if (!i && SUCCEEDED(hr))
            for (int c = 0; c < 5; ++c)
                if (got[c] != colors[c])
                    return check(name, false, "place %d of the back buffer is %06x, not %06x", c, got[c], colors[c]);
    }
    if (FAILED(hr))
        return check(name, false, "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr);
    chain->drain();
    snprintf(key, sizeof key, "shown.%s", name);
    info(key, "%ux%u %06x,%06x,%06x,%06x,%06x", width, height, colors[0], colors[1], colors[2], colors[3], colors[4]);
    return check(name, true);
}

struct pace
{
    double average, median, p99, longest;
};

static int compare(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

// Milliseconds between the returns of Present, after the queue has filled.
static bool measure(const char *name, int step, UINT sync, int frames, pace &p)
{
    static double times[2048];
    const int warm = 10;
    UINT colors[5];
    colors_of(step, colors);
    double last = 0;
    phase(name, true);
    for (int i = 0; i < warm + frames; ++i)
    {
        pump();
        HRESULT hr = chain->draw(width, height, colors, nullptr);
        if (SUCCEEDED(hr))
            hr = chain->present(sync);
        if (FAILED(hr))
            return check(name, false, "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr);
        double t = now_us();
        if (i >= warm)
            times[i - warm] = (t - last) / 1000;
        last = t;
    }
    phase(name, false);
    chain->drain();
    p = {};
    for (int i = 0; i < frames; ++i)
        p.average += times[i] / frames;
    qsort(times, frames, sizeof *times, compare);
    p.median = times[frames / 2], p.p99 = times[frames * 99 / 100], p.longest = times[frames - 1];
    char key[64];
    snprintf(key, sizeof key, "%s_average_ms", name), metric(key, p.average, "ms", "info");
    snprintf(key, sizeof key, "%s_p99_ms", name), metric(key, p.p99, "ms", sync ? "info" : "lower");
    return true;
}

static void place_window(UINT w, UINT h, bool shown)
{
    RECT r = {0, 0, (LONG)w, (LONG)h};
    AdjustWindowRect(&r, (DWORD)GetWindowLongA(window, GWL_STYLE), FALSE);
    SetWindowPos(window, nullptr, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | (shown ? SWP_SHOWWINDOW : 0));
    pump();
}

static HWND make_window(int x, int y)
{
    return CreateWindowExA(WS_EX_NOACTIVATE | WS_EX_TOPMOST, "HydraPresent", "Hydra renderer test", WS_OVERLAPPEDWINDOW, x, y, 320, 240,
            nullptr, nullptr, GetModuleHandleA(nullptr), nullptr);
}

// A game with two windows, or a launcher beside its game: each with a device of its own,
// presenting in turns. Afterwards the first goes on without the second.
static void two_windows()
{
    const HWND first_window = window;
    presenter *const first = chain;
    const UINT first_width = width, first_height = height;
    if (!check("second_window_made", (window = make_window(620, 90)) != nullptr, "error %lu", GetLastError()))
    {
        window = first_window;
        return;
    }
    width = 260, height = 180;
    place_window(width, height, false);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    pump();
    chain = JOIN(present_, API)();
    HRESULT hr = chain->start(window, width, height);
    if (check("second_swap_chain", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr))
    {
        UINT colors[2][5];
        colors_of(6, colors[0]), colors_of(5, colors[1]);
        for (int i = 0; i < 60 && SUCCEEDED(hr); ++i)
        {
            pump();
            if (SUCCEEDED(hr = first->draw(first_width, first_height, colors[0], nullptr)) && SUCCEEDED(hr = first->present(1))
                    && SUCCEEDED(hr = chain->draw(width, height, colors[1], nullptr)))
                hr = chain->present(1);
        }
        if (check("two_windows", SUCCEEDED(hr), "%s / %s: HRESULT 0x%08lx", first->error, chain->error, (unsigned long)hr))
            show("second_window", 5, 10);
        chain->drain();
    }
    DestroyWindow(window);
    window = first_window, chain = first, width = first_width, height = first_height;
    pump();
    show("after_second_window", 6, 10);
}

static bool client_is(UINT w, UINT h, RECT &r)
{
    // The size arrives with the messages of the window system.
    for (int i = 0; i < 100; ++i, Sleep(10))
    {
        pump();
        GetClientRect(window, &r);
        if (r.right == (LONG)w && r.bottom == (LONG)h)
            return true;
    }
    return false;
}

int main(int argc, char **argv)
{
    const char *full_option = option(argc, argv, "--fullscreen");
    start("present-" STRING(API), argc, argv);
    // Before anything is presented: what looks at the frames from macOS's side.
    if (GetEnvironmentVariableA("RENDERERS_GLASS", nullptr, 0) && !check("glass", LoadLibraryA("hydraglass.dll") != nullptr, "error %lu", GetLastError()))
        return finish(3);
    WNDCLASSA type = {};
    type.lpfnWndProc = procedure, type.hInstance = GetModuleHandleA(nullptr), type.lpszClassName = "HydraPresent";
    RegisterClassA(&type);
    window = make_window(60, 90);
    if (!check("window", window != nullptr, "error %lu", GetLastError()))
        return finish(3);
    place_window(width, height, false);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    pump();

    DEVMODEA mode = {};
    mode.dmSize = sizeof mode;
    MONITORINFOEXA monitor = {};
    monitor.cbSize = sizeof monitor;
    GetMonitorInfoA(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &monitor);
    if (EnumDisplaySettingsA(monitor.szDevice, ENUM_CURRENT_SETTINGS, &mode) && mode.dmDisplayFrequency > 1)
        refresh = mode.dmDisplayFrequency;
    info("display", "%lux%lu at %lu Hz", mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency);
    const double period = 1000 / refresh;

    chain = JOIN(present_, API)();
    HRESULT hr = chain->start(window, width, height);
    if (!check("swap_chain", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr))
        return finish(3);

    // The window server takes a moment to bring a new window up.
    show("first_frames", 0, 60);

    RECT r = {};
    width = 480, height = 300;
    place_window(width, height, true);
    if (check("window_resize", client_is(width, height, r), "the client area is %ldx%ld", r.right, r.bottom))
    {
        hr = chain->resize(width, height);
        if (check("resize", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr))
            show("resized_frames", 1, 10);
    }
    // Smaller again, many times, as when someone drags the corner.
    phase("resize_storm", true);
    double begun = now_us();
    hr = S_OK;
    int resizes = 0;
    for (; resizes < 24 && SUCCEEDED(hr); ++resizes)
    {
        width = 300 + resizes * 7, height = 220 + resizes * 5;
        place_window(width, height, true);
        UINT colors[5];
        colors_of(2, colors);
        if (SUCCEEDED(hr = chain->resize(width, height)) && SUCCEEDED(hr = chain->draw(width, height, colors, nullptr)))
            hr = chain->present(0);
    }
    phase("resize_storm", false);
    metric("resize_ms", (now_us() - begun) / 1000 / resizes, "ms", "lower");
    if (check("resize_storm", SUCCEEDED(hr), "at %ux%u, %s: HRESULT 0x%08lx", width, height, chain->error, (unsigned long)hr))
        show("after_resize_storm", 2, 5);

    pace on = {}, off = {}, half = {};
    if (measure("vsync_on", 3, 1, full_scale ? 480 : 120, on))
        check("pacing_vsync_on", on.average > period * 0.95 && on.average < period * 1.05, "%.2f ms a frame, not %.2f", on.average, period);
    if (measure("vsync_off", 4, 0, full_scale ? 2000 : 400, off))
        check("pacing_vsync_off", off.average < period * 0.7, "%.2f ms a frame, no less than vsync's %.2f", off.average, period);
    if (!chain->half_in_window())
        skip("pacing_vsync_half", "only in full screen");
    else if (measure("vsync_half", 5, 2, full_scale ? 240 : 60, half))
        check("pacing_vsync_half", half.average > period * 1.9 && half.average < period * 2.1, "%.2f ms a frame, not %.2f", half.average, period * 2);
    show("after_vsync", 6, 5);

    int answer = chain->wait_latency();
    if (answer < 0)
        skip("latency_object", "the API has none");
    else
    {
        // As a game uses it: wait, draw, present. Each wait has to be answered.
        int late = 0;
        for (int i = 0; i < 20; ++i)
        {
            UINT colors[5];
            colors_of(6, colors);
            pump();
            late += i && chain->wait_latency() != 1;
            chain->draw(width, height, colors, nullptr);
            chain->present(1);
        }
        check("latency_object", !late, "%d of 19 waits took over 2 s", late);
    }

    two_windows();

    // A minimised or covered game must go on running: Metal holds nextDrawable
    // back for up to a second when nothing takes the frames.
    ShowWindow(window, SW_HIDE);
    pump();
    double slowest = 0;
    hr = S_OK;
    for (int i = 0; i < 8 && SUCCEEDED(hr); ++i)
    {
        UINT colors[5];
        colors_of(7, colors);
        double t = now_us();
        if (SUCCEEDED(hr = chain->draw(width, height, colors, nullptr)))
            hr = chain->present(1);
        t = (now_us() - t) / 1000;
        slowest = t > slowest ? t : slowest;
        pump();
    }
    metric("hidden_slowest_ms", slowest, "ms", "lower");
    check("hidden_window", SUCCEEDED(hr) && slowest < 500, "HRESULT 0x%08lx, a frame took %.0f ms", (unsigned long)hr, slowest);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    pump();
    show("shown_again", 7, 10);

    // Not unasked: it covers the screen of whoever is using the computer.
    if (!full_option || strcmp(full_option, "yes"))
        skip("fullscreen", "only with --fullscreen yes");
    else
    {
        UINT w = width, h = height;
        width = (UINT)(monitor.rcMonitor.right - monitor.rcMonitor.left), height = (UINT)(monitor.rcMonitor.bottom - monitor.rcMonitor.top);
        hr = chain->fullscreen(true, width, height);
        pump();
        if (check("fullscreen_on", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr))
        {
            GetWindowRect(window, &r);
            check("fullscreen_covers", !memcmp(&r, &monitor.rcMonitor, sizeof r), "the window is at %ld,%ld to %ld,%ld", r.left, r.top, r.right, r.bottom);
            show("fullscreen_frames", 8, 30);
        }
        width = w, height = h;
        hr = chain->fullscreen(false, width, height);
        pump();
        if (check("fullscreen_off", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", chain->error, (unsigned long)hr))
        {
            // DXGI puts the window back by itself. Direct3D 9 leaves that to the program.
            place_window(width, height, true);
            check("window_back", client_is(width, height, r), "the client area is %ldx%ld", r.right, r.bottom);
            show("windowed_again", 9, 10);
        }
    }
    check("window_kept", !lost && IsWindow(window), "it was closed");
    return finish(0);
}
