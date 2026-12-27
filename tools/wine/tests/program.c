/* What one program sees or does: its time zone, whose Direct3D it gets, a large library, and ways to end.
 * With -DBIG: that library, with sections that aren't aligned to pages. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#ifdef BIG
__attribute__((used)) static const unsigned char blob[40 << 20] = { 1, 2, 3 };
__attribute__((used)) static void pad(void) { __asm__( ".zero " PAD ); }  /* moves the large section in the file */
static int counter = 7, zero[70000];
static const void *const pointers[] = { blob, &counter, zero };
__declspec(dllexport) int work( int i ) { counter += i; zero[i] = i; return counter + zero[i] + blob[1] + blob[sizeof(blob) - 1] + *(const int *)pointers[1]; }
BOOL WINAPI DllMain( HINSTANCE inst, DWORD reason, void *reserved ) { return TRUE; }
#else

static int zone(void)
{
    DYNAMIC_TIME_ZONE_INFORMATION d; FILETIME f; ULARGE_INTEGER t;

    GetDynamicTimeZoneInformation( &d ); GetSystemTimeAsFileTime( &f ); t.LowPart = f.dwLowDateTime; t.HighPart = f.dwHighDateTime;
    printf( "%ls %ld %llu\n", d.TimeZoneKeyName, d.Bias, t.QuadPart / 10000000 - 11644473600ull );
    return 0;
}

/* the names of their settings are in the libraries */
static int direct3d(void)
{
    static const char *names[] = { "d3d11.dll", "d3d12.dll" }, *marks[] = { "DXMT_", "DXVK_", "VKD3D_" };
    MEMORY_BASIC_INFORMATION info; int i, k; char *p, *q; const char *found;

    for (i = 0; i < 2; i++)
    {
        p = (char *)LoadLibraryA( names[i] ); found = p ? "other" : "none";
        for (; p && VirtualQuery( p, &info, sizeof(info) ) && info.State == MEM_COMMIT && info.Type == MEM_IMAGE; p = (char *)info.BaseAddress + info.RegionSize)
        {
            if (info.AllocationBase != GetModuleHandleA( names[i] )) break;
            if (info.Protect & (PAGE_NOACCESS | PAGE_GUARD | PAGE_EXECUTE)) continue;
            for (q = p; q < (char *)info.BaseAddress + info.RegionSize - 8; q++)
                for (k = 0; k < 3; k++) if (!memcmp( q, marks[k], strlen( marks[k] ) )) { found = marks[k]; goto next; }
        }
next:   printf( "%s=%s ", names[i], found );
    }
    puts( "" );
    return 0;
}

static int library( const char *name )
{
    HMODULE module = LoadLibraryA( name ); int (*work)(int) = (void *)GetProcAddress( module, "work" );
    IMAGE_NT_HEADERS *nt = (void *)((char *)module + ((IMAGE_DOS_HEADER *)module)->e_lfanew);
    IMAGE_SECTION_HEADER *sec = IMAGE_FIRST_SECTION( nt ); unsigned long long hash = 1469598103934665603ull; MEMORY_BASIC_INFORMATION info; unsigned i; size_t k;

    if (!work) { printf( "FAILED: %lu\n", GetLastError() ); return 1; }
    for (i = 0; strncmp( (char *)sec[i].Name, ".rdata", 6 ); i++) ;
    printf( "%s work %d %d", sec[i].PointerToRawData & 0xfff ? "odd" : "even", work( 1 ), work( 2 ) );
    for (i = 0; i < nt->FileHeader.NumberOfSections; i++)
    {
        const unsigned long long *p = (void *)((char *)module + sec[i].VirtualAddress);
        VirtualQuery( p, &info, sizeof(info) ); printf( " %.8s:%lx", sec[i].Name, info.Protect );
        if (!strncmp( (char *)sec[i].Name, ".rdata", 6 ) || !strncmp( (char *)sec[i].Name, ".text", 5 ))
            for (k = 0; k < sec[i].Misc.VirtualSize / 8; k++) if (p[k] < 0x10000) hash = (hash ^ p[k]) * 1099511628211ull;  /* no addresses */
    }
    printf( " %llx\n", hash );
    return 0;
}

static DWORD WINAPI last( void *arg ) { Sleep( 200 ); return 9; }

static int end( const char *how )
{
    if (!strcmp( how, "crash" )) *(volatile int *)8 = 1;
    if (!strcmp( how, "raise" )) RaiseException( 0xe06d7363, 1, 0, 0 );
    if (!strcmp( how, "thread" )) { CreateThread( NULL, 0, last, NULL, 0, NULL ); ExitThread( 3 ); }
    if (!strcmp( how, "self" )) TerminateProcess( GetCurrentProcess(), 77 );
    if (!strcmp( how, "wait" )) Sleep( 20000 );
    if (!strcmp( how, "kill" ))
    {
        STARTUPINFOW s = { sizeof(s) }; PROCESS_INFORMATION p; WCHAR name[MAX_PATH], line[MAX_PATH + 20];
        GetModuleFileNameW( NULL, name, MAX_PATH ); swprintf( line, MAX_PATH + 20, L"\"%s\" end wait", name ); CreateProcessW( NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &s, &p );
        Sleep( 500 ); TerminateProcess( p.hProcess, 1234 ); return 0;
    }
    return atoi( how );
}

/* the three standard handles, which macOS programs make as pipes or sockets */
static int stdio(void)
{
    static const DWORD ids[] = { STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE };
    char text[300] = "", line[16] = ""; DWORD i, n, mode, flags, out, in, max;

    for (i = 0; i < 3; i++)
    {
        HANDLE h = GetStdHandle( ids[i] );
        DWORD byte = PIPE_READMODE_BYTE, message = PIPE_READMODE_MESSAGE; BOOL ok = TRUE;

        ok = ok && GetFileType( h ) == FILE_TYPE_PIPE;
        ok = ok && SetNamedPipeHandleState( h, &byte, NULL, NULL );
        ok = ok && !SetNamedPipeHandleState( h, &message, NULL, NULL ) && GetLastError() == ERROR_INVALID_PARAMETER;
        ok = ok && GetNamedPipeHandleStateW( h, &mode, NULL, NULL, NULL, NULL, 0 ) && !mode;
        ok = ok && GetNamedPipeInfo( h, &flags, &out, &in, &max ) && !flags && max == 1;
        sprintf( text + strlen( text ), "%s ", ok ? "ok" : "bad" );
        if (!ok) sprintf( text + strlen( text ), "(%lu) ", GetLastError() );
    }
    ReadFile( GetStdHandle( STD_INPUT_HANDLE ), line, 5, &n, NULL );
    sprintf( text + strlen( text ), "read %.5s\n", line );
    return !WriteFile( GetStdHandle( STD_ERROR_HANDLE ), text, strlen( text ), &n, NULL ) ||
           !WriteFile( GetStdHandle( STD_OUTPUT_HANDLE ), text, strlen( text ), &n, NULL );
}

int main( int argc, char **argv )
{
    if (argc == 2 && !strcmp( argv[1], "zone" )) return zone();
    if (argc == 2 && !strcmp( argv[1], "direct3d" )) return direct3d();
    if (argc == 2 && !strcmp( argv[1], "stdio" )) return stdio();
    if (argc == 3 && !strcmp( argv[1], "library" )) return library( argv[2] );
    if (argc == 3 && !strcmp( argv[1], "end" )) return end( argv[2] );
    return 99;
}
#endif
