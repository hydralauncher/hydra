// D3D9's fixed pipeline: every texture operation in a first and in a second stage, and
// specular, fog, alpha test, lighting, texture coordinates and the mixes with shaders.
// A renderer makes a shader of its own for each of these. What has to come out is
// worked out here from the documentation of D3DTEXTUREOP.
#include "common.h"
#include <d3d9.h>
#include <math.h>
#include "../shaders/bytecode.h"

struct vertex
{
    float x, y, z;
    float nx, ny, nz;
    DWORD diffuse, specular;
    float u, v, w;
};
static const DWORD fvf = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0);
enum { diffuse = 0xcc80c0ff, specular = 0x400a141e, factor = 0x403c78b4, first = 0x80c86432, second = 0xb02850a0, clear = 0xff000033 };

static IDirect3DDevice9 *device;
static IDirect3DSurface9 *target, *readback;
static IDirect3DTexture9 *textures[2];

struct color
{
    float v[4]; // red, green, blue, alpha
};
static color of(DWORD c) { return {{(c >> 16 & 255) / 255.0f, (c >> 8 & 255) / 255.0f, (c & 255) / 255.0f, (c >> 24) / 255.0f}}; }
static float clamped(float x) { return x < 0 ? 0 : x > 1 ? 1 : x; }

static const struct { D3DTEXTUREOP op; DWORD cap; const char *name; } operations[] = {
#define OP(x) {D3DTOP_##x, D3DTEXOPCAPS_##x, #x}
    OP(SELECTARG1), OP(SELECTARG2), OP(MODULATE), OP(MODULATE2X), OP(MODULATE4X), OP(ADD), OP(ADDSIGNED), OP(ADDSIGNED2X),
    OP(SUBTRACT), OP(ADDSMOOTH), OP(BLENDDIFFUSEALPHA), OP(BLENDTEXTUREALPHA), OP(BLENDFACTORALPHA), OP(BLENDTEXTUREALPHAPM),
    OP(BLENDCURRENTALPHA), OP(MODULATEALPHA_ADDCOLOR), OP(MODULATECOLOR_ADDALPHA), OP(MODULATEINVALPHA_ADDCOLOR),
    OP(MODULATEINVCOLOR_ADDALPHA), OP(DOTPRODUCT3), OP(MULTIPLYADD), OP(LERP)};

// The red, green and blue of an operation. `texture` and `current` are for the blends.
static color combine(D3DTEXTUREOP op, color a, color b, color c, color texture, color current)
{
    color r = current;
    float blend = op == D3DTOP_BLENDDIFFUSEALPHA ? of(diffuse).v[3] : op == D3DTOP_BLENDFACTORALPHA ? of(factor).v[3]
            : op == D3DTOP_BLENDCURRENTALPHA ? current.v[3] : texture.v[3];
    float dot = 0;
    for (int i = 0; i < 3; ++i)
        dot += 4 * (a.v[i] - 0.5f) * (b.v[i] - 0.5f);
    for (int i = 0; i < 3; ++i)
    {
        float x = a.v[i], y = b.v[i], z = c.v[i], out = 0;
        switch (op)
        {
            case D3DTOP_SELECTARG1: out = x; break;
            case D3DTOP_SELECTARG2: out = y; break;
            case D3DTOP_MODULATE: out = x * y; break;
            case D3DTOP_MODULATE2X: out = x * y * 2; break;
            case D3DTOP_MODULATE4X: out = x * y * 4; break;
            case D3DTOP_ADD: out = x + y; break;
            case D3DTOP_ADDSIGNED: out = x + y - 0.5f; break;
            case D3DTOP_ADDSIGNED2X: out = (x + y - 0.5f) * 2; break;
            case D3DTOP_SUBTRACT: out = x - y; break;
            case D3DTOP_ADDSMOOTH: out = x + y * (1 - x); break;
            case D3DTOP_BLENDDIFFUSEALPHA: case D3DTOP_BLENDTEXTUREALPHA: case D3DTOP_BLENDFACTORALPHA:
            case D3DTOP_BLENDCURRENTALPHA: out = x * blend + y * (1 - blend); break;
            case D3DTOP_BLENDTEXTUREALPHAPM: out = x + y * (1 - blend); break;
            case D3DTOP_MODULATEALPHA_ADDCOLOR: out = x + a.v[3] * y; break;
            case D3DTOP_MODULATECOLOR_ADDALPHA: out = x * y + a.v[3]; break;
            case D3DTOP_MODULATEINVALPHA_ADDCOLOR: out = (1 - a.v[3]) * y + x; break;
            case D3DTOP_MODULATEINVCOLOR_ADDALPHA: out = (1 - x) * y + a.v[3]; break;
            case D3DTOP_DOTPRODUCT3: out = dot; break;
            case D3DTOP_MULTIPLYADD: out = z + x * y; break;
            case D3DTOP_LERP: out = z * x + (1 - z) * y; break;
            default: break;
        }
        r.v[i] = clamped(out);
    }
    return r;
}

