/* Notes the moment of every present, from inside the game's process.
 *
 * tapstart.exe loads this DLL into a program before the program runs. It works
 * the same under any Windows and any renderer, because it only stands between
 * the program and the system:
 *
 *   - it changes the import tables of the program's own modules, never those of
 *     the system's, so that calls that make a swap chain pass through here;
 *   - it gives each factory, device and swap chain object that comes back a copy
 *     of its method table with the present calls noted. The renderer's own code
 *     and tables stay as they are.
 *
 * It covers DXGI, Direct3D 9 and 8, OpenGL and Vulkan. `framepace` tests each but
 * Vulkan, and Direct3D 10 and 12, which present through DXGI too. It doesn't
 * cover DirectDraw. It notes when the program asks for a
 * present, as PresentMon does; not when, or whether, the frame reached the
 * screen. Anti-cheats dislike what it does: never use it with a game that has one.
 *
 * The times go to a file mapped into memory, so they outlive a crash. */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <psapi.h>
#include <stdint.h>
#include <string.h>
#include "frametap.h"

#define TABLE 256

typedef struct {
  void **original;
  void *before[2]; /* what C++ keeps ahead of a table */
  void *methods[TABLE];
} tapped_table;

static tap_file *out;
static tapped_table *tables[64];
static volatile LONG table_count;
static CRITICAL_SECTION guard;
static DWORD nesting; /* TLS: one present may call another inside */
static HMODULE self;
static wchar_t system_folder[MAX_PATH];

static void note(void *chain, uint32_t api) {
  LARGE_INTEGER now;
  QueryPerformanceCounter(&now);
  LONG index = InterlockedIncrement(&out->count) - 1;
  if (index >= TAP_FRAMES) return;
  out->frames[index].api = api;
  out->frames[index].chain = (uint32_t)(uintptr_t)chain;
  out->frames[index].time = now.QuadPart;
}

static int enter(void) {
  UINT_PTR depth = (UINT_PTR)TlsGetValue(nesting);
  TlsSetValue(nesting, (void *)(depth + 1));
  return depth == 0;
}

static void leave(void) { TlsSetValue(nesting, (void *)((UINT_PTR)TlsGetValue(nesting) - 1)); }

static tapped_table *table_of(void *object) { return CONTAINING_RECORD(*(void ***)object, tapped_table, methods); }
#define ORIGINAL(object, slot, type) ((type)table_of(object)->original[slot])

static int is_tapped(void **methods) {
  for (LONG i = 0; i < table_count; i++)
    if (tables[i]->methods == methods) return 1;
  return 0;
}

