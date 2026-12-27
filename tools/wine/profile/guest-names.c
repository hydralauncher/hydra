/* Says what x86 code lies behind addresses of translated code in a running program. Used by hot-code.py.
 *
 * guest-names.exe <program.exe> <file> [mono-names.dll]
 * guest-names.exe <program.exe> precision <seconds>
 * The second form reads the x87 control word of each thread 20 times a second, without stopping the thread.
 * The file has one host address per line and is replaced with "host address<TAB>guest address<TAB>name". It only reads
 * the memory of the program, except for the names of Mono methods: Mono itself has to look them up, so the DLL does that
 * in a thread of the program. */
#include <windows.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The same as CPUBackend::JITCodeTail in FEX. A block starts with the 32-bit distance to its tail. */
struct tail { ULONG64 size, rip, guest_size; UINT entries, entries_offset, lock; BYTE single, pad[3]; };
struct buffer { struct buffer *next; ULONG64 base; SIZE_T size; BYTE *data; UINT *blocks; UINT count; } *buffers;
static MODULEENTRY32W modules[1024];
static int module_count;
static HANDLE process;

static struct buffer *get_buffer( ULONG64 address )
{
    MEMORY_BASIC_INFORMATION info;
    struct buffer *b;
    SIZE_T got;
    for (b = buffers; b; b = b->next) if (address >= b->base && address < b->base + b->size) return b->data ? b : NULL;
    if (!VirtualQueryEx( process, (void *)address, &info, sizeof(info) ) || info.State != MEM_COMMIT) return NULL;
    b = calloc( 1, sizeof(*b) );
    b->base = (ULONG64)info.AllocationBase;
    b->size = (ULONG64)info.BaseAddress + info.RegionSize - b->base;
    b->next = buffers; buffers = b;
    if (info.Type != MEM_PRIVATE || b->size < 1 << 20) return NULL;
    b->data = malloc( b->size ); b->blocks = malloc( b->size / 16 * sizeof(UINT) );
    /* Only as far as there are blocks. No block is larger than the part that is always read ahead. */
    for (SIZE_T at = 0, end = 0; at + 64 < b->size;)
    {
        while (end < b->size && end < at + (4 << 20))
        {
            SIZE_T part = min( 1 << 18, b->size - end );
            if (!ReadProcessMemory( process, (void *)(b->base + end), b->data + end, part, &got )) memset( b->data + end, 0, part );
            end += part;
        }
        UINT to_tail = *(UINT *)(b->data + at);
        struct tail *tail = (struct tail *)(b->data + at + to_tail);
        if (!to_tail || at + to_tail + sizeof(*tail) > b->size || tail->size <= to_tail || tail->size & 15 || at + tail->size > b->size) break;
        b->blocks[b->count++] = at;
        at += tail->size;
    }
    if (!b->count) { free( b->data ); free( b->blocks ); b->data = NULL; return NULL; }
    printf( "code buffer %llx: %u blocks\n", b->base, b->count );
    return b;
}

static ULONG64 get_guest( ULONG64 address )
{
    struct buffer *b = get_buffer( address );
    UINT low = 0, high, offset;
    if (!b) return 0;
    offset = address - b->base;
    for (high = b->count; high - low > 1;) { UINT mid = (low + high) / 2; if (b->blocks[mid] <= offset) low = mid; else high = mid; }
    BYTE *block = b->data + b->blocks[low];
    struct tail *tail = (struct tail *)(block + *(UINT *)block);
    ULONG64 rip = tail->rip, at = b->blocks[low];
    if (offset >= at + tail->size) return 0;
    BYTE *entry = (BYTE *)tail + tail->entries_offset;
    for (UINT i = 0; i < tail->entries; i++)  /* vl64pair in FEX */
    {
        LONG64 host, guest;
        if (!(*entry & 0x80)) { host = ((*entry & 15) + 1) * 4; guest = (*entry >> 4 & 7) + 1; entry++; }
        else if ((*entry & 0xc0) == 0x80) { host = (signed char)entry[1] * 4; guest = (signed char)(*entry << 2) >> 2; entry += 2; }
        else if ((*entry & 0xe0) == 0xc0) { host = *(UNALIGNED int *)(entry + 1); guest = *(UNALIGNED int *)(entry + 5); entry += 9; }
        else { host = *(UNALIGNED LONG64 *)(entry + 1); guest = *(UNALIGNED LONG64 *)(entry + 9); entry += 17; }
        if (offset < at + host) break;
        at += host; rip += guest;
    }
    return rip;
}

