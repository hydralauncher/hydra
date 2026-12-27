/* Loads Direct3D 11 and 9 and makes a device, without a window: enough to see
 * from outside whose DLLs a runner uses, while someone is at the Mac. */
#include "lab.h"
#include <d3d11.h>
#include <d3d9.h>

int main(int argc, char **argv) {
  lab_begin("renderers", argc, argv);
  ID3D11Device *device = NULL;
  D3D_FEATURE_LEVEL level = (D3D_FEATURE_LEVEL)0;
  HRESULT made = D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, NULL, 0, D3D11_SDK_VERSION, &device, &level, NULL);
  lab_check("d3d11_device", made == S_OK && device, "00000000", "%08lx", (unsigned long)made);
  lab_info("feature_level", "%x", (unsigned)level);
  IDirect3D9 *nine = Direct3DCreate9(D3D_SDK_VERSION);
  lab_check("d3d9_loads", nine != NULL, "1", "%d", nine != NULL);
  Sleep(1500); /* the lab looks at what is loaded a few times a second */
  return lab_end();
}
