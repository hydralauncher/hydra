/* Calls and returns in code that a program writes at run time, the way Mono's compiler lays it out: FEX translates
 * such code up to each call only, so every return lands in a translation of its own.
 *
 * callret.exe          checks, then times; exit code 1 if a check fails
 * callret.exe mono [n]  the same after loading mono-2.0-bdwgc.dll from the program's folder (built from this file with
 *                      -DMONO), which makes FEX treat written code as Mono's
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef MONO
/* Stands for Mono: only its name matters. */
__declspec(dllexport) int mono_present(void) { return 1; }
BOOL WINAPI DllMain( HINSTANCE inst, DWORD reason, void *reserved ) { return TRUE; }
#else

typedef int (*fn1)( int );
static unsigned char *code, *at;
static int failed;

static int verbose; static const char *last;
static void check( const char *what, long long got, long long want )
{
    if (verbose && what != last) printf( "%s\n", what );
    last = what;
    if (got != want) { printf( "FAILED %s: %lld, expected %lld\n", what, got, want ); failed = 1; }
}
static void bytes( const char *b, int n ) { memcpy( at, b, n ); at += n; }
#define B(s) bytes( s, sizeof(s) - 1 )
static void rel32( const unsigned char *target ) { int d = (int)(target - (at + 4)); memcpy( at, &d, 4 ); at += 4; }
static void imm32( int v ) { memcpy( at, &v, 4 ); at += 4; }
static void immptr( const void *p ) { memcpy( at, &p, sizeof(p) ); at += sizeof(p); }
static unsigned char *begin(void) { at = (unsigned char *)(((ULONG_PTR)at + 15) & ~(ULONG_PTR)15); return at; }
static void jcc8_to( unsigned char op, const unsigned char *target ) { *at++ = op; *at = (unsigned char)(target - (at + 1)); at++; }
static void fix8( unsigned char *field ) { *field = (unsigned char)(at - (field + 1)); }

/* int f( int a ) { return a + 1; } */
static unsigned char *emit_inc(void)
{
    unsigned char *f = begin();
#ifdef _WIN64
    B( "\x8d\x41\x01\xc3" );                    /* lea eax, [rcx+1]; ret */
#else
    B( "\x8b\x44\x24\x04\x40\xc3" );            /* mov eax, [esp+4]; inc eax; ret */
#endif
    return f;
}

/* int f( int n ) { int a = 0; while (n--) a = callee( a ); return a; }, the call direct or through a register */
static unsigned char *emit_loop( const unsigned char *callee, int indirect )
{
    unsigned char *f = begin(), *skip, *top;
#ifdef _WIN64
    B( "\x53\x56\x57" );                        /* push rbx; push rsi; push rdi */
    B( "\x48\x83\xec\x20" );                    /* sub rsp, 0x20 */
    B( "\x48\xbf" ); immptr( callee );          /* mov rdi, callee */
    B( "\x89\xce\x31\xdb\x85\xf6\x74" );        /* mov esi, ecx; xor ebx, ebx; test esi, esi; jz done */
    skip = at++;
    top = at;
    B( "\x89\xd9" );                            /* mov ecx, ebx */
    if (indirect) B( "\xff\xd7" );              /* call rdi */
    else { B( "\xe8" ); rel32( callee ); }      /* call callee */
    B( "\x89\xc3\xff\xce" );                    /* mov ebx, eax; dec esi */
    jcc8_to( 0x75, top );                       /* jnz top */
    fix8( skip );
    B( "\x89\xd8\x48\x83\xc4\x20\x5f\x5e\x5b\xc3" ); /* mov eax, ebx; add rsp, 0x20; pop rdi; pop rsi; pop rbx; ret */
#else
    B( "\x53\x56\x57" );                        /* push ebx; push esi; push edi */
    B( "\xbf" ); immptr( callee );              /* mov edi, callee */
    B( "\x8b\x74\x24\x10\x31\xdb\x85\xf6\x74" ); /* mov esi, [esp+16]; xor ebx, ebx; test esi, esi; jz done */
    skip = at++;
    top = at;
    B( "\x53" );                                /* push ebx */
    if (indirect) B( "\xff\xd7" );              /* call edi */
    else { B( "\xe8" ); rel32( callee ); }      /* call callee */
    B( "\x83\xc4\x04\x89\xc3\x4e" );            /* add esp, 4; mov ebx, eax; dec esi */
    jcc8_to( 0x75, top );                       /* jnz top */
    fix8( skip );
    B( "\x89\xd8\x5f\x5e\x5b\xc3" );            /* mov eax, ebx; pop edi; pop esi; pop ebx; ret */
#endif
    return f;
}

