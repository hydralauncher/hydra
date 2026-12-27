// D3D12: rays, mesh shaders and tiled resources. What the device says it has must work;
// what it does not offer is skipped.
#include "device12.h"
#include "../shaders/modern.h"

enum { side = 16 };

// t0 and u0 in the root, where t0 may be a table for a texture.
static ID3D12RootSignature *two_views(const char *name, bool table)
{
    const D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0};
    D3D12_ROOT_PARAMETER params[2] = {};
    params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
    if (table)
    {
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[0].DescriptorTable = {1, &range};
    }
    params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
    return root_signature(name, {2, params});
}

static void order(ID3D12Resource *r)
{
    D3D12_RESOURCE_BARRIER b = {};
    b.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
    b.UAV.pResource = r;
    list->ResourceBarrier(1, &b);
}

// Copies the output, runs everything, and gives the values.
static const UINT *results(const char *name, ID3D12Resource *output, UINT size)
{
    ID3D12Resource *read = buffer(size, D3D12_HEAP_TYPE_READBACK);
    barrier(output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyBufferRegion(read, 0, output, 0, size);
    UINT *p = nullptr;
    return submit(name) && check_hr(name, read->Map(0, nullptr, (void **)&p)) ? p : nullptr;
}

// ----------------------------------------------------------------- rays

static ID3D12Resource *acceleration(ID3D12Device5 *device5, ID3D12GraphicsCommandList4 *list4, const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS &inputs)
{
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO sizes = {};
    device5->GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &sizes);
    if (!check("acceleration_size", sizes.ResultDataMaxSizeInBytes != 0, "it is 0"))
        return nullptr;
    const D3D12_HEAP_PROPERTIES heap = {D3D12_HEAP_TYPE_DEFAULT};
    const D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, (sizes.ResultDataMaxSizeInBytes + 255) & ~255ull, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0},
            D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS};
    ID3D12Resource *result = nullptr, *scratch = buffer((sizes.ScratchDataSizeInBytes + 255) & ~255ull, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    if (!check_hr("acceleration", device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE,
                nullptr, IID_PPV_ARGS(&result))) || !scratch)
        return nullptr;
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC build = {};
    build.DestAccelerationStructureData = result->GetGPUVirtualAddress();
    build.Inputs = inputs;
    build.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();
    list4->BuildRaytracingAccelerationStructure(&build, 0, nullptr);
    order(result);
    return result;
}

static void check_rays(const char *name, const UINT *got)
{
    if (!got)
        return;
    int wrong = 0, first = -1;
    for (int i = 0; i < side * side; ++i)
    {
        const int x = i % side, y = i / side;
        // On the diagonal either is right.
        const UINT hit = 7u << 16 | 2 << 8 | (UINT)x;
        const bool right = x + y + 1 < side ? got[i] == hit : x + y + 1 > side ? got[i] == ~0u : got[i] == hit || got[i] == ~0u;
        if (!right && !wrong++)
            first = i;
    }
    check(name, !wrong, "%d of %d are wrong; the first, %d, is %08x", wrong, side * side, first, first < 0 ? 0 : got[first]);
}

