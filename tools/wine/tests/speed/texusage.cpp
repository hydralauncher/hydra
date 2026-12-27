// Render targets whose format may be cast, through D3D12: the picture must not depend on which usages the Vulkan
// driver gives the textures.
//
// For each target: fill it from a buffer with a pattern, clear one rectangle through one view and a second rectangle
// through another view of the same texture (sRGB and linear where the format has both), read everything back and
// compare with what D3D12 defines. Then the same rectangle is cleared many times and the time for each is printed.
//
//   bgra8 typeless    views differ only in sRGB: the case the driver may leave without the view usage
//   bgra8 unorm       typed, the sRGB view is still legal
//   rgba8 typeless    its family has integer formats too: keeps the view usage (control)
//   r10g10b10a2 unorm typed, one view (control)
//   rgba16f           typed, one view (control)
//   r32 uint          no unordered access: the case the driver may leave without the write and atomic usages
//   r32 uint + UAV    unordered access allowed: keeps them (control)
//
// Output: one line per check, "N failed" at the end, exit 1 if any. The checksums printed are of the pixels read
// back, so two runs (the driver's switch on and off) can be compared line by line; the timing lines start with
// "time" and differ from run to run.
//
// texusage.exe [width height [rounds]]   default 3440 1440 200
//
// Build: x86_64-w64-mingw32-clang++ -std=c++17 -O2 -static -o texusage-x86_64.exe texusage.cpp -ld3d12 -ldxgi -ldxguid -luuid
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

static ID3D12Device *device;
static ID3D12CommandQueue *queue;
static ID3D12CommandAllocator *allocator;
static ID3D12GraphicsCommandList *list;
static ID3D12Fence *fence;
static ID3D12DescriptorHeap *rtvs;
static UINT rtv_size;
static UINT64 fence_value;
static int failed;
static UINT width = 3440, height = 1440, rounds = 200;

static void check(bool ok, const char *target, const char *what, long long a = 0, long long b = 0)
{
    if (ok)
        return;
    if (++failed <= 40)
        printf("FAILED: %s: %s (%lld, %lld)\n", target, what, a, b);
}

static bool submit(const char *target)
{
    if (FAILED(list->Close()))
        return check(false, target, "closing the command list"), false;
    ID3D12CommandList *lists[] = {list};
    queue->ExecuteCommandLists(1, lists);
    HANDLE event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    queue->Signal(fence, ++fence_value);
    fence->SetEventOnCompletion(fence_value, event);
    bool done = WaitForSingleObject(event, 60000) == WAIT_OBJECT_0;
    CloseHandle(event);
    HRESULT removed = device->GetDeviceRemovedReason();
    allocator->Reset();
    list->Reset(allocator, nullptr);
    check(done, target, "the GPU did not finish in 60 s");
    check(SUCCEEDED(removed), target, "device removed", removed);
    return done && SUCCEEDED(removed);
}

static ID3D12Resource *buffer(UINT64 size, D3D12_HEAP_TYPE type)
{
    D3D12_HEAP_PROPERTIES heap = {type};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, size, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0},
            D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_RESOURCE_FLAG_NONE};
    ID3D12Resource *r = nullptr;
    device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc,
            type == D3D12_HEAP_TYPE_UPLOAD ? D3D12_RESOURCE_STATE_GENERIC_READ : D3D12_RESOURCE_STATE_COPY_DEST,
            nullptr, IID_PPV_ARGS(&r));
    return r;
}

static void barrier(ID3D12Resource *r, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
{
    D3D12_RESOURCE_BARRIER b = {};
    b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, before, after};
    list->ResourceBarrier(1, &b);
}

static double now_ms()
{
    LARGE_INTEGER c, f;
    QueryPerformanceCounter(&c);
    QueryPerformanceFrequency(&f);
    return 1000.0 * c.QuadPart / f.QuadPart;
}

static unsigned srgb8(float linear)
{
    float s = linear <= 0.0031308f ? linear * 12.92f : 1.055f * powf(linear, 1.0f / 2.4f) - 0.055f;
    return (unsigned)lroundf(s * 255.0f);
}

