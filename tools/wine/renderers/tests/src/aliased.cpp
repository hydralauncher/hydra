// Two depth textures of one size that share their contents, as drivers of the time let them, and as
// GTA IV needs: it draws the scene into one, then tests its lights against the other while it
// samples the first. mtld3d copies the depth at each switch when depth.aliasSameSize asks for it.
// Random sequences of such passes have to give the picture that one depth texture of another size
// gives, for which nothing is copied at a switch.
#include "targets9.h"

struct random { unsigned state; float next() { state = state * 1664525 + 1013904223; return (state >> 8) / 16777216.f; } int below(int n) { return (int)(next() * n); } };

static const int triangles = 60000, lone_height = height + 3;
static IDirect3DVertexBuffer9 *mesh;
static target depth[2], lone, gbuffer[3], lit[2];

static bool make_mesh()
{
    void *data;
    if (!check_hr("mesh", dev->CreateVertexBuffer(triangles * 48, D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, &mesh, nullptr)) || FAILED(mesh->Lock(0, 0, &data, 0))) return false;
    random r = {7};
    float *v = (float *)data;
    for (int i = 0; i < triangles; ++i) {
        const float size = i % 50 ? 12 : 240, x = r.next() * 2.2f - 1.1f, y = r.next() * 2.2f - 1.1f, z = .1f + .85f * r.next(), shade = r.next();
        for (int k = 0; k < 3; ++k) {
            *v++ = x + (r.next() - .5f) * 4 * size / width;
            *v++ = y + (r.next() - .5f) * 4 * size / height;
            *v++ = z + (r.next() - .5f) * .04f;
            *v++ = shade;
        }
    }
    return SUCCEEDED(mesh->Unlock());
}

static void states(BOOL blend, BOOL write, D3DCMPFUNC test, BOOL stencil, D3DCMPFUNC stencil_test, int value)
{
    dev->SetRenderState(D3DRS_ALPHABLENDENABLE, blend);
    dev->SetRenderState(D3DRS_ZENABLE, TRUE);
    dev->SetRenderState(D3DRS_ZWRITEENABLE, write);
    dev->SetRenderState(D3DRS_ZFUNC, test);
    dev->SetRenderState(D3DRS_STENCILENABLE, stencil);
    dev->SetRenderState(D3DRS_STENCILFUNC, stencil_test);
    dev->SetRenderState(D3DRS_STENCILREF, value);
}

static void aim(IDirect3DSurface9 *surface)
{
    const D3DVIEWPORT9 all = {0, 0, width, height, 0, 1};
    dev->SetRenderTarget(0, surface);
    dev->SetViewport(&all);
}

// The passes of one frame; `single` draws them with the lone depth texture.
static void frame(unsigned seed, bool single)
{
    random r = {seed};
    int bound = 0;
    bool written = true; // since the last switch: the other texture is behind the bound one
    const float rows = single ? (float)height / lone_height : 1;
    auto bind = [&](int n) { bound = n, written = false, dev->SetDepthStencilSurface(single ? lone.surface : depth[n].surface); };
    dev->SetTexture(0, nullptr), dev->SetTexture(1, nullptr);
    dev->SetDepthStencilSurface(nullptr);
    aim(lit[single].surface);
    dev->Clear(0, nullptr, D3DCLEAR_TARGET, 0, 1, 0);
    bind(0);
    dev->Clear(0, nullptr, D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL, 0, 1, 0);
    for (int i = 0; i < 24; ++i) {
        const int what = i ? r.below(10) : 0, value = 1 + r.below(3), first = r.below(triangles / 2), count = 1 + r.below(triangles / 2 - 1);
        const float a = r.next(), b = r.next(), c = r.next(), d = r.next();
        if (what < 3) { // geometry into one or three targets, or into the depth alone
            const float place[4] = {(a - .5f) * .1f, (b - .5f) * .1f};
            dev->SetTexture(0, nullptr);
            aim(gbuffer[0].surface);
            for (int t = 1; t < 3 && what; ++t) dev->SetRenderTarget(t, gbuffer[t].surface);
            states(FALSE, TRUE, D3DCMP_LESSEQUAL, d < .7f, D3DCMP_ALWAYS, value);
            dev->SetRenderState(D3DRS_COLORWRITEENABLE, c < .3f ? 0 : 15);
            dev->SetVertexShader(vs_mesh);
            dev->SetVertexDeclaration(mesh_layout);
            dev->SetStreamSource(0, mesh, 0, 16);
            dev->SetVertexShaderConstantF(0, place, 1);
            dev->SetPixelShader(ps_three);
            dev->DrawPrimitive(D3DPT_TRIANGLELIST, first * 3, count);
            dev->SetRenderState(D3DRS_COLORWRITEENABLE, 15);
            for (int t = 1; t < 3; ++t) dev->SetRenderTarget(t, nullptr);
            written = true;
        } else if (what < 5) {
            bind(1 - bound);
        } else if (what == 9 && a < .15f) {
            dev->Clear(0, nullptr, D3DCLEAR_ZBUFFER | (b < .5f ? D3DCLEAR_STENCIL : 0), 0, 1, 0);
            written = true;
        } else { // a light that samples the bound depth, or the other one
            const bool own = what == 5;
            const float k[4] = {.25f, .125f, .125f};
            if (!own && written) bind(1 - bound);
            aim(lit[single].surface);
            dev->SetTexture(0, single ? lone.texture : depth[own ? bound : 1 - bound].texture);
            states(TRUE, FALSE, a < .5f ? D3DCMP_GREATER : D3DCMP_LESSEQUAL, b < .5f, D3DCMP_EQUAL, value);
            draw_quad(ps_light, k, d < .3f ? .9999f : c, rows);
            dev->SetTexture(0, nullptr);
        }
    }
}

