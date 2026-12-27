/* Self-modifying code, as JIT compilers write it: every run after a change must see the new code, and unchanged code
 * must keep working. x86 only. "flush" cases call FlushInstructionCache, the others rely on x86's coherent caches.
 * Built a second time with -DMONO as mono-2.0-bdwgc.dll, whose patch function FEX handles as Mono's backpatcher:
 * run "smc.exe mono" for these cases, as they turn the detection of other writes off for the process. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#ifdef MONO
/* Mono patches call sites with a locked exchange. */
__declspec(dllexport) __attribute__((noinline)) void patch( void *p, SIZE_T value, int size )
{
#ifdef _WIN64
    if (size == 8) { __asm__ volatile( "xchgq %0, (%1)" : "+r" (value) : "r" (p) : "memory" ); return; }
#endif
    int v = value; __asm__ volatile( "xchgl %0, (%1)" : "+r" (v) : "r" (p) : "memory" );
}
#else

typedef int (*fn)(void);
typedef unsigned char u8;
#define PAGE 0x1000
#define SLOT 128
static int failed;
static HANDLE self;

static void check( const char *name, int bad, int count )
{
    printf( "%-52s %s", name, bad ? "FAILED" : "ok" );
    if (bad) { printf( " (%d of %d wrong)", bad, count ); failed = 1; }
    printf( "\n" ); fflush( stdout );
}
static double seconds(void) { LARGE_INTEGER t, f; QueryPerformanceCounter( &t ); QueryPerformanceFrequency( &f ); return (double)t.QuadPart / f.QuadPart; }
static void flush( void *p, int size ) { FlushInstructionCache( self, p, size ); }
static u8 *fresh( int pages ) { return VirtualAlloc( NULL, pages * PAGE, MEM_COMMIT, PAGE_EXECUTE_READWRITE ); }
static void put( u8 *p, int v ) { memcpy( p, &v, 4 ); }
/* mov eax, value; ret */
static void method( u8 *p, int value ) { p[0] = 0xb8; put( p + 1, value ); p[5] = 0xc3; }
static void rel( u8 *p, u8 op, u8 *to ) { p[0] = op; put( p + 1, (int)(to - (p + 5)) ); }
#define CALL(p) (((fn)(p))())

static void same_page( int use_flush )
{
    int bad = 0, n = 0, v[32]; u8 *p = fresh( 1 );
    for (int i = 0; i < 32; i++) { method( p + i * SLOT, v[i] = i ); bad += CALL( p + i * SLOT ) != i; }
    for (int r = 0; r < 600; r++)
    {
        int k = r * 7 & 31;
        put( p + k * SLOT + 1, v[k] = 1000 + r ); if (use_flush) flush( p + k * SLOT + 1, 4 );
        n++; bad += CALL( p + k * SLOT ) != v[k];
        for (int i = 0; i < 32; i += 5) n++, bad += CALL( p + i * SLOT ) != v[i];
    }
    check( use_flush ? "same page, flush" : "same page", bad, n );
}

/* The operand crosses into the next page; only the bytes of one of the pages change. */
static void across( int use_flush )
{
    int bad = 0; u8 *p = fresh( 2 ), *m = p + PAGE - 3;
    method( m, 0x01010101 );
    for (int r = 0; r < 400; r++)
    {
        u8 *at = m + 1 + (r & 3); int want;
        *(volatile u8 *)at = r * 3 + 1; if (use_flush) flush( at, 1 );
        memcpy( &want, m + 1, 4 ); bad += CALL( m ) != want;
    }
    check( use_flush ? "instruction across pages, flush" : "instruction across pages", bad, 400 );
}

