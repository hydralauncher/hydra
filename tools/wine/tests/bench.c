/* Costs that a game's main thread pays, without a window: kernel objects, and code that a JIT such as Mono's writes
 * and changes. Prints the median ns of an operation. Build it for x86_64, i686 and aarch64 to compare. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define ROUNDS 9
static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static int cmp( const void *a, const void *b ) { double d = *(double *)a - *(double *)b; return (d > 0) - (d < 0); }
static void bench( const char *name, void (*run)( int ), int count )
{
    double t[ROUNDS];
    run( count / 10 + 1 );
    for (int i = 0; i < ROUNDS; i++) { double s = now(); run( count ); t[i] = (now() - s) / count; }
    qsort( t, ROUNDS, sizeof(*t), cmp );
    printf( "%-34s %10.1f\n", name, t[ROUNDS / 2] ); fflush( stdout );
}

static HANDLE sem, ping, pong, event;
static void create_close( int n ) { while (n--) CloseHandle( CreateSemaphoreW( NULL, 0, 1, NULL ) ); }
static void release_wait( int n ) { while (n--) { ReleaseSemaphore( sem, 1, NULL ); WaitForSingleObject( sem, INFINITE ); } }
static void life( int n )
{
    while (n--) { HANDLE s = CreateSemaphoreW( NULL, 0, 1, NULL ); ReleaseSemaphore( s, 1, NULL ); WaitForSingleObject( s, INFINITE ); CloseHandle( s ); }
}
static void poll_empty( int n ) { while (n--) WaitForSingleObject( sem, 0 ); }
static void set_wait( int n ) { while (n--) { SetEvent( event ); WaitForSingleObject( event, INFINITE ); } }
static DWORD WINAPI echo( void *arg ) { for (;;) { WaitForSingleObject( ping, INFINITE ); ReleaseSemaphore( pong, 1, NULL ); } }
static void ping_pong( int n ) { while (n--) { ReleaseSemaphore( ping, 1, NULL ); WaitForSingleObject( pong, INFINITE ); } }
static void alert( int n ) { static LONG v; LONG c = 1; while (n--) { LARGE_INTEGER z = {0}; WaitOnAddress( &v, &c, 4, 0 ); WakeByAddressSingle( &v ); } }

/* A function of 24 additions that returns value + 24 */
#ifdef __aarch64__
#define FN_SIZE 128
static void emit( unsigned char *p, int value )
{
    unsigned int *c = (unsigned int *)p; int i = 0;
    c[i++] = 0x52800000 | (value & 0xffff) << 5; c[i++] = 0x72a00000 | ((unsigned)value >> 16) << 5;
    for (int k = 0; k < 24; k++) c[i++] = 0x11000400;
    c[i++] = 0xd65f03c0;
    FlushInstructionCache( GetCurrentProcess(), p, FN_SIZE );
}
static void patch( unsigned char *p, int value ) { emit( p, value ); }
#else
#define FN_SIZE 128
static void patch( unsigned char *p, int value ) { *(volatile int *)(p + 1) = value; }
static void emit( unsigned char *p, int value )
{
    p[0] = 0xb8; memcpy( p + 1, &value, 4 ); p += 5;
    for (int k = 0; k < 24; k++, p += 3) memcpy( p, "\x83\xc0\x01", 3 ); /* add eax, 1 */
    *p = 0xc3;
}
#endif
typedef int (*fn)(void);
static unsigned char *code;
#define CODE_SIZE 0x100000
static int bad;
/* Mono: append methods to a chunk whose earlier methods run all the time. */
static void jit_append( int n )
{
    static int at; static int value;
    while (n--)
    {
        if (at + FN_SIZE > CODE_SIZE) at = 0;
        emit( code + at, ++value ); bad += ((fn)(code + at))() != value + 24;
        if (at) bad += ((fn)(code + at - FN_SIZE))() == 0;
        at += FN_SIZE;
    }
}
/* Change a constant in one method (as patching a call site does), run it. */
static void jit_patch( int n ) { while (n--) { patch( code, n ); bad += ((fn)code)() != n + 24; } }
/* The same with 31 methods of that page running after each change. */
static void jit_patch_hot_page( int n )
{
    while (n--) { patch( code, n ); for (int i = 0; i < 32; i++) bad += ((fn)(code + i * FN_SIZE))() == 0x7fffffff; }
}
/* 32 methods through pointers, code unchanged: what remains is the cost of indirect calls. */
static void jit_call( int n ) { for (int i = 0; i < n; i++) bad += ((fn)(code + (i & 31) * FN_SIZE))() == 0x7fffffff; }
/* Data in the page of running code: false sharing between data and code. */
static void data_near_code( int n ) { while (n--) { *(volatile int *)(code + CODE_SIZE - 64) = n; bad += ((fn)(code + CODE_SIZE - 0x400))() == 0x7fffffff; } }

struct node { struct node *next; int v[14]; };
static struct node *list;
static volatile int sink;
static void chase( int n ) { struct node *p = list; int s = 0; while (n--) { s += p->v[0]; p->v[1] = s; p = p->next; } sink = s; }
static int f1( int a ) { return a + 1; } static int f2( int a ) { return a ^ 3; } static int f3( int a ) { return a - 1; } static int f4( int a ) { return a * 3; }
static int (*volatile vtable[4])( int ) = { f1, f2, f3, f4 };
static void vcall( int n ) { int a = 0; for (int i = 0; i < n; i++) a = vtable[(a ^ i) & 3]( a ); sink = a; }

int main(void)
{
    LARGE_INTEGER f; QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    sem = CreateSemaphoreW( NULL, 0, 1, NULL ); event = CreateEventW( NULL, FALSE, FALSE, NULL );
    ping = CreateSemaphoreW( NULL, 0, 1, NULL ); pong = CreateSemaphoreW( NULL, 0, 1, NULL );
    CloseHandle( CreateThread( NULL, 0, echo, NULL, 0, NULL ) );
    bench( "semaphore create+close", create_close, 3000 );
    bench( "semaphore release+wait", release_wait, 3000 );
    bench( "semaphore create..close, all four", life, 2000 );
    bench( "semaphore wait, timeout 0", poll_empty, 3000 );
    bench( "event set+wait", set_wait, 3000 );
    bench( "semaphore round trip to a thread", ping_pong, 1000 );
    bench( "WaitOnAddress, no wait + wake", alert, 100000 );
    code = VirtualAlloc( NULL, CODE_SIZE, MEM_COMMIT, PAGE_EXECUTE_READWRITE );
    bench( "JIT: append a method, run it", jit_append, 2000 );
    for (int i = 0; i < CODE_SIZE / FN_SIZE; i++) emit( code + i * FN_SIZE, i );
    bench( "JIT: patch a method, run it", jit_patch, 500 );
    bench( "JIT: patch, run 32 of the page", jit_patch_hot_page, 200 );
    bench( "JIT: indirect call, no change", jit_call, 300000 );
    bench( "JIT: write data beside code, run", data_near_code, 500 );
    list = malloc( 4096 * sizeof(*list) );
    for (int i = 0; i < 4096; i++) list[i].next = &list[(i * 1237 + 1) & 4095];
    bench( "load, store, follow pointer", chase, 1000000 );
    bench( "virtual call, changing target", vcall, 1000000 );
    if (bad) printf( "FAILED: %d wrong results\n", bad );
    return bad != 0;
}