/* What the code is that belongs neither to a module nor to a block. FEX keeps the routines that all blocks share, such as the
 * way into its x87 functions, in one small block of memory. */
static const char *get_other( ULONG64 address, ULONG64 *offset )
{
    MEMORY_BASIC_INFORMATION info, end;
    *offset = 0;
    if (!VirtualQueryEx( process, (void *)address, &info, sizeof(info) ) || info.State != MEM_COMMIT) return NULL;
    *offset = address - (ULONG64)info.AllocationBase;
    if (info.Type != MEM_PRIVATE || !(info.Protect & (PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE))) return NULL;
    end = info;
    while (VirtualQueryEx( process, (BYTE *)end.BaseAddress + end.RegionSize, &end, sizeof(end) ) && end.AllocationBase == info.AllocationBase)
        if ((ULONG64)end.BaseAddress + end.RegionSize - (ULONG64)info.AllocationBase >= 1 << 20) return "translated code of unknown origin";
    return info.RegionSize >= 1 << 20 ? "translated code of unknown origin" : "shared routines of FEX";
}

static const WCHAR *get_module( ULONG64 address, ULONG64 *offset )
{
    for (int i = 0; i < module_count; i++)
        if (address - (ULONG64)modules[i].modBaseAddr < modules[i].modBaseSize) { *offset = address - (ULONG64)modules[i].modBaseAddr; return modules[i].szModule; }
    return NULL;
}

/* Where our FEX keeps the control word: the thread state is in a TLS slot of a 32-bit program, or in the emulator data of an
 * x86_64 one. It starts with a pointer to the CPU state. */
#define FCW_OFFSET 1200

typedef LONG (WINAPI *query_thread)( HANDLE, int, void *, ULONG, ULONG * );

static ULONG64 read64( ULONG64 address )
{
    ULONG64 value = 0;
    return address && ReadProcessMemory( process, (void *)address, &value, 8, NULL ) ? value : 0;
}

static int show_precision( DWORD pid, int seconds, BOOL wow64 )
{
    static struct { DWORD id; ULONG64 fcw; int count[4], other_rounding; } threads[1024];
    static const char *names[4] = { "24 bits", "reserved", "53 bits", "64 bits" };
    query_thread query = (query_thread)GetProcAddress( GetModuleHandleW( L"ntdll.dll" ), "NtQueryInformationThread" );
    int count = 0, i, k;

    for (int n = 0; n < seconds * 20; n++)
    {
        if (n % 20 == 0)  /* threads come and go */
        {
            THREADENTRY32 entry = { sizeof(entry) };
            HANDLE snapshot = CreateToolhelp32Snapshot( TH32CS_SNAPTHREAD, 0 );
            for (BOOL ok = Thread32First( snapshot, &entry ); ok; ok = Thread32Next( snapshot, &entry ))
            {
                struct { LONG status; void *teb; ULONG64 pid, tid, affinity; LONG priority[2]; } info = { 0 };
                HANDLE thread;
                if (entry.th32OwnerProcessID != pid || count == 1024) continue;
                for (i = 0; i < count && threads[i].id != entry.th32ThreadID; i++) {}
                if (i < count || !(thread = OpenThread( THREAD_QUERY_INFORMATION, FALSE, entry.th32ThreadID ))) continue;
                if (!query( thread, 0, &info, sizeof(info), NULL ) && info.teb)
                {
                    ULONG64 teb = (ULONG64)info.teb;
                    ULONG64 state = wow64 ? read64( teb + 0x1480 + 16 * 8 ) : read64( read64( teb + 0x1788 ) + 0x38 );
                    if ((state = read64( state ))) { threads[count].id = entry.th32ThreadID; threads[count++].fcw = state + FCW_OFFSET; }
                }
                CloseHandle( thread );
            }
            CloseHandle( snapshot );
        }
        for (i = 0; i < count; i++)
        {
            USHORT fcw;
            if (!threads[i].fcw) continue;
            if (!ReadProcessMemory( process, (void *)threads[i].fcw, &fcw, 2, NULL ) || (fcw & 0xe0c0) != 0x40 && (fcw & 0xe0c0)) { threads[i].fcw = 0; continue; }
            threads[i].count[fcw >> 8 & 3]++;
            if (fcw & 0xc00) threads[i].other_rounding++;
        }
        Sleep( 50 );
    }
    for (i = 0; i < count; i++)
    {
        printf( "thread %04lx: ", threads[i].id );
        for (k = 0; k < 4; k++) if (threads[i].count[k]) printf( " %s %d times", names[k], threads[i].count[k] );
        if (threads[i].other_rounding) printf( ", %d times not rounding to nearest", threads[i].other_rounding );
        printf( "\n" );
    }
    return !count;
}

