/* How much memory a 32-bit program that isn't marked as large address aware gets.
 * address-space.exe <2|4>: the GB that it should be */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main( int argc, char **argv )
{
    int want = argc > 1 ? atoi( argv[1] ) : 4, blocks = 0, high = 0, bad = 0;
    static BYTE *all[4096];
    MEMORYSTATUS status = { sizeof(status) };
    SYSTEM_INFO info;

    if (((IMAGE_NT_HEADERS *)((BYTE *)GetModuleHandleA( NULL ) + ((IMAGE_DOS_HEADER *)GetModuleHandleA( NULL ))->e_lfanew))->FileHeader.Characteristics
        & IMAGE_FILE_LARGE_ADDRESS_AWARE) { printf( "built with the flag\n" ); return 2; }
    GetSystemInfo( &info );
    GlobalMemoryStatus( &status );
    /* the memory has to work, not only to exist: every 16 MB block is written and read, in one place */
    while (blocks < 4096 && (all[blocks] = VirtualAlloc( NULL, 16 << 20, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE )))
    {
        if ((UINT_PTR)all[blocks] >= 0x80000000) high++;
        memset( all[blocks] + 4096, blocks, 4096 );
        blocks++;
    }
    for (int i = 0; i < blocks; i++) if (all[i][4096] != (BYTE)i || all[i][8191] != (BYTE)i) bad++;
    printf( "%d MB in blocks of 16 MB, %d MB of them above 2 GB, %d blocks damaged; top %p, GlobalMemoryStatus %Iu MB, RAM %Iu MB\n",
            blocks * 16, high * 16, bad, info.lpMaximumApplicationAddress, status.dwTotalVirtual >> 20, status.dwTotalPhys >> 20 );
    if (status.dwTotalPhys > MAXLONG) return 1;
    if (want == 4) return !(blocks * 16 > 3000 && high && !bad && status.dwTotalVirtual >> 20 > 4000);
    return !(blocks * 16 < 2048 && !high && !bad && status.dwTotalVirtual >> 20 <= 2048);
}
