// D3D11: textures of video formats, NV12 and P010, as Media Foundation and the players of
// games make them. A picture goes in by every way there is, and comes out by a copy to a
// staging texture and by a shader that reads both planes.
#include "common.h"
#include <d3d11_1.h>
#include <d3dcompiler.h>
#include <vector>

static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11ComputeShader *reader;
static const UINT W = 64, H = 48;

struct format
{
    DXGI_FORMAT whole, luma, chroma;
    UINT bytes; // of one number
    const char *name;
};
static const format formats[] = {
    {DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, 1, "nv12"},
    {DXGI_FORMAT_P010, DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM, 2, "p010"},
};

// A picture in memory: brightness, and below it the pairs of colour.
struct picture
{
    UINT pitch, bytes;
    std::vector<BYTE> data;
    picture(const format &f, UINT seed, UINT pitch_) : pitch(pitch_), bytes(f.bytes), data(pitch_ * H * 3 / 2, 0xee)
    {
        for (UINT y = 0; y < H * 3 / 2; ++y)
            for (UINT x = 0; x < W; ++x)
                set(x, y, bytes == 1 ? (x * 3 + y * 5 + seed) & 255 : (x * 771 + y * 1285 + seed * 257) & 0xffc0);
    }
    void set(UINT x, UINT y, UINT v) { memcpy(&data[y * pitch + x * bytes], &v, bytes); }
    UINT get(UINT x, UINT y) const { UINT v = 0; memcpy(&v, &data[y * pitch + x * bytes], bytes); return v; }
};

static ID3D11Texture2D *texture(const format &f, D3D11_USAGE usage, UINT bind, UINT access, const picture *first = nullptr, UINT slices = 1)
{
    D3D11_TEXTURE2D_DESC desc = {W, H, 1, slices, f.whole, {1, 0}, usage, bind, access, 0};
    D3D11_SUBRESOURCE_DATA data[4] = {};
    for (UINT i = 0; first && i < slices; ++i)
        data[i] = {first[i].data.data(), first[i].pitch, 0};
    ID3D11Texture2D *t = nullptr;
    device->CreateTexture2D(&desc, first ? data : nullptr, &t);
    return t;
}

static int wrong(const BYTE *got, UINT pitch, const picture &want, char *first)
{
    int bad = 0;
    for (UINT y = 0; y < H * 3 / 2; ++y)
        for (UINT x = 0; x < W; ++x)
        {
            UINT v = 0;
            memcpy(&v, got + y * pitch + x * want.bytes, want.bytes);
            if (v != want.get(x, y) && !bad++)
                sprintf(first, "%u instead of %u at %u, %u", v, want.get(x, y), x, y);
        }
    return bad;
}

static ID3D11ShaderResourceView *view(ID3D11Texture2D *t, DXGI_FORMAT format, UINT slice, bool array)
{
    D3D11_SHADER_RESOURCE_VIEW_DESC desc = {};
    desc.Format = format;
    if (array)
        desc.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2DARRAY, desc.Texture2DArray = {0, 1, slice, 1};
    else
        desc.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2D, desc.Texture2D = {0, 1};
    ID3D11ShaderResourceView *v = nullptr;
    device->CreateShaderResourceView(t, &desc, &v);
    return v;
}

static void expect(const format &f, const char *how, ID3D11Texture2D *t, const picture &want, UINT slice = 0, bool array = false)
{
    char name[80];
    snprintf(name, sizeof name, "%s_%s_copied", f.name, how);
    D3D11_MAPPED_SUBRESOURCE map;
    ID3D11Texture2D *read = texture(f, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE);
    if (!t || !read)
    {
        check(name, false, "no texture");
        return;
    }
    context->CopySubresourceRegion(read, 0, 0, 0, 0, t, slice, nullptr);
    if (check_hr(name, context->Map(read, 0, D3D11_MAP_READ, 0, &map)))
    {
        char first[80] = "";
        int bad = wrong((BYTE *)map.pData, map.RowPitch, want, first);
        check(name, !bad, "%d of %u numbers are wrong, the first is %s", bad, W * H * 3 / 2, first);
        context->Unmap(read, 0);
    }
    read->Release();

    D3D11_TEXTURE2D_DESC desc;
    t->GetDesc(&desc);
    snprintf(name, sizeof name, "%s_%s_desc", f.name, how);
    check(name, desc.Format == f.whole && desc.Width == W && desc.Height == H, "format %u, %ux%u", desc.Format, desc.Width, desc.Height);
    if (!(desc.BindFlags & D3D11_BIND_SHADER_RESOURCE) || array)
        return;
    snprintf(name, sizeof name, "%s_%s_read", f.name, how);
    ID3D11ShaderResourceView *views[2] = {view(t, f.luma, slice, array), view(t, f.chroma, slice, array)};
    if (!views[0] || !views[1])
    {
        check(name, false, "no views of the planes");
        return;
    }
    D3D11_BUFFER_DESC numbers = {W * H * 16, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS, 0, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, 16};
    ID3D11Buffer *out = nullptr, *back = nullptr;
    ID3D11UnorderedAccessView *uav = nullptr;
    device->CreateBuffer(&numbers, nullptr, &out);
    device->CreateUnorderedAccessView(out, nullptr, &uav);
    numbers = {W * H * 16, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ, 0, 0};
    device->CreateBuffer(&numbers, nullptr, &back);
    context->CSSetShader(reader, nullptr, 0);
    context->CSSetShaderResources(0, 2, views);
    context->CSSetUnorderedAccessViews(0, 1, &uav, nullptr);
    context->Dispatch(W / 8, H / 8, 1);
    ID3D11ShaderResourceView *none[2] = {};
    ID3D11UnorderedAccessView *no_uav = nullptr;
    context->CSSetShaderResources(0, 2, none);
    context->CSSetUnorderedAccessViews(0, 1, &no_uav, nullptr);
    context->CopyResource(back, out);
    if (check_hr(name, context->Map(back, 0, D3D11_MAP_READ, 0, &map)))
    {
        const float scale = f.bytes == 1 ? 255.0f : 65535.0f;
        int bad = 0;
        for (UINT y = 0; y < H; ++y)
            for (UINT x = 0; x < W; ++x)
            {
                const float *got = (float *)map.pData + (y * W + x) * 4;
                const UINT there[3] = {want.get(x, y), want.get(x / 2 * 2, H + y / 2), want.get(x / 2 * 2 + 1, H + y / 2)};
                for (int i = 0; i < 3; ++i)
                    bad += (UINT)(got[i] * scale + 0.5f) != there[i];
            }
        check(name, !bad, "%d of %u numbers are wrong", bad, W * H * 3);
        context->Unmap(back, 0);
    }
    uav->Release(), out->Release(), back->Release(), views[0]->Release(), views[1]->Release();
}