/* One function with branches over three pages. The last part changes; both ways through it stay right. */
static void long_function( int use_flush )
{
    int bad = 0; u8 *p = fresh( 3 ), *q = p; static volatile int which;
#ifdef _WIN64
    *q++ = 0x48; *q++ = 0xb8; { volatile int *w = &which; memcpy( q, &w, 8 ); } q += 8; *q++ = 0x8b; *q++ = 0x00;
#else
    *q++ = 0xa1; { volatile int *w = &which; memcpy( q, &w, 4 ); } q += 4;
#endif
    *q++ = 0x85; *q++ = 0xc0; *q++ = 0x0f; rel( q, 0x85, p + PAGE + 64 ); q += 5; /* test eax,eax; jnz */
    rel( q, 0xe9, p + 2 * PAGE + 64 );
    method( p + PAGE + 64, 1 ); method( p + 2 * PAGE + 64, 2 );
    for (int r = 0; r < 400; r++)
    {
        u8 *at = p + (r & 1 ? PAGE : 2 * PAGE) + 65; int a = r | 1, b = r & 1 ? r - 1 : r;
        put( at, r ); if (use_flush) flush( at, 4 );
        if (!r) a = 1;
        else if (!(r & 1)) a = r - 1;
        which = 1; bad += CALL( p ) != a; which = 0; bad += CALL( p ) != b;
    }
    check( use_flush ? "function over three pages, flush" : "function over three pages", bad, 800 );
}

/* Callers on other pages reach the callee through direct calls, which FEX links. Then the calls change target. */
static void links( int use_flush )
{
    int bad = 0; u8 *p = fresh( 4 );
    method( p, 1 ); method( p + 256, 7 );
    for (int i = 1; i < 4; i++) { rel( p + i * PAGE, 0xe8, p ); p[i * PAGE + 5] = 0xc3; }
    for (int r = 0; r < 300; r++)
    {
        put( p + 1, r ); if (use_flush) flush( p, 6 );
        for (int i = 1; i < 4; i++) bad += CALL( p + i * PAGE ) != r;
        u8 *c = p + (1 + r % 3) * PAGE;
        rel( c, 0xe8, p + 256 ); if (use_flush) flush( c, 5 );
        bad += CALL( c ) != 7;
        rel( c, 0xe8, p ); if (use_flush) flush( c, 5 );
        bad += CALL( c ) != r;
    }
    check( use_flush ? "direct calls between pages, flush" : "direct calls between pages", bad, 1500 );
}

/* The same bytes are entered at two places, so two translations hold them. */
static void two_entries( int use_flush )
{
    int bad = 0; u8 *p = fresh( 1 );
    p[0] = 0x90; p[1] = 0x90; method( p + 2, 1 );
    for (int r = 0; r < 400; r++)
    {
        if (r & 1) bad += CALL( p + 2 ) != (r ? r - 1 : 1);
        put( p + 3, r ); if (use_flush) flush( p + 3, 4 );
        bad += CALL( p ) != r; bad += CALL( p + 2 ) != r;
    }
    check( use_flush ? "two entries to one code, flush" : "two entries to one code", bad, 1000 );
}

static volatile LONG published, stop, turn; static u8 *shared; static int thread_flush;
static DWORD WINAPI writer( void *arg )
{
    for (int r = 1; r <= 3000; r++)
    {
        *(volatile LONG *)(shared + 4) = r; if (thread_flush) flush( shared + 4, 4 );
        InterlockedExchange( &published, r );
        for (volatile int i = 0; i < r % 200; i++) ;
    }
    stop = 1; return 0;
}
static DWORD WINAPI reader( void *arg )
{
    int bad = 0;
    while (!stop) { int min = published, got = CALL( shared + 3 ); bad += got < min; bad += CALL( shared + 256 ) != 5; }
    bad += CALL( shared + 3 ) != 3000; return bad;
}
static void other_thread( int use_flush )
{
    HANDLE t[5]; int bad = 0; DWORD code;
    shared = fresh( 1 ); method( shared + 3, 0 ); method( shared + 256, 5 ); published = stop = 0; thread_flush = use_flush;
    for (int i = 0; i < 4; i++) t[i] = CreateThread( NULL, 0, reader, NULL, 0, NULL );
    t[4] = CreateThread( NULL, 0, writer, NULL, 0, NULL );
    WaitForMultipleObjects( 5, t, TRUE, INFINITE );
    for (int i = 0; i < 4; i++) { GetExitCodeThread( t[i], &code ); bad += code; }
    check( use_flush ? "written by another thread, flush" : "written by another thread", bad, 3000 );
}

