/* Mono gives the calls it compiled their final target when they first run: its code calls with
 * "mov r11, imm64; call r11" (64-bit) or "call rel32" (32-bit), and a function of mono-2.0-bdwgc.dll writes the new
 * target over the immediate with an xchg. FEX finds that function by its first write to translated code and from then
 * on handles its writes itself; with FEX_MONOCALLREPATCH it changes the translations in place instead of dropping
 * them. This checks that every way a call is patched ends in the right target being called.
 *
 * monopatch.exe [n [m]]  checks (n patches in the long loops, default 100000; m new functions to make the translator
 *                       take a new code buffer, default 600000), then times; exit code 1 if a check fails
 *
 * The folder of the program must hold mono-2.0-bdwgc.dll, built from this file with -DMONO.
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef MONO
/* Stands for Mono's mono_arch_patch_callsite: void mono_patch( void *site, size_t value ) */
#ifdef _WIN64
__asm__( ".text\n.globl mono_patch\n.p2align 4\nmono_patch:\n\txchgq %rdx, (%rcx)\n\tret\n" );
#else
__asm__( ".text\n.globl _mono_patch\n.p2align 4\n_mono_patch:\n\tmovl 4(%esp), %ecx\n\tmovl 8(%esp), %edx\n\txchgl %edx, (%ecx)\n\tret\n" );
#endif
BOOL WINAPI DllMain( HINSTANCE inst, DWORD reason, void *reserved ) { return TRUE; }
#else

typedef int (*fn1)( int );
#ifdef _WIN64
static void (*mono_patch)( void *site, size_t value );
#else
static void (__cdecl *mono_patch)( void *site, size_t value );
#endif
static unsigned char *code, *at;
static int failed, verbose;

static void check( const char *what, long long got, long long want )
{
    if (got != want) { printf( "FAIL %s: got %lld, want %lld\n", what, got, want ); failed = 1; }
    else if (verbose) printf( "ok   %s\n", what );
}
static void bytes( const char *b, int n ) { memcpy( at, b, n ); at += n; }
#define B( s ) bytes( s, sizeof(s) - 1 )
static void imm32( int v ) { memcpy( at, &v, 4 ); at += 4; }
static void immptr( const void *p ) { memcpy( at, &p, sizeof(p) ); at += sizeof(p); }
static unsigned char *begin(void) { at = (unsigned char *)(((ULONG_PTR)at + 15) & ~(ULONG_PTR)15); return at; }

/* int f(int): returns value */
static unsigned char *emit_const( int value ) { unsigned char *f = begin(); B( "\xb8" ); imm32( value ); B( "\xc3" ); return f; }

/* A call the way Mono emits it, with the field that is patched at an address that is a multiple of its size plus
 * misalign. Returns the function; *site is the field, *add the immediate of the add after the call, and *second
 * another way in that shares the call (NULL: none wanted).
 *   f(x) = target(x) + 1000 */
static unsigned char *emit_call( const unsigned char *target, int misalign, unsigned char **site, unsigned char **add,
                                 unsigned char **second )
{
    unsigned char *f = begin(), *call, *jump = NULL;
#ifdef _WIN64
    B( "\x48\x83\xec\x28" );                    /* sub rsp, 0x28 */
    while (((ULONG_PTR)at + 2 - misalign) & 7) B( "\x90" );
    call = at;
    B( "\x49\xbb" ); *site = at; immptr( target ); /* mov r11, target */
    B( "\x41\xff\xd3" );                        /* call r11 */
    B( "\x05" ); *add = at; imm32( 1000 );      /* add eax, 1000 */
    B( "\x48\x83\xc4\x28\xc3" );                /* add rsp, 0x28; ret */
    if (second)
    {
        *second = begin();
        B( "\x48\x83\xec\x28\xe9" ); jump = at; at += 4; /* sub rsp, 0x28; jmp call */
    }
#else
    while (((ULONG_PTR)at + 1 - misalign) & 3) B( "\x90" );
    call = at;
    B( "\xe8" ); *site = at; imm32( (int)(target - (at + 4)) ); /* call target */
    B( "\x05" ); *add = at; imm32( 1000 );      /* add eax, 1000 */
    B( "\xc3" );
    if (second)
    {
        *second = begin();
        B( "\xe9" ); jump = at; at += 4;        /* jmp call */
    }
#endif
    if (jump) { int d = (int)(call - (jump + 4)); memcpy( jump, &d, 4 ); }
    return f;
}
/* What mono_patch is given for a call to target */
static size_t value_for( const unsigned char *site, const unsigned char *target )
{
#ifdef _WIN64
    return (size_t)target;
#else
    return (size_t)(target - (site + 4));
#endif
}

