/* framepace's Direct3D 8 route. It finds the library while running, as programs
 * with a choice of renderers do; mingw has nothing to link with either. */
#include "framepace.h"
#include <d3d8.h>

static IDirect3DDevice8 *device;

HRESULT start_d3d8(HWND window) {
  auto create = (IDirect3D8 * (WINAPI *)(UINT))(void *)GetProcAddress(LoadLibraryA("d3d8.dll"), "Direct3DCreate8");
  if (!create) return E_NOTIMPL;
  IDirect3D8 *d3d = create(D3D_SDK_VERSION);
  if (!d3d) return E_FAIL;
  D3DDISPLAYMODE mode;
  HRESULT known = d3d->GetAdapterDisplayMode(D3DADAPTER_DEFAULT, &mode); /* a window needs the desktop's format */
  if (FAILED(known)) return known;
  D3DPRESENT_PARAMETERS parameters = {};
  parameters.BackBufferWidth = 320, parameters.BackBufferHeight = 240, parameters.BackBufferFormat = mode.Format;
  parameters.Windowed = TRUE, parameters.SwapEffect = D3DSWAPEFFECT_DISCARD, parameters.hDeviceWindow = window;
  return d3d->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, window, D3DCREATE_SOFTWARE_VERTEXPROCESSING, &parameters, &device);
}

HRESULT present_d3d8(UINT, int frame) {
  device->Clear(0, nullptr, D3DCLEAR_TARGET, D3DCOLOR_XRGB(frame % 60 * 4, 80, 128), 1.0f, 0);
  called[frame] = framepace_clock();
  return device->Present(nullptr, nullptr, nullptr, nullptr);
}
