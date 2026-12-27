/* glcalls: what one OpenGL call costs on the way from the program to Wine's Unix library and back, without a
 * window. No context is current, so every call reaches opengl32's Unix side and returns at once there: what is left
 * is opengl32's thunk, the entry into and exit from the Unix call, and the loop. For comparison: a call to a local
 * function through a pointer, and a call into a native Wine function that makes no Unix call (GetLastError).
 * Prints the minimum and median ns per call of 11 rounds. No window is opened.
 * glcalls.exe <seconds> only repeats glGetError for that long, for a profiler. */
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
static int __attribute__((noinline)) local( int a ) { return a + 1; }
static int (*volatile plocal)( int ) = local;

#define LOOP(name, body) static void __attribute__((noinline)) name(void) { unsigned s = 0; for (int i = 0; i < CALLS; i++) { body; } sink = s; }
LOOP( l_local, s += plocal( i ) )
LOOP( l_native, s += GetLastError() )
LOOP( l_geterror, s += glGetError() )
LOOP( l_vertex, glVertex3f( i, 1.0f, 2.0f ) )
LOOP( l_bind, glBindTexture( GL_TEXTURE_2D, i & 7 ) )
LOOP( l_enable, glEnable( GL_BLEND ) )
LOOP( l_draw, glDrawArrays( GL_TRIANGLES, 0, 3 ) )
LOOP( l_mix, glBindTexture( GL_TEXTURE_2D, i & 7 ); glEnable( GL_BLEND ); glVertex3f( i, 1.0f, 2.0f ); glDrawArrays( GL_TRIANGLES, 0, 3 ) )

static void run( const char *name, void (*f)(void), int calls )
{
    double t[ROUNDS];
    f();
    for (int r = 0; r < ROUNDS; r++) { double a = now(); f(); t[r] = (now() - a) / ((double)CALLS * calls); }
    qsort( t, ROUNDS, sizeof(*t), cmp );
    printf( "%-34s min %7.2f  median %7.2f\n", name, t[0], t[ROUNDS / 2] ); fflush( stdout );
}

int main( int argc, char **argv )
{
    LARGE_INTEGER f; QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    if (argc > 1) { double end = now() + atof( argv[1] ) * 1e9; while (now() < end) l_geterror(); return 0; }
    run( "local function by pointer", l_local, 1 );
    run( "native Wine function, no Unix call", l_native, 1 );
    run( "glGetError", l_geterror, 1 );
    run( "glVertex3f", l_vertex, 1 );
    run( "glBindTexture", l_bind, 1 );
    run( "glEnable", l_enable, 1 );
    run( "glDrawArrays", l_draw, 1 );
    run( "four calls in a row, each", l_mix, 4 );
    return 0;
}
