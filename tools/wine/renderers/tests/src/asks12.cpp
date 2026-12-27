// D3D12: what a game may ask for and we do not have. The answer has to be a clean no, the same
// one that the feature query gave, and the device has to go on. A crash is the failure this
// looks for, so each request is announced before it is made.
#include "device12.h"

static void ask(const char *name) { info("asked", "%s", name); }

static bool says_no(const char *name, HRESULT hr) { return check(name, FAILED(hr), "0x%08lx where a refusal belongs", (unsigned long)hr); }

// The device still works: numbers go up, over and down.
static bool alive(const char *name)
{
    if (!check(name, device->GetDeviceRemovedReason() == S_OK, "the device is gone, 0x%08lx", (unsigned long)device->GetDeviceRemovedReason()))
        return false;
    UINT numbers[64];
    for (UINT i = 0; i < 64; ++i)
        numbers[i] = i * 5 + 3;
    ID3D12Resource *from = upload(numbers, sizeof numbers), *read = buffer(256, D3D12_HEAP_TYPE_READBACK);
    list->CopyBufferRegion(read, 0, from, 0, sizeof numbers);
    UINT *p = nullptr;
    if (!submit(name) || !check_hr(name, read->Map(0, nullptr, (void **)&p)))
        return false;
    return check(name, !memcmp(p, numbers, sizeof numbers), "a copy came out wrong");
}

// Asked before there is a device, as games do: later every call returns the one that exists.
static const D3D_FEATURE_LEVEL all[] = {D3D_FEATURE_LEVEL_12_2, D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0};
static HRESULT only[ARRAYSIZE(all)], made[ARRAYSIZE(all)];

static void probe_levels()
{
    for (UINT i = 0; i < ARRAYSIZE(all); ++i)
    {
        char name[40];
        snprintf(name, sizeof name, "a device of level %x", all[i]);
        ask(name);
        // Both ways to ask: with and without a place for the device
        only[i] = D3D12CreateDevice(nullptr, all[i], __uuidof(ID3D12Device), nullptr);
        ID3D12Device *d = nullptr;
        made[i] = D3D12CreateDevice(nullptr, all[i], IID_PPV_ARGS(&d));
        if (d)
            d->Release();
    }
}

static void levels()
{
    auto data = feature<D3D12_FEATURE_DATA_FEATURE_LEVELS>(D3D12_FEATURE_FEATURE_LEVELS, {ARRAYSIZE(all), all});
    check("feature_levels", data.MaxSupportedFeatureLevel >= D3D_FEATURE_LEVEL_11_0, "no answer");
    info("feature_level", "%#x", data.MaxSupportedFeatureLevel);
    for (UINT i = 0; i < ARRAYSIZE(all); ++i)
    {
        char name[40];
        snprintf(name, sizeof name, "device_%x", all[i]);
        bool offered = all[i] <= data.MaxSupportedFeatureLevel;
        check(name, offered == SUCCEEDED(only[i]) && offered == SUCCEEDED(made[i]), "%s, but D3D12CreateDevice gave 0x%08lx and 0x%08lx",
                offered ? "offered" : "not offered", (unsigned long)only[i], (unsigned long)made[i]);
    }
}

static void ray_tracing()
{
    auto o = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(D3D12_FEATURE_D3D12_OPTIONS5);
    info("ray_tracing", "tier %d", o.RaytracingTier);
    if (o.RaytracingTier)
        return skip("ray_tracing", "offered, so there is no refusal to test");
    ID3D12Device5 *five = nullptr;
    if (FAILED(device->QueryInterface(&five)))
        return skip("ray_tracing", "no ID3D12Device5, which is a refusal too");
    ask("the size of an acceleration structure");
    D3D12_RAYTRACING_GEOMETRY_DESC triangles = {};
    triangles.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
    triangles.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT;
    triangles.Triangles.VertexCount = 3;
    triangles.Triangles.VertexBuffer.StrideInBytes = 12;
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS inputs = {};
    inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
    inputs.NumDescs = 1, inputs.pGeometryDescs = &triangles;
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO size = {1, 1, 1};
    five->GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &size);
    info("prebuild_size", "%llu", (unsigned long long)size.ResultDataMaxSizeInBytes);
    ask("a ray tracing pipeline");
    D3D12_RAYTRACING_PIPELINE_CONFIG depth = {1};
    D3D12_STATE_SUBOBJECT part = {D3D12_STATE_SUBOBJECT_TYPE_RAYTRACING_PIPELINE_CONFIG, &depth};
    D3D12_STATE_OBJECT_DESC desc = {D3D12_STATE_OBJECT_TYPE_RAYTRACING_PIPELINE, 1, &part};
    ID3D12StateObject *object = nullptr;
    says_no("ray_pipeline", five->CreateStateObject(&desc, IID_PPV_ARGS(&object)));
}

