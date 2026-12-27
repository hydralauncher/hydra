/* Opens a window, paints it, checks the pixels, and closes itself after the
 * number of seconds in argv[1] (default 3). Takes no input. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static int paints;
static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps; RECT r; HBRUSH b;
    switch (m) {
    case WM_PAINT:
        BeginPaint(w, &ps); GetClientRect(w, &r);
        b = CreateSolidBrush(RGB(16, 96, 160)); FillRect(ps.hdc, &r, b); DeleteObject(b);
        SetTextColor(ps.hdc, RGB(255, 255, 255)); SetBkMode(ps.hdc, TRANSPARENT);
        DrawTextW(ps.hdc, L"Hydra runtime test", -1, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        EndPaint(w, &ps); paints++; return 0;
    case WM_TIMER: DestroyWindow(w); return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcW(w, m, wp, lp);
}

int main(int argc, char **argv)
{
    WNDCLASSW wc = { 0, proc, 0, 0, GetModuleHandleW(NULL), NULL, NULL, NULL, NULL, L"HydraTest" };
    HWND w; MSG msg; RECT r; HDC dc; COLORREF corner; SIZE text = {0}; int seconds = argc > 1 ? atoi(argv[1]) : 3;
    setvbuf(stdout, NULL, _IONBF, 0);
    if (!RegisterClassW(&wc)) return printf("FAILED: RegisterClass %lu\n", GetLastError()), 1;
    w = CreateWindowExW(WS_EX_NOACTIVATE, L"HydraTest", L"Hydra runtime test", WS_OVERLAPPEDWINDOW, 80, 80, 480, 240, NULL, NULL, wc.hInstance, NULL);
    if (!w) return printf("FAILED: CreateWindow %lu\n", GetLastError()), 1;
    ShowWindow(w, SW_SHOWNOACTIVATE); UpdateWindow(w); GetWindowRect(w, &r);
    dc = GetDC(w); corner = GetPixel(dc, 5, 5); GetTextExtentPoint32W(dc, L"Hydra", 5, &text); ReleaseDC(w, dc);
    printf("window %p at %ld,%ld size %ldx%ld visible=%d screen=%dx%d pixel=%06lx text=%ldx%ld\n", w, r.left, r.top,
           r.right - r.left, r.bottom - r.top, IsWindowVisible(w), GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN),
           (unsigned long)corner, text.cx, text.cy);
    SetTimer(w, 1, seconds * 1000, NULL);
    while (GetMessageW(&msg, NULL, 0, 0) > 0) DispatchMessageW(&msg);
    printf("%s: %d paints\n", paints && corner == RGB(16, 96, 160) && text.cx ? "PASSED" : "FAILED", paints);
    return !(paints && corner == RGB(16, 96, 160) && text.cx);
}
