// Speed: many draws, fill, texture streaming, compute, and shaders seen for the
// first time. All of it is drawn offscreen, so neither the display nor vsync has
// a part in the numbers, and every result is compared with one worked out here.
//
//   scene-<api> --scene draws|fill|streaming|compute|shaders [--warm 1] [--salt <n>]
//
// shaders: draws with 48 shaders that no cache has met, one a frame, and times
// each from its creation to the finished frame, which is the hitch a player sees.
// With --warm 1 a second process has drawn with the very same shaders before.
#include "common.h"
#include "scene.h"
#include "fresh.h"

#define STRING_(x) #x
#define STRING(x) STRING_(x)

static gpu *g;
static UINT pixels[target_width * target_height], wanted[target_width * target_height];
static double times[4096];

static bool ok(const char *name, HRESULT hr)
{
    return SUCCEEDED(hr) || check(name, false, "%s: HRESULT 0x%08lx", g->error, (unsigned long)hr);
}

static int compare(const void *a, const void *b)
{
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static double percentile(int count, int percent)
{
    qsort(times, count, sizeof *times, compare);
    return times[(count - 1) * percent / 100];
}

static void want_rect(int left, int top, int width, int height, UINT color)
{
    for (int y = top; y < top + height; ++y)
        for (int x = left; x < left + width; ++x)
            wanted[y * target_width + x] = color;
}

static bool check_target(const char *name, int tolerance = 0)
{
    if (!ok(name, g->read(pixels)))
        return false;
    int bad = 0, at = 0;
    for (int i = 0; i < target_width * target_height; ++i)
    {
        int most = 0;
        for (int s = 0; s < 32; s += 8)
        {
            int d = abs((int)(pixels[i] >> s & 255) - (int)(wanted[i] >> s & 255));
            most = d > most ? d : most;
        }
        if (most > tolerance && !bad++)
            at = i;
    }
    return check(name, !bad, "%d of %d pixels are wrong, first (%d,%d): %08x, not %08x", bad, target_width * target_height, at % target_width,
            at / target_width, pixels[at], wanted[at]);
}

static color_t color_of(UINT c)
{
    return {(c >> 16 & 255) / 255.0f, (c >> 8 & 255) / 255.0f, (c & 255) / 255.0f, (c >> 24) / 255.0f};
}

// Solid textures that let some of the colour channels through.
static UINT mask(int i)
{
    return 0xff000000 | (i & 1 ? 0xff0000 : 0) | (i & 2 ? 0xff00 : 0) | (i & 4 ? 0xff : 0) | (i & 7 ? 0 : 0xffffff);
}

static bool masks(int count)
{
    for (int i = 0; i < count; ++i)
    {
        UINT data[16];
        for (UINT &t : data)
            t = mask(i);
        if (!ok("textures", g->texture(i, 4, data)))
            return false;
    }
    return true;
}

// 8192 draws a frame, each with constants of its own, a texture change every 8
// and a pipeline change every 32: what a big scene asks of a renderer's CPU side.
static void draws()
{
    const int columns = 128, rows = 64, count = columns * rows, frames = full_scale ? 300 : 60, warm = 8;
    if (!masks(16) || !ok("shaders", g->shader(0, scene_shaders[0].data, scene_shaders[0].size, false))
            || !ok("shaders", g->shader(1, scene_shaders[0].data, scene_shaders[0].size, true)))
        return;
    static UINT colors[count];
    for (int i = 0; i < count; ++i)
    {
        colors[i] = 0xff000000 | ((UINT)i * 37 & 255) << 16 | ((UINT)i * 101 & 255) << 8 | ((UINT)i * 13 & 255);
        want_rect(i % columns * 8, i / columns * 8, 8, 8, colors[i] & mask(i / 8 % 16));
    }
    double begun = 0;
    for (int f = 0; f < warm + frames; ++f)
    {
        if (f == warm)
        {
            if (!ok("draws", g->drain()))
                return;
            phase("draws", true);
            begun = now_us();
        }
        double t = now_us();
        if (!ok("draws", g->begin()))
            return;
        for (int i = 0; i < count; ++i)
            g->draw(i % columns * 8, i / columns * 8, 8, 8, color_of(colors[i]), i / 8 % 16, i / 32 % 2);
        if (f >= warm)
            times[f - warm] = (now_us() - t) / 1000;
        if (!ok("draws", g->end()))
            return;
    }
    if (!ok("draws", g->drain()))
        return;
    double all = (now_us() - begun) / 1000;
    phase("draws", false);
    metric("draws_frame_ms", all / frames, "ms", "lower");
    metric("draws_record_ms", percentile(frames, 50), "ms", "lower");
    metric("draws_per_second", count * frames / all * 1000, "1/s", "higher");
    check_target("draws");
}

// Layer upon layer of blending over the whole target: the GPU's side.
static void fill()
{
    const int layers = 200, frames = full_scale ? 200 : 40, warm = 5;
    if (!masks(8) || !ok("shaders", g->shader(0, scene_shaders[0].data, scene_shaders[0].size, true)))
        return;
    want_rect(0, 0, target_width, target_height, 0x01010101u * layers);
    double begun = 0;
    for (int f = 0; f < warm + frames; ++f)
    {
        if (f == warm)
        {
            if (!ok("fill", g->drain()))
                return;
            phase("fill", true);
            begun = now_us();
        }
        if (!ok("fill", g->begin()))
            return;
        for (int i = 0; i < layers; ++i)
            g->draw(0, 0, target_width, target_height, color_of(0x01010101), 0, 0);
        if (!ok("fill", g->end()))
            return;
    }
    if (!ok("fill", g->drain()))
        return;
    double all = (now_us() - begun) / 1000;
    phase("fill", false);
    metric("fill_frame_ms", all / frames, "ms", "lower");
    check_target("fill");
}

static UINT streamed(int frame, int index, int block)
{
    UINT v = (UINT)(frame * 4099 + index * 257 + block) * 2654435761u;
    return 0xff000000 | (v >> 8);
}

// Eight new textures of 512x512 a frame, 8 MB, as when a player runs through a world.
static void streaming()
{
    const int count = 8, size = 512, block = 16, blocks = size / block, frames = full_scale ? 300 : 60, warm = 4, side = 64;
    // Two sets of contents, so that filling them is not what is measured.
    static UINT sets[2][count][size * size];
    for (int s = 0; s < 2; ++s)
        for (int i = 0; i < count; ++i)
            for (int y = 0; y < size; ++y)
                for (int x = 0; x < size; ++x)
                    sets[s][i][y * size + x] = streamed(s, i, y / block * blocks + x / block);
    if (!ok("shaders", g->shader(0, scene_shaders[0].data, scene_shaders[0].size, false)))
        return;
    const int total = warm + frames;
    for (int i = 0; i < count; ++i)
        for (int y = 0; y < side; ++y)
            for (int x = 0; x < side; ++x)
                wanted[(64 + y) * target_width + i * 96 + x] = streamed((total - 1) & 1, i, y * 8 / block * blocks + x * 8 / block);
    double begun = 0;
    for (int f = 0; f < total; ++f)
    {
        if (f == warm)
        {
            if (!ok("streaming", g->drain()))
                return;
            phase("streaming", true);
            begun = now_us();
        }
        double t = now_us();
        for (int i = 0; i < count; ++i)
            if (!ok("streaming", g->texture(i, size, sets[f & 1][i])))
                return;
        if (!ok("streaming", g->begin()))
            return;
        for (int i = 0; i < count; ++i)
            g->draw(i * 96, 64, side, side, {1, 1, 1, 1}, i, 0);
        if (!ok("streaming", g->end()))
            return;
        if (f >= warm)
            times[f - warm] = (now_us() - t) / 1000;
    }
    if (!ok("streaming", g->drain()))
        return;
    double all = (now_us() - begun) / 1000;
    phase("streaming", false);
    metric("streaming_frame_ms", all / frames, "ms", "lower");
    metric("streaming_p99_ms", percentile(frames, 99), "ms", "lower");
    metric("streaming_mb_per_second", 8.0 * frames / all * 1000, "MB/s", "higher");
    check_target("streaming");
}

static void compute()
{
    const UINT count = 1 << 18, rounds = 256, dispatches = 8, frames = full_scale ? 200 : 40, warm = 4;
    static UINT data[count], got[count];
    for (UINT i = 0; i < count; ++i)
        data[i] = i * 2654435761u + 1;
    if (!ok("compute", g->mix_begin(data, count)))
        return;
    double begun = 0;
    for (UINT f = 0; f < warm + frames; ++f)
    {
        if (f == warm)
        {
            if (!ok("compute", g->drain()))
                return;
            phase("compute", true);
            begun = now_us();
        }
        if (!ok("compute", g->mix(rounds, dispatches)))
            return;
    }
    if (!ok("compute", g->drain()))
        return;
    double all = (now_us() - begun) / 1000;
    phase("compute", false);
    metric("compute_frame_ms", all / frames, "ms", "lower");
    if (!ok("compute", g->mix_read(got, count)))
        return;
    // A sample, as the CPU needs the GPU's whole work for each value.
    UINT bad = 0, at = 0, tried = 0;
    for (UINT i = 0; i < count; i += count / 256 + 1, ++tried)
    {
        UINT v = data[i];
        for (UINT d = 0; d < (warm + frames) * dispatches; ++d)
            for (UINT n = 0; n < rounds; ++n)
                v ^= v << 13, v ^= v >> 17, v ^= v << 5, v = v * 2654435761u + n;
        if (got[i] != v && !bad++)
            at = i;
    }
    check("compute", !bad, "%u of %u values are wrong, first %u: %08x", bad, tried, at, got[at]);
}

static bool run_before(const char *salt)
{
    char path[MAX_PATH], line[MAX_PATH + 64];
    GetModuleFileNameA(nullptr, path, sizeof path);
    snprintf(line, sizeof line, "\"%s\" --scene shaders --salt %s", path, salt);
    SECURITY_ATTRIBUTES inherit = {sizeof inherit, nullptr, TRUE};
    STARTUPINFOA startup = {sizeof startup};
    startup.dwFlags = STARTF_USESTDHANDLES;
    startup.hStdOutput = startup.hStdError = CreateFileA("NUL", GENERIC_WRITE, FILE_SHARE_WRITE, &inherit, OPEN_EXISTING, 0, nullptr);
    PROCESS_INFORMATION process;
    if (!CreateProcessA(nullptr, line, nullptr, nullptr, TRUE, CREATE_NO_WINDOW, nullptr, nullptr, &startup, &process))
        return check("first_process", false, "error %lu", GetLastError());
    WaitForSingleObject(process.hProcess, INFINITE);
    DWORD code = 1;
    GetExitCodeProcess(process.hProcess, &code);
    return check("first_process", !code, "exit code %lu", code);
}

static void shaders(const char *salt_text)
{
    const int count = 48;
    unsigned salt = (unsigned)strtoul(salt_text, nullptr, 10) % 100000;
    // The checksum has to come out as the one the shader compiler wrote.
    if (!memcmp(scene_shaders[0].data, "DXBC", 4))
    {
        alignas(8) static BYTE copy[32768];
        memcpy(copy, scene_shaders[1].data, scene_shaders[1].size);
        sign(copy, scene_shaders[1].size);
        if (!check("checksum", !memcmp(copy, scene_shaders[1].data, 20), "ours differs"))
            return;
    }
    else
        check("checksum", true);
    if (!masks(8))
        return;
    // The first frame ever sets much up that is no shader's doing.
    if (!ok("shaders", g->shader(count, scene_shaders[0].data, scene_shaders[0].size, false)) || !ok("shaders", g->begin()))
        return;
    g->draw(0, 0, 8, 8, {1, 1, 1, 1}, 0, count);
    if (!ok("shaders", g->end()) || !ok("shaders", g->drain()))
        return;
    phase("shaders", true);
    double total = 0, create = 0;
    int missing = 0;
    for (int i = 0; i < count; ++i)
    {
        const code &shape = scene_shaders[1 + i % 4];
        const UINT color = 0xff000000 | (UINT)(i * 5 + 10) << 16 | (UINT)(250 - i * 5) << 8 | 77;
        const void *bytes = variant(shape, 1.5f + (float)salt + i / 64.0f);
        if (!bytes)
        {
            check("shaders", false, "shader %d has no mark", i);
            return;
        }
        double t = now_us();
        if (!ok("shaders", g->shader(i, bytes, shape.size, false)))
            return;
        create += now_us() - t;
        if (!ok("shaders", g->begin()))
            return;
        g->draw(0, 0, target_width, target_height, color_of(color), 0, i);
        if (!ok("shaders", g->end()) || !ok("shaders", g->drain()))
            return;
        times[i] = (now_us() - t) / 1000;
        total += times[i];
        // A renderer that compiles behind the program's back leaves the draw out:
        // no hitch, but a hole in the picture. That is worth knowing, not a failure.
        if (!ok("shaders", g->read(pixels)))
            return;
        missing += pixels[target_width * 100 + 100] == 0;
        want_rect(0, 0, target_width, target_height, color);
    }
    phase("shaders", false);
    metric("shaders_total_ms", total, "ms", "lower");
    metric("shaders_create_ms", create / 1000, "ms", "info");
    metric("shaders_longest_ms", percentile(count, 100), "ms", "lower");
    metric("shaders_median_ms", percentile(count, 50), "ms", "lower");
    metric("shaders_left_out", missing, "draws", "lower");
    // By now the last one has to be there.
    for (int i = 0; i < 200; ++i)
    {
        if (!ok("shaders", g->begin()))
            return;
        const int last = count - 1;
        g->draw(0, 0, target_width, target_height, color_of(wanted[0]), 0, last);
        if (!ok("shaders", g->end()) || !ok("shaders", g->read(pixels)))
            return;
        if (pixels[0])
            break;
        Sleep(10);
    }
    check_target("shaders", 1);
}

int main(int argc, char **argv)
{
    const char *scene = option(argc, argv, "--scene"), *salt = option(argc, argv, "--salt"), *warm = option(argc, argv, "--warm");
    if (!scene)
        scene = "draws";
    char program[64], drawn[16];
    snprintf(program, sizeof program, "scene-" STRING(API) "-%s", scene);
    start(program, argc, argv);
    if (!salt)
    {
        LARGE_INTEGER t;
        QueryPerformanceCounter(&t);
        snprintf(drawn, sizeof drawn, "%u", (unsigned)((t.QuadPart ^ GetCurrentProcessId() * 7919) % 100000));
        salt = drawn;
    }
    info("salt", "%s", salt);
    if (!strcmp(scene, "shaders") && warm && *warm == '1' && !run_before(salt))
        return finish(0);
    g = make_gpu();
    HRESULT hr = g->start();
    if (!check("create", SUCCEEDED(hr), "%s: HRESULT 0x%08lx", g->error, (unsigned long)hr))
        return finish(3);
    info("adapter", "%s", g->adapter);
    if (!strcmp(scene, "draws"))
        draws();
    else if (!strcmp(scene, "fill"))
        fill();
    else if (!strcmp(scene, "streaming"))
        streaming();
    else if (!strcmp(scene, "compute") && g->computes())
        compute();
    else if (!strcmp(scene, "shaders"))
        shaders(salt);
    else
        return finish(2);
    return finish(0);
}
