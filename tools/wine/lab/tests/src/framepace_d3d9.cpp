/* framepace's Direct3D 9 route. */
#include "framepace.h"
#include <d3d9.h>

static IDirect3DDevice9 *device;

HRESULT start_d3d9(HWND window) {
  IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
  if (!d3d) return E_FAIL;
  D3DPRESENT_PARAMETERS parameters = {};
  parameters.BackBufferWidth = 320, parameters.BackBufferHeight = 240, parameters.BackBufferFormat = D3DFMT_UNKNOWN;
  parameters.Windowed = TRUE, parameters.SwapEffect = D3DSWAPEFFECT_DISCARD, parameters.hDeviceWindow = window;
  parameters.PresentationInterval = D3DPRESENT_INTERVAL_IMMEDIATE;
  return d3d->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, window, D3DCREATE_SOFTWARE_VERTEXPROCESSING, &parameters, &device);
}

HRESULT present_d3d9(UINT, int frame) {
  device->Clear(0, nullptr, D3DCLEAR_TARGET, D3DCOLOR_XRGB(frame % 60 * 4, 80, 128), 1.0f, 0);
  called[frame] = framepace_clock();
  return device->Present(nullptr, nullptr, nullptr, nullptr);
}
