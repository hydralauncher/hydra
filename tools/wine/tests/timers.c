/* Timers of a window that invalidates itself whenever it paints, as the installer of Rockstar's launcher does while it
 * waits for a timer to go on. Paints still come before a timer that has only just expired. */
#include <windows.h>
#include <stdio.h>

static int paints, timers, again;
static DWORD start;

static LRESULT CALLBACK proc(HWND win, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;
    if (msg == WM_PAINT)
    {
        BeginPaint(win, &ps); EndPaint(win, &ps); paints++;
        if (again) InvalidateRect(win, NULL, TRUE);
        if (again && GetTickCount() - start > 2000) PostQuitMessage(0);
        return 0;
    }
    if (msg == WM_TIMER) { timers++; return 0; }
    return DefWindowProcA(win, msg, wp, lp);
}

int main(void)
{
    WNDCLASSA wc = {0};
    MSG msg;
    HWND win;
    int i, first = 0, bad = 0;

    wc.lpfnWndProc = proc; wc.lpszClassName = "timers"; wc.hInstance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    win = CreateWindowA("timers", "timers", WS_POPUP | WS_VISIBLE, 0, 0, 300, 200, 0, 0, 0, 0);
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);

    /* 20 ms timers that are 10 to 20 ms late */
    for (i = 0; i < 20; i++)
    {
        SetTimer(win, 1, 20, NULL);
        Sleep(35);
        InvalidateRect(win, NULL, TRUE);
        if (GetMessageA(&msg, 0, 0, 0) && msg.message == WM_PAINT) first++;
        DispatchMessageA(&msg);
        KillTimer(win, 1);
        while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
    }
    printf("%s paint before a timer that has just expired: %d of 20\n", first >= 18 ? "ok  " : "FAIL", first);
    bad += first < 18;

    paints = timers = 0; again = 1; start = GetTickCount();
    SetTimer(win, 1, 20, NULL); InvalidateRect(win, NULL, TRUE);
    while (GetMessageA(&msg, 0, 0, 0)) DispatchMessageA(&msg);
    printf("%s endless paints for 2 s: %d timers, %d paints\n", timers >= 5 && paints > timers ? "ok  " : "FAIL", timers, paints);
    bad += !(timers >= 5 && paints > timers);
    return bad;
}
