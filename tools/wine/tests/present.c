/* present <d3d9|d3d11|d3d12>: presents to a window with a Direct3D swapchain, in these phases of
 * a second each, so that window-pixels.c can see from outside whether each reaches the screen:
 *   red, green, green after GDI has painted the window, blue after the window grew. */
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#define INITGUID
#include <windows.h>
#include <d3d9.h>
#include <d3d11.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <stdio.h>

static HWND hwnd;
static int width = 480, height = 320;
#define CHECK(x) do { HRESULT hr_ = (x); if (FAILED(hr_)) { printf("FAIL %s: %08lx\n", #x, hr_); fflush(stdout); exit(1); } } while (0)

/* d3d9 */
static IDirect3DDevice9 *dev9; static IDirect3D9 *d3d9; static D3DPRESENT_PARAMETERS pp;
static void init9(void)
{
    d3d9 = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d9) { printf("FAIL Direct3DCreate9\n"); exit(1); }
    pp.Windowed = TRUE; pp.SwapEffect = D3DSWAPEFFECT_DISCARD; pp.BackBufferFormat = D3DFMT_X8R8G8B8;
    pp.BackBufferCount = 1; pp.hDeviceWindow = hwnd; pp.BackBufferWidth = width; pp.BackBufferHeight = height;
    CHECK(IDirect3D9_CreateDevice(d3d9, 0, D3DDEVTYPE_HAL, hwnd, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev9));
}
static void resize9(void) { pp.BackBufferWidth = width; pp.BackBufferHeight = height; CHECK(IDirect3DDevice9_Reset(dev9, &pp)); }
static void frame9(const float *c)
{
    CHECK(IDirect3DDevice9_Clear(dev9, 0, NULL, D3DCLEAR_TARGET, D3DCOLOR_COLORVALUE(c[0], c[1], c[2], 1), 1, 0));
    CHECK(IDirect3DDevice9_Present(dev9, NULL, NULL, NULL, NULL));
}

/* d3d11 */
static ID3D11Device *dev11; static ID3D11DeviceContext *ctx; static IDXGISwapChain *swap; static ID3D11RenderTargetView *rtv11;
static void target11(void)
{
    ID3D11Texture2D *tex;
    CHECK(IDXGISwapChain_GetBuffer(swap, 0, &IID_ID3D11Texture2D, (void **)&tex));
    CHECK(ID3D11Device_CreateRenderTargetView(dev11, (ID3D11Resource *)tex, NULL, &rtv11));
    ID3D11Texture2D_Release(tex);
}
static void init11(void)
{
    DXGI_SWAP_CHAIN_DESC desc = { { width, height, { 60, 1 }, DXGI_FORMAT_B8G8R8A8_UNORM }, { 1, 0 }, DXGI_USAGE_RENDER_TARGET_OUTPUT, 2, hwnd, TRUE, DXGI_SWAP_EFFECT_FLIP_DISCARD, 0 };
    CHECK(D3D11CreateDeviceAndSwapChain(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, NULL, 0, D3D11_SDK_VERSION, &desc, &swap, &dev11, NULL, &ctx));
    target11();
}
static void resize11(void)
{
    ID3D11RenderTargetView_Release(rtv11); ID3D11DeviceContext_ClearState(ctx);
    CHECK(IDXGISwapChain_ResizeBuffers(swap, 0, width, height, DXGI_FORMAT_UNKNOWN, 0));
    target11();
}
static void frame11(const float *c) { ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv11, c); CHECK(IDXGISwapChain_Present(swap, 1, 0)); }

