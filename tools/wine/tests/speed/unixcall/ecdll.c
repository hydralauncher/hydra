/* Native (ARM64EC) half of the Unix call cost ladder; see ladder.c.
 *
 * Measuring code only: it calls the commpage routine behind os_set_custom_x18_abi_enabled() at fixed addresses of the
 * macOS build it was written on (0xffff142a4, and the pointer libsystem_kernel keeps, 0xffff14008). Never ship it.
 */
#include <windows.h>
#include <GL/gl.h>
#include <stdint.h>
/* where os_set_custom_x18_abi_enabled() keeps the pointer to the commpage routine: adrp x10; ldr x1, [x10, #off] */
static uint64_t slot_addr( void *os_set )
{
    const unsigned *code = os_set;
    for (int i = 0; i < 16; i++)
    {
        int64_t delta;
        if ((code[i] & 0x9f00001f) != 0x9000000a || (code[i + 1] & 0xffc003ff) != 0xf9400141) continue;
        delta = (((int64_t)((code[i] >> 5) & 0x7ffff) << 2) | ((code[i] >> 29) & 3)) << 12;
        delta = (delta << 31) >> 31;
        return ((uint64_t)&code[i] & ~0xfffull) + delta + ((code[i + 1] >> 10) & 0xfff) * 8;
    }
    return 0;
}
__attribute__((naked, noinline)) static void pair( uint64_t routine )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n mov x20, x0\n mov x19, x18\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n blr x20\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n orr x0, x0, #0x1000000000000\n blr x20\n"
             "mov x18, x19\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) int ec_empty( int a ) { return a + 1; }
__declspec(dllexport) int ec_pair( int a ) { pair( 0xffff142a4ull ); return a + 1; }
__declspec(dllexport) unsigned ec_gl( int n ) { unsigned s = 0; for (int i = 0; i < n; i++) s += glGetError(); return s; }
__declspec(dllexport) unsigned ec_native( int n ) { unsigned s = 0; for (int i = 0; i < n; i++) s += GetLastError(); return s; }
__declspec(dllexport) unsigned ec_gl1( int a ) { return glGetError() + a; }
__declspec(dllexport) unsigned ec_gl4( int a ) { return glGetError() + glGetError() + glGetError() + glGetError() + a; }

__attribute__((naked, noinline)) static long tso( unsigned long enable ) { __asm__( "mov x16, #-108\n svc #0x80\n ret\n" ); }
__attribute__((naked, noinline)) static unsigned long get_fpcr(void) { __asm__( "mrs x0, fpcr\n ret\n" ); }
__attribute__((naked, noinline)) static void set_fpcr( unsigned long v ) { __asm__( "msr fpcr, x0\n ret\n" ); }
/* mode bit 0: hardware TSO on for the loop, bit 1: FPCR bits 1 and 2 set and cleared before each call,
 * bit 2: no OpenGL call (only what bit 1 asks for), bit 3: FPCR bits left set during the call */
__declspec(dllexport) unsigned ec_mode( int n, int mode )
{
    unsigned s = 0; unsigned long f = get_fpcr(); long was = 0;
    tso( mode & 1 );
    if (mode & 8) set_fpcr( f | 6 );
    for (int i = 0; i < n; i++)
    {
        if (mode & 2) { set_fpcr( f | 6 ); set_fpcr( f ); }
        if (!(mode & 4)) s += glGetError();
    }
    set_fpcr( f );
    return s + (unsigned)get_fpcr();
}
__declspec(dllexport) unsigned long ec_fpcr(void) { return get_fpcr(); }

__declspec(dllexport) unsigned ec_glk( int k ) { unsigned s = 0; for (int i = 0; i < k; i++) s += glGetError(); return s; }

ULONG WINAPI NtGetCurrentProcessorNumber(void);
__declspec(dllexport) unsigned ec_sysk( int k ) { unsigned s = 0; for (int i = 0; i < k; i++) s += NtGetCurrentProcessorNumber(); return s; }
__declspec(dllexport) unsigned ec_pairk( int k ) { for (int i = 0; i < k; i++) pair( 0xffff142a4ull ); return k; }

