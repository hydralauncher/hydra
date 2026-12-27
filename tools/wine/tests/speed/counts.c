/* counts.exe <Program.exe> <rva of NativeCallCounts in xtajit64.dll, hex> <ms>: native calls per second of a running
 * program by target, and how many of them came with the AFP bits of FPCR set. Needs a FEX built with
 * -DFEX_NATIVE_CALL_COUNTS. Prints: calls/s, with bits/s, module, rva */
#include <windows.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { ULONG64 n, pc, fp, pad; } E; static E a[65536], b[65536];
int wmain(int argc, wchar_t **argv)
{
    PROCESSENTRY32W pe = {sizeof(pe)}; HANDLE s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0), p; DWORD pid = 0; SIZE_T got;
    for (BOOL ok = Process32FirstW(s, &pe); ok; ok = Process32NextW(s, &pe)) if (!_wcsicmp(pe.szExeFile, argv[1])) pid = pe.th32ProcessID;
    if (!pid || !(p = OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, 0, pid))) return printf("no process\n");
    static MODULEENTRY32W m[512]; int c = 0; s = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid); m[0].dwSize = sizeof(*m);
    for (BOOL ok = Module32FirstW(s, m); ok && c < 511; ok = Module32NextW(s, &m[c])) m[++c].dwSize = sizeof(*m);
    ULONG64 at = 0; for (int i = 0; i < c; i++) if (!_wcsicmp(m[i].szModule, L"xtajit64.dll")) at = (ULONG64)m[i].modBaseAddr + _wcstoui64(argv[2], 0, 16);
    if (!at) return printf("no xtajit64.dll\n");
    ReadProcessMemory(p, (void *)at, a, sizeof(a), &got); DWORD t = GetTickCount(); Sleep(_wtoi(argv[3])); ReadProcessMemory(p, (void *)at, b, sizeof(b), &got); t = GetTickCount() - t;
    for (int i = 0; i < 65536; i++) if (b[i].n > a[i].n)
    {
        int j; for (j = 0; j < c; j++) if (b[i].pc - (ULONG64)m[j].modBaseAddr < m[j].modBaseSize) break;
        if (j < c) printf("%llu %llu %ls %llx\n", (b[i].n - a[i].n) * 1000 / t, (b[i].fp - a[i].fp) * 1000 / t, m[j].szModule, b[i].pc - (ULONG64)m[j].modBaseAddr);
        else printf("%llu %llu ? %llx\n", (b[i].n - a[i].n) * 1000 / t, (b[i].fp - a[i].fp) * 1000 / t, b[i].pc);
    }
    return 0;
}