int wmain( int argc, WCHAR **argv )
{
    PROCESSENTRY32W entry = { sizeof(entry) };
    HANDLE snapshot = CreateToolhelp32Snapshot( TH32CS_SNAPPROCESS, 0 ), thread;
    static ULONG64 host[200000], guest[200000];
    WCHAR path[MAX_PATH];
    int count = 0, unknown = 0;
    DWORD pid = 0;
    FILE *f;

    if (argc < 3) return 2;
    for (BOOL ok = Process32FirstW( snapshot, &entry ); ok; ok = Process32NextW( snapshot, &entry ))
        if (!_wcsicmp( entry.szExeFile, argv[1] )) pid = entry.th32ProcessID;
    if (!pid || !(process = OpenProcess( PROCESS_ALL_ACCESS, FALSE, pid ))) { printf( "%ls does not run\n", argv[1] ); return 1; }
    if (argc > 3 && !wcscmp( argv[2], L"precision" ))
    {
        BOOL wow64 = FALSE;
        IsWow64Process( process, &wow64 );
        return show_precision( pid, _wtoi( argv[3] ), wow64 );
    }
    snapshot = CreateToolhelp32Snapshot( TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid );
    for (modules[0].dwSize = sizeof(modules[0]); module_count < 1023 && (module_count ? Module32NextW : Module32FirstW)( snapshot, &modules[module_count] );)
        modules[++module_count].dwSize = sizeof(modules[0]);

    if (!(f = _wfopen( argv[2], L"r" ))) return 1;
    while (count < 200000 && fscanf( f, "%llx", &host[count] ) == 1) count++;
    fclose( f );
    f = _wfopen( argv[2], L"w" );
    for (int i = 0; i < count; i++)
    {
        ULONG64 offset;
        const WCHAR *name = get_module( host[i], &offset );
        if (name) { fprintf( f, "%llx\t0\t%ls+%llx (native)\n", host[i], name, offset ); continue; }
        if (!(guest[i] = get_guest( host[i] )))
        {
            const char *other = get_other( host[i], &offset );
            if (other) fprintf( f, "%llx\t0\t%s+%llx (native)\n", host[i], other, offset );
            else fprintf( f, "%llx\t0\t?\n", host[i] );
            continue;
        }
        if ((name = get_module( guest[i], &offset ))) fprintf( f, "%llx\t%llx\t%ls+%llx\n", host[i], guest[i], name, offset );
        else { fprintf( f, "%llx\t%llx\t?\n", host[i], guest[i] ); unknown++; }
    }
    fclose( f );
    printf( "%d addresses, %d of them translated from code outside of modules\n", count, unknown );
    if (argc < 4 || !unknown) return 0;

    /* The DLL gets its own name to work with: the names file is the same with ".names" behind it. */
    GetFullPathNameW( argv[3], MAX_PATH, path, NULL );
    void *remote = VirtualAllocEx( process, NULL, sizeof(path), MEM_COMMIT, PAGE_READWRITE );
    WriteProcessMemory( process, remote, path, sizeof(path), NULL );
    /* Both programs are x86_64, but kernel32 can be somewhere else in each. */
    HMODULE kernel32 = GetModuleHandleW( L"kernel32.dll" );
    BYTE *load = (BYTE *)GetProcAddress( kernel32, "LoadLibraryW" ) - (ULONG64)kernel32;
    for (int i = 0; i < module_count; i++) if (!_wcsicmp( modules[i].szModule, L"kernel32.dll" )) load += (ULONG64)modules[i].modBaseAddr;
    thread = CreateRemoteThread( process, NULL, 0, (void *)load, remote, 0, NULL );
    if (!thread || WaitForSingleObject( thread, 30000 )) { printf( "no names of methods\n" ); return 0; }
    VirtualFreeEx( process, remote, 0, MEM_RELEASE );
    wcscpy( wcsrchr( path, '\\' ) + 1, L"addresses.done" );
    for (int i = 0; i < 300 && GetFileAttributesW( path ) == INVALID_FILE_ATTRIBUTES; i++) Sleep( 100 );
    if (!DeleteFileW( path )) printf( "no names of methods\n" );
    return 0;
}