/* Points one method of one object here. */
static void tap(void *object, int slot, void *replacement) {
  if (!object) return;
  EnterCriticalSection(&guard);
  void **methods = *(void ***)object;
  if (!is_tapped(methods)) {
    tapped_table *table = NULL;
    for (LONG i = 0; i < table_count; i++)
      if (tables[i]->original == methods) table = tables[i];
    if (!table && table_count < 64) {
      MEMORY_BASIC_INFORMATION area;
      VirtualQuery(methods, &area, sizeof area);
      size_t room = ((char *)area.BaseAddress + area.RegionSize - (char *)methods) / sizeof(void *);
      table = VirtualAlloc(NULL, sizeof *table, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
      table->original = methods;
      memcpy(table->methods, methods, (room < TABLE ? room : TABLE) * sizeof(void *));
      if ((char *)(methods - 2) >= (char *)area.BaseAddress) memcpy(table->before, methods - 2, sizeof table->before);
      tables[table_count] = table;
      InterlockedIncrement(&table_count);
    }
    if (table) *(void ***)object = methods = table->methods;
  }
  if (is_tapped(methods)) methods[slot] = replacement;
  LeaveCriticalSection(&guard);
}

/* Wine checks that a factory or an adapter given to it has its own table, so
 * they get it back for as long as a call into the system lasts. */
static void **lift(void *object) {
  void **methods = object ? *(void ***)object : NULL;
  if (methods && is_tapped(methods)) *(void ***)object = CONTAINING_RECORD(methods, tapped_table, methods)->original;
  return methods;
}

static void put_back(void *object, void **methods) {
  if (object) *(void ***)object = methods;
}

/* DXGI */

typedef HRESULT(WINAPI *present_fn)(void *, UINT, UINT);
typedef HRESULT(WINAPI *present1_fn)(void *, UINT, UINT, const void *);

static HRESULT WINAPI dxgi_present(void *chain, UINT sync, UINT flags) {
  if (enter() && !(flags & 1 /* DXGI_PRESENT_TEST */)) note(chain, TAP_DXGI);
  HRESULT result = ORIGINAL(chain, 8, present_fn)(chain, sync, flags);
  leave();
  return result;
}

static HRESULT WINAPI dxgi_present1(void *chain, UINT sync, UINT flags, const void *parameters) {
  if (enter() && !(flags & 1)) note(chain, TAP_DXGI);
  HRESULT result = ORIGINAL(chain, 22, present1_fn)(chain, sync, flags, parameters);
  leave();
  return result;
}

static const GUID swap_chain1 = {0x790a45f7, 0x0d42, 0x4876, {0x98, 0x3a, 0x0a, 0x55, 0xcf, 0xe6, 0xf4, 0xaa}};
static const GUID dxgi_device = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
static const GUID dxgi_factory = {0x7b7166ec, 0x21c7, 0x44ae, {0xb2, 0x1a, 0xc9, 0xae, 0x32, 0x1a, 0xe3, 0x69}};

typedef HRESULT(WINAPI *query_fn)(void *, const GUID *, void **);
typedef ULONG(WINAPI *release_fn)(void *);
#define QUERY(object, id, into) ((query_fn)(*(void ***)(object))[0])(object, id, into)
#define RELEASE(object) ((release_fn)(*(void ***)(object))[2])(object)

static void tap_chain(void *chain) {
  void *newer = NULL;
  if (!chain) return;
  tap(chain, 8, dxgi_present);
  if (SUCCEEDED(QUERY(chain, &swap_chain1, &newer)) && newer) {
    tap(newer, 8, dxgi_present);
    tap(newer, 22, dxgi_present1);
    RELEASE(newer);
  }
}

typedef HRESULT(WINAPI *create_chain_fn)(void *, void *, void *, void **);
typedef HRESULT(WINAPI *create_for_window_fn)(void *, void *, HWND, const void *, const void *, void *, void **);

static HRESULT WINAPI factory_create(void *factory, void *device, void *description, void **chain) {
  void **methods = lift(factory);
  HRESULT result = ((create_chain_fn)(*(void ***)factory)[10])(factory, device, description, chain);
  put_back(factory, methods);
  if (SUCCEEDED(result) && chain) tap_chain(*chain);
  return result;
}

static HRESULT WINAPI factory_create_for_window(void *factory, void *device, HWND window, const void *description, const void *full, void *output, void **chain) {
  void **methods = lift(factory);
  HRESULT result = ((create_for_window_fn)(*(void ***)factory)[15])(factory, device, window, description, full, output, chain);
  put_back(factory, methods);
  if (SUCCEEDED(result) && chain) tap_chain(*chain);
  return result;
}

static void tap_factory(void *factory) {
  tap(factory, 10, factory_create);
  tap(factory, 15, factory_create_for_window);
}

static HRESULT WINAPI adapter_parent(void *adapter, const GUID *id, void **parent) {
  void **methods = lift(adapter);
  HRESULT result = ((query_fn)(*(void ***)adapter)[6])(adapter, id, parent);
  put_back(adapter, methods);
  if (SUCCEEDED(result) && parent && *parent) tap_factory(*parent); /* only a factory can be an adapter's parent */
  return result;
}

static void *factory_of(void *adapter) {
  void *factory = NULL;
  return SUCCEEDED(((query_fn)(*(void ***)adapter)[6])(adapter, &dxgi_factory, &factory)) ? factory : NULL;
}

/* Many engines ask the device for its adapter, and that for its factory. When
 * that is always the same object, it is enough to tap it. The adapter itself is
 * only tapped when it isn't: D3DMetal calls its adapters from outside Windows,
 * where nothing of this file can run. */
static void tap_device(void *device) {
  void *dxgi = NULL, *adapter = NULL;
  if (!device || FAILED(QUERY(device, &dxgi_device, &dxgi))) return;
  if (SUCCEEDED(((HRESULT(WINAPI *)(void *, void **))(*(void ***)dxgi)[7])(dxgi, &adapter)) && adapter) {
    void *first = factory_of(adapter), *second = factory_of(adapter);
    if (first) tap_factory(first);
    if (first != second) tap(adapter, 6, adapter_parent);
    if (first) RELEASE(first);
    if (second) RELEASE(second);
    RELEASE(adapter);
  }
  RELEASE(dxgi);
}

/* The functions that programs import, and what stands in for them. */

static FARPROC real(const char *library, const char *name) {
  HMODULE module = GetModuleHandleA(library);
  return GetProcAddress(module ? module : LoadLibraryA(library), name);
}
#define REAL(library, name) ((typeof(&tap_##name))(void *)real(library, #name))

static HRESULT WINAPI tap_CreateDXGIFactory(const GUID *id, void **factory) {
  HRESULT result = REAL("dxgi.dll", CreateDXGIFactory)(id, factory);
  if (SUCCEEDED(result)) tap_factory(*factory);
  return result;
}

static HRESULT WINAPI tap_CreateDXGIFactory1(const GUID *id, void **factory) {
  HRESULT result = REAL("dxgi.dll", CreateDXGIFactory1)(id, factory);
  if (SUCCEEDED(result)) tap_factory(*factory);
  return result;
}

static HRESULT WINAPI tap_CreateDXGIFactory2(UINT flags, const GUID *id, void **factory) {
  HRESULT result = REAL("dxgi.dll", CreateDXGIFactory2)(flags, id, factory);
  if (SUCCEEDED(result)) tap_factory(*factory);
  return result;
}

/* A device that is made on a given adapter asks that for its factory, which may
 * be one that is tapped. So both get their own tables back meanwhile. */
typedef struct { void *factory, **factory_methods, **adapter_methods; } lifted;

static lifted lift_adapter(void *adapter) {
  lifted all = {0};
  all.adapter_methods = lift(adapter);
  if (adapter) all.factory = factory_of(adapter);
  all.factory_methods = lift(all.factory);
  return all;
}

static void put_back_adapter(void *adapter, lifted all) {
  put_back(all.factory, all.factory_methods);
  if (all.factory) RELEASE(all.factory);
  put_back(adapter, all.adapter_methods);
}

static HRESULT WINAPI tap_D3D11CreateDevice(void *adapter, int type, HMODULE software, UINT flags, const void *levels, UINT count, UINT version, void **device, void *level, void **context) {
  lifted all = lift_adapter(adapter);
  HRESULT result = REAL("d3d11.dll", D3D11CreateDevice)(adapter, type, software, flags, levels, count, version, device, level, context);
  put_back_adapter(adapter, all);
  if (SUCCEEDED(result) && device) tap_device(*device);
  return result;
}

static HRESULT WINAPI tap_D3D11CreateDeviceAndSwapChain(void *adapter, int type, HMODULE software, UINT flags, const void *levels, UINT count, UINT version, const void *description,
                                                       void **chain, void **device, void *level, void **context) {
  lifted all = lift_adapter(adapter);
  HRESULT result = REAL("d3d11.dll", D3D11CreateDeviceAndSwapChain)(adapter, type, software, flags, levels, count, version, description, chain, device, level, context);
  put_back_adapter(adapter, all);
  if (SUCCEEDED(result) && chain) tap_chain(*chain);
  if (SUCCEEDED(result) && device) tap_device(*device);
  return result;
}

/* Direct3D 9 and 8 */

typedef HRESULT(WINAPI *present9_fn)(void *, const RECT *, const RECT *, HWND, const RGNDATA *);
typedef HRESULT(WINAPI *present9ex_fn)(void *, const RECT *, const RECT *, HWND, const RGNDATA *, DWORD);
typedef HRESULT(WINAPI *create9_fn)(void *, UINT, int, HWND, DWORD, void *, void **);
typedef HRESULT(WINAPI *create9ex_fn)(void *, UINT, int, HWND, DWORD, void *, void *, void **);

static HRESULT WINAPI device9_present(void *device, const RECT *from, const RECT *to, HWND window, const RGNDATA *dirty) {
  if (enter()) note(device, TAP_D3D9);
  HRESULT result = ORIGINAL(device, 17, present9_fn)(device, from, to, window, dirty);
  leave();
  return result;
}

static HRESULT WINAPI device9_present_ex(void *device, const RECT *from, const RECT *to, HWND window, const RGNDATA *dirty, DWORD flags) {
  if (enter()) note(device, TAP_D3D9);
  HRESULT result = ORIGINAL(device, 121, present9ex_fn)(device, from, to, window, dirty, flags);
  leave();
  return result;
}

static HRESULT WINAPI chain9_present(void *chain, const RECT *from, const RECT *to, HWND window, const RGNDATA *dirty, DWORD flags) {
  if (enter()) note(chain, TAP_D3D9);
  HRESULT result = ORIGINAL(chain, 3, present9ex_fn)(chain, from, to, window, dirty, flags);
  leave();
  return result;
}

static void tap_device9(void *device) {
  void *chain = NULL;
  tap(device, 17, device9_present);
  if (SUCCEEDED(((HRESULT(WINAPI *)(void *, UINT, void **))(*(void ***)device)[14])(device, 0, &chain)) && chain) {
    tap(chain, 3, chain9_present);
    RELEASE(chain);
  }
}

static HRESULT WINAPI d3d9_create(void *d3d, UINT adapter, int type, HWND window, DWORD flags, void *parameters, void **device) {
  HRESULT result = ORIGINAL(d3d, 16, create9_fn)(d3d, adapter, type, window, flags, parameters, device);
  if (SUCCEEDED(result)) tap_device9(*device);
  return result;
}

static HRESULT WINAPI d3d9_create_ex(void *d3d, UINT adapter, int type, HWND window, DWORD flags, void *parameters, void *mode, void **device) {
  HRESULT result = ORIGINAL(d3d, 20, create9ex_fn)(d3d, adapter, type, window, flags, parameters, mode, device);
  if (SUCCEEDED(result)) {
    tap_device9(*device);
    tap(*device, 121, device9_present_ex);
  }
  return result;
}

static void *WINAPI tap_Direct3DCreate9(UINT version) {
  void *d3d = REAL("d3d9.dll", Direct3DCreate9)(version);
  tap(d3d, 16, d3d9_create);
  return d3d;
}

static HRESULT WINAPI tap_Direct3DCreate9Ex(UINT version, void **d3d) {
  HRESULT result = REAL("d3d9.dll", Direct3DCreate9Ex)(version, d3d);
  if (SUCCEEDED(result)) {
    tap(*d3d, 16, d3d9_create);
    tap(*d3d, 20, d3d9_create_ex);
  }
  return result;
}

static HRESULT WINAPI device8_present(void *device, const RECT *from, const RECT *to, HWND window, const RGNDATA *dirty) {
  if (enter()) note(device, TAP_D3D8);
  HRESULT result = ORIGINAL(device, 15, present9_fn)(device, from, to, window, dirty);
  leave();
  return result;
}

static HRESULT WINAPI d3d8_create(void *d3d, UINT adapter, int type, HWND window, DWORD flags, void *parameters, void **device) {
  HRESULT result = ORIGINAL(d3d, 15, create9_fn)(d3d, adapter, type, window, flags, parameters, device);
  if (SUCCEEDED(result)) tap(*device, 15, device8_present);
  return result;
}

static void *WINAPI tap_Direct3DCreate8(UINT version) {
  void *d3d = REAL("d3d8.dll", Direct3DCreate8)(version);
  tap(d3d, 15, d3d8_create);
  return d3d;
}

/* OpenGL */

static BOOL WINAPI tap_SwapBuffers(HDC dc) {
  if (enter()) note(dc, TAP_OPENGL);
  BOOL result = REAL("gdi32.dll", SwapBuffers)(dc);
  leave();
  return result;
}

static BOOL WINAPI tap_wglSwapBuffers(HDC dc) {
  if (enter()) note(dc, TAP_OPENGL);
  BOOL result = REAL("opengl32.dll", wglSwapBuffers)(dc);
  leave();
  return result;
}

/* Vulkan: programs ask one of its two lookup functions for the present call. */

typedef void(WINAPI *vulkan_function)(void);
typedef struct {
  int type;
  const void *next;
  uint32_t wait_count;
  const uint64_t *waits;
  uint32_t chain_count;
  const uint64_t *chains;
} vulkan_present;

static int WINAPI tap_vkQueuePresentKHR(void *queue, const vulkan_present *present) {
  if (enter() && present->chain_count) note((void *)(uintptr_t)present->chains[0], TAP_VULKAN);
  int result = REAL("vulkan-1.dll", vkQueuePresentKHR)(queue, present);
  leave();
  return result;
}

static vulkan_function WINAPI tap_vkGetInstanceProcAddr(void *instance, const char *name);
static vulkan_function WINAPI tap_vkGetDeviceProcAddr(void *device, const char *name);

static vulkan_function vulkan_stand_in(vulkan_function found, const char *name) {
  if (!found || !name) return found;
  if (!strcmp(name, "vkQueuePresentKHR")) return (vulkan_function)(void *)tap_vkQueuePresentKHR;
  if (!strcmp(name, "vkGetInstanceProcAddr")) return (vulkan_function)(void *)tap_vkGetInstanceProcAddr;
  if (!strcmp(name, "vkGetDeviceProcAddr")) return (vulkan_function)(void *)tap_vkGetDeviceProcAddr;
  return found;
}

static vulkan_function WINAPI tap_vkGetInstanceProcAddr(void *instance, const char *name) {
  return vulkan_stand_in(REAL("vulkan-1.dll", vkGetInstanceProcAddr)(instance, name), name);
}

static vulkan_function WINAPI tap_vkGetDeviceProcAddr(void *device, const char *name) {
  return vulkan_stand_in(REAL("vulkan-1.dll", vkGetDeviceProcAddr)(device, name), name);
}

/* Import tables */

static FARPROC WINAPI tap_GetProcAddress(HMODULE module, const char *name);
static HMODULE WINAPI tap_LoadLibraryA(const char *name);
static HMODULE WINAPI tap_LoadLibraryW(const wchar_t *name);
static HMODULE WINAPI tap_LoadLibraryExA(const char *name, HANDLE file, DWORD flags);
static HMODULE WINAPI tap_LoadLibraryExW(const wchar_t *name, HANDLE file, DWORD flags);

#define ENTRY(name) {#name, (void *)tap_##name}
static const struct { const char *name; void *replacement; } stand_ins[] = {
    ENTRY(CreateDXGIFactory), ENTRY(CreateDXGIFactory1), ENTRY(CreateDXGIFactory2), ENTRY(D3D11CreateDevice), ENTRY(D3D11CreateDeviceAndSwapChain),
    ENTRY(Direct3DCreate9), ENTRY(Direct3DCreate9Ex), ENTRY(Direct3DCreate8), ENTRY(SwapBuffers), ENTRY(wglSwapBuffers),
    ENTRY(vkQueuePresentKHR), ENTRY(vkGetInstanceProcAddr), ENTRY(vkGetDeviceProcAddr),
    ENTRY(GetProcAddress), ENTRY(LoadLibraryA), ENTRY(LoadLibraryW), ENTRY(LoadLibraryExA), ENTRY(LoadLibraryExW)};

static void *stand_in(const char *name) {
  for (size_t i = 0; i < sizeof stand_ins / sizeof *stand_ins; i++)
    if (!strcmp(stand_ins[i].name, name)) return stand_ins[i].replacement;
  return NULL;
}

/* The program's modules are those outside the Windows folder. */
static int is_programs(HMODULE module) {
  wchar_t path[MAX_PATH];
  return module != self && GetModuleFileNameW(module, path, MAX_PATH) && _wcsnicmp(path, system_folder, wcslen(system_folder));
}

static void tap_imports(HMODULE module) {
  char *base = (char *)module;
  IMAGE_NT_HEADERS *headers = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
  IMAGE_DATA_DIRECTORY *where = &headers->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
  if (!where->VirtualAddress) return;
  for (IMAGE_IMPORT_DESCRIPTOR *import = (void *)(base + where->VirtualAddress); import->Name; import++) {
    if (!import->OriginalFirstThunk) continue;
    IMAGE_THUNK_DATA *name = (void *)(base + import->OriginalFirstThunk), *slot = (void *)(base + import->FirstThunk);
    for (; name->u1.AddressOfData; name++, slot++) {
      if (IMAGE_SNAP_BY_ORDINAL(name->u1.Ordinal)) continue;
      void *replacement = stand_in(((IMAGE_IMPORT_BY_NAME *)(base + name->u1.AddressOfData))->Name);
      DWORD old;
      if (!replacement || slot->u1.Function == (ULONG_PTR)replacement) continue;
      if (VirtualProtect(&slot->u1.Function, sizeof(void *), PAGE_READWRITE, &old)) {
        slot->u1.Function = (ULONG_PTR)replacement;
        VirtualProtect(&slot->u1.Function, sizeof(void *), old, &old);
      }
    }
  }
}

static void tap_modules(void) {
  HMODULE modules[1024];
  DWORD size = 0;
  DWORD error = GetLastError();
  if (K32EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &size))
    for (DWORD i = 0; i < size / sizeof *modules && i < 1024; i++)
      if (is_programs(modules[i])) tap_imports(modules[i]);
  SetLastError(error);
}

