// D3D9: shaders 2.0 and 3.0, the fixed pipeline, textures, depth, blending and
// queries, drawn offscreen and read back.
#include "common.h"
#include <d3d9.h>
#include "../shaders/bytecode.h"

struct vertex
{
    float x, y, z, w;
    DWORD color;
    float u, v;
};
static const DWORD vertex_fvf = D3DFVF_XYZW | D3DFVF_DIFFUSE | D3DFVF_TEX1;
static const DWORD red = 0xffff0000, green = 0xff00ff00, blue = 0xff0000ff, white = 0xffffffff;

static IDirect3DDevice9 *device;
static IDirect3DSurface9 *target, *readback;

static void begin()
{
    device->SetRenderTarget(0, target);
    device->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
    device->SetRenderState(D3DRS_LIGHTING, FALSE);
    device->SetRenderState(D3DRS_ZENABLE, FALSE);
    device->SetRenderState(D3DRS_ALPHABLENDENABLE, FALSE);
    device->Clear(0, nullptr, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, D3DCOLOR_RGBA(0, 0, 51, 255), 1.0f, 0);
    device->BeginScene();
}

template <typename expect_fn>
static void end(const char *name, int tolerance, expect_fn expect)
{
    device->EndScene();
    D3DLOCKED_RECT lock;
    if (!check_hr(name, device->GetRenderTargetData(target, readback))
            || !check_hr(name, readback->LockRect(&lock, nullptr, D3DLOCK_READONLY)))
        return;
    static BYTE rgba_data[target_size * target_size * 4];
    for (int y = 0; y < target_size; ++y)
    {
        for (int x = 0; x < target_size; ++x)
        {
            const BYTE *s = (const BYTE *)lock.pBits + y * lock.Pitch + x * 4;
            BYTE *d = rgba_data + (y * target_size + x) * 4;
            d[0] = s[2], d[1] = s[1], d[2] = s[0], d[3] = s[3];
        }
    }
    readback->UnlockRect();
    check_picture(name, rgba_data, target_size * 4, tolerance, expect);
}

static void quad(vertex *v, float z, DWORD color)
{
    const float corners[4][2] = {{-1, 1}, {1, 1}, {-1, -1}, {1, -1}};
    for (int i = 0; i < 4; ++i)
        v[i] = {corners[i][0], corners[i][1], z, 1, color, (corners[i][0] + 1) / 2, (1 - corners[i][1]) / 2};
}

