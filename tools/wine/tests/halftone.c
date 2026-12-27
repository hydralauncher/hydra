/* Pictures that are scaled with STRETCH_HALFTONE: the same pixels as before it was made faster, and how long it takes.
 *
 * halftone.exe           compares the hash of all cases with the one of Wine 12.0-rc3
 * halftone.exe cases     prints the hash of every group of cases, to find a difference between two builds
 * halftone.exe all       prints every case
 * halftone.exe time      milliseconds for a large picture in a window of 1028x600
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define EXPECTED 0xba04974ccde4d05dull

static unsigned long long state;
static int verbose;
static unsigned rnd(void)
{
    state ^= state << 13; state ^= state >> 7; state ^= state << 17;
    return state >> 11;
}
static int range(int a, int b) { return a + (int)(rnd() % (unsigned)(b - a + 1)); }

struct format { const char *name; int bits, compression; DWORD masks[3]; };
static const struct format formats[] =
{
    { "8888", 32, BI_RGB },
    { "888", 24, BI_RGB },
    { "555", 16, BI_RGB },
    { "565", 16, BI_BITFIELDS, { 0xf800, 0x07e0, 0x001f } },
    { "444", 16, BI_BITFIELDS, { 0x0f00, 0x00f0, 0x000f } },
    { "bgr32", 32, BI_BITFIELDS, { 0x000000ff, 0x0000ff00, 0x00ff0000 } },
    { "10bit", 32, BI_BITFIELDS, { 0x3ff00000, 0x000ffc00, 0x000003ff } },
    { "8", 8, BI_RGB },
    { "4", 4, BI_RGB },
    { "1", 1, BI_RGB },
};
#define FORMATS (sizeof(formats) / sizeof(formats[0]))

struct info { BITMAPINFOHEADER h; RGBQUAD colors[256]; };

static int stride(int w, int bits) { return (w * bits + 31) / 32 * 4; }

static void fill_info(struct info *i, const struct format *f, int w, int h)
{
    int n;
    memset(i, 0, sizeof(*i));
    i->h.biSize = sizeof(i->h); i->h.biWidth = w; i->h.biHeight = h; i->h.biPlanes = 1;
    i->h.biBitCount = f->bits; i->h.biCompression = f->compression;
    if (f->compression == BI_BITFIELDS) memcpy(i->colors, f->masks, sizeof(f->masks));
    if (f->bits <= 8)
    {
        i->h.biClrUsed = 1 << f->bits;
        for (n = 0; n < 1 << f->bits; n++)
        {
            i->colors[n].rgbRed = n * 37 + 11; i->colors[n].rgbGreen = n * 91 + 200; i->colors[n].rgbBlue = n * 173 + 60;
        }
    }
}

static unsigned char *picture(const struct format *f, int w, int h, int kind)
{
    int size = stride(w, f->bits) * h, i, s = stride(w, f->bits);
    unsigned char *p = malloc(size);
    for (i = 0; i < size; i++)
        p[i] = kind == 0 ? rnd() : kind == 1 ? (i % s) * 255 / s + i / s : (rnd() & 1 ? 255 : 0);
    return p;
}

static unsigned long long hash(unsigned long long h, const void *data, int size)
{
    const unsigned char *p = data;
    while (size--) h = (h ^ *p++) * 0x100000001b3ull;
    return h;
}

/* one picture into a bitmap that already holds something, whole or clipped, straight or mirrored */
static unsigned long long one(unsigned long long h, const struct format *sf, const struct format *df, int big)
{
    static const int sizes[] = { 1, 2, 3, 4, 5, 7, 8, 15, 16, 17, 31, 33, 64, 100, 129, 257 };
    struct info si, di;
    int sw = big ? range(200, 900) : sizes[rnd() % 16], sh = big ? range(200, 700) : sizes[rnd() % 16];
    int dw = big ? range(200, 700) : sizes[rnd() % 16], dh = big ? range(200, 500) : sizes[rnd() % 16];
    int bw = dw + range(0, 9), bh = dh + range(0, 9), x = range(-3, 9), y = range(-3, 9);
    int sx = 0, sy = 0, w = sw, hh = sh, ret, use_blt = rnd() % 3 == 0, clip = rnd() % 3;
    unsigned char *src = picture(sf, sw, sh, rnd() % 3);
    void *bits, *sbits;
    HDC dc = CreateCompatibleDC(0), sdc;
    HBITMAP bmp, sbmp;
    HRGN rgn;

    fill_info(&si, sf, sw, rnd() & 1 ? sh : -sh);
    fill_info(&di, df, bw, rnd() & 1 ? bh : -bh);
    if (rnd() % 3 == 0 && sw > 2 && sh > 2)   /* a part of it */
    {
        sx = range(0, sw / 2); sy = range(0, sh / 2); w = range(1, sw - sx); hh = range(1, sh - sy);
    }
    if (rnd() % 4 == 0) { x += dw; dw = -dw; }
    if (rnd() % 4 == 0) { y += dh; dh = -dh; }
    if (rnd() % 8 == 0) { sx += w; w = -w; }
    if (rnd() % 8 == 0) { sy += hh; hh = -hh; }

    bmp = CreateDIBSection(dc, (BITMAPINFO *)&di, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!bmp) { printf("FAIL no bitmap of %s\n", df->name); exit(1); }
    memset(bits, 0x5a, stride(bw, df->bits) * bh);
    SelectObject(dc, bmp);
    if (clip)
    {
        int cx = range(0, bw - 1), cy = range(0, bh - 1);
        rgn = CreateRectRgn(cx, cy, cx + range(1, bw), cy + range(1, bh));
        if (clip == 2)
        {
            HRGN more = CreateRectRgn(range(0, bw), range(0, bh), range(0, bw), range(0, bh));
            CombineRgn(rgn, rgn, more, RGN_XOR); DeleteObject(more);
        }
        SelectClipRgn(dc, rgn); DeleteObject(rgn);
    }
    SetStretchBltMode(dc, HALFTONE); SetBrushOrgEx(dc, 0, 0, NULL);
    if (use_blt)
    {
        sdc = CreateCompatibleDC(0);
        sbmp = CreateDIBSection(sdc, (BITMAPINFO *)&si, DIB_RGB_COLORS, &sbits, NULL, 0);
        memcpy(sbits, src, stride(sw, sf->bits) * sh);
        SelectObject(sdc, sbmp);
        ret = StretchBlt(dc, x, y, dw, dh, sdc, sx, sy, w, hh, rnd() % 5 ? SRCCOPY : SRCINVERT);
        DeleteDC(sdc); DeleteObject(sbmp);
    }
    else ret = StretchDIBits(dc, x, y, dw, dh, sx, sy, w, hh, src, (BITMAPINFO *)&si, DIB_RGB_COLORS, rnd() % 5 ? SRCCOPY : SRCINVERT);
    GdiFlush();
    h = hash(h, &ret, sizeof(ret));
    h = hash(h, bits, stride(bw, df->bits) * bh);
    if (verbose) printf("%s->%s src %dx%d (%d) part %d,%d %dx%d dst %dx%d (%d) at %d,%d %dx%d blt %d clip %d rop %d: %016llx\n", sf->name, df->name, sw, sh, (int)si.h.biHeight,
                        sx, sy, w, hh, bw, bh, (int)di.h.biHeight, x, y, dw, dh, use_blt, clip, ret, hash(0, bits, stride(bw, df->bits) * bh));
    DeleteDC(dc); DeleteObject(bmp); free(src);
    return h;
}

