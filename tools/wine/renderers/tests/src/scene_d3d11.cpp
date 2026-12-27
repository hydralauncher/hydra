#include "scene.h"
#include <d3d11.h>
#include <stdio.h>
#include "../shaders/bytecode.h"

const code scene_shaders[5] = {CODE(scene_plain), CODE(scene_noise), CODE(scene_light), CODE(scene_blur), CODE(scene_branches)};

namespace
{
struct d3d11 : gpu
{
    ID3D11Device *device = nullptr;
    ID3D11DeviceContext *context = nullptr;
    ID3D11Texture2D *target = nullptr, *readback = nullptr;
    ID3D11RenderTargetView *view = nullptr;
    ID3D11Buffer *constants = nullptr;
    ID3D11BlendState *add = nullptr;
    ID3D11Texture2D *textures[texture_slots] = {};
    ID3D11ShaderResourceView *resources[texture_slots] = {};
    ID3D11PixelShader *shaders[shader_slots] = {};
    bool additive[shader_slots] = {};
    ID3D11Query *fences[frames_ahead] = {};
    UINT frame = 0;
    int texture_now = -1, shader_now = -1;
    ID3D11Buffer *values = nullptr, *values_read = nullptr, *rounds_buffer = nullptr;
    ID3D11UnorderedAccessView *values_view = nullptr;
    ID3D11ComputeShader *mixer = nullptr;