template <D3D12_PIPELINE_STATE_SUBOBJECT_TYPE type, typename value>
struct alignas(void *) part
{
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE t = type;
    value v = {};
};

static void mesh_shaders()
{
    auto o = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(D3D12_FEATURE_D3D12_OPTIONS7);
    info("mesh_shaders", "tier %d", o.MeshShaderTier);
    if (o.MeshShaderTier)
        return skip("mesh_shaders", "offered, so there is no refusal to test");
    ID3D12Device2 *two = nullptr;
    if (FAILED(device->QueryInterface(&two)))
        return skip("mesh_shaders", "no ID3D12Device2, which is a refusal too");
    ask("a pipeline with a mesh shader");
    static const BYTE nonsense[64] = {'D', 'X', 'B', 'C'};
    struct
    {
        part<D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, D3D12_SHADER_BYTECODE> ms;
    } stream;
    stream.ms.v = {nonsense, sizeof nonsense};
    D3D12_PIPELINE_STATE_STREAM_DESC desc = {sizeof stream, &stream};
    ID3D12PipelineState *pso = nullptr;
    says_no("mesh_pipeline", two->CreatePipelineState(&desc, IID_PPV_ARGS(&pso)));
}

static void shaders(ID3D12RootSignature *root)
{
    static const BYTE nonsense[64] = {'D', 'X', 'B', 'C', 1, 2, 3};
    ask("pipelines of broken shaders");
    ID3D12PipelineState *pso = nullptr;
    D3D12_COMPUTE_PIPELINE_STATE_DESC compute = {root, {nonsense, sizeof nonsense}};
    says_no("broken_compute", device->CreateComputePipelineState(&compute, IID_PPV_ARGS(&pso)));
    D3D12_GRAPHICS_PIPELINE_STATE_DESC graphics = {};
    graphics.pRootSignature = root;
    graphics.VS = {nonsense, sizeof nonsense};
    graphics.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
    graphics.SampleDesc.Count = 1;
    says_no("broken_graphics", device->CreateGraphicsPipelineState(&graphics, IID_PPV_ARGS(&pso)));
    ask("a root signature of nonsense");
    ID3D12RootSignature *r = nullptr;
    says_no("broken_root", device->CreateRootSignature(0, nonsense, sizeof nonsense, IID_PPV_ARGS(&r)));
}

static void tiles()
{
    auto o = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS>(D3D12_FEATURE_D3D12_OPTIONS);
    info("tiled_resources", "tier %d", o.TiledResourcesTier);
    if (o.TiledResourcesTier)
        return skip("tiles", "offered, so there is no refusal to test");
    ask("a reserved texture");
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, 256, 256, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0},
            D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, D3D12_RESOURCE_FLAG_NONE};
    ID3D12Resource *r = nullptr;
    says_no("reserved_texture", device->CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, nullptr, IID_PPV_ARGS(&r)));
    ask("the calls for tiles, on resources without them");
    ID3D12Resource *plain = texture(256, 256, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
    ID3D12Resource *b = buffer(65536, D3D12_HEAP_TYPE_DEFAULT);
    D3D12_TILED_RESOURCE_COORDINATE at = {};
    D3D12_TILE_REGION_SIZE size = {1, FALSE, 0, 0, 0};
    UINT total = 9, count = 1;
    D3D12_SUBRESOURCE_TILING tiling = {};
    device->GetResourceTiling(plain, &total, nullptr, nullptr, &count, 0, &tiling);
    queue->UpdateTileMappings(plain, 1, &at, &size, nullptr, 0, nullptr, nullptr, nullptr, D3D12_TILE_MAPPING_FLAG_NONE);
    queue->CopyTileMappings(plain, &at, plain, &at, &size, D3D12_TILE_MAPPING_FLAG_NONE);
    list->CopyTiles(plain, &at, &size, b, 0, D3D12_TILE_COPY_FLAG_LINEAR_BUFFER_TO_SWIZZLED_TILED_RESOURCE);
    alive("tile_calls");
}

