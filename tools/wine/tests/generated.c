/* Exceptions below generated ARM64 code that has no unwind data, as FEX's translations are: the search for a handler
 * can't get past that code. It has to end there, and the program with the code of its exception, instead of looking at
 * the same frame forever. Handlers below the generated code still work.
 *
 * generated.exe         runs each case in a process of its own; exit code 1 if one fails
 * generated.exe <case>  runs that case
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define RAISED 0xe0001234

static const DWORD code[] =
{
    0xa9bf7bfd, /* stp x29, x30, [sp, #-16]! */
    0xd63f0000, /* blr x0 */
    0xa8c17bfd, /* ldp x29, x30, [sp], #16 */
    0xd65f03c0, /* ret */
};

static void (*generated)( void (*func)(void) );
static volatile int below;

static __declspec(noinline) void fault(void) { *(volatile int *)(volatile ULONG_PTR)0x10 = 1; }
static __declspec(noinline) void raise(void) { RaiseException( RAISED, 0, 0, NULL ); }
static __declspec(noinline) void nested(void) { generated( fault ); below = 2; }

static LONG WINAPI vectored( EXCEPTION_POINTERS *ptrs )
{
    if (ptrs->ExceptionRecord->ExceptionCode != RAISED) return EXCEPTION_CONTINUE_SEARCH;
    below = 1;
    return EXCEPTION_CONTINUE_EXECUTION;
}

static __declspec(noinline) void caught(void)
{
    __try { fault(); }
    __except (EXCEPTION_EXECUTE_HANDLER) { below = 1; }
}

static int run( const char *name )
{
#ifdef __arm64ec__
    MEM_EXTENDED_PARAMETER param = { .Type = MemExtendedParameterAttributeFlags, .ULong64 = 0x40 /* EC code */ };
    void *(WINAPI *alloc)( HANDLE, void *, SIZE_T, ULONG, ULONG, MEM_EXTENDED_PARAMETER *, ULONG ) =
        (void *)GetProcAddress( GetModuleHandleA( "kernelbase.dll" ), "VirtualAlloc2" );
    void *mem = alloc( NULL, NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE, &param, 1 );
#else
    void *mem = VirtualAlloc( NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE );
#endif
    if (!mem) return 90;
    memcpy( mem, code, sizeof(code) );
    FlushInstructionCache( GetCurrentProcess(), mem, sizeof(code) );
    generated = mem;

    if (!strcmp( name, "fault" )) generated( fault );
    else if (!strcmp( name, "raise" )) generated( raise );
    else if (!strcmp( name, "nested" )) generated( nested );
    else if (!strcmp( name, "caught" )) { generated( caught ); return below == 1 ? 0 : 91; }
    else if (!strcmp( name, "vectored" ))
    {
        AddVectoredExceptionHandler( TRUE, vectored );
        generated( raise );
        return below == 1 ? 0 : 92;
    }
    return 93; /* the exception was lost */
}

int main( int argc, char **argv )
{
    static const struct { const char *name; DWORD code; } cases[] =
    {
        { "caught", 0 }, { "vectored", 0 }, { "fault", STATUS_ACCESS_VIOLATION }, { "raise", RAISED },
        { "nested", STATUS_ACCESS_VIOLATION },
    };
    int i, failed = 0;

    if (argc > 1) return run( argv[1] );

    for (i = 0; i < ARRAYSIZE(cases); i++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        char path[MAX_PATH], cmd[MAX_PATH + 20];
        DWORD start = GetTickCount(), exit_code = 0;

        GetModuleFileNameA( NULL, path, sizeof(path) );
        sprintf( cmd, "\"%s\" %s", path, cases[i].name );
        if (!CreateProcessA( NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) return 1;
        if (WaitForSingleObject( pi.hProcess, 15000 ))
        {
            printf( "FAIL %s: still running after 15 s\n", cases[i].name );
            TerminateProcess( pi.hProcess, 1 );
            WaitForSingleObject( pi.hProcess, 5000 );
            failed = 1;
        }
        else
        {
            GetExitCodeProcess( pi.hProcess, &exit_code );
            printf( "%s %s: exit code %lx, %lu ms\n", exit_code == cases[i].code ? "ok  " : "FAIL", cases[i].name,
                    exit_code, GetTickCount() - start );
            if (exit_code != cases[i].code) failed = 1;
        }
        fflush( stdout );
        CloseHandle( pi.hThread );
        CloseHandle( pi.hProcess );
    }
    return failed;
}
