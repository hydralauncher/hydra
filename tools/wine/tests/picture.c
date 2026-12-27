/* picture <d3d9|d3d11|d3d12> [offscreen]: draws a texture, a gradient, blending and depth, reads the picture back
 * and compares every pixel with what it has to be. Without "offscreen" the picture is the back buffer of a swapchain
 * and is presented as well; what reaches the screen is not checked. This also works where nothing can be loaded into
 * the program from outside. */
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#define INITGUID
#include <windows.h>
#include <d3d9.h>
#include <d3d11.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <d3dcompiler.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>

#define N 256
#define CHECK(x) do { HRESULT hr_ = (x); if (FAILED(hr_)) { printf("FAIL %s: %08lx\n", #x, hr_); fflush(stdout); ExitProcess(1); } } while (0)
static HWND hwnd;
static int offscreen;
static BYTE got[N * N * 4];   /* B, G, R, A */

/* a quad: pixels, depth, color = c + x * cx + y * cy, texels; the left half of the texture is colorful, the right one white */
struct quad { float x0, y0, x1, y1, z, c[4], cx[4], cy[4], u0, v0, u1, v1; };
static const struct quad quads[] =
{
    { 8, 8, 120, 120, 0.5f, { 1, 1, 1, 1 }, { 0 }, { 0 }, 0, 0, 0.5f, 1 },                                               /* texture */
    { 136, 8, 248, 120, 0.5f, { 0, 0.1f, 1, 1 }, { 1, 0, -0.7f, 0 }, { 0, 0.8f, 0, 0 }, 0.6f, 0.1f, 0.9f, 0.9f },         /* gradient */
    { 8, 136, 120, 248, 0.5f, { 0.8f, 0.2f, 0.4f, 1 }, { 0 }, { 0 }, 0.6f, 0.1f, 0.9f, 0.9f },
    { 40, 160, 104, 232, 0.4f, { 0, 1, 0.2f, 0.25f }, { 0 }, { 0 }, 0.6f, 0.1f, 0.9f, 0.9f },                             /* blended over it */
    { 136, 136, 216, 216, 0.2f, { 0, 0.6f, 0.9f, 1 }, { 0 }, { 0 }, 0.6f, 0.1f, 0.9f, 0.9f },
    { 168, 168, 248, 248, 0.8f, { 1, 0.5f, 0, 1 }, { 0 }, { 0 }, 0.6f, 0.1f, 0.9f, 0.9f },                                /* partly behind it */
};
#define QUADS (sizeof(quads) / sizeof(quads[0]))
static const float background[4] = { 0.25f, 0.125f, 0.5f, 1 };
static DWORD texels[4][8];    /* 0xAABBGGRR */

struct vertex { float p[4], c[4], u[2]; };
static struct vertex vertices[QUADS * 6];

static void prepare(void)
{
    static const int corner[6][2] = { { 0, 0 }, { 1, 0 }, { 0, 1 }, { 0, 1 }, { 1, 0 }, { 1, 1 } };
    unsigned q, i, k;
    for (i = 0; i < 4; i++) for (k = 0; k < 8; k++) texels[i][k] = k < 4 ? 0xff000000 | (i * 4 + k + 1) * 0x0b3d71 % 0xffffff : 0xffffffff;
    for (q = 0; q < QUADS; q++) for (i = 0; i < 6; i++)
    {
        const struct quad *a = &quads[q]; struct vertex *v = &vertices[q * 6 + i]; float x = corner[i][0], y = corner[i][1];
        v->p[0] = (a->x0 + x * (a->x1 - a->x0)) / N * 2 - 1; v->p[1] = 1 - (a->y0 + y * (a->y1 - a->y0)) / N * 2;
        v->p[2] = a->z; v->p[3] = 1;
        for (k = 0; k < 4; k++) v->c[k] = a->c[k] + x * a->cx[k] + y * a->cy[k];
        v->u[0] = a->u0 + x * (a->u1 - a->u0); v->u[1] = a->v0 + y * (a->v1 - a->v0);
    }
}