static unsigned char frame[0x400] __attribute__((aligned(64))); static unsigned char kstack[0x8000] __attribute__((aligned(64)));
static int empty_fn( int a ) { return a; }
static void *volatile target = empty_fn;
void *x18_routine;
/* the function of the proposed Wine patch, instruction for instruction; fallback = os_set_custom_x18_abi_enabled in x11 */
__attribute__((naked, noinline)) void x18_abi_switch_copy( int on )
{
    __asm__( "adrp x9, x18_routine\n ldr x1, [x9, :lo12:x18_routine]\n cbz x1, 1f\n mrs x9, tpidr_el0\n and x8, x9, #0x1000000000000\n mov w10, w0\n"
             "cmp x10, x8, lsr #48\n b.eq 1f\n and x8, x9, #0xfffffffffff00000\n and x8, x8, #0xfffeffffffffffff\n cmp w0, #0\n mov x9, #0x1000000000000\n"
             "csel x9, x9, xzr, ne\n orr x0, x8, x9\n br x1\n 1: brk #1\n" );
}
/* parts of Wine's Unix call dispatcher, each chosen by a bit: 1 integer registers saved to a frame, 2 q8-q15 saved,
 * 4 stack switched for the call, 8 x18 switched off and on around it, 16 return by "ret x17" instead of "ret" */
__attribute__((naked, noinline)) static unsigned long fake( unsigned long bits, void *frame_, void *kstack_top, void *fn )
{
    __asm__( "mov x10, x1\n mov x12, x2\n mov x13, x3\n mov x14, x0\n"
             "tbz x14, #0, 1f\n stp x18, x19, [x10, #0x90]\n stp x20, x21, [x10, #0xa0]\n stp x22, x23, [x10, #0xb0]\n stp x24, x25, [x10, #0xc0]\n stp x26, x27, [x10, #0xd0]\n stp x28, x29, [x10, #0xe0]\n mrs x9, nzcv\n stp x30, x9, [x10, #0x100]\n"
             "1: tbz x14, #1, 1f\n stp q8, q9, [x10, #0x1b0]\n stp q10, q11, [x10, #0x1d0]\n stp q12, q13, [x10, #0x1f0]\n stp q14, q15, [x10, #0x210]\n"
             "1: mov x9, sp\n stp x30, x9, [x10, #0xf0]\n stp x19, x20, [x10, #0x40]\n stp x21, x22, [x10, #0x50]\n"
             "mov x19, x10\n mov x20, x14\n mov x21, x13\n mov x22, x18\n"
             "tbz x20, #2, 1f\n mov sp, x12\n"
             "1: tbz x20, #3, 1f\n tbz x20, #6, 4f\n mov x0, #0\n bl x18_abi_switch_copy\n b 1f\n 4: tbz x20, #5, 2f\n mov x0, #0\n ldr x16, [x19, #0x68]\n blr x16\n b 1f\n"
             "2: mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n mov x16, #0x42a4\n movk x16, #0xfff1, lsl #16\n movk x16, #0xf, lsl #32\n blr x16\n"
             "1: mov x0, #1\n blr x21\n"
             "tbz x20, #3, 1f\n tbz x20, #6, 4f\n mov x0, #1\n bl x18_abi_switch_copy\n b 3f\n 4: tbz x20, #5, 2f\n mov x0, #1\n ldr x16, [x19, #0x68]\n blr x16\n b 3f\n"
             "2: mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n orr x0, x0, #0x1000000000000\n mov x16, #0x42a4\n movk x16, #0xfff1, lsl #16\n movk x16, #0xf, lsl #32\n blr x16\n 3: mov x18, x22\n"
             "1: mov x10, x19\n mov x14, x20\n ldp x17, x16, [x10, #0xf0]\n ldp x21, x22, [x10, #0x50]\n ldp x19, x20, [x10, #0x40]\n mov sp, x16\n"
             "tbz x14, #4, 1f\n ret x17\n 1: mov x30, x17\n ret\n" );
}
__declspec(dllexport) unsigned ec_fake( int k, int bits ) { unsigned s = 0; for (int i = 0; i < k; i++) s += fake( bits, frame, kstack + sizeof(kstack) - 64, target ); return s; }

