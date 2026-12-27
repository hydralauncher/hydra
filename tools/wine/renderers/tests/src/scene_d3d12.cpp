#include "scene.h"
#include <d3d12.h>
#include <dxgi1_4.h>
#include <stdio.h>
#include "../shaders/bytecode.h"

const code scene_shaders[5] = {CODE(scene_plain), CODE(scene_noise), CODE(scene_light), CODE(scene_blur), CODE(scene_branches)};

namespace
{
struct d3d12 : gpu
{
    static const UINT descriptors = 4096, upload_size = 24 << 20;
    // What one frame writes, which the next may not touch before the GPU is done.
    struct
    {
        ID3D12CommandAllocator *allocator;
        ID3D12Resource *upload, *garbage[texture_slots];
        BYTE *data;
        UINT used, garbage_count;
        UINT64 fence;
    } frames[frames_ahead] = {};
    ID3D12Device *device = nullptr;
    ID3D12CommandQueue *queue = nullptr;
    ID3D12GraphicsCommandList *list = nullptr;
    ID3D12Fence *fence = nullptr;
    HANDLE event = nullptr;
    UINT64 value = 0;
    UINT frame = 0, next_descriptor = 0, descriptor_size = 0;
    ID3D12DescriptorHeap *views = nullptr, *targets = nullptr;
    ID3D12RootSignature *root = nullptr, *mix_root = nullptr;
    ID3D12Resource *target = nullptr, *corners = nullptr;
    D3D12_CPU_DESCRIPTOR_HANDLE target_view = {};
    D3D12_VERTEX_BUFFER_VIEW corners_view = {};
    ID3D12Resource *textures[texture_slots] = {};
    D3D12_GPU_DESCRIPTOR_HANDLE resources[texture_slots] = {};
    ID3D12PipelineState *shaders[shader_slots] = {}, *mixer = nullptr;
    ID3D12Resource *values = nullptr;
    int texture_now = -1, shader_now = -1;

    ID3D12Resource *buffer(UINT64 size, D3D12_HEAP_TYPE type, D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE)
    {
        D3D12_HEAP_PROPERTIES heap = {type};
        D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, size, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
        D3D12_RESOURCE_STATES state = type == D3D12_HEAP_TYPE_UPLOAD ? D3D12_RESOURCE_STATE_GENERIC_READ
                : type == D3D12_HEAP_TYPE_READBACK ? D3D12_RESOURCE_STATE_COPY_DEST : D3D12_RESOURCE_STATE_COMMON;
        ID3D12Resource *r = nullptr;
        device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, nullptr, IID_PPV_ARGS(&r));
        return r;
    }

    void barrier(ID3D12Resource *r, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
    {
        D3D12_RESOURCE_BARRIER b = {};
        b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, before, after};
        list->ResourceBarrier(1, &b);
    }

