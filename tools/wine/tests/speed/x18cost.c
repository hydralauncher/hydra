/* x18cost: what Wine's switch of the x18 handling costs around a Unix call on macOS, by the state of the thread.
 * Wine calls os_set_custom_x18_abi_enabled(0) before the Unix function and (1) after it. That function sets bit 48
 * of TPIDR_EL0 through a routine in the commpage (a restartable sequence around "msr TPIDR_EL0"). This program
 * calls the same commpage routine from native ARM64 code, off and on again, and keeps x18 itself in a register
 * meanwhile. It times the pair with hardware TSO off and on (trap -108, thread_set_x86_64_compat), with the
 * FPCR bits that FEX sets for x86 code, and for comparison a plain rewrite of TPIDR_EL0 and the TSO trap itself.
 * Build for aarch64 (a native program) and for arm64ec (native code in an x86-64 program, where FEX is loaded).
 * Prints the minimum and median ns of 11 rounds. Experimental: only for a throwaway prefix. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

#define ROUNDS 11
#define N 1000000
static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static int cmp( const void *a, const void *b ) { double d = *(double *)a - *(double *)b; return (d > 0) - (d < 0); }

static const uint64_t COMMPAGE_SET_TPIDR = 0xffff142a4ull;  /* what libsystem_kernel's function pointer holds here */

/* off and on again, n times; x18 is kept in x9 while the handling is off */
__attribute__((naked, noinline)) static void pairs( uint64_t n, uint64_t routine )
{
    __asm__( "stp x29, x30, [sp, #-48]!\n mov x29, sp\n stp x19, x20, [sp, #16]\n stp x21, x22, [sp, #32]\n"
             "mov x19, x0\n mov x20, x1\n mov x21, x18\n"
             "1: mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n and x0, x0, #0xfffeffffffffffff\n blr x20\n"
             "mrs x9, tpidr_el0\n and x0, x9, #0xfffffffffff00000\n orr x0, x0, #0x1000000000000\n blr x20\n"
             "mov x18, x21\n subs x19, x19, #1\n b.ne 1b\n"
             "ldp x21, x22, [sp, #32]\n ldp x19, x20, [sp, #16]\n ldp x29, x30, [sp], #48\n ret\n" );
}
/* the same value written back twice, n times */
__attribute__((naked, noinline)) static void rewrites( uint64_t n )
{
    __asm__( "1: mrs x9, tpidr_el0\n msr tpidr_el0, x9\n mrs x9, tpidr_el0\n msr tpidr_el0, x9\n subs x0, x0, #1\n b.ne 1b\n ret\n" );
}
__attribute__((naked, noinline)) static int64_t tso( uint64_t enable )
{
    __asm__( "mov x16, #-108\n svc #0x80\n ret\n" );
}
__attribute__((naked, noinline)) static void tso_pairs( uint64_t n )
{
    __asm__( "mov x9, x0\n 1: mov x0, #0\n mov x16, #-108\n svc #0x80\n mov x0, #1\n mov x16, #-108\n svc #0x80\n subs x9, x9, #1\n b.ne 1b\n ret\n" );
}
__attribute__((naked, noinline)) static uint64_t get_fpcr(void) { __asm__( "mrs x0, fpcr\n ret\n" ); }
__attribute__((naked, noinline)) static void set_fpcr( uint64_t v ) { __asm__( "msr fpcr, x0\n ret\n" ); }
__attribute__((naked, noinline)) static uint64_t get_tpidr(void) { __asm__( "mrs x0, tpidr_el0\n ret\n" ); }

static void run( const char *name, int which, int n )
{
    double t[ROUNDS];
    for (int r = 0; r < ROUNDS; r++)
    {
        double a = now();
        if (which == 0) pairs( n, COMMPAGE_SET_TPIDR ); else if (which == 1) rewrites( n ); else tso_pairs( n );
        t[r] = (now() - a) / n;
    }
    qsort( t, ROUNDS, sizeof(*t), cmp );
    printf( "%-52s min %7.2f  median %7.2f\n", name, t[0], t[ROUNDS / 2] ); fflush( stdout );
}

int main(void)
{
    LARGE_INTEGER f; uint64_t fpcr; int64_t r;
    QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    fpcr = get_fpcr();
    printf( "x18 handling %s, FPCR %#llx\n", (get_tpidr() >> 48) & 1 ? "on" : "off", (unsigned long long)fpcr );
    if (!((get_tpidr() >> 48) & 1)) { printf( "the x18 handling is off here: nothing to measure\n" ); return 2; }
    run( "x18 off and on, TSO off", 0, N );
    run( "TPIDR_EL0 rewritten twice, TSO off", 1, N );
    r = tso( 1 );
    printf( "switching this thread to hardware TSO: %lld\n", (long long)r );
    if (!r)
    {
        run( "x18 off and on, TSO on", 0, N );
        run( "TPIDR_EL0 rewritten twice, TSO on", 1, N );
        set_fpcr( fpcr | 6 );
        run( "x18 off and on, TSO on, FPCR bits 1 and 2 set", 0, N );
        set_fpcr( fpcr );
        run( "TSO off and on (two traps)", 2, N / 10 );
        tso( 0 );
    }
    set_fpcr( fpcr | 6 );
    run( "x18 off and on, TSO off, FPCR bits 1 and 2 set", 0, N );
    set_fpcr( fpcr );
    run( "x18 off and on, TSO off, again", 0, N );
    return 0;
}