static void stage(int i, D3DTEXTUREOP op, DWORD arg1, DWORD arg2, DWORD arg0 = D3DTA_TFACTOR)
{
    device->SetTextureStageState(i, D3DTSS_COLOROP, op);
    device->SetTextureStageState(i, D3DTSS_COLORARG1, arg1);
    device->SetTextureStageState(i, D3DTSS_COLORARG2, arg2);
    device->SetTextureStageState(i, D3DTSS_COLORARG0, arg0);
    device->SetTextureStageState(i, D3DTSS_ALPHAOP, op == D3DTOP_DISABLE ? D3DTOP_DISABLE : D3DTOP_SELECTARG1);
    device->SetTextureStageState(i, D3DTSS_ALPHAARG1, i ? D3DTA_CURRENT : D3DTA_TEXTURE);
}

static void begin()
{
    const D3DMATRIX identity = {{{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1}}};
    for (D3DTRANSFORMSTATETYPE t : {D3DTS_WORLD, D3DTS_VIEW, D3DTS_PROJECTION, D3DTS_TEXTURE0})
        device->SetTransform(t, &identity);
    device->SetRenderTarget(0, target);
    const struct { D3DRENDERSTATETYPE state; DWORD value; } states[] = {{D3DRS_CULLMODE, D3DCULL_NONE}, {D3DRS_LIGHTING, FALSE},
            {D3DRS_ZENABLE, FALSE}, {D3DRS_SPECULARENABLE, FALSE}, {D3DRS_FOGENABLE, FALSE}, {D3DRS_ALPHATESTENABLE, FALSE},
            {D3DRS_TEXTUREFACTOR, factor}, {D3DRS_SHADEMODE, D3DSHADE_GOURAUD}, {D3DRS_FOGTABLEMODE, D3DFOG_NONE}, {D3DRS_FOGVERTEXMODE, D3DFOG_NONE}};
    for (auto &s : states)
        device->SetRenderState(s.state, s.value);
    for (int i = 0; i < 8; ++i)
    {
        device->SetTexture(i, i < 2 ? textures[i] : nullptr);
        stage(i, D3DTOP_DISABLE, D3DTA_TEXTURE, D3DTA_CURRENT);
        device->SetTextureStageState(i, D3DTSS_TEXCOORDINDEX, 0);
        device->SetTextureStageState(i, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE);
        device->SetTextureStageState(i, D3DTSS_RESULTARG, D3DTA_CURRENT);
        for (D3DSAMPLERSTATETYPE s : {D3DSAMP_MINFILTER, D3DSAMP_MAGFILTER})
            device->SetSamplerState(i, s, D3DTEXF_POINT);
        for (D3DSAMPLERSTATETYPE s : {D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV})
            device->SetSamplerState(i, s, D3DTADDRESS_CLAMP);
    }
    device->SetVertexShader(nullptr);
    device->SetPixelShader(nullptr);
    device->SetFVF(fvf);
}

static void quad(vertex *v)
{
    const float corners[4][2] = {{-1, 1}, {1, 1}, {-1, -1}, {1, -1}};
    for (int i = 0; i < 4; ++i)
        v[i] = {corners[i][0], corners[i][1], 0.5f, 0, 0, -1, diffuse, specular, (corners[i][0] + 1) / 2, (1 - corners[i][1]) / 2, 0};
}