static int compare(const char *what)
{
    int x, y, k, wrong = 0, worst = 0, colors = 0; unsigned q;
    for (y = 0; y < N; y++) for (x = 0; x < N; x++)
    {
        float c[3], z = 1; const BYTE *g = got + (y * N + x) * 4; int bad = 0;
        for (k = 0; k < 3; k++) c[k] = background[k];
        for (q = 0; q < QUADS; q++)
        {
            const struct quad *a = &quads[q]; float px = x + 0.5f, py = y + 0.5f, fx, fy, s[4]; DWORD t;
            if (px < a->x0 || px > a->x1 || py < a->y0 || py > a->y1 || a->z > z) continue;
            z = a->z; fx = (px - a->x0) / (a->x1 - a->x0); fy = (py - a->y0) / (a->y1 - a->y0);
            t = texels[(int)((a->v0 + fy * (a->v1 - a->v0)) * 4)][(int)((a->u0 + fx * (a->u1 - a->u0)) * 8)];
            for (k = 0; k < 4; k++) s[k] = (a->c[k] + fx * a->cx[k] + fy * a->cy[k]) * (t >> k * 8 & 255) / 255;
            for (k = 0; k < 3; k++) c[k] = s[k] * s[3] + c[k] * (1 - s[3]);
        }
        for (k = 0; k < 3; k++)
        {
            int d = abs((int)floorf(c[k] * 255 + 0.5f) - g[2 - k]);
            if (d > worst) worst = d;
            if (d > 2) bad = 1;
        }
        if (bad && !wrong++) printf("  first wrong pixel %d,%d: %d %d %d, not %.0f %.0f %.0f\n", x, y, g[2], g[1], g[0], c[0] * 255, c[1] * 255, c[2] * 255);
        if (x && memcmp(g, g - 4, 3)) colors++;
    }
    printf("%s %s: %d of %d pixels wrong, largest difference %d, %d changes of color\n", wrong ? "FAIL" : "ok  ", what, wrong, N * N, worst, colors);
    return wrong != 0;
}

