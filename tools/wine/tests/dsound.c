/* DirectSound from several threads at once, as a game does that skips a film: one closes and opens the film's sound,
 * one copies and frees the sounds of the game, one moves the listener. All of that is allowed, and none of it may
 * crash the mixer or damage the heap. Everything it plays is the lowest bit of 16, which nobody hears.
 *   dsound formats           formats that make no sense are refused
 *   dsound far               sounds made while the listener is too far away to hear them, and heard later
 *   dsound threads <seconds> [film|copies|listener ...]   only these threads; all without a name */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <dsound.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static IDirectSound8 *ds;
static IDirectSoundBuffer *primary;
static IDirectSound3DListener *listener;
static IDirectSoundBuffer *sound, *flat;
static volatile LONG stop, rounds[3], wrong;

static WAVEFORMATEX format(unsigned channels, unsigned rate, unsigned bits)
{
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, channels, rate};
    f.wBitsPerSample = bits;
    f.nBlockAlign = channels * bits / 8;
    f.nAvgBytesPerSec = f.nBlockAlign * rate;
    return f;
}

static HRESULT create(DWORD flags, DWORD bytes, WAVEFORMATEX *f, IDirectSoundBuffer **out)
{
    DSBUFFERDESC d = {sizeof(d), flags, bytes, 0, f};
    *out = NULL;
    return IDirectSound8_CreateSoundBuffer(ds, &d, out, NULL);
}

static void failed(const char *what, HRESULT hr)
{
    if (InterlockedIncrement(&wrong) < 10) printf("%s: %08lx\n", what, hr);
}

static void fill(IDirectSoundBuffer *b)
{
    void *p1, *p2;
    DWORD n1, n2, i;
    HRESULT hr = IDirectSoundBuffer_Lock(b, 0, 0, &p1, &n1, &p2, &n2, DSBLOCK_ENTIREBUFFER);
    if (FAILED(hr)) { failed("Lock", hr); return; }
    for (i = 0; i < n1 / 2; i++) ((short *)p1)[i] = i & 1;
    IDirectSoundBuffer_Unlock(b, p1, n1, p2, n2);
}

/* a film: a looping stereo buffer that is filled, played and closed */
static DWORD WINAPI film(void *arg)
{
    WAVEFORMATEX f = format(2, 44100, 16);
    unsigned seed = 1;
    while (!stop)
    {
        IDirectSoundBuffer *b;
        HRESULT hr = create(DSBCAPS_CTRLVOLUME | DSBCAPS_CTRLPAN | DSBCAPS_CTRLFREQUENCY | DSBCAPS_GLOBALFOCUS, 4096 << (seed & 3), &f, &b);
        if (FAILED(hr)) { failed("a film", hr); break; }
        fill(b);
        IDirectSoundBuffer_Play(b, 0, 0, DSBPLAY_LOOPING);
        fill(b);
        IDirectSoundBuffer_SetFrequency(b, 22050 + seed % 40000);
        if (!(++seed & 7)) Sleep(1);
        IDirectSoundBuffer_Stop(b);
        IDirectSoundBuffer_Release(b);
        InterlockedIncrement(&rounds[0]);
    }
    return 0;
}

/* the sounds of the game: copies of one buffer, played in a loop and freed */
static DWORD WINAPI copies(void *arg)
{
    IDirectSoundBuffer *from = arg, *b[8] = {0};
    unsigned i, n = 0;
    while (!stop)
    {
        HRESULT hr;
        i = n++ & 7;
        if (b[i]) IDirectSoundBuffer_Release(b[i]);
        b[i] = NULL;
        if (FAILED(hr = IDirectSound8_DuplicateSoundBuffer(ds, from, &b[i]))) { failed("a copy", hr); break; }
        IDirectSoundBuffer_Play(b[i], 0, 0, DSBPLAY_LOOPING);
        if (!(n & 15)) { fill(b[i]); Sleep(1); }
        InterlockedIncrement(&rounds[1]);
    }
    for (i = 0; i < 8; i++) if (b[i]) IDirectSoundBuffer_Release(b[i]);
    return 0;
}

