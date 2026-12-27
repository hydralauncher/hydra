/* Stands in for Valve's client, its service and a game that needs Steam in the
   mac_wine test. Nothing of Valve's is in here: it does what Hydra looks at.

   `steam.exe` signs in after the seconds in `standin.txt` next to it, when the
   prefix names an account; without `-silent` it is the sign-in window, whose
   user signs in and quits. The login is a file in the user's AppData\Local, as
   Steam's is, and without it `-silent` asks for it. `steam.exe -shutdown` ends
   the one that runs.
   `-applaunch ID` starts the game of that number from the library as Steam
   does: it logs its tasks, asks for a licence when `licence.txt` is next to it,
   and runs two installers from the game's folder before `game.exe`. The answer
   is what `licence.txt` says: with `accept` the licence is accepted after two
   seconds, and Steam forgets the start as Valve's does, until a second
   `-applaunch` asks for it. With `cancel` it only says that it asked.
   `--game N` is a game of N seconds. Each step is a line in `standin.log`. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <wchar.h>

#define FOLDER L"C:\\Program Files (x86)\\Steam\\"
#define SERVICE L"Steam Client Service"
#define AGAIN L"HydraStandInAgain"
#define STEAM L"Software\\Valve\\Steam"
#define ACTIVE STEAM L"\\ActiveProcess"

static void say(const char *format, ...) {
    char line[256];
    DWORD written;
    va_list values;
    va_start(values, format);
    int length = vsnprintf(line, sizeof line - 1, format, values);
    va_end(values);
    line[length++] = '\n';
    HANDLE log = CreateFileW(FOLDER L"standin.log", FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                             OPEN_ALWAYS, 0, 0);
    /* a game's prefix without Steam: next to the game */
    if (log == INVALID_HANDLE_VALUE)
        log = CreateFileW(L"standin.log", FILE_APPEND_DATA, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
    if (log == INVALID_HANDLE_VALUE) ExitProcess(90);
    WriteFile(log, line, length, &written, 0);
    CloseHandle(log);
}

static DWORD number(const wchar_t *name) {
    DWORD value = 0, size = sizeof value;
    RegGetValueW(HKEY_CURRENT_USER, ACTIVE, name, RRF_RT_REG_DWORD, 0, &value, &size);
    return value;
}

static void set_number(const wchar_t *name, DWORD value) {
    RegSetKeyValueW(HKEY_CURRENT_USER, ACTIVE, name, REG_DWORD, &value, sizeof value);
}

/* What the service manager of this session says, after an attempt to start it. */
static const char *service(void) {
    SERVICE_STATUS status = {0};
    SC_HANDLE manager = OpenSCManagerW(0, 0, SC_MANAGER_CONNECT);
    SC_HANDLE steam = OpenServiceW(manager, SERVICE, SERVICE_START | SERVICE_QUERY_STATUS);
    if (!steam) return "unknown";
    StartServiceW(steam, 0, 0);
    for (int i = 0; i < 100; i++) {
        QueryServiceStatus(steam, &status);
        if (status.dwCurrentState == SERVICE_RUNNING) return "running";
        Sleep(100);
    }
    return "stopped";
}

static SERVICE_STATUS_HANDLE handle;
static void WINAPI control(DWORD code) {
    SERVICE_STATUS status = {SERVICE_WIN32_OWN_PROCESS, SERVICE_STOPPED};
    if (code == SERVICE_CONTROL_STOP || code == SERVICE_CONTROL_SHUTDOWN) SetServiceStatus(handle, &status);
}
static void WINAPI serve(DWORD count, wchar_t **arguments) {
    SERVICE_STATUS status = {SERVICE_WIN32_OWN_PROCESS, SERVICE_RUNNING,
                             SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN};
    handle = RegisterServiceCtrlHandlerW(SERVICE, control);
    SetServiceStatus(handle, &status);
    say("service of %d bits", (int)sizeof(void *) * 8);
}

static void game(int seconds) {
    wchar_t app[32] = L"none";
    GetEnvironmentVariableW(L"SteamAppId", app, 32);
    say("game starts: app %ls, user %lx, steam %s", app, number(L"ActiveUser"), number(L"pid") ? "runs" : "is off");
    Sleep(seconds * 1000);
    say("game ends: steam %s", number(L"pid") ? "runs" : "is off");
}

