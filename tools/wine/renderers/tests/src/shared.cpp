// D3D11: textures and fences that two devices of one process share, as the video players of
// games do it: Media Foundation has a device of its own, and the game's opens its pictures.
#include "common.h"
#include <d3d11_4.h>

struct Side { ID3D11Device5 *device; ID3D11DeviceContext4 *context; };

static bool side(Side &s)
{
    ID3D11Device *device = nullptr;
    ID3D11DeviceContext *context = nullptr;
    if (!check_hr("device", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, nullptr, 0,
                                              D3D11_SDK_VERSION, &device, nullptr, &context)))
        return false;
    return check_hr("device5", device->QueryInterface(IID_PPV_ARGS(&s.device))) && check_hr("context4", context->QueryInterface(IID_PPV_ARGS(&s.context)));
}

static void wait(Side &s)
{
    const D3D11_QUERY_DESC desc = {D3D11_QUERY_EVENT, 0};
    ID3D11Query *query = nullptr;
    s.device->CreateQuery(&desc, &query);
    s.context->End(query);
    BOOL done = FALSE;
    while (s.context->GetData(query, &done, sizeof done, 0) == S_FALSE)
        Sleep(0);
    query->Release();
}

// The first numbers of each plane, as this device sees them
static void read(Side &s, ID3D11Texture2D *texture, int got[2])
{
    got[0] = got[1] = -1;
    D3D11_TEXTURE2D_DESC desc;
    texture->GetDesc(&desc);
    const bool planes = desc.Format == DXGI_FORMAT_NV12;
    desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = desc.MiscFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    ID3D11Texture2D *staging = nullptr;
    if (!check_hr("staging", s.device->CreateTexture2D(&desc, nullptr, &staging)))
        return;
    s.context->CopyResource(staging, texture);
    D3D11_MAPPED_SUBRESOURCE map;
    if (check_hr("map", s.context->Map(staging, 0, D3D11_MAP_READ, 0, &map)))
    {
        got[0] = ((BYTE *)map.pData)[0];
        got[1] = ((BYTE *)map.pData)[planes ? map.RowPitch * desc.Height : 1];
        s.context->Unmap(staging, 0);
    }
    staging->Release();
}

static void texture(Side &a, Side &b, const char *name, DXGI_FORMAT format, UINT misc)
{
    D3D11_TEXTURE2D_DESC desc = {64, 64, 1, 1, format, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET, 0, misc};
    char step[64];
    auto STEP = [&](const char *what, HRESULT hr) {
        snprintf(step, sizeof step, "%s_%s", name, what);
        return check(step, SUCCEEDED(hr), "0x%08lx", (unsigned long)hr);
    };
    ID3D11Texture2D *mine = nullptr, *theirs = nullptr;
    if (!STEP("create", a.device->CreateTexture2D(&desc, nullptr, &mine)))
        return;
    HANDLE handle = nullptr;
    HRESULT hr;
    if (misc & D3D11_RESOURCE_MISC_SHARED_NTHANDLE)
    {
        IDXGIResource1 *resource = nullptr;
        mine->QueryInterface(&resource);
        hr = resource->CreateSharedHandle(nullptr, DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE, nullptr, &handle);
        resource->Release();
    }
    else
    {
        IDXGIResource *resource = nullptr;
        mine->QueryInterface(&resource);
        hr = resource->GetSharedHandle(&handle);
        resource->Release();
    }
    if (!STEP("handle", hr) || !STEP("handle_set", handle ? S_OK : E_HANDLE))
        return;
    hr = misc & D3D11_RESOURCE_MISC_SHARED_NTHANDLE ? b.device->OpenSharedResource1(handle, IID_PPV_ARGS(&theirs)) : b.device->OpenSharedResource(handle, IID_PPV_ARGS(&theirs));
    if (!STEP("open", hr))
        return;
    D3D11_TEXTURE2D_DESC seen;
    theirs->GetDesc(&seen);
    snprintf(step, sizeof step, "%s_desc", name);
    check(step, seen.Width == 64 && seen.Height == 64 && seen.Format == format && seen.MiscFlags == misc, "%ux%u, format %u, flags %#x", seen.Width, seen.Height, seen.Format, seen.MiscFlags);
    IDXGIKeyedMutex *lock_a = nullptr, *lock_b = nullptr;
    if (misc & D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX && (!STEP("mutex", mine->QueryInterface(&lock_a)) || !STEP("mutex", theirs->QueryInterface(&lock_b))))
        return;
    bool right = true;
    int got[2] = {}, want[2] = {};
    BYTE data[64 * 64 * 4];
    for (int round = 0; right && round < 5; ++round)
    {
        // Another picture each time
        const UINT pitch = format == DXGI_FORMAT_NV12 ? 64 : 256;
        for (UINT i = 0; i < sizeof data; ++i)
            data[i] = format == DXGI_FORMAT_NV12 ? (i < 64 * 64 ? 40 + round : 140 + round) : (i & 1 ? 140 + round : 40 + round);
        want[0] = 40 + round, want[1] = 140 + round;
        if (lock_a && !STEP("lock", lock_a->AcquireSync(0, 1000)))
            return;
        a.context->UpdateSubresource(mine, 0, nullptr, data, pitch, 0);
        if (lock_a)
            STEP("unlock", lock_a->ReleaseSync(1));
        else
            wait(a);
        if (lock_b && !STEP("lock_other", lock_b->AcquireSync(1, 1000)))
            return;
        read(b, theirs, got);
        if (lock_b)
            STEP("unlock_other", lock_b->ReleaseSync(0));
        right = got[0] == want[0] && got[1] == want[1];
    }
    snprintf(step, sizeof step, "%s_picture", name);
    check(step, right, "%d %d instead of %d %d", got[0], got[1], want[0], want[1]);
    // The first device lets go; the second one's stays whole.
    if (lock_a) lock_a->Release();
    mine->Release();
    a.context->Flush();
    if (lock_b) lock_b->AcquireSync(0, 1000);
    read(b, theirs, got);
    snprintf(step, sizeof step, "%s_outlives", name);
    check(step, got[0] == want[0] && got[1] == want[1], "%d %d instead of %d %d", got[0], got[1], want[0], want[1]);
    if (lock_b) lock_b->ReleaseSync(0), lock_b->Release();
    theirs->Release();
}

