// D3D12: resources and fences that a game creates to share. Wine's Mac driver cannot export
// Vulkan memory or semaphores, so sharing may fail, but with an error: the objects have to
// work inside their device, and no call may end the process.
#include "device12.h"

static const char *step = "start";

static LONG WINAPI crashed(EXCEPTION_POINTERS *e)
{
    if (e->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION)
        return EXCEPTION_CONTINUE_SEARCH;
    check(step, false, "access violation at %p", e->ExceptionRecord->ExceptionAddress);
    ExitThread(1);
}

// Each part has a thread of its own, so that a crash in one leaves the others to run. That does
// not help when Wine's Vulkan loader meets the fault: it ends the process with exit code 3.
static void run(const char *name, void (*part)())
{
    HANDLE thread = CreateThread(nullptr, 0, [](void *p) -> DWORD { ((void (*)())p)(); return 0; }, (void *)part, 0, nullptr);
    if (WaitForSingleObject(thread, 30000) != WAIT_OBJECT_0)
    {
        check(name, false, "no end after 30 s, at %s", step);
        ExitProcess(finish(1));
    }
    CloseHandle(thread);
}

// A handle that opens, or an error and no handle
static void share(const char *name, ID3D12DeviceChild *object, REFIID iid)
{
    static char text[64];
    snprintf(text, sizeof text, "%s_handle", name);
    step = text;
    HANDLE handle = nullptr;
    HRESULT hr = device->CreateSharedHandle(object, nullptr, GENERIC_ALL, nullptr, &handle);
    info(step, "0x%08lx", (unsigned long)hr);
    if (FAILED(hr))
    {
        check(step, !handle, "0x%08lx, but with the handle %p", (unsigned long)hr, handle);
        return;
    }
    if (!check(step, handle, "success without a handle"))
        return;
    IUnknown *opened = nullptr;
    hr = device->OpenSharedHandle(handle, iid, (void **)&opened);
    check(step, SUCCEEDED(hr) && opened, "a handle that does not open, 0x%08lx", (unsigned long)hr);
    if (opened)
        opened->Release();
    CloseHandle(handle);
}

static ID3D12Resource *create(const char *name, const D3D12_RESOURCE_DESC &desc)
{
    step = name;
    D3D12_HEAP_PROPERTIES heap = {D3D12_HEAP_TYPE_DEFAULT};
    ID3D12Resource *r = nullptr;
    HRESULT hr = device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_SHARED, &desc, D3D12_RESOURCE_STATE_COMMON, nullptr, IID_PPV_ARGS(&r));
    check(name, SUCCEEDED(hr) && r, "HRESULT 0x%08lx", (unsigned long)hr);
    return r;
}

static void test_fence()
{
    step = "shared_fence";
    ID3D12Fence *shared = nullptr;
    HRESULT hr = device->CreateFence(3, D3D12_FENCE_FLAG_SHARED, IID_PPV_ARGS(&shared));
    if (!check("shared_fence", SUCCEEDED(hr) && shared, "HRESULT 0x%08lx", (unsigned long)hr))
        return;
    share("shared_fence", shared, __uuidof(ID3D12Fence));
    step = "shared_fence_signal";
    HANDLE event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    shared->SetEventOnCompletion(4, event);
    const bool early = WaitForSingleObject(event, 20) == WAIT_OBJECT_0;
    queue->Signal(shared, 4);
    const bool came = WaitForSingleObject(event, 5000) == WAIT_OBJECT_0;
    check(step, !early && came && shared->GetCompletedValue() == 4, "early %d, came %d, value %llu", early, came,
            (unsigned long long)shared->GetCompletedValue());
    CloseHandle(event);
}

static void test_texture()
{
    const D3D12_RESOURCE_DESC flat = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, 64, 64, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0},
            D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS};
    if (ID3D12Resource *picture = create("shared_texture", flat))
    {
        share("shared_texture", picture, __uuidof(ID3D12Resource));
        step = "shared_texture_picture";
        static BYTE data[64 * 256];
        for (UINT i = 0; i < sizeof data; ++i)
            data[i] = (BYTE)(i * 7 + i / 256);
        ID3D12Resource *from = upload(data, sizeof data), *to = buffer(sizeof data, D3D12_HEAP_TYPE_READBACK);
        const D3D12_TEXTURE_COPY_LOCATION there = {picture, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
        const D3D12_TEXTURE_COPY_LOCATION source = placed(from, flat.Format, 64, 64), target = placed(to, flat.Format, 64, 64);
        barrier(picture, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST);
        list->CopyTextureRegion(&there, 0, 0, 0, &source, nullptr);
        barrier(picture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
        list->CopyTextureRegion(&target, 0, 0, 0, &there, nullptr);
        void *seen = nullptr;
        if (submit("shared_texture_copy") && check_hr("shared_texture_map", to->Map(0, nullptr, &seen)))
            check(step, !memcmp(seen, data, sizeof data), "another picture came back");
        picture->Release();
    }
}

static void test_buffer()
{
    const D3D12_RESOURCE_DESC line = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, 65536, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0},
            D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_RESOURCE_FLAG_NONE};
    if (ID3D12Resource *words = create("shared_buffer", line))
    {
        share("shared_buffer", words, __uuidof(ID3D12Resource));
        words->Release();
    }
}

int main(int argc, char **argv)
{
    start("shared-d3d12", argc, argv);
    D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    if (!check_hr("device", D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device)))
            || !check_hr("queue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)))
            || !check_hr("allocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)))
            || !check_hr("list", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list)))
            || !check_hr("fence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence))))
        return finish(3);
    AddVectoredExceptionHandler(1, crashed);

    run("texture_part", test_texture);
    run("buffer_part", test_buffer);
    run("fence_part", test_fence);
    return finish(0);
}
