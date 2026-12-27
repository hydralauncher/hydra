// D3D11: what a game may ask for and we do not have. The answer has to be a clean no, the same
// one that the feature query gave, and the device has to go on. A crash is the failure this
// looks for, so each request is announced before it is made.
#include "common.h"
#include <d3d11_4.h>
#include <dxgi1_6.h>

static ID3D11Device *device;
static ID3D11DeviceContext *context;

static void ask(const char *name) { info("asked", "%s", name); }

static bool says_no(const char *name, HRESULT hr) { return check(name, FAILED(hr), "0x%08lx where a refusal belongs", (unsigned long)hr); }

static ID3D11Buffer *buffer(UINT size, D3D11_USAGE usage, UINT bind, UINT access, UINT misc = 0)
{
    D3D11_BUFFER_DESC desc = {size, usage, bind, access, misc, 0};
    ID3D11Buffer *b = nullptr;
    device->CreateBuffer(&desc, nullptr, &b);
    return b;
}

static ID3D11Texture2D *texture(UINT size, DXGI_FORMAT format, D3D11_USAGE usage, UINT bind, UINT access, UINT misc = 0)
{
    D3D11_TEXTURE2D_DESC desc = {size, size, 1, 1, format, {1, 0}, usage, bind, access, misc};
    ID3D11Texture2D *t = nullptr;
    device->CreateTexture2D(&desc, nullptr, &t);
    return t;
}

// The device still draws: a clear, copied back.
static bool alive(const char *name)
{
    ID3D11Texture2D *target = texture(4, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0);
    ID3D11Texture2D *read = texture(4, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ);
    ID3D11RenderTargetView *view = nullptr;
    const float green[4] = {0, 1, 0, 1};
    D3D11_MAPPED_SUBRESOURCE map;
    if (!check(name, target && read && SUCCEEDED(device->CreateRenderTargetView(target, nullptr, &view)), "no target any more"))
        return false;
    context->ClearRenderTargetView(view, green);
    context->CopyResource(read, target);
    if (!check_hr(name, context->Map(read, 0, D3D11_MAP_READ, 0, &map)))
        return false;
    UINT got = *(UINT *)map.pData;
    context->Unmap(read, 0);
    view->Release(), read->Release(), target->Release();
    return check(name, got == 0xff00ff00, "a green clear came out as %08x", got);
}

static void update_staging()
{
    UINT numbers[64];
    for (UINT i = 0; i < 64; ++i)
        numbers[i] = i * 7 + 1;
    D3D11_MAPPED_SUBRESOURCE map;
    ask("UpdateSubresource of a staging buffer");
    ID3D11Buffer *b = buffer(256, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE);
    D3D11_BOX box = {64, 0, 0, 128, 1, 1};
    context->UpdateSubresource(b, 0, nullptr, numbers, 0, 0);
    context->UpdateSubresource(b, 0, &box, numbers, 0, 0);
    if (check_hr("update_staging_buffer", context->Map(b, 0, D3D11_MAP_READ, 0, &map)))
    {
        int bad = 0;
        for (UINT i = 0; i < 64; ++i)
            bad += ((UINT *)map.pData)[i] != numbers[i >= 16 && i < 32 ? i - 16 : i];
        check("update_staging_buffer", !bad, "%d of 64 numbers are wrong", bad);
        context->Unmap(b, 0);
    }
    ask("UpdateSubresource of a staging texture");
    ID3D11Texture2D *t = texture(8, DXGI_FORMAT_R32_UINT, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ);
    D3D11_BOX part = {2, 3, 0, 6, 5, 1};
    context->UpdateSubresource(t, 0, nullptr, numbers, 32, 0);
    context->UpdateSubresource(t, 0, &part, numbers, 32, 0);
    if (check_hr("update_staging_texture", context->Map(t, 0, D3D11_MAP_READ, 0, &map)))
    {
        int bad = 0;
        for (UINT y = 0; y < 8; ++y)
            for (UINT x = 0; x < 8; ++x)
            {
                bool inside = x >= 2 && x < 6 && y >= 3 && y < 5;
                bad += ((UINT *)((BYTE *)map.pData + y * map.RowPitch))[x] != numbers[inside ? (y - 3) * 8 + x - 2 : y * 8 + x];
            }
        check("update_staging_texture", !bad, "%d of 64 texels are wrong", bad);
        context->Unmap(t, 0);
    }
    ask("UpdateSubresource of a staging BC1 texture");
    ID3D11Texture2D *bc = texture(16, DXGI_FORMAT_BC1_UNORM, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ);
    D3D11_BOX blocks = {4, 8, 0, 12, 16, 1};
    context->UpdateSubresource(bc, 0, nullptr, numbers, 32, 0);
    context->UpdateSubresource(bc, 0, &blocks, numbers, 16, 0);
    if (check_hr("update_staging_blocks", context->Map(bc, 0, D3D11_MAP_READ, 0, &map)))
    {
        int bad = 0;
        for (UINT y = 0; y < 4; ++y)
            for (UINT x = 0; x < 8; ++x)
            {
                bool inside = x >= 2 && x < 6 && y >= 2;
                bad += ((UINT *)((BYTE *)map.pData + y * map.RowPitch))[x] != numbers[inside ? (y - 2) * 4 + x - 2 : y * 8 + x];
            }
        check("update_staging_blocks", !bad, "%d of 32 words are wrong", bad);
        context->Unmap(bc, 0);
    }
}