static void rays(D3D12_RAYTRACING_TIER tier)
{
    ID3D12Device5 *device5 = nullptr;
    ID3D12GraphicsCommandList4 *list4 = nullptr;
    if (!check_hr("rays", device->QueryInterface(IID_PPV_ARGS(&device5))) || !check_hr("rays", list->QueryInterface(IID_PPV_ARGS(&list4))))
        return;
    // One triangle at z = 1, which its instance, number 7, moves to 2.
    const float corners[] = {0, 0, 1, 1, 0, 1, 0, 1, 1};
    ID3D12Resource *vertices = upload(corners, sizeof corners);
    D3D12_RAYTRACING_GEOMETRY_DESC geometry = {};
    geometry.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
    geometry.Flags = D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
    geometry.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT;
    geometry.Triangles.VertexCount = 3;
    geometry.Triangles.VertexBuffer = {vertices->GetGPUVirtualAddress(), 12};
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS inputs = {};
    inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
    inputs.NumDescs = 1;
    inputs.pGeometryDescs = &geometry;
    ID3D12Resource *bottom = acceleration(device5, list4, inputs);
    if (!bottom)
        return;
    D3D12_RAYTRACING_INSTANCE_DESC instance = {};
    instance.Transform[0][0] = instance.Transform[1][1] = instance.Transform[2][2] = instance.Transform[2][3] = 1;
    instance.InstanceID = 7;
    instance.InstanceMask = 0xff;
    instance.AccelerationStructure = bottom->GetGPUVirtualAddress();
    ID3D12Resource *instances = upload(&instance, sizeof instance);
    inputs = {};
    inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
    inputs.NumDescs = 1;
    inputs.InstanceDescs = instances->GetGPUVirtualAddress();
    ID3D12Resource *top = acceleration(device5, list4, inputs);
    ID3D12RootSignature *root = two_views("rays_root", false);
    if (!top || !submit("acceleration") || !root)
        return;
    check("acceleration", true);
    const UINT size = side * side * 4;
    const D3D12_RESOURCE_FLAGS uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;

    if (tier < D3D12_RAYTRACING_TIER_1_1)
        skip("ray_query", "the device does not offer it");
    else
    {
        const D3D12_COMPUTE_PIPELINE_STATE_DESC desc = {root, {cs_6_5_query, sizeof cs_6_5_query}};
        ID3D12PipelineState *pso = nullptr;
        if (check_hr("ray_query", device->CreateComputePipelineState(&desc, IID_PPV_ARGS(&pso))))
        {
            ID3D12Resource *output = buffer(size, D3D12_HEAP_TYPE_DEFAULT, uav);
            list->SetComputeRootSignature(root);
            list->SetPipelineState(pso);
            list->SetComputeRootShaderResourceView(0, top->GetGPUVirtualAddress());
            list->SetComputeRootUnorderedAccessView(1, output->GetGPUVirtualAddress());
            list->Dispatch(side / 8, side / 8, 1);
            check_rays("ray_query", results("ray_query", output, size));
        }
    }

    const D3D12_DXIL_LIBRARY_DESC library = {{lib_6_3_rays, sizeof lib_6_3_rays}, 0, nullptr};
    const D3D12_HIT_GROUP_DESC group = {L"hits", D3D12_HIT_GROUP_TYPE_TRIANGLES, nullptr, L"ray_hit", nullptr};
    const D3D12_RAYTRACING_SHADER_CONFIG shader = {4, 8};
    const D3D12_RAYTRACING_PIPELINE_CONFIG config = {1};
    const D3D12_GLOBAL_ROOT_SIGNATURE global = {root};
    const D3D12_STATE_SUBOBJECT parts[] = {{D3D12_STATE_SUBOBJECT_TYPE_DXIL_LIBRARY, &library}, {D3D12_STATE_SUBOBJECT_TYPE_HIT_GROUP, &group},
            {D3D12_STATE_SUBOBJECT_TYPE_RAYTRACING_SHADER_CONFIG, &shader}, {D3D12_STATE_SUBOBJECT_TYPE_RAYTRACING_PIPELINE_CONFIG, &config},
            {D3D12_STATE_SUBOBJECT_TYPE_GLOBAL_ROOT_SIGNATURE, &global}};
    const D3D12_STATE_OBJECT_DESC desc = {D3D12_STATE_OBJECT_TYPE_RAYTRACING_PIPELINE, ARRAYSIZE(parts), parts};
    ID3D12StateObject *state = nullptr;
    ID3D12StateObjectProperties *names = nullptr;
    if (!check_hr("ray_pipeline", device5->CreateStateObject(&desc, IID_PPV_ARGS(&state))) || !check_hr("ray_pipeline", state->QueryInterface(IID_PPV_ARGS(&names))))
        return;
    BYTE table[3 * 64] = {};
    const wchar_t *const exports[] = {L"ray_start", L"ray_miss", L"hits"};
    for (int i = 0; i < 3; ++i)
    {
        const void *id = names->GetShaderIdentifier(exports[i]);
        if (!check("shader_identifier", id != nullptr, "%ls has none", exports[i]))
            return;
        memcpy(table + i * 64, id, D3D12_SHADER_IDENTIFIER_SIZE_IN_BYTES);
    }
    ID3D12Resource *records = upload(table, sizeof table), *output = buffer(size, D3D12_HEAP_TYPE_DEFAULT, uav);
    const D3D12_GPU_VIRTUAL_ADDRESS at = records->GetGPUVirtualAddress();
    D3D12_DISPATCH_RAYS_DESC dispatch = {};
    dispatch.RayGenerationShaderRecord = {at, 32};
    dispatch.MissShaderTable = {at + 64, 32, 32};
    dispatch.HitGroupTable = {at + 128, 32, 32};
    dispatch.Width = dispatch.Height = side;
    dispatch.Depth = 1;
    list->SetComputeRootSignature(root);
    list4->SetPipelineState1(state);
    list->SetComputeRootShaderResourceView(0, top->GetGPUVirtualAddress());
    list->SetComputeRootUnorderedAccessView(1, output->GetGPUVirtualAddress());
    list4->DispatchRays(&dispatch);
    check_rays("ray_pipeline", results("ray_pipeline", output, size));
}

