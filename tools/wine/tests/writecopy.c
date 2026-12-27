/* The protection of a page of the program's own image before and after it is changed: writecopy.exe <1|0>: copied or not */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static char block[4 * 65536] = { 1 }; /* nobody writes to it */

int main( int argc, char **argv )
{
    int copied = argc > 1 && atoi( argv[1] );
    DWORD want[5] = { PAGE_WRITECOPY, copied ? PAGE_READWRITE : PAGE_WRITECOPY, PAGE_READONLY, copied ? PAGE_READWRITE : PAGE_WRITECOPY, PAGE_WRITECOPY }, got[5];
    char *data = (char *)(((UINT_PTR)block + 65535) & ~65535), *page = data + 65536;
    MEMORY_BASIC_INFORMATION info;
    int bad = 0;

    VirtualQuery( page, &info, sizeof(info) ); got[0] = info.Protect;
    VirtualProtect( page, 65536, PAGE_READONLY, &got[1] );
    VirtualProtect( page, 65536, PAGE_READWRITE, &got[2] );
    VirtualQuery( page, &info, sizeof(info) ); got[3] = info.Protect;
    if (copied && info.RegionSize != 65536) { printf( "a region of %x bytes\n", (int)info.RegionSize ); bad = 1; }
    VirtualQuery( data, &info, sizeof(info) ); got[4] = info.Protect; /* its neighbour stays as it was */
    page[5] = 7; bad |= page[5] != 7;
    for (int i = 0; i < 5; i++) { printf( "%lx (%lx) ", got[i], want[i] ); bad |= got[i] != want[i]; }
    printf( "%s\n", bad ? "FAIL" : "ok" );
    return bad;
}
