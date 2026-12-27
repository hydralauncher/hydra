/* app-window <class> <child class>: waits for a program's main window, prints its title and
 * the start of a child's text, then closes it as its own close button would. */
#include <windows.h>
#include <stdio.h>

static HWND child;
static const char *want;
static BOOL CALLBACK each(HWND w, LPARAM l)
{
    char name[128];
    GetClassNameA(w, name, sizeof(name));
    if (!strcmp(name, want) && IsWindowVisible(w)) { child = w; return FALSE; }
    return TRUE;
}

int main(int argc, char **argv)
{
    HWND w = NULL; char title[512] = "", text[200] = ""; int i; RECT r; DWORD_PTR res;
    for (i = 0; i < 200 && !((w = FindWindowA(argv[1], NULL)) && IsWindowVisible(w)); i++) Sleep(100);
    if (!w) { printf("no window of class %s\n", argv[1]); return 1; }
    Sleep(1500);
    want = argv[2]; EnumChildWindows(w, each, 0);
    GetWindowTextA(w, title, sizeof(title)); GetWindowRect(w, &r);
    if (child) SendMessageTimeoutA(child, WM_GETTEXT, sizeof(text), (LPARAM)text, SMTO_ABORTIFHUNG, 5000, &res);
    printf("window \"%s\" %ldx%ld, %s says \"%s\"\n", title, r.right - r.left, r.bottom - r.top, want, text);
    PostMessageA(w, WM_CLOSE, 0, 0);
    for (i = 0; i < 100 && IsWindow(w); i++) Sleep(100);
    printf("%s\n", IsWindow(w) ? "did not close" : "closed");
    return IsWindow(w) || !text[0];
}
