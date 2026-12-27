/* What a Unix call costs when x86 code makes it, step by step.
 *
 * ladder.exe (x86_64) loads ecdll.dll (ARM64EC, native) and times, per call, min and median of repeated rounds:
 *   no argument: x86 -> empty native function, -> GetLastError, -> glGetError (a real Unix call that returns at once),
 *                native loops of the same, with hardware TSO and FPCR bits under the test's control
 *   ladder.exe <address of os_set_custom_x18_abi_enabled in this process, hex>:
 *                the real x18 switch 1 to 256 times per x86 call, and an imitation of Wine's Unix call dispatcher
 *                with no x18 switch, the commpage routine called directly, the switch through libsystem_kernel, and
 *                the instruction sequence of the experimental patch tools/wine/patches/x18-direct
 * The address: libsystem_kernel is at another place in a Wine process than in a plain one. Take the function's offset
 * from "nm -arch arm64e" or dlsym in a plain program, and the start of libsystem_kernel's __TEXT from vmmap of a
 * running Wine process of the same runtime.
 *
 * Result on an M4 Pro, macOS 27.3, runtime next9, FEX_TSOINUNIXCALLS=1 (Mac in use): x86 -> glGetError 50 ns, native
 * loop 9 ns; the imitation with the switch through libsystem_kernel 41 ns, called directly 9 to 10 ns.
 *
 * Build: arm64ec-w64-mingw32-clang -O2 -w -march=armv8.3-a -shared -o ecdll.dll ecdll.c -lopengl32 -lntdll
 *        x86_64-w64-mingw32-clang -O2 -w -o ladder.exe ladder.c -lopengl32
 */