/* A line in the log that Steam writes about its work. */
static void task(int app, const char *what) {
    FILE *log = _wfopen(FOLDER L"logs\\console_log.txt", L"a");
    if (!log) ExitProcess(91);
    fprintf(log, "[2026-12-27 10:00:00] GameAction [AppID %d, ActionID 1] : LaunchApp %s\n", app, what);
    fclose(log);
}

/* A line in the log of Steam's own pages. */
static void page(int app, const char *what) {
    FILE *log = _wfopen(FOLDER L"logs\\webhelper_js.txt", L"a");
    if (!log) ExitProcess(92);
    fprintf(log, "[10:00:00] SteamUI: INFO: %s %d_eula_0\n", what, app);
    fclose(log);
}

/* Steam's cloud, as its log shows it working: with `standin-cloud` next to
   this program, which holds the files of the other computers. A record lists
   the saves that were in step, and a mark stays when a run ends without its
   last sync. With both, a listed file that isn't here is deleted in the cloud.
   Without a record the files are downloaded. `crash.txt` ends Steam in the
   middle: `start` during the download, `exit` during the last sync. */
#define CLOUD FOLDER L"standin-cloud\\"
#define ACCOUNT_FOLDER FOLDER L"userdata\\77\\"
#define RECORD ACCOUNT_FOLDER L"4242\\remotecache.vdf"
#define UNFINISHED FOLDER L"standin-unfinished.txt"
static wchar_t saves[MAX_PATH];

typedef void visit(const wchar_t *here, const wchar_t *there, const wchar_t *name);
static void each(const wchar_t *from, const wchar_t *to, visit *what) {
    wchar_t pattern[MAX_PATH], here[MAX_PATH], there[MAX_PATH];
    WIN32_FIND_DATAW found;
    swprintf(pattern, MAX_PATH, L"%ls*.sav", from);
    HANDLE search = FindFirstFileW(pattern, &found);
    if (search == INVALID_HANDLE_VALUE) return;
    do {
        swprintf(here, MAX_PATH, L"%ls%ls", from, found.cFileName);
        swprintf(there, MAX_PATH, L"%ls%ls", to, found.cFileName);
        what(here, there, found.cFileName);
    } while (FindNextFileW(search, &found));
    FindClose(search);
}

static int crashes(const char *when) {
    char word[16] = "";
    FILE *file = _wfopen(FOLDER L"crash.txt", L"r");
    if (!file) return 0;
    fscanf(file, "%15s", word);
    fclose(file);
    return !strcmp(word, when);
}
static void crash(void) {
    _wremove(FOLDER L"crash.txt");
    say("steam crashes");
    TerminateProcess(GetCurrentProcess(), 9);
}

static void download(const wchar_t *here, const wchar_t *there, const wchar_t *name) {
    CopyFileW(here, there, TRUE);
    if (crashes("start")) crash();
}
static void upload(const wchar_t *here, const wchar_t *there, const wchar_t *name) {
    CopyFileW(here, there, FALSE);
    if (crashes("exit")) crash();
}
static FILE *record;
static void list(const wchar_t *here, const wchar_t *there, const wchar_t *name) {
    fprintf(record, "\t\"Standin/%ls\"\n\t{\n\t\t\"root\"\t\t\"9\"\n\t\t\"persiststate\"\t\t\"0\"\n\t}\n", name);
}
static void write_record(const wchar_t *files) {
    CreateDirectoryW(FOLDER L"userdata", 0);
    CreateDirectoryW(ACCOUNT_FOLDER, 0);
    CreateDirectoryW(ACCOUNT_FOLDER L"4242", 0);
    record = _wfopen(RECORD, L"w");
    if (!record) ExitProcess(93);
    fprintf(record, "\"4242\"\n{\n\t\"ChangeNumber\"\t\t\"5\"\n\t\"OSType\"\t\t\"0\"\n");
    each(files, L"", list);
    fprintf(record, "}\n");
    fclose(record);
}

