/* A second process draws into windows of the first one, as the GPU process of Chromium does. The owner reads the pixels
 * of its window back, so this needs no visible window. "foreign draw <window...>" is the part in the second process. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures;
static void expect( HWND hwnd, const char *what, int x, int y, COLORREF want )
{
    HDC dc = GetDC( hwnd );
    COLORREF got = GetPixel( dc, x, y );
    ReleaseDC( hwnd, dc );
    if (got == want) return;
    failures++;
    printf( "%s: pixel %d,%d is %06x, not %06x\n", what, x, y, (unsigned)got, (unsigned)want );
}

static void pump( DWORD ms, HANDLE until )
{
    DWORD end = GetTickCount() + ms;
    MSG msg;
    while ((int)(end - GetTickCount()) > 0)
    {
        while (PeekMessageW( &msg, 0, 0, 0, PM_REMOVE )) { TranslateMessage( &msg ); DispatchMessageW( &msg ); }
        if (until && WaitForSingleObject( until, 0 ) == WAIT_OBJECT_0) return;
        MsgWaitForMultipleObjects( until ? 1 : 0, &until, FALSE, 10, QS_ALLINPUT );
    }
}

static void fill( HWND hwnd, int l, int t, int r, int b, COLORREF color )
{
    HBRUSH brush = CreateSolidBrush( color );
    RECT rect = { l, t, r, b };
    HDC dc = GetDC( hwnd );
    FillRect( dc, &rect, brush );
    ReleaseDC( hwnd, dc );
    DeleteObject( brush );
}

static int draw( HWND top, HWND child )
{
    BITMAPINFO info = { { sizeof(info.bmiHeader), 64, -32, 1, 32 } };
    HDC dc, mem = CreateCompatibleDC( 0 );
    DWORD *bits;
    int i;

    /* a fill, then a bitmap as Chromium has it: a bottom-less top-down DIB of 32 bits, alpha 0 and 255 */
    fill( top, 10, 10, 50, 50, RGB( 255, 0, 0 ) );
    fill( child, 0, 0, 20, 20, RGB( 0, 0, 255 ) );
    SelectObject( mem, CreateDIBSection( 0, &info, DIB_RGB_COLORS, (void **)&bits, 0, 0 ) );
    for (i = 0; i < 64 * 32; i++) bits[i] = (i & 1 ? 0xff000000 : 0) | 0x00ffff00;
    dc = GetDC( top );
    if (!BitBlt( dc, 100, 60, 64, 32, mem, 0, 0, SRCCOPY )) printf( "BitBlt failed\n" );
    ReleaseDC( top, dc );
    GdiFlush();
    return 0;
}

int main( int argc, char **argv )
{
    WNDCLASSW cls = { 0, DefWindowProcW, 0, 0, GetModuleHandleW( NULL ), 0, 0, 0, NULL, L"hydra foreign" };
    HWND top, child;
    int round;

    setvbuf( stdout, NULL, _IONBF, 0 );
    if (argc == 4) return draw( (HWND)(size_t)strtoul( argv[2], 0, 16 ), (HWND)(size_t)strtoul( argv[3], 0, 16 ) );
    RegisterClassW( &cls );
    top = CreateWindowW( cls.lpszClassName, L"foreign", WS_POPUP | WS_CLIPCHILDREN, 50, 50, 300, 200, 0, 0, 0, 0 );
    child = CreateWindowW( cls.lpszClassName, L"child", WS_CHILD | WS_VISIBLE, 200, 100, 60, 60, top, 0, 0, 0 );
    ShowWindow( top, SW_SHOWNOACTIVATE );
    for (round = 0; round < 3; round++)
    {
        STARTUPINFOA si = { sizeof(si) };
        PROCESS_INFORMATION pi;
        int w = 300 + round * 40;
        char cmd[600];

        /* another size means another surface */
        SetWindowPos( top, 0, 50, 50, w, 200, SWP_NOZORDER | SWP_NOACTIVATE );
        pump( 50, 0 );
        fill( top, 0, 0, w, 200, RGB( 0, 128, 0 ) );
        fill( child, 0, 0, 60, 60, RGB( 0, 128, 0 ) );
        expect( top, "own drawing", 20, 20, RGB( 0, 128, 0 ) );
        snprintf( cmd, sizeof(cmd), "\"%s\" draw %x %x", argv[0], (unsigned)(size_t)top, (unsigned)(size_t)child );
        if (!CreateProcessA( NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi )) return 2;
        pump( 10000, pi.hProcess );
        pump( 100, 0 );
        expect( top, "fill", 20, 20, RGB( 255, 0, 0 ) );
        expect( top, "around the fill", 60, 20, RGB( 0, 128, 0 ) );
        expect( top, "bitmap", 100, 60, RGB( 255, 255, 0 ) );
        expect( top, "bitmap", 163, 91, RGB( 255, 255, 0 ) );
        expect( top, "around the bitmap", 164, 92, RGB( 0, 128, 0 ) );
        expect( child, "child", 5, 5, RGB( 0, 0, 255 ) );
        expect( child, "around the child", 25, 25, RGB( 0, 128, 0 ) );
        CloseHandle( pi.hProcess ); CloseHandle( pi.hThread );
    }
    puts( failures ? "foreign FAILED" : "foreign ok" );
    return failures != 0;
}
