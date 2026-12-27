/* Suspends threads that never leave translated code. Each kind of loop has to stop soon, at an address inside of it, with
 * registers that fit that address, and has to go on as if nothing happened.
 * Then threads that call system functions, and are called back by them, while another one sets the context they have. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef __i386__
#define A "%%eax"
#define C "%%ecx"
#define PC Eip
#define COUNT Ecx
#define CLOBBER "eax", "ecx", "cc", "memory"
#else
#define A "%%rax"
#define C "%%rcx"
#define PC Rip
#define COUNT Rcx
#define CLOBBER "rax", "rcx", "cc", "memory"
#endif

/* The number of rounds is in the count register, and at "stop" it goes to memory. */
#define LOOP( name, body ) \
static void name( volatile LONG *stop, SIZE_T *rounds, void **range ) \
{ \
    static char first, last; (void)first; (void)last; \
    __asm__ volatile( "call 7f\n7: pop " A "\n add $8f-7b, " A "\n mov " A ", (%2)\n add $9f-8f, " A "\n mov " A ", 1*%c3(%2)\n" \
                      " xor " C ", " C "\n8:\n" body "\n9: mov " C ", (%1)\n" \
                      : : "r" (stop), "r" (rounds), "r" (range), "i" (sizeof(void *)) : CLOBBER ); \
}
LOOP( branch, "1: inc " C "\n cmpl $0, (%0)\n je 1b" )
LOOP( jump, "1: inc " C "\n cmpl $0, (%0)\n jne 9f\n jmp 1b" )
LOOP( calls, "1: call 2f\n cmpl $0, (%0)\n je 1b\n jmp 9f\n2: inc " C "\n ret" )
/* Goes back to the place where a call returned to, with an indirect jump. */
LOOP( return_target, "call 2f\n1: inc " C "\n cmpl $0, (%0)\n jne 9f\n call 3f\n3: pop " A "\n add $1b-3b, " A "\n jmp *" A "\n2: ret" )
/* The same with a RET that belongs to no call. */
LOOP( pushed_return, "call 2f\n1: inc " C "\n cmpl $0, (%0)\n jne 9f\n call 3f\n3: pop " A "\n add $1b-3b, " A "\n push " A "\n2: ret" )
/* 20000 calls deep, then 20000 returns in a row. */
LOOP( recursion, "1: mov $20000, %%eax\n call 2f\n cmpl $0, (%0)\n je 1b\n jmp 9f\n2: inc " C "\n dec %%eax\n jz 3f\n call 2b\n3: ret" )

static const struct { const char *name; void (*run)( volatile LONG *, SIZE_T *, void ** ); } kinds[] =
    { { "branch", branch }, { "jump", jump }, { "calls", calls }, { "return target", return_target },
      { "pushed return", pushed_return }, { "recursion", recursion } };
static volatile LONG stop;
static SIZE_T rounds;
static void *range[2];
static DWORD WINAPI thread( void *kind ) { kinds[(INT_PTR)kind].run( &stop, &rounds, range ); return 0; }

static int __cdecl compare( const void *a, const void *b ) { return *(const int *)a - *(const int *)b; }

static DWORD WINAPI caller( void *arg )
{
    SIZE_T n = 0; char buffer[64]; volatile double pi = 3.25;
    while (!stop)
    {
        MEMORY_BASIC_INFORMATION info; int numbers[4] = { 3, 1, 2, 0 }; double x = pi * n;
        memset( buffer, (int)n, sizeof(buffer) );
        if (buffer[0] != (char)n || buffer[63] != (char)n) return 1;
        if (!VirtualQuery( buffer, &info, sizeof(info) ) || info.State != MEM_COMMIT) return 2;
        SetLastError( (DWORD)n );
        if (GetLastError() != (DWORD)n) return 3;
        if (lstrlenA( "a string" ) != 8) return 4;
        qsort( numbers, 4, sizeof(int), compare );
        for (int i = 0; i < 4; i++) if (numbers[i] != i) return 5;
        if (x != pi * n) return 6;
        n++;
    }
    rounds = n;
    return 0;
}

/* .NET, for one, sets the context of threads that it stopped. */
static int set_contexts( DWORD ms )
{
    int set = 0, failed = 0;
    HANDLE handles[3];
    ULONGLONG end;
    stop = 0;
    for (int i = 0; i < 3; i++) handles[i] = CreateThread( NULL, 0, caller, NULL, 0, NULL );
    for (end = GetTickCount64() + ms; GetTickCount64() < end; )
    {
        HANDLE handle = handles[set % 3];
        CONTEXT context = { .ContextFlags = CONTEXT_FULL };
        SuspendThread( handle );
        if (!GetThreadContext( handle, &context ) || !SetThreadContext( handle, &context )) failed++;
        ResumeThread( handle );
        if (!(++set & 15)) Sleep( 0 );
    }
    stop = 1;
    for (int i = 0; i < 3; i++)
    {
        DWORD code = 99;
        if (!WaitForSingleObject( handles[i], 5000 )) GetExitCodeThread( handles[i], &code );
        if (code) { printf( "caller %d: %lu\n", i, code ); failed++; }
    }
    printf( "set %d contexts, %Iu rounds of the last caller, %d failed\n", set, rounds, failed );
    return failed;
}

int main( int argc, char **argv )
{
    LARGE_INTEGER frequency, start, end;
    int failures = 0;
    SetErrorMode( SEM_NOGPFAULTERRORBOX );
    QueryPerformanceFrequency( &frequency );
    if (argc > 1) return set_contexts( atoi( argv[1] ) );
    for (INT_PTR kind = 0; kind < 6; kind++)
    {
        double worst = 0;
        SIZE_T last = 0;
        int outside = 0, back = 0, stuck = 0;
        HANDLE handle;
        stop = 0; range[1] = NULL;
        handle = CreateThread( NULL, 0, thread, (void *)kind, 0, NULL );
        while (!((void * volatile *)range)[1]) Sleep( 1 );
        Sleep( 5 );
        for (int i = 0; i < 300; i++)
        {
            CONTEXT context = { .ContextFlags = CONTEXT_FULL };
            double ms;
            QueryPerformanceCounter( &start );
            SuspendThread( handle );
            GetThreadContext( handle, &context );
            QueryPerformanceCounter( &end );
            ms = (end.QuadPart - start.QuadPart) * 1000. / frequency.QuadPart;
            if (ms > worst) worst = ms;
            if (context.PC < (SIZE_T)range[0] || context.PC > (SIZE_T)range[1]) outside++;
            if (context.COUNT < last) back++;
            if (context.COUNT == last) stuck++;
            last = context.COUNT;
            ResumeThread( handle );
            if (i % 8 == 0) Sleep( 1 ); else for (volatile int k = 0; k < i * 50; k++) {}
        }
        stop = 1;
        if (WaitForSingleObject( handle, 5000 )) { printf( "%s: does not end\n", kinds[kind].name ); return 1; }
        CloseHandle( handle );
        printf( "%-14s stopped after %.2f ms at worst; %d outside of the loop, %d went back, %d without progress\n",
                kinds[kind].name, worst, outside, back, stuck );
        if (outside || back || rounds < last || worst > 200) failures++;
    }
    failures += !!set_contexts( 5000 );
    puts( failures ? "FAILED" : "suspend ok" );
    return failures;
}
