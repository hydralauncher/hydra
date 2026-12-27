/* What hardware TSO costs native ARM64 code, the unknown of keeping it on in unix calls: each workload is timed with
 * the thread's TSO off and on. Built as an ARM64 program, so nothing is translated; it issues the Mach trap itself.
 *
 * tsowork.exe <trap>    trap: the number of thread_set_x86_64_compat on this macOS (negative), -108 on macOS 27
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

static long trap_number;
static __attribute__((noinline)) long set_tso( long on )
{
    register long x0 __asm__( "x0" ) = on;
    register long x16 __asm__( "x16" ) = trap_number;
    __asm__ volatile( "svc #0x80" : "+r" (x0) : "r" (x16) : "memory", "cc", "x1", "x2", "x3", "x17" );
    return x0;
}

static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static uint8_t *a, *b, *z; static size_t zlen; static const size_t N = 32 << 20;
static volatile uint64_t sink;

/* An LZ4 block: enough to stand for asset decompression. */
static size_t lz_pack( const uint8_t *src, size_t n, uint8_t *dst )
{
    static uint32_t table[1 << 16]; uint8_t *d = dst; size_t i = 0, anchor = 0;
    memset( table, 0xff, sizeof(table) );
    while (i + 12 < n)
    {
        uint32_t v, h, ref; size_t lit, len; uint8_t *token;
        memcpy( &v, src + i, 4 ); h = (v * 2654435761u) >> 16; ref = table[h]; table[h] = (uint32_t)i;
        if (ref == 0xffffffffu || i - ref > 65535 || memcmp( src + ref, src + i, 4 )) { i++; continue; }
        len = 4; while (i + len < n - 5 && src[ref + len] == src[i + len]) len++;
        lit = i - anchor; token = d++;
        if (lit >= 15) { size_t l = lit - 15; *token = 0xf0; while (l >= 255) { *d++ = 255; l -= 255; } *d++ = (uint8_t)l; } else *token = (uint8_t)(lit << 4);
        memcpy( d, src + anchor, lit ); d += lit;
        *d++ = (uint8_t)(i - ref); *d++ = (uint8_t)((i - ref) >> 8);
        if (len - 4 >= 15) { size_t l = len - 4 - 15; *token |= 15; while (l >= 255) { *d++ = 255; l -= 255; } *d++ = (uint8_t)l; } else *token |= (uint8_t)(len - 4);
        i += len; anchor = i;
    }
    {
        size_t lit = n - anchor; uint8_t *token = d++;
        if (lit >= 15) { size_t l = lit - 15; *token = 0xf0; while (l >= 255) { *d++ = 255; l -= 255; } *d++ = (uint8_t)l; } else *token = (uint8_t)(lit << 4);
        memcpy( d, src + anchor, lit ); d += lit;
    }
    return d - dst;
}
static size_t lz_unpack( const uint8_t *s, size_t n, uint8_t *dst )
{
    const uint8_t *end = s + n; uint8_t *d = dst;
    while (s < end)
    {
        unsigned token = *s++; size_t lit = token >> 4, len, off; const uint8_t *m;
        if (lit == 15) { unsigned c; do { c = *s++; lit += c; } while (c == 255); }
        memcpy( d, s, lit ); d += lit; s += lit;
        if (s >= end) break;
        off = s[0] | (s[1] << 8); s += 2; len = token & 15;
        if (len == 15) { unsigned c; do { c = *s++; len += c; } while (c == 255); }
        len += 4; m = d - off;
        while (len--) *d++ = *m++;
    }
    return d - dst;
}