    HRESULT signature(const D3D12_ROOT_SIGNATURE_DESC &desc, ID3D12RootSignature **into)
    {
        ID3DBlob *blob = nullptr, *text = nullptr;
        TRY("D3D12SerializeRootSignature", D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &text));
        TRY("CreateRootSignature", device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(into)));
        return S_OK;
    }

    HRESULT start() override
    {
        IDXGIFactory4 *factory = nullptr;
        IDXGIAdapter1 *from = nullptr;
        TRY("CreateDXGIFactory1", CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
        TRY("EnumAdapters1", factory->EnumAdapters1(0, &from));
        DXGI_ADAPTER_DESC1 about = {};
        from->GetDesc1(&about);
        snprintf(adapter, sizeof adapter, "%ls", about.Description);
        TRY("D3D12CreateDevice", D3D12CreateDevice(from, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device)));
        D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
        TRY("CreateCommandQueue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)));
        TRY("CreateFence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)));
        event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
        for (auto &f : frames)
        {
            TRY("CreateCommandAllocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&f.allocator)));
            if (!(f.upload = buffer(upload_size, D3D12_HEAP_TYPE_UPLOAD)))
                return error = "the upload buffer", E_OUTOFMEMORY;
            TRY("Map", f.upload->Map(0, nullptr, (void **)&f.data));
        }
        TRY("CreateCommandList", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, frames[0].allocator, nullptr, IID_PPV_ARGS(&list)));
        D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, descriptors, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE};
        TRY("CreateDescriptorHeap", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&views)));
        descriptor_size = device->GetDescriptorHandleIncrementSize(heap.Type);
        heap = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1};
        TRY("CreateDescriptorHeap", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&targets)));
        target_view = targets->GetCPUDescriptorHandleForHeapStart();

        D3D12_HEAP_PROPERTIES memory = {D3D12_HEAP_TYPE_DEFAULT};
        D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, target_width, target_height, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, {1, 0},
                D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET};
        D3D12_CLEAR_VALUE black = {desc.Format};
        TRY("the target", device->CreateCommittedResource(&memory, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, &black, IID_PPV_ARGS(&target)));
        device->CreateRenderTargetView(target, nullptr, target_view);

        const float data[8] = {0, 0, 1, 0, 0, 1, 1, 1};
        void *p;
        corners = buffer(256, D3D12_HEAP_TYPE_UPLOAD);
        TRY("Map", corners->Map(0, nullptr, &p));
        memcpy(p, data, sizeof data);
        corners->Unmap(0, nullptr);
        corners_view = {corners->GetGPUVirtualAddress(), sizeof data, 8};

        D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1};
        D3D12_ROOT_PARAMETER parameters[2] = {};
        parameters[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        parameters[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        parameters[1].DescriptorTable = {1, &range};
        parameters[1].ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        D3D12_STATIC_SAMPLER_DESC sampler = {D3D12_FILTER_MIN_MAG_MIP_POINT, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP};
        sampler.MaxLOD = D3D12_FLOAT32_MAX, sampler.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        HRESULT hr = signature({2, parameters, 1, &sampler, D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT}, &root);
        if (FAILED(hr))
            return hr;
        D3D12_ROOT_PARAMETER mix_parameters[2] = {};
        mix_parameters[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        mix_parameters[0].Constants = {0, 0, 1};
        mix_parameters[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
        return signature({2, mix_parameters, 0, nullptr, D3D12_ROOT_SIGNATURE_FLAG_NONE}, &mix_root);
    }

    HRESULT texture(int slot, UINT size, const UINT *data) override
    {
        auto &f = frames[frame % frames_ahead];
        if (textures[slot])
            f.garbage[f.garbage_count++] = textures[slot], textures[slot] = nullptr;
        D3D12_HEAP_PROPERTIES memory = {D3D12_HEAP_TYPE_DEFAULT};
        D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, size, size, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, {1, 0}, D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_RESOURCE_FLAG_NONE};
        TRY("CreateCommittedResource", device->CreateCommittedResource(&memory, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&textures[slot])));
        const UINT pitch = (size * 4 + 255) & ~255u, at = (f.used + 511) & ~511u;
        if (at + pitch * size > upload_size)
            return error = "the upload buffer is too small", E_OUTOFMEMORY;
        for (UINT y = 0; y < size; ++y)
            memcpy(f.data + at + y * pitch, data + y * size, size * 4);
        f.used = at + pitch * size;
        D3D12_TEXTURE_COPY_LOCATION to = {textures[slot], D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX}, from = {f.upload, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
        from.PlacedFootprint = {at, {desc.Format, size, size, 1, pitch}};
        list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
        barrier(textures[slot], D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        const UINT i = next_descriptor++ % descriptors;
        D3D12_CPU_DESCRIPTOR_HANDLE cpu = views->GetCPUDescriptorHandleForHeapStart();
        cpu.ptr += i * descriptor_size;
        device->CreateShaderResourceView(textures[slot], nullptr, cpu);
        resources[slot] = views->GetGPUDescriptorHandleForHeapStart();
        resources[slot].ptr += i * descriptor_size;
        texture_now = -1;
        return S_OK;
    }

    HRESULT shader(int slot, const void *code, size_t size, bool additive) override
    {
        if (shaders[slot])
            return error = "the slot is taken", E_FAIL;
        const D3D12_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0};
        D3D12_GRAPHICS_PIPELINE_STATE_DESC desc = {};
        desc.pRootSignature = root;
        desc.VS = CODE(scene_vs);
        desc.PS = {code, size};
        const D3D12_BLEND_DESC add = {FALSE, FALSE, {{additive, FALSE, D3D12_BLEND_ONE, D3D12_BLEND_ONE, D3D12_BLEND_OP_ADD, D3D12_BLEND_ONE, D3D12_BLEND_ONE,
                D3D12_BLEND_OP_ADD, D3D12_LOGIC_OP_NOOP, 15}}};
        desc.BlendState = add;
        desc.SampleMask = ~0u;
        desc.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID, desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        desc.RasterizerState.DepthClipEnable = TRUE;
        desc.InputLayout = {&element, 1};
        desc.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        desc.NumRenderTargets = 1, desc.RTVFormats[0] = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.SampleDesc.Count = 1;
        TRY("CreateGraphicsPipelineState", device->CreateGraphicsPipelineState(&desc, IID_PPV_ARGS(&shaders[slot])));
        shader_now = -1;
        return S_OK;
    }

    HRESULT begin() override
    {
        const float black[4] = {};
        const D3D12_VIEWPORT viewport = {0, 0, target_width, target_height, 0, 1};
        const D3D12_RECT scissor = {0, 0, target_width, target_height};
        list->OMSetRenderTargets(1, &target_view, FALSE, nullptr);
        list->ClearRenderTargetView(target_view, black, 0, nullptr);
        list->RSSetViewports(1, &viewport);
        list->RSSetScissorRects(1, &scissor);
        list->SetGraphicsRootSignature(root);
        list->SetDescriptorHeaps(1, &views);
        list->IASetVertexBuffers(0, 1, &corners_view);
        list->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        texture_now = shader_now = -1;
        return S_OK;
    }

    void draw(int left, int top, int width, int height, color_t color, int texture, int shader) override
    {
        const float data[12] = {left * 2.0f / target_width - 1, 1 - top * 2.0f / target_height, width * 2.0f / target_width, height * 2.0f / target_height,
                color.r, color.g, color.b, color.a};
        auto &f = frames[frame % frames_ahead];
        const UINT at = (f.used + 255) & ~255u;
        if (at + 256 > upload_size)
            return;
        memcpy(f.data + at, data, sizeof data);
        f.used = at + 256;
        if (shader != shader_now)
            list->SetPipelineState(shaders[shader]), shader_now = shader;
        if (texture != texture_now)
            list->SetGraphicsRootDescriptorTable(1, resources[texture]), texture_now = texture;
        list->SetGraphicsRootConstantBufferView(0, f.upload->GetGPUVirtualAddress() + at);
        list->DrawInstanced(4, 1, 0, 0);
    }

    HRESULT wait(UINT64 until)
    {
        if (fence->GetCompletedValue() < until)
        {
            TRY("SetEventOnCompletion", fence->SetEventOnCompletion(until, event));
            if (WaitForSingleObject(event, 20000) != WAIT_OBJECT_0)
                return error = "the GPU did not finish in 20 s", HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        }
        TRY("the device", device->GetDeviceRemovedReason());
        return S_OK;
    }

    HRESULT end() override
    {
        TRY("Close", list->Close());
        ID3D12CommandList *lists[] = {list};
        queue->ExecuteCommandLists(1, lists);
        TRY("Signal", queue->Signal(fence, ++value));
        frames[frame++ % frames_ahead].fence = value;
        auto &f = frames[frame % frames_ahead];
        HRESULT hr = wait(f.fence);
        if (FAILED(hr))
            return hr;
        for (; f.garbage_count; --f.garbage_count)
            f.garbage[f.garbage_count - 1]->Release();
        f.used = 0;
        f.allocator->Reset();
        TRY("Reset", list->Reset(f.allocator, nullptr));
        return S_OK;
    }

    HRESULT drain() override { return wait(value); }

    HRESULT fetch(ID3D12Resource *from, UINT64 size, void *data)
    {
        void *p;
        HRESULT hr = end();
        if (SUCCEEDED(hr))
            hr = drain();
        if (FAILED(hr))
            return hr;
        TRY("Map", from->Map(0, nullptr, &p));
        memcpy(data, p, size);
        from->Unmap(0, nullptr);
        from->Release();
        return S_OK;
    }

    HRESULT read(UINT *pixels) override
    {
        ID3D12Resource *readback = buffer(target_width * target_height * 4, D3D12_HEAP_TYPE_READBACK);
        barrier(target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
        D3D12_TEXTURE_COPY_LOCATION from = {target, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX}, to = {readback, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT};
        to.PlacedFootprint = {0, {DXGI_FORMAT_B8G8R8A8_UNORM, target_width, target_height, 1, target_width * 4}};
        list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
        barrier(target, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
        return fetch(readback, target_width * target_height * 4, pixels);
    }

    bool computes() override { return true; }

    HRESULT mix_begin(const UINT *data, UINT count) override
    {
        auto &f = frames[frame % frames_ahead];
        values = buffer(count * 4, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        memcpy(f.data, data, count * 4);
        f.used = count * 4;
        list->CopyBufferRegion(values, 0, f.upload, 0, count * 4);
        barrier(values, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        const D3D12_COMPUTE_PIPELINE_STATE_DESC desc = {mix_root, CODE(scene_mix)};
        TRY("CreateComputePipelineState", device->CreateComputePipelineState(&desc, IID_PPV_ARGS(&mixer)));
        return S_OK;
    }

    HRESULT mix(UINT rounds, UINT dispatches) override
    {
        const UINT groups = (UINT)values->GetDesc().Width / 4 / 64;
        list->SetComputeRootSignature(mix_root);
        list->SetPipelineState(mixer);
        list->SetComputeRoot32BitConstant(0, rounds, 0);
        list->SetComputeRootUnorderedAccessView(1, values->GetGPUVirtualAddress());
        for (UINT i = 0; i < dispatches; ++i)
        {
            D3D12_RESOURCE_BARRIER b = {D3D12_RESOURCE_BARRIER_TYPE_UAV};
            b.UAV.pResource = values;
            list->Dispatch(groups, 1, 1);
            list->ResourceBarrier(1, &b);
        }
        return end();
    }

    HRESULT mix_read(UINT *data, UINT count) override
    {
        ID3D12Resource *readback = buffer(count * 4, D3D12_HEAP_TYPE_READBACK);
        barrier(values, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        list->CopyBufferRegion(readback, 0, values, 0, count * 4);
        barrier(values, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        return fetch(readback, count * 4, data);
    }
};
}

gpu *make_gpu() { return new d3d12; }
