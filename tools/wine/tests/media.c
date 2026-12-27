/* Media entry points of a build that can't play media: each must return, with an error or an object. */
#define COBJMACROS
#include <initguid.h>
#include <windows.h>
#include <dshow.h>
#include <stdio.h>

static int failed;

static void check( const char *name, HRESULT hr, void *object )
{
    BOOL ok = SUCCEEDED(hr) == !!object;
    printf( "%s: %08lx, %s%s\n", name, (unsigned long)hr, object ? "an object" : "no object", ok ? "" : " (wrong)" );
    fflush( stdout );
    failed |= !ok;
}

int main(void)
{
    /* pack header and system header of an MPEG-1 stream */
    static const unsigned char mpeg[4096] = { 0, 0, 1, 0xba, 0x21, 0, 1, 0, 1, 0x80, 0, 1, 0, 0, 1, 0xbb, 0, 6, 0x80, 0, 1, 0, 0x20, 0x7f };
    HMODULE wmvcore = LoadLibraryA( "wmvcore.dll" );
    HRESULT (WINAPI *create)( IUnknown *, DWORD, void ** );
    HRESULT (WINAPI *create_priv)( void ** );
    WCHAR dir[MAX_PATH], file[MAX_PATH];
    IGraphBuilder *graph = NULL;
    HANDLE handle;
    DWORD size;
    HRESULT hr;
    void *p;

    CoInitializeEx( NULL, COINIT_APARTMENTTHREADED );
#define READER(n) p = (void *)1; create = (void *)GetProcAddress( wmvcore, n ); hr = create( NULL, 0, &p ); check( n, hr, p );
#define PRIV(n) p = (void *)1; create_priv = (void *)GetProcAddress( wmvcore, n ); hr = create_priv( &p ); check( n, hr, p );
    READER( "WMCreateSyncReader" ) READER( "WMCreateReader" )
    PRIV( "WMCreateSyncReaderPriv" ) PRIV( "WMCreateReaderPriv" )

    GetTempPathW( MAX_PATH, dir );
    GetTempFileNameW( dir, L"mpg", 0, file );
    handle = CreateFileW( file, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL );
    WriteFile( handle, mpeg, sizeof(mpeg), &size, NULL );
    CloseHandle( handle );
    hr = CoCreateInstance( &CLSID_FilterGraph, NULL, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder, (void **)&graph );
    check( "FilterGraph", hr, graph );
    if (graph)
    {
        hr = IGraphBuilder_RenderFile( graph, file, NULL );
        printf( "RenderFile: %08lx\n", (unsigned long)hr );
        IGraphBuilder_Release( graph );
    }
    DeleteFileW( file );
    puts( failed ? "failed" : "the program went on" );
    return failed;
}
