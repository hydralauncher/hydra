/* Process startup. The host times this program from launch to exit; the
 * program itself times children it starts. `startup --child N` is a child. */
#include "lab.h"

int main(int argc, char **argv) {
  const char *child = lab_option(argc, argv, "--child");
  if (child) {
    char line[256];
    DWORD got = 0, put;
    ReadFile(GetStdHandle(STD_INPUT_HANDLE), line, sizeof line, &got, NULL);
    WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line, got, &put, NULL);
    ExitProcess(100 + atoi(child));
  }
  lab_begin("startup", argc, argv);
  if (lab_option(argc, argv, "--only")) { /* nothing but the launch */
    lab_check("started", 1, "1", "1");
    return lab_end();
  }
  char self[MAX_PATH], command[MAX_PATH + 32];
  GetModuleFileNameA(NULL, self, MAX_PATH);
  int count = lab_full ? 20 : 4, codes = 0, echoes = 0;
  double spent[32];
  for (int i = 0; i < count; i++) {
    SECURITY_ATTRIBUTES inherit = {sizeof inherit, NULL, TRUE};
    STARTUPINFOA start = {.cb = sizeof start, .dwFlags = STARTF_USESTDHANDLES};
    PROCESS_INFORMATION process = {0};
    HANDLE in_read, in_write, out_read, out_write;
    CreatePipe(&in_read, &in_write, &inherit, 0), CreatePipe(&out_read, &out_write, &inherit, 0);
    SetHandleInformation(in_write, HANDLE_FLAG_INHERIT, 0), SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
    start.hStdInput = in_read, start.hStdOutput = out_write, start.hStdError = out_write;
    snprintf(command, sizeof command, "\"%s\" --child %d", self, i);
    double began = lab_us();
    if (!CreateProcessA(self, command, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, NULL, &start, &process)) break;
    CloseHandle(in_read), CloseHandle(out_write);
    char message[32], reply[64];
    DWORD done, code = 0;
    int length = snprintf(message, sizeof message, "hello %d", i);
    WriteFile(in_write, message, (DWORD)length, &done, NULL);
    CloseHandle(in_write);
    echoes += ReadFile(out_read, reply, sizeof reply, &done, NULL) && (int)done == length && !memcmp(reply, message, done);
    WaitForSingleObject(process.hProcess, 30000);
    spent[i] = (lab_us() - began) / 1000.0;
    GetExitCodeProcess(process.hProcess, &code);
    codes += code == (DWORD)(100 + i);
    CloseHandle(process.hProcess), CloseHandle(process.hThread), CloseHandle(out_read);
  }
  lab_check("child_exit_codes", codes == count, "all", codes == count ? "all" : "%d of %d", codes, count);
  lab_check("pipes", echoes == count, "all", echoes == count ? "all" : "%d of %d", echoes, count);
  if (codes == count) lab_metric("create_process_ms", lab_percentile(spent, count, 50), "ms", "lower");
  return lab_end();
}
