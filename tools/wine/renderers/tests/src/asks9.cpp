// D3D9: what a game may ask for and we do not have. The answer has to be a clean no, the same
// one that the format query gave, and the device has to go on. A crash is the failure this
// looks for, so each request is announced before it is made.
#include "common.h"
#include <d3d9.h>

static IDirect3D9 *d3d;
static IDirect3DDevice9 *device;

static void ask(const char *name) { info("asked", "%s", name); }

static bool says_no(const char *name, HRESULT hr) { return check(name, FAILED(hr), "0x%08lx where a refusal belongs", (unsigned long)hr); }

// The device still draws: a clear, read back.
static bool alive(const char *name)
{
    IDirect3DSurface9 *target = nullptr, *read = nullptr, *old = nullptr;
    D3DLOCKED_RECT lock;
    if (!check_hr(name, device->CreateRenderTarget(4, 4, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &target, nullptr))
            || !check_hr(name, device->CreateOffscreenPlainSurface(4, 4, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &read, nullptr)))
        return false;
    device->GetRenderTarget(0, &old);
    device->SetRenderTarget(0, target);
    device->Clear(0, nullptr, D3DCLEAR_TARGET, 0xff00ff00, 1, 0);
    device->SetRenderTarget(0, old);
    if (!check_hr(name, device->GetRenderTargetData(target, read)) || !check_hr(name, read->LockRect(&lock, nullptr, D3DLOCK_READONLY)))
        return false;
    DWORD got = *(DWORD *)lock.pBits;
    read->UnlockRect();
    old->Release(), read->Release(), target->Release();
    return check(name, got == 0xff00ff00, "a green clear came out as %08lx", (unsigned long)got);
}

static void formats()
{
    ask("every format, for every use");
    const DWORD four[] = {MAKEFOURCC('D', 'X', 'T', '1'), MAKEFOURCC('D', 'X', 'T', '2'), MAKEFOURCC('D', 'X', 'T', '3'), MAKEFOURCC('D', 'X', 'T', '4'),
            MAKEFOURCC('D', 'X', 'T', '5'), MAKEFOURCC('A', 'T', 'I', '1'), MAKEFOURCC('A', 'T', 'I', '2'), MAKEFOURCC('I', 'N', 'T', 'Z'),
            MAKEFOURCC('R', 'A', 'W', 'Z'), MAKEFOURCC('D', 'F', '2', '4'), MAKEFOURCC('D', 'F', '1', '6'), MAKEFOURCC('N', 'U', 'L', 'L'),
            MAKEFOURCC('R', 'E', 'S', 'Z'), MAKEFOURCC('U', 'Y', 'V', 'Y'), MAKEFOURCC('Y', 'U', 'Y', '2'), MAKEFOURCC('N', 'V', '1', '2'),
            MAKEFOURCC('A', 'T', 'O', 'C'), MAKEFOURCC('G', 'E', 'T', '4'), MAKEFOURCC('Q', 'Q', 'Q', 'Q')};
    int crossed = 0, kept = 0;
    for (UINT i = 1; i < 120 + ARRAYSIZE(four); ++i)
    {
        D3DFORMAT f = (D3DFORMAT)(i < 120 ? i : four[i - 120]);
        if (f == D3DFMT_VERTEXDATA || f == D3DFMT_INDEX16 || f == D3DFMT_INDEX32)
            continue;
        for (DWORD usage : {(DWORD)0, (DWORD)D3DUSAGE_RENDERTARGET, (DWORD)D3DUSAGE_DEPTHSTENCIL})
        {
            bool offered = SUCCEEDED(d3d->CheckDeviceFormat(0, D3DDEVTYPE_HAL, D3DFMT_X8R8G8B8, usage, D3DRTYPE_TEXTURE, f));
            IDirect3DTexture9 *t = nullptr;
            HRESULT hr = device->CreateTexture(64, 64, 1, usage, f, D3DPOOL_DEFAULT, &t, nullptr);
            if (offered && FAILED(hr))
                info("crossed", "format %#x with usage %#lx is offered and then refused", f, (unsigned long)usage), ++crossed;
            kept += offered && t;
            if (t)
                t->Release();
        }
    }
    check("formats", !crossed, "%d uses of formats are offered and then refused", crossed);
    info("formats", "%d uses offered and made", kept);
}