#include <windows.h>
#include <GL/gl.h>
#include <stdio.h>
#include <stdlib.h>
#define ROUNDS 11
#define CALLS 1000000
static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static int cmp( const void *a, const void *b ) { double d = *(double *)a - *(double *)b; return (d > 0) - (d < 0); }
static volatile unsigned sink;
static int (*volatile ec_empty)( int ), (*volatile ec_pair)( int ); static unsigned (*volatile ec_mode)( int, int ); static unsigned long (*volatile ec_fpcr)(void); static int mode; static void f_mode(void) { sink = ec_mode( CALLS, mode ); }
static int __attribute__((noinline)) local( int a ) { return a + 1; }
static int K; static unsigned (*volatile fq)( int ); static void f_q(void) { unsigned s = 0; for (int i = 0; i < CALLS / K; i++) s += fq( K ); sink = s; }
static unsigned (*volatile ec_realk)( int, void * ); static void *os_set; static void f_real(void) { unsigned s = 0; for (int i = 0; i < CALLS / K; i++) s += ec_realk( K, os_set ); sink = s; }
static unsigned (*volatile ec_fake)( int, int ); static int bits; static void f_fake(void) { unsigned s = 0; for (int i = 0; i < CALLS / K; i++) s += ec_fake( K, bits ); sink = s; }
static unsigned (*volatile ec_glk)( int ), (*volatile ec_sysk)( int ), (*volatile ec_pairk)( int ), (*volatile fk)( int ); static void f_k(void) { unsigned s = 0; for (int i = 0; i < CALLS / K; i++) s += fk( K ); sink = s; }
static unsigned (*volatile ec_gl1)( int ), (*volatile ec_gl4)( int ); static unsigned (*volatile ec_gl)( int ), (*volatile ec_native)( int );
#define LOOP(name, body) static void __attribute__((noinline)) name(void) { unsigned s = 0; for (int i = 0; i < CALLS; i++) { body; } sink = s; }
LOOP( l_empty, s += ec_empty( i ) )
LOOP( l_pair, s += ec_pair( i ) )
LOOP( l_gl, s += glGetError() )
LOOP( l_gl1, s += ec_gl1( i ) )
LOOP( l_gl4, s += ec_gl4( i ) )
LOOP( l_last, s += GetLastError() )
static void f_ecgl(void) { sink = ec_gl( CALLS ); }
static void f_ecnative(void) { sink = ec_native( CALLS ); }
static void run( const char *name, void (*f)(void) )
{
    double t[ROUNDS]; f();
    for (int r = 0; r < ROUNDS; r++) { double a = now(); f(); t[r] = (now() - a) / CALLS; }
    qsort( t, ROUNDS, sizeof(*t), cmp );
    printf( "%-58s min %7.2f  median %7.2f\n", name, t[0], t[ROUNDS / 2] ); fflush( stdout );
}
int main( int argc, char **argv )
{
    LARGE_INTEGER f; HMODULE m = LoadLibraryA( "ecdll.dll" ); QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    if (!m) { printf( "no ecdll.dll: %lu\n", GetLastError() ); return 2; }
    ec_empty = (void *)GetProcAddress( m, "ec_empty" ); ec_pair = (void *)GetProcAddress( m, "ec_pair" );
    ec_gl1 = (void *)GetProcAddress( m, "ec_gl1" ); ec_gl4 = (void *)GetProcAddress( m, "ec_gl4" );
    ec_mode = (void *)GetProcAddress( m, "ec_mode" ); ec_fpcr = (void *)GetProcAddress( m, "ec_fpcr" );
    ec_fake = (void *)GetProcAddress( m, "ec_fake" ); ec_realk = (void *)GetProcAddress( m, "ec_realk" );
    ec_glk = (void *)GetProcAddress( m, "ec_glk" ); ec_sysk = (void *)GetProcAddress( m, "ec_sysk" ); ec_pairk = (void *)GetProcAddress( m, "ec_pairk" );
    ec_gl = (void *)GetProcAddress( m, "ec_gl" ); ec_native = (void *)GetProcAddress( m, "ec_native" );
    if (!ec_empty || !ec_pair || !ec_gl || !ec_native) { printf( "exports missing\n" ); return 2; }
    if (argc > 1) { char name[80]; os_set = (void *)_strtoui64( argv[1], NULL, 16 );
      run( "x86 code calls an empty native function", l_empty ); run( "x86 code calls glGetError", l_gl );
      for (int k = 1; k <= 256; k *= 4) { K = k; sprintf( name, "x86 calls native, %d real x18 off and on, each", K ); run( name, f_real ); }
      { unsigned (*f2)( int, int, void * ) = (void *)GetProcAddress( m, "ec_fake2" ); static const int ks[] = { 1, 2, 4, 16, 256 };
        for (int w = 0; w < 4; w++) for (int c = 0; c < 5; c++) { double t[ROUNDS]; int k = ks[c], bits = w == 0 ? 23 : w == 1 ? 31 : w == 2 ? 63 : 95;
          for (int r = 0; r < ROUNDS; r++) { double b = now(); unsigned s2 = 0; for (int i = 0; i < CALLS / k; i++) s2 += f2( k, bits, os_set ); sink = s2; t[r] = (now() - b) / CALLS; }
          qsort( t, ROUNDS, sizeof(*t), cmp ); printf( "x86 calls native, %3d imitated Unix calls, %-30s each: min %7.2f  median %7.2f\n", k, w == 0 ? "no x18 switch" : w == 1 ? "x18 switched directly" : w == 2 ? "x18 switched through libsystem" : "x18 switched as in the patch", t[0], t[ROUNDS / 2] ); fflush( stdout ); } }
      return 0; }
    run( "x86 code calls an empty native function", l_empty );
    run( "x86 code calls a native function that switches x18", l_pair );
    run( "x86 code calls GetLastError", l_last );
    run( "x86 code calls glGetError", l_gl );
    run( "x86 code calls a native function that calls glGetError", l_gl1 );
    run( "x86 code calls a native function with 4 glGetError", l_gl4 );
    run( "native code in this program calls glGetError", f_ecgl );
    run( "native code in this program calls GetLastError", f_ecnative );
    { static const int ks[] = { 1, 2, 4, 16, 256 }; char name[80]; const char *what[] = { "glGetError", "system call", "x18 switch" };
      for (int w = 0; w < 3; w++) for (int i = 0; i < 5; i++) { K = ks[i]; fk = w == 0 ? ec_glk : w == 1 ? ec_sysk : ec_pairk;
          sprintf( name, "x86 calls native function with %d %s, each", K, what[w] ); run( name, f_k ); } }
    { static const int bs[] = { 0, 1, 2, 4, 8, 16, 31 }; char name[80];
      for (int i = 0; i < 7; i++) for (int k = 1; k <= 256; k *= 256) { K = k; bits = bs[i]; sprintf( name, "x86 calls native, %d imitated dispatcher, parts %d, each", K, bits ); run( name, f_fake ); } }
    if (argc > 1) { char name[80]; os_set = (void *)_strtoui64( argv[1], NULL, 16 );
      for (int k = 1; k <= 256; k *= 4) { K = k; sprintf( name, "x86 calls native, %d real x18 off and on, each", K ); run( name, f_real ); } }
    printf( "FPCR seen by native code called from x86 code: %#lx\n", ec_fpcr() );
    { static const struct { int m; const char *n; } modes[] = {
        { 0, "native loop of glGetError, TSO off" }, { 1, "native loop of glGetError, TSO on" },
        { 4 | 2, "native loop, only FPCR set and cleared, TSO off" }, { 4 | 2 | 1, "native loop, only FPCR set and cleared, TSO on" },
        { 2, "native loop, FPCR set and cleared + glGetError, TSO off" }, { 2 | 1, "native loop, FPCR set and cleared + glGetError, TSO on" },
        { 8, "native loop of glGetError, FPCR bits set, TSO off" }, { 8 | 1, "native loop of glGetError, FPCR bits set, TSO on" } };
      for (int i = 0; i < 8; i++) { mode = modes[i].m; run( modes[i].n, f_mode ); } }
    return 0;
}
