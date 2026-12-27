// What the test programs share: their records, picture checks and the proof of
// which DLLs answered. The records are the lab's (tools/wine/lab/tests/src/lab.h),
// one line of JSON each, so that the lab and run.py both read them:
//   @lab begin  {"program":..,"arch":..,"nonce":..,"scale":..}
//   @lab phase  {"name":..,"at":"begin"|"end","qpc_us":..}
//   @lab check  {"name":..,"ok":..,"got":..,"want":..}
//   @lab metric {"name":..,"value":..,"unit":..,"better":"lower"|"higher"|"info"}
//   @lab info   {"name":..,"value":..}     also skip.<check> and module.<dll>
//   @lab end    {"checks":..,"failed":..,"nonce":..}
// Exit code: 0 all passed, 1 a check failed, 2 bad arguments, 3 no device.
#pragma once
#define WIN32_LEAN_AND_MEAN
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#include <initializer_list>
#include <windows.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

inline int checks, failures;
inline char nonce[64] = "none";
inline bool full_scale;

// One write for each record, so that a crash takes none of them along.
static void record(const char *format, ...)
{
    char text[2048];
    va_list args;
    va_start(args, format);
    int length = vsnprintf(text, sizeof text - 1, format, args);
    va_end(args);
    if (length < 0)
        return;
    if (length > (int)sizeof text - 2)
        length = sizeof text - 2;
    text[length++] = '\n';
    DWORD written;
    WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text, (DWORD)length, &written, nullptr);
}

static void clean(char *text)
{
    for (; *text; ++text)
        if (*text == '"' || *text == '\\' || (unsigned char)*text < 32)
            *text = '/';
}

static void info(const char *name, const char *format, ...)
{
    char value[1024];
    va_list args;
    va_start(args, format);
    vsnprintf(value, sizeof value, format, args);
    va_end(args);
    clean(value);
    record("@lab info {\"name\":\"%s\",\"value\":\"%s\"}", name, value);
}

static bool check(const char *name, bool ok, const char *format = "", ...)
{
    char why[512];
    va_list args;
    va_start(args, format);
    vsnprintf(why, sizeof why, format, args);
    va_end(args);
    clean(why);
    ++checks;
    failures += !ok;
    record("@lab check {\"name\":\"%s\",\"ok\":%s,\"got\":\"%s\",\"want\":\"\"}", name, ok ? "true" : "false", ok ? "" : why);
    return ok;
}

static bool check_hr(const char *name, HRESULT hr)
{
    if (FAILED(hr))
        check(name, false, "HRESULT 0x%08lx", (unsigned long)hr);
    return SUCCEEDED(hr);
}

static void skip(const char *name, const char *why)
{
    char key[80];
    snprintf(key, sizeof key, "skip.%s", name);
    info(key, "%s", why);
}

static void metric(const char *name, double value, const char *unit, const char *better)
{
    record("@lab metric {\"name\":\"%s\",\"value\":%.6g,\"unit\":\"%s\",\"better\":\"%s\"}", name, value, unit, better);
}

static double now_us()
{
    static LARGE_INTEGER frequency;
    LARGE_INTEGER t;
    if (!frequency.QuadPart)
        QueryPerformanceFrequency(&frequency);
    QueryPerformanceCounter(&t);
    return (double)t.QuadPart * 1e6 / (double)frequency.QuadPart;
}

static void phase(const char *name, bool begin)
{
    record("@lab phase {\"name\":\"%s\",\"at\":\"%s\",\"qpc_us\":%.1f}", name, begin ? "begin" : "end", now_us());
}

static const char *process_arch()
{
#if defined(__i386__)
    return "i386";
#else
    return "x86_64";
#endif
}

// The value after `name`, or null.
static const char *option(int argc, char **argv, const char *name)
{
    for (int i = 1; i + 1 < argc; ++i)
        if (!strcmp(argv[i], name))
            return argv[i + 1];
    return nullptr;
}

static void start(const char *program, int argc, char **argv)
{
    const char *given = option(argc, argv, "--nonce"), *scale = option(argc, argv, "--scale");
    if (given)
        snprintf(nonce, sizeof nonce, "%s", given);
    full_scale = scale && !strcmp(scale, "full");
    record("@lab begin {\"program\":\"%s\",\"arch\":\"%s\",\"nonce\":\"%s\",\"scale\":\"%s\"}", program, process_arch(), nonce,
            full_scale ? "full" : "quick");
}

