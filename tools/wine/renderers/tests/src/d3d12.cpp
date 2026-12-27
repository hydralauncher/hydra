// D3D12: compute and graphics with DXIL, as games ship it, and with DXBC.
#include "device12.h"
#include <cmath>
#include "../shaders/bytecode.h"

static void compute(const char *name, D3D12_SHADER_BYTECODE cs, ID3D12RootSignature *root)
{
    D3D12_COMPUTE_PIPELINE_STATE_DESC desc = {root, cs};
    ID3D12PipelineState *pso = nullptr;
    if (!check_hr(name, device->CreateComputePipelineState(&desc, IID_PPV_ARGS(&pso))))
        return;
    UINT data[compute_count];
    for (UINT i = 0; i < compute_count; ++i)
        data[i] = compute_input(i);
    const D3D12_RESOURCE_FLAGS uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    ID3D12Resource *input = upload(data, sizeof data), *output = buffer(sizeof data, D3D12_HEAP_TYPE_DEFAULT, uav),
            *counter = buffer(256, D3D12_HEAP_TYPE_DEFAULT, uav), *read = buffer(65536, D3D12_HEAP_TYPE_READBACK),
            *image = texture(8, compute_count / 8, DXGI_FORMAT_R32_UINT, uav, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            *image_read = buffer(65536, D3D12_HEAP_TYPE_READBACK);
    // New committed memory is zero, which the counter relies on.
    D3D12_SHADER_RESOURCE_VIEW_DESC srv = {DXGI_FORMAT_UNKNOWN, D3D12_SRV_DIMENSION_BUFFER, D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING};
    srv.Buffer = {0, compute_count, 4, D3D12_BUFFER_SRV_FLAG_NONE};
    device->CreateShaderResourceView(input, &srv, cpu_view(0));
    D3D12_UNORDERED_ACCESS_VIEW_DESC view = {DXGI_FORMAT_UNKNOWN, D3D12_UAV_DIMENSION_BUFFER};
    view.Buffer = {0, compute_count, 4, 0, D3D12_BUFFER_UAV_FLAG_NONE};
    device->CreateUnorderedAccessView(output, nullptr, &view, cpu_view(1));
    view.Buffer.NumElements = 4;
    device->CreateUnorderedAccessView(counter, nullptr, &view, cpu_view(2));
    view = {DXGI_FORMAT_R32_UINT, D3D12_UAV_DIMENSION_TEXTURE2D};
    device->CreateUnorderedAccessView(image, nullptr, &view, cpu_view(3));

    list->SetDescriptorHeaps(1, &views);
    list->SetComputeRootSignature(root);
    list->SetComputeRootDescriptorTable(0, views->GetGPUDescriptorHandleForHeapStart());
    list->SetPipelineState(pso);
    list->Dispatch(compute_count / 64, 1, 1);
    barrier(output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    barrier(counter, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    barrier(image, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyBufferRegion(read, 0, output, 0, sizeof data);
    list->CopyBufferRegion(read, sizeof data, counter, 0, 16);
    D3D12_TEXTURE_COPY_LOCATION to = placed(image_read, DXGI_FORMAT_R32_UINT, 8, compute_count / 8), from = {image, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    UINT *a = nullptr;
    BYTE *b = nullptr;
    if (submit(name) && check_hr(name, read->Map(0, nullptr, (void **)&a)) && check_hr(name, image_read->Map(0, nullptr, (void **)&b)))
        check_compute(name, a, a + compute_count, b, 256);
}

static void wave(ID3D12RootSignature *root)
{
    D3D12_COMPUTE_PIPELINE_STATE_DESC desc = {root, {cs_6_0_wave, sizeof cs_6_0_wave}};
    ID3D12PipelineState *pso = nullptr;
    if (!check_hr("wave_ops", device->CreateComputePipelineState(&desc, IID_PPV_ARGS(&pso))))
        return;
    ID3D12Resource *output = buffer(256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            *read = buffer(256, D3D12_HEAP_TYPE_READBACK);
    D3D12_UNORDERED_ACCESS_VIEW_DESC view = {DXGI_FORMAT_UNKNOWN, D3D12_UAV_DIMENSION_BUFFER};
    view.Buffer = {0, 4, 4, 0, D3D12_BUFFER_UAV_FLAG_NONE};
    for (UINT i = 1; i < 3; ++i)
        device->CreateUnorderedAccessView(output, nullptr, &view, cpu_view(i));
    list->SetDescriptorHeaps(1, &views);
    list->SetComputeRootSignature(root);
    list->SetComputeRootDescriptorTable(0, views->GetGPUDescriptorHandleForHeapStart());
    list->SetPipelineState(pso);
    list->Dispatch(1, 1, 1);
    barrier(output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyBufferRegion(read, 0, output, 0, 16);
    UINT *p = nullptr;
    if (submit("wave_ops") && check_hr("wave_ops", read->Map(0, nullptr, (void **)&p)))
    {
        info("wave_size", "%u", p[3]);
        check("wave_ops", p[0] == 64 && p[1] == 2016, "lanes %u, not 64; sum %u, not 2016", p[0], p[1]);
        check("int64", p[2] == 2080, "sum %u, not 2080", p[2]);
    }
}

struct vertex
{
    float x, y;
    float color[4];
    float u, v;
};
struct constants
{
    float tint[4];
    float offset[2];
    float depth, pad;
};

static ID3D12Resource *target, *target_read, *depth;
static D3D12_CPU_DESCRIPTOR_HANDLE rtv, dsv;

static void begin(ID3D12RootSignature *root, ID3D12PipelineState *pso, float z = 0.5f, float alpha = 1)
{
    const float clear[4] = {0, 0, 0.2f, 1};
    constants c = {{1, 1, 1, alpha}, {0, 0}, z, 0};
    D3D12_VIEWPORT viewport = {0, 0, target_size, target_size, 0, 1};
    D3D12_RECT scissor = {0, 0, target_size, target_size};
    list->OMSetRenderTargets(1, &rtv, FALSE, &dsv);
    list->ClearRenderTargetView(rtv, clear, 0, nullptr);
    list->ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
    list->RSSetViewports(1, &viewport);
    list->RSSetScissorRects(1, &scissor);
    list->SetGraphicsRootSignature(root);
    list->SetDescriptorHeaps(1, &views);
    list->SetGraphicsRoot32BitConstants(0, sizeof c / 4, &c, 0);
    list->SetGraphicsRootDescriptorTable(1, views->GetGPUDescriptorHandleForHeapStart());
    if (pso)
        list->SetPipelineState(pso);
}

template <typename expect_fn>
static void end(const char *name, int tolerance, expect_fn expect)
{
    barrier(target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE);
    D3D12_TEXTURE_COPY_LOCATION to = placed(target_read, DXGI_FORMAT_R8G8B8A8_UNORM, target_size, target_size),
            from = {target, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    barrier(target, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
    BYTE *p = nullptr;
    if (!submit(name) || !check_hr(name, target_read->Map(0, nullptr, (void **)&p)))
        return;
    check_picture(name, p, 256, tolerance, expect);
    target_read->Unmap(0, nullptr);
}

static void graphics()
{
    D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0};
    D3D12_ROOT_PARAMETER params[2] = {};
    params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
    params[0].Constants = {0, 0, sizeof(constants) / 4};
    params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
    params[1].DescriptorTable = {1, &range};
    D3D12_STATIC_SAMPLER_DESC sampler = {D3D12_FILTER_MIN_MAG_MIP_POINT, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            D3D12_TEXTURE_ADDRESS_MODE_CLAMP, 0, 1, D3D12_COMPARISON_FUNC_NEVER, D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK, 0, D3D12_FLOAT32_MAX};
    ID3D12RootSignature *root = root_signature("graphics_root_signature",
            {2, params, 1, &sampler, D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT});
    if (!root)
        return;

    const D3D12_CLEAR_VALUE clear = {DXGI_FORMAT_R8G8B8A8_UNORM, {{0, 0, 0.2f, 1}}};
    D3D12_CLEAR_VALUE clear_depth = {DXGI_FORMAT_D32_FLOAT};
    clear_depth.DepthStencil = {1, 0};
    target = texture(target_size, target_size, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RENDER_TARGET, &clear);
    depth = texture(target_size, target_size, DXGI_FORMAT_D32_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE, &clear_depth);
    target_read = buffer(256 * target_size, D3D12_HEAP_TYPE_READBACK);
    if (!check("target", target && depth && target_read, "no target, depth buffer or readback buffer"))
        return;
    ID3D12DescriptorHeap *rtvs = nullptr, *dsvs = nullptr;
    D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1};
    device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&rtvs));
    heap.Type = D3D12_DESCRIPTOR_HEAP_TYPE_DSV;
    device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&dsvs));
    rtv = rtvs->GetCPUDescriptorHandleForHeapStart();
    dsv = dsvs->GetCPUDescriptorHandleForHeapStart();
    device->CreateRenderTargetView(target, nullptr, rtv);
    device->CreateDepthStencilView(depth, nullptr, dsv);

    // The texture, through an upload buffer with rows of 256 bytes.
    BYTE rows[512] = {};
    memcpy(rows, texels[0], 8);
    memcpy(rows + 256, texels[2], 8);
    ID3D12Resource *staging = upload(rows, sizeof rows), *tex = texture(2, 2, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
    D3D12_TEXTURE_COPY_LOCATION to = {tex, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX}, from = placed(staging, DXGI_FORMAT_R8G8B8A8_UNORM, 2, 2);
    list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    barrier(tex, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
    if (!submit("texture_upload"))
        return;
    device->CreateShaderResourceView(tex, nullptr, cpu_view(0));

    const vertex vertices[] = {
            {-1, 1, {1, 0, 0, 1}, 0, 0}, {1, 1, {0, 1, 0, 1}, 1, 0}, {-1, -1, {0, 0, 1, 1}, 0, 1}, // the triangle
            {-1, 1, {1, 0, 0, 1}, 0, 0}, {1, 1, {1, 0, 0, 1}, 1, 0}, {-1, -1, {1, 0, 0, 1}, 0, 1}, {1, -1, {1, 0, 0, 1}, 1, 1}, // a red quad
            {-1, 1, {0, 1, 0, 1}, 0, 0}, {0, 1, {0, 1, 0, 1}, 1, 0}, {-1, -1, {0, 1, 0, 1}, 0, 1}, {0, -1, {0, 1, 0, 1}, 1, 1}, // the left half, green
            {0, 0, {1, 1, 0, 1}, 0, 0}, // a point
            {-1, 1, {0, 1, 0, 1}, 0, 0}, {1, 1, {0, 0, 1, 1}, 1, 0}, {-1, -1, {1, 0, 0, 1}, 0, 1}, // the triangle in other colours, for draws that do not start at 0
    };
    ID3D12Resource *vb = upload(vertices, sizeof vertices);
    D3D12_VERTEX_BUFFER_VIEW vbv = {vb->GetGPUVirtualAddress(), sizeof vertices, sizeof(vertex)};
    const D3D12_INPUT_ELEMENT_DESC elements[] = {{"POSITION", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 0, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0},
            {"COLOR", 0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0, 8, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0},
            {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT, 0, 24, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0}};
    D3D12_GRAPHICS_PIPELINE_STATE_DESC base = {};
    base.pRootSignature = root;
    base.VS = {vs_5_0_main, sizeof vs_5_0_main};
    base.PS = {ps_5_0_color, sizeof ps_5_0_color};
    base.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
    base.SampleMask = ~0u;
    base.RasterizerState = {D3D12_FILL_MODE_SOLID, D3D12_CULL_MODE_NONE};
    base.RasterizerState.DepthClipEnable = TRUE;
    base.DepthStencilState = {TRUE, D3D12_DEPTH_WRITE_MASK_ALL, D3D12_COMPARISON_FUNC_LESS};
    base.InputLayout = {elements, 3};
    base.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
    base.NumRenderTargets = 1;
    base.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
    base.DSVFormat = DXGI_FORMAT_D32_FLOAT;
    base.SampleDesc = {1, 0};
    auto pipeline = [](const char *name, const D3D12_GRAPHICS_PIPELINE_STATE_DESC &desc) {
        ID3D12PipelineState *pso = nullptr;
        check_hr(name, device->CreateGraphicsPipelineState(&desc, IID_PPV_ARGS(&pso)));
        return pso;
    };
    auto expect_triangle = [](int x, int y) { return triangle_pixel(x, y, 0.5); };
    auto expect_other_triangle = [](int x, int y) {
        rgba p = triangle_pixel(x, y, 0.5);
        return x + y + 1 >= target_size ? p : rgba{p.b, p.r, p.g, p.a};
    };
    auto draw = [&](D3D12_PRIMITIVE_TOPOLOGY topology, UINT count, UINT first) {
        list->IASetVertexBuffers(0, 1, &vbv);
        list->IASetPrimitiveTopology(topology);
        list->DrawInstanced(count, 1, first, 0);
    };

    auto draw_signature = [](const char *name) {
        D3D12_INDIRECT_ARGUMENT_DESC argument = {D3D12_INDIRECT_ARGUMENT_TYPE_DRAW};
        D3D12_COMMAND_SIGNATURE_DESC desc = {sizeof(D3D12_DRAW_ARGUMENTS), 1, &argument};
        ID3D12CommandSignature *signature = nullptr;
        check_hr(name, device->CreateCommandSignature(&desc, nullptr, IID_PPV_ARGS(&signature)));
        return signature;
    };
    auto draw_indirect = [&](ID3D12CommandSignature *signature, D3D12_PRIMITIVE_TOPOLOGY topology, D3D12_DRAW_ARGUMENTS arguments) {
        list->IASetVertexBuffers(0, 1, &vbv);
        list->IASetPrimitiveTopology(topology);
        list->ExecuteIndirect(signature, 1, upload(&arguments, sizeof arguments), 0, nullptr, 0);
    };

    begin(root, nullptr);
    end("clear", 0, [](int, int) { return background; });

    ID3D12PipelineState *color = pipeline("triangle_dxbc", base);
    if (color)
    {
        begin(root, color);
        draw(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, 3, 0);
        end("triangle_dxbc", 1, expect_triangle);

        begin(root, color, 0.25f);
        draw(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, 4, 7);
        const float z = 0.75f;
        list->SetGraphicsRoot32BitConstants(0, 1, &z, 6);
        draw(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, 4, 3);
        end("depth", 0, [](int x, int) { return x < 32 ? rgba{0, 255, 0, 255} : rgba{255, 0, 0, 255}; });

        // The triangle again, with its arguments read by the GPU.
        if (ID3D12CommandSignature *signature = draw_signature("execute_indirect"))
        {
            begin(root, color);
            draw_indirect(signature, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, {3, 1, 12, 0});
            end("execute_indirect", 1, expect_other_triangle);
        }
    }

    D3D12_GRAPHICS_PIPELINE_STATE_DESC desc = base;
    desc.VS = {vs_6_0_main, sizeof vs_6_0_main};
    desc.PS = {ps_6_0_texture, sizeof ps_6_0_texture};
    if (ID3D12PipelineState *pso = pipeline("texture_dxil", desc))
    {
        begin(root, pso);
        draw(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, 4, 3);
        end("texture_dxil", 0, texture_pixel);
    }

    desc = base;
    desc.BlendState.RenderTarget[0] = {TRUE, FALSE, D3D12_BLEND_SRC_ALPHA, D3D12_BLEND_INV_SRC_ALPHA, D3D12_BLEND_OP_ADD, D3D12_BLEND_ONE,
            D3D12_BLEND_ZERO, D3D12_BLEND_OP_ADD, D3D12_LOGIC_OP_NOOP, D3D12_COLOR_WRITE_ENABLE_ALL};
    if (ID3D12PipelineState *pso = pipeline("blend", desc))
    {
        begin(root, pso, 0.5f, 0.5f);
        draw(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, 4, 3);
        end("blend", 1, [](int, int) { return rgba{128, 0, 26, 128}; });
    }

    desc = base;
    desc.GS = {gs_5_0_main, sizeof gs_5_0_main};
    desc.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT;
    if (ID3D12PipelineState *pso = pipeline("geometry_shader", desc))
    {
        begin(root, pso);
        draw(D3D_PRIMITIVE_TOPOLOGY_POINTLIST, 1, 11);
        auto expect_square = [](int x, int y) {
            return x >= 16 && x < 48 && y >= 16 && y < 48 ? rgba{255, 255, 0, 255} : background;
        };
        end("geometry_shader", 0, expect_square);
        if (ID3D12CommandSignature *signature = draw_signature("geometry_indirect"))
        {
            begin(root, pso);
            draw_indirect(signature, D3D_PRIMITIVE_TOPOLOGY_POINTLIST, {1, 1, 11, 0});
            end("geometry_indirect", 0, expect_square);
        }
    }

    desc = base;
    desc.HS = {hs_5_0_main, sizeof hs_5_0_main};
    desc.DS = {ds_5_0_main, sizeof ds_5_0_main};
    desc.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_PATCH;
    if (ID3D12PipelineState *pso = pipeline("tessellation", desc))
    {
        begin(root, pso);
        draw(D3D_PRIMITIVE_TOPOLOGY_3_CONTROL_POINT_PATCHLIST, 3, 12);
        end("tessellation", 1, expect_other_triangle);
    }
}

// Texel (x, y) of the image is x + 10 y.
static void gather()
{
    const D3D12_DESCRIPTOR_RANGE ranges[] = {{D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0}, {D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1, 0, 0, 1}};
    D3D12_ROOT_PARAMETER param = {};
    param.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
    param.DescriptorTable = {2, ranges};
    const D3D12_STATIC_SAMPLER_DESC sampler = {D3D12_FILTER_MIN_MAG_MIP_POINT, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            D3D12_TEXTURE_ADDRESS_MODE_CLAMP, 0, 1, D3D12_COMPARISON_FUNC_NEVER, D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK, 0, D3D12_FLOAT32_MAX};
    ID3D12RootSignature *root = root_signature("gather", {1, &param, 1, &sampler});
    D3D12_COMPUTE_PIPELINE_STATE_DESC desc = {root, {cs_6_0_gather, sizeof cs_6_0_gather}};
    ID3D12PipelineState *pso = nullptr;
    if (!root || !check_hr("gather", device->CreateComputePipelineState(&desc, IID_PPV_ARGS(&pso))))
        return;
    float texels[4][64] = {};
    for (int y = 0; y < 4; ++y)
        for (int x = 0; x < 4; ++x)
            texels[y][x] = x + 10 * y;
    ID3D12Resource *data = upload(texels, sizeof texels), *output = buffer(256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            *read = buffer(256, D3D12_HEAP_TYPE_READBACK), *image = texture(4, 4, DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
    D3D12_TEXTURE_COPY_LOCATION from = placed(data, DXGI_FORMAT_R32_FLOAT, 4, 4), to = {image, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    barrier(image, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    device->CreateShaderResourceView(image, nullptr, cpu_view(0));
    D3D12_UNORDERED_ACCESS_VIEW_DESC view = {DXGI_FORMAT_UNKNOWN, D3D12_UAV_DIMENSION_BUFFER};
    view.Buffer = {0, 2, 16, 0, D3D12_BUFFER_UAV_FLAG_NONE};
    device->CreateUnorderedAccessView(output, nullptr, &view, cpu_view(1));
    list->SetDescriptorHeaps(1, &views);
    list->SetComputeRootSignature(root);
    list->SetComputeRootDescriptorTable(0, views->GetGPUDescriptorHandleForHeapStart());
    list->SetPipelineState(pso);
    list->Dispatch(1, 1, 1);
    barrier(output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyBufferRegion(read, 0, output, 0, 32);
    float *p = nullptr;
    if (submit("gather") && check_hr("gather", read->Map(0, nullptr, (void **)&p)))
    {
        check("gather", p[0] == 21 && p[1] == 22 && p[2] == 12 && p[3] == 11, "%g %g %g %g", p[0], p[1], p[2], p[3]);
        check("trigonometry", std::fabs(p[4] - 0.84147f) < 1e-3f && std::fabs(p[5] - 0.54030f) < 1e-3f && std::fabs(p[6] - 1.55741f) < 1e-3f, "sin %g, cos %g, tan %g of 1", p[4], p[5], p[6]);
    }
}

// What allocators and engines call besides drawing. D3D12 Memory Allocator, which is
// in Godot, takes CreateCommittedResource1 and CreateHeap1 wherever ID3D12Device4 is.
static void other_methods(ID3D12RootSignature *root)
{
    ID3D12Device4 *device4 = nullptr;
    ID3D12GraphicsCommandList1 *made = nullptr;
    if (!check_hr("device_4", device->QueryInterface(IID_PPV_ARGS(&device4))))
        return;

    const UINT words[4] = {0x11111111, 0x22222222, 0x33333333, 0x44444444};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, 65536, 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    ID3D12Resource *from = nullptr, *middle = nullptr, *to = nullptr;
    D3D12_HEAP_PROPERTIES properties = {D3D12_HEAP_TYPE_UPLOAD};
    bool all = check_hr("committed_1_upload", device4->CreateCommittedResource1(&properties, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, nullptr, nullptr, IID_PPV_ARGS(&from)));
    properties.Type = D3D12_HEAP_TYPE_READBACK;
    all &= check_hr("committed_1_readback", device4->CreateCommittedResource1(&properties, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, nullptr, IID_PPV_ARGS(&to)));
    ID3D12Heap *heap = nullptr;
    D3D12_HEAP_DESC heap_desc = {1 << 20, {D3D12_HEAP_TYPE_DEFAULT}, 0, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS};
    all &= check_hr("heap_1", device4->CreateHeap1(&heap_desc, nullptr, IID_PPV_ARGS(&heap)))
            && check_hr("heap_1_placed", device->CreatePlacedResource(heap, 65536, &desc, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&middle)));

    // Made closed, and without an allocator.
    if (check_hr("list_1", device4->CreateCommandList1(0, D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_LIST_FLAG_NONE, IID_PPV_ARGS(&made))))
    {
        ID3D12CommandAllocator *own = nullptr;
        check("list_1_closed", FAILED(made->Close()), "it could be closed");
        void *mapped = nullptr;
        if (all && check_hr("list_1", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&own)))
                && check_hr("list_1_reset", made->Reset(own, nullptr)) && check_hr("list_1", from->Map(0, nullptr, &mapped)))
        {
            memcpy(mapped, words, sizeof words);
            // None of these may do anything here.
            made->SetMarker(1, "marker", 7);
            made->SetPredication(nullptr, 0, D3D12_PREDICATION_OP_EQUAL_ZERO);
            const D3D12_STREAM_OUTPUT_BUFFER_VIEW nowhere = {};
            made->SOSetTargets(0, 1, &nowhere);
            made->SetViewInstanceMask(1);
            made->CopyBufferRegion(middle, 0, from, 0, sizeof words);
            D3D12_RESOURCE_BARRIER b = {};
            b.Transition = {middle, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE};
            made->ResourceBarrier(1, &b);
            made->CopyBufferRegion(to, 0, middle, 0, sizeof words);
            check_hr("list_1", made->Close());
            ID3D12CommandList *lists[] = {made};
            queue->ExecuteCommandLists(1, lists);
            UINT *p = nullptr;
            if (submit("list_1") && check_hr("list_1", to->Map(0, nullptr, (void **)&p)))
                check("copied_through_heap_1", !memcmp(p, words, sizeof words), "%08x %08x %08x %08x", p[0], p[1], p[2], p[3]);
        }
    }

    ID3D12Pageable *objects[] = {heap};
    const D3D12_RESIDENCY_PRIORITY priority = D3D12_RESIDENCY_PRIORITY_HIGH;
    ID3D12Fence *resident = nullptr;
    HANDLE event = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    if (heap && check_hr("residency", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&resident))))
    {
        check_hr("residency_priority", device4->SetResidencyPriority(1, objects, &priority));
        check_hr("evict", device->Evict(1, objects));
        check_hr("enqueue_make_resident", device4->EnqueueMakeResident(D3D12_RESIDENCY_FLAG_NONE, 1, objects, resident, 7));
        resident->SetEventOnCompletion(7, event);
        check("resident", WaitForSingleObject(event, 5000) == WAIT_OBJECT_0, "the fence is at %llu", (unsigned long long)resident->GetCompletedValue());
    }

    D3D12_COMPUTE_PIPELINE_STATE_DESC pipeline = {root, {cs_5_0_main, sizeof cs_5_0_main}};
    ID3D12PipelineState *pso = nullptr, *again = nullptr;
    ID3DBlob *blob = nullptr;
    if (check_hr("cached_blob", device->CreateComputePipelineState(&pipeline, IID_PPV_ARGS(&pso)))
            && check_hr("cached_blob", pso->GetCachedBlob(&blob)) && check("cached_blob", blob && blob->GetBufferSize(), "it is empty"))
    {
        pipeline.CachedPSO = {blob->GetBufferPointer(), blob->GetBufferSize()};
        check_hr("cached_blob_used", device->CreateComputePipelineState(&pipeline, IID_PPV_ARGS(&again)));
    }

    // As CD3DX12_PIPELINE_STATE_STREAM has it, with a place for each stage. Godot makes
    // its compute pipelines this way.
    struct alignas(void *) stage { D3D12_PIPELINE_STATE_SUBOBJECT_TYPE type; D3D12_SHADER_BYTECODE code; };
    struct
    {
        struct alignas(void *) { D3D12_PIPELINE_STATE_SUBOBJECT_TYPE type; ID3D12RootSignature *root; } signature;
        stage vs, cs;
    } stream = {{D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root}, {D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS, {}},
            {D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_CS, {cs_5_0_main, sizeof cs_5_0_main}}};
    D3D12_PIPELINE_STATE_STREAM_DESC stream_desc = {sizeof stream, &stream};
    ID3D12PipelineState *streamed = nullptr;
    HRESULT made_stream = device4->CreatePipelineState(&stream_desc, IID_PPV_ARGS(&streamed));
    check("compute_stream_with_empty_vs", SUCCEEDED(made_stream) && streamed, "HRESULT 0x%08lx", (unsigned long)made_stream);

    // Where the size is wrong, the answer has to be E_INVALIDARG. For a feature that is
    // unknown too, but vkd3d-proton says E_NOTIMPL.
    D3D12_FEATURE_DATA_D3D12_OPTIONS5 options5;
    D3D12_FEATURE_DATA_D3D12_OPTIONS6 options6;
    D3D12_FEATURE_DATA_D3D12_OPTIONS9 options9;
    D3D12_FEATURE_DATA_EXISTING_HEAPS heaps;
    check_hr("options_5", device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &options5, sizeof options5));
    check_hr("options_6", device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS6, &options6, sizeof options6));
    check_hr("options_9", device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS9, &options9, sizeof options9));
    check_hr("existing_heaps", device->CheckFeatureSupport(D3D12_FEATURE_EXISTING_HEAPS, &heaps, sizeof heaps));
    HRESULT hr = device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &options5, sizeof options5 - 4);
    check("options_5_size", hr == E_INVALIDARG, "HRESULT 0x%08lx", (unsigned long)hr);
    hr = device->CheckFeatureSupport((D3D12_FEATURE)9999, &options5, sizeof options5);
    check("feature_unknown", FAILED(hr), "HRESULT 0x%08lx", (unsigned long)hr);
}

// Atomic copies, and a whole multisampled texture resolved by ResolveSubresourceRegion.
static void copies()
{
    ID3D12GraphicsCommandList1 *list1 = nullptr;
    if (!check_hr("list_interface_1", list->QueryInterface(IID_PPV_ARGS(&list1))))
        return;
    const UINT words[4] = {0xaaaaaaaa, 0xbbbbbbbb, 0xcccccccc, 0xdddddddd};
    ID3D12Resource *from = upload(words, sizeof words), *read = buffer(65536, D3D12_HEAP_TYPE_READBACK), *zero = upload("\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", 16);
    list->CopyBufferRegion(read, 0, zero, 0, 16);
    UINT *p = nullptr;
    if (!submit("atomic_copy"))
        return;
    list1->AtomicCopyBufferUINT(read, 0, from, 4, 0, nullptr, nullptr);
    list1->AtomicCopyBufferUINT64(read, 8, from, 8, 0, nullptr, nullptr);
    if (submit("atomic_copy") && check_hr("atomic_copy", read->Map(0, nullptr, (void **)&p)))
        check("atomic_copy", p[0] == words[1] && !p[1] && p[2] == words[2] && p[3] == words[3], "%08x %08x %08x %08x", p[0], p[1], p[2], p[3]);

    D3D12_HEAP_PROPERTIES properties = {D3D12_HEAP_TYPE_DEFAULT};
    D3D12_RESOURCE_DESC desc = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, 64, 64, 1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, {4, 0},
            D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET};
    const D3D12_CLEAR_VALUE clear = {DXGI_FORMAT_R8G8B8A8_UNORM, {{1, 0, 1, 1}}};
    ID3D12Resource *many = nullptr, *one = texture(64, 64, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_DEST);
    ID3D12DescriptorHeap *targets = nullptr;
    D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1};
    if (!one || !check_hr("resolve_region", device->CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, &clear, IID_PPV_ARGS(&many)))
            || !check_hr("resolve_region", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&targets))))
        return;
    D3D12_CPU_DESCRIPTOR_HANDLE view = targets->GetCPUDescriptorHandleForHeapStart();
    device->CreateRenderTargetView(many, nullptr, view);
    list->ClearRenderTargetView(view, clear.Color, 0, nullptr);
    barrier(many, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_SOURCE);
    D3D12_RECT whole = {0, 0, 64, 64};
    list1->ResolveSubresourceRegion(one, 0, 0, 0, many, 0, &whole, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOLVE_MODE_AVERAGE);
    barrier(one, D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
    D3D12_TEXTURE_COPY_LOCATION to = placed(read, DXGI_FORMAT_R8G8B8A8_UNORM, 64, 64), source = {one, D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
    list->CopyTextureRegion(&to, 0, 0, 0, &source, nullptr);
    if (submit("resolve_region") && check_hr("resolve_region", read->Map(0, nullptr, (void **)&p)))
        check("resolve_region", p[0] == 0xffff00ff && p[63 * 64 + 63] == 0xffff00ff, "%08x and %08x", p[0], p[63 * 64 + 63]);
}

int main(int argc, char **argv)
{
    start("d3d12", argc, argv);
    IDXGIFactory4 *factory = nullptr;
    IDXGIAdapter1 *adapter = nullptr;
    if (!check_hr("create", CreateDXGIFactory2(0, IID_PPV_ARGS(&factory))) || !check_hr("create", factory->EnumAdapters1(0, &adapter)))
        return finish(3);
    DXGI_ADAPTER_DESC1 id = {};
    adapter->GetDesc1(&id);
    info("adapter", "%ls (%04x:%04x, %llu MB)", id.Description, id.VendorId, id.DeviceId,
            (unsigned long long)id.DedicatedVideoMemory >> 20);
    HRESULT hr = D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device));
    if (FAILED(hr))
    {
        check_hr("create", hr);
        return finish(3);
    }
    check("create", true);

    const D3D_FEATURE_LEVEL wanted[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_2};
    D3D_FEATURE_LEVEL level = feature<D3D12_FEATURE_DATA_FEATURE_LEVELS>(D3D12_FEATURE_FEATURE_LEVELS, {ARRAYSIZE(wanted), wanted}).MaxSupportedFeatureLevel;
    info("feature_level", "%d_%d", level >> 12, (level >> 8) & 15);
    // An implementation refuses a shader model that it does not know at all.
    D3D12_FEATURE_DATA_SHADER_MODEL model = {};
    for (int m = 0x69; m >= 0x60 && !model.HighestShaderModel; --m)
        model = feature<D3D12_FEATURE_DATA_SHADER_MODEL>(D3D12_FEATURE_SHADER_MODEL, {(D3D_SHADER_MODEL)m});
    info("shader_model", "%x_%x", model.HighestShaderModel >> 4, model.HighestShaderModel & 15);
    auto options = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS>(D3D12_FEATURE_D3D12_OPTIONS);
    auto options5 = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(D3D12_FEATURE_D3D12_OPTIONS5);
    auto options7 = feature<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(D3D12_FEATURE_D3D12_OPTIONS7);
    info("tiers", "binding %d, heap %d, tiled %d, raytracing %d, mesh %d", options.ResourceBindingTier, options.ResourceHeapTier,
            options.TiledResourcesTier, options5.RaytracingTier, options7.MeshShaderTier);
    // Until DXMT keeps the order: a game that trusts it would draw wrong pictures.
    info("ordered_views", "%d", options.ROVsSupported);
    check("feature_level_12_0", level >= D3D_FEATURE_LEVEL_12_0, "%#x", level);

    D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    D3D12_DESCRIPTOR_HEAP_DESC heap = {D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE};
    if (!check_hr("queue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)))
            || !check_hr("allocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)))
            || !check_hr("list", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list)))
            || !check_hr("fence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence)))
            || !check_hr("descriptors", device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&views))))
        return finish(1);
    view_size = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);

    D3D12_DESCRIPTOR_RANGE ranges[] = {{D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0}, {D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 3, 0, 0, 1}};
    D3D12_ROOT_PARAMETER param = {};
    param.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
    param.DescriptorTable = {2, ranges};
    if (ID3D12RootSignature *root = root_signature("compute_root_signature", {1, &param}))
    {
        compute("compute_dxbc", {cs_5_0_main, sizeof cs_5_0_main}, root);
        compute("compute_dxil", {cs_6_0_main, sizeof cs_6_0_main}, root);
        if (feature<D3D12_FEATURE_DATA_D3D12_OPTIONS1>(D3D12_FEATURE_D3D12_OPTIONS1).WaveOps)
            wave(root);
        else
            skip("wave_ops", "the device does not offer them");
        gather();
        other_methods(root);
        copies();
    }
    graphics();
    return finish(0);
}
