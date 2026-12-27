/* What a call from translated code into a native Wine function costs, by how many calls a loop pass makes and by
 * whether the pass also computes with floats. Prints the minimum and the median ns of a loop pass. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <xmmintrin.h>

#define ROUNDS 11
#define PASSES 2000000
static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static int cmp( const void *a, const void *b ) { double d = *(double *)a - *(double *)b; return (d > 0) - (d < 0); }
static volatile unsigned sink; static volatile float fsink; static volatile double dsink;
static DWORD (WINAPI *volatile native)(void);
static int __attribute__((noinline)) local( int a ) { return a + 1; }
static int (*volatile plocal)( int ) = local;

#define LOOP(name, decl, body, done) static void __attribute__((noinline)) name( int n ) { decl; for (int i = 0; i < n; i++) { body; } done; }
#define N1 s += native();
#define FL f = f * 1.0001f + 1.0f;
#define DB d = d * 1.0001 + 1.0;
LOOP( int_0, unsigned s = 0, s += plocal( i ), sink = s )
LOOP( int_1, unsigned s = 0, N1, sink = s )
LOOP( int_2, unsigned s = 0, N1 N1, sink = s )
LOOP( int_4, unsigned s = 0, N1 N1 N1 N1, sink = s )
LOOP( float_0, unsigned s = 0; float f = fsink, s += plocal( i ); FL, sink = s; fsink = f )
LOOP( float_1, unsigned s = 0; float f = fsink, N1 FL, sink = s; fsink = f )
LOOP( float_2, unsigned s = 0; float f = fsink, N1 N1 FL, sink = s; fsink = f )
LOOP( float_4, unsigned s = 0; float f = fsink, N1 N1 N1 N1 FL, sink = s; fsink = f )
LOOP( float_1_1, unsigned s = 0; float f = fsink, N1 FL N1 FL, sink = s; fsink = f )
LOOP( double_1, unsigned s = 0; double d = dsink, N1 DB, sink = s; dsink = d )
LOOP( vector_1, unsigned s = 0; __m128 v = _mm_set1_ps( fsink ), N1 v = _mm_add_ps( _mm_mul_ps( v, _mm_set1_ps( 1.0001f ) ), _mm_set1_ps( 1.0f ) ), sink = s; fsink = _mm_cvtss_f32( v ) )

static void bench( const char *name, void (*run)( int ) )
{
    double t[ROUNDS];
    run( PASSES / 10 );
    for (int i = 0; i < ROUNDS; i++) { double s = now(); run( PASSES ); t[i] = (now() - s) / PASSES; }
    qsort( t, ROUNDS, sizeof(*t), cmp );
    printf( "%-34s min %7.2f  median %7.2f\n", name, t[0], t[ROUNDS / 2] ); fflush( stdout );
}

int main( int argc, char **argv )
{
    LARGE_INTEGER f; QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    native = (void *)GetProcAddress( GetModuleHandleA( "kernel32" ), argc > 1 ? argv[1] : "GetLastError" );
    if (!native) return 2;
    bench( "integer, local call", int_0 ); bench( "integer, 1 native call", int_1 );
    bench( "integer, 2 native calls", int_2 ); bench( "integer, 4 native calls", int_4 );
    bench( "float, local call", float_0 ); bench( "float, 1 native call", float_1 );
    bench( "float, 2 native calls", float_2 ); bench( "float, 4 native calls", float_4 );
    bench( "float, call, float, call", float_1_1 ); bench( "double, 1 native call", double_1 );
    bench( "packed float, 1 native call", vector_1 );
    return 0;
}