static void write(ID3D11DeviceContext *c, ID3D11Texture2D *t, D3D11_MAP how, const picture &p, const char *name)
{
    D3D11_MAPPED_SUBRESOURCE map;
    if (!check(name, t, "no texture") || !check_hr(name, c->Map(t, 0, how, 0, &map)))
        return;
    for (UINT y = 0; y < H * 3 / 2; ++y)
        memcpy((BYTE *)map.pData + y * map.RowPitch, &p.data[y * p.pitch], W * p.bytes);
    c->Unmap(t, 0);
}

static void all(const format &f)
{
    const UINT SRV = D3D11_BIND_SHADER_RESOURCE, RTV = D3D11_BIND_RENDER_TARGET, row = W * f.bytes;
    char name[80];
    const picture one(f, 1, row), two(f, 90, row + 32);
    UINT support = 0;
    HRESULT hr = device->CheckFormatSupport(f.whole, &support);
    snprintf(name, sizeof name, "%s_support", f.name);
    const UINT needed = D3D11_FORMAT_SUPPORT_TEXTURE2D | D3D11_FORMAT_SUPPORT_SHADER_SAMPLE;
    if (FAILED(hr) || (support & needed) != needed)
        return skip(name, "not offered");

    expect(f, "made", texture(f, D3D11_USAGE_DEFAULT, SRV, 0, &one), one);
    expect(f, "made_wide_rows", texture(f, D3D11_USAGE_IMMUTABLE, SRV, 0, &two), two);

    ID3D11Texture2D *plain = texture(f, D3D11_USAGE_DEFAULT, SRV | RTV, 0);
    context->UpdateSubresource(plain, 0, nullptr, two.data.data(), two.pitch, 0);
    expect(f, "updated", plain, two);
    // A part of the picture: 16 x 8 at 32, 16
    picture mixed = two;
    D3D11_BOX box = {32, 16, 0, 48, 24, 1};
    std::vector<BYTE> small(16 * f.bytes * 12);
    for (UINT y = 0; y < 12; ++y)
        for (UINT x = 0; x < 16; ++x)
        {
            const UINT v = f.bytes == 1 ? 200 - x - y : (200 - x - y) << 8;
            memcpy(&small[(y * 16 + x) * f.bytes], &v, f.bytes);
            mixed.set(32 + x, y < 8 ? 16 + y : H + 8 + y - 8, v);
        }
    context->UpdateSubresource(plain, 0, &box, small.data(), 16 * f.bytes, 0);
    expect(f, "updated_part", plain, mixed);

    ID3D11Texture2D *staging = texture(f, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE);
    snprintf(name, sizeof name, "%s_staging_map", f.name);
    write(context, staging, D3D11_MAP_WRITE, one, name);
    context->CopyResource(plain, staging);
    expect(f, "from_staging", plain, one);
    ID3D11Texture2D *other = texture(f, D3D11_USAGE_DEFAULT, SRV, 0, &two);
    context->CopyResource(plain, other);
    expect(f, "from_texture", plain, two);
    // The same part, from the staging texture to another place
    mixed = two;
    for (UINT y = 0; y < 12; ++y)
        for (UINT x = 0; x < 16; ++x)
            mixed.set(x + 8, y < 8 ? y + 4 : H + 2 + y - 8, one.get(32 + x, y < 8 ? 16 + y : H + 8 + y - 8));
    context->CopySubresourceRegion(plain, 0, 8, 4, 0, staging, 0, &box);
    expect(f, "part_from_staging", plain, mixed);
    ID3D11Texture2D *made = texture(f, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE, &two);
    expect(f, "staging_made", made, two);
    context->CopySubresourceRegion(made, 0, 8, 4, 0, staging, 0, &box);
    expect(f, "staging_to_staging", made, mixed);

    ID3D11Texture2D *dynamic = texture(f, D3D11_USAGE_DYNAMIC, SRV, D3D11_CPU_ACCESS_WRITE, &two);
    expect(f, "dynamic_made", dynamic, two);
    snprintf(name, sizeof name, "%s_dynamic_map", f.name);
    write(context, dynamic, D3D11_MAP_WRITE_DISCARD, one, name);
    expect(f, "dynamic", dynamic, one);
    ID3D11DeviceContext *deferred = nullptr;
    ID3D11CommandList *list = nullptr;
    if (SUCCEEDED(device->CreateDeferredContext(0, &deferred)))
    {
        write(deferred, dynamic, D3D11_MAP_WRITE_DISCARD, two, name);
        deferred->FinishCommandList(FALSE, &list);
        if (list)
            context->ExecuteCommandList(list, FALSE);
        expect(f, "dynamic_deferred", dynamic, two);
    }

    // What a decoder fills: many pictures in one texture
    const picture four[4] = {picture(f, 10, row), picture(f, 20, row), picture(f, 30, row), picture(f, 40, row)};
    ID3D11Texture2D *array = texture(f, D3D11_USAGE_DEFAULT, SRV, 0, four, 4);
    expect(f, "array", array, four[2], 2, true);
    context->CopySubresourceRegion(plain, 0, 0, 0, 0, array, 3, nullptr);
    expect(f, "from_array", plain, four[3]);

    // The planes as render targets
    const float grey[4] = {0.2f, 0, 0, 0}, colour[4] = {0.4f, 0.6f, 0, 0};
    D3D11_RENDER_TARGET_VIEW_DESC desc = {};
    desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2D;
    ID3D11RenderTargetView *targets[2] = {};
    desc.Format = f.luma, device->CreateRenderTargetView(plain, &desc, &targets[0]);
    desc.Format = f.chroma, device->CreateRenderTargetView(plain, &desc, &targets[1]);
    snprintf(name, sizeof name, "%s_targets", f.name);
    if (check(name, targets[0] && targets[1], "no views to draw into the planes"))
    {
        context->ClearRenderTargetView(targets[0], grey);
        context->ClearRenderTargetView(targets[1], colour);
        picture flat = one;
        const UINT top = f.bytes == 1 ? 255 : 65535;
        for (UINT y = 0; y < H * 3 / 2; ++y)
            for (UINT x = 0; x < W; ++x)
                flat.set(x, y, y < H ? top / 5 : x & 1 ? top / 5 * 3 : top / 5 * 2);
        expect(f, "drawn", plain, flat);
    }

    // A view that fits no plane, and a size that has no whole plane of colour
    ID3D11ShaderResourceView *bad = view(plain, DXGI_FORMAT_R8G8B8A8_UNORM, 0, false);
    snprintf(name, sizeof name, "%s_view_refused", f.name);
    check(name, !bad, "a view with four numbers for each texel");
    D3D11_TEXTURE2D_DESC odd = {63, 47, 1, 1, f.whole, {1, 0}, D3D11_USAGE_DEFAULT, SRV, 0, 0};
    ID3D11Texture2D *none = nullptr;
    snprintf(name, sizeof name, "%s_odd", f.name);
    info(name, "0x%08lx", (unsigned long)device->CreateTexture2D(&odd, nullptr, &none)); // DXVK makes one
}

