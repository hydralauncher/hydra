/* time of unix calls that do real work in native code: GDI on memory bitmaps (win32u.so) */
#include <windows.h>
#include <stdio.h>
static double now(void) { LARGE_INTEGER c, f; QueryPerformanceCounter( &c ); QueryPerformanceFrequency( &f ); return c.QuadPart * 1e6 / f.QuadPart; }
int main(void)
{
    BITMAPINFO bi = { { sizeof(BITMAPINFOHEADER), 1024, -1024, 1, 32, BI_RGB } }; void *b1, *b2; HDC a = CreateCompatibleDC( NULL ), b = CreateCompatibleDC( NULL );
    SelectObject( a, CreateDIBSection( a, &bi, DIB_RGB_COLORS, &b1, NULL, 0 ) ); SelectObject( b, CreateDIBSection( b, &bi, DIB_RGB_COLORS, &b2, NULL, 0 ) );
    BLENDFUNCTION bf = { AC_SRC_OVER, 0, 128, 0 }; RECT r = { 0, 0, 1024, 1024 }; HBRUSH br = CreateSolidBrush( 0x123456 );
    const char *names[] = { "BitBlt 1024x1024", "StretchBlt to half", "AlphaBlend 1024x1024", "FillRect 1024x1024", "BitBlt 16x16", "SetPixel" };
    for (int k = 0; k < 6; k++)
    {
        double best = 1e18; int n = k < 4 ? 20 : 20000;
        for (int rep = 0; rep < 9; rep++)
        {
            double t = now();
            for (int i = 0; i < n; i++) switch (k)
            {
            case 0: BitBlt( a, 0, 0, 1024, 1024, b, 0, 0, SRCCOPY ); break;
            case 1: StretchBlt( a, 0, 0, 512, 512, b, 0, 0, 1024, 1024, SRCCOPY ); break;
            case 2: AlphaBlend( a, 0, 0, 1024, 1024, b, 0, 0, 1024, 1024, bf ); break;
            case 3: FillRect( a, &r, br ); break;
            case 4: BitBlt( a, 0, 0, 16, 16, b, 0, 0, SRCCOPY ); break;
            case 5: SetPixel( a, i & 1023, 5, i ); break;
            }
            t = (now() - t) / n; if (t < best) best = t;
        }
        printf( "%-22s %10.3f us\n", names[k], best );
    }
    return 0;
}