static void fence(Side &a, Side &b, const char *name, D3D11_FENCE_FLAG flags)
{
    char step[64];
    auto STEP = [&](const char *what, HRESULT hr) {
        snprintf(step, sizeof step, "%s_%s", name, what);
        return check(step, SUCCEEDED(hr), "0x%08lx", (unsigned long)hr);
    };
    ID3D11Fence *mine = nullptr, *theirs = nullptr;
    if (!STEP("create", a.device->CreateFence(3, flags, IID_PPV_ARGS(&mine))))
        return;
    snprintf(step, sizeof step, "%s_start", name);
    check(step, mine->GetCompletedValue() == 3, "%llu", (unsigned long long)mine->GetCompletedValue());
    if (flags & D3D11_FENCE_FLAG_SHARED)
    {
        HANDLE handle = nullptr;
        if (!STEP("handle", mine->CreateSharedHandle(nullptr, GENERIC_ALL, nullptr, &handle)) || !STEP("open", b.device->OpenSharedFence(handle, IID_PPV_ARGS(&theirs))))
            return;
        CloseHandle(handle);
    }
    else
        theirs = mine, theirs->AddRef();
    HANDLE event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (STEP("event", theirs->SetEventOnCompletion(4, event)))
    {
        snprintf(step, sizeof step, "%s_early", name);
        check(step, WaitForSingleObject(event, 20) == WAIT_TIMEOUT, "the event came before the signal");
        STEP("signal", a.context->Signal(mine, 4));
        a.context->Flush();
        snprintf(step, sizeof step, "%s_signalled", name);
        check(step, WaitForSingleObject(event, 2000) == WAIT_OBJECT_0 && theirs->GetCompletedValue() == 4, "%llu", (unsigned long long)theirs->GetCompletedValue());
    }
    CloseHandle(event);
    theirs->Release(), mine->Release();
}

int main(int argc, char **argv)
{
    start("shared-d3d11", argc, argv);
    Side a, b;
    if (!side(a) || !side(b))
        return finish(3);
    fence(a, a, "fence", D3D11_FENCE_FLAG_NONE);
    fence(a, b, "shared_fence", D3D11_FENCE_FLAG_SHARED);
    const struct { const char *name; DXGI_FORMAT format; } formats[] = {{"rgba", DXGI_FORMAT_R8G8B8A8_UNORM}, {"bgra", DXGI_FORMAT_B8G8R8A8_UNORM}, {"nv12", DXGI_FORMAT_NV12}};
    for (auto &f : formats)
    {
        char name[32];
        texture(a, b, f.name, f.format, D3D11_RESOURCE_MISC_SHARED);
        snprintf(name, sizeof name, "%s_mutex", f.name);
        texture(a, b, name, f.format, D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX);
        snprintf(name, sizeof name, "%s_nt", f.name);
        texture(a, b, name, f.format, D3D11_RESOURCE_MISC_SHARED_NTHANDLE | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX);
    }
    return finish(0);
}
