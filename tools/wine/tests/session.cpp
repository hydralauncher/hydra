// Plays films through Media Foundation's media session, as games play a film on a loading screen, and ends them in every
// way a game may: stopped, paused, closed while they play or while they still open, looped, and with a second topology.
//
//   session <count> <seed> <file> [<way>]
//
// Exit code: 0 all ended, 2 a call failed, 3 a film gave no frame or no event, 4 a call did not return (it says which).
#include <initguid.h>
#include <windows.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <stdio.h>
#include <stdlib.h>

#define TRY(x) do { step = #x; HRESULT hr_ = (x); if (FAILED(hr_)) { printf("%s: %08lx\n", #x, hr_); return hr_; } } while (0)

static const GUID no_guid = {};

template <class T> struct Ptr {
    T *p = nullptr;
    ~Ptr() { if (p) p->Release(); }
    T *operator->() { return p; }
    operator T *() { return p; }
    T **operator&() { if (p) { p->Release(); p = nullptr; } return &p; }
};

static const char *volatile step = "start";
static volatile LONG round_, way_, progress;
static const char *ways[] = {"stop", "close", "shutdown", "early", "loop", "again", "pause", "end", "next", "while", "queue"};

static DWORD WINAPI watchdog(void *) {
    for (LONG last = -1, idle = 0;; Sleep(1000)) {
        if (progress != last) { last = progress; idle = 0; continue; }
        if (++idle < 40) continue;
        printf("round %ld (%s) DID NOT RETURN from %s\n", round_, ways[way_], step); TerminateProcess(GetCurrentProcess(), 4);
    }
}

struct Frames final : IMFSampleGrabberSinkCallback {
    LONG refs = 1; volatile LONG count = 0;
    STDMETHODIMP QueryInterface(REFIID iid, void **out) override {
        *out = iid == IID_IUnknown || iid == IID_IMFClockStateSink || iid == IID_IMFSampleGrabberSinkCallback ? this : nullptr;
        if (*out) AddRef(); return *out ? S_OK : E_NOINTERFACE;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs); }
    STDMETHODIMP_(ULONG) Release() override { LONG r = InterlockedDecrement(&refs); if (!r) delete this; return r; }
    STDMETHODIMP OnClockStart(MFTIME, LONGLONG) override { return S_OK; }
    STDMETHODIMP OnClockStop(MFTIME) override { return S_OK; }
    STDMETHODIMP OnClockPause(MFTIME) override { return S_OK; }
    STDMETHODIMP OnClockRestart(MFTIME) override { return S_OK; }
    STDMETHODIMP OnClockSetRate(MFTIME, float) override { return S_OK; }
    STDMETHODIMP OnSetPresentationClock(IMFPresentationClock *) override { return S_OK; }
    STDMETHODIMP OnProcessSample(REFGUID, DWORD, LONGLONG, LONGLONG, const BYTE *, DWORD) override { InterlockedIncrement(&count); return S_OK; }
    STDMETHODIMP OnShutdown() override { return S_OK; }
};

// Counts the session's events on Media Foundation's own threads, and asks for the next one there.
struct Events final : IMFAsyncCallback {
    LONG refs = 1; IMFMediaSession *session; volatile LONG seen[1000] = {}; MediaEventType order[64]; LONG orders = 0; volatile HRESULT error = S_OK; HANDLE changed = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    Events(IMFMediaSession *s) : session(s) { s->AddRef(); }
    ~Events() { session->Release(); CloseHandle(changed); }
    STDMETHODIMP QueryInterface(REFIID iid, void **out) override {
        *out = iid == IID_IUnknown || iid == IID_IMFAsyncCallback ? this : nullptr; if (*out) AddRef(); return *out ? S_OK : E_NOINTERFACE;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs); }
    STDMETHODIMP_(ULONG) Release() override { LONG r = InterlockedDecrement(&refs); if (!r) delete this; return r; }
    STDMETHODIMP GetParameters(DWORD *, DWORD *) override { return E_NOTIMPL; }
    STDMETHODIMP Invoke(IMFAsyncResult *result) override {
        Ptr<IMFMediaEvent> event; if (FAILED(session->EndGetEvent(result, &event))) return S_OK;
        MediaEventType type; HRESULT status; event->GetType(&type); event->GetStatus(&status);
        if (FAILED(status)) error = status;
        // The answers to commands
        if ((type == MESessionTopologySet || (type >= MESessionStarted && type <= MESessionStopped) || type == MESessionClosed) && orders < 64) order[orders++] = type;
        if (type < 1000) InterlockedIncrement(&seen[type]);
        SetEvent(changed);
        if (type != MESessionClosed) session->BeginGetEvent(this, nullptr);
        return S_OK;
    }
    bool wait(MediaEventType type, LONG count = 1) {
        for (int i = 0; i < 400 && seen[type] < count; i++) WaitForSingleObject(changed, 50);
        if (seen[type] < count) printf("round %ld (%s): event %lu did not come, last error %08lx\n", round_, ways[way_], (DWORD)type, error);
        return seen[type] >= count;
    }
};