static FARPROC WINAPI tap_GetProcAddress(HMODULE module, const char *name) {
  FARPROC found = GetProcAddress(module, name);
  void *replacement = found && !IS_INTRESOURCE(name) ? stand_in(name) : NULL;
  return replacement && !is_programs(module) ? (FARPROC)replacement : found;
}

#define LOADS(call)       \
  HMODULE module = call;  \
  if (module) tap_modules(); \
  return module
static HMODULE WINAPI tap_LoadLibraryA(const char *name) { LOADS(LoadLibraryA(name)); }
static HMODULE WINAPI tap_LoadLibraryW(const wchar_t *name) { LOADS(LoadLibraryW(name)); }
static HMODULE WINAPI tap_LoadLibraryExA(const char *name, HANDLE file, DWORD flags) { LOADS(LoadLibraryExA(name, file, flags)); }
static HMODULE WINAPI tap_LoadLibraryExW(const wchar_t *name, HANDLE file, DWORD flags) { LOADS(LoadLibraryExW(name, file, flags)); }

BOOL WINAPI DllMain(HINSTANCE module, DWORD reason, void *unused) {
  (void)unused;
  if (reason != DLL_PROCESS_ATTACH) return TRUE;
  self = module;
  DisableThreadLibraryCalls(module);
  wchar_t path[MAX_PATH];
  if (!GetEnvironmentVariableW(L"HYDRA_LAB_TAP", path, MAX_PATH)) return FALSE;
  GetWindowsDirectoryW(system_folder, MAX_PATH);
  HANDLE file = CreateFileW(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) return FALSE;
  HANDLE mapping = CreateFileMappingW(file, NULL, PAGE_READWRITE, 0, sizeof(tap_file), NULL);
  out = mapping ? MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, sizeof(tap_file)) : NULL;
  if (!out) return FALSE;
  LARGE_INTEGER frequency;
  QueryPerformanceFrequency(&frequency);
  out->frequency = frequency.QuadPart;
  out->magic = TAP_MAGIC;
  nesting = TlsAlloc();
  InitializeCriticalSection(&guard);
  tap_modules();
  return TRUE;
}