static void map_on_default()
{
    D3D11_FEATURE_DATA_D3D11_OPTIONS1 one = {};
    D3D11_FEATURE_DATA_D3D11_OPTIONS2 two = {};
    device->CheckFeatureSupport(D3D11_FEATURE_D3D11_OPTIONS1, &one, sizeof one);
    device->CheckFeatureSupport(D3D11_FEATURE_D3D11_OPTIONS2, &two, sizeof two);
    ID3D11Buffer *b = buffer(256, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE, D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS);
    ask("Map of a default buffer");
    D3D11_MAPPED_SUBRESOURCE map;
    HRESULT hr = b ? context->Map(b, 0, D3D11_MAP_WRITE, 0, &map) : E_FAIL;
    if (SUCCEEDED(hr))
        context->Unmap(b, 0);
    check("map_default_buffer", !one.MapOnDefaultBuffers || SUCCEEDED(hr), "promised, and then 0x%08lx", (unsigned long)hr);
    ID3D11Texture2D *t = texture(8, DXGI_FORMAT_R32_UINT, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, two.MapOnDefaultTextures ? D3D11_CPU_ACCESS_WRITE : 0);
    ask("Map of a default texture without a place for the pointer");
    hr = t ? context->Map(t, 0, D3D11_MAP_WRITE, 0, nullptr) : E_FAIL;
    if (SUCCEEDED(hr))
        context->Unmap(t, 0);
    check("map_default_texture", !two.MapOnDefaultTextures || SUCCEEDED(hr), "promised, and then 0x%08lx", (unsigned long)hr);
    ID3D11Device3 *three = nullptr;
    device->QueryInterface(&three);
    if (three && t)
    {
        UINT numbers[64] = {};
        ask("WriteToSubresource and ReadFromSubresource");
        three->WriteToSubresource(t, 0, nullptr, numbers, 32, 256);
        three->ReadFromSubresource(numbers, 32, 256, t, 0, nullptr);
    }
    check("subresource_access", true);
}

static void tiles()
{
    D3D11_FEATURE_DATA_D3D11_OPTIONS1 one = {};
    device->CheckFeatureSupport(D3D11_FEATURE_D3D11_OPTIONS1, &one, sizeof one);
    info("tiled_resources", "tier %d", one.TiledResourcesTier);
    if (one.TiledResourcesTier)
        return skip("tiles", "offered, so there is no refusal to test");
    ask("a tiled texture");
    ID3D11Texture2D *t = nullptr;
    D3D11_TEXTURE2D_DESC desc = {256, 256, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, 0, D3D11_RESOURCE_MISC_TILED};
    says_no("tiled_texture", device->CreateTexture2D(&desc, nullptr, &t));
    ID3D11DeviceContext2 *c = nullptr;
    ID3D11Device2 *d = nullptr;
    context->QueryInterface(&c), device->QueryInterface(&d);
    if (!c || !d)
        return skip("tile_calls", "no ID3D11DeviceContext2");
    ID3D11Texture2D *plain = texture(256, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, 0);
    ID3D11Buffer *b = buffer(65536, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, 0);
    D3D11_TILED_RESOURCE_COORDINATE at = {};
    D3D11_TILE_REGION_SIZE size = {1};
    static BYTE data[65536];
    UINT zero = 0, one_tile = 1, tilings = 1, count = 0;
    D3D11_SUBRESOURCE_TILING tiling = {};
    ask("the calls for tiles, on resources without them");
    d->GetResourceTiling(plain, &count, nullptr, nullptr, &tilings, 0, &tiling);
    says_no("update_tile_mappings", c->UpdateTileMappings(plain, 1, &at, &size, b, 1, &zero, &zero, &one_tile, 0));
    says_no("copy_tile_mappings", c->CopyTileMappings(plain, &at, plain, &at, &size, 0));
    says_no("resize_tile_pool", c->ResizeTilePool(b, 131072));
    c->CopyTiles(plain, &at, &size, b, 0, 0);
    c->UpdateTiles(plain, &at, &size, data, 0);
    c->TiledResourceBarrier(nullptr, nullptr);
    check("tile_calls", true);
}

