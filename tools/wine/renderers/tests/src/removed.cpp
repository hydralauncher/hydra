// D3D12: what a game hears of a device that is removed. A command list that is still open is
// executed, which removes the device and gives the GPU no work.
#include "device12.h"

static bool is(const char *name, HRESULT got, HRESULT want)
{
    return check(name, got == want, "HRESULT 0x%08lx, not 0x%08lx", (unsigned long)got, (unsigned long)want);
}

int main(int argc, char **argv)
{
    start("removed-d3d12", argc, argv);
    IDXGIFactory4 *factory = nullptr;
    D3D12_COMMAND_QUEUE_DESC queue_desc = {D3D12_COMMAND_LIST_TYPE_DIRECT};
    if (!check_hr("factory", CreateDXGIFactory2(0, IID_PPV_ARGS(&factory)))
            || !check_hr("device", D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(&device)))
            || !check_hr("queue", device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(&queue)))
            || !check_hr("allocator", device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator)))
            || !check_hr("list", device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator, nullptr, IID_PPV_ARGS(&list)))
            || !check_hr("fence", device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&fence))))
        return finish(3);
    // Never shown
    HWND window = CreateWindowExA(0, "STATIC", "removed", WS_OVERLAPPEDWINDOW, 0, 0, 320, 240, nullptr, nullptr, nullptr, nullptr);
    DXGI_SWAP_CHAIN_DESC1 desc = {};
    desc.Width = 320, desc.Height = 240;
    desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    desc.BufferCount = 3;
    desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    IDXGISwapChain1 *chain = nullptr;
    if (!check_hr("swap_chain", factory->CreateSwapChainForHwnd(queue, window, &desc, nullptr, nullptr, &chain)))
        return finish(3);
    is("reason_before", device->GetDeviceRemovedReason(), S_OK);
    is("test_before", chain->Present(0, DXGI_PRESENT_TEST), S_OK);

    ID3D12CommandList *lists[] = {list};
    queue->ExecuteCommandLists(1, lists);
    HRESULT reason = S_OK;
    for (int i = 0; i < 100 && SUCCEEDED(reason = device->GetDeviceRemovedReason()); ++i)
        Sleep(10);
    check("reason", FAILED(reason), "the device is not removed");
    is("present", chain->Present(0, 0), DXGI_ERROR_DEVICE_REMOVED);
    is("present_synced", chain->Present(1, 0), DXGI_ERROR_DEVICE_REMOVED);
    is("test", chain->Present(0, DXGI_PRESENT_TEST), DXGI_ERROR_DEVICE_REMOVED);
    check("fence", fence->GetCompletedValue() == ~0ull, "%llu", (unsigned long long)fence->GetCompletedValue());
    return finish(0);
}