static double now(void)
{
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t); QueryPerformanceFrequency(&f);
    return t.QuadPart * 1000.0 / f.QuadPart;
}
static int by_value(const void *a, const void *b) { double d = *(double *)a - *(double *)b; return d < 0 ? -1 : d > 0; }

static void timing(const struct format *f, int sw, int sh, int dw, int dh, int clip, int mode)
{
    struct info si, di;
    unsigned char *src = picture(f, sw, sh, 1);
    double t[30];
    void *bits;
    HDC dc = CreateCompatibleDC(0);
    HBITMAP bmp;
    int i;
    fill_info(&si, f, sw, sh); fill_info(&di, &formats[0], dw, -dh);
    bmp = CreateDIBSection(dc, (BITMAPINFO *)&di, DIB_RGB_COLORS, &bits, NULL, 0);
    SelectObject(dc, bmp);
    if (clip) { HRGN rgn = CreateRectRgn(100, 100, 300, 120); SelectClipRgn(dc, rgn); DeleteObject(rgn); }
    SetStretchBltMode(dc, mode);
    for (i = 0; i < 30; i++)
    {
        double s = now();
        StretchDIBits(dc, 0, 0, dw, dh, 0, 0, sw, sh, src, (BITMAPINFO *)&si, DIB_RGB_COLORS, SRCCOPY);
        GdiFlush(); t[i] = now() - s;
    }
    qsort(t, 30, sizeof(t[0]), by_value);
    printf("%-6s %dx%d -> %dx%d%s%s: median %.3f ms, fastest %.3f, slowest %.3f\n", f->name, sw, sh, dw, dh,
           clip ? ", 200x20 of it" : "", mode == HALFTONE ? "" : ", COLORONCOLOR", t[15], t[0], t[29]);
    DeleteDC(dc); DeleteObject(bmp); free(src);
}

int main(int argc, char **argv)
{
    unsigned long long all = 0xcbf29ce484222325ull, h;
    unsigned s, d, i, n = 0;
    int cases = argc > 1 && !strcmp(argv[1], "cases");
    verbose = argc > 1 && !strcmp(argv[1], "all");

    if (argc > 1 && !strcmp(argv[1], "time"))
    {
        timing(&formats[0], 3840, 2160, 1028, 600, 0, HALFTONE);
        timing(&formats[0], 1920, 1080, 1028, 600, 0, HALFTONE);
        timing(&formats[0], 3840, 2160, 2056, 1200, 0, HALFTONE);
        timing(&formats[0], 640, 360, 1028, 600, 0, HALFTONE);
        timing(&formats[0], 3840, 2160, 1028, 600, 1, HALFTONE);
        timing(&formats[0], 3840, 2160, 1028, 600, 0, COLORONCOLOR);
        timing(&formats[1], 3840, 2160, 1028, 600, 0, HALFTONE);
        timing(&formats[1], 3840, 2160, 1028, 600, 1, HALFTONE);
        timing(&formats[3], 3840, 2160, 1028, 600, 0, HALFTONE);
        return 0;
    }
    for (s = 0; s < FORMATS; s++) for (d = 0; d < FORMATS; d++)
    {
        state = 0x9e3779b97f4a7c15ull + s * 1000 + d;
        h = 0xcbf29ce484222325ull;
        for (i = 0; i < 150; i++, n++) h = one(h, &formats[s], &formats[d], 0);
        for (i = 0; i < 2; i++, n++) h = one(h, &formats[s], &formats[d], 1);
        if (cases) printf("%s to %s: %016llx\n", formats[s].name, formats[d].name, h);
        all = hash(all, &h, sizeof(h));
    }
    printf("%s %u pictures, hash %016llx\n", all == EXPECTED ? "ok  " : "FAIL", n, all);
    return all != EXPECTED;
}