static DWORD WINAPI move(void *arg)
{
    float x = 0;
    while (!stop)
    {
        IDirectSound3DListener_SetPosition(listener, x, 0, 0, DS3D_IMMEDIATE);
        IDirectSound3DListener_SetVelocity(listener, x, 0, 0, DS3D_DEFERRED);
        IDirectSound3DListener_CommitDeferredSettings(listener);
        x = x > 50 ? -50 : x + 1;
        InterlockedIncrement(&rounds[2]);
    }
    return 0;
}

static int formats(void)
{
    static const struct { const char *name; WAVEFORMATEX f; BOOL good; } tests[] =
    {
        {"16-bit stereo", {1, 2, 44100, 176400, 4, 16}, TRUE},
        {"nBlockAlign 0", {1, 2, 44100, 176400, 0, 16}},
        {"no channels", {1, 0, 44100, 176400, 0, 16}},
        {"no bits", {1, 2, 44100, 176400, 0, 0}},
        {"4 bits", {1, 1, 44100, 22050, 0, 4}},
        {"no rate", {1, 2, 0, 176400, 4, 16}},
        {"nBlockAlign too large", {1, 2, 44100, 176400, 8, 16}},
        {"nBlockAlign beyond 16 bits", {1, 32768, 44100, 176400, 0, 16}},
        {"ADPCM", {2, 2, 44100, 44100, 0, 4}},
    };
    unsigned i, bad = 0;
    for (i = 0; i < ARRAYSIZE(tests); i++)
    {
        WAVEFORMATEX f = tests[i].f;
        IDirectSoundBuffer *b;
        HRESULT hr = create(DSBCAPS_GLOBALFOCUS, 4096, &f, &b);
        BOOL ok = SUCCEEDED(hr) == tests[i].good;
        printf("%s: %08lx%s\n", tests[i].name, hr, ok ? "" : " WRONG");
        bad += !ok;
        if (b) { IDirectSoundBuffer_Play(b, 0, 0, DSBPLAY_LOOPING); Sleep(50); IDirectSoundBuffer_Release(b); }
    }
    return bad != 0;
}

static BOOL heaps_are_whole(void)
{
    HANDLE heaps[64];
    unsigned h, m = GetProcessHeaps(ARRAYSIZE(heaps), heaps);
    for (h = 0; h < m && h < ARRAYSIZE(heaps); h++) if (!HeapValidate(heaps[h], 0, NULL)) return FALSE;
    return TRUE;
}

/* New Vegas loads its sounds during a film, with the listener at 4.8e36, and skips the film. How much the mixer keeps
 * of a sound was only known once the sound had been near enough, but the memory for it was allocated before. */
static int far_away(void)
{
    static const unsigned rates[] = {32000, 44100, 48000, 22050};
    IDirectSoundBuffer *b[48];
    unsigned i, n = 0, bad = 0;
    DWORD status, at;

    IDirectSound3DListener_SetPosition(listener, 4.8e36f, 4.8e36f, 4.8e36f, DS3D_IMMEDIATE);
    for (i = 0; i < 32; i++)
    {
        WAVEFORMATEX f = format(1, rates[i & 3], 16);
        if (FAILED(create(DSBCAPS_CTRL3D | DSBCAPS_CTRLFREQUENCY | DSBCAPS_CTRLVOLUME | DSBCAPS_GETCURRENTPOSITION2 |
                          DSBCAPS_MUTE3DATMAXDISTANCE | DSBCAPS_GLOBALFOCUS, 20000 + i * 2, &f, &b[n]))) { printf("no sound\n"); return 1; }
        fill(b[n++]);
    }
    for (i = 0; i < 16; i++)
        if (FAILED(IDirectSound8_DuplicateSoundBuffer(ds, b[i], &b[n++]))) { printf("no copy\n"); return 1; }
    if (!heaps_are_whole()) { printf("the heap is damaged before a sound plays\n"); return 1; }
    IDirectSound3DListener_SetPosition(listener, 0, 0, 0, DS3D_IMMEDIATE);
    for (i = 0; i < n; i++) { IDirectSoundBuffer_SetVolume(b[i], -1000); IDirectSoundBuffer_Play(b[i], 0, 0, DSBPLAY_LOOPING); }
    for (i = 0; i < 5; i++)
    {
        Sleep(100);
        if (!heaps_are_whole()) { printf("the heap is damaged once the sounds play\n"); return 1; }
    }
    for (i = 0; i < n; i++)
    {
        IDirectSoundBuffer_GetStatus(b[i], &status); IDirectSoundBuffer_GetCurrentPosition(b[i], &at, NULL);
        if (!(status & DSBSTATUS_PLAYING) || !at) bad++;
        IDirectSoundBuffer_Release(b[i]);
    }
    if (!heaps_are_whole()) { printf("the heap is damaged after the sounds were freed\n"); return 1; }
    printf("%u sounds and copies made far away, %u don't play\n", n, bad);
    return bad != 0;
}