/* A thread calls code until another one, at about the time it is translated, replaces the jump that it starts with.
 * With "running", the jump is to itself. FEX can't do that: a loop inside one block only ends by itself. */
static DWORD WINAPI spinner( void *arg )
{
    int v; double end = seconds() + 1;
    InterlockedExchange( &turn, 1 );
    while (!(v = CALL( arg )) && seconds() < end) ;
    return v;
}
static void spin( int use_flush, int running )
{
    int bad = 0, r; u8 *p = fresh( 64 );
    for (r = 0; r < 600 && !bad; r++)
    {
        u8 *m = p + (r & 63) * PAGE + (r >> 6) * 64; HANDLE t; DWORD code = 0;
        turn = 0; m[0] = 0xeb; m[1] = running ? 0xfe : 0x06; method( m + 2, r + 1 ); method( m + 8, 0 );
        t = CreateThread( NULL, 0, spinner, m, 0, NULL );
        while (!turn) YieldProcessor();
        for (volatile int i = 0; i < r * 25; i++) ;
        *(volatile SHORT *)m = 0x9090; if (use_flush) flush( m, 2 );
        if (WaitForSingleObject( t, 2000 )) bad++, TerminateThread( t, 0 );
        else { GetExitCodeThread( t, &code ); bad += code != r + 1; }
        CloseHandle( t );
    }
    check( running ? "running loop replaced" : use_flush ? "jump replaced while it is translated, flush" : "jump replaced while it is translated", bad, r );
}

/* The callee changes the code its caller returns to. */
static u8 *return_to; static volatile LONG in_callee, go_on; static int return_flush, return_value;
static void WINAPI change_return( void ) { put( return_to, ++return_value ); if (return_flush) flush( return_to, 4 ); }
static void WINAPI wait_return( void ) { in_callee = 1; while (!go_on) YieldProcessor(); }
static void emit_caller( u8 *p, void *callee )
{
#ifdef _WIN64
    memcpy( p, "\x48\x83\xec\x28\x48\xb8", 6 ); memcpy( p + 6, &callee, 8 ); p += 14; *p++ = 0xff; *p++ = 0xd0;
    return_to = p + 1; *p++ = 0xb8; put( p, 0 ); p += 4; memcpy( p, "\x48\x83\xc4\x28\xc3", 5 );
#else
    *p++ = 0xb8; memcpy( p, &callee, 4 ); p += 4; *p++ = 0xff; *p++ = 0xd0;
    return_to = p + 1; *p++ = 0xb8; put( p, 0 ); p[4] = 0xc3;
#endif
}
static DWORD WINAPI returner( void *arg ) { return CALL( arg ); }
static void return_path( int use_flush )
{
    int bad = 0; u8 *p = fresh( 1 );
    return_flush = use_flush; return_value = 0; emit_caller( p, change_return );
    for (int r = 1; r <= 300; r++) { int v = CALL( p ); if (v != r) bad++, printf( "one thread: %d instead of %d\n", v, r ); }
    p = fresh( 2 ); emit_caller( p, wait_return );
    rel( p + PAGE, 0xe9, p ); /* thread two gets here through a link */
    for (int r = 1; r <= 100; r++)
    {
        DWORD code; HANDLE t; in_callee = go_on = 0;
        if (r == 1) { go_on = 1; CALL( p + PAGE ); in_callee = go_on = 0; }
        t = CreateThread( NULL, 0, returner, p + PAGE, 0, NULL );
        while (!in_callee) YieldProcessor();
        put( return_to, r * 5 ); if (use_flush) flush( return_to, 4 );
        go_on = 1; WaitForSingleObject( t, INFINITE ); GetExitCodeThread( t, &code ); CloseHandle( t );
        if (code != r * 5) bad++, printf( "two threads: %lu instead of %d\n", code, r * 5 );
    }
    check( use_flush ? "caller changed during the call, flush" : "caller changed during the call", bad, 400 );
}