/* int f( int n ) { return n ? f( n - 1 ) + 1 : 0; } */
static unsigned char *emit_recursion(void)
{
    unsigned char *f = begin(), *skip;
#ifdef _WIN64
    B( "\x85\xc9\x74" ); skip = at++;           /* test ecx, ecx; jz base */
    B( "\xff\xc9\x48\x83\xec\x28\xe8" ); rel32( f ); /* dec ecx; sub rsp, 0x28; call f */
    B( "\x48\x83\xc4\x28\xff\xc0\xc3" );        /* add rsp, 0x28; inc eax; ret */
    fix8( skip );
    B( "\x31\xc0\xc3" );                        /* xor eax, eax; ret */
#else
    B( "\x8b\x44\x24\x04\x85\xc0\x74" ); skip = at++; /* mov eax, [esp+4]; test eax, eax; jz base */
    B( "\x48\x50\xe8" ); rel32( f );            /* dec eax; push eax; call f */
    B( "\x83\xc4\x04\x40\xc3" );                /* add esp, 4; inc eax; ret */
    fix8( skip );
    B( "\x31\xc0\xc3" );                        /* xor eax, eax; ret */
#endif
    return f;
}

/* A function that returns behind where it was called from: f() gives 2, not 1. */
static unsigned char *emit_moved_return(void)
{
    unsigned char *mover = begin(), *f;
#ifdef _WIN64
    B( "\x48\x83\x04\x24\x06\xc3" );            /* add qword [rsp], 6; ret */
    f = begin();
    B( "\xe8" ); rel32( mover );                /* call mover */
#else
    B( "\x83\x04\x24\x06\xc3" );                /* add dword [esp], 6; ret */
    f = begin();
    B( "\xe8" ); rel32( mover );
#endif
    B( "\xb8" ); imm32( 1 ); B( "\xc3" );       /* mov eax, 1; ret */
    B( "\xb8" ); imm32( 2 ); B( "\xc3" );       /* mov eax, 2; ret */
    return f;
}

/* As Mono does on the first call of a method: the function that is called changes the call that brought it there,
 * while the caller's code waits for it to return. */
static unsigned char *patch_site; static const unsigned char *patch_target;
static int
#ifndef _WIN64
__cdecl
#endif
patcher(void)
{
    int d = (int)(patch_target - (patch_site + 4));
    memcpy( patch_site, &d, 4 );                /* no FlushInstructionCache: x86 needs none */
    return 1;
}
static unsigned char *emit_patched( const unsigned char *seven )
{
    unsigned char *jump = begin(), *f;
#ifdef _WIN64
    B( "\xff\x25\x00\x00\x00\x00" ); immptr( patcher ); /* jmp [rip]; the address */
    f = begin();
    B( "\x48\x83\xec\x28\xe8" );                /* sub rsp, 0x28; call ... */
    patch_site = at; rel32( jump );
    B( "\x05" ); imm32( 1000 );                 /* add eax, 1000 */
    B( "\x48\x83\xc4\x28\xc3" );                /* add rsp, 0x28; ret */
#else
    B( "\xb8" ); immptr( patcher ); B( "\xff\xe0" ); /* mov eax, patcher; jmp eax */
    f = begin();
    B( "\xe8" ); patch_site = at; rel32( jump );
    B( "\x05" ); imm32( 1000 ); B( "\xc3" );
#endif
    patch_target = seven;
    return f;
}
/* The function that is called changes the code at the address it returns to: f() gives what was written last. */
static unsigned char *after_site; static int after_value;
static int
#ifndef _WIN64
__cdecl
#endif
change_after(void)
{
    after_value++;
    memcpy( after_site, &after_value, 4 );
    return 0;
}
static unsigned char *emit_changed_after(void)
{
    unsigned char *jump = begin(), *f;
#ifdef _WIN64
    B( "\xff\x25\x00\x00\x00\x00" ); immptr( change_after ); /* jmp [rip]; the address */
    f = begin();
    B( "\x48\x83\xec\x28\xe8" ); rel32( jump );  /* sub rsp, 0x28; call ... */
    B( "\xb8" ); after_site = at; imm32( -1 );     /* mov eax, ... */
    B( "\x48\x83\xc4\x28\xc3" );                /* add rsp, 0x28; ret */
#else
    B( "\xb8" ); immptr( change_after ); B( "\xff\xe0" ); /* mov eax, change_after; jmp eax */
    f = begin();
    B( "\xe8" ); rel32( jump );
    B( "\xb8" ); after_site = at; imm32( -1 ); B( "\xc3" );
#endif
    return f;
}