int main(int argc, char **argv)
{
    DSBUFFERDESC d = {sizeof(d), DSBCAPS_PRIMARYBUFFER | DSBCAPS_CTRL3D};
    WAVEFORMATEX mono = format(1, 22050, 16);
    HANDLE t[8];
    unsigned n = 0, i, all, count;
    HRESULT hr;

    setvbuf(stdout, NULL, _IONBF, 0);
    CoInitializeEx(NULL, COINIT_MULTITHREADED);
    if (FAILED(hr = DirectSoundCreate8(NULL, &ds, NULL))) { printf("no sound device: %08lx\n", hr); return 2; }
    IDirectSound8_SetCooperativeLevel(ds, GetDesktopWindow(), DSSCL_PRIORITY);
    if (argc > 1 && !strcmp(argv[1], "formats")) return formats();
    if (argc < 3 && !(argc > 1 && !strcmp(argv[1], "far"))) return 2;

    if (FAILED(hr = IDirectSound8_CreateSoundBuffer(ds, &d, &primary, NULL)) ||
        FAILED(hr = IDirectSoundBuffer_QueryInterface(primary, &IID_IDirectSound3DListener, (void **)&listener)) ||
        FAILED(hr = create(DSBCAPS_CTRL3D | DSBCAPS_CTRLVOLUME | DSBCAPS_CTRLFREQUENCY | DSBCAPS_GLOBALFOCUS, 8820, &mono, &sound)) ||
        FAILED(hr = create(DSBCAPS_CTRLVOLUME | DSBCAPS_GLOBALFOCUS, 4096, &mono, &flat)))
    { printf("no buffers: %08lx\n", hr); return 2; }
    fill(sound);
    fill(flat);
    if (!strcmp(argv[1], "far")) { fflush(stdout); TerminateProcess(GetCurrentProcess(), far_away()); }
    all = argc == 3;
#define WANT(name) (all || !strcmp(argv[i], name))
    for (i = all ? 2 : 3; i < argc; i++)
    {
        if (WANT("film")) t[n++] = CreateThread(NULL, 0, film, NULL, 0, NULL);
        if (WANT("copies"))
        {
            t[n++] = CreateThread(NULL, 0, copies, sound, 0, NULL);
            t[n++] = CreateThread(NULL, 0, copies, sound, 0, NULL);
        }
        if (WANT("listener")) t[n++] = CreateThread(NULL, 0, move, NULL, 0, NULL);
    }
    count = atoi(argv[2]);
    for (i = 0; i < count * 10 && !wrong; i++)
    {
        Sleep(100);
        if (!heaps_are_whole()) { printf("the heap is damaged\n"); wrong = 1; }
    }
    stop = 1;
    if (WaitForMultipleObjects(n, t, TRUE, 20000) == WAIT_TIMEOUT) { printf("a thread hangs\n"); return 1; }
    IDirectSoundBuffer_Play(flat, 0, 0, DSBPLAY_LOOPING);
    Sleep(100);
    IDirectSoundBuffer_GetStatus(flat, &d.dwFlags);
    IDirectSoundBuffer_Release(flat);
    IDirectSoundBuffer_Release(sound);
    printf("%ld films, %ld copies, %ld moves of the listener%s\n", rounds[0], rounds[1], rounds[2], wrong ? ", WRONG" : "");
    return wrong != 0;
}