/* d3d9, without shaders */
static IDirect3DDevice9 *dev9; static IDirect3DTexture9 *tex9;
static void init9(void)
{
    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION); D3DPRESENT_PARAMETERS pp = {0}; D3DLOCKED_RECT r; int x, y;
    if (!d3d) { printf("FAIL Direct3DCreate9\n"); ExitProcess(1); }
    pp.Windowed = TRUE; pp.SwapEffect = D3DSWAPEFFECT_DISCARD; pp.BackBufferFormat = D3DFMT_X8R8G8B8; pp.BackBufferCount = 1; pp.hDeviceWindow = hwnd;
    pp.BackBufferWidth = pp.BackBufferHeight = N; pp.EnableAutoDepthStencil = TRUE; pp.AutoDepthStencilFormat = D3DFMT_D24S8;
    CHECK(IDirect3D9_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, hwnd, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev9));
    CHECK(IDirect3DDevice9_CreateTexture(dev9, 8, 4, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, &tex9, NULL));
    CHECK(IDirect3DTexture9_LockRect(tex9, 0, &r, NULL, 0));
    for (y = 0; y < 4; y++) for (x = 0; x < 8; x++)
    {
        DWORD t = texels[y][x];
        ((DWORD *)((BYTE *)r.pBits + y * r.Pitch))[x] = (t & 0xff00ff00) | (t & 0xff) << 16 | (t >> 16 & 0xff);
    }
    IDirect3DTexture9_UnlockRect(tex9, 0);
}
static void frame9(int read)
{
    struct { float x, y, z, w; DWORD c; float u, v; } v[QUADS * 6]; unsigned i; int y;
    IDirect3DSurface9 *back, *copy; D3DLOCKED_RECT r;
    for (i = 0; i < QUADS * 6; i++)
    {
        const struct vertex *s = &vertices[i];
        v[i].x = (s->p[0] + 1) / 2 * N - 0.5f; v[i].y = (1 - s->p[1]) / 2 * N - 0.5f; v[i].z = s->p[2]; v[i].w = 1;
        v[i].c = D3DCOLOR_COLORVALUE(s->c[0], s->c[1], s->c[2], s->c[3]); v[i].u = s->u[0]; v[i].v = s->u[1];
    }
    CHECK(IDirect3DDevice9_Clear(dev9, 0, NULL, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, D3DCOLOR_COLORVALUE(background[0], background[1], background[2], 1), 1, 0));
    CHECK(IDirect3DDevice9_BeginScene(dev9));
    IDirect3DDevice9_SetRenderState(dev9, D3DRS_LIGHTING, FALSE); IDirect3DDevice9_SetRenderState(dev9, D3DRS_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice9_SetRenderState(dev9, D3DRS_ZENABLE, TRUE); IDirect3DDevice9_SetRenderState(dev9, D3DRS_ALPHABLENDENABLE, TRUE);
    IDirect3DDevice9_SetRenderState(dev9, D3DRS_SRCBLEND, D3DBLEND_SRCALPHA); IDirect3DDevice9_SetRenderState(dev9, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
    IDirect3DDevice9_SetTextureStageState(dev9, 0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
    IDirect3DDevice9_SetTexture(dev9, 0, (IDirect3DBaseTexture9 *)tex9); IDirect3DDevice9_SetFVF(dev9, D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1);
    CHECK(IDirect3DDevice9_DrawPrimitiveUP(dev9, D3DPT_TRIANGLELIST, QUADS * 2, v, sizeof(v[0])));
    CHECK(IDirect3DDevice9_EndScene(dev9));
    if (read)
    {
        CHECK(IDirect3DDevice9_GetBackBuffer(dev9, 0, 0, D3DBACKBUFFER_TYPE_MONO, &back));
        CHECK(IDirect3DDevice9_CreateOffscreenPlainSurface(dev9, N, N, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM, &copy, NULL));
        CHECK(IDirect3DDevice9_GetRenderTargetData(dev9, back, copy));
        CHECK(IDirect3DSurface9_LockRect(copy, &r, NULL, D3DLOCK_READONLY));
        for (y = 0; y < N; y++) memcpy(got + y * N * 4, (BYTE *)r.pBits + y * r.Pitch, N * 4);
        IDirect3DSurface9_UnlockRect(copy); IDirect3DSurface9_Release(copy); IDirect3DSurface9_Release(back);
    }
    if (!offscreen) CHECK(IDirect3DDevice9_Present(dev9, NULL, NULL, NULL, NULL));
}

/* d3d11 and d3d12 */
static const char hlsl[] =
    "Texture2D t : register(t0); SamplerState s : register(s0);\n"
    "struct P { float4 p : SV_Position; float4 c : COLOR; float2 u : TEXCOORD; };\n"
    "P vs(float4 p : POSITION, float4 c : COLOR, float2 u : TEXCOORD) { P o; o.p = p; o.c = c; o.u = u; return o; }\n"
    "float4 ps(P i) : SV_Target { return t.Sample(s, i.u) * i.c; }\n";
static ID3DBlob *compile(const char *entry, const char *target)
{
    ID3DBlob *code, *errors = NULL; HRESULT hr = D3DCompile(hlsl, sizeof(hlsl) - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors);
    if (FAILED(hr)) { printf("FAIL shader %s: %08lx %s\n", entry, hr, errors ? (char *)ID3D10Blob_GetBufferPointer(errors) : ""); ExitProcess(1); }
    return code;
}

static ID3D11Device *dev11; static ID3D11DeviceContext *ctx; static IDXGISwapChain *swap; static ID3D11Texture2D *target11;
static ID3D11RenderTargetView *rtv11; static ID3D11DepthStencilView *dsv11;
static void init11(void)
{
    DXGI_SWAP_CHAIN_DESC sd = { { N, N, { 60, 1 }, DXGI_FORMAT_B8G8R8A8_UNORM }, { 1, 0 }, DXGI_USAGE_RENDER_TARGET_OUTPUT, 2, hwnd, TRUE, DXGI_SWAP_EFFECT_FLIP_DISCARD, 0 };
    D3D11_TEXTURE2D_DESC td = { N, N, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, { 1, 0 }, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET };
    D3D11_INPUT_ELEMENT_DESC in[] = { { "POSITION", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 0 }, { "COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 16 }, { "TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 32 } };
    D3D11_BUFFER_DESC bd = { sizeof(vertices), D3D11_USAGE_DEFAULT, D3D11_BIND_VERTEX_BUFFER }; D3D11_SUBRESOURCE_DATA data = { vertices }, tdata = { texels, 32 };
    D3D11_SAMPLER_DESC samp = { D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_CLAMP, 0, 1, D3D11_COMPARISON_NEVER };
    D3D11_BLEND_DESC blend = {0}; D3D11_DEPTH_STENCIL_DESC ds = { TRUE, D3D11_DEPTH_WRITE_MASK_ALL, D3D11_COMPARISON_LESS_EQUAL };
    D3D11_RASTERIZER_DESC ras = { D3D11_FILL_SOLID, D3D11_CULL_NONE, FALSE, 0, 0, 0, TRUE }; D3D11_VIEWPORT vp = { 0, 0, N, N, 0, 1 };
    ID3DBlob *vs = compile("vs", "vs_5_0"), *ps = compile("ps", "ps_5_0"); ID3D11VertexShader *v; ID3D11PixelShader *p; ID3D11InputLayout *layout;
    ID3D11Buffer *vb; ID3D11Texture2D *tex, *depth; ID3D11ShaderResourceView *srv; ID3D11SamplerState *ss; ID3D11BlendState *bs; ID3D11DepthStencilState *dss; ID3D11RasterizerState *rs;
    UINT stride = sizeof(struct vertex), zero = 0;
    if (offscreen)
    {
        CHECK(D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, NULL, 0, D3D11_SDK_VERSION, &dev11, NULL, &ctx));
        CHECK(ID3D11Device_CreateTexture2D(dev11, &td, NULL, &target11));
    }
    else
    {
        CHECK(D3D11CreateDeviceAndSwapChain(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, NULL, 0, D3D11_SDK_VERSION, &sd, &swap, &dev11, NULL, &ctx));
        CHECK(IDXGISwapChain_GetBuffer(swap, 0, &IID_ID3D11Texture2D, (void **)&target11));
    }
    CHECK(ID3D11Device_CreateRenderTargetView(dev11, (ID3D11Resource *)target11, NULL, &rtv11));
    td.Format = DXGI_FORMAT_D32_FLOAT; td.BindFlags = D3D11_BIND_DEPTH_STENCIL; CHECK(ID3D11Device_CreateTexture2D(dev11, &td, NULL, &depth));
    CHECK(ID3D11Device_CreateDepthStencilView(dev11, (ID3D11Resource *)depth, NULL, &dsv11));
    td.Format = DXGI_FORMAT_R8G8B8A8_UNORM; td.BindFlags = D3D11_BIND_SHADER_RESOURCE; td.Width = 8; td.Height = 4; CHECK(ID3D11Device_CreateTexture2D(dev11, &td, &tdata, &tex));
    CHECK(ID3D11Device_CreateShaderResourceView(dev11, (ID3D11Resource *)tex, NULL, &srv));
    CHECK(ID3D11Device_CreateBuffer(dev11, &bd, &data, &vb));
    CHECK(ID3D11Device_CreateVertexShader(dev11, ID3D10Blob_GetBufferPointer(vs), ID3D10Blob_GetBufferSize(vs), NULL, &v));
    CHECK(ID3D11Device_CreatePixelShader(dev11, ID3D10Blob_GetBufferPointer(ps), ID3D10Blob_GetBufferSize(ps), NULL, &p));
    CHECK(ID3D11Device_CreateInputLayout(dev11, in, 3, ID3D10Blob_GetBufferPointer(vs), ID3D10Blob_GetBufferSize(vs), &layout));
    CHECK(ID3D11Device_CreateSamplerState(dev11, &samp, &ss));
    blend.RenderTarget[0].BlendEnable = TRUE; blend.RenderTarget[0].SrcBlend = D3D11_BLEND_SRC_ALPHA; blend.RenderTarget[0].DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
    blend.RenderTarget[0].BlendOp = blend.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD; blend.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    blend.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_ZERO; blend.RenderTarget[0].RenderTargetWriteMask = 15;
    CHECK(ID3D11Device_CreateBlendState(dev11, &blend, &bs)); CHECK(ID3D11Device_CreateDepthStencilState(dev11, &ds, &dss)); CHECK(ID3D11Device_CreateRasterizerState(dev11, &ras, &rs));
    ID3D11DeviceContext_IASetInputLayout(ctx, layout); ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ID3D11DeviceContext_IASetVertexBuffers(ctx, 0, 1, &vb, &stride, &zero); ID3D11DeviceContext_VSSetShader(ctx, v, NULL, 0); ID3D11DeviceContext_PSSetShader(ctx, p, NULL, 0);
    ID3D11DeviceContext_PSSetShaderResources(ctx, 0, 1, &srv); ID3D11DeviceContext_PSSetSamplers(ctx, 0, 1, &ss); ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
    ID3D11DeviceContext_RSSetState(ctx, rs); ID3D11DeviceContext_OMSetBlendState(ctx, bs, NULL, ~0u); ID3D11DeviceContext_OMSetDepthStencilState(ctx, dss, 0);
}
static void frame11(int read)
{
    D3D11_TEXTURE2D_DESC td = { N, N, 1, 1, DXGI_FORMAT_B8G8R8A8_UNORM, { 1, 0 }, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ }; ID3D11Texture2D *copy; D3D11_MAPPED_SUBRESOURCE m; int y;
    ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &rtv11, dsv11);
    ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv11, background); ID3D11DeviceContext_ClearDepthStencilView(ctx, dsv11, D3D11_CLEAR_DEPTH, 1, 0);
    ID3D11DeviceContext_Draw(ctx, QUADS * 6, 0);
    if (read)
    {
        CHECK(ID3D11Device_CreateTexture2D(dev11, &td, NULL, &copy));
        ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)copy, (ID3D11Resource *)target11);
        CHECK(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)copy, 0, D3D11_MAP_READ, 0, &m));
        for (y = 0; y < N; y++) memcpy(got + y * N * 4, (BYTE *)m.pData + y * m.RowPitch, N * 4);
        ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)copy, 0); ID3D11Texture2D_Release(copy);
    }
    if (!offscreen) CHECK(IDXGISwapChain_Present(swap, 1, 0));
}