/* the real os_set_custom_x18_abi_enabled of libsystem_kernel, off and on, x18 kept in x19 meanwhile */
__attribute__((naked, noinline)) static void real_pair( void *os_set )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n mov x20, x0\n mov x19, x18\n"
             "mov x0, #0\n blr x20\n mov x0, #1\n blr x20\n"
             "mov x18, x19\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) unsigned ec_realk( int k, void *os_set ) { for (int i = 0; i < k; i++) real_pair( os_set ); return k; }

/* as pair(), but the commpage routine is reached by an authenticated branch (blraaz), as libsystem_kernel does */
__attribute__((naked, noinline)) static void pair_auth( unsigned long routine )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n mov x20, x0\n mov x19, x18\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n .inst 0xd63f0a9f\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n orr x0, x0, #0x1000000000000\n .inst 0xd63f0a9f\n"
             "mov x18, x19\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) unsigned ec_authk( int k ) { for (int i = 0; i < k; i++) pair_auth( 0xffff142a4ull ); return k; }
__declspec(dllexport) unsigned ec_pair2k( int k ) { for (int i = 0; i < k; i++) pair( 0xffff142a4ull ); return k; }

/* os_custom_x18_abi_enabled of libsystem_kernel: mrs x8, tpidr_el0; ubfx; ret. Twice. */
__attribute__((naked, noinline)) static unsigned long query2( void *query )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n mov x20, x0\n blr x20\n mov x19, x0\n blr x20\n add x0, x0, x19\n"
             "ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) unsigned ec_queryk( int k, void *query ) { unsigned s = 0; for (int i = 0; i < k; i++) s += query2( query ); return s; }
/* the second half of os_set_custom_x18_abi_enabled (function pointer loaded, value made, braaz), entered directly */
__attribute__((naked, noinline)) static void half_pair( void *half )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n mov x20, x0\n mov x19, x18\n"
             "mrs x9, tpidr_el0\n and x8, x9, #0xfffffffffff00000\n and x8, x8, #0xfffeffffffffffff\n mov x9, xzr\n blr x20\n"
             "mrs x9, tpidr_el0\n and x8, x9, #0xfffffffffff00000\n and x8, x8, #0xfffeffffffffffff\n mov x9, #0x1000000000000\n blr x20\n"
             "mov x18, x19\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) unsigned ec_halfk( int k, void *half ) { for (int i = 0; i < k; i++) half_pair( half ); return k; }

static int t0( int a ) { return a + 1; } static int t1( int a ) { return a + 2; } static int t2( int a ) { return a + 3; } static int t3( int a ) { return a + 4; }
static int t4( int a ) { return a + 5; } static int t5( int a ) { return a + 6; } static int t6( int a ) { return a + 7; } static int t7( int a ) { return a + 8; }
static int (*volatile table[8])( int ) = { t0, t1, t2, t3, t4, t5, t6, t7 };
__attribute__((naked, noinline)) static int icall( void *f, int a ) { __asm__( "mov x9, x0\n mov x0, x1\n br x9\n" ); }
__attribute__((naked, noinline)) static void fpcr_toggle(void) { __asm__( "mrs x9, fpcr\n orr x10, x9, #6\n msr fpcr, x10\n msr fpcr, x9\n ret\n" ); }
__attribute__((naked, noinline)) static void isb(void) { __asm__( "isb\n ret\n" ); }
__attribute__((naked, noinline)) static unsigned long signauth( unsigned long v ) { __asm__( "paciza x0\n autiza x0\n paciza x0\n autiza x0\n ret\n" ); }
__attribute__((naked, noinline)) static unsigned long signauth_b( unsigned long v ) { __asm__( "pacizb x0\n autizb x0\n pacizb x0\n autizb x0\n ret\n" ); }
static void *rwx, *rx;
static void make_rwx(void)
{
    static const unsigned code[] = { 0x91000400, 0xd65f03c0 };  /* add x0, x0, #1; ret */
    DWORD old;
    rwx = VirtualAlloc( NULL, 0x10000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE ); memcpy( rwx, code, sizeof(code) );
    rx = VirtualAlloc( NULL, 0x10000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE ); memcpy( rx, code, sizeof(code) );
    VirtualProtect( rx, 0x10000, PAGE_EXECUTE_READ, &old );
    FlushInstructionCache( GetCurrentProcess(), rwx, 8 ); FlushInstructionCache( GetCurrentProcess(), rx, 8 );
}
__attribute__((naked, noinline)) static unsigned long rwx_call( void *code ) { __asm__( "stp x29, x30, [sp, #-16]!\n blr x0\n ldp x29, x30, [sp], #16\n ret\n" ); }
/* a function that is jumped to and returns to an address that no call pushed */
__attribute__((naked, noinline)) static void odd_return(void) { __asm__( "mov x9, x30\n adr x30, 2f\n adr x10, 1f\n br x10\n 1: ret\n 2: mov x30, x9\n ret\n" ); }
/* a native loop: something first, then the second half of the real switch twice. what: 0 nothing, 1 FPCR set and
 * cleared, 2 an x86 function called back, 3 64 indirect jumps to 8 targets, 4 isb */
