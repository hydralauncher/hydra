// The little that the speed scenes need of an API. Each implementation does it
// the way games on that API do, since that is what is being measured.
#pragma once
#include <windows.h>
#include <string.h>

enum { target_width = 1024, target_height = 512, frames_ahead = 2, texture_slots = 64, shader_slots = 64 };

struct color_t
{
    float r, g, b, a;
};

struct gpu
{
    const char *error = ""; // what failed last
    char adapter[128] = "";
    virtual HRESULT start() = 0;
    // Fills a slot with a new texture of B8G8R8A8 (or R8G8B8A8, whose contents here are the same).
    virtual HRESULT texture(int slot, UINT size, const UINT *data) = 0;
    // Fills a slot with a pixel shader, everything needed to draw with it included.
    virtual HRESULT shader(int slot, const void *code, size_t size, bool additive) = 0;
    virtual HRESULT begin() = 0;
    // One draw call: a rectangle of the target in pixels.
    virtual void draw(int left, int top, int width, int height, color_t color, int texture, int shader) = 0;
    // Hands the frame to the GPU, and waits until fewer than frames_ahead are unfinished.
    virtual HRESULT end() = 0;
    virtual HRESULT drain() = 0;
    // The target as 0xAARRGGBB, target_width by target_height.
    virtual HRESULT read(UINT *pixels) = 0;
    // Compute: `count` values mixed `dispatches` times. Not in Direct3D 9.
    virtual bool computes() { return false; }
    virtual HRESULT mix_begin(const UINT *, UINT) { return E_NOTIMPL; }
    virtual HRESULT mix(UINT /*rounds*/, UINT /*dispatches*/) { return E_NOTIMPL; }
    virtual HRESULT mix_read(UINT *, UINT) { return E_NOTIMPL; }
};

struct code
{
    const unsigned char *data;
    size_t size;
};
// Plain, then the four shapes that give a compiler work.
extern const code scene_shaders[5];
gpu *make_gpu();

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
#define CODE(name) {name, sizeof name}