/* Written through a view that is not executable: only the flush tells. */
static void second_mapping(void)
{
    HANDLE s = CreateFileMappingW( INVALID_HANDLE_VALUE, NULL, PAGE_EXECUTE_READWRITE, 0, 2 * PAGE, NULL );
    u8 *w = MapViewOfFile( s, FILE_MAP_WRITE, 0, 0, 0 ), *x = MapViewOfFile( s, FILE_MAP_READ | FILE_MAP_EXECUTE, 0, 0, 0 );
    int bad = 0;
    if (!w || !x) { check( "second mapping: no views", 1, 1 ); return; }
    method( w, 0 ); method( w + 512, 9 ); method( w + PAGE - 3, 0 );
    for (int r = 1; r < 400; r++)
    {
        put( w + 1, r ); flush( x + 1, 4 ); bad += CALL( x ) != r;
        put( w + PAGE - 2, r * 3 ); flush( x + PAGE - 2, 4 ); bad += CALL( x + PAGE - 3 ) != r * 3;
        bad += CALL( x + 512 ) != 9;
    }
    check( "written through a second mapping, flush", bad, 1200 );
}

/* Never writable and executable at once, and memory that is freed and used again. */
static void protection(void)
{
    int bad = 0; u8 *p = fresh( 2 ); DWORD old;
    for (int r = 1; r < 300; r++)
    {
        VirtualProtect( p, PAGE, PAGE_READWRITE, &old ); method( p, r ); VirtualProtect( p, PAGE, PAGE_EXECUTE_READ, &old );
        flush( p, 6 ); bad += CALL( p ) != r;
    }
    for (int r = 1; r < 300; r++)
    {
        VirtualFree( p, 0, MEM_RELEASE ); p = VirtualAlloc( p, 2 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE );
        if (!p) p = fresh( 2 );
        method( p, r ); bad += CALL( p ) != r;
    }
    check( "protection changes, memory used again", bad, 600 );
}

/* Code that was invalid becomes valid and back. */
static LONG CALLBACK illegal( EXCEPTION_POINTERS *e )
{
    static u8 *stub; CONTEXT *c = e->ContextRecord;
    if (e->ExceptionRecord->ExceptionCode != EXCEPTION_ILLEGAL_INSTRUCTION) return EXCEPTION_CONTINUE_SEARCH;
    if (!stub) { stub = fresh( 1 ); method( stub, -1 ); }
#ifdef _WIN64
    c->Rip = (ULONG_PTR)stub;
#else
    c->Eip = (ULONG_PTR)stub;
#endif
    return EXCEPTION_CONTINUE_EXECUTION;
}
static void invalid_code( int use_flush )
{
    int bad = 0; u8 *p = fresh( 1 ); void *h = AddVectoredExceptionHandler( 1, illegal );
    for (int r = 0; r < 100; r++)
    {
        p[0] = 0x0f; p[1] = 0x0b; if (use_flush) flush( p, 2 ); bad += CALL( p ) != -1;
        method( p, r ); if (use_flush) flush( p, 6 ); bad += CALL( p ) != r;
    }
    RemoveVectoredExceptionHandler( h );
    check( use_flush ? "invalid code made valid, flush" : "invalid code made valid", bad, 200 );
}

/* Unchanged code flushed all the time, whole process included. */
static void unchanged(void)
{
    int bad = 0; u8 *p = fresh( 1 );
    method( p, 5 );
    for (int r = 0; r < 300; r++) { flush( p, PAGE ); bad += CALL( p ) != 5; if (r % 50 == 0) FlushInstructionCache( self, NULL, 0 ); }
    put( p + 1, 6 ); FlushInstructionCache( self, NULL, 0 ); bad += CALL( p ) != 6;
    check( "flush without a change", bad, 301 );
}