static void odd_calls()
{
    ask("a bundle");
    ID3D12CommandAllocator *a = nullptr;
    ID3D12GraphicsCommandList *bundle = nullptr;
    if (SUCCEEDED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_BUNDLE, IID_PPV_ARGS(&a)))
            && SUCCEEDED(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_BUNDLE, a, nullptr, IID_PPV_ARGS(&bundle))))
    {
        bundle->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        bundle->Close();
        list->ExecuteBundle(bundle);
    }
    alive("bundle");
    ask("predication");
    UINT64 one[32] = {1};
    ID3D12Resource *b = upload(one, sizeof one);
    list->SetPredication(b, 0, D3D12_PREDICATION_OP_EQUAL_ZERO);
    list->SetPredication(nullptr, 0, D3D12_PREDICATION_OP_EQUAL_ZERO);
    alive("predication");
    ID3D12GraphicsCommandList1 *more = nullptr;
    if (SUCCEEDED(list->QueryInterface(&more)))
    {
        ask("sample positions and depth bounds");
        D3D12_SAMPLE_POSITION middle = {0, 0};
        auto o = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS2>(D3D12_FEATURE_D3D12_OPTIONS2);
        info("sample_positions", "tier %d", o.ProgrammableSamplePositionsTier);
        more->SetSamplePositions(1, 1, &middle);
        more->SetSamplePositions(0, 0, nullptr);
        more->OMSetDepthBounds(0, 1);
        alive("sample_positions");
    }
    ask("a copy between two buffers as textures");
    ID3D12Resource *from = upload(one, sizeof one), *to = buffer(65536, D3D12_HEAP_TYPE_READBACK);
    D3D12_TEXTURE_COPY_LOCATION x = placed(to, DXGI_FORMAT_R32_UINT, 8, 1), y = placed(from, DXGI_FORMAT_R32_UINT, 8, 1);
    list->CopyTextureRegion(&x, 0, 0, 0, &y, nullptr);
    list->Close(); // may be refused, as the runtime of Microsoft does
    allocator->Reset(), list->Reset(allocator, nullptr);
    alive("buffer_to_buffer");
}

static void formats()
{
    ask("every format, for every use");
    int crossed = 0, kept = 0;
    for (UINT f = 1; f < 132; ++f)
    {
        auto s = feature<D3D12_FEATURE_DATA_FORMAT_SUPPORT>(D3D12_FEATURE_FORMAT_SUPPORT, {(DXGI_FORMAT)f});
        bool known = s.Support1 & D3D12_FORMAT_SUPPORT1_TEXTURE2D;
        struct { D3D12_FORMAT_SUPPORT1 needed; D3D12_RESOURCE_FLAGS flag; } uses[] = {
                {D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE, D3D12_RESOURCE_FLAG_NONE},
                {D3D12_FORMAT_SUPPORT1_RENDER_TARGET, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET},
                {D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL},
                {D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS}};
        for (auto &use : uses)
        {
            bool offered = known && (s.Support1 & use.needed);
            ID3D12Resource *t = texture(64, 64, (DXGI_FORMAT)f, use.flag, D3D12_RESOURCE_STATE_COMMON);
            if (offered && !t)
                info("crossed", "format %u with flag %#x is offered and then refused", f, use.flag), ++crossed;
            kept += offered && t;
            if (t)
                t->Release();
        }
    }
    check("formats", !crossed, "%d uses of formats are offered and then refused", crossed);
    info("formats", "%d uses offered and made", kept);
}

int main(int argc, char **argv)
{
    start("asks-d3d12", argc, argv);
    probe_levels();
    if (!check_hr("create", D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device))))
        return finish(3);
    D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    if (!check_hr("queue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)))
            || !check_hr("allocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)))
            || !check_hr("list", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list)))
            || !check_hr("fence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence))))
        return finish(1);
    levels();
    ray_tracing();
    mesh_shaders();
    if (ID3D12RootSignature *root = root_signature("root", {}))
        shaders(root);
    alive("after_pipelines");
    tiles();
    odd_calls();
    formats();
    alive("after_all");
    return finish(0);
}