/* As Mono's trampoline: what is called changes the call that brought it there, then goes on to the target. */
static unsigned char *tramp_site; static const unsigned char *tramp_target;
static int
#ifndef _WIN64
__cdecl
#endif
tramp( int x )
{
    mono_patch( tramp_site, value_for( tramp_site, tramp_target ) );
    return ((fn1)tramp_target)( x ) + 100;
}
static unsigned char *emit_tramp(void)
{
    unsigned char *f = begin();
#ifdef _WIN64
    B( "\xff\x25\x00\x00\x00\x00" ); immptr( tramp ); /* jmp [rip]; the address */
#else
    B( "\xb8" ); immptr( tramp ); B( "\xff\xe0" ); /* mov eax, tramp; jmp eax */
#endif
    return f;
}

#ifdef _WIN64
/* The immediate is used as data: f() = the immediate */
static unsigned char *emit_data( unsigned char **site )
{
    unsigned char *f = begin();
    while (((ULONG_PTR)at + 2) & 7) B( "\x90" );
    f = at;
    B( "\x49\xbb" ); *site = at; immptr( (void *)0x1122334455667788 ); /* mov r11, imm64 */
    B( "\x4c\x89\xd8\x48\xc1\xe8\x20\x44\x01\xd8\xc3" ); /* mov rax, r11; shr rax, 32; add eax, r11d; ret */
    return f;
}
#endif

#ifdef _WIN64
/* A loop that never leaves its code: f(state) stores in state[0] what the call through the immediate gives, or
 * with data set the immediate itself, until state[1] is set. */
static unsigned char *emit_stay( const void *value, int data, unsigned char **site )
{
    unsigned char *f = begin(), *loop;
    B( "\x53\x48\x83\xec\x20\x48\x89\xcb" ); /* push rbx; sub rsp, 0x20; mov rbx, rcx */
    while (((ULONG_PTR)at + 2) & 7) B( "\x90" );
    loop = at;
    B( "\x49\xbb" ); *site = at; immptr( value ); /* mov r11, value */
    if (data) B( "\x44\x89\x1b" );               /* mov [rbx], r11d */
    else B( "\x41\xff\xd3\x89\x03" );           /* call r11; mov [rbx], eax */
    B( "\x83\x7b\x04\x00\x74" );                /* cmp dword [rbx+4], 0; je loop */
    *at = (unsigned char)(loop - (at + 1)); at++;
    B( "\x48\x83\xc4\x20\x5b\xc3" );           /* add rsp, 0x20; pop rbx; ret */
    return f;
}
static volatile LONG stay_state[2]; static void (*stay)( volatile LONG *state );
static DWORD WINAPI stay_thread( void *arg ) { stay( stay_state ); return 0; }
static void wait_for( const char *what, LONG want )
{
    for (int i = 0; i < 3000 && stay_state[0] != want; i++) Sleep( 1 );
    check( what, stay_state[0], want );
}
#endif

static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }

static fn1 shared; static volatile LONG stop, thread_bad, thread_calls;
static DWORD WINAPI thread( void *arg )
{
    while (!stop)
    {
        int r = shared( 0 );
        if (r != 1007 && r != 1008 && r != 1009) InterlockedIncrement( &thread_bad );
        InterlockedIncrement( &thread_calls );
    }
    return 0;
}