static void delete_missing(void) {
    char line[256], name[64];
    wchar_t path[MAX_PATH];
    FILE *file = _wfopen(RECORD, L"r");
    while (file && fgets(line, 256, file)) {
        if (sscanf(line, " \"Standin/%63[^\"]\"", name) != 1) continue;
        swprintf(path, MAX_PATH, L"%ls%hs", saves, name);
        if (GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES) continue;
        say("steam deletes a save in its cloud");
        swprintf(path, MAX_PATH, CLOUD L"%hs", name);
        _wremove(path);
    }
    if (file) fclose(file);
}

static void sync_cloud(int before) {
    if (GetFileAttributesW(CLOUD) == INVALID_FILE_ATTRIBUTES) return;
    ExpandEnvironmentStringsW(L"%USERPROFILE%\\Saved Games", saves, MAX_PATH);
    CreateDirectoryW(saves, 0);
    wcscat(saves, L"\\Standin\\");
    CreateDirectoryW(saves, 0);
    int known = GetFileAttributesW(RECORD) != INVALID_FILE_ATTRIBUTES;
    if (before && !known) {
        write_record(CLOUD);
        each(CLOUD, saves, download);
    } else if (!before || GetFileAttributesW(UNFINISHED) != INVALID_FILE_ATTRIBUTES) {
        delete_missing();
        each(saves, CLOUD, upload);
    }
    write_record(saves);
    if (before) {
        FILE *mark = _wfopen(UNFINISHED, L"w");
        if (mark) fclose(mark);
    } else {
        _wremove(UNFINISHED);
    }
}

/* Runs a program of the game's folder, until it or Steam ends. */
static void run(const wchar_t *folder, const wchar_t *program, const wchar_t *arguments, HANDLE quit) {
    wchar_t path[MAX_PATH], command[1024];
    STARTUPINFOW startup = {.cb = sizeof startup};
    PROCESS_INFORMATION process;
    // Steam starts nothing more once it quits
    if (WaitForSingleObject(quit, 0) == WAIT_OBJECT_0) return;
    swprintf(path, MAX_PATH, FOLDER L"steamapps\\common\\%ls\\%ls", folder, program);
    swprintf(command, 1024, L"\"%ls\" %ls", path, arguments);
    if (!CreateProcessW(path, command, 0, 0, FALSE, 0, 0, 0, &startup, &process)) {
        say("steam can't run a program");
        return;
    }
    HANDLE both[] = {process.hProcess, quit};
    WaitForMultipleObjects(2, both, FALSE, INFINITE);
}

static void start_game(const wchar_t *line, HANDLE quit) {
    wchar_t path[MAX_PATH], text[256], folder[64] = L"", *arguments;
    int app = wcstol(line, &arguments, 10);
    DWORD running = app;
    swprintf(path, MAX_PATH, FOLDER L"steamapps\\appmanifest_%d.acf", app);
    FILE *file = _wfopen(path, L"r");
    while (file && fgetws(text, 256, file)) swscanf(text, L" \"installdir\" \"%63l[^\"]\"", folder);
    if (!file || !*folder) {
        say("steam doesn't know the game");
        return;
    }
    fclose(file);
    CreateDirectoryW(FOLDER L"logs", 0);
    file = _wfopen(FOLDER L"licence.txt", L"r");
    if (file) {
        char answer[16] = "";
        fscanf(file, "%15s", answer);
        fclose(file);
        task(app, "waiting for user response to ShowEula \"\"");
        if (*answer) page(app, "prompt for eula");
        if (!strcmp(answer, "accept") && WaitForSingleObject(quit, 2000) == WAIT_TIMEOUT) {
            page(app, "accepted eula");
            page(app, "eulas complete");
            _wremove(FOLDER L"licence.txt");
            say("steam forgets the game after its licence");
        }
        return;
    }
    sync_cloud(1);
    task(app, "changed task to RunningInstallScript with \"\"");
    run(folder, L"_CommonRedist\\setup.exe", L"--game 4", quit);
    run(folder, L"installer\\setup.exe", L"--game 6", quit);
    task(app, "changed task to Completed with \"\"");
    swprintf(text, 256, L"%d", app);
    SetEnvironmentVariableW(L"SteamAppId", text);
    RegSetKeyValueW(HKEY_CURRENT_USER, STEAM, L"RunningAppID", REG_DWORD, &running, sizeof running);
    run(folder, L"game.exe", arguments, quit);
    sync_cloud(0);
    running = 0;
    RegSetKeyValueW(HKEY_CURRENT_USER, STEAM, L"RunningAppID", REG_DWORD, &running, sizeof running);
}