// --------------------------------------------------------- mesh shaders

template <D3D12_PIPELINE_STATE_SUBOBJECT_TYPE which, typename T>
struct alignas(void *) part
{
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE type = which;
    T value;
};

static void mesh(const char *name, D3D12_SHADER_BYTECODE as, D3D12_SHADER_BYTECODE ms, ID3D12RootSignature *root, ID3D12Resource *target, D3D12_CPU_DESCRIPTOR_HANDLE rtv)
{
    ID3D12Device2 *device2 = nullptr;
    ID3D12GraphicsCommandList6 *list6 = nullptr;
    if (!check_hr(name, device->QueryInterface(IID_PPV_ARGS(&device2))) || !check_hr(name, list->QueryInterface(IID_PPV_ARGS(&list6))))
        return;
    struct
    {
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, ID3D12RootSignature *> root;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_AS, D3D12_SHADER_BYTECODE> as;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, D3D12_SHADER_BYTECODE> ms;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, D3D12_SHADER_BYTECODE> ps;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, D3D12_RASTERIZER_DESC> raster;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, D3D12_DEPTH_STENCIL_DESC> depth;
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, D3D12_RT_FORMAT_ARRAY> formats;
    } stream = {};
    stream.root.value = root;
    stream.as.value = as;
    stream.ms.value = ms;
    stream.ps.value = {ps_6_0_mesh, sizeof ps_6_0_mesh};
    stream.raster.value = {D3D12_FILL_MODE_SOLID, D3D12_CULL_MODE_NONE};
    stream.raster.value.DepthClipEnable = TRUE;
    stream.formats.value = {{DXGI_FORMAT_R8G8B8A8_UNORM}, 1};
    const D3D12_PIPELINE_STATE_STREAM_DESC desc = {sizeof stream, &stream};
    ID3D12PipelineState *pso = nullptr;
    if (!check_hr(name, device2->CreatePipelineState(&desc, IID_PPV_ARGS(&pso))))
        return;
    const float clear[4] = {0, 0, 0.2f, 1};
    const D3D12_VIEWPORT viewport = {0, 0, target_size, target_size, 0, 1};
    const D3D12_RECT scissor = {0, 0, target_size, target_size};
    list->OMSetRenderTargets(1, &rtv, FALSE, nullptr);
    list->ClearRenderTargetView(rtv, clear, 0, nullptr);
    list->RSSetViewports(1, &viewport);
    list->RSSetScissorRects(1, &scissor);
    list->SetGraphicsRootSignature(root);
    list->SetPipelineState(pso);
    list6->DispatchMesh(1, 1, 1);
    ID3D12Resource *read = buffer(256 * target_size, D3D12_HEAP_TYPE_READBACK);
    barrier(target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
    const D3D12_TEXTURE_COPY_LOCATION to = placed(read, DXGI_FORMAT_R8G8B8A8_UNORM, target_size, target_size), from = {target, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    barrier(target, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
    BYTE *p = nullptr;
    if (submit(name) && check_hr(name, read->Map(0, nullptr, (void **)&p)))
        check_picture(name, p, 256, 1, [](int x, int y) { return triangle_pixel(x, y, 0.5); });
}

static void meshes()
{
    ID3D12RootSignature *root = root_signature("mesh_root", {});
    const D3D12_CLEAR_VALUE clear = {DXGI_FORMAT_R8G8B8A8_UNORM, {{0, 0, 0.2f, 1}}};
    ID3D12Resource *target = texture(target_size, target_size, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RENDER_TARGET, &clear);
    ID3D12DescriptorHeap *rtvs = nullptr;
    const D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1};
    if (!root || !target || !check_hr("mesh_target", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&rtvs))))
        return;
    const D3D12_CPU_DESCRIPTOR_HANDLE rtv = rtvs->GetCPUDescriptorHandleForHeapStart();
    device->CreateRenderTargetView(target, nullptr, rtv);
    mesh("mesh_shader", {}, {ms_6_5_main, sizeof ms_6_5_main}, root, target, rtv);
    mesh("amplification_shader", {as_6_5_main, sizeof as_6_5_main}, {ms_6_5_sent, sizeof ms_6_5_sent}, root, target, rtv);
}