int main( int argc, char **argv )
{
    LARGE_INTEGER f; HANDLE h[4]; HMODULE mono; char path[MAX_PATH], *slash;
    unsigned char *seven, *eight, *nine, *tr, *site, *add, *second, *p; const unsigned char *targets[3];
    int i, count = argc > 1 ? atoi( argv[1] ) : 100000, v; double t;

    setvbuf( stdout, NULL, _IONBF, 0 );
    verbose = getenv( "MONOPATCH_VERBOSE" ) != NULL;
    QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    GetModuleFileNameA( NULL, path, sizeof(path) ); slash = strrchr( path, '\\' ); strcpy( slash + 1, "mono-2.0-bdwgc.dll" );
    if (!(mono = LoadLibraryA( path ))) { printf( "cannot load %s\n", path ); return 2; }
    if (!(mono_patch = (void *)GetProcAddress( mono, "mono_patch" ))) { printf( "no mono_patch\n" ); return 2; }

    code = at = VirtualAlloc( NULL, 0x400000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    seven = emit_const( 7 ); eight = emit_const( 8 ); nine = emit_const( 9 ); tr = emit_tramp();
    targets[0] = seven; targets[1] = eight; targets[2] = nine;

    /* The first write by mono_patch to code that ran is how FEX finds it. */
    for (i = 0; i < 3000 && !failed; i++)
    {
        p = emit_call( tr, i % 3 == 2, &site, &add, NULL );
        tramp_site = site; tramp_target = targets[i % 3];
        check( "first call, which changes the call", ((fn1)p)( 0 ), 1107 + i % 3 );
        check( "second call", ((fn1)p)( 0 ), 1007 + i % 3 );
        check( "third call", ((fn1)p)( 0 ), 1007 + i % 3 );
    }

    /* One call, given another target again and again; a second way in shares it. */
    at = code + 0x3f0000;
    p = emit_call( seven, 0, &site, &add, &second );
    check( "before any change", ((fn1)p)( 0 ), 1007 );
    check( "second way in", ((fn1)second)( 0 ), 1007 );
    t = now();
    for (i = 1; i <= count && !failed; i++)
    {
        mono_patch( site, value_for( site, targets[i % 3] ) );
        check( "changed call", ((fn1)p)( 0 ), 1007 + i % 3 );
        if (!(i & 15)) check( "changed call, second way in", ((fn1)second)( 0 ), 1007 + i % 3 );
    }
    t = now() - t;
    printf( "change of a call and the call: %.0f ns\n", t / count );

    /* A call that never ran. */
    p = emit_call( seven, 0, &site, &add, NULL );
    mono_patch( site, value_for( site, nine ) );
    check( "changed before it ran", ((fn1)p)( 0 ), 1009 );

    /* A field that is not aligned. */
    p = emit_call( seven, 1, &site, &add, NULL );
    check( "unaligned, before", ((fn1)p)( 0 ), 1007 );
    for (i = 1; i <= 300 && !failed; i++)
    {
        mono_patch( site, value_for( site, targets[i % 3] ) );
        check( "unaligned, changed", ((fn1)p)( 0 ), 1007 + i % 3 );
    }

    /* Other code of the function changes too: with a flush as a compiler does it, and without one just before the
     * call is changed. */
    p = emit_call( seven, 0, &site, &add, NULL );
    check( "before the add changes", ((fn1)p)( 0 ), 1007 );
    for (i = 1; i <= 300 && !failed; i++)
    {
        v = 1000 + i;
        memcpy( add, &v, 4 ); FlushInstructionCache( GetCurrentProcess(), add, 4 );
        check( "add changed, flushed", ((fn1)p)( 0 ), 1007 + (i - 1) % 3 + i );
        mono_patch( site, value_for( site, targets[i % 3] ) );
        check( "then the call", ((fn1)p)( 0 ), 1007 + i % 3 + i );
        v = 2000 + i;
        memcpy( add, &v, 4 );
        mono_patch( site, value_for( site, targets[(i + 1) % 3] ) );
        check( "add and call changed", ((fn1)p)( 0 ), 2007 + (i + 1) % 3 + i );
        mono_patch( site, value_for( site, targets[i % 3] ) );
        check( "and the call again", ((fn1)p)( 0 ), 2007 + i % 3 + i );
    }

#ifdef _WIN64
    /* The immediate is not a call's target. */
    {
        unsigned char *data = emit_data( &site ); ULONG_PTR x;
        check( "data, before", ((fn1)data)( 0 ), (int)(0x11223344 + 0x55667788) );
        for (i = 1; i <= 1000 && !failed; i++)
        {
            x = ((ULONG_PTR)i << 32) | (unsigned int)(i * 7);
            mono_patch( site, x );
            check( "data, changed", ((fn1)data)( 0 ), i * 8 );
        }
    }
#endif

#ifdef _WIN64
    /* A thread stays in translations that the translator made before it took a new code buffer; this thread then
     * runs the same code from the new buffer and changes the immediate. The other thread must follow: through a call,
     * and where the translations are changed in place also in a loop without one (translations that are dropped keep
     * running until they leave, so with FEX_MONOCALLREPATCH=0, and with the disk cache, which turns that option off,
     * that case is left out). */
    for (int data = 0; data < 2 && !failed; data++)
    {
        volatile LONG mine[2] = { 0, 1 }; HANDLE t; int n = argc > 2 ? atoi( argv[2] ) : 600000;
        const char *option = getenv( "FEX_MONOCALLREPATCH" ), *cache = getenv( "FEX_DISKCACHE" );
        if (data && ((option && !strcmp( option, "0" )) || (cache && strcmp( cache, "0" )))) break;
        at = code + 0x100000;
        stay_state[0] = stay_state[1] = 0;
        stay = (void *)emit_stay( data ? (void *)7 : (void *)seven, data, &site );
        FlushInstructionCache( GetCurrentProcess(), stay, at - (unsigned char *)stay ); /* the address is used twice */
        t = CreateThread( NULL, 0, stay_thread, NULL, 0, NULL );
        wait_for( "thread in the loop", 7 );
        for (i = 0; i < n && !failed; i++)
        {
            if (at + 1024 > code + 0x3e0000) at = code + 0x110000;
            p = begin(); B( "\xb8" ); imm32( i );                      /* mov eax, i */
            for (v = 0; v < 80; v++) B( "\x83\xc0\x03\x83\xe8\x03" ); /* add eax, 3; sub eax, 3 */
            B( "\xc3" ); FlushInstructionCache( GetCurrentProcess(), p, at - p );
            check( "new function", ((fn1)p)( 0 ), i );
        }
        stay( mine ); check( "same loop from this thread", mine[0], 7 );
        mono_patch( site, data ? 8 : (size_t)eight );
        stay( mine ); check( "changed, this thread", mine[0], 8 );
        wait_for( "changed, thread that stayed", 8 );
        mono_patch( site, data ? 9 : (size_t)nine );
        wait_for( "changed again, thread that stayed", 9 );
        stay_state[1] = 1;
        WaitForSingleObject( t, INFINITE ); CloseHandle( t );
    }
    at = code + 0x3f8000;
#endif

    /* Four threads run the call while it is changed. */
    p = emit_call( seven, 0, &site, &add, NULL );
    shared = (fn1)p;
    check( "shared, before", shared( 0 ), 1007 );
    for (i = 0; i < 4; i++) h[i] = CreateThread( NULL, 0, thread, NULL, 0, NULL );
    for (i = 1; i <= count && !failed; i++)
    {
        mono_patch( site, value_for( site, targets[i % 3] ) );
        check( "changed under threads", shared( 0 ), 1007 + i % 3 );
    }
    while (thread_calls < 1000) Sleep( 1 );
    stop = 1;
    WaitForMultipleObjects( 4, h, TRUE, INFINITE );
    check( "four threads saw only targets", thread_bad, 0 );
    check( "last target", shared( 0 ), 1007 + count % 3 );

    printf( failed ? "FAILED\n" : "all checks passed\n" );
    return failed;
}
#endif