__declspec(dllexport) unsigned ec_after( int n, void *half, int what, int (*x86)( int ) )
{
    unsigned s = 0;
    for (int i = 0; i < n; i++)
    {
        if (what == 1) fpcr_toggle();
        else if (what == 2) s += x86( i );
        else if (what == 3) for (int j = 0; j < 64; j++) s += icall( table[(j * 5 + i) & 7], j );
        else if (what == 4) isb();
        else if (what == 10) { if (!rwx) make_rwx(); rwx_call( rwx ); }
        else if (what == 11) { if (!rwx) make_rwx(); rwx_call( rwx ); continue; }
        else if (what == 12) odd_return();
        else if (what == 13) { if (!rwx) make_rwx(); rwx_call( rx ); }
        else if (what == 5) { for (int j = 0; j < 64; j++) s += icall( table[(j * 5 + i) & 7], j ); continue; }
        else if (what == 6) { s += x86( i ); continue; }
        else if (what == 7) { s += x86( i ); s += signauth( i ); continue; }
        else if (what == 8) { s += signauth( i ); continue; }
        else if (what == 9) { s += x86( i ); s += signauth_b( i ); continue; }
        half_pair( half );
    }
    return s;
}

/* v: 0 blr to the commpage routine, 1 blraaz to it, 2 the pointer loaded from libsystem_kernel's data then blr,
 * 3 loaded then blraaz, 4 only the load */
__attribute__((naked, noinline)) static void pair_v( uint64_t routine, uint64_t v, uint64_t *slot )
{
    __asm__( "stp x29, x30, [sp, #-48]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n stp x21, x22, [sp, #32]\n mov x20, x0\n mov x19, x18\n mov x21, x1\n mov x22, x2\n mov x11, #2\n"
             "5: mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n cmp x11, #2\n mov x9, #0x1000000000000\n csel x9, xzr, x9, eq\n orr x0, x0, x9\n"
             "sub x11, x11, #1\n str x11, [sp, #-16]!\n"
             "cmp x21, #1\n b.eq 1f\n cmp x21, #2\n b.eq 2f\n cmp x21, #3\n b.eq 3f\n cmp x21, #4\n b.eq 4f\n cmp x21, #5\n b.eq 6f\n cmp x21, #6\n b.eq 7f\n"
             "blr x20\n b 9f\n"
             "1: .inst 0xd63f0a9f\n b 9f\n"             /* blraaz x20 */
             "2: ldr x1, [x22]\n blr x1\n b 9f\n"
             "3: ldr x1, [x22]\n .inst 0xd63f083f\n b 9f\n" /* blraaz x1 */
             "4: ldr x1, [x22]\n b 9f\n"
             "6: and x8, x0, #0xfffeffffffffffff\n ldr x10, [x22, #8]\n blr x10\n b 9f\n"   /* into the real function at +40 */
             "7: and x8, x0, #0xfffeffffffffffff\n bl 8f\n b 9f\n"
             "8: ldr x1, [x22]\n orr x0, x8, x9\n .inst 0xd61f083f\n"                       /* my copy of its last instructions: braaz x1 */
             "9: ldr x11, [sp], #16\n cbnz x11, 5b\n"
             "mov x18, x19\n ldp x21, x22, [sp, #32]\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #48\n ret\n" );
}
__declspec(dllexport) unsigned ec_var( int n, int v, void *os_set, int (*x86)( int ), int k )
{
    unsigned s = 0; static uint64_t slot[2]; slot[0] = *(uint64_t *)slot_addr( os_set ); slot[1] = (uint64_t)os_set + 40;
    for (int i = 0; i < n; i++) { if (x86) s += x86( i ); for (int j = 0; j < k; j++) pair_v( 0xffff142a4ull, v, slot ); }
    return s;
}
__declspec(dllexport) uint64_t ec_slot( void *os_set ) { return *(uint64_t *)slot_addr( os_set ); }