static HRESULT topology(IMFMediaSource *source, IMFPresentationDescriptor *pd, Frames **frames, IMFTopology **out) {
    TRY(MFCreateTopology(out));
    DWORD streams; TRY(pd->GetStreamDescriptorCount(&streams));
    for (DWORD i = 0; i < streams; i++) {
        BOOL selected; Ptr<IMFStreamDescriptor> sd; TRY(pd->GetStreamDescriptorByIndex(i, &selected, &sd));
        if (!selected) continue;
        Ptr<IMFMediaTypeHandler> handler; GUID major; TRY(sd->GetMediaTypeHandler(&handler)); TRY(handler->GetMajorType(&major));
        const bool audio = major == MFMediaType_Audio;
        Ptr<IMFMediaType> type; TRY(MFCreateMediaType(&type));
        type->SetGUID(MF_MT_MAJOR_TYPE, major); type->SetGUID(MF_MT_SUBTYPE, audio ? MFAudioFormat_PCM : rand() % 2 ? MFVideoFormat_NV12 : MFVideoFormat_RGB32);
        if (audio) type->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
        Ptr<IMFActivate> sink; TRY(MFCreateSampleGrabberSinkActivate(type, frames[audio], &sink));
        Ptr<IMFTopologyNode> from, to; TRY(MFCreateTopologyNode(MF_TOPOLOGY_SOURCESTREAM_NODE, &from)); TRY(MFCreateTopologyNode(MF_TOPOLOGY_OUTPUT_NODE, &to));
        from->SetUnknown(MF_TOPONODE_SOURCE, source); from->SetUnknown(MF_TOPONODE_PRESENTATION_DESCRIPTOR, pd); from->SetUnknown(MF_TOPONODE_STREAM_DESCRIPTOR, sd);
        to->SetObject(sink); to->SetUINT32(MF_TOPONODE_STREAMID, 0); to->SetUINT32(MF_TOPONODE_NOSHUTDOWN_ON_REMOVE, FALSE);
        TRY((*out)->AddNode(from)); TRY((*out)->AddNode(to)); TRY(from->ConnectOutput(0, to, 0));
    }
    return S_OK;
}

