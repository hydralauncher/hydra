/* Test of the address reader of tools/wine/patches/x18-direct, as a plain macOS program:
 *   clang -O2 -w -o x18reader x18reader-test.c && ./x18reader
 * The function between the markers is a copy of the patch's; keep them the same.
 */
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <stdbool.h>
#include <sys/mman.h>
typedef uintptr_t ULONG_PTR; typedef int64_t INT64;
extern void os_set_custom_x18_abi_enabled( bool );
static int warned;
#define WARN(...) (warned++)
#define __ASM_NAME(n) "_" n
#define __ASM_GLOBAL_FUNC(name,code) __asm__( ".text\n.p2align 2\n.globl _" #name "\n_" #name ":\n\t" code "\n" );
static const unsigned int *test_code;
#define DECODE_FROM test_code
void *x18_abi_routine = NULL;

__ASM_GLOBAL_FUNC( x18_abi_switch,
                   "adrp x9, " __ASM_NAME("x18_abi_routine") "@PAGE\n\t"
                   "ldr x1, [x9, " __ASM_NAME("x18_abi_routine") "@PAGEOFF]\n\t"
                   "cbz x1, 1f\n\t"
                   "mrs x9, TPIDR_EL0\n\t"
                   "and x8, x9, #0x1000000000000\n\t"
                   "mov w10, w0\n\t"
                   "cmp x10, x8, lsr #48\n\t"
                   "b.eq 1f\n\t"                 /* already in that state: let the system function report it */
                   "and x8, x9, #0xfffffffffff00000\n\t"
                   "and x8, x8, #0xfffeffffffffffff\n\t"
                   "cmp w0, #0\n\t"
                   "mov x9, #0x1000000000000\n\t"
                   "csel x9, x9, xzr, ne\n\t"
                   "orr x0, x8, x9\n\t"
                   "br x1\n"
                   "1:\tb " __ASM_NAME("os_set_custom_x18_abi_enabled") )

static void init_x18_abi_switch(void)
{
    /* os_set_custom_x18_abi_enabled() as x18_abi_switch above copies it. Every
     * instruction has to be the same; only where the pointer lies may differ. */
    static const unsigned int expect[14] =
    {
        0xd53bd049, /* mrs x9, TPIDR_EL0 */
        0x92500128, /* and x8, x9, #0x1000000000000 */
        0x2a0003ea, /* mov w10, w0 */
        0xeb48c15f, /* cmp x10, x8, lsr #48 */
        0x54000140, /* b.eq (reports "already in that state") */
        0x926cad28, /* and x8, x9, #0xfffffffffff00000 */
        0x924ff908, /* and x8, x8, #0xfffeffffffffffff */
        0x7100001f, /* cmp w0, #0 */
        0xd2e00029, /* mov x9, #0x1000000000000 */
        0x9a9f1129, /* csel x9, x9, xzr, ne */
        0x9000000a, /* adrp x10, page */
        0xf9400141, /* ldr x1, [x10, #off] */
        0xaa090100, /* orr x0, x8, x9 */
        0xd61f083f, /* braaz x1 */
    };
    static const unsigned int mask[14] =
    {
        ~0u, ~0u, ~0u, ~0u, ~0u, ~0u, ~0u, ~0u, ~0u, ~0u, 0x9f00001f, 0xffc003ff, ~0u, ~0u
    };
    const unsigned int *code = DECODE_FROM;
    const char *env = getenv( "WINE_X18_DIRECT" );
    ULONG_PTR page, routine;
    INT64 delta;
    unsigned int i;

    if (!env || atoi( env ) != 1) return;
    for (i = 0; i < 14; i++) if ((code[i] & mask[i]) != expect[i]) goto different;
    delta = (((INT64)((code[10] >> 5) & 0x7ffff) << 2) | ((code[10] >> 29) & 3)) << 12;
    delta = (delta << 31) >> 31;                                /* 33 bits, signed */
    page = ((ULONG_PTR)&code[10] & ~(ULONG_PTR)0xfff) + delta;
    routine = *(ULONG_PTR *)(page + ((code[11] >> 10) & 0xfff) * 8);
    /* the commpage text lies below 64 GB and above the 4 GB of 32-bit programs */
    if (routine >> 36 || routine < 0xf00000000ull || (routine & 3)) goto different;
    x18_abi_routine = (void *)routine;
    return;

different:
    WARN( "os_set_custom_x18_abi_enabled looks different, calling it as before\n" );
}

static int fails;
static void expect( const char *what, void *want )
{
    x18_abi_routine = NULL; warned = 0; init_x18_abi_switch();
    int ok = x18_abi_routine == want && (want || warned == 1);
    printf( "%-58s %s (routine %p)\n", what, ok ? "ok" : "FAILED", x18_abi_routine ); if (!ok) fails++;
}
int main(void)
{
    const unsigned int *real = (const unsigned int *)os_set_custom_x18_abi_enabled;
    unsigned int *page = mmap( NULL, 0x8000, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0 ), *code = page + 64;
    uint64_t *slot = (uint64_t *)((char *)page + 0x4000 + 0x360);
    int at = -1;
    setenv( "WINE_X18_DIRECT", "1", 1 );
    test_code = real; expect( "the real function", (void *)0xffff14008ull );
    at = 10;
    /* a copy whose adrp points at the next page of my own buffer */
    memcpy( code, real, 20 * 4 ); code[at] = 0x9000000a | (1 << 5); code[at + 1] = 0xf9400141 | ((0x360 / 8) << 10);
    test_code = code;
    *slot = 0xffff14008ull; expect( "copy, pointer in my own slot", (void *)0xffff14008ull );
    for (int k = 0; k < 14; k++) { unsigned int keep = code[k]; char name[64];
        code[k] ^= 0x20; snprintf( name, sizeof(name), "copy, one bit of instruction %d altered", k + 1 ); expect( name, NULL ); code[k] = keep; }
    { unsigned int keep = code[at + 1]; code[at + 1] = (keep & ~0x1fu) | 2; expect( "copy, pointer loaded into x2 instead of x1", NULL ); code[at + 1] = keep; }
    { unsigned int keep = code[at + 3]; code[at + 3] = 0xd61f0020; expect( "copy, plain br x1 instead of braaz", NULL ); code[at + 3] = keep; }
    { unsigned int keep[4]; memcpy( keep, code + at, 16 ); memmove( code + at + 1, code + at, 16 ); code[at] = 0xd503201f; expect( "copy, one more instruction before the last 4", NULL ); memmove( code + at, code + at + 1, 16 ); memcpy( code + at, keep, 16 ); }
    *slot = 0; expect( "pointer NULL", NULL );
    *slot = 0x7fff1234ull; expect( "pointer below 4 GB", NULL );
    *slot = 0xffff1400aull; expect( "pointer not a multiple of 4", NULL );
    *slot = 0x2001133e79cull; expect( "pointer above 64 GB (a library address)", NULL );
    *slot = 0xffff14008ull; memset( code, 0, 20 * 4 ); expect( "function all zero", NULL );
    unsetenv( "WINE_X18_DIRECT" ); test_code = real; x18_abi_routine = NULL; init_x18_abi_switch();
    printf( "%-58s %s\n", "switch not set: nothing read", x18_abi_routine ? "FAILED" : "ok" ); if (x18_abi_routine) fails++;
    printf( "%d failed\n", fails ); return fails != 0;
}