// One colour all over, or one for the left half and one for the right.
static bool drawn(const char *name, const color *want, int halves = 1, const void *data = nullptr, UINT stride = sizeof(vertex))
{
    vertex v[4];
    quad(v);
    device->Clear(0, nullptr, D3DCLEAR_TARGET, clear, 1.0f, 0);
    device->BeginScene();
    HRESULT hr = device->DrawPrimitiveUP(D3DPT_TRIANGLESTRIP, 2, data ? data : v, stride);
    device->EndScene();
    D3DLOCKED_RECT lock;
    if (!check_hr(name, hr) || !check_hr(name, device->GetRenderTargetData(target, readback))
            || !check_hr(name, readback->LockRect(&lock, nullptr, D3DLOCK_READONLY)))
        return false;
    char why[200] = "";
    for (int half = 0; half < 2; ++half)
    {
        const BYTE *p = (const BYTE *)lock.pBits + 20 * lock.Pitch + (half ? 48 : 16) * 4;
        const color &w = want[halves == 2 ? half : 0];
        const int got[3] = {p[2], p[1], p[0]};
        for (int i = 0; i < 3 && !*why; ++i)
            if (abs(got[i] - (int)lroundf(w.v[i] * 255)) > 2)
                snprintf(why, sizeof why, "%s half is %d,%d,%d, not %.0f,%.0f,%.0f", half ? "the right" : "the left", got[0], got[1], got[2],
                        w.v[0] * 255, w.v[1] * 255, w.v[2] * 255);
    }
    readback->UnlockRect();
    return check(name, !*why, "%s", why);
}

