// D3D11: after two command buffers that ran out of time Metal ignores everything that comes on
// their queue, for good. A GPU hang by any program can lead there. Waits for a fence that nobody
// signals, which costs the queue its time and hangs nothing, and looks whether the device goes on.
#include "common.h"
#include <d3d11_4.h>
#include <d3dcompiler.h>

static ID3D11Device *device;
static ID3D11DeviceContext *context;
static ID3D11Buffer *buffer, *staging;
static ID3D11UnorderedAccessView *view;
static ID3D11ComputeShader *times3;

static bool works(UINT n)
{
    const UINT numbers[4] = {0, 0, 0, n};
    context->UpdateSubresource(buffer, 0, nullptr, numbers, 0, 0);
    context->CSSetUnorderedAccessViews(0, 1, &view, nullptr);
    context->CSSetShader(times3, nullptr, 0);
    context->Dispatch(1, 1, 1);
    context->CopyResource(staging, buffer);
    D3D11_MAPPED_SUBRESOURCE map;
    if (FAILED(context->Map(staging, 0, D3D11_MAP_READ, 0, &map)))
        return false;
    const bool right = *(UINT *)map.pData == 3 * n;
    context->Unmap(staging, 0);
    return right;
}

int main(int argc, char **argv)
{
    start("revoked-d3d11", argc, argv);
    if (!check_hr("device", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    ID3D11Device5 *device5 = nullptr;
    ID3D11DeviceContext4 *context4 = nullptr;
    ID3D11Fence *fence = nullptr;
    if (!check_hr("device5", device->QueryInterface(&device5)) || !check_hr("context4", context->QueryInterface(&context4)) ||
        !check_hr("fence", device5->CreateFence(0, D3D11_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence))))
        return finish(3);
    static const char text[] = "RWBuffer<uint> b : register(u0); [numthreads(1,1,1)] void main() { b[0] = b[3] * 3; }";
    ID3DBlob *code = nullptr, *errors = nullptr;
    HRESULT hr = D3DCompile(text, sizeof text - 1, nullptr, nullptr, nullptr, "main", "cs_5_0", 0, 0, &code, &errors);
    if (!check("compile", SUCCEEDED(hr), "0x%08lx %s", (unsigned long)hr, errors ? (char *)errors->GetBufferPointer() : ""))
        return finish(1);
    D3D11_BUFFER_DESC desc = {16, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS, 0, 0, 0};
    const D3D11_UNORDERED_ACCESS_VIEW_DESC whole = {DXGI_FORMAT_R32_UINT, D3D11_UAV_DIMENSION_BUFFER, {.Buffer = {0, 4, 0}}};
    check_hr("shader", device->CreateComputeShader(code->GetBufferPointer(), code->GetBufferSize(), nullptr, &times3));
    check_hr("buffer", device->CreateBuffer(&desc, nullptr, &buffer));
    check_hr("view", device->CreateUnorderedAccessView(buffer, &whole, &view));
    desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    check_hr("staging", device->CreateBuffer(&desc, nullptr, &staging));
    if (!check("before", works(5)))
        return finish(1);
    for (UINT i = 0; i < 3; ++i)
    {
        context4->Wait(fence, 1000);
        context->Flush();
        works(6 + i); // waits until the time is up
    }
    const double begun = now_us();
    UINT lost = 0, in_a_row = 0;
    while (in_a_row < 20 && now_us() - begun < 10e6)
    {
        if (works(10 + lost + in_a_row))
            ++in_a_row;
        else
            lost += in_a_row + 1, in_a_row = 0;
    }
    info("recovery", "%u lost, %.2f s", lost, (now_us() - begun) / 1e6);
    check("after", in_a_row == 20, "nothing works any more, %u lost", lost);
    // An event of the lost time is not waited for in vain, and new resources get their data.
    const D3D11_QUERY_DESC event = {D3D11_QUERY_EVENT, 0};
    ID3D11Query *query = nullptr;
    device->CreateQuery(&event, &query);
    context->End(query);
    BOOL done = FALSE;
    const double asked = now_us();
    while (context->GetData(query, &done, sizeof done, 0) == S_FALSE && now_us() - asked < 3e6)
        Sleep(1);
    check("event", done, "no event within 3 s");
    const UINT numbers[4] = {11, 22, 33, 44};
    const D3D11_SUBRESOURCE_DATA data = {numbers};
    desc.Usage = D3D11_USAGE_DEFAULT, desc.BindFlags = D3D11_BIND_SHADER_RESOURCE, desc.CPUAccessFlags = 0;
    ID3D11Buffer *late = nullptr;
    check_hr("late_buffer", device->CreateBuffer(&desc, &data, &late));
    context->CopyResource(staging, late);
    D3D11_MAPPED_SUBRESOURCE map;
    if (check_hr("late_map", context->Map(staging, 0, D3D11_MAP_READ, 0, &map)))
        check("late_upload", ((UINT *)map.pData)[3] == 44, "%u", ((UINT *)map.pData)[3]);
    return finish(0);
}