__attribute__((naked, noinline)) static uint64_t just_ret( uint64_t a ) { __asm__( "ret\n" ); }
/* enters libsystem_kernel's function at entry (+40, +48 or +52) twice; x1 = where its braaz goes */
__attribute__((naked, noinline)) static void enter_at( void *entry, void *target, uint64_t *touch )
{
    __asm__( "stp x29, x30, [sp, #-48]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n stp x21, x22, [sp, #32]\n mov x20, x0\n mov x19, x18\n mov x21, x1\n mov x22, x2\n"
             "cbz x22, 1f\n ldr x9, [x22]\n"
             "1: mrs x9, tpidr_el0\n and x8, x9, #0xfffffffffff00000\n and x8, x8, #0xfffeffffffffffff\n mov x9, #0x1000000000000\n orr x0, x8, x9\n mov x1, x21\n blr x20\n"
             "mrs x9, tpidr_el0\n and x8, x9, #0xfffffffffff00000\n and x8, x8, #0xfffeffffffffffff\n mov x9, #0x1000000000000\n orr x0, x8, x9\n mov x1, x21\n blr x20\n"
             "mov x18, x19\n ldp x21, x22, [sp, #32]\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #48\n ret\n" );
}
/* what: 0 +52 with my own return as the target, 1 +48 same, 2 +52 with the commpage routine as the target, 3 as 0 but the
 * code line read as data first, 4 as 2 but read as data first, 5 the query function (other cache line, same page) */
__declspec(dllexport) unsigned ec_enter( int n, int what, void *os_set, int (*x86)( int ) )
{
    unsigned s = 0; char *f = os_set; uint64_t commpage = *(uint64_t *)slot_addr( os_set );
    for (int i = 0; i < n; i++)
    {
        if (x86) s += x86( i );
        switch (what)
        {
        case 0: enter_at( f + 52, just_ret, NULL ); break;
        case 1: enter_at( f + 48, just_ret, NULL ); break;
        case 2: enter_at( f + 52, (void *)commpage, NULL ); break;
        case 3: enter_at( f + 52, just_ret, (uint64_t *)(f + 40) ); break;
        case 4: enter_at( f + 52, (void *)commpage, (uint64_t *)(f + 40) ); break;
        case 5: enter_at( f + 0x7c, just_ret, NULL ); break;
        }
    }
    return s;
}

typedef LONG (WINAPI *unix_call_t)( uint64_t handle, unsigned code, void *args );
/* no indirect call check: the dispatcher is native code outside any ARM64EC image */
__attribute__((naked, noinline)) static LONG ucall( uint64_t handle, unsigned code, void *args, void *dispatcher ) { __asm__( "br x3\n" ); }
static uint64_t utable[4];
/* Wine's real Unix call dispatcher with a table of my own: the "Unix function" is 0 my ret, 1 the commpage x18 routine
 * (x0 = NULL: leaves the x18 state off, as it is at that point), 2 the same through its entry at 0xffff14008 */
__declspec(dllexport) unsigned ec_unix( int n, int which, void *os_set, int (*x86)( int ), int k )
{
    static unix_call_t call; unsigned s = 0;
    if (!call) call = *(unix_call_t *)GetProcAddress( GetModuleHandleA( "ntdll.dll" ), "__wine_unix_call_dispatcher_arm64ec" );
    utable[0] = (uint64_t)os_set + 0x7c; /* the x18 state query: mrs, ubfx, ret */ utable[1] = 0xffff142a4ull; utable[2] = *(uint64_t *)slot_addr( os_set );
    for (int i = 0; i < n; i++) { if (x86) s += x86( i ); for (int j = 0; j < k; j++) s += ucall( (uint64_t)utable, which, NULL, call ); }
    return s;
}

