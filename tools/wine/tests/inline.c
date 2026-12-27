/* Functions that FEX puts into the translated code instead of calling the native ones: the same results as those,
 * for every kind of slot, in many threads, and while the program changes the code of the functions. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static LONG failures;
#define CHECK(ok, ...) do { if (!(ok) && InterlockedIncrement( &failures ) < 20) { printf( __VA_ARGS__ ); printf( "\n" ); fflush( stdout ); } } while (0)

static DWORD slots[200], count;
static DWORD (WINAPI *volatile get_id)(void);
static void *(WINAPI *volatile get_tls)( DWORD );
static BOOL (WINAPI *volatile get_counter)( LARGE_INTEGER * );

static DWORD WINAPI thread( void *arg )
{
    LARGE_INTEGER last = {{0}}, now, freq;
    ULONG64 start_ticks = GetTickCount64(), ticks;
    LONG64 start;
    volatile float f = 1.0f;

    QueryPerformanceFrequency( &freq );
    get_counter( &now ); start = now.QuadPart;
    for (DWORD i = 0; i < count; i++) TlsSetValue( slots[i], (void *)(((ULONG_PTR)GetCurrentThreadId() << 8) + i) );
    for (int round = 0; round < 3000; round++)
    {
        f = f * 1.0001f + 0.5f; /* the native functions run in another floating point mode */
        CHECK( get_id() == (DWORD)(ULONG_PTR)((void **)NtCurrentTeb())[sizeof(void *) == 8 ? 9 : 9], "wrong thread id %lx", get_id() );
        for (DWORD i = round % 7; i < count; i += 7)
        {
            SetLastError( 1234 );
            void *value = get_tls( slots[i] );
            DWORD error = GetLastError();
            CHECK( value == (void *)(((ULONG_PTR)GetCurrentThreadId() << 8) + i) && !error, "slot %lu is %p, error %lu", slots[i], value, error );
        }
        SetLastError( 1234 );
        CHECK( !get_tls( 5000 ) && GetLastError() == ERROR_INVALID_PARAMETER, "slot 5000 gives error %lu", GetLastError() );
        now.QuadPart = 0;
        CHECK( get_counter( &now ) == TRUE && now.QuadPart >= last.QuadPart, "counter went from %lld to %lld", last.QuadPart, now.QuadPart );
        last = now;
    }
    Sleep( 200 );
    get_counter( &now ); ticks = GetTickCount64() - start_ticks;
    LONG64 ms = (now.QuadPart - start) * 1000 / freq.QuadPart;
    CHECK( ms >= (LONG64)ticks - 40 && ms <= (LONG64)ticks + 40, "%lld ms by the counter, %llu by the clock", ms, ticks );
    return 0;
}

static DWORD WINAPI hooked( void ) { return 77; }

int main( void )
{
    HANDLE threads[16];
    HMODULE base = GetModuleHandleA( "kernelbase.dll" );

    get_id = (void *)GetProcAddress( GetModuleHandleA( "kernel32.dll" ), "GetCurrentThreadId" );
    get_tls = (void *)GetProcAddress( base, "TlsGetValue" );
    get_counter = (void *)GetProcAddress( GetModuleHandleA( "ntdll.dll" ), "RtlQueryPerformanceCounter" );
    while (count < ARRAYSIZE(slots) && (slots[count] = TlsAlloc()) != TLS_OUT_OF_INDEXES) count++;
    CHECK( count == ARRAYSIZE(slots) && slots[count - 1] > 64, "only %lu slots", count );
    for (int i = 0; i < ARRAYSIZE(threads); i++) threads[i] = CreateThread( NULL, 0, thread, NULL, 0, NULL );
    WaitForMultipleObjects( ARRAYSIZE(threads), threads, TRUE, INFINITE );

#ifdef __x86_64__
    /* Overlays replace the start of a function by a jump and later put it back. */
    BYTE jump[14] = { 0xff, 0x25, 0, 0, 0, 0 }, saved[14];
    void *target = hooked;
    DWORD old;
    memcpy( jump + 6, &target, sizeof(target) );
    memcpy( saved, get_id, sizeof(saved) );
    CHECK( VirtualProtect( get_id, sizeof(jump), PAGE_EXECUTE_READWRITE, &old ), "can't write to the function" );
    for (int i = 0; i < 100; i++)
    {
        memcpy( get_id, jump, sizeof(jump) ); FlushInstructionCache( GetCurrentProcess(), get_id, sizeof(jump) );
        CHECK( get_id() == 77, "round %d: the hook did not run", i );
        memcpy( get_id, saved, sizeof(saved) ); FlushInstructionCache( GetCurrentProcess(), get_id, sizeof(saved) );
        CHECK( get_id() == GetCurrentThreadId() && get_id() != 77, "round %d: the hook still runs", i );
    }
#endif
    printf( failures ? "%ld failures\n" : "inline ok\n", failures );
    return !!failures;
}
