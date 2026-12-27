// One swap chain, whatever the API. Each API has a file of its own, since the
// headers of Direct3D 9 and 12 do not go together with every other one.
#pragma once
#include <windows.h>
#include <unknwn.h>

struct presenter
{
    const char *error = ""; // what failed last
    // The device, and the swap chain of the window's size.
    virtual HRESULT start(HWND window, UINT width, UINT height) = 0;
    // Fills the four quarters of the back buffer and a square in its middle, each
    // a colour 0xRRGGBB, and reads the same five places back into `got`, if given.
    virtual HRESULT draw(UINT width, UINT height, const UINT colors[5], UINT *got) = 0;
    virtual HRESULT present(UINT sync) = 0;
    virtual HRESULT resize(UINT width, UINT height) = 0;
    virtual HRESULT fullscreen(bool on, UINT width, UINT height) = 0;
    // Waits on the swap chain's own latency object: 1 done, 0 timed out, -1 there is none.
    virtual int wait_latency() { return -1; }
    // Direct3D 9 takes an interval of 2 only in full screen.
    virtual bool half_in_window() { return true; }
    // DXGI only: the swap chain, and what it was made with, a device or a queue.
    virtual IUnknown *swap_chain() { return nullptr; }
    virtual IUnknown *owner() { return nullptr; }
    // Until the GPU has done all of it.
    virtual HRESULT drain() = 0;
};

presenter *present_d3d9();
presenter *present_d3d11();
presenter *present_d3d12();

inline RECT part(UINT width, UINT height, int i)
{
    LONG w = (LONG)width, h = (LONG)height;
    if (i == 4)
        return {w * 3 / 8, h * 3 / 8, w * 5 / 8, h * 5 / 8};
    return {i & 1 ? w / 2 : 0, i & 2 ? h / 2 : 0, i & 1 ? w : w / 2, i & 2 ? h : h / 2};
}

inline POINT place(UINT width, UINT height, int i)
{
    return i == 4 ? POINT{(LONG)width / 2, (LONG)height / 2} : POINT{(LONG)width * (i & 1 ? 3 : 1) / 4, (LONG)height * (i & 2 ? 3 : 1) / 4};
}

// Asks `poll` until it no longer says S_FALSE, for 10 s at most.
template <typename poll_fn>
static HRESULT until_done(poll_fn poll)
{
    ULONGLONG begun = GetTickCount64();
    HRESULT hr;
    while ((hr = poll()) == S_FALSE && GetTickCount64() - begun < 10000)
        SwitchToThread();
    return hr == S_FALSE ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : hr;
}

#define TRY(what, call)       \
    do                        \
    {                         \
        HRESULT hr_ = (call); \
        if (FAILED(hr_))      \
        {                     \
            error = what;     \
            return hr_;       \
        }                     \
    } while (0)
