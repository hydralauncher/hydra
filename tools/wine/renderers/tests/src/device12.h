// A D3D12 device, its one command list, and how to fill, run and read them.
#pragma once
#include "common.h"
#include <d3d12.h>
#include <dxgi1_6.h>

static ID3D12Device *device;
static ID3D12CommandQueue *queue;
static ID3D12CommandAllocator *allocator;
static ID3D12GraphicsCommandList *list;
static ID3D12Fence *fence;
static ID3D12DescriptorHeap *views;
static UINT view_size;
static UINT64 fence_value;

static ID3D12Resource *buffer(UINT64 size, D3D12_HEAP_TYPE type, D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE)
{
    D3D12_HEAP_PROPERTIES heap = {type};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, size, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0},
            D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
    D3D12_RESOURCE_STATES state = type == D3D12_HEAP_TYPE_UPLOAD ? D3D12_RESOURCE_STATE_GENERIC_READ
            : type == D3D12_HEAP_TYPE_READBACK ? D3D12_RESOURCE_STATE_COPY_DEST : D3D12_RESOURCE_STATE_COMMON;
    ID3D12Resource *r = nullptr;
    device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, nullptr, IID_PPV_ARGS(&r));
    return r;
}

static ID3D12Resource *upload(const void *data, UINT size)
{
    ID3D12Resource *r = buffer((size + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
    void *p;
    if (r && SUCCEEDED(r->Map(0, nullptr, &p)))
        memcpy(p, data, size), r->Unmap(0, nullptr);
    return r;
}

static ID3D12Resource *texture(UINT width, UINT height, DXGI_FORMAT format, D3D12_RESOURCE_FLAGS flags,
        D3D12_RESOURCE_STATES state, const D3D12_CLEAR_VALUE *clear = nullptr)
{
    D3D12_HEAP_PROPERTIES heap = {D3D12_HEAP_TYPE_DEFAULT};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, width, height, 1, 1, format, {1, 0},
            D3D12_TEXTURE_LAYOUT_UNKNOWN, flags};
    ID3D12Resource *r = nullptr;
    device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, clear, IID_PPV_ARGS(&r));
    return r;
}

static void barrier(ID3D12Resource *r, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
{
    D3D12_RESOURCE_BARRIER b = {};
    b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, before, after};
    list->ResourceBarrier(1, &b);
}

static D3D12_TEXTURE_COPY_LOCATION placed(ID3D12Resource *r, DXGI_FORMAT format, UINT width, UINT height)
{
    D3D12_TEXTURE_COPY_LOCATION l = {r, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
    l.PlacedFootprint = {0, {format, width, height, 1, 256}};
    return l;
}

static D3D12_CPU_DESCRIPTOR_HANDLE cpu_view(UINT i)
{
    D3D12_CPU_DESCRIPTOR_HANDLE h = views->GetCPUDescriptorHandleForHeapStart();
    h.ptr += i * view_size;
    return h;
}

static bool submit(const char *name)
{
    if (!check_hr(name, list->Close()))
        return false;
    ID3D12CommandList *lists[] = {list};
    queue->ExecuteCommandLists(1, lists);
    HANDLE event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    queue->Signal(fence, ++fence_value);
    fence->SetEventOnCompletion(fence_value, event);
    bool done = WaitForSingleObject(event, 20000) == WAIT_OBJECT_0;
    CloseHandle(event);
    if (!done)
        return check(name, false, "the GPU did not finish in 20 s");
    if (!check_hr(name, device->GetDeviceRemovedReason()))
        return false;
    allocator->Reset();
    list->Reset(allocator, nullptr);
    return true;
}

static ID3D12RootSignature *root_signature(const char *name, const D3D12_ROOT_SIGNATURE_DESC &desc)
{
    ID3DBlob *blob = nullptr, *error = nullptr;
    ID3D12RootSignature *r = nullptr;
    if (check_hr(name, D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &error)))
        check_hr(name, device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(&r)));
    return r;
}

template <typename T>
static T feature(D3D12_FEATURE which, T data = {})
{
    if (FAILED(device->CheckFeatureSupport(which, &data, sizeof data)))
        data = {};
    return data;
}
