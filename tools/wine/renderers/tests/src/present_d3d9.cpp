#include "present.h"
#include <d3d9.h>

namespace
{
struct d3d9 : presenter
{
    IDirect3D9 *d3d = nullptr;
    IDirect3DDevice9 *device = nullptr;
    IDirect3DSurface9 *read = nullptr;
    D3DPRESENT_PARAMETERS chain = {};
    UINT interval = 1;

    HRESULT start(HWND window, UINT width, UINT height) override
    {
        if (!(d3d = Direct3DCreate9(D3D_SDK_VERSION)))
        {
            error = "Direct3DCreate9";
            return E_FAIL;
        }
        chain.BackBufferWidth = width, chain.BackBufferHeight = height;
        chain.BackBufferFormat = D3DFMT_X8R8G8B8;
        chain.BackBufferCount = 1;
        chain.SwapEffect = D3DSWAPEFFECT_DISCARD;
        chain.hDeviceWindow = window;
        chain.Windowed = TRUE;
        chain.PresentationInterval = D3DPRESENT_INTERVAL_ONE;
        TRY("CreateDevice", d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &chain, &device));
        return S_OK;
    }

    HRESULT reset(D3DPRESENT_PARAMETERS wanted)
    {
        if (read)
            read->Release(), read = nullptr;
        chain = wanted;
        TRY("Reset", device->Reset(&chain));
        return S_OK;
    }

    HRESULT draw(UINT width, UINT height, const UINT colors[5], UINT *got) override
    {
        IDirect3DSurface9 *back = nullptr;
        TRY("GetBackBuffer", device->GetBackBuffer(0, 0, D3DBACKBUFFER_TYPE_MONO, &back));
        D3DSURFACE_DESC desc = {};
        back->GetDesc(&desc);
        HRESULT hr = desc.Width == width && desc.Height == height ? S_OK : E_UNEXPECTED;
        error = "the size of the back buffer";
        device->SetRenderTarget(0, back);
        device->BeginScene();
        for (int i = 0; i < 5 && SUCCEEDED(hr); ++i)
        {
            RECT r = part(width, height, i);
            D3DRECT box = {r.left, r.top, r.right, r.bottom};
            hr = device->Clear(1, &box, D3DCLEAR_TARGET, 0xff000000 | colors[i], 1, 0);
            error = "Clear";
        }
        device->EndScene();
        if (SUCCEEDED(hr) && got)
        {
            error = "reading back";
            if (!read)
                hr = device->CreateOffscreenPlainSurface(width, height, desc.Format, D3DPOOL_SYSTEMMEM, &read, nullptr);
            D3DLOCKED_RECT lock;
            if (SUCCEEDED(hr) && SUCCEEDED(hr = device->GetRenderTargetData(back, read)) && SUCCEEDED(hr = read->LockRect(&lock, nullptr, D3DLOCK_READONLY)))
            {
                for (int i = 0; i < 5; ++i)
                {
                    POINT p = place(width, height, i);
                    got[i] = *(const UINT *)((const BYTE *)lock.pBits + p.y * lock.Pitch + p.x * 4) & 0xffffff;
                }
                read->UnlockRect();
            }
        }
        back->Release();
        return hr;
    }

    // The interval belongs to the device's parameters, so a change is a reset.
    HRESULT present(UINT sync) override
    {
        if (sync != interval)
        {
            static const DWORD intervals[] = {D3DPRESENT_INTERVAL_IMMEDIATE, D3DPRESENT_INTERVAL_ONE, D3DPRESENT_INTERVAL_TWO};
            D3DPRESENT_PARAMETERS wanted = chain;
            wanted.PresentationInterval = intervals[sync];
            HRESULT hr = reset(wanted);
            if (FAILED(hr))
                return hr;
            interval = sync;
        }
        TRY("Present", device->Present(nullptr, nullptr, nullptr, nullptr));
        return S_OK;
    }

    HRESULT resize(UINT width, UINT height) override
    {
        D3DPRESENT_PARAMETERS wanted = chain;
        wanted.BackBufferWidth = width, wanted.BackBufferHeight = height;
        return reset(wanted);
    }

    HRESULT fullscreen(bool on, UINT width, UINT height) override
    {
        D3DPRESENT_PARAMETERS wanted = chain;
        wanted.Windowed = !on;
        wanted.BackBufferWidth = width, wanted.BackBufferHeight = height;
        wanted.FullScreen_RefreshRateInHz = 0;
        return reset(wanted);
    }

    bool half_in_window() override { return false; }

    HRESULT drain() override
    {
        IDirect3DQuery9 *query = nullptr;
        TRY("CreateQuery", device->CreateQuery(D3DQUERYTYPE_EVENT, &query));
        query->Issue(D3DISSUE_END);
        BOOL done;
        HRESULT hr = until_done([&] { return query->GetData(&done, sizeof done, D3DGETDATA_FLUSH); });
        error = "the event query";
        query->Release();
        return hr;
    }
};
}

presenter *present_d3d9() { return new d3d9; }
