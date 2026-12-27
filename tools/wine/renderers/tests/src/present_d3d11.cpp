#include "present.h"
#include <d3d11_1.h>
#include <dxgi1_5.h>

namespace
{
struct d3d11 : presenter
{
    ID3D11Device *device = nullptr;
    ID3D11DeviceContext *context = nullptr;
    ID3D11DeviceContext1 *context1 = nullptr;
    IDXGISwapChain1 *chain = nullptr;
    ID3D11Texture2D *back = nullptr, *read = nullptr;
    ID3D11RenderTargetView *view = nullptr;
    HANDLE latency = nullptr;
    // Without tearing allowed a flip chain may stay paced by the compositor.
    static const UINT flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING | DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT
            | DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH;
    bool full = false;

    HRESULT start(HWND window, UINT width, UINT height) override
    {
        const D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0};
        TRY("D3D11CreateDevice", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, levels, 2, D3D11_SDK_VERSION, &device, nullptr, &context));
        TRY("ID3D11DeviceContext1", context->QueryInterface(IID_PPV_ARGS(&context1)));
        IDXGIDevice *dxgi = nullptr;
        IDXGIAdapter *adapter = nullptr;
        IDXGIFactory2 *factory = nullptr;
        TRY("IDXGIDevice", device->QueryInterface(IID_PPV_ARGS(&dxgi)));
        TRY("GetAdapter", dxgi->GetAdapter(&adapter));
        TRY("IDXGIFactory2", adapter->GetParent(IID_PPV_ARGS(&factory)));
        DXGI_SWAP_CHAIN_DESC1 desc = {};
        desc.Width = width, desc.Height = height;
        desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        desc.SampleDesc.Count = 1;
        desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        desc.BufferCount = 3;
        desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        desc.Flags = flags;
        TRY("CreateSwapChainForHwnd", factory->CreateSwapChainForHwnd(device, window, &desc, nullptr, nullptr, &chain));
        factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER);
        IDXGISwapChain2 *chain2 = nullptr;
        if (SUCCEEDED(chain->QueryInterface(IID_PPV_ARGS(&chain2))))
        {
            latency = chain2->GetFrameLatencyWaitableObject();
            chain2->Release();
        }
        return buffers();
    }

    HRESULT buffers()
    {
        TRY("GetBuffer", chain->GetBuffer(0, IID_PPV_ARGS(&back)));
        TRY("CreateRenderTargetView", device->CreateRenderTargetView(back, nullptr, &view));
        D3D11_TEXTURE2D_DESC desc;
        back->GetDesc(&desc);
        desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.MiscFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        TRY("the readback texture", device->CreateTexture2D(&desc, nullptr, &read));
        return S_OK;
    }

    HRESULT resize(UINT width, UINT height) override
    {
        context->ClearState();
        view->Release(), back->Release(), read->Release();
        view = nullptr, back = read = nullptr;
        TRY("ResizeBuffers", chain->ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, flags));
        return buffers();
    }

    HRESULT draw(UINT width, UINT height, const UINT colors[5], UINT *got) override
    {
        D3D11_TEXTURE2D_DESC desc;
        back->GetDesc(&desc);
        if (desc.Width != width || desc.Height != height)
        {
            error = "the size of the back buffer";
            return E_UNEXPECTED;
        }
        for (int i = 0; i < 5; ++i)
        {
            const float color[4] = {(colors[i] >> 16) / 255.0f, (colors[i] >> 8 & 255) / 255.0f, (colors[i] & 255) / 255.0f, 1};
            D3D11_RECT r = part(width, height, i);
            context1->ClearView(view, color, &r, 1);
        }
        if (!got)
            return S_OK;
        context->CopyResource(read, back);
        D3D11_MAPPED_SUBRESOURCE map;
        TRY("reading back", context->Map(read, 0, D3D11_MAP_READ, 0, &map));
        for (int i = 0; i < 5; ++i)
        {
            POINT p = place(width, height, i);
            const BYTE *t = (const BYTE *)map.pData + p.y * map.RowPitch + p.x * 4;
            got[i] = t[0] << 16 | t[1] << 8 | t[2];
        }
        context->Unmap(read, 0);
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

    IUnknown *swap_chain() override { return chain; }
    IUnknown *owner() override { return device; }

    HRESULT drain() override
    {
        ID3D11Query *query = nullptr;
        D3D11_QUERY_DESC desc = {D3D11_QUERY_EVENT, 0};
        TRY("CreateQuery", device->CreateQuery(&desc, &query));
        context->End(query);
        BOOL done;
        HRESULT hr = until_done([&] { return context->GetData(query, &done, sizeof done, 0); });
        error = "the event query";
        query->Release();
        return hr;
    }
};
}

presenter *present_d3d11() { return new d3d11; }