/* Fills the translator's code buffer from the bottom of a recursion: count new functions, each run once. */
static int storm_count;
static int
#ifndef _WIN64
__cdecl
#endif
storm(void)
{
    static unsigned char *room; unsigned char *save = at; int i, bad = 0;
    if (!room) room = VirtualAlloc( NULL, 0x1000000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    at = room;
    for (i = 0; i < storm_count; i++)
    {
        unsigned char *inc, *loop;
        if (at + 512 > room + 0x1000000) at = room;
        inc = emit_inc(); loop = emit_loop( inc, i & 1 );
        if (((fn1)loop)( 3 ) != 3) bad++;
    }
    at = save;
    return bad;
}
/* int f( int n ) { return n ? f( n - 1 ) + 1 : storm(); } */
static unsigned char *emit_storm_recursion(void)
{
    unsigned char *jump = begin(), *f, *skip;
#ifdef _WIN64
    B( "\xff\x25\x00\x00\x00\x00" ); immptr( storm );
    f = begin();
    B( "\x48\x83\xec\x28\x85\xc9\x74" ); skip = at++; /* sub rsp, 0x28; test ecx, ecx; jz base */
    B( "\xff\xc9\xe8" ); rel32( f );            /* dec ecx; call f */
    B( "\xff\xc0\x48\x83\xc4\x28\xc3" );        /* inc eax; add rsp, 0x28; ret */
    fix8( skip );
    B( "\xe8" ); rel32( jump );                  /* call storm */
    B( "\x48\x83\xc4\x28\xc3" );                /* add rsp, 0x28; ret */
#else
    B( "\xb8" ); immptr( storm ); B( "\xff\xe0" );
    f = begin();
    B( "\x8b\x44\x24\x04\x85\xc0\x74" ); skip = at++; /* mov eax, [esp+4]; test eax, eax; jz base */
    B( "\x48\x50\xe8" ); rel32( f );            /* dec eax; push eax; call f */
    B( "\x83\xc4\x04\x40\xc3" );                /* add esp, 4; inc eax; ret */
    fix8( skip );
    B( "\xe8" ); rel32( jump );                  /* call storm */
    B( "\xc3" );
#endif
    return f;
}

static unsigned char *emit_seven(void) { unsigned char *f = begin(); B( "\xb8" ); imm32( 7 ); B( "\xc3" ); return f; }

static double freq;
static double now(void) { LARGE_INTEGER t; QueryPerformanceCounter( &t ); return t.QuadPart * freq; }
static int cmp( const void *a, const void *b ) { double d = *(double *)a - *(double *)b; return (d > 0) - (d < 0); }
static void bench( const char *name, fn1 f, int count )
{
    double t[11]; int i;
    for (i = 0; i < 11; i++) { double s = now(); check( name, f( count ), count ); t[i] = (now() - s) / count; }
    qsort( t, 11, sizeof(*t), cmp );
    printf( "%-32s min %6.2f ns, median %6.2f ns\n", name, t[0], t[5] ); fflush( stdout );
}

static fn1 shared_loop; static volatile LONG thread_bad;
static DWORD WINAPI thread( void *arg ) { for (int i = 0; i < 200; i++) if (shared_loop( 20000 ) != 20000) InterlockedIncrement( &thread_bad ); return 0; }
static fn1 deep;
static DWORD WINAPI deep_thread( void *arg ) { check( "recursion 150000 deep", deep( 150000 ), 150000 ); check( "recursion again", deep( 150000 ), 150000 ); return 0; }

int main( int argc, char **argv )
{
    LARGE_INTEGER f; HANDLE h[4]; unsigned char *inc, *direct, *indirect, *seven, *moved; int i;

    setvbuf( stdout, NULL, _IONBF, 0 );
    verbose = getenv( "CALLRET_VERBOSE" ) != NULL;
    QueryPerformanceFrequency( &f ); freq = 1e9 / f.QuadPart;
    if (argc > 1 && !strcmp( argv[1], "mono" ))
    {
        char path[MAX_PATH], *slash;
        GetModuleFileNameA( NULL, path, sizeof(path) ); slash = strrchr( path, '\\' ); strcpy( slash + 1, "mono-2.0-bdwgc.dll" );
        if (!LoadLibraryA( path )) { printf( "cannot load %s\n", path ); return 2; }
    }
    code = at = VirtualAlloc( NULL, 0x400000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    inc = emit_inc(); direct = emit_loop( inc, 0 ); indirect = emit_loop( inc, 1 );

    check( "direct calls", ((fn1)direct)( 1000 ), 1000 );
    check( "indirect calls", ((fn1)indirect)( 1000 ), 1000 );
    check( "no call", ((fn1)direct)( 0 ), 0 );
    moved = emit_moved_return();
    check( "return to another place", ((fn1)moved)( 0 ), 2 );
    check( "return to another place, again", ((fn1)moved)( 0 ), 2 );

    /* The call is changed by what it calls; its translation is dropped while the return to it is pending. */
    seven = emit_seven();
    for (i = 0; i < 3000 && !failed; i++)
    {
        fn1 p;
        if (at + 256 > code + 0x3f0000) at = code + 0x1000;
        p = (fn1)emit_patched( seven );
        check( "first call, which changes the call", p( 0 ), 1001 );
        check( "second call", p( 0 ), 1007 );
        check( "third call", p( 0 ), 1007 );
    }
    /* Calls of the loops still work after the code around them was written to. */
    at = code + 0x3f0000; inc = emit_inc(); direct = emit_loop( inc, 0 ); indirect = emit_loop( inc, 1 );
    check( "direct calls after writes", ((fn1)direct)( 5000 ), 5000 );

    deep = (fn1)emit_recursion();
    check( "recursion 1000 deep", deep( 1000 ), 1000 );
    h[0] = CreateThread( NULL, 64 << 20, deep_thread, NULL, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL );
    WaitForSingleObject( h[0], INFINITE ); CloseHandle( h[0] );

    /* The code at the return address changes during the call: before that address was ever run, and after. */
    {
        fn1 p = (fn1)emit_changed_after();
        for (i = 1; i <= 2000 && !failed; i++) check( "code after the call changed by the call", p( 0 ), i );
    }

    /* Other threads are inside calls while this one, 200 calls deep, makes the translator take a new code buffer
     * (count functions, argv[2], default 40000). */
    shared_loop = (fn1)direct;
    for (i = 0; i < 4; i++) h[i] = CreateThread( NULL, 0, thread, NULL, 0, NULL );
    storm_count = argc > 2 ? atoi( argv[2] ) : 40000;
    {
        fn1 p = (fn1)emit_storm_recursion();
        check( "recursion over a full code buffer", p( 200 ), 200 );
        check( "and again", p( 200 ), 200 );
    }
    WaitForMultipleObjects( 4, h, TRUE, INFINITE );
    check( "four threads in the same code", thread_bad, 0 );

    bench( "direct call and return", (fn1)direct, 2000000 );
    bench( "indirect call and return", (fn1)indirect, 2000000 );
    printf( failed ? "FAILED\n" : "all checks passed\n" );
    return failed;
}
#endif