int main(int argc, char **argv)
{
    start("video-d3d11", argc, argv);
    D3D_FEATURE_LEVEL level = {};
    if (!check_hr("device", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &device, &level, &context)))
        return finish(3);
    static const char text[] =
        "Texture2D<float> luma : register(t0); Texture2D<float2> chroma : register(t1);"
        "RWStructuredBuffer<float4> result : register(u0);"
        "[numthreads(8, 8, 1)] void main(uint3 at : SV_DispatchThreadID)"
        "{ result[at.y * 64 + at.x] = float4(luma.Load(int3(at.xy, 0)), chroma.Load(int3(at.xy / 2, 0)), 1); }";
    ID3DBlob *code = nullptr, *errors = nullptr;
    HRESULT hr = D3DCompile(text, sizeof text - 1, nullptr, nullptr, nullptr, "main", "cs_5_0", 0, 0, &code, &errors);
    if (!check("shader", SUCCEEDED(hr) && SUCCEEDED(device->CreateComputeShader(code->GetBufferPointer(), code->GetBufferSize(), nullptr, &reader)),
               "0x%08lx %s", (unsigned long)hr, errors ? (char *)errors->GetBufferPointer() : ""))
        return finish(3);
    for (const format &f : formats)
        all(f);
    check("device_kept", device->GetDeviceRemovedReason() == S_OK, "the device is gone");
    return finish(0);
}
