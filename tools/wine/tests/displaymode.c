/* Changes of the display mode, as games make them: a smaller one and the first one again, quickly, from one or two
 * threads, with a full-screen window that comes up meanwhile, and before the program is in front.
 * It really changes the main display. Every line with "expect" says what macOS has to show at that moment; what macOS
 * does show comes from display-mode.c. The times are milliseconds since 1970.
 * displaymode.exe quick|threads|window|early|early-stay|crash|kill */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static DEVMODEW first, other;
static const char *test;
static HWND hwnd;

static long long now(void)
{
    FILETIME ft;
    GetSystemTimePreciseAsFileTime( &ft );
    return ((long long)ft.dwHighDateTime << 32 | ft.dwLowDateTime) / 10000 - 11644473600000ll;
}

static BOOL same( const DEVMODEW *a, const DEVMODEW *b )
{
    return a->dmPelsWidth == b->dmPelsWidth && a->dmPelsHeight == b->dmPelsHeight && a->dmDisplayFrequency == b->dmDisplayFrequency;
}

static void say( const char *what, const DEVMODEW *mode )
{
    printf( "%lld %s %s %lux%lu@%lu\n", now(), test, what, mode->dmPelsWidth, mode->dmPelsHeight, mode->dmDisplayFrequency );
    fflush( stdout );
}

/* like DXVK: what Windows already shows is not set again */
static DWORD WINAPI set( void *arg )
{
    DEVMODEW *mode = arg, current = { .dmSize = sizeof(current) };
    LONG ret;

    EnumDisplaySettingsW( NULL, ENUM_CURRENT_SETTINGS, &current );
    if (same( &current, mode )) { say( "leaves out", mode ); return 0; }
    ret = ChangeDisplaySettingsExW( NULL, mode, NULL, CDS_FULLSCREEN, NULL );
    say( ret ? "FAILS TO SET" : "sets", mode );
    return ret;
}

static void set_in_thread( DEVMODEW *mode )
{
    HANDLE thread = CreateThread( NULL, 0, set, mode, 0, NULL );
    MSG msg;

    while (MsgWaitForMultipleObjects( 1, &thread, FALSE, INFINITE, QS_ALLINPUT ) == WAIT_OBJECT_0 + 1)
        while (PeekMessageW( &msg, 0, 0, 0, PM_REMOVE )) DispatchMessageW( &msg );
    CloseHandle( thread );
}

static void wait( DWORD ms )
{
    DWORD end = GetTickCount() + ms;
    MSG msg;

    while ((int)(end - GetTickCount()) > 0)
    {
        while (PeekMessageW( &msg, 0, 0, 0, PM_REMOVE )) DispatchMessageW( &msg );
        Sleep( 10 );
    }
}

static BOOL expect( const DEVMODEW *mode )
{
    DEVMODEW current = { .dmSize = sizeof(current) };
    int width, height;
    RECT rect;

    wait( 2000 );
    say( "expect", mode );
    EnumDisplaySettingsW( NULL, ENUM_CURRENT_SETTINGS, &current );
    width = GetSystemMetrics( SM_CXSCREEN ); height = GetSystemMetrics( SM_CYSCREEN );
    /* winemac moves a window that is smaller than the screen below the menu bar. Windows doesn't */
    if (GetWindowRect( hwnd, &rect ))
    {
        say( rect.left || (rect.top && rect.top != 30) ? "WRONG POSITION in" : "window in", &current );
        printf( "the window is at %ld,%ld\n", rect.left, rect.top );
        if (rect.left || (rect.top && rect.top != 30)) return FALSE;
    }
    if (same( &current, mode ) && width == mode->dmPelsWidth && height == mode->dmPelsHeight) return TRUE;
    say( "WRONG IN WINDOWS:", &current );
    printf( "the screen is %dx%d\n", width, height );
    return FALSE;
}

static void window(void)
{
    hwnd = CreateWindowExW( WS_EX_TOPMOST, L"static", L"Hydra display mode test", WS_POPUP | WS_VISIBLE, 0, 0,
                            GetSystemMetrics( SM_CXSCREEN ), GetSystemMetrics( SM_CYSCREEN ), NULL, NULL, NULL, NULL );
    SetForegroundWindow( hwnd );
}

int main( int argc, char **argv )
{
    BOOL ok = TRUE;

    test = argc > 1 ? argv[1] : "quick";
    first.dmSize = other.dmSize = sizeof(first);
    EnumDisplaySettingsW( NULL, ENUM_CURRENT_SETTINGS, &first );
    /* a common size that isn't the present one */
    for (int i = 0; EnumDisplaySettingsW( NULL, i, &other ); i++)
        if (other.dmBitsPerPel == 32 && other.dmDisplayFrequency == 60 && other.dmPelsWidth >= 1280 && other.dmPelsWidth < first.dmPelsWidth) break;
    if (!other.dmPelsWidth || same( &first, &other )) { printf( "no other mode\n" ); return 77; }
    say( "starts with", &first );
    printf( "%lld ticks %llu\n", now(), GetTickCount64() ); fflush( stdout ); /* to compare with +timestamp */

    if (!strncmp( test, "early", 5 ))
    {
        /* no window yet, so another program is in front */
        set( &first ); set( &first ); set( &other ); set( &other );
        if (!strcmp( test, "early" )) { set( &first ); set( &first ); }
        window();
        ok = expect( strcmp( test, "early" ) ? &other : &first );
        set( &first );
        return !(expect( &first ) && ok);
    }

    if (strcmp( test, "window" )) { window(); wait( 1500 ); }
    if (!strcmp( test, "threads" ))
        for (int i = 0; i < 3; i++) { set_in_thread( &other ); set_in_thread( &other ); set_in_thread( &first ); set_in_thread( &first ); }
    else
    {
        set( &first ); set( &other );
        if (!strcmp( test, "window" )) window();
        set( &other );
        if (!strcmp( test, "crash" ) || !strcmp( test, "kill" ))
        {
            ok = expect( &other );
            say( "ends, then expect", &first );
            if (!strcmp( test, "crash" )) *(volatile int *)16 = 0;
            TerminateProcess( GetCurrentProcess(), ok ? 5 : 1 );
        }
        set( &first ); set( &first );
    }
    ok = expect( &first );
    set( &other ); ok = expect( &other ) && ok;
    set( &first ); ok = expect( &first ) && ok;
    return !ok;
}