/* d3d12 */
static ID3D12Device *dev12; static ID3D12CommandQueue *queue; static IDXGISwapChain3 *swap3; static ID3D12Resource *buf[2];
static ID3D12DescriptorHeap *heap; static ID3D12CommandAllocator *alloc; static ID3D12GraphicsCommandList *list; static ID3D12Fence *fence;
static UINT64 value; static HANDLE event;
static void wait12(void)
{
    CHECK(ID3D12CommandQueue_Signal(queue, fence, ++value));
    CHECK(ID3D12Fence_SetEventOnCompletion(fence, value, event)); WaitForSingleObject(event, 5000);
}
static D3D12_CPU_DESCRIPTOR_HANDLE rtv12(int i)
{
    D3D12_CPU_DESCRIPTOR_HANDLE h;
    h = ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(heap);
    h.ptr += i * ID3D12Device_GetDescriptorHandleIncrementSize(dev12, D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
    return h;
}
static void target12(void)
{
    for (int i = 0; i < 2; i++) {
        CHECK(IDXGISwapChain3_GetBuffer(swap3, i, &IID_ID3D12Resource, (void **)&buf[i]));
        ID3D12Device_CreateRenderTargetView(dev12, buf[i], NULL, rtv12(i));
    }
}
static void init12(void)
{
    D3D12_COMMAND_QUEUE_DESC q = { 0 }; D3D12_DESCRIPTOR_HEAP_DESC hd = { D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 2 };
    DXGI_SWAP_CHAIN_DESC1 desc = { width, height, DXGI_FORMAT_R8G8B8A8_UNORM, FALSE, { 1, 0 }, DXGI_USAGE_RENDER_TARGET_OUTPUT, 2, DXGI_SCALING_STRETCH, DXGI_SWAP_EFFECT_FLIP_DISCARD };
    IDXGIFactory4 *factory; IDXGISwapChain1 *swap1;
    CHECK(D3D12CreateDevice(NULL, D3D_FEATURE_LEVEL_11_0, &IID_ID3D12Device, (void **)&dev12));
    CHECK(ID3D12Device_CreateCommandQueue(dev12, &q, &IID_ID3D12CommandQueue, (void **)&queue));
    CHECK(CreateDXGIFactory1(&IID_IDXGIFactory4, (void **)&factory));
    CHECK(IDXGIFactory4_CreateSwapChainForHwnd(factory, (IUnknown *)queue, hwnd, &desc, NULL, NULL, &swap1));
    CHECK(IDXGISwapChain1_QueryInterface(swap1, &IID_IDXGISwapChain3, (void **)&swap3));
    CHECK(ID3D12Device_CreateDescriptorHeap(dev12, &hd, &IID_ID3D12DescriptorHeap, (void **)&heap));
    CHECK(ID3D12Device_CreateCommandAllocator(dev12, D3D12_COMMAND_LIST_TYPE_DIRECT, &IID_ID3D12CommandAllocator, (void **)&alloc));
    CHECK(ID3D12Device_CreateCommandList(dev12, 0, D3D12_COMMAND_LIST_TYPE_DIRECT, alloc, NULL, &IID_ID3D12GraphicsCommandList, (void **)&list));
    CHECK(ID3D12GraphicsCommandList_Close(list));
    CHECK(ID3D12Device_CreateFence(dev12, 0, D3D12_FENCE_FLAG_NONE, &IID_ID3D12Fence, (void **)&fence));
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    target12();
}
static void resize12(void)
{
    wait12(); ID3D12Resource_Release(buf[0]); ID3D12Resource_Release(buf[1]);
    CHECK(IDXGISwapChain3_ResizeBuffers(swap3, 2, width, height, DXGI_FORMAT_UNKNOWN, 0));
    target12();
}
static void frame12(const float *c)
{
    int i = IDXGISwapChain3_GetCurrentBackBufferIndex(swap3); ID3D12CommandList *lists[] = { (ID3D12CommandList *)list };
    D3D12_RESOURCE_BARRIER b = { D3D12_RESOURCE_BARRIER_TYPE_TRANSITION };
    CHECK(ID3D12CommandAllocator_Reset(alloc)); CHECK(ID3D12GraphicsCommandList_Reset(list, alloc, NULL));
    b.Transition.pResource = buf[i]; b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    b.Transition.StateBefore = D3D12_RESOURCE_STATE_PRESENT; b.Transition.StateAfter = D3D12_RESOURCE_STATE_RENDER_TARGET;
    ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);
    ID3D12GraphicsCommandList_ClearRenderTargetView(list, rtv12(i), c, 0, NULL);
    b.Transition.StateBefore = D3D12_RESOURCE_STATE_RENDER_TARGET; b.Transition.StateAfter = D3D12_RESOURCE_STATE_PRESENT;
    ID3D12GraphicsCommandList_ResourceBarrier(list, 1, &b);
    CHECK(ID3D12GraphicsCommandList_Close(list));
    ID3D12CommandQueue_ExecuteCommandLists(queue, 1, lists);
    CHECK(IDXGISwapChain3_Present(swap3, 1, 0)); wait12();
}

static const struct { const char *name; void (*init)(void), (*resize)(void), (*frame)(const float *); } apis[] =
    { { "d3d9", init9, resize9, frame9 }, { "d3d11", init11, resize11, frame11 }, { "d3d12", init12, resize12, frame12 } };

static void phase(int api, const char *name, const float *color)
{
    DWORD start = GetTickCount(); int n = 0; MSG msg;
    printf("phase %s\n", name); fflush(stdout);
    while (GetTickCount() - start < 1200) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        apis[api].frame(color); n++;
        if (n > 1000) Sleep(1);
    }
    printf("  %d frames in %lu ms\n", n, GetTickCount() - start); fflush(stdout);
}

int main(int argc, char **argv)
{
    static const float red[] = { 1, 0, 0, 1 }, green[] = { 0, 1, 0, 1 }, blue[] = { 0, 0, 1, 1 };
    WNDCLASSA wc = { 0, DefWindowProcA, 0, 0, GetModuleHandleA(NULL), NULL, LoadCursorA(NULL, (char *)IDC_ARROW), NULL, NULL, "present" };
    RECT r = { 0, 0, width, height }; int api; HDC dc; char path[MAX_PATH];
    for (api = 0; api < 3 && strcmp(apis[api].name, argc > 1 ? argv[1] : ""); api++);
    if (api == 3) return 2;
    RegisterClassA(&wc); AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    hwnd = CreateWindowExA(0, "present", "Hydra present test", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 60, r.right - r.left, r.bottom - r.top, NULL, NULL, wc.hInstance, NULL);
    apis[api].init();
    GetModuleFileNameA(GetModuleHandleA(argv[1]), path, sizeof(path)); printf("%s is %s\n", argv[1], path);
    phase(api, "red", red);
    phase(api, "green", green);
    dc = GetDC(hwnd); FillRect(dc, &r, (HBRUSH)GetStockObject(WHITE_BRUSH)); ReleaseDC(hwnd, dc); GdiFlush();
    phase(api, "gdi", green);
    width = 640; height = 400; SetRect(&r, 0, 0, width, height); AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    SetWindowPos(hwnd, NULL, 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER);
    apis[api].resize();
    phase(api, "resized", blue);
    Sleep(100); printf("done\n"); fflush(stdout);
    DestroyWindow(hwnd);
    ExitProcess(0);
}