/* Whether the login is there, or it is made. */
static int login(int make) {
    wchar_t path[MAX_PATH];
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Steam", path, MAX_PATH);
    if (make) CreateDirectoryW(path, 0);
    wcscat(path, L"\\login.txt");
    FILE *file = _wfopen(path, make ? L"w" : L"r");
    if (!file) return 0;
    /* in two parts, so that a search for the name doesn't find this program */
    if (make) fprintf(file, "hydrastandin%s", "account");
    fclose(file);
    return 1;
}

static void client(const wchar_t *line, int silent) {
    /* the Steam that runs gets the order */
    HANDLE again = wcsstr(line, L"-applaunch ") ? OpenEventW(EVENT_MODIFY_STATE, FALSE, AGAIN) : 0;
    if (again) {
        say("steam is asked for the game again");
        SetEvent(again);
        return;
    }
    wchar_t account[64] = L"";
    DWORD size = sizeof account;
    int seconds = 0;
    FILE *file = _wfopen(FOLDER L"standin.txt", L"r");
    if (file) { fscanf(file, "%d", &seconds); fclose(file); }
    HANDLE quit = CreateEventW(0, TRUE, FALSE, L"HydraStandInQuit");
    say("steam starts%s: service %s", silent ? " silently" : "", service());
    set_number(L"pid", GetCurrentProcessId());
    set_number(L"ActiveUser", 0);
    if (WaitForSingleObject(quit, seconds < 0 ? INFINITE : seconds * 1000) == WAIT_TIMEOUT) {
        RegGetValueW(HKEY_CURRENT_USER, STEAM, L"AutoLoginUser", RRF_RT_REG_SZ, 0, account, &size);
        if (!silent && !(*account && login(0))) {
            say("steam asks for a name and a password");
            RegSetKeyValueW(HKEY_CURRENT_USER, STEAM, L"AutoLoginUser", REG_SZ, L"hydrastandinaccount", 40);
            login(1);
        }
        size = sizeof account;
        RegGetValueW(HKEY_CURRENT_USER, STEAM, L"AutoLoginUser", RRF_RT_REG_SZ, 0, account, &size);
        if (*account && !login(0)) {
            say("steam asks to sign in");
        } else if (*account) {
            say("steam is signed in");
            set_number(L"ActiveUser", 0x1234);
            if (wcsstr(line, L"-applaunch ")) {
                HANDLE both[] = {quit, CreateEventW(0, FALSE, FALSE, AGAIN)};
                do start_game(wcsstr(line, L"-applaunch ") + 11, quit);
                while (WaitForMultipleObjects(2, both, FALSE, INFINITE) == WAIT_OBJECT_0 + 1);
            }
        }
        WaitForSingleObject(quit, silent ? INFINITE : 4000);
    }
    if (!silent) {
        /* something of Steam stays behind and keeps the session */
        wchar_t command[] = L"steamservice.exe --linger";
        STARTUPINFOW startup = {.cb = sizeof startup};
        PROCESS_INFORMATION process;
        CreateProcessW(L"C:\\Program Files (x86)\\Common Files\\Steam\\steamservice.exe", command, 0, 0, FALSE, 0, 0, 0,
                       &startup, &process);
    }
    set_number(L"ActiveUser", 0);
    set_number(L"pid", 0);
    say("steam ends");
}

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE previous, PWSTR line, int show) {
    if (wcsstr(line, L"--game") && !wcsstr(line, L"-applaunch")) {
        game(_wtoi(wcsstr(line, L"--game") + 6));
    } else if (wcsstr(line, L"/RunAsService")) {
        SERVICE_TABLE_ENTRYW table[] = {{SERVICE, serve}, {0, 0}};
        StartServiceCtrlDispatcherW(table);
    } else if (wcsstr(line, L"--linger")) {
        Sleep(INFINITE);
    } else if (wcsstr(line, L"-shutdown")) {
        HANDLE quit = OpenEventW(EVENT_MODIFY_STATE, FALSE, L"HydraStandInQuit");
        if (quit) SetEvent(quit);
    } else {
        client(line, wcsstr(line, L"-silent") != 0);
    }
    return 0;
}
