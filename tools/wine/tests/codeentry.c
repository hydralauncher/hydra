// Code that a compiler at run time replaces while other threads run it, as Java and .NET do.
//
// return: one thread knows an address as a function of its own, another one as the place where a call returns to, in code
// that also covers the page before. When that page changes, both have to forget what they translated.
//
// entry: Java closes a function with a jump over its first instruction: a jump to itself, then the fifth byte, then the
// first four. A thread that reads the function meanwhile can see old and new bytes mixed, here as
// "mov [rbx+1d], ebx; sbb eax, [rdi]" and an invalid instruction, which must not run.
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define HOST_PAGE 0x4000
#define FAR_JUMP 0x071b1d5b
#define FUNCTIONS 64

static unsigned char *code;
static HANDLE known, change;
static volatile LONG stop, wrong, calls;

static int call(void *function)
{
    static int scratch[64]; int result; void *rbx = scratch;
#ifdef __x86_64__
    __asm__ volatile("xor %%edi, %%edi\n\tcall *%2" : "=a"(result), "+b"(rbx) : "r"(function) : "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11", "cc", "memory");
#else
    __asm__ volatile("xor %%edi, %%edi\n\tcall *%2" : "=a"(result), "+b"(rbx) : "r"(function) : "edi", "cc", "memory");
#endif
    return result;
}

static DWORD WINAPI knows_function(void *function)
{
    int i, sum = 0;
    for (i = 0; i < 1000; i++) sum += call(function);
    SetEvent(known);
    WaitForSingleObject(change, INFINITE);
    for (i = 0; i < 1000; i++) sum += call(function);
    return sum;
}

static int returns(void)
{
    unsigned char *function = code + HOST_PAGE, *caller = function - 5; int round;
    static const unsigned char body[] = {0xb8, 1, 0, 0, 0, 0xc3}; // mov eax, 1; ret

    for (round = 0; round < 20; round++)
    {
        HANDLE thread; DWORD sum = 0; int callee = HOST_PAGE + 0x100;
        memcpy(function, body, sizeof(body)); memcpy(code + callee, body, sizeof(body));
        caller[0] = 0xe8; callee -= HOST_PAGE; memcpy(caller + 1, &callee, 4); // call, which returns to function
        ResetEvent(known); ResetEvent(change);
        call(function); // so that the thread finds it instead of translating it
        thread = CreateThread(NULL, 0, knows_function, function, 0, NULL);
        WaitForSingleObject(known, INFINITE);
        if (call(caller) != 1) return printf("return: wrong result\n"), 1;
        caller[-0x100] = round; // in the page of the caller, not in that of the function
        SetEvent(change);
        if (WaitForSingleObject(thread, 20000)) return printf("return: a thread hangs after code it doesn't run changed (round %d)\n", round), 1;
        GetExitCodeThread(thread, &sum); CloseHandle(thread);
        if (sum != 2000) return printf("return: wrong sum %lu\n", sum), 1;
    }
    printf("return: ok\n");
    return 0;
}

static LONG WINAPI unexpected(EXCEPTION_POINTERS *info)
{
    unsigned char *at = info->ExceptionRecord->ExceptionAddress;
    printf("entry: exception %08lx at function %d + %d after %ld calls\n", info->ExceptionRecord->ExceptionCode,
           (int)((at - code) / 64), (int)((at - code) % 64), calls);
    fflush(stdout);
    TerminateProcess(GetCurrentProcess(), 1);
    return EXCEPTION_CONTINUE_SEARCH;
}

static DWORD WINAPI caller(void *arg)
{
    unsigned int i = (unsigned int)(ULONG_PTR)arg * 7;
    while (!stop)
    {
        int result = call(code + (i++ % FUNCTIONS) * 64);
        if (result != 1 && result != 2) InterlockedIncrement(&wrong);
        InterlockedIncrement(&calls);
    }
    return 0;
}

static int entries(int seconds)
{
    // mov [esp-6000], eax; push; pop; mov eax, 1; ret, with the bytes that Java's compiler writes at the start
    static const unsigned char open[] = {0x89, 0x84, 0x24, 0x00, 0xa0, 0xff, 0xff, 0x55, 0x5d, 0xb8, 1, 0, 0, 0, 0xc3};
    static const unsigned char closed[] = {0xe9, 0x5b, 0x1d, 0x1b, 0x07}, target[] = {0xb8, 2, 0, 0, 0, 0xc3};
    HANDLE threads[4]; DWORD start; int i, patches = 0;

    for (i = 0; i < FUNCTIONS; i++)
    {
        memcpy(code + i * 64, open, sizeof(open));
        memcpy(code + i * 64 + 5 + FAR_JUMP, target, sizeof(target));
    }
    AddVectoredExceptionHandler(1, unexpected);
    for (i = 0; i < 4; i++) threads[i] = CreateThread(NULL, 0, caller, (void *)(ULONG_PTR)i, 0, NULL);
    for (start = GetTickCount(); GetTickCount() - start < seconds * 1000; patches++)
    {
        const unsigned char *bytes = (patches / FUNCTIONS) % 2 ? open : closed;
        unsigned char *function = code + (patches % FUNCTIONS) * 64;
        *(volatile DWORD *)function = 0xfeebfeeb;
        *(volatile unsigned char *)(function + 4) = bytes[4];
        *(volatile DWORD *)function = *(const DWORD *)bytes;
        if (patches % FUNCTIONS == FUNCTIONS - 1) { LONG before = calls; while (calls - before < 200 && GetTickCount() - start < (seconds + 20) * 1000) YieldProcessor(); }
    }
    stop = 1;
    if (WaitForMultipleObjects(4, threads, TRUE, 20000)) return printf("entry: a thread hangs\n"), 1;
    printf("entry: %s, %d patches, %ld calls, %ld wrong results\n", wrong ? "FAILED" : "ok", patches, calls, wrong);
    return wrong != 0;
}

int main(int argc, char **argv)
{
    SIZE_T size = FAR_JUMP + 0x10000; int failed;
    code = VirtualAlloc(NULL, size, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE);
    if (!code) return printf("no memory\n"), 1;
    known = CreateEventA(NULL, TRUE, FALSE, NULL); change = CreateEventA(NULL, TRUE, FALSE, NULL);
    setvbuf(stdout, NULL, _IONBF, 0);
    failed = argc > 2 ? 0 : returns();
    failed |= entries(argc > 1 ? atoi(argv[1]) : 10);
    printf("result: %s\n", failed ? "FAILED" : "PASSED");
    TerminateProcess(GetCurrentProcess(), failed);
}