static void samples()
{
    int crossed = 0;
    ask("every number of samples");
    for (int n = 2; n <= 16; ++n)
    {
        DWORD levels = 0;
        bool offered = SUCCEEDED(d3d->CheckDeviceMultiSampleType(0, D3DDEVTYPE_HAL, D3DFMT_A8R8G8B8, TRUE, (D3DMULTISAMPLE_TYPE)n, &levels));
        IDirect3DSurface9 *s = nullptr;
        HRESULT hr = device->CreateRenderTarget(64, 64, D3DFMT_A8R8G8B8, (D3DMULTISAMPLE_TYPE)n, 0, FALSE, &s, nullptr);
        if (offered != SUCCEEDED(hr))
            info("crossed", "%d samples: offered %d, and then 0x%08lx", n, offered, (unsigned long)hr), ++crossed;
        if (s)
            s->Release();
    }
    check("samples", !crossed, "%d numbers of samples are answered in two ways", crossed);
}

static void queries()
{
    ask("every kind of query");
    int crossed = 0;
    for (int kind = D3DQUERYTYPE_VCACHE; kind <= D3DQUERYTYPE_CACHEUTILIZATION + 1; ++kind)
    {
        IDirect3DQuery9 *q = nullptr;
        bool offered = SUCCEEDED(device->CreateQuery((D3DQUERYTYPE)kind, nullptr));
        HRESULT hr = device->CreateQuery((D3DQUERYTYPE)kind, &q);
        crossed += offered != SUCCEEDED(hr);
        if (q)
        {
            BYTE data[256];
            q->Issue(D3DISSUE_BEGIN), q->Issue(D3DISSUE_END);
            q->GetData(data, q->GetDataSize() < sizeof data ? q->GetDataSize() : sizeof data, D3DGETDATA_FLUSH);
            q->Release();
        }
    }
    check("queries", !crossed, "%d kinds are answered in two ways", crossed);
}

static void odd_calls()
{
    ask("shaders of a version that does not exist");
    // vs_4_0 and ps_4_0, and an end
    const DWORD vs4[] = {0xfffe0400, 0x0000ffff}, ps4[] = {0xffff0400, 0x0000ffff};
    IDirect3DVertexShader9 *vs = nullptr;
    IDirect3DPixelShader9 *ps = nullptr;
    says_no("vs_4_0", device->CreateVertexShader(vs4, &vs));
    says_no("ps_4_0", device->CreatePixelShader(ps4, &ps));
    ask("draws with nothing bound, and of nothing");
    device->BeginScene();
    device->DrawPrimitive(D3DPT_TRIANGLELIST, 0, 1);
    device->DrawIndexedPrimitive(D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1);
    device->DrawPrimitive(D3DPT_TRIANGLELIST, 0, 0);
    device->EndScene();
    ask("patches and N-patches");
    const float segments[4] = {2, 2, 2, 2};
    device->SetNPatchMode(2);
    device->SetNPatchMode(0);
    device->DrawRectPatch(1, segments, nullptr);
    device->DrawTriPatch(1, segments, nullptr);
    device->DeletePatch(1);
    ask("states and stages that do not exist");
    device->SetRenderState((D3DRENDERSTATETYPE)250, 1);
    device->SetTextureStageState(30, D3DTSS_COLOROP, D3DTOP_MODULATE);
    device->SetSamplerState(200, D3DSAMP_MAGFILTER, D3DTEXF_LINEAR);
    device->SetTexture(200, nullptr);
    ask("a texture larger than any");
    IDirect3DTexture9 *t = nullptr;
    says_no("huge_texture", device->CreateTexture(65536, 65536, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_DEFAULT, &t, nullptr));
    alive("odd_calls");
}

int main(int argc, char **argv)
{
    start("asks-d3d9", argc, argv);
    d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!check("d3d9", !!d3d, "no IDirect3D9"))
        return finish(3);
    HWND window = CreateWindowA("static", "", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, nullptr, nullptr, nullptr, nullptr);
    D3DPRESENT_PARAMETERS pp = {};
    pp.BackBufferWidth = pp.BackBufferHeight = 64;
    pp.BackBufferFormat = D3DFMT_X8R8G8B8;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = window;
    pp.Windowed = TRUE;
    ask("a device");
    if (!check_hr("device", d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &device)))
        return finish(3);
    ask("a device of a kind that nobody has");
    IDirect3DDevice9 *second = nullptr;
    // Windows refuses unless a rasterizer was registered. Another Direct3D may give its own.
    info("software_device", "0x%08lx", (unsigned long)d3d->CreateDevice(0, D3DDEVTYPE_SW, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &second));
    formats();
    alive("after_formats");
    samples();
    queries();
    odd_calls();
    return finish(0);
}
