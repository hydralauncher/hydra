#include "present.h"
#include <d3d12.h>
#include <dxgi1_5.h>

namespace
{
struct d3d12 : presenter
{
    static const UINT count = 3;
    static const UINT flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING | DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
    ID3D12Device *device = nullptr;
    ID3D12CommandQueue *queue = nullptr;
    ID3D12CommandAllocator *allocators[count] = {};
    ID3D12GraphicsCommandList *list = nullptr;
    ID3D12DescriptorHeap *views = nullptr;
    ID3D12Resource *backs[count] = {}, *read = nullptr;
    ID3D12Fence *fence = nullptr;
    UINT64 value = 0, used[count] = {};
    IDXGISwapChain3 *chain = nullptr;
    HANDLE latency = nullptr, event = nullptr;
    bool full = false;

    HRESULT start(HWND window, UINT width, UINT height) override
    {
        IDXGIFactory4 *factory = nullptr;
        TRY("CreateDXGIFactory1", CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
        TRY("D3D12CreateDevice", D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device)));
        D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
        TRY("CreateCommandQueue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)));
        for (auto &a : allocators)
            TRY("CreateCommandAllocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&a)));
        TRY("CreateCommandList", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocators[0], nullptr, IID_PPV_ARGS(&list)));
        list->Close();
        TRY("CreateFence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)));
        event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
        D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, count};
        TRY("CreateDescriptorHeap", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&views)));
        DXGI_SWAP_CHAIN_DESC1 desc = {};
        desc.Width = width, desc.Height = height;
        desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        desc.SampleDesc.Count = 1;
        desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        desc.BufferCount = count;
        desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        desc.Flags = flags;
        IDXGISwapChain1 *first = nullptr;
        TRY("CreateSwapChainForHwnd", factory->CreateSwapChainForHwnd(queue, window, &desc, nullptr, nullptr, &first));
        TRY("IDXGISwapChain3", first->QueryInterface(IID_PPV_ARGS(&chain)));
        factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER);
        latency = chain->GetFrameLatencyWaitableObject();
        return buffers();
    }

    HRESULT buffers()
    {
        UINT step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
        D3D12_CPU_DESCRIPTOR_HANDLE h = views->GetCPUDescriptorHandleForHeapStart();
        for (UINT i = 0; i < count; ++i, h.ptr += step)
        {
            TRY("GetBuffer", chain->GetBuffer(i, IID_PPV_ARGS(&backs[i])));
            device->CreateRenderTargetView(backs[i], nullptr, h);
        }
        D3D12_RESOURCE_DESC back = backs[0]->GetDesc();
        UINT64 size = 0;
        device->GetCopyableFootprints(&back, 0, 1, 0, nullptr, nullptr, nullptr, &size);
        D3D12_HEAP_PROPERTIES heap = {D3D12_HEAP_TYPE_READBACK};
        D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, size, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_RESOURCE_FLAG_NONE};
        TRY("the readback buffer", device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&read)));
        return S_OK;
    }

    HRESULT wait(UINT64 until)
    {
        if (fence->GetCompletedValue() >= until)
            return S_OK;
        TRY("SetEventOnCompletion", fence->SetEventOnCompletion(until, event));
        if (WaitForSingleObject(event, 10000) == WAIT_OBJECT_0)
            return S_OK;
        error = "the GPU did not finish in 10 s";
        return E_FAIL;
    }

    IUnknown *swap_chain() override { return chain; }
    IUnknown *owner() override { return queue; }

    HRESULT drain() override
    {
        TRY("Signal", queue->Signal(fence, ++value));
        return wait(value);
    }

    HRESULT resize(UINT width, UINT height) override
    {
        HRESULT hr = drain();
        if (FAILED(hr))
            return hr;
        for (auto &b : backs)
            b->Release(), b = nullptr;
        read->Release(), read = nullptr;
        TRY("ResizeBuffers", chain->ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, flags));
        return buffers();
    }

    void barrier(ID3D12Resource *r, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
    {
        D3D12_RESOURCE_BARRIER b = {};
        b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, before, after};
        list->ResourceBarrier(1, &b);
    }

    HRESULT draw(UINT width, UINT height, const UINT colors[5], UINT *got) override
    {
        UINT i = chain->GetCurrentBackBufferIndex();
        D3D12_RESOURCE_DESC desc = backs[i]->GetDesc();
        if (desc.Width != width || desc.Height != height)
        {
            error = "the size of the back buffer";
            return E_UNEXPECTED;
        }
        HRESULT hr = wait(used[i]);
        if (FAILED(hr))
            return hr;
        allocators[i]->Reset();
        list->Reset(allocators[i], nullptr);
        barrier(backs[i], D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET);
        D3D12_CPU_DESCRIPTOR_HANDLE h = views->GetCPUDescriptorHandleForHeapStart();
        h.ptr += i * device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
        for (int n = 0; n < 5; ++n)
        {
            const float color[4] = {(colors[n] >> 16) / 255.0f, (colors[n] >> 8 & 255) / 255.0f, (colors[n] & 255) / 255.0f, 1};
            D3D12_RECT r = part(width, height, n);
            list->ClearRenderTargetView(h, color, 1, &r);
        }
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT layout = {};
        if (got)
        {
            device->GetCopyableFootprints(&desc, 0, 1, 0, &layout, nullptr, nullptr, nullptr);
            barrier(backs[i], D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
            D3D12_TEXTURE_COPY_LOCATION from = {backs[i], D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX}, to = {read, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
            to.PlacedFootprint = layout;
            list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
        }
        barrier(backs[i], got ? D3D12_RESOURCE_STATE_COPY_SOURCE : D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT);
        TRY("Close", list->Close());
        ID3D12CommandList *lists[] = {list};
        queue->ExecuteCommandLists(1, lists);
        TRY("Signal", queue->Signal(fence, ++value));
        used[i] = value;
        if (!got)
            return S_OK;
        if (FAILED(hr = wait(value)))
            return hr;
        BYTE *data;
        TRY("reading back", read->Map(0, nullptr, (void **)&data));
        for (int n = 0; n < 5; ++n)
        {
            POINT p = place(width, height, n);
            const BYTE *t = data + p.y * layout.Footprint.RowPitch + p.x * 4;
            got[n] = t[0] << 16 | t[1] << 8 | t[2];
        }
        read->Unmap(0, nullptr);
        return S_OK;
    }

    HRESULT present(UINT sync) override
    {
        TRY("Present", chain->Present(sync, sync || full ? 0 : DXGI_PRESENT_ALLOW_TEARING));
        return S_OK;
    }

    HRESULT fullscreen(bool on, UINT width, UINT height) override
    {
        TRY("SetFullscreenState", chain->SetFullscreenState(on, nullptr));
        BOOL state = !on;
        chain->GetFullscreenState(&state, nullptr);
        if (!state == on)
        {
            error = "the state after SetFullscreenState";
            return E_UNEXPECTED;
        }
        full = on;
        return resize(width, height);
    }

    int wait_latency() override { return latency ? WaitForSingleObject(latency, 2000) == WAIT_OBJECT_0 : -1; }
};
}

presenter *present_d3d12() { return new d3d12; }
