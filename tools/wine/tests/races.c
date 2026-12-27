/* Faults that show only when something happens in between.
 *   races reads      files and sockets, read into memory whose pages the kernel can't write to
 *   races pointers   system calls that can't write their result; the memory calls of other threads go on
 *   races pool       a cleanup group is closed while its timers and waits submit callbacks
 *   races split      x86: atomics across 16 bytes while another thread stores right next to them */
#include <winsock2.h>
#include <windows.h>
#include <winternl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int bad;
#define CHECK(ok, ...) do { if (!(ok)) { printf("WRONG "); printf(__VA_ARGS__); printf("\n"); bad = 1; } } while (0)

#define SIZE 0x20000
static unsigned char data[SIZE];

/* What a garbage collector or a JIT does with memory that others read into: the kernel can write to a page only until then. */
static unsigned char *buffer;
static volatile LONG protects;
static DWORD WINAPI collector(void *arg)
{
    while (protects) ResetWriteWatch(buffer, SIZE);
    return 0;
}
static DWORD WINAPI runner(void *arg)
{
    while (protects) ((void (*)(void))(buffer + SIZE))();
    return 0;
}

static void reads(void)
{
    static const char *kinds[] = {"write-watched", "executable"};
    char path[MAX_PATH], dir[MAX_PATH];
    unsigned i, kind, round;
    WSADATA wsa;

    for (i = 0; i < SIZE; i++) data[i] = i * 7 + (i >> 8);
    WSAStartup(0x202, &wsa);
    GetTempPathA(sizeof(dir), dir); GetTempFileNameA(dir, "rac", 0, path);
    for (kind = 0; kind < 2; kind++)
    {
        SOCKET l = socket(AF_INET, SOCK_STREAM, 0), a = socket(AF_INET, SOCK_STREAM, 0), b;
        SOCKET d = socket(AF_INET, SOCK_DGRAM, 0), e = socket(AF_INET, SOCK_DGRAM, 0);
        struct sockaddr_in addr = {AF_INET}; int len = sizeof(addr), n, got; DWORD done, timeout = 2000, total;
        int files = 0, streams = 0, datagrams = 0; HANDLE file, t;

        /* the code lies behind the data: our translator doesn't let anything read into code that ran, see README */
        buffer = VirtualAlloc(NULL, SIZE + 0x4000, MEM_RESERVE | MEM_COMMIT | (kind ? 0 : MEM_WRITE_WATCH), kind ? PAGE_EXECUTE_READWRITE : PAGE_READWRITE);
        if (kind)
        {
#ifdef __aarch64__
            *(unsigned *)(buffer + SIZE) = 0xd65f03c0;
#else
            buffer[SIZE] = 0xc3;
#endif
            FlushInstructionCache(GetCurrentProcess(), buffer + SIZE, 4);
        }
        file = CreateFileA(path, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
        WriteFile(file, data, SIZE, &done, NULL);
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        bind(l, (void *)&addr, sizeof(addr)); listen(l, 1); getsockname(l, (void *)&addr, &len);
        connect(a, (void *)&addr, sizeof(addr)); b = accept(l, NULL, NULL);
        addr.sin_port = 0; bind(d, (void *)&addr, sizeof(addr)); getsockname(d, (void *)&addr, &len);
        setsockopt(b, SOL_SOCKET, SO_RCVTIMEO, (void *)&timeout, sizeof(timeout));
        setsockopt(d, SOL_SOCKET, SO_RCVTIMEO, (void *)&timeout, sizeof(timeout));

        protects = 1; t = CreateThread(NULL, 0, kind ? runner : collector, NULL, 0, NULL);
        for (round = 0; round < 400; round++)
        {
            SetFilePointer(file, 0, NULL, FILE_BEGIN); memset(buffer, 1, SIZE);
            for (total = 0; total < SIZE && ReadFile(file, buffer + total, SIZE - total, &done, NULL) && done; total += done) ;
            if (total != SIZE || memcmp(buffer, data, SIZE)) files++;

            if (streams < 3)
            {
                memset(buffer, 1, SIZE); send(a, (char *)data, 0x8000, 0);
                for (got = 0; got < 0x8000 && (n = recv(b, (char *)buffer + got, 0x8000 - got, 0)) > 0; got += n) ;
                if (got != 0x8000 || memcmp(buffer, data, 0x8000)) streams++;
            }
            if (datagrams < 3)
            {
                memset(buffer, 1, SIZE); sendto(e, (char *)data, 8000, 0, (void *)&addr, sizeof(addr));
                n = recv(d, (char *)buffer + 0x3000, 0x8000, 0);
                if (n != 8000 || memcmp(buffer + 0x3000, data, 8000)) datagrams++;
            }
        }
        protects = 0; WaitForSingleObject(t, INFINITE); CloseHandle(t);
        printf("%s memory: %d files, %d streams and %d datagrams of %u damaged\n", kinds[kind], files, streams, datagrams, round);
        if (files || streams || datagrams) bad = 1;
        VirtualFree(buffer, 0, MEM_RELEASE); CloseHandle(file);
        closesocket(l); closesocket(a); closesocket(b); closesocket(d); closesocket(e);
    }
    DeleteFileA(path);
}

static DWORD WINAPI allocates(void *arg) { void *p = VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE); return p && VirtualFree(p, 0, MEM_RELEASE); }

