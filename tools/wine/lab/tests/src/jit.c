/* Code written at run time: .NET, Lua and copy protection all do it. x86 needs
 * no flush after changing code, so a translator has to notice by itself. */
#include "lab.h"

#if defined(__x86_64__) || defined(__i386__)
typedef int(__cdecl *generated)(void);

static void emit(unsigned char *code, int value) { /* mov eax, value; ret */
  code[0] = 0xb8;
  memcpy(code + 1, &value, 4);
  code[5] = 0xc3;
}

int main(int argc, char **argv) {
  lab_begin("jit", argc, argv);
  unsigned char *code = VirtualAlloc(NULL, 1 << 20, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
  if (!lab_check("rwx_memory", code != NULL, "1", "%d", code != NULL)) return lab_end();

  int wrong = 0, patches = lab_full ? 20000 : 3000;
  lab_phase("patch", 1);
  double start = lab_us();
  for (int i = 0; i < patches; i++) {
    emit(code, i * 7);
    wrong += ((generated)(void *)code)() != i * 7;
  }
  lab_metric("patch_and_call_us", (lab_us() - start) / patches, "us", "lower");
  lab_phase("patch", 0);
  lab_check("patched_code_seen", wrong == 0, "0", "%d", wrong);

  int blocks = lab_full ? 30000 : 8000;
  wrong = 0;
  start = lab_us();
  for (int i = 0; i < blocks; i++) {
    unsigned char *block = code + 4096 + 32 * i;
    emit(block, i ^ 0x5a5a);
    wrong += ((generated)(void *)block)() != (i ^ 0x5a5a);
  }
  lab_metric("new_block_us", (lab_us() - start) / blocks, "us", "lower");
  lab_check("new_blocks", wrong == 0, "0", "%d", wrong);

  /* The W^X dance: write, make it executable, call, and back. */
  unsigned char *page = VirtualAlloc(NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
  DWORD old;
  wrong = 0;
  for (int i = 0; i < 200; i++) {
    emit(page, i);
    VirtualProtect(page, 4096, PAGE_EXECUTE_READ, &old);
    FlushInstructionCache(GetCurrentProcess(), page, 16);
    wrong += ((generated)(void *)page)() != i;
    VirtualProtect(page, 4096, PAGE_READWRITE, &old);
  }
  lab_check("protect_cycle", wrong == 0, "0", "%d", wrong);
  return lab_end();
}
#else
int main(int argc, char **argv) {
  lab_begin("jit", argc, argv);
  return 3;
}
#endif