__attribute__((naked, noinline)) static uint64_t spin( uint64_t n ) { __asm__( "1: subs x0, x0, #1\n b.ne 1b\n ret\n" ); }
__attribute__((naked, noinline)) static uint64_t divs( uint64_t n ) { __asm__( "mov x9, #7\n mov x10, #1000\n 1: udiv x10, x10, x9\n add x10, x10, #1000\n subs x0, x0, #1\n b.ne 1b\n ret\n" ); }
/* after the x86 callback: 0 nothing, 1 a 1000 round counting loop, 2 sixteen of my own direct x18 switches, 3 64 indirect
 * jumps, 4 forty divisions in a row (few branches); then one real Unix call. only: leave the Unix call out. */
__declspec(dllexport) unsigned ec_gap( int n, int what, void *os_set, int (*x86)( int ), int only )
{
    static unix_call_t call; unsigned s = 0;
    if (!call) call = *(unix_call_t *)GetProcAddress( GetModuleHandleA( "ntdll.dll" ), "__wine_unix_call_dispatcher_arm64ec" );
    utable[0] = (uint64_t)os_set + 0x7c;
    for (int i = 0; i < n; i++)
    {
        s += x86( i );
        if (what == 1) s += spin( 1000 );
        else if (what == 2) for (int j = 0; j < 16; j++) pair( 0xffff142a4ull );
        else if (what == 3) for (int j = 0; j < 64; j++) s += icall( table[(j * 5 + i) & 7], j );
        else if (what == 4) s += divs( 40 );
        if (!only) s += ucall( (uint64_t)utable, 0, NULL, call );
    }
    return s;
}

/* "Unix functions" of my own, run by Wine's real dispatcher while the x18 state is off: x0 = args */
__attribute__((naked, noinline)) static uint64_t uf_nothing( void *args ) { __asm__( "mov x0, #0\n ret\n" ); }
/* on and off again by calling the commpage routine directly */
__attribute__((naked, noinline)) static uint64_t uf_direct( void *args )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n str x19, [sp, #16]\n ldr x19, [x0]\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n orr x0, x0, #0x1000000000000\n blr x19\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n blr x19\n"
             "mov x0, #0\n ldr x19, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
/* on and off again through os_set_custom_x18_abi_enabled */
__attribute__((naked, noinline)) static uint64_t uf_libsystem( void *args )
{
    __asm__( "stp x29, x30, [sp, #-32]!\n mov x29, sp\n str x19, [sp, #16]\n ldr x19, [x0, #8]\n"
             "mov x0, #1\n blr x19\n mov x0, #0\n blr x19\n"
             "mov x0, #0\n ldr x19, [sp, #16]\n ldp x29, x30, [sp], #32\n ret\n" );
}
__declspec(dllexport) unsigned ec_uf( int n, int which, void *os_set, int (*x86)( int ), int k )
{
    static unix_call_t call; static uint64_t args[2]; unsigned s = 0;
    if (!call) call = *(unix_call_t *)GetProcAddress( GetModuleHandleA( "ntdll.dll" ), "__wine_unix_call_dispatcher_arm64ec" );
    utable[0] = (uint64_t)uf_nothing; utable[1] = (uint64_t)uf_direct; utable[2] = (uint64_t)uf_libsystem;
    args[0] = *(uint64_t *)slot_addr( os_set ); args[1] = (uint64_t)os_set;
    for (int i = 0; i < n; i++) { if (x86) s += x86( i ); for (int j = 0; j < k; j++) s += ucall( (uint64_t)utable, which, args, call ); }
    return s;
}

__declspec(dllexport) unsigned ec_fake2( int k, int bits, void *os_set ) { unsigned s = 0; *(void **)(frame + 0x68) = os_set; x18_routine = *(void **)slot_addr( os_set ); for (int i = 0; i < k; i++) s += fake( bits, frame, kstack + sizeof(kstack) - 64, target ); return s; }