// ------------------------------------------------------ tiled resources

static void read_tiles(const char *name, ID3D12RootSignature *root, ID3D12PipelineState *pso, const UINT (&want)[4], const bool (&mapped)[4], bool nulls)
{
    ID3D12Resource *output = buffer(256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    list->SetDescriptorHeaps(1, &views);
    list->SetComputeRootSignature(root);
    list->SetPipelineState(pso);
    list->SetComputeRootDescriptorTable(0, views->GetGPUDescriptorHandleForHeapStart());
    list->SetComputeRootUnorderedAccessView(1, output->GetGPUVirtualAddress());
    list->Dispatch(1, 1, 1);
    const UINT *got = results(name, output, 256);
    if (!got)
        return;
    bool values = true, statuses = true;
    for (int i = 0; i < 4; ++i)
    {
        values &= got[i] == want[i] || (!mapped[i] && !nulls);
        statuses &= !!got[i + 4] == mapped[i];
    }
    check(name, values, "%u %u %u %u, not %u %u %u %u", got[0], got[1], got[2], got[3], want[0], want[1], want[2], want[3]);
    char status[64];
    snprintf(status, sizeof status, "%s_status", name);
    if (nulls)
        check(status, statuses, "%u %u %u %u", got[4], got[5], got[6], got[7]);
}

static void tiled(D3D12_TILED_RESOURCES_TIER tier)
{
    const UINT size = 256; // two by two tiles
    const D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, size, size, 1, 1, DXGI_FORMAT_R32_UINT, {1, 0}, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE};
    ID3D12Resource *image = nullptr;
    if (!check_hr("reserved_texture", device->CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&image))))
        return;
    UINT count = 0, subresources = 1;
    D3D12_PACKED_MIP_INFO packed = {};
    D3D12_TILE_SHAPE shape = {};
    D3D12_SUBRESOURCE_TILING tiling = {};
    device->GetResourceTiling(image, &count, &packed, &shape, &subresources, 0, &tiling);
    if (!check("tiling", count == 4 && shape.WidthInTexels == 128 && shape.HeightInTexels == 128 && tiling.WidthInTiles == 2,
                "%u tiles of %ux%u, %u in a row", count, shape.WidthInTexels, shape.HeightInTexels, tiling.WidthInTiles))
        return;
    D3D12_HEAP_DESC heap_desc = {2 * 65536, {D3D12_HEAP_TYPE_DEFAULT}, 0, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES};
    ID3D12Heap *heap = nullptr;
    if (!check_hr("tile_heap", device->CreateHeap(&heap_desc, IID_PPV_ARGS(&heap))))
        return;
    // The first and the last tile get memory, the others none.
    auto map = [&](UINT x, UINT y, int tile) {
        const D3D12_TILED_RESOURCE_COORDINATE where = {x, y, 0, 0};
        const D3D12_TILE_REGION_SIZE region = {1};
        const D3D12_TILE_RANGE_FLAGS flags = tile < 0 ? D3D12_TILE_RANGE_FLAG_NULL : D3D12_TILE_RANGE_FLAG_NONE;
        const UINT offset = tile < 0 ? 0 : tile, tiles = 1;
        queue->UpdateTileMappings(image, 1, &where, &region, heap, 1, &flags, &offset, &tiles, D3D12_TILE_MAPPING_FLAG_NONE);
    };
    map(0, 0, 0), map(1, 0, -1), map(0, 1, -1), map(1, 1, 1);
    static UINT texels[size][size];
    for (UINT y = 0; y < size; ++y)
        for (UINT x = 0; x < size; ++x)
            texels[y][x] = 1 + x + y * 1000;
    ID3D12Resource *data = upload(texels, sizeof texels);
    D3D12_TEXTURE_COPY_LOCATION from = {data, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT}, to = {image, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    from.PlacedFootprint = {0, {DXGI_FORMAT_R32_UINT, size, size, 1, size * 4}};
    for (UINT i = 0; i < 2; ++i)
    {
        const D3D12_BOX box = {i * 128, i * 128, 0, i * 128 + 128, i * 128 + 128, 1};
        list->CopyTextureRegion(&to, i * 128, i * 128, 0, &from, &box);
    }
    barrier(image, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    device->CreateShaderResourceView(image, nullptr, cpu_view(0));
    ID3D12RootSignature *root = two_views("tiles_root", true);
    const D3D12_COMPUTE_PIPELINE_STATE_DESC pipeline = {root, {cs_6_0_tiles, sizeof cs_6_0_tiles}};
    ID3D12PipelineState *pso = nullptr;
    if (!root || !check_hr("tiles", device->CreateComputePipelineState(&pipeline, IID_PPV_ARGS(&pso))))
        return;
    const bool nulls = tier >= D3D12_TILED_RESOURCES_TIER_2;
    const UINT first = 1 + 5 + 9 * 1000, last = 1 + 133 + 137 * 1000;
    read_tiles("tiles", root, pso, {first, 0, 0, last}, {true, false, false, true}, nulls);
    // Other tiles for the same memory, as when a game streams its world.
    map(1, 0, 1), map(1, 1, -1);
    read_tiles("tiles_moved", root, pso, {first, last, 0, 0}, {true, true, false, false}, nulls);
}

int main(int argc, char **argv)
{
    start("d3d12-modern", argc, argv);
    IDXGIFactory1 *factory = nullptr;
    IDXGIAdapter1 *adapter = nullptr;
    if (!check_hr("factory", CreateDXGIFactory1(IID_PPV_ARGS(&factory))) || !check_hr("adapter", factory->EnumAdapters1(0, &adapter)))
        return finish(3);
    if (!check_hr("create", D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device))))
        return finish(3);
    const D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    const D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE};
    if (!check_hr("queue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)))
            || !check_hr("allocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)))
            || !check_hr("list", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list)))
            || !check_hr("fence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)))
            || !check_hr("descriptors", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&views))))
        return finish(1);
    view_size = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
    const auto rays_tier = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(D3D12_FEATURE_D3D12_OPTIONS5).RaytracingTier;
    const auto mesh_tier = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(D3D12_FEATURE_D3D12_OPTIONS7).MeshShaderTier;
    const auto tiled_tier = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS>(D3D12_FEATURE_D3D12_OPTIONS).TiledResourcesTier;
    info("tiers", "tiled %d, raytracing %d, mesh %d", tiled_tier, rays_tier, mesh_tier);
    // One feature by itself with --only, as a lost device would fail the others too.
    const char *only = option(argc, argv, "--only");
    auto wanted = [&](const char *name) { return !only || !strcmp(only, name); };
    if (wanted("tiled"))
        tiled_tier ? tiled(tiled_tier) : (void)skip("tiled_resources", "the device does not offer them");
    if (wanted("mesh"))
        mesh_tier ? meshes() : (void)skip("mesh_shaders", "the device does not offer them");
    if (wanted("rays"))
        rays_tier ? rays(rays_tier) : (void)skip("rays", "the device does not offer them");
    return finish(0);
}
