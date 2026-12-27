// A draw that samples the render target it draws into. Direct3D 9 lets it, and games of the time
// blur or tint a picture in place. A tile-based GPU writes finished tiles into the memory that the
// other tiles still read, unless the renderer gives the draw a copy. So the same draw is made
// twice, from the target itself and from a copy the test makes, and has to give the same picture.
#include "targets9.h"
#include <vector>

static void test(const char *name, D3DFORMAT format, bool linear, float shift)
{
    const int frames = 6;
    target picture = make_target(format), copy = make_target(format);
    IDirect3DSurface9 *back, *result;
    if (!picture.surface || !copy.surface) return;
    dev->GetBackBuffer(0, 0, D3DBACKBUFFER_TYPE_MONO, &back);
    if (!check_hr("CreateOffscreenPlainSurface", dev->CreateOffscreenPlainSurface(width, height, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &result, nullptr))) return;
    auto filter = [](DWORD f) { dev->SetSamplerState(0, D3DSAMP_MINFILTER, f), dev->SetSamplerState(0, D3DSAMP_MAGFILTER, f); };
    std::vector<DWORD> expected(width * height);
    wrong_pixels wrong;
    dev->SetRenderState(D3DRS_ZENABLE, FALSE);
    dev->SetDepthStencilSurface(nullptr);
    for (int i = 0; i < frames * 2; ++i) {
        const bool itself = i & 1;
        const float k[4] = {(float)(i / 2)};
        dev->BeginScene();
        dev->SetTexture(0, nullptr);
        dev->SetRenderTarget(0, picture.surface);
        draw_quad(ps_noise, k);
        // Another target in between ends the pass, as a game does, and leaves the copy useless for the second draw.
        if (itself) dev->SetRenderTarget(0, copy.surface), dev->Clear(0, nullptr, D3DCLEAR_TARGET, 0, 1, 0);
        else dev->StretchRect(picture.surface, nullptr, copy.surface, nullptr, D3DTEXF_POINT);
        dev->SetRenderTarget(0, picture.surface);
        dev->SetTexture(0, itself ? picture.texture : copy.texture);
        filter(linear ? D3DTEXF_LINEAR : D3DTEXF_POINT);
        draw_quad(ps_soften, k, .5f, 1, shift);
        filter(D3DTEXF_POINT);
        dev->SetRenderTarget(0, back);
        dev->SetTexture(0, picture.texture);
        draw_quad(ps_copy, k);
        dev->SetTexture(0, nullptr);
        dev->EndScene();
        D3DLOCKED_RECT locked;
        if (!check_hr("read back", dev->GetRenderTargetData(back, result)) || !check_hr("LockRect", result->LockRect(&locked, nullptr, D3DLOCK_READONLY))) return;
        for (int y = 0; y < height; ++y) {
            const BYTE *row = (const BYTE *)locked.pBits + y * locked.Pitch;
            if (!itself) { memcpy(&expected[y * width], row, width * 4); continue; }
            const BYTE *want = (const BYTE *)&expected[y * width];
            for (int x = 0; x < width; ++x)
                for (int c = 0; c < 3; ++c)
                    if (abs(row[x * 4 + c] - want[x * 4 + c]) > 2) { wrong.add(y); break; }
        }
        result->UnlockRect();
    }
    wrong.check_none(name);
    for (IUnknown *p : {(IUnknown *)picture.surface, (IUnknown *)picture.texture, (IUnknown *)copy.surface, (IUnknown *)copy.texture, (IUnknown *)back, (IUnknown *)result}) p->Release();
}

int main(int argc, char **argv)
{
    start("selfread", argc, argv);
    if (open_device()) {
        test("same_pixel", D3DFMT_A8R8G8B8, false, 0);
        test("half_a_pixel_beside", D3DFMT_A8R8G8B8, true, .5f);
        test("half_a_pixel_beside_no_alpha", D3DFMT_X8R8G8B8, true, .5f);
        test("half_a_pixel_beside_hdr", D3DFMT_A16B16G16R16F, true, .5f);
        test("a_pixel_beside_hdr", D3DFMT_A16B16G16R16F, false, 1);
    }
    return finish(0);
}
