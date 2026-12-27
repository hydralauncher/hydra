/* Replaces the "?" in a file of guest-names.exe with the names of Mono methods. Runs inside of the program: the file is
 * "addresses.txt" next to this DLL, and "addresses.done" says that it is ready. The work is done in a thread of its own:
 * in DllMain it would hold the loader lock while it waits for Mono. Nothing of it stays in the program. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static void translate( HINSTANCE instance )
{
    WCHAR in[MAX_PATH], out[MAX_PATH];
    char line[1024], *name;
    HMODULE mono = GetModuleHandleA( "mono-2.0-bdwgc.dll" );
    if (!mono) return;
    void *(*root)(void) = (void *)GetProcAddress( mono, "mono_get_root_domain" );
    void *(*attach)(void *) = (void *)GetProcAddress( mono, "mono_thread_attach" );
    void (*detach)(void *) = (void *)GetProcAddress( mono, "mono_thread_detach" );
    char *(*pmip)(void *) = (void *)GetProcAddress( mono, "mono_pmip" );
    if (!root || !attach || !detach || !pmip) return;
    GetModuleFileNameW( instance, in, MAX_PATH ); wcscpy( wcsrchr( in, '\\' ) + 1, L"addresses.txt" );
    wcscpy( out, in ); wcscat( out, L".new" );
    FILE *f = _wfopen( in, L"r" ), *g = _wfopen( out, L"w" );
    if (!f || !g) return;
    void *thread = attach( root() );
    while (fgets( line, sizeof(line), f ))
    {
        unsigned long long host, guest;
        if (sscanf( line, "%llx\t%llx", &host, &guest ) == 2 && guest && strstr( line, "\t?" ) && (name = pmip( (void *)guest )))
            fprintf( g, "%llx\t%llx\t%s\n", host, guest, name );
        else fputs( line, g );
    }
    detach( thread );
    fclose( f ); fclose( g );
    MoveFileExW( out, in, MOVEFILE_REPLACE_EXISTING );
}

static DWORD WINAPI worker( void *instance )
{
    WCHAR done[MAX_PATH];
    translate( instance );
    GetModuleFileNameW( instance, done, MAX_PATH ); wcscpy( wcsrchr( done, '\\' ) + 1, L"addresses.done" );
    CloseHandle( CreateFileW( done, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL ) );
    FreeLibraryAndExitThread( instance, 0 );
}

BOOL WINAPI DllMain( HINSTANCE instance, DWORD reason, void *reserved )
{
    if (reason != DLL_PROCESS_ATTACH) return TRUE;
    DisableThreadLibraryCalls( instance );
    HANDLE thread = CreateThread( NULL, 0, worker, instance, 0, NULL );
    if (!thread) return FALSE;
    CloseHandle( thread );
    return TRUE;
}
