#include "scene.h"
#include <d3d9.h>
#include "../shaders/bytecode.h"

const code scene_shaders[5] = {CODE(scene9_plain), CODE(scene9_noise), CODE(scene9_light), CODE(scene9_blur), CODE(scene9_branches)};

namespace
{
struct d3d9 : gpu
{
    IDirect3D9 *d3d = nullptr;
    IDirect3DDevice9 *device = nullptr;
    IDirect3DSurface9 *target = nullptr, *readback = nullptr;
    IDirect3DTexture9 *textures[texture_slots] = {}, *staging[4][8] = {};
    UINT staged = 0;
    IDirect3DPixelShader9 *shaders[shader_slots] = {};
    bool additive[shader_slots] = {};
    IDirect3DQuery9 *fences[frames_ahead] = {};
    UINT frame = 0;
    int texture_now = -1, shader_now = -1;

    HRESULT start() override
    {
        if (!(d3d = Direct3DCreate9(D3D_SDK_VERSION)))
        {
            error = "Direct3DCreate9";
            return E_FAIL;
        }
        D3DADAPTER_IDENTIFIER9 id = {};
        d3d->GetAdapterIdentifier(0, 0, &id);
        lstrcpynA(adapter, id.Description, sizeof adapter);
        HWND window = CreateWindowA("static", "scene", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, nullptr, nullptr, nullptr, nullptr); // never shown
        D3DPRESENT_PARAMETERS chain = {};
        chain.BackBufferWidth = chain.BackBufferHeight = 64;
        chain.BackBufferFormat = D3DFMT_X8R8G8B8;
        chain.SwapEffect = D3DSWAPEFFECT_DISCARD;
        chain.hDeviceWindow = window;
        chain.Windowed = TRUE;
        TRY("CreateDevice", d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &chain, &device));
        TRY("CreateRenderTarget", device->CreateRenderTarget(target_width, target_height, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &target, nullptr));
        TRY("CreateOffscreenPlainSurface", device->CreateOffscreenPlainSurface(target_width, target_height, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &readback, nullptr));
        for (auto &f : fences)
            TRY("CreateQuery", device->CreateQuery(D3DQUERYTYPE_EVENT, &f));
        IDirect3DVertexShader9 *vs = nullptr;
        IDirect3DVertexDeclaration9 *layout = nullptr;
        IDirect3DVertexBuffer9 *corners = nullptr;
        const D3DVERTEXELEMENT9 elements[] = {{0, 0, D3DDECLTYPE_FLOAT2, 0, D3DDECLUSAGE_POSITION, 0}, D3DDECL_END()};
        const float data[8] = {0, 0, 1, 0, 0, 1, 1, 1}, zero[4] = {};
        void *p;
        TRY("CreateVertexShader", device->CreateVertexShader((const DWORD *)scene9_vs, &vs));
        TRY("CreateVertexDeclaration", device->CreateVertexDeclaration(elements, &layout));
        TRY("CreateVertexBuffer", device->CreateVertexBuffer(sizeof data, D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, &corners, nullptr));
        TRY("Lock", corners->Lock(0, 0, &p, 0));
        memcpy(p, data, sizeof data);
        corners->Unlock();
        device->SetRenderTarget(0, target);
        device->SetVertexShader(vs);
        device->SetVertexDeclaration(layout);
        device->SetStreamSource(0, corners, 0, 8);
        device->SetPixelShaderConstantF(1, zero, 1);
        device->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
        device->SetRenderState(D3DRS_ZENABLE, FALSE);
        device->SetRenderState(D3DRS_SRCBLEND, D3DBLEND_ONE);
        device->SetRenderState(D3DRS_DESTBLEND, D3DBLEND_ONE);
        device->SetSamplerState(0, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP);
        device->SetSamplerState(0, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP);
        return S_OK;
    }

