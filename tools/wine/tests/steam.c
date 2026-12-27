// Stand-ins for the test of steam-play.sh: a "Steam" that starts a game from its library when asked with -applaunch and
// ends with -shutdown, and a "game". Which one it is depends on the name. Nothing in here comes from Steam.
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void note(const char *format, ...)
{
    char text[1024]; DWORD done; va_list args; HANDLE file;
    va_start(args, format); vsnprintf(text, sizeof(text), format, args); va_end(args);
    file = CreateFileA("C:\\notes.txt", FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
    WriteFile(file, text, strlen(text), &done, NULL); CloseHandle(file);
}

static LRESULT CALLBACK proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    if (message == WM_CLOSE) { Sleep(500); note("game: closed, Steam is %s\n", OpenEventA(SYNCHRONIZE, FALSE, "HydraStandInSteam") ? "there" : "GONE"); PostQuitMessage(0); return 0; }
    return DefWindowProcA(window, message, wparam, lparam);
}

static int game(int argc, char **argv)
{
    static const char *names[] = {"d3d11.dll", "d3d12.dll"};
    char path[MAX_PATH], id[32] = "", *own; WNDCLASSA class = {0}; MSG message; int i;
    if (strstr(argv[0], "setup.exe")) { note("setup: starts\n"); Sleep(6000); note("setup: ends\n"); return 0; } // a redistributable
    if (strstr(argv[0], "launcher")) // starts the game and ends
    {
        STARTUPINFOA si = {sizeof(si)}; PROCESS_INFORMATION pi;
        CreateProcessA("game.exe", "game.exe from the launcher", NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
        return 0;
    }
    GetModuleFileNameA(NULL, path, sizeof(path)); GetEnvironmentVariableA("SteamAppId", id, sizeof(id));
    own = GetCommandLineA(); own = strstr(own, "one two") ? "with" : strstr(own, "launcher") ? "from launcher" : "without";
    note("game: %s, app %s, %s arguments", path, id, own);
    for (i = 0; i < 2; i++)
    {
        HMODULE module = LoadLibraryA(names[i]); char *p = (char *)module, *end; const char *found = "Wine"; MEMORY_BASIC_INFORMATION info;
        IMAGE_NT_HEADERS *nt = module ? (void *)(p + ((IMAGE_DOS_HEADER *)p)->e_lfanew) : NULL;
        for (end = p + (nt ? nt->OptionalHeader.SizeOfImage : 0) - 8; p < end; p++)
        {
            if (!((SIZE_T)p & 0xfff) && (!VirtualQuery(p, &info, sizeof(info)) || info.State != MEM_COMMIT || (info.Protect & PAGE_NOACCESS))) { p += 0xfff; continue; }
            if (!memcmp(p, "DXMT_", 5)) { found = "DXMT"; break; }
            if (!memcmp(p, "DXVK_", 5)) { found = "DXVK"; break; }
        }
        note(", %s %s", names[i], module ? found : "missing");
    }
    note("\n");
    class.lpfnWndProc = proc; class.lpszClassName = "game"; RegisterClassA(&class);
    CreateWindowA("game", "game", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 100, 100, 0, 0, 0, 0);
    if (GetFileAttributesA("quits") != INVALID_FILE_ATTRIBUTES) SetTimer(NULL, 1, 4000, NULL);
    while (GetMessageA(&message, 0, 0, 0)) { if (message.message == WM_TIMER && !message.hwnd) { note("game: quits\n"); return 0; } DispatchMessageA(&message); }
    return 0;
}

static HANDLE job;

static void logs(const char *id, const char *what)
{
    FILE *file = fopen("logs\\console_log.txt", "ab");
    fprintf(file, "[2026-01-01 00:00:00] GameAction [AppID %s, ActionID 1] : LaunchApp %s\r\n", id, what); fclose(file);
}

static void state(const char *manifest, const char *flags) // as Steam writes it while it updates a game
{
    char text[8192]; FILE *file = fopen(manifest, "rb"); size_t size = fread(text, 1, sizeof(text) - 1, file); char *p;
    fclose(file); text[size] = 0; p = strstr(text, "\"StateFlags\"\t\t\"") + 15; file = fopen(manifest, "wb");
    fwrite(text, 1, p - text, file); fputs(flags, file); fputs(strchr(p, '"'), file); fclose(file);
}

static void runs(DWORD id) { RegSetKeyValueA(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "RunningAppID", REG_DWORD, &id, sizeof(id)); }

static void signed_in(DWORD pid, DWORD user) // as steam.sh looks for it
{
    RegSetKeyValueA(HKEY_CURRENT_USER, "Software\\Valve\\Steam\\ActiveProcess", "pid", REG_DWORD, &pid, sizeof(pid));
    RegSetKeyValueA(HKEY_CURRENT_USER, "Software\\Valve\\Steam\\ActiveProcess", "ActiveUser", REG_DWORD, &user, sizeof(user));
}

static void steam_starts(const char *id, const char *args)
{
    char path[MAX_PATH], manifest[64], text[8192] = "", *p, *dir, *env, *old, *to; DWORD size = 0; HANDLE file; STARTUPINFOA si = {sizeof(si)}; PROCESS_INFORMATION pi;
    sprintf(path, "steamapps\\appmanifest_%s.acf", id);
    strcpy(manifest, path);
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, text, sizeof(text) - 1, &size, NULL); CloseHandle(file);
    if (!(p = strstr(text, "\"installdir\""))) { note("steam: %s is not installed\n", id); return; }
    dir = strchr(p + 12, '"') + 1; *strchr(dir, '"') = 0;
    // An environment made of its own and what games get
    env = malloc(65536); to = env;
    for (old = GetEnvironmentStringsA(); *old; old += strlen(old) + 1) { strcpy(to, old); to += strlen(to) + 1; }
    to += sprintf(to, "SteamAppId=%s", id) + 1; *to = 0;
    GetCurrentDirectoryA(sizeof(path), path); sprintf(path + strlen(path), "\\steamapps\\common\\%s", dir);
    strcpy(text, path); strcat(text, "\\asks");
    if (GetFileAttributesA(text) != INVALID_FILE_ATTRIBUTES)
    {
        logs(id, "changed task to ShowEula with \"\""); logs(id, "waiting for user response to ShowEula \"\""); logs("1", "changed task to Other with \"\"");
        Sleep(30000); logs(id, "continues with user response \"ShowEula\""); Sleep(3000);
    }
    strcpy(text, path); strcat(text, "\\forgets"); // the user answers, and nothing comes of it
    if (GetFileAttributesA(text) != INVALID_FILE_ATTRIBUTES)
    {
        FILE *file = fopen(text, "rb"); int always = fgetc(file) == 'a'; fclose(file);
        logs(id, "changed task to ShowEula with \"\""); logs(id, "waiting for user response to ShowEula \"\"");
        note("steam: asks about a licence\n");
        if (!always) DeleteFileA(text);
        return;
    }
    strcpy(text, path); strcat(text, "\\updates");
    if (GetFileAttributesA(text) != INVALID_FILE_ATTRIBUTES) { state(manifest, "1026"); Sleep(30000); state(manifest, "4"); Sleep(3000); }
    strcpy(text, path); strcat(text, "\\never");
    if (GetFileAttributesA(text) != INVALID_FILE_ATTRIBUTES) { logs(id, "changed task to Nothing with \"\""); return; }
    strcpy(text, path); strcat(text, "\\_CommonRedist\\setup.exe");
    if (GetFileAttributesA(text) != INVALID_FILE_ATTRIBUTES)
    {
        logs(id, "changed task to RunningInstallScript with \"\"");
        if (CreateProcessA(text, NULL, NULL, NULL, FALSE, 0, NULL, path, &si, &pi)) WaitForSingleObject(pi.hProcess, INFINITE);
        logs(id, "changed task to SynchronizingCloud with \"\""); Sleep(30000);
    }
    logs(id, "changed task to CreatingProcess with \"\"");
    strcpy(text, path); strcat(text, "\\launcher.exe");
    if (GetFileAttributesA(text) == INVALID_FILE_ATTRIBUTES) { strcpy(text, path); strcat(text, "\\game.exe"); }
    p = malloc(8192); sprintf(p, "\"%s\"%s", text, args);
    job = CreateJobObjectA(NULL, NULL);
    if (!CreateProcessA(text, p, NULL, NULL, FALSE, CREATE_SUSPENDED, env, path, &si, &pi)) { note("steam: cannot start %s, error %lu\n", text, GetLastError()); return; }
    AssignProcessToJobObject(job, pi.hProcess); runs(atoi(id)); ResumeThread(pi.hThread);
    { FILE *file = fopen("logs\\console_log.txt", "ab"); fprintf(file, "[2026-01-01 00:00:00] Game process added : AppID %s \"%s\", ProcID %lu, IP 0.0.0.0:0\r\n", id, text, pi.dwProcessId); fclose(file); }
    logs(id, "changed task to Completed with \"\"");
}

