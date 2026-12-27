// A program that dies with d3d9.dll loaded, before it has called Direct3DCreate9: with an
// exception code that ends every process. run.py --caches looks where the crash report went.
#include <windows.h>

int main()
{
    if (!LoadLibraryA("d3d9.dll"))
        return 3;
    RaiseException(0xC0000374, EXCEPTION_NONCONTINUABLE, 0, nullptr); // STATUS_HEAP_CORRUPTION
    return 4;
}