    HRESULT start() override
    {
        const D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
        TRY("D3D11CreateDevice", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &level, 1, D3D11_SDK_VERSION, &device, nullptr, &context));
        IDXGIDevice *dxgi = nullptr;
        IDXGIAdapter *from = nullptr;
        DXGI_ADAPTER_DESC about = {};
        if (SUCCEEDED(device->QueryInterface(IID_PPV_ARGS(&dxgi))) && SUCCEEDED(dxgi->GetAdapter(&from)) && SUCCEEDED(from->GetDesc(&about)))
            snprintf(adapter, sizeof adapter, "%ls", about.Description);
        D3D11_TEXTURE2D_DESC desc = {target_width, target_height, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
        TRY("CreateTexture2D", device->CreateTexture2D(&desc, nullptr, &target));
        TRY("CreateRenderTargetView", device->CreateRenderTargetView(target, nullptr, &view));
        desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        TRY("CreateTexture2D", device->CreateTexture2D(&desc, nullptr, &readback));
        D3D11_BUFFER_DESC buffer = {48, D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER, D3D11_CPU_ACCESS_WRITE, 0, 0};
        TRY("CreateBuffer", device->CreateBuffer(&buffer, nullptr, &constants));
        const float data[8] = {0, 0, 1, 0, 0, 1, 1, 1};
        D3D11_BUFFER_DESC corner_desc = {sizeof data, D3D11_USAGE_IMMUTABLE, D3D11_BIND_VERTEX_BUFFER, 0, 0, 0};
        D3D11_SUBRESOURCE_DATA init = {data};
        ID3D11Buffer *corners = nullptr;
        TRY("CreateBuffer", device->CreateBuffer(&corner_desc, &init, &corners));
        ID3D11VertexShader *vs = nullptr;
        ID3D11InputLayout *layout = nullptr;
        const D3D11_INPUT_ELEMENT_DESC element = {"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0};
        TRY("CreateVertexShader", device->CreateVertexShader(scene_vs, sizeof scene_vs, nullptr, &vs));
        TRY("CreateInputLayout", device->CreateInputLayout(&element, 1, scene_vs, sizeof scene_vs, &layout));
        D3D11_BLEND_DESC blend = {};
        blend.RenderTarget[0] = {TRUE, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, 15};
        TRY("CreateBlendState", device->CreateBlendState(&blend, &add));
        D3D11_RASTERIZER_DESC raster_desc = {D3D11_FILL_SOLID, D3D11_CULL_NONE};
        raster_desc.DepthClipEnable = TRUE;
        ID3D11RasterizerState *raster = nullptr;
        TRY("CreateRasterizerState", device->CreateRasterizerState(&raster_desc, &raster));
        D3D11_SAMPLER_DESC sampler_desc = {D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP,
                D3D11_TEXTURE_ADDRESS_CLAMP, 0, 1, D3D11_COMPARISON_NEVER, {}, 0, D3D11_FLOAT32_MAX};
        ID3D11SamplerState *sampler = nullptr;
        TRY("CreateSamplerState", device->CreateSamplerState(&sampler_desc, &sampler));
        const D3D11_QUERY_DESC event = {D3D11_QUERY_EVENT, 0};
        for (auto &f : fences)
            TRY("CreateQuery", device->CreateQuery(&event, &f));
        const UINT stride = 8, offset = 0;
        const D3D11_VIEWPORT viewport = {0, 0, target_width, target_height, 0, 1};
        context->IASetInputLayout(layout);
        context->IASetVertexBuffers(0, 1, &corners, &stride, &offset);
        context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        context->VSSetShader(vs, nullptr, 0);
        context->VSSetConstantBuffers(0, 1, &constants);
        context->PSSetConstantBuffers(0, 1, &constants);
        context->PSSetSamplers(0, 1, &sampler);
        context->RSSetState(raster);
        context->RSSetViewports(1, &viewport);
        return S_OK;
    }

    HRESULT texture(int slot, UINT size, const UINT *data) override
    {
        if (textures[slot])
            resources[slot]->Release(), textures[slot]->Release(), textures[slot] = nullptr, resources[slot] = nullptr;
        D3D11_TEXTURE2D_DESC desc = {size, size, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, {1, 0}, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE, 0, 0};
        D3D11_SUBRESOURCE_DATA init = {data, size * 4};
        TRY("CreateTexture2D", device->CreateTexture2D(&desc, &init, &textures[slot]));
        TRY("CreateShaderResourceView", device->CreateShaderResourceView(textures[slot], nullptr, &resources[slot]));
        texture_now = -1;
        return S_OK;
    }

    HRESULT shader(int slot, const void *code, size_t size, bool blend) override
    {
        if (shaders[slot])
            shaders[slot]->Release(), shaders[slot] = nullptr;
        TRY("CreatePixelShader", device->CreatePixelShader(code, size, nullptr, &shaders[slot]));
        additive[slot] = blend;
        shader_now = -1;
        return S_OK;
    }

    HRESULT begin() override
    {
        const float black[4] = {};
        context->OMSetRenderTargets(1, &view, nullptr);
        context->ClearRenderTargetView(view, black);
        texture_now = shader_now = -1;
        return S_OK;
    }

    void draw(int left, int top, int width, int height, color_t color, int texture, int shader) override
    {
        const float data[12] = {left * 2.0f / target_width - 1, 1 - top * 2.0f / target_height, width * 2.0f / target_width, height * 2.0f / target_height,
                color.r, color.g, color.b, color.a};
        D3D11_MAPPED_SUBRESOURCE map;
        if (shader != shader_now)
        {
            context->PSSetShader(shaders[shader], nullptr, 0);
            context->OMSetBlendState(additive[shader] ? add : nullptr, nullptr, ~0u);
            shader_now = shader;
        }
        if (texture != texture_now)
            context->PSSetShaderResources(0, 1, &resources[texture]), texture_now = texture;
        if (SUCCEEDED(context->Map(constants, 0, D3D11_MAP_WRITE_DISCARD, 0, &map)))
        {
            memcpy(map.pData, data, sizeof data);
            context->Unmap(constants, 0);
        }
        context->Draw(4, 0);
    }

    HRESULT wait(ID3D11Query *query)
    {
        ULONGLONG begun = GetTickCount64();
        HRESULT hr;
        BOOL done;
        while ((hr = context->GetData(query, &done, sizeof done, 0)) == S_FALSE && GetTickCount64() - begun < 20000)
            SwitchToThread();
        error = "the event query";
        return hr == S_FALSE ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : hr;
    }

    HRESULT end() override
    {
        context->End(fences[frame++ % frames_ahead]);
        context->Flush();
        return frame < frames_ahead ? S_OK : wait(fences[frame % frames_ahead]);
    }

    HRESULT drain() override { return frame ? wait(fences[(frame - 1) % frames_ahead]) : S_OK; }

    HRESULT read(UINT *pixels) override
    {
        D3D11_MAPPED_SUBRESOURCE map;
        context->CopyResource(readback, target);
        TRY("Map", context->Map(readback, 0, D3D11_MAP_READ, 0, &map));
        for (int y = 0; y < target_height; ++y)
            memcpy(pixels + y * target_width, (const BYTE *)map.pData + y * map.RowPitch, target_width * 4);
        context->Unmap(readback, 0);
        return S_OK;
    }

    bool computes() override { return true; }

    HRESULT mix_begin(const UINT *data, UINT count) override
    {
        D3D11_BUFFER_DESC desc = {count * 4, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS, 0, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, 4};
        D3D11_SUBRESOURCE_DATA init = {data};
        TRY("CreateBuffer", device->CreateBuffer(&desc, &init, &values));
        TRY("CreateUnorderedAccessView", device->CreateUnorderedAccessView(values, nullptr, &values_view));
        desc = {count * 4, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ, 0, 0};
        TRY("CreateBuffer", device->CreateBuffer(&desc, nullptr, &values_read));
        desc = {16, D3D11_USAGE_DEFAULT, D3D11_BIND_CONSTANT_BUFFER, 0, 0, 0};
        TRY("CreateBuffer", device->CreateBuffer(&desc, nullptr, &rounds_buffer));
        TRY("CreateComputeShader", device->CreateComputeShader(scene_mix, sizeof scene_mix, nullptr, &mixer));
        return S_OK;
    }

    HRESULT mix(UINT rounds, UINT dispatches) override
    {
        const UINT data[4] = {rounds};
        D3D11_BUFFER_DESC desc;
        values->GetDesc(&desc);
        context->UpdateSubresource(rounds_buffer, 0, nullptr, data, 0, 0);
        context->CSSetShader(mixer, nullptr, 0);
        context->CSSetConstantBuffers(0, 1, &rounds_buffer);
        context->CSSetUnorderedAccessViews(0, 1, &values_view, nullptr);
        for (UINT i = 0; i < dispatches; ++i)
            context->Dispatch(desc.ByteWidth / 4 / 64, 1, 1);
        return end();
    }

    HRESULT mix_read(UINT *data, UINT count) override
    {
        D3D11_MAPPED_SUBRESOURCE map;
        context->CopyResource(values_read, values);
        TRY("Map", context->Map(values_read, 0, D3D11_MAP_READ, 0, &map));
        memcpy(data, map.pData, count * 4);
        context->Unmap(values_read, 0);
        return S_OK;
    }
};
}

gpu *make_gpu() { return new d3d11; }