static void others(const char *name, LONG status)
{
    HANDLE t = CreateThread(NULL, 0, allocates, NULL, 0, NULL);
    BOOL ok = !WaitForSingleObject(t, 5000);
    printf("%s: %08lx, other threads %s\n", name, status, ok ? "go on" : "HANG");
    if (!ok) { fflush(stdout); TerminateProcess(GetCurrentProcess(), 1); }
    if (status >= 0) { printf("WRONG %s wrote into a read-only page\n", name); bad = 1; }
    CloseHandle(t);
}

static void pointers(void)
{
    HMODULE ntdll = GetModuleHandleA("ntdll.dll");
    NTSTATUS (WINAPI *free_)(HANDLE, void **, SIZE_T *, ULONG) = (void *)GetProcAddress(ntdll, "NtFreeVirtualMemory");
    NTSTATUS (WINAPI *flush)(HANDLE, const void **, SIZE_T *, void *) = (void *)GetProcAddress(ntdll, "NtFlushVirtualMemory");
    NTSTATUS (WINAPI *query)(HANDLE, const void *, int, void *, SIZE_T, SIZE_T *) = (void *)GetProcAddress(ntdll, "NtQueryVirtualMemory");
    NTSTATUS (WINAPI *watch)(HANDLE, ULONG, void *, SIZE_T, void **, ULONG_PTR *, ULONG *) = (void *)GetProcAddress(ntdll, "NtGetWriteWatch");
    struct { void *addr; SIZE_T size; ULONG_PTR count; ULONG granularity; void *list[4]; } *fixed = VirtualAlloc(NULL, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    char *watched = VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH, PAGE_READWRITE);
    char *view = MapViewOfFile(CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x10000, NULL), FILE_MAP_WRITE, 0, 0, 0);
    ULONG_PTR count = 4; ULONG granularity, old;
    watched[0] = 1;
    fixed->addr = VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE); fixed->size = 0; fixed->count = 4;
    VirtualProtect(fixed, 0x1000, PAGE_READONLY, &old);
    others("NtFreeVirtualMemory", free_(GetCurrentProcess(), &fixed->addr, &fixed->size, MEM_RELEASE));
    others("NtGetWriteWatch, the addresses", watch(GetCurrentProcess(), 0, watched, 0x10000, fixed->list, &count, &granularity));
    count = 4;
    others("NtGetWriteWatch, the count", watch(GetCurrentProcess(), 0, watched, 0x10000, (void *[4]){0}, &fixed->count, &granularity));
    others("NtQueryVirtualMemory", query(GetCurrentProcess(), watched, 0, fixed, sizeof(MEMORY_BASIC_INFORMATION), NULL));
    VirtualProtect(fixed, 0x1000, PAGE_READWRITE, &old); fixed->addr = view; fixed->size = 0; VirtualProtect(fixed, 0x1000, PAGE_READONLY, &old);
    others("NtFlushVirtualMemory", flush(GetCurrentProcess(), (const void **)&fixed->addr, &fixed->size, (void *[2]){0}));
}

