/* The ruler for frame-time capture: a Direct3D 11 window that presents on a
 * known schedule, with stutters put in at known frames, and says exactly when
 * each Present was called. Capture methods are judged against that. It isn't a
 * graphics test: it clears the screen and nothing else.
 *
 * --route picks how the program gets to a present, since a hook must catch each:
 * d3d11 (one call makes device and swap chain), factory (the device's own
 * factory, as Unity does), adapter (a device on the factory's adapter, as ANGLE
 * makes it), present1 (CreateSwapChainForHwnd and Present1, as
 * Direct3D 12 programs do), d3d9, d3d8 and opengl.
 *
 * It paces itself by spinning on the clock, since sleeping on macOS is late by
 * up to half the time asked for. */
#include "lab.h"
#include <d3d11.h>
#include <dxgi1_2.h>
#include <GL/gl.h>

#include "framepace.h"

static double returned[MOST_FRAMES];
double called[MOST_FRAMES];
double framepace_clock(void) { return lab_us(); }

typedef HRESULT (*present_function)(UINT sync, int frame);
static IDXGISwapChain *chain;
static IDXGISwapChain1 *chain1;
static ID3D11DeviceContext *context;
static ID3D11RenderTargetView *target;
static HDC canvas;

static HRESULT present_d3d11(UINT sync, int frame) {
  float color[4] = {(frame % 60) / 60.0f, 0.3f, 1.0f - (frame % 60) / 60.0f, 1};
  context->OMSetRenderTargets(1, &target, nullptr);
  context->ClearRenderTargetView(target, color);
  called[frame] = lab_us();
  DXGI_PRESENT_PARAMETERS whole = {};
  return chain1 ? chain1->Present1(sync, 0, &whole) : chain->Present(sync, 0);
}

static HRESULT start_d3d11(HWND window, const char *route) {
  DXGI_SWAP_CHAIN_DESC description = {};
  description.BufferCount = 2;
  description.BufferDesc.Width = 320, description.BufferDesc.Height = 240;
  description.BufferDesc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
  description.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
  description.OutputWindow = window;
  description.SampleDesc.Count = 1;
  description.Windowed = TRUE;
  ID3D11Device *device = nullptr;
  D3D_FEATURE_LEVEL level = {};
  int separately = strcmp(route, "d3d11");
  IDXGIAdapter *asked = nullptr;
  if (!strcmp(route, "adapter")) {
    IDXGIFactory1 *first = nullptr;
    HRESULT found = CreateDXGIFactory1(__uuidof(IDXGIFactory1), (void **)&first);
    if (FAILED(found) || FAILED(found = first->EnumAdapters(0, &asked))) return found;
  }
  HRESULT made = separately ? D3D11CreateDevice(asked, asked ? D3D_DRIVER_TYPE_UNKNOWN : D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &device, &level, &context)
                            : D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &description, &chain,
                                                            &device, &level, &context);
  if (FAILED(made)) return made;
  IDXGIDevice *dxgi = nullptr;
  IDXGIAdapter *adapter = nullptr;
  DXGI_ADAPTER_DESC about = {};
  if (FAILED(made = device->QueryInterface(__uuidof(IDXGIDevice), (void **)&dxgi)) || FAILED(made = dxgi->GetAdapter(&adapter))) return made;
  adapter->GetDesc(&about);
  lab_info("adapter", "%ls", about.Description);
  lab_info("feature_level", "%x", level);
  if (!strcmp(route, "factory")) {
    IDXGIFactory *factory = nullptr;
    if (FAILED(made = adapter->GetParent(__uuidof(IDXGIFactory), (void **)&factory)) || FAILED(made = factory->CreateSwapChain(device, &description, &chain))) return made;
  } else if (separately) {
    IDXGIFactory2 *factory = nullptr;
    DXGI_SWAP_CHAIN_DESC1 newer = {};
    newer.Width = 320, newer.Height = 240, newer.Format = DXGI_FORMAT_B8G8R8A8_UNORM, newer.SampleDesc.Count = 1;
    newer.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT, newer.BufferCount = 2, newer.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    if (FAILED(made = CreateDXGIFactory1(__uuidof(IDXGIFactory2), (void **)&factory)) ||
        FAILED(made = factory->CreateSwapChainForHwnd(device, window, &newer, nullptr, nullptr, &chain1)))
      return made;
    chain = chain1;
  }
  ID3D11Texture2D *back = nullptr;
  if (FAILED(made = chain->GetBuffer(0, __uuidof(ID3D11Texture2D), (void **)&back))) return made;
  return device->CreateRenderTargetView(back, nullptr, &target);
}