// The headers as mapped. For an ARM64X image in an x86_64 process Windows and
// Wine change the machine to x86_64 while they map it; the file says ARM64.
static void print_modules()
{
    static const char *const names[] = {"d3d8", "d3d9", "d3d10core", "d3d11", "d3d12", "d3d12core", "dxgi",
            "winemetal", "mtld3d", "d9mtmetal", "wined3d", "winevulkan", "vulkan-1"};
    for (const char *name : names)
    {
        BYTE *base = (BYTE *)GetModuleHandleA(name);
        if (!base)
            continue;
        IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
        char key[32];
        snprintf(key, sizeof key, "module.%s", name);
        info(key, "machine=%04x timestamp=%08lx size=%08lx", nt->FileHeader.Machine,
                (unsigned long)nt->FileHeader.TimeDateStamp, (unsigned long)nt->OptionalHeader.SizeOfImage);
    }
}

static int finish(int code)
{
    print_modules();
    record("@lab end {\"checks\":%d,\"failed\":%d,\"nonce\":\"%s\"}", checks, failures, nonce);
    // Without the renderer's teardown, which is a check of its own.
    return code ? code : failures ? 1 : 0;
}

struct rgba
{
    int r, g, b, a;
};

static const int target_size = 64;

// Compares a whole 64x64 picture, R8G8B8A8, with a function of the pixel.
template <typename expect_fn>
static bool check_picture(const char *name, const BYTE *data, size_t pitch, int tolerance, expect_fn expect)
{
    int bad = 0, worst = 0, first_x = 0, first_y = 0;
    rgba first_got = {}, first_want = {};
    for (int y = 0; y < target_size; ++y)
    {
        for (int x = 0; x < target_size; ++x)
        {
            const BYTE *p = data + y * pitch + x * 4;
            rgba want = expect(x, y), got = {p[0], p[1], p[2], p[3]};
            int d[] = {abs(got.r - want.r), abs(got.g - want.g), abs(got.b - want.b), abs(got.a - want.a)};
            int most = 0;
            for (int v : d)
                most = v > most ? v : most;
            worst = most > worst ? most : worst;
            if (most <= tolerance)
                continue;
            if (!bad++)
                first_x = x, first_y = y, first_got = got, first_want = want;
        }
    }
    return check(name, !bad, "%d of %d pixels off by up to %d; first (%d,%d) is %d,%d,%d,%d, not %d,%d,%d,%d", bad,
            target_size * target_size, worst, first_x, first_y, first_got.r, first_got.g, first_got.b, first_got.a,
            first_want.r, first_want.g, first_want.b, first_want.a);
}

static int unorm(double v)
{
    return v <= 0 ? 0 : v >= 1 ? 255 : (int)(v * 255 + 0.5);
}

static const rgba background = {0, 0, 51, 255}; // the clear colour, 0 0 0.2 1

// The test triangle: red at the top left, green at the top right, blue at the
// bottom left. `centre` is where a pixel is sampled: 0.5 from D3D10 on, 0 in
// D3D9. That and the fill rule decide the pixels on the diagonal, which makes
// the count 2016 or 2080.
static rgba triangle_pixel(int x, int y, double centre)
{
    double g = (x + centre) / target_size, b = (y + centre) / target_size;
    if (g + b >= 1)
        return background;
    return {unorm(1 - g - b), unorm(g), unorm(b), 255};
}

// Texels of the 2x2 test texture.
static const BYTE texels[4][4] = {{255, 0, 0, 255}, {0, 255, 0, 255}, {0, 0, 255, 255}, {255, 255, 255, 255}};

static rgba texture_pixel(int x, int y)
{
    const BYTE *t = texels[(y >= target_size / 2) * 2 + (x >= target_size / 2)];
    return {t[0], t[1], t[2], t[3]};
}

// What compute.hlsl does, done here.
static const UINT compute_count = 256;

static UINT compute_input(UINT i)
{
    return i * 2654435761u >> 7;
}

static void check_compute(const char *prefix, const UINT *output, const UINT *counter, const BYTE *image, size_t pitch)
{
    char name[64];
    UINT bad = 0, at = 0, sum = 0, top = 0;
    for (UINT i = 0; i < compute_count; ++i)
    {
        UINT mirrored = (i & ~63u) + 63 - (i & 63), want = compute_input(mirrored) * 3 + (i ^ 0x55);
        if (output[i] != want && !bad++)
            at = i;
        sum += i;
        if (compute_input(i) > top)
            top = compute_input(i);
    }
    snprintf(name, sizeof name, "%s_group_shared", prefix);
    check(name, !bad, "%u of %u wrong, first %u is %u", bad, compute_count, at, output[at]);
    snprintf(name, sizeof name, "%s_atomics", prefix);
    check(name, counter[0] == sum && counter[1] == top, "sum %u, not %u; max %u, not %u", counter[0], sum, counter[1], top);
    bad = 0;
    for (UINT y = 0; y < compute_count / 8; ++y)
        for (UINT x = 0; x < 8; ++x)
            bad += ((const UINT *)(image + y * pitch))[x] != (y * 8 + x) * 1000;
    snprintf(name, sizeof name, "%s_typed_store", prefix);
    check(name, !bad, "%u of %u texels wrong", bad, compute_count);
}