static void (*patch)( void *, SIZE_T, int );
static void patch4( void *p, int value ) { patch( p, (unsigned int)value, 4 ); }
static DWORD WINAPI mono_writer( void *arg )
{
    for (int r = 1; r <= 3000; r++) { patch4( shared + 4, r ); InterlockedExchange( &published, r ); for (volatile int i = 0; i < r % 200; i++) ; }
    stop = 1; return 0;
}
static void mono(void)
{
    HMODULE m = LoadLibraryA( "mono-2.0-bdwgc.dll" ); int bad = 0, n = 0, v[32]; u8 *p = fresh( 3 ); HANDLE t[5]; DWORD code; double at;
    if (!m) { check( "mono-2.0-bdwgc.dll missing", 1, 1 ); return; }
    patch = (void *)GetProcAddress( m, "patch" );
    for (int i = 0; i < 32; i++) { method( p + i * SLOT + 3, v[i] = i ); bad += CALL( p + i * SLOT + 3 ) != i; }
    for (int r = 0; r < 3000; r++)
    {
        int k = r * 7 & 31; patch4( p + k * SLOT + 4, v[k] = r + 100 );
        for (int i = 0; i < 32; i++) n++, bad += CALL( p + i * SLOT + 3 ) != v[i];
    }
    check( "backpatcher, same page", bad, n );
    bad = 0; method( p + 2 * PAGE - 3, 1 );
    for (int r = 0; r < 1000; r++) { patch4( p + 2 * PAGE - 2, r ); bad += CALL( p + 2 * PAGE - 3 ) != r; }
    check( "backpatcher, across pages", bad, 1000 );
    bad = 0; rel( p + PAGE + 3, 0xe8, p + 3 ); p[PAGE + 8] = 0xc3;
    for (int r = 0; r < 1000; r++)
    {
        int k = r & 31; patch4( p + PAGE + 4, (int)(p + k * SLOT + 3 - (p + PAGE + 8)) );
        bad += CALL( p + PAGE + 3 ) != v[k];
    }
    check( "backpatcher, call to another method", bad, 1000 );
#ifdef _WIN64
    bad = 0; { u8 *q = p + PAGE + 512; q[6] = 0x48; q[7] = 0xb8; memset( q + 8, 0, 8 ); q[16] = 0xc3;
    for (long long r = 1; r < 1000; r++) { long long a = r * 0x100000001; patch( q + 8, a, 8 ); bad += ((long long (*)(void))(q + 6))() != a; } }
    check( "backpatcher, 8 bytes", bad, 999 );
#endif
    bad = 0; shared = fresh( 1 ); method( shared + 3, 0 ); method( shared + 256, 5 ); published = stop = 0;
    for (int i = 0; i < 4; i++) t[i] = CreateThread( NULL, 0, reader, NULL, 0, NULL );
    t[4] = CreateThread( NULL, 0, mono_writer, NULL, 0, NULL ); WaitForMultipleObjects( 5, t, TRUE, INFINITE );
    for (int i = 0; i < 4; i++) { GetExitCodeThread( t[i], &code ); bad += code; }
    check( "backpatcher in another thread", bad, 3000 );
    at = seconds(); for (int r = 0; r < 3000; r++) { patch4( p + 4, r ); for (int i = 0; i < 32; i++) CALL( p + i * SLOT + 3 ); }
    printf( "backpatch, then run 32 methods of the page: %.0f ns\n", (seconds() - at) / 3000 * 1e9 );
}

int main( int argc, char **argv )
{
    self = GetCurrentProcess();
    if (argc > 1 && !strcmp( argv[1], "mono" )) { mono(); return failed; }
#define RUN(name, ...) if (argc < 2 || !strcmp( argv[1], #name )) name( __VA_ARGS__ )
    for (int f = 0; f < 2; f++)
    {
        RUN( same_page, f ); RUN( across, f ); RUN( long_function, f ); RUN( links, f ); RUN( two_entries, f ); RUN( other_thread, f );
        RUN( spin, f, 0 ); RUN( return_path, f ); RUN( invalid_code, f );
    }
    if (argc > 1 && !strcmp( argv[1], "running" )) spin( 0, 1 );
    RUN( second_mapping ); RUN( protection ); RUN( unchanged );
    return failed;
}
#endif