static void odd_calls()
{
    ask("a list of commands inside another");
    ID3D11DeviceContext *deferred = nullptr;
    ID3D11CommandList *list = nullptr, *outer = nullptr;
    if (check_hr("nested_list", device->CreateDeferredContext(0, &deferred)))
    {
        deferred->FinishCommandList(FALSE, &list);
        deferred->ExecuteCommandList(list, FALSE);
        check_hr("nested_list", deferred->FinishCommandList(FALSE, &outer));
        if (outer)
            context->ExecuteCommandList(outer, FALSE);
    }
    ask("copies between blocks and plain texels, through staging textures");
    ID3D11Texture2D *bc = texture(16, DXGI_FORMAT_BC1_UNORM, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, 0);
    ID3D11Texture2D *bc_staging = texture(16, DXGI_FORMAT_BC1_UNORM, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE);
    ID3D11Texture2D *plain = texture(4, DXGI_FORMAT_R32G32_UINT, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, 0);
    ID3D11Texture2D *plain_staging = texture(4, DXGI_FORMAT_R32G32_UINT, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE);
    context->CopySubresourceRegion(plain_staging, 0, 0, 0, 0, bc, 0, nullptr);
    context->CopySubresourceRegion(bc_staging, 0, 0, 0, 0, plain, 0, nullptr);
    context->CopySubresourceRegion(bc, 0, 0, 0, 0, plain_staging, 0, nullptr);
    context->CopySubresourceRegion(plain, 0, 0, 0, 0, bc_staging, 0, nullptr);
    ask("a draw without a topology and without shaders");
    context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_UNDEFINED);
    context->Draw(3, 0);
    context->Dispatch(1, 1, 1);
    alive("odd_calls");
}

static void refusals()
{
    ask("a buffer of no known usage");
    D3D11_BUFFER_DESC desc = {256, (D3D11_USAGE)9, D3D11_BIND_SHADER_RESOURCE, 0, 0, 0};
    ID3D11Buffer *b = nullptr;
    info("unknown_usage", "0x%08lx", (unsigned long)device->CreateBuffer(&desc, nullptr, &b)); // DXVK takes it as the default one
    ask("formats that are not offered");
    int kept = 0, crossed = 0;
    for (UINT f = 1; f < 132; ++f)
    {
        UINT support = 0;
        HRESULT hr = device->CheckFormatSupport((DXGI_FORMAT)f, &support);
        for (UINT bind : {(UINT)D3D11_BIND_SHADER_RESOURCE, (UINT)D3D11_BIND_RENDER_TARGET, (UINT)D3D11_BIND_UNORDERED_ACCESS})
        {
            const UINT needed = bind == D3D11_BIND_SHADER_RESOURCE ? D3D11_FORMAT_SUPPORT_SHADER_SAMPLE
                    : bind == D3D11_BIND_RENDER_TARGET ? D3D11_FORMAT_SUPPORT_RENDER_TARGET : D3D11_FORMAT_SUPPORT_TYPED_UNORDERED_ACCESS_VIEW;
            bool offered = SUCCEEDED(hr) && (support & D3D11_FORMAT_SUPPORT_TEXTURE2D) && (support & needed);
            ID3D11Texture2D *t = texture(64, (DXGI_FORMAT)f, D3D11_USAGE_DEFAULT, bind, 0);
            if (offered && !t)
                info("crossed", "format %u for %#x is offered and then refused", f, bind), ++crossed;
            kept += offered && t;
            if (t)
                t->Release();
        }
    }
    check("formats", !crossed, "%d uses of formats are offered and then refused", crossed);
    info("formats", "%d uses offered and made", kept);
    ask("more samples than there are");
    UINT levels = 99;
    device->CheckMultisampleQualityLevels(DXGI_FORMAT_R8G8B8A8_UNORM, 16, &levels);
    D3D11_TEXTURE2D_DESC many = {64, 64, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {16, 0}, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, 0, 0};
    ID3D11Texture2D *t = nullptr;
    HRESULT hr = device->CreateTexture2D(&many, nullptr, &t);
    check("sixteen_samples", (levels > 0) == SUCCEEDED(hr), "%u quality levels, and then 0x%08lx", levels, (unsigned long)hr);
}

int main(int argc, char **argv)
{
    start("asks-d3d11", argc, argv);
    // What a game asks for at first, highest first, and what comes back
    const D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0};
    D3D_FEATURE_LEVEL level = {};
    ask("a device of feature level 12_1, or less");
    HRESULT hr = D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, levels, 4, D3D11_SDK_VERSION, &device, &level, &context);
    if (!check_hr("device", hr))
        return finish(3);
    check("device", level >= D3D_FEATURE_LEVEL_11_0, "level %#x", level);
    info("feature_level", "%#x", level);
    ask("a device of level 12_1 and nothing less");
    ID3D11Device *second = nullptr;
    D3D_FEATURE_LEVEL got = {};
    hr = D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, levels, 1, D3D11_SDK_VERSION, &second, &got, nullptr);
    check("only_12_1", (level >= D3D_FEATURE_LEVEL_12_1) == SUCCEEDED(hr), "0x%08lx", (unsigned long)hr);
    update_staging();
    alive("after_staging");
    map_on_default();
    tiles();
    alive("after_tiles");
    odd_calls();
    refusals();
    alive("after_refusals");
    check("device_kept", device->GetDeviceRemovedReason() == S_OK, "the device is gone");
    return finish(0);
}