int main(int argc, char **argv)
{
    start("d3d9", argc, argv);
    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d)
    {
        check("create", false, "Direct3DCreate9 gave nothing");
        return finish(3);
    }
    D3DADAPTER_IDENTIFIER9 id = {};
    d3d->GetAdapterIdentifier(0, 0, &id);
    info("adapter", "%s (%04lx:%04lx, %s)", id.Description, (unsigned long)id.VendorId, (unsigned long)id.DeviceId, id.Driver);

    // Never shown.
    HWND window = CreateWindowA("static", "d3d9", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, nullptr, nullptr, nullptr, nullptr);
    if (!check("window", window != nullptr, "error %lu", GetLastError()))
        return finish(3);
    D3DPRESENT_PARAMETERS present = {};
    present.Windowed = TRUE;
    present.SwapEffect = D3DSWAPEFFECT_DISCARD;
    present.BackBufferFormat = D3DFMT_X8R8G8B8;
    present.BackBufferWidth = present.BackBufferHeight = target_size;
    present.hDeviceWindow = window;
    present.EnableAutoDepthStencil = TRUE;
    present.AutoDepthStencilFormat = D3DFMT_D24S8;
    HRESULT hr = d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &present, &device);
    if (FAILED(hr))
    {
        check_hr("create", hr);
        return finish(3);
    }
    check("create", true);

    D3DCAPS9 caps = {};
    device->GetDeviceCaps(&caps);
    info("feature_level", "vs_%lu_%lu ps_%lu_%lu, %lu targets, %lu texture", (caps.VertexShaderVersion >> 8) & 255,
            caps.VertexShaderVersion & 255, (caps.PixelShaderVersion >> 8) & 255, caps.PixelShaderVersion & 255,
            caps.NumSimultaneousRTs, caps.MaxTextureWidth);
    check("shader_model_3", caps.VertexShaderVersion >= D3DVS_VERSION(3, 0) && caps.PixelShaderVersion >= D3DPS_VERSION(3, 0),
            "vs %08lx ps %08lx", caps.VertexShaderVersion, caps.PixelShaderVersion);
    const struct { D3DFORMAT format; const char *name; } formats[] = {{D3DFMT_DXT1, "DXT1"}, {D3DFMT_DXT5, "DXT5"},
            {D3DFMT_A16B16G16R16F, "A16B16G16R16F"}, {(D3DFORMAT)MAKEFOURCC('I','N','T','Z'), "INTZ"}};
    for (auto &f : formats)
    {
        bool depth = f.format == (D3DFORMAT)MAKEFOURCC('I','N','T','Z');
        hr = d3d->CheckDeviceFormat(0, D3DDEVTYPE_HAL, D3DFMT_X8R8G8B8, depth ? D3DUSAGE_DEPTHSTENCIL : 0, D3DRTYPE_TEXTURE, f.format);
        char name[64];
        snprintf(name, sizeof name, "format_%s", f.name);
        check(name, SUCCEEDED(hr), "HRESULT 0x%08lx", (unsigned long)hr);
    }

    if (!check_hr("target", device->CreateRenderTarget(target_size, target_size, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &target, nullptr))
            || !check_hr("readback", device->CreateOffscreenPlainSurface(target_size, target_size, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &readback, nullptr)))
        return finish(1);

    IDirect3DVertexShader9 *vs2 = nullptr, *vs3 = nullptr;
    IDirect3DPixelShader9 *ps_color = nullptr, *ps_texture = nullptr, *ps_loop = nullptr;
    bool shaders = check_hr("shaders", device->CreateVertexShader((const DWORD *)vs_2_0_main, &vs2))
            && check_hr("shaders", device->CreateVertexShader((const DWORD *)vs_3_0_main, &vs3))
            && check_hr("shaders", device->CreatePixelShader((const DWORD *)ps_2_0_color, &ps_color))
            && check_hr("shaders", device->CreatePixelShader((const DWORD *)ps_2_0_texture, &ps_texture))
            && check_hr("shaders", device->CreatePixelShader((const DWORD *)ps_3_0_loop, &ps_loop));
    if (!shaders)
        return finish(1);

    const D3DVERTEXELEMENT9 elements[] = {{0, 0, D3DDECLTYPE_FLOAT4, 0, D3DDECLUSAGE_POSITION, 0},
            {0, 16, D3DDECLTYPE_D3DCOLOR, 0, D3DDECLUSAGE_COLOR, 0}, {0, 20, D3DDECLTYPE_FLOAT2, 0, D3DDECLUSAGE_TEXCOORD, 0}, D3DDECL_END()};
    IDirect3DVertexDeclaration9 *layout = nullptr;
    device->CreateVertexDeclaration(elements, &layout);
    const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1}, ones[4] = {1, 1, 1, 1};
    const vertex triangle[3] = {{-1, 1, 0.5f, 1, red, 0, 0}, {1, 1, 0.5f, 1, green, 1, 0}, {-1, -1, 0.5f, 1, blue, 0, 1}};
    auto expect_triangle = [](int x, int y) { return triangle_pixel(x, y, 0); };

    begin();
    end("clear", 0, [](int, int) { return background; });

    begin();
    device->SetVertexDeclaration(layout);
    device->SetVertexShader(vs2);
    device->SetPixelShader(ps_color);
    device->SetVertexShaderConstantF(0, identity, 4);
    device->SetPixelShaderConstantF(0, ones, 1);
    device->DrawPrimitiveUP(D3DPT_TRIANGLELIST, 1, triangle, sizeof(vertex));
    end("triangle_sm2", 1, expect_triangle);

    // From buffers, which take another way through a renderer than the UP draws.
    IDirect3DVertexBuffer9 *vb = nullptr;
    IDirect3DIndexBuffer9 *ib = nullptr;
    void *p;
    device->CreateVertexBuffer(sizeof triangle, D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, &vb, nullptr);
    device->CreateIndexBuffer(6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_DEFAULT, &ib, nullptr);
    vb->Lock(0, 0, &p, 0);
    memcpy(p, triangle, sizeof triangle);
    vb->Unlock();
    ib->Lock(0, 0, &p, 0);
    memcpy(p, (const WORD[]){2, 0, 1}, 6);
    ib->Unlock();
    begin();
    device->SetStreamSource(0, vb, 0, sizeof(vertex));
    device->SetIndices(ib);
    device->DrawIndexedPrimitive(D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1);
    end("triangle_indexed", 1, expect_triangle);

    // The fixed pipeline, without shaders.
    begin();
    device->SetVertexShader(nullptr);
    device->SetPixelShader(nullptr);
    device->SetFVF(vertex_fvf);
    device->SetTextureStageState(0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
    device->SetTextureStageState(0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
    device->DrawPrimitiveUP(D3DPT_TRIANGLELIST, 1, triangle, sizeof(vertex));
    end("fixed_function", 1, expect_triangle);

    IDirect3DTexture9 *texture = nullptr;
    device->CreateTexture(2, 2, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, &texture, nullptr);
    D3DLOCKED_RECT lock;
    texture->LockRect(0, &lock, nullptr, 0);
    for (int i = 0; i < 4; ++i)
        ((DWORD *)((BYTE *)lock.pBits + i / 2 * lock.Pitch))[i % 2] = D3DCOLOR_RGBA(texels[i][0], texels[i][1], texels[i][2], texels[i][3]);
    texture->UnlockRect(0);
    device->SetTexture(0, texture);
    for (D3DSAMPLERSTATETYPE s : {D3DSAMP_MINFILTER, D3DSAMP_MAGFILTER})
        device->SetSamplerState(0, s, D3DTEXF_POINT);
    for (D3DSAMPLERSTATETYPE s : {D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV})
        device->SetSamplerState(0, s, D3DTADDRESS_CLAMP);

    vertex q[4];
    quad(q, 0.5f, white);
    begin();
    device->SetVertexDeclaration(layout);
    device->SetVertexShader(vs2);
    device->SetPixelShader(ps_texture);
    device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, q, sizeof(vertex));
    end("texture_point", 0, texture_pixel);

    // Pixel 32 lies at u = 0.5, which is not above it.
    begin();
    device->SetVertexShader(vs3);
    device->SetPixelShader(ps_loop);
    device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, q, sizeof(vertex));
    end("shader_loop_sm3", 1, [](int x, int) {
        return x > target_size / 2 ? rgba{128, 255, 128, 255} : rgba{unorm(x / 64.0), 255, 0, 255};
    });

    // The nearer quad first. The second covers the right half and must lose.
    begin();
    device->SetRenderState(D3DRS_ZENABLE, TRUE);
    device->SetRenderState(D3DRS_ZFUNC, D3DCMP_LESS);
    device->SetVertexShader(vs2);
    device->SetPixelShader(ps_color);
    quad(q, 0.25f, green);
    q[1].x = q[3].x = 0;
    device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, q, sizeof(vertex));
    quad(q, 0.75f, red);
    device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, q, sizeof(vertex));
    end("depth", 0, [](int x, int) { return x < 32 ? rgba{0, 255, 0, 255} : rgba{255, 0, 0, 255}; });

    begin();
    device->SetRenderState(D3DRS_ALPHABLENDENABLE, TRUE);
    device->SetRenderState(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
    device->SetRenderState(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
    quad(q, 0.5f, 0x80ff0000);
    device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, q, sizeof(vertex));
    end("blend", 1, [](int, int) { return rgba{128, 0, 25, 191}; });

    IDirect3DQuery9 *query = nullptr;
    if (check_hr("occlusion_query", device->CreateQuery(D3DQUERYTYPE_OCCLUSION, &query)))
    {
        begin();
        query->Issue(D3DISSUE_BEGIN);
        device->DrawPrimitiveUP(D3DPT_TRIANGLELIST, 1, triangle, sizeof(vertex));
        query->Issue(D3DISSUE_END);
        device->EndScene();
        DWORD samples = 0, start = GetTickCount();
        while ((hr = query->GetData(&samples, sizeof samples, D3DGETDATA_FLUSH)) == S_FALSE && GetTickCount() - start < 5000)
            Sleep(1);
        check("occlusion_query", hr == S_OK && samples == 2080, "HRESULT 0x%08lx, %lu samples, not 2080", (unsigned long)hr, samples);
    }
    return finish(0);
}
