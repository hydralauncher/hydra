/* Files: contents, sharing and naming rules, and speed. Works in a folder of
 * its own under the temp folder and removes it. */
#include "lab.h"

#define BLOCK (1 << 20)
static wchar_t root[MAX_PATH];

static wchar_t *under(const wchar_t *name) {
  static wchar_t paths[4][MAX_PATH];
  static int next;
  wchar_t *path = paths[next++ & 3];
  _snwprintf(path, MAX_PATH, L"%ls\\%ls", root, name);
  return path;
}

static uint64_t checksum(uint64_t hash, const void *data, size_t size) {
  const uint64_t *words = data;
  for (size_t i = 0; i < size / 8; i++) hash = (hash ^ words[i]) * 1099511628211ull;
  return hash;
}

int main(int argc, char **argv) {
  lab_begin("file_io", argc, argv);
  wchar_t temp[MAX_PATH];
  GetTempPathW(MAX_PATH, temp);
  _snwprintf(root, MAX_PATH, L"%lshydra-lab-%lu", temp, GetCurrentProcessId());
  int made_folder = CreateDirectoryW(root, NULL) != 0;
  if (!lab_check("make_folder", made_folder, "1", "%d", made_folder)) return lab_end();

  int blocks = lab_full ? 256 : 32;
  uint64_t *block = VirtualAlloc(NULL, BLOCK, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE), seed = 1, wrote = 1, readback = 1, mapped = 1;
  DWORD done;
  HANDLE file = CreateFileW(under(L"big.bin"), GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  lab_phase("write", 1);
  double start = lab_us(), spent = 0;
  for (int i = 0; i < blocks; i++) {
    for (int k = 0; k < BLOCK / 8; k++) block[k] = seed = seed * 6364136223846793005ull + 1442695040888963407ull;
    wrote = checksum(wrote, block, BLOCK);
    start = lab_us();
    WriteFile(file, block, BLOCK, &done, NULL);
    spent += lab_us() - start;
  }
  lab_phase("write", 0);
  lab_metric("write_mib_s", blocks * 1e6 / spent, "MiB/s", "higher");
  SetFilePointer(file, 0, NULL, FILE_BEGIN);
  spent = 0;
  for (int i = 0; i < blocks; i++) {
    start = lab_us();
    ReadFile(file, block, BLOCK, &done, NULL);
    spent += lab_us() - start;
    readback = checksum(readback, block, BLOCK);
  }
  lab_metric("read_cached_mib_s", blocks * 1e6 / spent, "MiB/s", "higher");
  lab_check_u64("read_back", readback, wrote);

  uint32_t random = 12345;
  int reads = lab_full ? 50000 : 8000, right = 0;
  start = lab_us();
  for (int i = 0; i < reads; i++) {
    LARGE_INTEGER at;
    random = random * 1664525u + 1013904223u;
    at.QuadPart = (LONGLONG)(random % (blocks * 256u)) * 4096;
    right += SetFilePointerEx(file, at, NULL, FILE_BEGIN) && ReadFile(file, block, 4096, &done, NULL) && done == 4096;
  }
  lab_metric("random_read_us", (lab_us() - start) / reads, "us", "lower");
  lab_check("random_reads", right == reads, "all", right == reads ? "all" : "%d of %d", right, reads);

  HANDLE mapping = CreateFileMappingW(file, NULL, PAGE_READONLY, 0, 0, NULL);
  const void *view = mapping ? MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) : NULL;
  start = lab_us();
  if (view) mapped = checksum(mapped, view, (size_t)blocks * BLOCK);
  lab_metric("mapped_scan_ms", (lab_us() - start) / 1000, "ms", "lower");
  lab_check_u64("mapped_view", mapped, wrote);
  if (view) UnmapViewOfFile(view);
  CloseHandle(mapping);

  HANDLE again = CreateFileW(under(L"big.bin"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
  lab_check_u64("sharing_violation", again == INVALID_HANDLE_VALUE ? GetLastError() : 0, ERROR_SHARING_VIOLATION);
  CloseHandle(file);

  int files = lab_full ? 1000 : 150, made = 0, seen = 0, deleted = 0;
  wchar_t name[64];
  start = lab_us();
  for (int i = 0; i < files; i++) {
    _snwprintf(name, 64, L"File%04d.TXT", i);
    HANDLE small = CreateFileW(under(name), GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
    made += small != INVALID_HANDLE_VALUE && WriteFile(small, &i, 4, &done, NULL);
    CloseHandle(small);
  }
  lab_metric("create_file_us", (lab_us() - start) / files, "us", "lower");
  start = lab_us();
  WIN32_FIND_DATAW found;
  HANDLE search = FindFirstFileW(under(L"file*.txt"), &found);
  if (search != INVALID_HANDLE_VALUE) {
    do seen++; while (FindNextFileW(search, &found));
    FindClose(search);
  }
  lab_metric("enumerate_us_per_file", (lab_us() - start) / files, "us", "lower");
  lab_check("find_ignores_case", made == files && seen == files, "all", seen == files ? "all" : "%d of %d", seen, files);
  start = lab_us();
  int opened = 0;
  for (int i = 0; i < files; i++) { /* the wrong case, as games often ask */
    _snwprintf(name, 64, L"fILE%04d.txt", i);
    int value = -1;
    HANDLE small = CreateFileW(under(name), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    opened += small != INVALID_HANDLE_VALUE && ReadFile(small, &value, 4, &done, NULL) && value == i;
    CloseHandle(small);
  }
  lab_metric("open_wrong_case_us", (lab_us() - start) / files, "us", "lower");
  lab_check("open_ignores_case", opened == files, "all", opened == files ? "all" : "%d of %d", opened, files);
  int moved = MoveFileExW(under(L"file0000.txt"), under(L"file0001.txt"), MOVEFILE_REPLACE_EXISTING);
  int gone = GetFileAttributesW(under(L"File0000.TXT")) == INVALID_FILE_ATTRIBUTES;
  lab_check("rename_replaces", moved && gone, "1 1", "%d %d", moved, gone);
  for (int i = 0; i < files; i++) {
    _snwprintf(name, 64, L"File%04d.TXT", i);
    deleted += DeleteFileW(under(name)) != 0;
  }
  DeleteFileW(under(L"big.bin"));
  int removed = RemoveDirectoryW(root);
  lab_check("clean_up", deleted == files - 1 && removed, "1", "%d", deleted == files - 1 && removed);
  return lab_end();
}