static ID3D12Device *dev12; static ID3D12CommandQueue *queue; static IDXGISwapChain3 *swap3; static ID3D12Resource *buf[2], *depth12, *tex12, *vb12, *up12, *back12;
static ID3D12DescriptorHeap *rtvs, *dsvs, *srvs; static ID3D12CommandAllocator *alloc; static ID3D12GraphicsCommandList *list; static ID3D12Fence *fence;
static ID3D12RootSignature *root; static ID3D12PipelineState *pso; static UINT64 value;
static void run12(void)
{
    ID3D12CommandList *lists[] = { (ID3D12CommandList *)list }; HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
    CHECK(ID3D12GraphicsCommandList_Close(list)); ID3D12CommandQueue_ExecuteCommandLists(queue, 1, lists);
    CHECK(ID3D12CommandQueue_Signal(queue, fence, ++value)); CHECK(ID3D12Fence_SetEventOnCompletion(fence, value, event));
    if (WaitForSingleObject(event, 10000)) { printf("FAIL the graphics card doesn't finish\n"); ExitProcess(1); }
    CloseHandle(event); CHECK(ID3D12CommandAllocator_Reset(alloc)); CHECK(ID3D12GraphicsCommandList_Reset(list, alloc, NULL));
}
static ID3D12Resource *resource12(D3D12_HEAP_TYPE type, D3D12_RESOURCE_DIMENSION dim, UINT64 w, UINT h, DXGI_FORMAT f, D3D12_RESOURCE_FLAGS flags, D3D12_RESOURCE_STATES state, const D3D12_CLEAR_VALUE *clear)
{
    D3D12_HEAP_PROPERTIES hp = { type }; D3D12_RESOURCE_DESC d = { dim, 0, w, h, 1, 1, f, { 1, 0 }, dim == D3D12_RESOURCE_DIMENSION_BUFFER ? D3D12_TEXTURE_LAYOUT_ROW_MAJOR : D3D12_TEXTURE_LAYOUT_UNKNOWN, flags };
    ID3D12Resource *r; CHECK(ID3D12Device_CreateCommittedResource(dev12, &hp, 0, &d, state, clear, &IID_ID3D12Resource, (void **)&r)); return r;
}
static void barrier12(ID3D12Resource *r, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to)
{
    D3D12_RESOURCE_BARRIER b = { D3D12_RESOURCE_BARRIER_TYPE_TRANSITION }; b.Transition.pResource = r; b.Transition.StateBefore = from; b.Transition.StateAfter = to;
    b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES; ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);
}
static void copy12(ID3D12Resource *texture, ID3D12Resource *buffer, int w, int h, int to_texture)
{
    D3D12_TEXTURE_COPY_LOCATION t = { texture, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX }, b = { buffer, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT };
    b.PlacedFootprint.Footprint.Format = DXGI_FORMAT_R8G8B8A8_UNORM; b.PlacedFootprint.Footprint.Width = w; b.PlacedFootprint.Footprint.Height = h;
    b.PlacedFootprint.Footprint.Depth = 1; b.PlacedFootprint.Footprint.RowPitch = max(256, w * 4);
    if (to_texture) ID3D12GraphicsCommandList_CopyTextureRegion(list, &t, 0, 0, 0, &b, NULL); else ID3D12GraphicsCommandList_CopyTextureRegion(list, &b, 0, 0, 0, &t, NULL);
}
static void init12(void)
{
    D3D12_COMMAND_QUEUE_DESC q = {0}; D3D12_DESCRIPTOR_HEAP_DESC rh = { D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 2 }, dh = { D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 1 }, sh = { D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE };
    DXGI_SWAP_CHAIN_DESC1 desc = { N, N, DXGI_FORMAT_R8G8B8A8_UNORM, FALSE, { 1, 0 }, DXGI_USAGE_RENDER_TARGET_OUTPUT, 2, DXGI_SCALING_STRETCH, DXGI_SWAP_EFFECT_FLIP_DISCARD };
    D3D12_DESCRIPTOR_RANGE range = { D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1 }; D3D12_ROOT_PARAMETER param = { D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE };
    D3D12_STATIC_SAMPLER_DESC samp = { D3D12_FILTER_MIN_MAG_MIP_POINT, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, 0, 1, D3D12_COMPARISON_FUNC_NEVER };
    D3D12_ROOT_SIGNATURE_DESC rd = { 1, &param, 1, &samp, D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT };
    D3D12_INPUT_ELEMENT_DESC in[] = { { "POSITION", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 0 }, { "COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 16 }, { "TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 32 } };
    D3D12_GRAPHICS_PIPELINE_STATE_DESC p = {0}; D3D12_CLEAR_VALUE cd = { DXGI_FORMAT_D32_FLOAT }, cc = { DXGI_FORMAT_R8G8B8A8_UNORM };
    ID3DBlob *vs = compile("vs", "vs_5_0"), *ps = compile("ps", "ps_5_0"), *sig; IDXGIFactory4 *factory; IDXGISwapChain1 *swap1; D3D12_CPU_DESCRIPTOR_HANDLE h; BYTE *m; int i;
    CHECK(D3D12CreateDevice(NULL, D3D_FEATURE_LEVEL_11_0, &IID_ID3D12Device, (void **)&dev12)); CHECK(ID3D12Device_CreateCommandQueue(dev12, &q, &IID_ID3D12CommandQueue, (void **)&queue));
    CHECK(ID3D12Device_CreateDescriptorHeap(dev12, &rh, &IID_ID3D12DescriptorHeap, (void **)&rtvs)); CHECK(ID3D12Device_CreateDescriptorHeap(dev12, &dh, &IID_ID3D12DescriptorHeap, (void **)&dsvs));
    CHECK(ID3D12Device_CreateDescriptorHeap(dev12, &sh, &IID_ID3D12DescriptorHeap, (void **)&srvs));
    CHECK(ID3D12Device_CreateCommandAllocator(dev12, D3D12_COMMAND_LIST_TYPE_DIRECT, &IID_ID3D12CommandAllocator, (void **)&alloc));
    CHECK(ID3D12Device_CreateCommandList(dev12, 0, D3D12_COMMAND_LIST_TYPE_DIRECT, alloc, NULL, &IID_ID3D12GraphicsCommandList, (void **)&list));
    CHECK(ID3D12Device_CreateFence(dev12, 0, D3D12_FENCE_FLAG_NONE, &IID_ID3D12Fence, (void **)&fence));
    memcpy(cc.Color, background, sizeof(background)); cd.DepthStencil.Depth = 1;
    if (!offscreen)
    {
        CHECK(CreateDXGIFactory1(&IID_IDXGIFactory4, (void **)&factory)); CHECK(IDXGIFactory4_CreateSwapChainForHwnd(factory, (IUnknown *)queue, hwnd, &desc, NULL, NULL, &swap1));
        CHECK(IDXGISwapChain1_QueryInterface(swap1, &IID_IDXGISwapChain3, (void **)&swap3));
    }
    h = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(rtvs);
    for (i = 0; i < 2; i++)
    {
        if (offscreen) buf[i] = resource12(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DIMENSION_TEXTURE2D, N, N, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT, &cc);
        else CHECK(IDXGISwapChain3_GetBuffer(swap3, i, &IID_ID3D12Resource, (void **)&buf[i]));
        ID3D12Device_CreateRenderTargetView(dev12, buf[i], NULL, h); h.ptr += ID3D12Device_GetDescriptorHandleIncrementSize(dev12, D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
    }
    depth12 = resource12(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DIMENSION_TEXTURE2D, N, N, DXGI_FORMAT_D32_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE, &cd);
    ID3D12Device_CreateDepthStencilView(dev12, depth12, NULL, ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(dsvs));
    tex12 = resource12(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DIMENSION_TEXTURE2D, 8, 4, DXGI_FORMAT_R8G8B8A8_UNORM, 0, D3D12_RESOURCE_STATE_COPY_DEST, NULL);
    ID3D12Device_CreateShaderResourceView(dev12, tex12, NULL, ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(srvs));
    vb12 = resource12(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_DIMENSION_BUFFER, sizeof(vertices), 1, 0, 0, D3D12_RESOURCE_STATE_GENERIC_READ, NULL);
    up12 = resource12(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_DIMENSION_BUFFER, 1024, 1, 0, 0, D3D12_RESOURCE_STATE_GENERIC_READ, NULL);
    back12 = resource12(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_DIMENSION_BUFFER, N * N * 4, 1, 0, 0, D3D12_RESOURCE_STATE_COPY_DEST, NULL);
    CHECK(ID3D12Resource_Map(vb12, 0, NULL, (void **)&m)); memcpy(m, vertices, sizeof(vertices)); ID3D12Resource_Unmap(vb12, 0, NULL);
    CHECK(ID3D12Resource_Map(up12, 0, NULL, (void **)&m)); for (i = 0; i < 4; i++) memcpy(m + i * 256, texels[i], 32); ID3D12Resource_Unmap(up12, 0, NULL);
    copy12(tex12, up12, 8, 4, 1); barrier12(tex12, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE); run12();
    param.DescriptorTable.NumDescriptorRanges = 1; param.DescriptorTable.pDescriptorRanges = &range; param.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL; samp.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
    CHECK(D3D12SerializeRootSignature(&rd, D3D_ROOT_SIGNATURE_VERSION_1, &sig, NULL));
    CHECK(ID3D12Device_CreateRootSignature(dev12, 0, ID3D10Blob_GetBufferPointer(sig), ID3D10Blob_GetBufferSize(sig), &IID_ID3D12RootSignature, (void **)&root));
    p.pRootSignature = root; p.VS.pShaderBytecode = ID3D10Blob_GetBufferPointer(vs); p.VS.BytecodeLength = ID3D10Blob_GetBufferSize(vs); p.PS.pShaderBytecode = ID3D10Blob_GetBufferPointer(ps); p.PS.BytecodeLength = ID3D10Blob_GetBufferSize(ps);
    p.BlendState.RenderTarget[0].BlendEnable = TRUE; p.BlendState.RenderTarget[0].SrcBlend = D3D12_BLEND_SRC_ALPHA; p.BlendState.RenderTarget[0].DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
    p.BlendState.RenderTarget[0].BlendOp = p.BlendState.RenderTarget[0].BlendOpAlpha = D3D12_BLEND_OP_ADD; p.BlendState.RenderTarget[0].SrcBlendAlpha = D3D12_BLEND_ONE; p.BlendState.RenderTarget[0].DestBlendAlpha = D3D12_BLEND_ZERO;
    p.BlendState.RenderTarget[0].RenderTargetWriteMask = 15; p.SampleMask = ~0u; p.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID; p.RasterizerState.CullMode = D3D12_CULL_MODE_NONE; p.RasterizerState.DepthClipEnable = TRUE;
    p.DepthStencilState.DepthEnable = TRUE; p.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL; p.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
    p.InputLayout.pInputElementDescs = in; p.InputLayout.NumElements = 3; p.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE; p.NumRenderTargets = 1; p.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM; p.DSVFormat = DXGI_FORMAT_D32_FLOAT; p.SampleDesc.Count = 1;
    CHECK(ID3D12Device_CreateGraphicsPipelineState(dev12, &p, &IID_ID3D12PipelineState, (void **)&pso));
}
static void frame12(int read)
{
    int i = offscreen ? 0 : IDXGISwapChain3_GetCurrentBackBufferIndex(swap3); D3D12_CPU_DESCRIPTOR_HANDLE r = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(rtvs), d = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(dsvs);
    D3D12_VIEWPORT vp = { 0, 0, N, N, 0, 1 }; D3D12_RECT sc = { 0, 0, N, N }; D3D12_VERTEX_BUFFER_VIEW vb = { ID3D12Resource_GetGPUVirtualAddress(vb12), sizeof(vertices), sizeof(struct vertex) }; BYTE *m; int k;
    r.ptr += i * ID3D12Device_GetDescriptorHandleIncrementSize(dev12, D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
    barrier12(buf[i], D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET);
    ID3D12GraphicsCommandList_ClearRenderTargetView(list, r, background, 0, NULL); ID3D12GraphicsCommandList_ClearDepthStencilView(list, d, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, NULL);
    ID3D12GraphicsCommandList_OMSetRenderTargets(list, 1, &r, FALSE, &d); ID3D12GraphicsCommandList_RSSetViewports(list, 1, &vp); ID3D12GraphicsCommandList_RSSetScissorRects(list, 1, &sc);
    ID3D12GraphicsCommandList_SetGraphicsRootSignature(list, root); ID3D12GraphicsCommandList_SetPipelineState(list, pso); ID3D12GraphicsCommandList_SetDescriptorHeaps(list, 1, &srvs);
    ID3D12GraphicsCommandList_SetGraphicsRootDescriptorTable(list, 0, ID3D12DescriptorHeap_GetGPUDescriptorHandleForHeapStart(srvs));
    ID3D12GraphicsCommandList_IASetPrimitiveTopology(list, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST); ID3D12GraphicsCommandList_IASetVertexBuffers(list, 0, 1, &vb); ID3D12GraphicsCommandList_DrawInstanced(list, QUADS * 6, 1, 0, 0);
    barrier12(buf[i], D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE); if (read) copy12(buf[i], back12, N, N, 0);
    barrier12(buf[i], D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_PRESENT); run12();
    if (read)
    {
        CHECK(ID3D12Resource_Map(back12, 0, NULL, (void **)&m));
        for (k = 0; k < N * N; k++) { got[k * 4] = m[k * 4 + 2]; got[k * 4 + 1] = m[k * 4 + 1]; got[k * 4 + 2] = m[k * 4]; }
        ID3D12Resource_Unmap(back12, 0, NULL);
    }
    if (!offscreen) CHECK(IDXGISwapChain3_Present(swap3, 1, 0));
}

int main(int argc, char **argv)
{
    static const struct { const char *name; void (*init)(void), (*frame)(int); } apis[] = { { "d3d9", init9, frame9 }, { "d3d11", init11, frame11 }, { "d3d12", init12, frame12 } };
    WNDCLASSA wc = { 0, DefWindowProcA, 0, 0, GetModuleHandleA(NULL), NULL, NULL, NULL, NULL, "picture" }; RECT r = { 0, 0, N, N }; int api, i, bad = 0; MSG msg; char path[MAX_PATH] = "", name[60];
    for (api = 0; api < 3 && strcmp(apis[api].name, argc > 1 ? argv[1] : ""); api++);
    if (api == 3) return 2;
    offscreen = argc > 2; prepare();
    RegisterClassA(&wc); AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    hwnd = CreateWindowExA(0, "picture", "Hydra picture test", WS_OVERLAPPEDWINDOW | (offscreen ? 0 : WS_VISIBLE), 60, 60, r.right - r.left, r.bottom - r.top, NULL, NULL, wc.hInstance, NULL);
    apis[api].init();
    GetModuleFileNameA(GetModuleHandleA(argv[1]), path, sizeof(path)); printf("%s is %s, %lu bytes in memory\n", argv[1], path, ((IMAGE_NT_HEADERS *)((char *)GetModuleHandleA(argv[1]) + ((IMAGE_DOS_HEADER *)GetModuleHandleA(argv[1]))->e_lfanew))->OptionalHeader.SizeOfImage);
    if (getenv("PICTURE_WRONG")) texels[2][1] ^= 0x080000;   /* the test has to notice this */
    for (i = 0; i < 60; i++)
    {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        apis[api].frame(i == 0 || i == 1 || i == 59);
        if (i == 0 || i == 1 || i == 59) { sprintf(name, "%s, frame %d", argv[1], i + 1); bad |= compare(name); }
    }
    printf("done\n"); fflush(stdout); ExitProcess(bad);
}