static HRESULT present_opengl(UINT, int frame) {
  glClearColor((frame % 60) / 60.0f, 0.3f, 0.5f, 1);
  glClear(GL_COLOR_BUFFER_BIT);
  called[frame] = lab_us();
  return SwapBuffers(canvas) ? S_OK : E_FAIL;
}

static HRESULT start_opengl(HWND window) {
  PIXELFORMATDESCRIPTOR format = {};
  format.nSize = sizeof format, format.nVersion = 1, format.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, format.cColorBits = 32;
  canvas = GetDC(window);
  int index = ChoosePixelFormat(canvas, &format);
  if (!index || !SetPixelFormat(canvas, index, &format)) return E_FAIL;
  HGLRC gl = wglCreateContext(canvas);
  if (!gl || !wglMakeCurrent(canvas, gl)) return E_FAIL;
  lab_info("adapter", "%s", glGetString(GL_RENDERER));
  return S_OK;
}

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM w, LPARAM l) {
  if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
  return DefWindowProcW(window, message, w, l);
}

int main(int argc, char **argv) {
  lab_begin("framepace", argc, argv);
  const char *text = lab_option(argc, argv, "--interval-us");
  double interval = text ? atof(text) : 16667;
  text = lab_option(argc, argv, "--frames");
  int frames = text ? atoi(text) : lab_full ? 600 : 180;
  text = lab_option(argc, argv, "--stutter-us");
  double stutter = text ? atof(text) : 60000;
  text = lab_option(argc, argv, "--every");
  int every = text ? atoi(text) : 50;
  text = lab_option(argc, argv, "--sync");
  UINT sync = text ? (UINT)atoi(text) : 0;
  if (frames > MOST_FRAMES) frames = MOST_FRAMES;

  WNDCLASSW type = {};
  type.lpfnWndProc = procedure, type.hInstance = GetModuleHandleW(nullptr), type.lpszClassName = L"HydraLabPace";
  RegisterClassW(&type);
  HWND window = CreateWindowExW(WS_EX_NOACTIVATE, L"HydraLabPace", L"Hydra lab", WS_POPUP, 40, 80, 320, 240, nullptr, nullptr, type.hInstance, nullptr);
  ShowWindow(window, SW_SHOWNOACTIVATE);

  const char *route = lab_option(argc, argv, "--route");
  if (!route) route = "d3d11";
  HRESULT made;
  present_function present = present_d3d11;
  if (!strcmp(route, "d3d9")) made = start_d3d9(window), present = present_d3d9;
  else if (!strcmp(route, "d3d8")) made = start_d3d8(window), present = present_d3d8;
  else if (!strcmp(route, "opengl")) made = start_opengl(window), present = present_opengl;
  else made = start_d3d11(window, route);
  lab_check("device", SUCCEEDED(made), "00000000", "%08lx", (unsigned long)(SUCCEEDED(made) ? 0 : made));
  if (FAILED(made)) {
    lab_end();
    return 3;
  }

  double next = lab_us();
  int failed = 0;
  lab_phase("frames", 1);
  for (int i = 0; i < frames; i++) {
    MSG message;
    while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
    while (lab_us() < next) YieldProcessor();
    failed += FAILED(present(sync, i));
    returned[i] = lab_us();
    next += (every && i % every == every - 1) ? stutter : interval;
    if (next < returned[i]) next = returned[i];
  }
  lab_phase("frames", 0);
  lab_check("presents", failed == 0, "0", "%d", failed);
  /* The truth, in microseconds from the first call, 50 frames to a line. */
  for (int i = 0; i < frames; i += 50) {
    char line[1024];
    int length = 0;
    for (int k = i; k < i + 50 && k < frames; k++)
      length += snprintf(line + length, sizeof line - length, "%s%.0f", k > i ? "," : "", called[k] - called[0]);
    lab_line("@lab frames {\"from\":%d,\"us\":[%s]}", i, line);
  }
  return lab_end();
}
