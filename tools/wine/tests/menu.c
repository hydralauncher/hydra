/* A menu bar with an owner-drawn item, laid out again by the calls that ask where its items are.
 * Wine used to send WM_MEASUREITEM with its USER lock held there and stopped with an assertion.
 * The window stays hidden. */
#include <stdio.h>
#include <windows.h>

static int measured;

static LRESULT CALLBACK proc( HWND hwnd, UINT msg, WPARAM wp, LPARAM lp )
{
    if (msg == WM_MEASUREITEM)
    {
        ((MEASUREITEMSTRUCT *)lp)->itemWidth = 40;
        ((MEASUREITEMSTRUCT *)lp)->itemHeight = 20;
        measured++;
        return TRUE;
    }
    return msg == WM_DRAWITEM ? TRUE : DefWindowProcA( hwnd, msg, wp, lp );
}

int main(void)
{
    WNDCLASSA cls = { .lpfnWndProc = proc, .hInstance = GetModuleHandleA( NULL ), .lpszClassName = "menu test" };
    HMENU menu = CreateMenu();
    RECT rect = { 0 };
    int before, by_rect, by_point, pos;
    HWND hwnd;
    POINT pt;

    RegisterClassA( &cls );
    AppendMenuA( menu, MF_OWNERDRAW, 1, NULL );
    hwnd = CreateWindowA( "menu test", "", WS_OVERLAPPEDWINDOW, 0, 0, 400, 300, NULL, menu, cls.hInstance, NULL );
    if (!hwnd) return 1;

    /* a new item makes the layout invalid */
    AppendMenuA( menu, MF_OWNERDRAW, 2, NULL );
    before = measured;
    if (!GetMenuItemRect( hwnd, menu, 1, &rect )) return 2;
    by_rect = measured - before;
    printf( "GetMenuItemRect: measured %d, width %ld\n", by_rect, rect.right - rect.left );

    pt.x = (rect.left + rect.right) / 2;
    pt.y = (rect.top + rect.bottom) / 2;
    AppendMenuA( menu, MF_OWNERDRAW, 3, NULL );
    before = measured;
    pos = MenuItemFromPoint( hwnd, menu, pt );
    by_point = measured - before;
    printf( "MenuItemFromPoint: measured %d, item %d\n", by_point, pos );

    DestroyWindow( hwnd );
    if (by_rect < 2 || by_point < 3 || rect.right - rect.left < 40 || pos != 1) return 3;
    puts( "menu ok" );
    return 0;
}
