/* The translator remembers which blocks jump to which. A program that keeps rewriting code, and one that brings much new
 * code, must not make it keep that for ever: each rewrite of a block with 64 callers once cost 3.7 KB. Without
 * arguments it fails if the first makes the process grow. "links.exe code" prints the same for much code. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <psapi.h>

typedef unsigned char u8;
typedef int (*func)(void);

static double mb(void)
{
    PROCESS_MEMORY_COUNTERS c;
    GetProcessMemoryInfo( GetCurrentProcess(), &c, sizeof(c) );
    return c.WorkingSetSize / 1048576.0;
}
static void jump( u8 *p, u8 *to ) { int d = to - (p + 5); p[0] = 0xe9; memcpy( p + 1, &d, 4 ); }

static int rewrite(void)
{
    u8 *p = VirtualAlloc( 0, 65536, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
    double first = 0, last;
    int i, r;

    p[0] = 0xb8; p[5] = 0xc3; /* mov eax,round; ret */
    for (i = 0; i < 64; i++) jump( p + 8192 + i * 16, p );
    for (r = 1; r <= 20000; r++)
    {
        memcpy( p + 1, &r, 4 );
        FlushInstructionCache( GetCurrentProcess(), p, 6 );
        for (i = 0; i < 64; i++) if (((func)(p + 8192 + i * 16))() != r) { printf( "FAIL: old code in round %d\n", r ); return 1; }
        if (r == 2000) first = mb();
    }
    last = mb();
    printf( "%s: 18000 rewrites, %.1f to %.1f MB\n", last - first < 20 ? "ok" : "FAIL", first, last );
    return last - first >= 20;
}

static void much_code(void)
{
    enum { COUNT = 200000 };
    int r, i, k;

    for (r = 0; r < 24; r++)
    {
        u8 *p = VirtualAlloc( 0, COUNT * 16, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE );
        static const u8 branch[] = { 0x85, 0xc0, 0x0f, 0x84, 7, 0, 0, 0 }; /* test eax,eax; jz next */
        for (i = 0; i < COUNT; i++)
        {
            u8 *c = p + i * 16;
            if (i % 500 == 499) *c = 0xc3;
            else { memcpy( c, branch, 8 ); jump( c + 8, c + 16 ); }
        }
        for (k = 0; k < 2; k++) for (i = 0; i < COUNT; i += 500) ((func)(p + i * 16))();
        VirtualFree( p, 0, MEM_RELEASE );
        printf( "round %d: %.1f MB\n", r + 1, mb() );
    }
}

int main( int argc, char **argv )
{
    if (argc > 1 && !strcmp( argv[1], "code" )) { much_code(); return 0; }
    return rewrite();
}
