/* Programs that go wrong on purpose. The lab must call every one of them a
 * failure; `lab selftest` checks that it does. */
#include "lab.h"

int main(int argc, char **argv) {
  const char *mode = lab_option(argc, argv, "--mode");
  if (!mode) return 2;
  if (!strcmp(mode, "silent")) return 0; /* success, and nothing to show for it */
  lab_begin("fault", argc, argv);
  lab_check("first", 1, "1", "1");
  if (!strcmp(mode, "crash")) *(volatile int *)16 = 1;
  if (!strcmp(mode, "hang")) Sleep(INFINITE);
  if (!strcmp(mode, "early")) return 0; /* success halfway through */
  if (!strcmp(mode, "wrong")) lab_check("second", 0, "1", "0");
  if (!strcmp(mode, "liar")) lab_check("second", 0, "1", "0"), lab_failed = 0;
  if (!strcmp(mode, "stale")) strcpy(lab_nonce, "0123456789abcdef");
  if (!strcmp(mode, "code")) { lab_end(); return 5; }
  if (!strcmp(mode, "clock")) { /* a guest clock running at half speed */
    double now = lab_us();
    lab_line("@lab phase {\"name\":\"slow\",\"at\":\"begin\",\"qpc_us\":%.1f}", now);
    Sleep(400);
    lab_line("@lab phase {\"name\":\"slow\",\"at\":\"end\",\"qpc_us\":%.1f}", now + (lab_us() - now) / 2);
  }
  return lab_end();
}