int main(int argc, char **argv)
{
    start("fixed", argc, argv);
    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!check("create", d3d != nullptr, "Direct3DCreate9 gave nothing"))
        return finish(3);
    // Never shown.
    HWND window = CreateWindowA("static", "fixed", WS_OVERLAPPEDWINDOW, 0, 0, 64, 64, nullptr, nullptr, nullptr, nullptr);
    D3DPRESENT_PARAMETERS present = {};
    present.Windowed = TRUE, present.SwapEffect = D3DSWAPEFFECT_DISCARD, present.BackBufferFormat = D3DFMT_X8R8G8B8;
    present.BackBufferWidth = present.BackBufferHeight = target_size, present.hDeviceWindow = window;
    if (!check_hr("device", d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &present, &device))
            || !check_hr("target", device->CreateRenderTarget(target_size, target_size, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &target, nullptr))
            || !check_hr("target", device->CreateOffscreenPlainSurface(target_size, target_size, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &readback, nullptr)))
        return finish(3);
    D3DCAPS9 caps = {};
    device->GetDeviceCaps(&caps);
    D3DLOCKED_RECT lock;
    for (int i = 0; i < 2; ++i)
    {
        device->CreateTexture(1, 1, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, &textures[i], nullptr);
        textures[i]->LockRect(0, &lock, nullptr, 0);
        *(DWORD *)lock.pBits = i ? second : first;
        textures[i]->UnlockRect(0);
    }
    const color d = of(diffuse), t0 = of(first), t1 = of(second), f = of(factor), s = of(specular);
    color lit; // the texture times the diffuse colour, with the texture's alpha
    for (int i = 0; i < 4; ++i)
        lit.v[i] = i < 3 ? t0.v[i] * d.v[i] : t0.v[i];

    for (auto &o : operations)
    {
        char name[64];
        if (!(caps.TextureOpCaps & o.cap))
        {
            skip(o.name, "the device does not offer it");
            continue;
        }
        begin();
        stage(0, o.op, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        color want = combine(o.op, t0, d, f, t0, d);
        snprintf(name, sizeof name, "first_%s", o.name), CharLowerA(name);
        drawn(name, &want);
        begin();
        stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        stage(1, o.op, D3DTA_TEXTURE, D3DTA_CURRENT);
        want = combine(o.op, t1, lit, f, t1, lit);
        snprintf(name, sizeof name, "second_%s", o.name), CharLowerA(name);
        drawn(name, &want);
    }

    color want;
    begin();
    stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE | D3DTA_COMPLEMENT, D3DTA_DIFFUSE);
    for (int i = 0; i < 3; ++i)
        want.v[i] = 1 - t0.v[i];
    drawn("complement", &want);
    begin();
    stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE | D3DTA_ALPHAREPLICATE, D3DTA_DIFFUSE);
    for (int i = 0; i < 3; ++i)
        want.v[i] = t0.v[3];
    drawn("alpha_replicate", &want);
    begin();
    stage(0, D3DTOP_ADD, D3DTA_SPECULAR, D3DTA_TFACTOR);
    for (int i = 0; i < 3; ++i)
        want.v[i] = s.v[i] + f.v[i];
    drawn("specular_argument", &want);
    if (caps.PrimitiveMiscCaps & D3DPMISCCAPS_TSSARGTEMP)
    {
        begin();
        stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_CURRENT);
        device->SetTextureStageState(0, D3DTSS_RESULTARG, D3DTA_TEMP);
        stage(1, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_TEMP);
        for (int i = 0; i < 3; ++i)
            want.v[i] = t0.v[i] * t1.v[i];
        drawn("temporary_register", &want);
    }
    if (caps.MaxTextureBlendStages >= 8)
    {
        begin();
        for (int i = 0; i < 8; ++i)
        {
            device->SetTexture(i, textures[i & 1]);
            stage(i, i ? D3DTOP_BLENDFACTORALPHA : D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_CURRENT);
            for (int c = 0; c < 3; ++c)
                want.v[c] = i ? (i & 1 ? t1 : t0).v[c] * f.v[3] + want.v[c] * (1 - f.v[3]) : t0.v[c];
        }
        drawn("eight_stages", &want);
    }

    begin();
    stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
    device->SetRenderState(D3DRS_SPECULARENABLE, TRUE);
    for (int i = 0; i < 3; ++i)
        want.v[i] = clamped(lit.v[i] + s.v[i]);
    drawn("specular_added", &want);

    const color fog = of(0xff6432c8);
    begin();
    stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
    device->SetRenderState(D3DRS_FOGENABLE, TRUE);
    device->SetRenderState(D3DRS_FOGCOLOR, 0xff6432c8);
    for (int i = 0; i < 3; ++i)
        want.v[i] = lit.v[i] * s.v[3] + fog.v[i] * (1 - s.v[3]);
    drawn("fog_from_specular_alpha", &want);
    const float fog_start = 0, fog_end = 2;
    for (bool table : {false, true})
    {
        begin();
        stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        device->SetRenderState(D3DRS_FOGENABLE, TRUE);
        device->SetRenderState(D3DRS_FOGCOLOR, 0xff6432c8);
        device->SetRenderState(table ? D3DRS_FOGTABLEMODE : D3DRS_FOGVERTEXMODE, D3DFOG_LINEAR);
        device->SetRenderState(D3DRS_FOGSTART, *(const DWORD *)&fog_start);
        device->SetRenderState(D3DRS_FOGEND, *(const DWORD *)&fog_end);
        for (int i = 0; i < 3; ++i) // the depth is 0.5
            want.v[i] = lit.v[i] * 0.75f + fog.v[i] * 0.25f;
        drawn(table ? "fog_table_linear" : "fog_vertex_linear", &want);
    }

    for (bool kept : {true, false})
    {
        begin();
        stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        device->SetRenderState(D3DRS_ALPHATESTENABLE, TRUE);
        device->SetRenderState(D3DRS_ALPHAFUNC, D3DCMP_GREATEREQUAL);
        device->SetRenderState(D3DRS_ALPHAREF, kept ? 0x60 : 0xa0);
        want = kept ? t0 : of(clear);
        drawn(kept ? "alpha_test_kept" : "alpha_test_dropped", &want);
    }

    D3DMATERIAL9 material = {};
    material.Diffuse = {0.5f, 0.25f, 1, 1}, material.Ambient = {1, 1, 0, 1}, material.Emissive = {0, 0.1f, 0, 0};
    D3DLIGHT9 light = {};
    light.Type = D3DLIGHT_DIRECTIONAL, light.Diffuse = {0.8f, 0.8f, 0.4f, 1}, light.Direction = {0, 0, 1};
    begin();
    stage(0, D3DTOP_SELECTARG1, D3DTA_DIFFUSE, D3DTA_TEXTURE);
    device->SetMaterial(&material);
    device->SetLight(0, &light);
    device->LightEnable(0, TRUE);
    device->SetRenderState(D3DRS_LIGHTING, TRUE);
    device->SetRenderState(D3DRS_COLORVERTEX, FALSE);
    device->SetRenderState(D3DRS_AMBIENT, 0xff333333);
    want = {{0.4f + 0.2f, 0.2f + 0.2f + 0.1f, 0.4f, 1}};
    drawn("directional_light", &want);
    light.Type = D3DLIGHT_POINT, light.Position = {0, 0, -1000}, light.Range = 1e6f, light.Attenuation0 = 2;
    device->SetLight(0, &light);
    want = {{0.2f + 0.2f, 0.1f + 0.2f + 0.1f, 0.2f, 1}};
    drawn("point_light", &want);
    device->LightEnable(0, FALSE);

    // Two texels beside each other tell where a coordinate went.
    IDirect3DTexture9 *pair = nullptr;
    device->CreateTexture(2, 1, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, &pair, nullptr);
    pair->LockRect(0, &lock, nullptr, 0);
    ((DWORD *)lock.pBits)[0] = first, ((DWORD *)lock.pBits)[1] = second;
    pair->UnlockRect(0);
    const color both[2] = {t0, t1}, swapped[2] = {t1, t0};
    begin();
    stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_DIFFUSE);
    device->SetTexture(0, pair);
    drawn("texture_coordinates", both, 2);
    D3DMATRIX flip = {{{-1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1, 0, 0, 0, 0, 1}}}; // u becomes 1 - u where the third is 1
    vertex v[4];
    quad(v);
    for (vertex &one : v)
        one.w = 1;
    device->SetTransform(D3DTS_TEXTURE0, &flip);
    device->SetTextureStageState(0, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_COUNT2);
    drawn("texture_transform", swapped, 2, v);
    begin();
    stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_DIFFUSE);
    device->SetTexture(0, pair);
    const D3DMATRIX from_position = {{{-0.5f, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.5f, 0, 0, 1}}};
    device->SetTransform(D3DTS_TEXTURE0, &from_position);
    device->SetTextureStageState(0, D3DTSS_TEXCOORDINDEX, D3DTSS_TCI_CAMERASPACEPOSITION);
    device->SetTextureStageState(0, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_COUNT2);
    drawn("generated_coordinates", swapped, 2);

    IDirect3DCubeTexture9 *cube = nullptr;
    if (check_hr("cube_texture", device->CreateCubeTexture(1, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, &cube, nullptr)))
    {
        for (int face = 0; face < 6; ++face)
        {
            cube->LockRect((D3DCUBEMAP_FACES)face, 0, &lock, nullptr, 0);
            *(DWORD *)lock.pBits = face == D3DCUBEMAP_FACE_NEGATIVE_X ? first : face == D3DCUBEMAP_FACE_POSITIVE_X ? second : 0;
            cube->UnlockRect((D3DCUBEMAP_FACES)face, 0);
        }
        begin();
        stage(0, D3DTOP_SELECTARG1, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        device->SetTexture(0, cube);
        quad(v);
        for (int i = 0; i < 4; ++i)
            v[i].u = i & 1 ? 1 : -1, v[i].v = v[i].w = 0.0f;
        // Between the two the coordinate goes through 0, but not at the places looked at.
        drawn("cube_texture", both, 2, v);
    }

    // Half of a pipeline each: a shader for vertices with fixed pixels, and the other way.
    IDirect3DVertexShader9 *vs = nullptr;
    IDirect3DPixelShader9 *ps = nullptr;
    IDirect3DVertexDeclaration9 *layout = nullptr;
    struct plain { float x, y, z, w; DWORD c; float u, v; } p[4];
    quad(v);
    for (int i = 0; i < 4; ++i)
        p[i] = {v[i].x, v[i].y, 0.5f, 1, diffuse, v[i].u, v[i].v};
    const D3DVERTEXELEMENT9 elements[] = {{0, 0, D3DDECLTYPE_FLOAT4, 0, D3DDECLUSAGE_POSITION, 0},
            {0, 16, D3DDECLTYPE_D3DCOLOR, 0, D3DDECLUSAGE_COLOR, 0}, {0, 20, D3DDECLTYPE_FLOAT2, 0, D3DDECLUSAGE_TEXCOORD, 0}, D3DDECL_END()};
    const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    if (check_hr("shaders", device->CreateVertexShader((const DWORD *)vs_2_0_main, &vs))
            && check_hr("shaders", device->CreatePixelShader((const DWORD *)ps_2_0_texture, &ps))
            && check_hr("shaders", device->CreateVertexDeclaration(elements, &layout)))
    {
        begin();
        stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
        device->SetVertexDeclaration(layout);
        device->SetVertexShader(vs);
        device->SetVertexShaderConstantF(0, identity, 4);
        drawn("vertex_shader_fixed_pixels", &lit, 1, p, sizeof *p);
        begin();
        device->SetTexture(0, pair);
        const float ones[4] = {1, 1, 1, 1}; // the shader multiplies with it
        device->SetPixelShader(ps);
        device->SetPixelShaderConstantF(0, ones, 1);
        drawn("fixed_vertices_pixel_shader", both, 2);
    }

    // Vertices in pixels, as menus have them.
    struct flat { float x, y, z, rhw; DWORD c; float u, v; } screen[4];
    for (int i = 0; i < 4; ++i)
        screen[i] = {i & 1 ? 63.5f : -0.5f, i & 2 ? 63.5f : -0.5f, 0.5f, 1, diffuse, i & 1 ? 1.0f : 0.0f, i & 2 ? 1.0f : 0.0f};
    begin();
    device->SetFVF(D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1);
    stage(0, D3DTOP_MODULATE, D3DTA_TEXTURE, D3DTA_DIFFUSE);
    drawn("vertices_in_pixels", &lit, 1, screen, sizeof *screen);
    return finish(0);
}
