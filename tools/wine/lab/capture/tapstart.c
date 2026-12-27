/* tapstart <frametap.dll> <times file> <program> [arguments...]
 *
 * Starts a program with frametap in it, or with nothing for "-", waits, and
 * ends with its exit code, which it also prints. HYDRA_LAB_ENTER_ON holds the
 * titles of message boxes, with | between them: it presses Enter once on each of
 * the program's boxes, in this order. The key goes to that window alone, not
 * through the keyboard.
 * Paths may be the host's. */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <shellapi.h>
#include <stdio.h>
#include <wchar.h>

typedef WCHAR *(CDECL *dos_name)(const char *);

/* Wine can say what it calls a file of the host's. */
static wchar_t *windows_path(wchar_t *path) {
  dos_name convert = (dos_name)(void *)GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "wine_get_dos_file_name");
  char host[MAX_PATH * 3];
  if (path[0] != L'/' || !convert) return path;
  WideCharToMultiByte(CP_UTF8, 0, path, -1, host, sizeof host, NULL, NULL);
  wchar_t *found = convert(host);
  return found ? found : path;
}

static int stop(const wchar_t *what) {
  fwprintf(stderr, L"tapstart: %ls: error %lu\n", what, GetLastError());
  return 250;
}

typedef struct { DWORD process; wchar_t title[256]; HWND window; } wanted;

static BOOL CALLBACK look(HWND window, LPARAM argument) {
  wanted *box = (wanted *)argument;
  wchar_t title[256];
  DWORD process;
  GetWindowThreadProcessId(window, &process);
  if (process != box->process || !IsWindowVisible(window) || !GetWindowTextW(window, title, 256) || wcscmp(title, box->title)) return TRUE;
  box->window = window;
  return FALSE;
}

static void wait_and_answer(const PROCESS_INFORMATION *process) {
  static wchar_t titles[1024];
  wanted box = {.process = process->dwProcessId};
  GetEnvironmentVariableW(L"HYDRA_LAB_ENTER_ON", titles, 1024);
  wchar_t *rest = NULL;
  for (wchar_t *title = wcstok(titles, L"|", &rest); title; title = wcstok(NULL, L"|", &rest)) {
    wcsncpy(box.title, title, 255);
    box.window = NULL;
    while (!box.window) {
      if (WaitForSingleObject(process->hProcess, 250) != WAIT_TIMEOUT) return;
      EnumWindows(look, (LPARAM)&box);
    }
    Sleep(500); /* let it finish opening */
    PostMessageW(box.window, WM_KEYDOWN, VK_RETURN, 0x001c0001);
    PostMessageW(box.window, WM_KEYUP, VK_RETURN, (LPARAM)0xc01c0001);
    printf("@tap pressed Enter on the message box \"%ls\"\n", title);
    fflush(stdout);
  }
  WaitForSingleObject(process->hProcess, INFINITE);
}

int main(void) {
  int count;
  wchar_t **arguments = CommandLineToArgvW(GetCommandLineW(), &count);
  if (count < 4) {
    fputs("usage: tapstart <frametap.dll> <times file> <program> [arguments...]\n", stderr);
    return 2;
  }
  wchar_t *library = windows_path(arguments[1]), *program = windows_path(arguments[3]);
  SetEnvironmentVariableW(L"HYDRA_LAB_TAP", windows_path(arguments[2]));
  static wchar_t command[32768];
  size_t used = (size_t)swprintf(command, 32768, L"\"%ls\"", program);
  for (int i = 4; i < count; i++) {
    int quote = !*arguments[i] || wcspbrk(arguments[i], L" \t") != NULL;
    used += (size_t)swprintf(command + used, 32768 - used, quote ? L" \"%ls\"" : L" %ls", arguments[i]);
  }
  STARTUPINFOW start = {.cb = sizeof start};
  PROCESS_INFORMATION process;
  if (!CreateProcessW(program, command, NULL, NULL, TRUE, CREATE_SUSPENDED, NULL, NULL, &start, &process)) return stop(program);
  DWORD code = 1;
  size_t size = (wcslen(library) + 1) * sizeof(wchar_t);
  int hook = wcscmp(arguments[1], L"-");
  void *remote = !hook ? NULL : VirtualAllocEx(process.hProcess, NULL, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
  LPTHREAD_START_ROUTINE load = (LPTHREAD_START_ROUTINE)(void *)GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "LoadLibraryW");
  HANDLE thread = NULL;
  if (remote && WriteProcessMemory(process.hProcess, remote, library, size, NULL)) thread = CreateRemoteThread(process.hProcess, NULL, 0, load, remote, 0, NULL);
  if (thread) {
    WaitForSingleObject(thread, 60000);
    GetExitCodeThread(thread, &code);
  }
  if (hook && (!thread || !code)) {
    TerminateProcess(process.hProcess, 250);
    return stop(L"couldn't load frametap");
  }
  ResumeThread(process.hThread);
  wait_and_answer(&process);
  GetExitCodeProcess(process.hProcess, &code);
  printf("@tap exit %08lx\n", code); /* the Mac only sees its last 8 bits */
  return (int)code;
}