int main(int argc, char **argv)
{
    start("aliased", argc, argv);
    if (!open_device() || !make_mesh()) return finish(3);
    const D3DFORMAT intz = (D3DFORMAT)MAKEFOURCC('I', 'N', 'T', 'Z');
    for (target &t : depth) t = make_target(intz, D3DUSAGE_DEPTHSTENCIL);
    lone = make_target(intz, D3DUSAGE_DEPTHSTENCIL, lone_height);
    for (target &t : gbuffer) t = make_target(D3DFMT_A8R8G8B8);
    for (target &t : lit) t = make_target(D3DFMT_A16B16G16R16F);
    IDirect3DSurface9 *sum, *result;
    if (failures || !check_hr("CreateRenderTarget", dev->CreateRenderTarget(width, height, D3DFMT_A8R8G8B8, D3DMULTISAMPLE_NONE, 0, FALSE, &sum, nullptr)) ||
        !check_hr("CreateOffscreenPlainSurface", dev->CreateOffscreenPlainSurface(width, height, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &result, nullptr))) return finish(3);
    dev->SetRenderState(D3DRS_SRCBLEND, D3DBLEND_ONE);
    dev->SetRenderState(D3DRS_DESTBLEND, D3DBLEND_ONE);
    dev->SetRenderState(D3DRS_STENCILPASS, D3DSTENCILOP_REPLACE);
    aim(sum);
    dev->Clear(0, nullptr, D3DCLEAR_TARGET, 0, 1, 0);
    // The differences add up on the GPU, so that its frames overlap as in a game.
    const float k[4] = {};
    for (int f = 0; f < 40; ++f) {
        dev->BeginScene();
        frame(1 + f, false);
        frame(1 + f, true);
        dev->SetDepthStencilSurface(nullptr);
        dev->SetRenderState(D3DRS_ZENABLE, FALSE);
        dev->SetRenderState(D3DRS_STENCILENABLE, FALSE);
        dev->SetRenderState(D3DRS_ALPHABLENDENABLE, TRUE);
        aim(sum);
        dev->SetTexture(0, lit[0].texture), dev->SetTexture(1, lit[1].texture);
        draw_quad(ps_differ, k);
        dev->EndScene();
    }
    D3DLOCKED_RECT locked;
    if (!check_hr("read back", dev->GetRenderTargetData(sum, result)) || !check_hr("LockRect", result->LockRect(&locked, nullptr, D3DLOCK_READONLY))) return finish(3);
    wrong_pixels wrong;
    bool drawn = true;
    for (int y = 0; y < height; ++y)
        for (int x = 0; x < width; ++x) {
            const DWORD v = ((const DWORD *)((const BYTE *)locked.pBits + y * locked.Pitch))[x];
            if (v >> 16 & 255) wrong.add(y);
            drawn &= v >> 24 == 255; // the comparison itself was drawn
        }
    result->UnlockRect();
    check("compared", drawn);
    wrong.check_none("same_as_one_depth_texture");
    return finish(0);
}