static volatile LONG calls, groups;
static HANDLE set, unset;
static void CALLBACK again(TP_CALLBACK_INSTANCE *i, void *c, TP_WAIT *w, TP_WAIT_RESULT r) { InterlockedIncrement(&calls); SetThreadpoolWait(w, set, NULL); }
static void CALLBACK later(TP_CALLBACK_INSTANCE *i, void *c, TP_TIMER *t) { FILETIME due = {-1, -1}; InterlockedIncrement(&calls); SetThreadpoolTimer(t, &due, 0, 0); }
static void CALLBACK never(TP_CALLBACK_INSTANCE *i, void *c, TP_WAIT *w, TP_WAIT_RESULT r) { printf("WRONG a wait for nothing ended\n"); bad = 1; }
static void CALLBACK empty(TP_CALLBACK_INSTANCE *i, void *c) { InterlockedIncrement(&calls); }

static DWORD WINAPI opens_and_closes(void *arg)
{
    int n;
    for (;;)
    {
        TP_CALLBACK_ENVIRON env; TP_CLEANUP_GROUP *group = CreateThreadpoolCleanupGroup();
        InitializeThreadpoolEnvironment(&env); SetThreadpoolCallbackCleanupGroup(&env, group, NULL);
        for (n = 0; n < 20; n++) SetThreadpoolWait(CreateThreadpoolWait(never, NULL, &env), unset, NULL);
        for (n = 0; n < 8; n++) TrySubmitThreadpoolCallback(empty, NULL, &env);
        CloseThreadpoolCleanupGroupMembers(group, FALSE, NULL); CloseThreadpoolCleanupGroup(group);
        InterlockedIncrement(&groups);
    }
    return 0;
}

/* the waits and timers of others submit callbacks to the pool in which a group is closed */
static void pool(void)
{
    LONG last = -1; int i, still = 0; FILETIME due = {-1, -1};
    set = CreateEventA(NULL, TRUE, TRUE, NULL); unset = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (i = 0; i < 4; i++) { SetThreadpoolWait(CreateThreadpoolWait(again, NULL, NULL), set, NULL); SetThreadpoolTimer(CreateThreadpoolTimer(later, NULL, NULL), &due, 0, 0); }
    CreateThread(NULL, 0, opens_and_closes, NULL, 0, NULL);
    for (i = 0; i < 6 && still < 4; i++) { Sleep(1000); still = groups == last ? still + 1 : 0; last = groups; if (still) i--; }
    CHECK(still < 4, "nothing moves any more after %ld groups and %ld callbacks", groups, calls);
    if (still < 4) printf("%s\n", groups > 100 ? "groups are closed while others submit callbacks" : "hardly a group was closed");
}

#ifndef __aarch64__
static __declspec(align(64)) unsigned char line[64];
static volatile LONG over;
static DWORD WINAPI neighbour(void *arg) { volatile unsigned char *p = arg; unsigned char n = 0; while (!over) *p = n++; return 0; }

static void split(void)
{
    static const struct { const char *name; int at, next, cas; } tests[] = /* 32 bits at 14 to 17 */
        {{"lock add, a store before it", 14, 13, 0}, {"lock add, a store after it", 14, 18, 0},
         {"lock cmpxchg, a store before it", 14, 13, 1}, {"lock cmpxchg, a store after it", 14, 18, 1}};
    int i, n, count = 300000;
    for (i = 0; i < 4; i++)
    {
        volatile LONG *value = (void *)(line + tests[i].at); LONG success = 0; HANDLE t;
        memset(line, 0, sizeof(line)); over = 0; *value = 0xfff0;
        t = CreateThread(NULL, 0, neighbour, line + tests[i].next, 0, NULL); Sleep(5);
        for (n = 0; n < count; n++)
        {
            if (!tests[i].cas) { InterlockedExchangeAdd(value, 0x10001); success++; }
            else { LONG old = *value; if (InterlockedCompareExchange(value, old + 0x10001, old) == old) success++; }
        }
        over = 1; WaitForSingleObject(t, INFINITE);
        printf("%s: %ld times\n", tests[i].name, success);
        CHECK(*value == (LONG)(0xfff0 + (ULONG)success * 0x10001), "%s: %08lx instead of %08lx", tests[i].name, *value, 0xfff0 + (ULONG)success * 0x10001);
    }
}
#endif

int main(int argc, char **argv)
{
    const char *what = argc > 1 ? argv[1] : "";
    setvbuf(stdout, NULL, _IONBF, 0);
    if (!strcmp(what, "reads")) reads();
    else if (!strcmp(what, "pointers")) pointers();
    else if (!strcmp(what, "pool")) pool();
#ifndef __aarch64__
    else if (!strcmp(what, "split")) split();
#endif
    else return 2;
    fflush(stdout);
    TerminateProcess(GetCurrentProcess(), bad);
}