int main(int argc, char **argv)
{
    HANDLE end, again; char *args; const char *id = NULL; int i;
    if (!strstr(argv[0], "steam.exe")) return game(argc, argv);
    if (argc > 1 && !strcmp(argv[1], "-shutdown")) { if ((end = OpenEventA(EVENT_MODIFY_STATE, FALSE, "HydraStandInSteam"))) SetEvent(end); return 0; }
    end = CreateEventA(NULL, TRUE, FALSE, "HydraStandInSteam"); i = GetLastError();
    again = CreateEventA(NULL, FALSE, FALSE, "HydraStandInAgain");
    if (i == ERROR_ALREADY_EXISTS) { note("steam: asked again%s\n", strstr(GetCommandLineA(), "one two") ? " with the arguments" : ""); SetEvent(again); return 0; }
    for (i = 1; i + 1 < argc; i++) if (!strcmp(argv[i], "-applaunch")) id = argv[i + 1];
    note("steam: starts%s, d3d11.dll of %s\n", id ? "" : " without a game", getenv("WINEDLLPATH_PREPEND") ? "THE GAME" : "its own");
    Sleep(1000);
    if (id) { args = strstr(strstr(GetCommandLineA(), "-applaunch"), id) + strlen(id); if (*args == '"') args++; steam_starts(id, args); }
    else signed_in(GetCurrentProcessId(), 1);
    while (WaitForSingleObject(end, 20))
    {
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION info;
        if (id && !WaitForSingleObject(again, 0)) steam_starts(id, args);
        if (job && QueryInformationJobObject(job, JobObjectBasicAccountingInformation, &info, sizeof(info), NULL) && !info.ActiveProcesses) { note("steam: exit sync\n"); runs(0); job = NULL; }
    }
    if (!id) signed_in(0, 0);
    if (GetFileAttributesA("uploads") != INVALID_FILE_ATTRIBUTES) { note("steam: still uploads\n"); Sleep(70000); }
    note("steam: ends\n");
    return 0;
}