struct target
{
    const char *name;
    DXGI_FORMAT resource, copy, view[2]; // view[1] UNKNOWN: one view only
    D3D12_RESOURCE_FLAGS flags;
    unsigned bytes;                      // per pixel
    enum { BGRA8, RGBA8, A2BGR10, RGBA16F, R32UI } kind;
};

static const target targets[] = {
        {"bgra8 typeless", DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
                {DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_B8G8R8A8_UNORM}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 4, target::BGRA8},
        {"bgra8 unorm", DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM,
                {DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_B8G8R8A8_UNORM}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 4, target::BGRA8},
        {"rgba8 typeless", DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
                {DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 4, target::RGBA8},
        {"r10g10b10a2 unorm", DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
                {DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_UNKNOWN}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 4, target::A2BGR10},
        {"rgba16f", DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT,
                {DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_UNKNOWN}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 8, target::RGBA16F},
        {"r32 uint", DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32_UINT,
                {DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN}, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, 4, target::R32UI},
        {"r32 uint + UAV", DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32_UINT, {DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN},
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, 4, target::R32UI},
};

// The pattern a target starts with: bytes that neither repeat along a row nor compress to nothing
static void pattern(const target &t, UINT x, UINT y, uint8_t *p)
{
    uint32_t v = (x * 2654435761u) ^ (y * 40503u) ^ ((x * y) >> 3);
    switch (t.kind)
    {
        case target::RGBA16F:
        {
            // finite half floats: the exponent stays below 31
            uint16_t h[4] = {(uint16_t)(v & 0x7bff), (uint16_t)((v >> 7) & 0x7bff), (uint16_t)((v >> 13) & 0x7bff), 0x3c00};
            memcpy(p, h, 8);
            break;
        }
        default: memcpy(p, &v, 4); break;
    }
}

// What a clear with (0.5, 0.25, 1, 1) leaves through the view i
static void cleared(const target &t, int i, uint8_t *p, uint8_t *tolerance)
{
    const bool srgb = t.view[i] == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB || t.view[i] == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;
    const unsigned r = srgb ? srgb8(0.5f) : 128, g = srgb ? srgb8(0.25f) : 64;
    *tolerance = 1; // 127.5 and 63.75 may round either way
    switch (t.kind)
    {
        case target::BGRA8: p[0] = 255, p[1] = g, p[2] = r, p[3] = 255; break;
        case target::RGBA8: p[0] = r, p[1] = g, p[2] = 255, p[3] = 255; break;
        case target::A2BGR10:
        {
            uint32_t v = 512u | (256u << 10) | (1023u << 20) | (3u << 30);
            memcpy(p, &v, 4);
            *tolerance = 0; // compared as fields below
            break;
        }
        case target::RGBA16F:
        {
            uint16_t h[4] = {0x3800, 0x3400, 0x3c00, 0x3c00};
            memcpy(p, h, 8);
            *tolerance = 0;
            break;
        }
        case target::R32UI:
        {
            uint32_t v = 7; // the clear color is (7, ...) for this one
            memcpy(p, &v, 4);
            *tolerance = 0;
            break;
        }
    }
}

static bool same_pixel(const target &t, const uint8_t *got, const uint8_t *want, uint8_t tolerance)
{
    if (t.kind == target::A2BGR10)
    {
        uint32_t a, b;
        memcpy(&a, got, 4), memcpy(&b, want, 4);
        for (int shift = 0; shift < 30; shift += 10)
            if (abs((int)((a >> shift) & 1023) - (int)((b >> shift) & 1023)) > 1)
                return false;
        return (a >> 30) == (b >> 30);
    }
    for (unsigned i = 0; i < t.bytes; i++)
        if (abs((int)got[i] - (int)want[i]) > tolerance)
            return false;
    return true;
}

static void run(const target &t, UINT index)
{
    const UINT pitch = (width * t.bytes + 255) & ~255u;
    const UINT64 size = (UINT64)pitch * height;
    const D3D12_RECT rects[2] = {{(LONG)(width / 8), (LONG)(height / 8), (LONG)(width / 2), (LONG)(height / 2)},
            {(LONG)(width / 2), (LONG)(height / 2), (LONG)(width - 3), (LONG)(height - 5)}};
    const float color[4] = {t.kind == target::R32UI ? 7.0f : 0.5f, 0.25f, 1.0f, 1.0f};

    D3D12_HEAP_PROPERTIES heap = {D3D12_HEAP_TYPE_DEFAULT};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, width, height, 1, 1, t.resource, {1, 0},
            D3D12_TEXTURE_LAYOUT_UNKNOWN, t.flags};
    ID3D12Resource *texture = nullptr;
    HRESULT hr = device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST,
            nullptr, IID_PPV_ARGS(&texture));
    check(SUCCEEDED(hr), t.name, "creating the texture", hr);
    ID3D12Resource *up = buffer(size, D3D12_HEAP_TYPE_UPLOAD), *back = buffer(size, D3D12_HEAP_TYPE_READBACK);
    if (!texture || !up || !back)
    {
        check(false, t.name, "creating the buffers");
        return;
    }

    uint8_t *bytes = nullptr;
    up->Map(0, nullptr, (void **)&bytes);
    for (UINT y = 0; y < height; y++)
        for (UINT x = 0; x < width; x++)
            pattern(t, x, y, bytes + (UINT64)y * pitch + x * t.bytes);
    up->Unmap(0, nullptr);

    D3D12_CPU_DESCRIPTOR_HANDLE view[2];
    int view_count = t.view[1] == DXGI_FORMAT_UNKNOWN ? 1 : 2;
    for (int i = 0; i < view_count; i++)
    {
        D3D12_RENDER_TARGET_VIEW_DESC rtv = {t.view[i], D3D12_RTV_DIMENSION_TEXTURE2D};
        view[i] = rtvs->GetCPUDescriptorHandleForHeapStart();
        view[i].ptr += (index * 2 + i) * rtv_size;
        device->CreateRenderTargetView(texture, &rtv, view[i]);
    }

    D3D12_TEXTURE_COPY_LOCATION in_buffer = {up, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
    in_buffer.PlacedFootprint = {0, {t.copy, width, height, 1, pitch}};
    D3D12_TEXTURE_COPY_LOCATION out_buffer = in_buffer;
    out_buffer.pResource = back;
    D3D12_TEXTURE_COPY_LOCATION in_texture = {texture, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};

    list->CopyTextureRegion(&in_texture, 0, 0, 0, &in_buffer, nullptr);
    barrier(texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET);
    for (int i = 0; i < 2; i++)
        list->ClearRenderTargetView(view[i % view_count], color, 1, &rects[i]);
    barrier(texture, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyTextureRegion(&out_buffer, 0, 0, 0, &in_texture, nullptr);
    barrier(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
    if (!submit(t.name))
        return;

    uint8_t want[2][8], tolerance[2], kept[8];
    for (int i = 0; i < 2; i++)
        cleared(t, i % view_count, want[i], &tolerance[i]);
    long long wrong_kept = 0, wrong_cleared = 0;
    uint32_t sum = 2166136261u;
    D3D12_RANGE all = {0, (SIZE_T)size};
    back->Map(0, &all, (void **)&bytes);
    for (UINT y = 0; y < height; y++)
    {
        for (UINT x = 0; x < width; x++)
        {
            const uint8_t *p = bytes + (UINT64)y * pitch + x * t.bytes;
            int in = -1;
            for (int i = 0; i < 2; i++)
                if ((LONG)x >= rects[i].left && (LONG)x < rects[i].right && (LONG)y >= rects[i].top && (LONG)y < rects[i].bottom)
                    in = i;
            if (in < 0)
            {
                pattern(t, x, y, kept);
                if (memcmp(p, kept, t.bytes))
                    wrong_kept++;
                for (unsigned b = 0; b < t.bytes; b++)
                    sum = (sum ^ p[b]) * 16777619u;
            }
            else if (!same_pixel(t, p, want[in], tolerance[in]))
            {
                if (!wrong_cleared)
                    check(false, t.name, "first wrong cleared pixel: byte 0 and 1", p[0], p[1]);
                wrong_cleared++;
            }
        }
    }
    // Rectangle corners decide the rounding question for the report: one pixel of each is printed
    const uint8_t *c0 = bytes + (UINT64)rects[0].top * pitch + rects[0].left * t.bytes;
    const uint8_t *c1 = bytes + (UINT64)rects[1].top * pitch + rects[1].left * t.bytes;
    printf("%-18s pixels outside the rectangles: checksum %08x; first rectangle %02x %02x %02x %02x, second %02x %02x %02x %02x\n",
            t.name, sum, c0[0], c0[1], c0[2], c0[3], c1[0], c1[1], c1[2], c1[3]);
    D3D12_RANGE none = {0, 0};
    back->Unmap(0, &none);
    check(!wrong_kept, t.name, "pixels outside the rectangles changed", wrong_kept);
    check(!wrong_cleared, t.name, "pixels inside a rectangle are not the clear color", wrong_cleared);

    // The time of a clear of part of the target, which keeps the rest: one submission of all rounds, twice
    double best = 1e30;
    for (int pass = 0; pass < 2; pass++)
    {
        for (UINT i = 0; i < rounds; i++)
            list->ClearRenderTargetView(view[i % view_count], color, 1, &rects[i & 1]);
        double start = now_ms();
        if (!submit(t.name))
            return;
        double ms = (now_ms() - start) / rounds;
        if (ms < best)
            best = ms;
    }
    printf("time %-18s %.4f ms for each partial clear, best of 2 submissions of %u\n", t.name, best, rounds);

    // and the picture after them is still the same
    barrier(texture, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyTextureRegion(&out_buffer, 0, 0, 0, &in_texture, nullptr);
    if (!submit(t.name))
        return;
    uint32_t sum2 = 2166136261u;
    back->Map(0, &all, (void **)&bytes);
    for (UINT y = 0; y < height; y++)
        for (UINT x = 0; x < width; x++)
        {
            bool in = false;
            for (int i = 0; i < 2; i++)
                if ((LONG)x >= rects[i].left && (LONG)x < rects[i].right && (LONG)y >= rects[i].top && (LONG)y < rects[i].bottom)
                    in = true;
            if (in)
                continue;
            const uint8_t *p = bytes + (UINT64)y * pitch + x * t.bytes;
            for (unsigned b = 0; b < t.bytes; b++)
                sum2 = (sum2 ^ p[b]) * 16777619u;
        }
    back->Unmap(0, &none);
    check(sum2 == sum, t.name, "the pixels outside the rectangles changed during the repeated clears", sum2, sum);

    back->Release();
    up->Release();
    texture->Release();
}

int main(int argc, char **argv)
{
    setvbuf(stdout, nullptr, _IONBF, 0);
    if (argc > 2)
        width = atoi(argv[1]), height = atoi(argv[2]);
    if (argc > 3)
        rounds = atoi(argv[3]);

    if (FAILED(D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device))))
    {
        printf("no D3D12 device\n");
        return 2;
    }
    D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue));
    device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator));
    device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list));
    device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence));
    D3D12_DESCRIPTOR_HEAP_DESC heap_desc = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 2 * (UINT)(sizeof(targets) / sizeof(*targets))};
    device->CreateDescriptorHeap(&heap_desc, IID_PPV_ARGS(&rtvs));
    rtv_size = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
    if (!queue || !allocator || !list || !fence || !rtvs)
    {
        printf("no command queue, list, fence or view heap\n");
        return 2;
    }

    printf("targets of %ux%u\n", width, height);
    for (UINT i = 0; i < sizeof(targets) / sizeof(*targets); i++)
        run(targets[i], i);
    printf("%d failed\n", failed);
    return failed != 0;
}