    // Through system memory and UpdateTexture, as streaming engines do. The
    // texture is new each time; the memory it comes through is used again.
    HRESULT texture(int slot, UINT size, const UINT *data) override
    {
        IDirect3DTexture9 *own = nullptr, *&from = size == 512 ? staging[(staged / 8) % 4][staged % 8] : own;
        if (size == 512)
            ++staged;
        if (textures[slot])
            textures[slot]->Release(), textures[slot] = nullptr;
        if (!from)
            TRY("CreateTexture", device->CreateTexture(size, size, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &from, nullptr));
        TRY("CreateTexture", device->CreateTexture(size, size, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_DEFAULT, &textures[slot], nullptr));
        D3DLOCKED_RECT lock;
        TRY("LockRect", from->LockRect(0, &lock, nullptr, 0));
        for (UINT y = 0; y < size; ++y)
            memcpy((BYTE *)lock.pBits + y * lock.Pitch, data + y * size, size * 4);
        from->UnlockRect(0);
        TRY("UpdateTexture", device->UpdateTexture(from, textures[slot]));
        if (own)
            own->Release();
        texture_now = -1;
        return S_OK;
    }

    HRESULT shader(int slot, const void *code, size_t, bool add) override
    {
        if (shaders[slot])
            shaders[slot]->Release(), shaders[slot] = nullptr;
        TRY("CreatePixelShader", device->CreatePixelShader((const DWORD *)code, &shaders[slot]));
        additive[slot] = add;
        shader_now = -1;
        return S_OK;
    }

    HRESULT begin() override
    {
        TRY("BeginScene", device->BeginScene());
        TRY("Clear", device->Clear(0, nullptr, D3DCLEAR_TARGET, 0, 1, 0));
        texture_now = shader_now = -1;
        return S_OK;
    }

    void draw(int left, int top, int width, int height, color_t color, int texture, int shader) override
    {
        // Direct3D 9 has the middle of a pixel at whole numbers.
        const float rect[4] = {(left - 0.5f) * 2 / target_width - 1, 1 - (top - 0.5f) * 2 / target_height, width * 2.0f / target_width, height * 2.0f / target_height};
        if (shader != shader_now)
        {
            device->SetPixelShader(shaders[shader]);
            device->SetRenderState(D3DRS_ALPHABLENDENABLE, additive[shader]);
            shader_now = shader;
        }
        if (texture != texture_now)
            device->SetTexture(0, textures[texture]), texture_now = texture;
        device->SetVertexShaderConstantF(0, rect, 1);
        device->SetPixelShaderConstantF(0, &color.r, 1);
        device->DrawPrimitive(D3DPT_TRIANGLESTRIP, 0, 2);
    }

    HRESULT wait(IDirect3DQuery9 *query)
    {
        ULONGLONG begun = GetTickCount64();
        HRESULT hr;
        BOOL done;
        while ((hr = query->GetData(&done, sizeof done, D3DGETDATA_FLUSH)) == S_FALSE && GetTickCount64() - begun < 20000)
            SwitchToThread();
        error = "the event query";
        return hr == S_FALSE ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : hr;
    }

    HRESULT end() override
    {
        TRY("EndScene", device->EndScene());
        IDirect3DQuery9 *mine = fences[frame++ % frames_ahead], *oldest = fences[frame % frames_ahead];
        mine->Issue(D3DISSUE_END);
        BOOL done;
        mine->GetData(&done, sizeof done, D3DGETDATA_FLUSH);
        return frame < frames_ahead ? S_OK : wait(oldest);
    }

    HRESULT drain() override { return frame ? wait(fences[(frame - 1) % frames_ahead]) : S_OK; }

    HRESULT read(UINT *pixels) override
    {
        D3DLOCKED_RECT lock;
        TRY("GetRenderTargetData", device->GetRenderTargetData(target, readback));
        TRY("LockRect", readback->LockRect(&lock, nullptr, D3DLOCK_READONLY));
        for (int y = 0; y < target_height; ++y)
            memcpy(pixels + y * target_width, (const BYTE *)lock.pBits + y * lock.Pitch, target_width * 4);
        readback->UnlockRect();
        return S_OK;
    }
};
}

gpu *make_gpu() { return new d3d9; }
