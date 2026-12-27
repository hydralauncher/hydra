/* OpenGL contexts that are created and deleted again, as games do when they look for extensions. No window is shown.
 * glcontext.exe <times> [threads] */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static int times;

static DWORD WINAPI run( void *arg )
{
    PIXELFORMATDESCRIPTOR pfd = { sizeof(pfd), 1, PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER, PFD_TYPE_RGBA, 32 };
    HWND hwnd = CreateWindowA( "static", "gl", WS_POPUP, 0, 0, 64, 64, NULL, NULL, NULL, NULL );
    HDC hdc = GetDC( hwnd );
    int i;

    pfd.cDepthBits = 24;
    if (!SetPixelFormat( hdc, ChoosePixelFormat( hdc, &pfd ), &pfd )) return 0;
    for (i = 0; i < times; i++)
    {
        HGLRC context = wglCreateContext( hdc );
        if (!context) break;
        if (i % 2 && !wglMakeCurrent( hdc, context )) break;
        wglMakeCurrent( NULL, NULL );
        if (!wglDeleteContext( context )) break;
    }
    ReleaseDC( hwnd, hdc ); DestroyWindow( hwnd );
    return i;
}

int main( int argc, char **argv )
{
    int count = argc > 2 ? atoi( argv[2] ) : 1, bad = 0;
    HANDLE threads[16];
    DWORD done;

    times = argc > 1 ? atoi( argv[1] ) : 100;
    for (int i = 0; i < count; i++) threads[i] = CreateThread( NULL, 0, run, NULL, 0, NULL );
    for (int i = 0; i < count; i++)
    {
        WaitForSingleObject( threads[i], INFINITE ); GetExitCodeThread( threads[i], &done );
        printf( "%lu of %d contexts created and deleted\n", done, times ); bad |= done != times;
    }
    return bad;
}
