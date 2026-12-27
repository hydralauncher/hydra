/* XInput: every version loads, empty slots say so, and asking costs little.
 * Many games ask for all four pads every frame. */
#include "lab.h"
#include <xinput.h>

typedef DWORD(WINAPI *get_state)(DWORD, XINPUT_STATE *);
typedef DWORD(WINAPI *get_capabilities)(DWORD, DWORD, XINPUT_CAPABILITIES *);

int main(int argc, char **argv) {
  lab_begin("xinput", argc, argv);
  static const char *const names[] = {"xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"};
  char label[64];
  for (int i = 0; i < 3; i++) {
    HMODULE module = LoadLibraryA(names[i]);
    get_state state = module ? (get_state)(void *)GetProcAddress(module, "XInputGetState") : NULL;
    get_capabilities capabilities = module ? (get_capabilities)(void *)GetProcAddress(module, "XInputGetCapabilities") : NULL;
    snprintf(label, sizeof label, "%.9s_loads", names[i]);
    if (!lab_check(label, state && capabilities, "1", "%d", state && capabilities)) continue;
    int agree = 0, connected = 0;
    double slowest = 0;
    for (DWORD slot = 0; slot < XUSER_MAX_COUNT; slot++) {
      XINPUT_STATE pad;
      XINPUT_CAPABILITIES caps;
      double start = lab_us();
      DWORD a = state(slot, &pad);
      if (lab_us() - start > slowest) slowest = lab_us() - start;
      DWORD b = capabilities(slot, 0, &caps);
      connected += a == ERROR_SUCCESS;
      agree += a == b && (a == ERROR_SUCCESS || a == ERROR_DEVICE_NOT_CONNECTED);
    }
    snprintf(label, sizeof label, "%.9s_slots", names[i]);
    lab_check(label, agree == 4, "4", "%d", agree);
    XINPUT_STATE pad;
    snprintf(label, sizeof label, "%.9s_bad_slot", names[i]);
    lab_check_u64(label, state(4, &pad), ERROR_BAD_ARGUMENTS);
    if (i) continue;
    lab_info("controllers", "%d", connected);
    lab_metric("first_poll_ms", slowest / 1000, "ms", "lower");
    int polls = lab_full ? 20000 : 2000;
    double start = lab_us();
    for (int k = 0; k < polls; k++) state(k & 3, &pad);
    lab_metric("poll_us", (lab_us() - start) / polls, "us", "lower");
  }
  return lab_end();
}