static HRESULT film(const WCHAR *path, int way) {
    Ptr<IMFSourceResolver> resolver; TRY(MFCreateSourceResolver(&resolver));
    MF_OBJECT_TYPE kind; Ptr<IUnknown> object; TRY(resolver->CreateObjectFromURL(path, MF_RESOLUTION_MEDIASOURCE, nullptr, &kind, &object));
    Ptr<IMFMediaSource> source; TRY(object->QueryInterface(IID_IMFMediaSource, (void **)&source));
    Ptr<IMFPresentationDescriptor> pd; TRY(source->CreatePresentationDescriptor(&pd));
    Ptr<IMFMediaSession> session; TRY(MFCreateMediaSession(nullptr, &session));
    Ptr<Events> events; events.p = new Events(session);
    TRY(session->BeginGetEvent(events, nullptr));
    Ptr<Frames> video, audio; video.p = new Frames; audio.p = new Frames; Frames *frames[] = {video, audio};
    Ptr<IMFTopology> first; TRY(topology(source, pd, frames, &first)); TRY(session->SetTopology(0, first));
    PROPVARIANT zero; PropVariantInit(&zero); TRY(session->Start(&no_guid, &zero));
    bool ok = true;
    if (way != 3) {
        step = "waiting for the first frame";
        for (int i = 0; i < 2000 && !video->count && SUCCEEDED(events->error); i++) Sleep(10);
        if (!video->count) { printf("round %ld (%s): no frame, last error %08lx\n", round_, ways[way], events->error); ok = false; }
        Sleep(rand() % 120);
    } else Sleep(rand() % 40);
    zero.vt = VT_I8;
    switch (way) {
    case 0: TRY(session->Stop()); step = "waiting for the stop"; ok &= events->wait(MESessionStopped); break;
    case 4: // a loop, by a seek while the film plays
        for (int i = 0; i < 3; i++) { TRY(session->Start(&no_guid, &zero)); step = "waiting for the seek"; ok &= events->wait(MESessionStarted, i + 2); Sleep(rand() % 60); }
        break;
    case 5: { // the same film again as a topology of its own
        TRY(session->Stop()); Ptr<IMFTopology> second; TRY(topology(source, pd, frames, &second));
        TRY(session->SetTopology(MFSESSION_SETTOPOLOGY_IMMEDIATE, second)); TRY(session->Start(&no_guid, &zero)); Sleep(rand() % 100); break; }
    case 6: TRY(session->Pause()); step = "waiting for the pause"; ok &= events->wait(MESessionPaused); break;
    case 7: // to its end, and from the start again
        step = "waiting for the end"; ok &= events->wait(MESessionEnded); TRY(session->Start(&no_guid, &zero));
        step = "waiting for the next start"; ok &= events->wait(MESessionStarted, 2); Sleep(rand() % 200); break;
    case 8: // to its end, then as a topology of its own, as a player that repeats a film does; ends it at any moment around that
        for (int i = 0; i < 3 && ok; i++) {
            step = "waiting for the end"; ok &= events->wait(MESessionEnded, i + 1); Ptr<IMFTopology> next; TRY(topology(source, pd, frames, &next));
            TRY(session->SetTopology(MFSESSION_SETTOPOLOGY_IMMEDIATE, next)); TRY(session->Start(&no_guid, &zero));
            step = "waiting for the next start"; if (i < 2) ok &= events->wait(MESessionStarted, i + 2);
        }
        Sleep(rand() % 60); break;
    case 9: { // a second topology while the first one plays
        Ptr<IMFTopology> next; TRY(topology(source, pd, frames, &next)); TRY(session->SetTopology(MFSESSION_SETTOPOLOGY_IMMEDIATE, next));
        TRY(session->Start(&no_guid, &zero)); Sleep(rand() % 100); break; }
    case 10: { // many commands at once: each is answered, in the order in which they came
        Ptr<IMFTopology> next; TRY(topology(source, pd, frames, &next)); PROPVARIANT here; PropVariantInit(&here);
        TRY(session->Pause()); TRY(session->Start(&no_guid, &here)); TRY(session->Stop()); TRY(session->SetTopology(MFSESSION_SETTOPOLOGY_IMMEDIATE, next));
        TRY(session->Start(&no_guid, &zero)); TRY(session->Pause()); TRY(session->Start(&no_guid, &zero)); TRY(session->Stop()); break; }
    }
    if (way != 2) { TRY(session->Close()); step = "waiting for the close"; ok &= events->wait(MESessionClosed); }
    if (way == 10) {
        static const MediaEventType right[] = {MESessionTopologySet, MESessionStarted, MESessionPaused, MESessionStarted, MESessionStopped, MESessionTopologySet,
            MESessionStarted, MESessionPaused, MESessionStarted, MESessionStopped, MESessionClosed};
        if (events->orders != ARRAYSIZE(right) || memcmp(events->order, right, sizeof(right))) {
            printf("round %ld (queue): the answers came as", round_); for (int i = 0; i < events->orders; i++) printf(" %lu", (DWORD)events->order[i]); puts(""); ok = false;
        }
    }
    TRY(source->Shutdown()); TRY(session->Shutdown()); step = "releasing";
    return ok ? S_OK : S_FALSE;
}

int main(int argc, char **argv) {
    setvbuf(stdout, nullptr, _IONBF, 0);
    if (argc < 4) { puts("usage: session <count> <seed> <file> [<way>]"); return 1; }
    WCHAR path[MAX_PATH]; MultiByteToWideChar(CP_UTF8, 0, argv[3], -1, path, MAX_PATH);
    int count = atoi(argv[1]), bad = 0; srand(atoi(argv[2]));
    CloseHandle(CreateThread(nullptr, 0, watchdog, nullptr, 0, nullptr));
    CoInitializeEx(nullptr, COINIT_MULTITHREADED); MFStartup(MF_VERSION, 0);
    for (round_ = 0; round_ < count; round_++) {
        way_ = argc > 4 ? atoi(argv[4]) : round_ % 11; InterlockedIncrement(&progress);
        HRESULT hr = film(path, way_);
        if (hr != S_OK) { if (FAILED(hr)) printf("round %ld (%s) failed\n", round_, ways[way_]); bad++; }
    }
    step = "MFShutdown"; MFShutdown(); CoUninitialize();
    printf("%d of %d films ended badly\n", bad, count);
    return bad ? 3 : 0;
}
