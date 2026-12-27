// The Windows half of native/glass.m: loading it has Wine load the Unix half.
#include <windows.h>

LONG WINAPI __wine_init_unix_call(void);

BOOL WINAPI DllMain(HINSTANCE module, DWORD reason, void *reserved)
{
    (void)module, (void)reserved;
    return reason != DLL_PROCESS_ATTACH || !__wine_init_unix_call();
}
