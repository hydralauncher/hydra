/* The Windows program of the mac_wine test: a game, a launcher or an
   installer, depending on its arguments. It writes what it was started with
   to `report.txt` in its working folder.

     --seconds N          stay open for N seconds (default 30)
     --crash              read address 0 after three seconds
     --exit N             end with this code
     --window             show a window meanwhile (ends with 93 if it can't)
     --start <program>    start it, with nothing but `--seconds`, and end
     --install <folder>   copy itself there as `Jogo.exe` and end
     --save <text>        write it to Documents\HydraTest\save.txt */
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <stdio.h>
#include <wchar.h>

static void write_text(const wchar_t *path, const wchar_t *text) {
    char bytes[4096];
    DWORD written;
    int length = WideCharToMultiByte(CP_UTF8, 0, text, -1, bytes, sizeof bytes, 0, 0);
    HANDLE file = CreateFileW(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    if (file == INVALID_HANDLE_VALUE) ExitProcess(90);
    WriteFile(file, bytes, length - 1, &written, 0);
    CloseHandle(file);
}

static void install(const wchar_t *folder) {
    wchar_t self[MAX_PATH], target[MAX_PATH], part[MAX_PATH];
    GetModuleFileNameW(0, self, MAX_PATH);
    for (const wchar_t *c = folder; ; c++) {
        if ((*c == L'\\' && c - folder > 2) || !*c) {
            wcsncpy(part, folder, c - folder);
            part[c - folder] = 0;
            CreateDirectoryW(part, 0);
        }
        if (!*c) break;
    }
    swprintf(target, MAX_PATH, L"%ls\\Jogo.exe", folder);
    if (!CopyFileW(self, target, FALSE)) ExitProcess(91);
}

static void save(const wchar_t *text) {
    wchar_t documents[MAX_PATH], path[MAX_PATH];
    SHGetFolderPathW(0, CSIDL_PERSONAL, 0, 0, documents);
    swprintf(path, MAX_PATH, L"%ls\\HydraTest", documents);
    CreateDirectoryW(path, 0);
    wcscat(path, L"\\save.txt");
    write_text(path, text);
}

static void show_window(HINSTANCE instance, int seconds) {
    WNDCLASSW class = {.lpfnWndProc = DefWindowProcW, .hInstance = instance, .lpszClassName = L"HydraTest"};
    MSG message;
    RegisterClassW(&class);
    HWND window = CreateWindowW(L"HydraTest", L"Hydra test game", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                100, 100, 320, 200, 0, 0, instance, 0);
    if (!window) ExitProcess(93);
    SetTimer(window, 1, seconds * 1000, 0);
    while (GetMessageW(&message, 0, 0, 0) > 0 && message.message != WM_TIMER) DispatchMessageW(&message);
}

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE previous, PWSTR line, int show) {
    int count, seconds = 30, code = 0, crash = 0, window = 0, again = 0;
    const wchar_t *start = 0;
    wchar_t **arguments = CommandLineToArgvW(GetCommandLineW(), &count);
    wchar_t text[4096], module[MAX_PATH], folder[MAX_PATH], value[256] = L"";

    GetModuleFileNameW(0, module, MAX_PATH);
    GetCurrentDirectoryW(MAX_PATH, folder);
    GetEnvironmentVariableW(L"HYDRA_TEST_VALUE", value, 256);
    int used = swprintf(text, 4096, L"program=%ls\nfolder=%ls\nvalue=%ls\n", module, folder, value);
    for (int i = 1; i < count; i++)
        used += swprintf(text + used, 4096 - used, L"argument=%ls\n", arguments[i]);

    for (int i = 1; i < count; i++) {
        const wchar_t *next = i + 1 < count ? arguments[i + 1] : L"";
        if (!wcscmp(arguments[i], L"--seconds")) seconds = _wtoi(next);
        if (!wcscmp(arguments[i], L"--exit")) code = _wtoi(next), seconds = 0;
        if (!wcscmp(arguments[i], L"--crash")) crash = 1;
        if (!wcscmp(arguments[i], L"--window")) window = 1;
        if (!wcscmp(arguments[i], L"--again")) again = 1;
        if (!wcscmp(arguments[i], L"--start")) start = next;
        if (!wcscmp(arguments[i], L"--save")) save(next);
        if (!wcscmp(arguments[i], L"--install")) { install(next); return code; }
    }
    write_text(L"report.txt", text);
    if (start) {
        /* the command line does not name the program, as some launchers do */
        wchar_t command[64];
        STARTUPINFOW startup = {.cb = sizeof startup};
        PROCESS_INFORMATION process;
        swprintf(command, 64, L"-game --seconds %d", seconds);
        return CreateProcessW(start, command, 0, 0, FALSE, 0, 0, 0, &startup, &process) ? 0 : 92;
    }
    if (again) {
        /* a second copy that starts a new one whenever its own ends */
        STARTUPINFOW startup = {.cb = sizeof startup};
        PROCESS_INFORMATION process;
        for (;;) {
            if (!CreateProcessW(module, L"again --seconds 600", 0, 0, FALSE, 0, 0, 0, &startup, &process)) return 93;
            WaitForSingleObject(process.hProcess, INFINITE);
        }
    }
    if (crash) { Sleep(3000); *(volatile int *)0 = 1; }
    if (window) show_window(instance, seconds); else Sleep(seconds * 1000);
    return code;
}