static void w_memcpy_big(void) { memcpy( b, a, N ); }
static void w_memcpy_small(void) { for (size_t i = 0; i + 256 <= N; i += 256) memcpy( b + i, a + i, 200 ); }
static void w_swizzle(void) { uint32_t *s = (uint32_t *)a, *d = (uint32_t *)b; for (size_t i = 0; i < N / 4; i++) { uint32_t v = s[i]; d[i] = (v & 0xff00ff00) | ((v >> 16) & 0xff) | ((v & 0xff) << 16); } }
static void w_rgb_to_rgba(void) { const uint8_t *s = a; uint8_t *d = b; for (size_t i = 0; i < N / 4; i++, s += 3, d += 4) { d[0] = s[0]; d[1] = s[1]; d[2] = s[2]; d[3] = 255; } }
static void w_unpack(void) { sink = lz_unpack( z, zlen, b ); }
static int cmp( const void *x, const void *y ) { uint32_t p = *(const uint32_t *)x, q = *(const uint32_t *)y; return (p > q) - (p < q); }
static void w_sort(void) { memcpy( b, a, N / 16 ); qsort( b, N / 64, 4, cmp ); }
static uint32_t *chain;
static void w_chase(void) { uint32_t i = 0; uint64_t s = 0; for (int k = 0; k < 2000000; k++) { i = chain[i]; s += i; } sink = s; }
static void w_malloc(void) { void *p[256]; for (int r = 0; r < 4000; r++) { for (int i = 0; i < 256; i++) { p[i] = malloc( 64 + i * 8 ); memset( p[i], r, 64 ); } for (int i = 0; i < 256; i++) free( p[i] ); } }
static void w_sum(void) { uint64_t s = 0; for (size_t i = 0; i < N; i++) s += a[i]; sink = s; }
static void w_stores(void) { for (size_t i = 0; i < N; i += 8) *(uint64_t *)(b + i) = i; }
static void w_stack(void) { volatile uint64_t x[8] = {0}; for (int i = 0; i < 20000000; i++) x[i & 7] = x[(i + 3) & 7] + i; sink = x[0]; }
static void w_float(void) { float *s = (float *)a, *d = (float *)b; for (int r = 0; r < 4; r++) for (size_t i = 0; i < (1 << 20); i++) d[i] = s[i] * 1.0001f + d[i] * 0.5f; }
static volatile LONG counter;
static void w_atomic(void) { for (int i = 0; i < 20000000; i++) InterlockedIncrement( &counter ); }
static CRITICAL_SECTION cs;
static void w_lock(void) { for (int i = 0; i < 10000000; i++) { EnterCriticalSection( &cs ); counter++; LeaveCriticalSection( &cs ); } }

static double best( void (*f)(void), int tso )
{
    double m = 1e30;
    if (set_tso( tso )) { printf( "cannot switch TSO\n" ); exit( 2 ); }
    for (int i = 0; i < 9; i++) { double t = now(); f(); t = now() - t; if (t < m) m = t; }
    set_tso( 0 );
    return m;
}

int main( int argc, char **argv )
{
    static const struct { const char *name; void (*f)(void); } w[] =
    {
        { "memcpy 32 MB", w_memcpy_big }, { "memcpy 200 bytes x 131072", w_memcpy_small },
        { "pixel swizzle, 32 MB", w_swizzle }, { "RGB to RGBA, 32 MB", w_rgb_to_rgba },
        { "LZ4 unpack to 32 MB", w_unpack }, { "qsort 512K ints", w_sort }, { "pointer chase", w_chase },
        { "malloc and free", w_malloc }, { "byte sum, 32 MB", w_sum }, { "64-bit stores, 32 MB", w_stores },
        { "stack loads and stores", w_stack }, { "float mix, 4 MB x 4", w_float },
        { "atomic increment", w_atomic }, { "critical section", w_lock },
    };
    LARGE_INTEGER f; uint32_t x = 12345, n = N / 4;

    setvbuf( stdout, NULL, _IONBF, 0 );
    if (argc < 2 || !(trap_number = atol( argv[1] ))) { printf( "usage: tsowork <trap>\n" ); return 2; }
    QueryPerformanceFrequency( &f ); freq = 1e3 / f.QuadPart;
    InitializeCriticalSection( &cs );
    a = VirtualAlloc( NULL, N, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE ); b = VirtualAlloc( NULL, N, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE );
    z = VirtualAlloc( NULL, N + N / 64 + 64, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE ); chain = VirtualAlloc( NULL, N, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE );
    for (size_t i = 0; i < N; i++) { x = x * 1664525 + 1013904223; a[i] = (i & 64) ? (uint8_t)(x >> 24) : (uint8_t)(i >> 8); }
    zlen = lz_pack( a, N, z );
    if (lz_unpack( z, zlen, b ) != N || memcmp( a, b, N )) { printf( "LZ4 round trip failed\n" ); return 1; }
    for (uint32_t k = 0; k < n; k++) chain[k] = (uint32_t)(((uint64_t)k * 2654435761u + 12345) % n);
    printf( "LZ4: 32 MB packed to %.1f MB\n", zlen / 1048576.0 );
    for (unsigned i = 0; i < sizeof(w) / sizeof(w[0]); i++)
    {
        double off = best( w[i].f, 0 ), on = best( w[i].f, 1 ), off2 = best( w[i].f, 0 );
        if (off2 < off) off = off2;
        printf( "%-28s off %9.3f ms  on %9.3f ms  %+6.1f%%\n", w[i].name, off, on, (on / off - 1) * 100 );
    }
    return 0;
}
