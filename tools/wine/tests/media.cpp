// Decodes a file through one of Windows' media interfaces, compares it with raw frames and samples that
// another decoder made, and reports the CPU time.
//
//   media <api> <file> [<reference .bgrx> <reference .s16>]
//     api: dshow, wmsync, mf (NV12), mfrgb (RGB32), mfdirect (RGB32 from the decoder itself), acm (a .mp3), xaudio (a .wav with WMA)
//   media loop <count> <api> <file>    opens, reads a little and closes
//   media again <count> <api> <file>   decodes it whole each time; no frame may come twice, and none be missing
//   media play <ms> <file>...          plays films one after the other the way old games do, with DirectShow's own
//                                      renderers and clock, but mute; stops each after <ms>, or at its end if that is 0
//
//   media shutdown <count>             shuts Media Foundation down while one of its callbacks runs
//   media refuse <file>                offers DirectShow's decoders samples that they can't read, more than they have buffers
//
// Exit code: 0 it decoded and matches, 2 the interface refused the file, 3 it differs.
#include <initguid.h>
#include <windows.h>
#include <dshow.h>
#include <dvdmedia.h>
#include <qedit.h>
#include <mfapi.h>
#include <mferror.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <msacm.h>
#include <nserror.h>
#include <psapi.h>
#include <wmsdk.h>
#include <xaudio2.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string>
#include <vector>

DEFINE_GUID(CLSID_NullOutput, 0xc1f400a4, 0x3f08, 0x11d3, 0x9f, 0x0b, 0x00, 0x60, 0x08, 0x03, 0x9e, 0x37);
static const GUID no_guid = {};

#define TRY(x) do { HRESULT hr_ = (x); if (FAILED(hr_)) { if (!quiet) printf("%s: %08lx\n", #x, hr_); return hr_; } } while (0)

static bool quiet;
static int limit; // stop after this many frames or buffers; 0 for all

template <class T> struct Ptr {
    T *p = nullptr;
    ~Ptr() { if (p) p->Release(); }
    T *operator->() { return p; }
    operator T *() { return p; }
    T **operator&() { if (p) { p->Release(); p = nullptr; } return &p; }
};

static std::vector<BYTE> read_file(const char *path) {
    std::vector<BYTE> data;
    if (FILE *f = path ? fopen(path, "rb") : nullptr) {
        _fseeki64(f, 0, SEEK_END); data.resize(_ftelli64(f)); rewind(f);
        data.resize(fread(data.data(), 1, data.size(), f)); fclose(f);
    }
    return data;
}

struct Result {
    FILE *ref = nullptr; std::vector<BYTE> frame;
    int w = 0, h = 0, frames = 0, compared = 0, buffers = 0; double worst = 99, sum = 0;
    std::vector<short> audio, ref_audio; int rate = 0, channels = 0;
    LONGLONG last_time = -1; int backwards = 0, repeated = 0;

    ~Result() { if (ref) fclose(ref); }

    // One frame, top row first. bpp 4: BGRX; 1: only luma is compared.
    void video(const BYTE *data, int stride, int width, int height, int bpp, LONGLONG time) {

        static const int delay = getenv("MEDIA_DELAY") ? atoi(getenv("MEDIA_DELAY")) : 0; if (delay) Sleep(delay);
        w = width; h = height; frames++;
        if (time < last_time) backwards++;
        if (time == last_time) repeated++;
        last_time = time;
        if (const char *name = frames == 10 ? getenv("MEDIA_DUMP") : nullptr) {
            FILE *f = fopen(name, "wb"); for (int y = 0; y < h; y++) fwrite(data + (ptrdiff_t)y * stride, bpp, w, f); fclose(f);
        }
        if (!ref) return;
        frame.resize(w * h * 4);
        if (fread(frame.data(), 1, frame.size(), ref) != frame.size()) return;
        double err = 0; size_t n = 0;
        for (int y = 0; y < h; y++) {
            const BYTE *a = data + (ptrdiff_t)y * stride, *b = &frame[y * w * 4];
            for (int x = 0; x < w; x++, b += 4) {
                if (bpp == 4) for (int c = 0; c < 3; c++, n++) { int d = a[x * 4 + c] - b[c]; err += d * d; }
                else { double d = a[x] - (16 + (65.738 * b[2] + 129.057 * b[1] + 25.064 * b[0]) / 256); err += d * d; n++; }
            }
        }
        double psnr = err ? 10 * log10(255. * 255 * n / err) : 99;
        if (psnr < worst) worst = psnr;
        sum += psnr; compared++;
    }

    void sound(const BYTE *data, size_t size, const WAVEFORMATEX *f) {
        rate = f->nSamplesPerSec; channels = f->nChannels; buffers++;
        bool is_float = f->wFormatTag == WAVE_FORMAT_IEEE_FLOAT
            || (f->wFormatTag == WAVE_FORMAT_EXTENSIBLE && ((const WAVEFORMATEXTENSIBLE *)f)->SubFormat.Data1 == 3);
        if (is_float) for (size_t i = 0; i + 4 <= size; i += 4) {
            float v; memcpy(&v, data + i, 4); v *= 32768;
            audio.push_back(v > 32767 ? 32767 : v < -32768 ? -32768 : (short)lrintf(v));
        } else if (f->wBitsPerSample == 16) audio.insert(audio.end(), (const short *)data, (const short *)(data + size / 2 * 2));
    }

    bool report(double cpu, double wall) {
        bool ok = true;
        double seconds = 0;
        if (frames) {
            printf("video %dx%d, %d frames", w, h, frames);
            if (ref) {
                fseek(ref, 0, SEEK_END); int want = ftell(ref) / (w * h * 4);
                printf(" of %d, PSNR min %.1f mean %.1f dB", want, worst, compared ? sum / compared : 0);
                if (abs(frames - want) > 1 || !compared || worst < 28 || sum / compared < 32) ok = false;
            }
            if (backwards) { printf(", %d times go backwards", backwards); ok = false; }
            puts("");
        }
        if (!audio.empty()) {
            printf("audio %d Hz, %d channels, %zu samples", rate, channels, audio.size() / channels);
            seconds = double(audio.size()) / channels / rate;
            if (!ref_audio.empty()) {
                // Decoders differ in how much of the encoder's padding they keep.
                size_t n = std::min(audio.size(), ref_audio.size()), window = std::min<size_t>(n / 2, 20000 * channels), start = n / 4 / channels * channels;
                int best = 0; double best_snr = -99;
                for (int shift = -6000; shift <= 6000; shift++) {
                    ptrdiff_t from = (ptrdiff_t)start + shift * channels; double sig = 1, err = 1;
                    if (from < 0 || from + window > audio.size()) continue;
                    for (size_t i = 0; i < window; i += channels * 7) {
                        double b = ref_audio[start + i], d = audio[from + i] - b; sig += b * b; err += d * d;
                    }
                    double snr = 10 * log10(sig / err); if (snr > best_snr) best_snr = snr, best = shift;
                }
                printf(" of %zu, shifted by %d, SNR %.1f dB", ref_audio.size() / channels, best, best_snr);
                if (best_snr < 20 || llabs((long long)audio.size() - (long long)ref_audio.size()) > 8192ll * channels) ok = false;
            }
            puts("");
        }
        printf("CPU %.0f ms, elapsed %.0f ms", cpu, wall);
        if (seconds) printf(", CPU is %.2f%% of the %.1f s it plays", cpu / seconds / 10, seconds);
        PROCESS_MEMORY_COUNTERS memory = {}; GetProcessMemoryInfo(GetCurrentProcess(), &memory, sizeof(memory));
        printf(", peak %zu MB\n", memory.PeakWorkingSetSize >> 20);
        return ok && (frames || !audio.empty());
    }
};

// ---- DirectShow

struct Grabber final : ISampleGrabberCB {
    Result *result; Ptr<IBaseFilter> filter, renderer; Ptr<ISampleGrabber> grabber; AM_MEDIA_TYPE type = {}; bool video;
    volatile LONG count = 0;
    STDMETHODIMP QueryInterface(REFIID, void **out) { *out = this; return S_OK; }
    STDMETHODIMP_(ULONG) AddRef() { return 2; }
    STDMETHODIMP_(ULONG) Release() { return 1; }
    STDMETHODIMP BufferCB(double, BYTE *, long) { return S_OK; }
    STDMETHODIMP SampleCB(double time, IMediaSample *sample) {
        BYTE *data; sample->GetPointer(&data); long size = sample->GetActualDataLength();
        InterlockedIncrement(&count);
        if (video) {
            const BITMAPINFOHEADER &b = type.formattype == FORMAT_VideoInfo2 ? ((VIDEOINFOHEADER2 *)type.pbFormat)->bmiHeader
                : ((VIDEOINFOHEADER *)type.pbFormat)->bmiHeader;
            int h = abs(b.biHeight), stride = b.biWidth * 4;
            if (size < stride * h) { printf("short frame: %ld bytes\n", size); return E_FAIL; }
            if (b.biHeight > 0) data += stride * (h - 1), stride = -stride;
            result->video(data, stride, b.biWidth, h, 4, (LONGLONG)(time * 1e7));
        } else result->sound(data, size, (WAVEFORMATEX *)type.pbFormat);
        return S_OK;
    }
    ~Grabber() { if (grabber) grabber->SetCallback(nullptr, 0); CoTaskMemFree(type.pbFormat); }
};

static HRESULT pin_of(IBaseFilter *filter, PIN_DIRECTION want, IPin **out) {
    Ptr<IEnumPins> pins; TRY(filter->EnumPins(&pins));
    for (;;) {
        Ptr<IPin> pin; PIN_DIRECTION dir; if (pins->Next(1, &pin, nullptr) != S_OK) return E_FAIL;
        Ptr<IPin> peer; pin->QueryDirection(&dir);
        if (dir == want && FAILED(pin->ConnectedTo(&peer))) { *out = pin; pin->AddRef(); return S_OK; }
    }
}

static HRESULT add_grabber(IGraphBuilder *graph, Grabber &g, Result *result, bool video) {
    g.result = result; g.video = video;
    TRY(CoCreateInstance(CLSID_SampleGrabber, nullptr, CLSCTX_INPROC_SERVER, IID_IBaseFilter, (void **)&g.filter));
    TRY(CoCreateInstance(CLSID_NullOutput, nullptr, CLSCTX_INPROC_SERVER, IID_IBaseFilter, (void **)&g.renderer));
    TRY(g.filter->QueryInterface(IID_ISampleGrabber, (void **)&g.grabber));
    AM_MEDIA_TYPE want = {}; want.majortype = video ? MEDIATYPE_Video : MEDIATYPE_Audio;
    want.subtype = video ? MEDIASUBTYPE_RGB32 : MEDIASUBTYPE_PCM;
    TRY(g.grabber->SetMediaType(&want));
    TRY(graph->AddFilter(g.filter, video ? L"video" : L"audio")); TRY(graph->AddFilter(g.renderer, L"null"));
    return S_OK;
}

static HRESULT connect_grabber(IGraphBuilder *graph, Grabber &g) {
    Ptr<IPin> in, out, null_in; TRY(pin_of(g.filter, PINDIR_INPUT, &in));
    Ptr<IEnumFilters> filters; TRY(graph->EnumFilters(&filters));
    std::vector<IBaseFilter *> all; IBaseFilter *f; while (filters->Next(1, &f, nullptr) == S_OK) all.push_back(f);
    HRESULT hr = E_FAIL;
    for (IBaseFilter *filter : all) {
        if (filter != g.filter.p && filter != g.renderer.p && FAILED(hr)) {
            Ptr<IEnumPins> pins; filter->EnumPins(&pins);
            for (;;) {
                Ptr<IPin> pin, peer; PIN_DIRECTION dir; if (pins->Next(1, &pin, nullptr) != S_OK) break;
                pin->QueryDirection(&dir);
                if (dir == PINDIR_OUTPUT && FAILED(pin->ConnectedTo(&peer)) && SUCCEEDED(hr = graph->Connect(pin, in))) break;
            }
        }
        filter->Release();
    }
    if (FAILED(hr)) { graph->RemoveFilter(g.filter); graph->RemoveFilter(g.renderer); return hr; }
    TRY(pin_of(g.filter, PINDIR_OUTPUT, &out)); TRY(pin_of(g.renderer, PINDIR_INPUT, &null_in));
    TRY(graph->ConnectDirect(out, null_in, nullptr));
    TRY(g.grabber->GetConnectedMediaType(&g.type));
    return g.grabber->SetCallback(&g, 0);
}

static HRESULT dshow(const WCHAR *path, Result &r) {
    Grabber video, audio; Ptr<IGraphBuilder> graph; Ptr<IBaseFilter> source;
    TRY(CoCreateInstance(CLSID_FilterGraph, nullptr, CLSCTX_INPROC_SERVER, IID_IGraphBuilder, (void **)&graph));
    TRY(graph->AddSourceFilter(path, L"source", &source));
    TRY(add_grabber(graph, video, &r, true));
    HRESULT v = connect_grabber(graph, video);
    TRY(add_grabber(graph, audio, &r, false));
    HRESULT a = connect_grabber(graph, audio);
    if (!quiet) {
        printf("graph:"); Ptr<IEnumFilters> filters; graph->EnumFilters(&filters); IBaseFilter *f;
        while (filters->Next(1, &f, nullptr) == S_OK) { FILTER_INFO i; f->QueryFilterInfo(&i); printf(" [%ls]", i.achName); if (i.pGraph) i.pGraph->Release(); f->Release(); }
        printf(" video %08lx audio %08lx\n", v, a);
    }
    if (FAILED(v) && FAILED(a)) return v;
    Ptr<IMediaFilter> clock; Ptr<IMediaControl> control; Ptr<IMediaEvent> event; Ptr<IMediaSeeking> seeking;
    TRY(graph->QueryInterface(IID_IMediaFilter, (void **)&clock)); TRY(graph->QueryInterface(IID_IMediaControl, (void **)&control));
    TRY(graph->QueryInterface(IID_IMediaEvent, (void **)&event)); TRY(graph->QueryInterface(IID_IMediaSeeking, (void **)&seeking));
    clock->SetSyncSource(nullptr);
    LONGLONG duration = 0; seeking->GetDuration(&duration);
    if (!quiet) printf("duration %.3f s\n", duration / 1e7);
    TRY(control->Run());
    long code = 0; HRESULT hr = S_OK;
    if (limit) {
        for (int i = 0; i < 500 && video.count + audio.count < limit; i++) Sleep(2);
        LONGLONG zero = 0; seeking->SetPositions(&zero, AM_SEEKING_AbsolutePositioning, nullptr, AM_SEEKING_NoPositioning);
    } else hr = event->WaitForCompletion(120000, &code);
    control->Stop();
    if (hr != S_OK) { printf("it did not end: %08lx\n", hr); return E_ABORT; }
    if (!limit && code != EC_COMPLETE && !quiet) printf("ended with event %ld\n", code);
    return S_OK;
}

// A sample without memory.
struct Unreadable final : IMediaSample {
    STDMETHODIMP QueryInterface(REFIID iid, void **out) {
        if (iid != IID_IUnknown && iid != IID_IMediaSample) { *out = nullptr; return E_NOINTERFACE; }
        *out = this; return S_OK;
    }
    STDMETHODIMP_(ULONG) AddRef() { return 2; }
    STDMETHODIMP_(ULONG) Release() { return 1; }
    STDMETHODIMP GetPointer(BYTE **data) { *data = nullptr; return E_FAIL; }
    STDMETHODIMP_(long) GetSize() { return 0; }
    STDMETHODIMP GetTime(REFERENCE_TIME *, REFERENCE_TIME *) { return VFW_E_SAMPLE_TIME_NOT_SET; }
    STDMETHODIMP SetTime(REFERENCE_TIME *, REFERENCE_TIME *) { return S_OK; }
    STDMETHODIMP IsSyncPoint() { return S_FALSE; }
    STDMETHODIMP SetSyncPoint(BOOL) { return S_OK; }
    STDMETHODIMP IsPreroll() { return S_FALSE; }
    STDMETHODIMP SetPreroll(BOOL) { return S_OK; }
    STDMETHODIMP_(long) GetActualDataLength() { return 0; }
    STDMETHODIMP SetActualDataLength(long) { return S_OK; }
    STDMETHODIMP GetMediaType(AM_MEDIA_TYPE **type) { *type = nullptr; return S_FALSE; }
    STDMETHODIMP SetMediaType(AM_MEDIA_TYPE *) { return S_OK; }
    STDMETHODIMP IsDiscontinuity() { return S_FALSE; }
    STDMETHODIMP SetDiscontinuity(BOOL) { return S_OK; }
    STDMETHODIMP GetMediaTime(LONGLONG *, LONGLONG *) { return VFW_E_MEDIA_TIME_NOT_SET; }
    STDMETHODIMP SetMediaTime(LONGLONG *, LONGLONG *) { return S_OK; }
};

struct Offer { IMemInputPin *pin; volatile LONG count, accepted; };
static DWORD WINAPI offer(void *arg) {
    Offer *o = (Offer *)arg; static Unreadable sample;
    for (int i = 0; i < 100; i++) { if (SUCCEEDED(o->pin->Receive(&sample))) o->accepted++; InterlockedIncrement(&o->count); }
    return 0;
}

static int refuse(const WCHAR *path) {
    Result r; Grabber video; Ptr<IGraphBuilder> graph; Ptr<IBaseFilter> source; Ptr<IMediaFilter> clock; Ptr<IMediaControl> control; Ptr<IMediaEvent> event;
    TRY(CoCreateInstance(CLSID_FilterGraph, nullptr, CLSCTX_INPROC_SERVER, IID_IGraphBuilder, (void **)&graph));
    TRY(graph->AddSourceFilter(path, L"source", &source));
    TRY(add_grabber(graph, video, &r, true)); TRY(connect_grabber(graph, video));
    TRY(graph->QueryInterface(IID_IMediaFilter, (void **)&clock)); TRY(graph->QueryInterface(IID_IMediaControl, (void **)&control));
    TRY(graph->QueryInterface(IID_IMediaEvent, (void **)&event));
    clock->SetSyncSource(nullptr); TRY(control->Run());
    long code = 0; TRY(event->WaitForCompletion(60000, &code)); // the graph still runs, and nobody else feeds the decoders

    // From the grabber up to the filter that splits the file, which has no input or reads it by itself.
    int decoders = 0, bad = 0; IBaseFilter *filter = video.filter; filter->AddRef();
    while (filter) {
        IBaseFilter *upstream = nullptr; Ptr<IEnumPins> pins; filter->EnumPins(&pins);
        for (;;) {
            Ptr<IPin> pin, peer; PIN_DIRECTION dir; if (pins->Next(1, &pin, nullptr) != S_OK) break;
            pin->QueryDirection(&dir); if (dir != PINDIR_INPUT || FAILED(pin->ConnectedTo(&peer))) continue;
            PIN_INFO info; if (SUCCEEDED(peer->QueryPinInfo(&info))) upstream = info.pFilter;
            Ptr<IMemInputPin> memory;
            if (filter == video.filter.p || FAILED(pin->QueryInterface(IID_IMemInputPin, (void **)&memory))) break;
            FILTER_INFO name = {}; filter->QueryFilterInfo(&name); if (name.pGraph) name.pGraph->Release();
            Offer o = { memory }; HANDLE thread = CreateThread(nullptr, 0, offer, &o, 0, nullptr);
            bool stuck = WaitForSingleObject(thread, 5000) != WAIT_OBJECT_0;
            printf("[%ls] %ld of 100 samples answered, %ld accepted%s\n", name.achName, o.count, o.accepted, stuck ? ", STUCK" : "");
            if (stuck) TerminateProcess(GetCurrentProcess(), 4);
            CloseHandle(thread); decoders++; if (o.accepted) bad++;
            break;
        }
        filter->Release(); filter = upstream;
    }
    control->Stop();
    if (!decoders) puts("no decoder found");
    return !decoders || bad ? 3 : 0;
}

static int play(int stop_after, int count, char **files) {
    int bad = 0;
    for (int i = 0; i < count; i++) {
        WCHAR path[MAX_PATH]; MultiByteToWideChar(CP_UTF8, 0, files[i], -1, path, MAX_PATH);
        Ptr<IGraphBuilder> graph; Ptr<IMediaControl> control; Ptr<IMediaEventEx> event; Ptr<IVideoWindow> window; Ptr<IBasicAudio> audio;
        Ptr<IMediaSeeking> seeking; LONGLONG duration = 0, position = 0; const char *file = strrchr(files[i], '/'); file = file ? file + 1 : files[i];
        ULONGLONG start = GetTickCount64();
        TRY(CoCreateInstance(CLSID_FilterGraph, nullptr, CLSCTX_INPROC_SERVER, IID_IGraphBuilder, (void **)&graph));
        graph->QueryInterface(IID_IMediaControl, (void **)&control); graph->QueryInterface(IID_IMediaEventEx, (void **)&event);
        graph->QueryInterface(IID_IVideoWindow, (void **)&window); graph->QueryInterface(IID_IBasicAudio, (void **)&audio);
        graph->QueryInterface(IID_IMediaSeeking, (void **)&seeking);
        HRESULT hr = graph->RenderFile(path, nullptr);
        printf("%s: RenderFile %08lx", file, hr);
        if (FAILED(hr)) { printf(" after %llu ms\n", GetTickCount64() - start); continue; }
        // Silent, or not at all. E_NOTIMPL: the graph has no sound renderer.
        HRESULT mute = audio->put_Volume(-10000);
        if (FAILED(mute) && mute != E_NOTIMPL) { printf(", cannot mute: %08lx\n", mute); bad++; continue; }
        window->put_AutoShow(OAFALSE); seeking->GetDuration(&duration);
        hr = control->Run(); printf(", Run %08lx", hr);
        long code = 0; LONG_PTR a, b; bool ended = false; ULONGLONG limit_ms = stop_after ? stop_after : duration / 10000 + 10000, begin = GetTickCount64();
        while (GetTickCount64() - begin < limit_ms && !ended) {
            MSG msg; while (PeekMessageA(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
            if (event->GetEvent(&code, &a, &b, 10) == S_OK) {
                event->FreeEventParams(code, a, b);
                ended = code == EC_COMPLETE || code == EC_ERRORABORT || code == EC_USERABORT || code == EC_STREAM_ERROR_STOPPED;
            }
        }
        seeking->GetCurrentPosition(&position); ULONGLONG played = GetTickCount64() - begin;
        hr = control->Stop();
        printf(", %s after %llu ms at %.2f of %.2f s, Stop %08lx\n", ended ? code == EC_COMPLETE ? "complete" : "error event" : stop_after ? "stopped" : "DID NOT END",
            played, position / 1e7, duration / 1e7, hr);
        if (!ended && !stop_after) bad++;
        // Runs at normal speed, so the length has to be about the time that it took.
        if (ended && llabs(duration / 10000 - (LONGLONG)played) > 1500) { bad++; printf("%s: WRONG LENGTH\n", file); }
    }
    return bad ? 3 : 0;
}

// ---- Windows Media Format

static HRESULT wmsync(const WCHAR *path, Result &r) {
    typedef HRESULT(WINAPI *Create)(IUnknown *, DWORD, IWMSyncReader **);
    Create create = (Create)(void *)GetProcAddress(LoadLibraryA("wmvcore.dll"), "WMCreateSyncReader");
    Ptr<IWMSyncReader> reader; TRY(create(nullptr, 0, &reader)); TRY(reader->Open(path));
    DWORD outputs = 0; TRY(reader->GetOutputCount(&outputs));
    std::vector<std::vector<BYTE>> types(outputs);
    for (DWORD i = 0; i < outputs; i++) {
        DWORD formats = 0, size = 0; reader->GetOutputFormatCount(i, &formats);
        for (DWORD n = 0; n < formats; n++) {
            Ptr<IWMOutputMediaProps> props; TRY(reader->GetOutputFormat(i, n, &props));
            size = 0; props->GetMediaType(nullptr, &size); std::vector<BYTE> t(size); TRY(props->GetMediaType((WM_MEDIA_TYPE *)t.data(), &size));
            WM_MEDIA_TYPE *mt = (WM_MEDIA_TYPE *)t.data();
            if (types[i].empty() || mt->subtype == MEDIASUBTYPE_RGB32) { TRY(reader->SetOutputProps(i, props)); types[i] = std::move(t); }
        }
        if (types[i].empty()) return E_FAIL;
    }
    TRY(reader->SetRange(0, 0));
    for (int count = 0; !limit || count < limit; count++) {
        Ptr<INSSBuffer> buffer; QWORD time, duration; DWORD flags, output = 0; WORD stream = 0;
        HRESULT hr = reader->GetNextSample(0, &buffer, &time, &duration, &flags, &output, &stream);
        if (hr == NS_E_NO_MORE_SAMPLES) break;
        TRY(hr);
        BYTE *data; DWORD size; buffer->GetBufferAndLength(&data, &size);
        WM_MEDIA_TYPE *mt = (WM_MEDIA_TYPE *)types.at(output).data();
        if (mt->majortype == WMMEDIATYPE_Audio) r.sound(data, size, (WAVEFORMATEX *)mt->pbFormat);
        else {
            const BITMAPINFOHEADER &b = ((VIDEOINFOHEADER *)mt->pbFormat)->bmiHeader; int h = abs(b.biHeight), stride = b.biWidth * 4;
            if (mt->subtype != MEDIASUBTYPE_RGB32 || (int)size < stride * h) { printf("frame of %lu bytes, type %08lx\n", size, mt->subtype.Data1); return E_FAIL; }
            if (b.biHeight > 0) data += stride * (h - 1), stride = -stride;
            r.video(data, stride, b.biWidth, h, 4, time);
        }
    }
    if (limit) reader->SetRange(0, 0);
    return reader->Close();
}

// ---- Media Foundation

static HRESULT mf(const WCHAR *path, Result &r, bool rgb, bool processor) {
    Ptr<IMFAttributes> attributes; TRY(MFCreateAttributes(&attributes, 1));
    if (processor) attributes->SetUINT32(MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, TRUE);
    Ptr<IMFSourceReader> reader; TRY(MFCreateSourceReaderFromURL(path, attributes, &reader));
    HRESULT set[2];
    for (int i = 0; i < 2; i++) {
        Ptr<IMFMediaType> type; TRY(MFCreateMediaType(&type));
        type->SetGUID(MF_MT_MAJOR_TYPE, i ? MFMediaType_Audio : MFMediaType_Video);
        type->SetGUID(MF_MT_SUBTYPE, i ? MFAudioFormat_PCM : rgb ? MFVideoFormat_RGB32 : MFVideoFormat_NV12);
        if (i) type->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
        set[i] = reader->SetCurrentMediaType(i ? MF_SOURCE_READER_FIRST_AUDIO_STREAM : MF_SOURCE_READER_FIRST_VIDEO_STREAM, nullptr, type);
    }
    if (!quiet) printf("SetCurrentMediaType: video %08lx audio %08lx\n", set[0], set[1]);
    if (FAILED(set[0]) && set[0] != MF_E_INVALIDSTREAMNUMBER) return set[0];
    if (FAILED(set[0]) && FAILED(set[1])) return set[0] == MF_E_INVALIDSTREAMNUMBER ? set[1] : set[0];
    for (DWORD i = 0; i < 2; i++) if (FAILED(set[i])) reader->SetStreamSelection(i ? MF_SOURCE_READER_FIRST_AUDIO_STREAM : MF_SOURCE_READER_FIRST_VIDEO_STREAM, FALSE);
    int open = SUCCEEDED(set[0]) + SUCCEEDED(set[1]);
    for (int count = 0; open && (!limit || count < limit); count++) {
        Ptr<IMFSample> sample; DWORD index, flags; LONGLONG time;
        TRY(reader->ReadSample(MF_SOURCE_READER_ANY_STREAM, 0, &index, &flags, &time, &sample));
        if (flags & MF_SOURCE_READERF_ERROR) return E_FAIL;
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM) open--;
        if (!sample) continue;
        Ptr<IMFMediaType> type; GUID major; TRY(reader->GetCurrentMediaType(index, &type)); type->GetMajorType(&major);
        Ptr<IMFMediaBuffer> buffer; TRY(sample->ConvertToContiguousBuffer(&buffer));
        BYTE *data; DWORD size; TRY(buffer->Lock(&data, nullptr, &size));
        if (major == MFMediaType_Audio) {
            WAVEFORMATEX *f; UINT32 n; MFCreateWaveFormatExFromMFMediaType(type, &f, &n); r.sound(data, size, f); CoTaskMemFree(f);
        } else {
            UINT32 w = 0, h = 0; MFGetAttributeSize(type, MF_MT_FRAME_SIZE, &w, &h);
            INT32 stride = 0; type->GetUINT32(MF_MT_DEFAULT_STRIDE, (UINT32 *)&stride);
            if (!stride) stride = rgb ? w * 4 : w;
            MFVideoArea area = {}; UINT32 cw = w, ch = h;
            if (SUCCEEDED(type->GetBlob(MF_MT_MINIMUM_DISPLAY_APERTURE, (UINT8 *)&area, sizeof(area), nullptr))) cw = area.Area.cx, ch = area.Area.cy;
            if (size < abs(stride) * h) { printf("frame of %lu bytes for %ux%u\n", size, w, h); return E_FAIL; }
            GUID subtype = {}; type->GetGUID(MF_MT_SUBTYPE, &subtype);
            if (subtype != (rgb ? MFVideoFormat_RGB32 : MFVideoFormat_NV12)) { printf("frames are of type %08lx\n", subtype.Data1); return E_FAIL; }
            if (stride < 0) data += -stride * (h - 1);
            if (!r.frames && !quiet) printf("%ux%u of %ux%u, stride %d, %lu bytes\n", cw, ch, w, h, stride, size);
            r.video(data, stride, cw, ch, rgb ? 4 : 1, time);
        }
        buffer->Unlock();
    }
    if (limit) { PROPVARIANT v; PropVariantInit(&v); v.vt = VT_I8; reader->SetCurrentPosition(no_guid, v); }
    return S_OK;
}

// ---- MP3 through ACM

static HRESULT acm(const WCHAR *path, Result &r) {
    char narrow[MAX_PATH]; WideCharToMultiByte(CP_ACP, 0, path, -1, narrow, MAX_PATH, nullptr, nullptr);
    std::vector<BYTE> data = read_file(narrow);
    MPEGLAYER3WAVEFORMAT in = {{WAVE_FORMAT_MPEGLAYER3, 2, 44100, 16000, 1, 0, MPEGLAYER3_WFX_EXTRA_BYTES}, MPEGLAYER3_ID_MPEG, MPEGLAYER3_FLAG_PADDING_OFF, 417, 1, 0};
    WAVEFORMATEX out = {WAVE_FORMAT_PCM, 2, 44100, 44100 * 4, 4, 16, 0}; HACMSTREAM stream;
    if (MMRESULT e = acmStreamOpen(&stream, nullptr, &in.wfx, &out, nullptr, 0, 0, 0)) { printf("acmStreamOpen: %u\n", e); return E_FAIL; }
    DWORD out_size; acmStreamSize(stream, 4170, &out_size, ACM_STREAMSIZEF_SOURCE); std::vector<BYTE> pcm(out_size * 2 + 65536), input(4170);
    ACMSTREAMHEADER h = {sizeof(h)}; h.pbSrc = input.data(); h.cbSrcLength = input.size(); h.pbDst = pcm.data(); h.cbDstLength = pcm.size();
    acmStreamPrepareHeader(stream, &h, 0);
    size_t kept = 0;
    for (size_t pos = 0; pos < data.size() || kept;) {
        size_t n = std::min(input.size() - kept, data.size() - pos); memcpy(input.data() + kept, data.data() + pos, n); pos += n;
        h.cbSrcLength = kept + n; h.cbSrcLengthUsed = h.cbDstLengthUsed = 0;
        if (acmStreamConvert(stream, &h, ACM_STREAMCONVERTF_BLOCKALIGN)) break;
        r.sound(pcm.data(), h.cbDstLengthUsed, &out);
        kept = kept + n - h.cbSrcLengthUsed; memmove(input.data(), input.data() + h.cbSrcLengthUsed, kept);
        if (!h.cbSrcLengthUsed || (limit && r.buffers >= limit)) break;
    }
    h.cbSrcLength = input.size(); acmStreamUnprepareHeader(stream, &h, 0); acmStreamClose(stream, 0);
    return S_OK;
}

// ---- WMA in XAudio2, silent: only its volume meter is read

static HRESULT xaudio(const WCHAR *path, Result &r) {
    char narrow[MAX_PATH]; WideCharToMultiByte(CP_ACP, 0, path, -1, narrow, MAX_PATH, nullptr, nullptr);
    std::vector<BYTE> file = read_file(narrow); const WAVEFORMATEX *format = nullptr; const BYTE *data = nullptr; DWORD size = 0;
    for (size_t i = 12; i + 8 <= file.size();) {
        DWORD n = *(DWORD *)&file[i + 4]; if (n > file.size() - i - 8) n = file.size() - i - 8;
        if (!memcmp(&file[i], "fmt ", 4)) format = (WAVEFORMATEX *)&file[i + 8];
        if (!memcmp(&file[i], "data", 4)) data = &file[i + 8], size = n;
        i += 8 + n + (n & 1);
    }
    if (!format || !data) return E_INVALIDARG;
    size /= format->nBlockAlign; std::vector<UINT32> cumulative(size);
    // A packet of WMA decodes to whole frames of 2048 samples; the table only has to grow for a sound that plays through once.
    double per_packet = double(format->nBlockAlign) / format->nAvgBytesPerSec * format->nSamplesPerSec * format->nChannels * 2;
    for (DWORD i = 0; i < size; i++) cumulative[i] = (UINT32)(per_packet * (i + 1)) / 4096 * 4096;
    Ptr<IXAudio2> engine; TRY(XAudio2Create(&engine, 0, XAUDIO2_DEFAULT_PROCESSOR));
    IXAudio2MasteringVoice *master; TRY(engine->CreateMasteringVoice(&master, 2, 48000, 0, nullptr, nullptr, AudioCategory_GameEffects)); master->SetVolume(0);
    IXAudio2SourceVoice *voice; TRY(engine->CreateSourceVoice(&voice, format));
    XAUDIO2_BUFFER b = {XAUDIO2_END_OF_STREAM, size * format->nBlockAlign, data}; XAUDIO2_BUFFER_WMA wma = {cumulative.data(), size};
    TRY(voice->SubmitSourceBuffer(&b, &wma)); TRY(voice->Start());
    XAUDIO2_VOICE_STATE state; int i = 0; UINT64 played = 0;
    do { Sleep(20); voice->GetState(&state); played = std::max<UINT64>(played, state.SamplesPlayed); } while (state.BuffersQueued && ++i < 1500);
    printf("played %llu samples at %lu Hz, %u buffers left\n", played, format->nSamplesPerSec, state.BuffersQueued);
    r.rate = format->nSamplesPerSec; r.channels = format->nChannels; r.audio.assign(played * r.channels, 0); r.ref_audio.clear();
    voice->DestroyVoice(); master->DestroyVoice(); engine->StopEngine();
    return state.BuffersQueued ? E_ABORT : S_OK;
}

static HRESULT decode(const std::string &api, const WCHAR *path, Result &r) {
    if (api == "dshow") return dshow(path, r);
    if (api == "wmsync") return wmsync(path, r);
    if (api == "mf" || api == "mfrgb" || api == "mfdirect") return mf(path, r, api != "mf", api == "mfrgb");
    if (api == "acm") return acm(path, r);
    if (api == "xaudio") return xaudio(path, r);
    printf("no such interface: %s\n", api.c_str()); return E_INVALIDARG;
}

static double cpu_ms() {
    FILETIME a, b, k, u; GetProcessTimes(GetCurrentProcess(), &a, &b, &k, &u);
    return ((((ULONGLONG)k.dwHighDateTime << 32) + k.dwLowDateTime) + (((ULONGLONG)u.dwHighDateTime << 32) + u.dwLowDateTime)) / 1e4;
}

// ---- Media Foundation is shut down while a callback runs that needs a work queue, as when a game quits during a film

struct UnlockCallback : IMFAsyncCallback {
    LONG refs = 1; DWORD queue = 0; HANDLE entered = CreateEventA(nullptr, FALSE, FALSE, nullptr);
    STDMETHODIMP QueryInterface(REFIID iid, void **out) override {
        *out = iid == IID_IUnknown || iid == IID_IMFAsyncCallback ? this : nullptr; if (*out) AddRef(); return *out ? S_OK : E_NOINTERFACE;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs); }
    STDMETHODIMP_(ULONG) Release() override { return InterlockedDecrement(&refs); }
    STDMETHODIMP GetParameters(DWORD *, DWORD *) override { return E_NOTIMPL; }
    STDMETHODIMP Invoke(IMFAsyncResult *) override { SetEvent(entered); Sleep(50); MFUnlockWorkQueue(queue); return S_OK; }
};

static DWORD WINAPI watchdog(void *) { Sleep(15000); puts("MFShutdown DID NOT RETURN"); TerminateProcess(GetCurrentProcess(), 4); return 0; }

static int shutdown_test(int count) {
    CloseHandle(CreateThread(nullptr, 0, watchdog, nullptr, 0, nullptr));
    for (int i = 0; i < count; i++) {
        UnlockCallback callback;
        TRY(MFStartup(MF_VERSION, 0)); TRY(MFAllocateWorkQueue(&callback.queue));
        TRY(MFPutWorkItem(i % 2 ? MFASYNC_CALLBACK_QUEUE_STANDARD : MFASYNC_CALLBACK_QUEUE_MULTITHREADED, &callback, nullptr));
        WaitForSingleObject(callback.entered, INFINITE);
        TRY(MFShutdown()); CloseHandle(callback.entered);
    }
    printf("%d shutdowns returned\n", count); return 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, nullptr, _IONBF, 0);
    int loops = 0;
    const bool again = argc > 3 && !strcmp(argv[1], "again");
    if (argc > 3 && (again || !strcmp(argv[1], "loop"))) { loops = atoi(argv[2]); argv += 2; argc -= 2; }
    if (argc > 3 && !strcmp(argv[1], "play")) {
        CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED); int rc = play(atoi(argv[2]), argc - 3, argv + 3); CoUninitialize(); return rc;
    }
    if (argc == 3 && !strcmp(argv[1], "shutdown")) return shutdown_test(atoi(argv[2]));
    if (argc == 3 && !strcmp(argv[1], "refuse")) {
        WCHAR path[MAX_PATH]; MultiByteToWideChar(CP_UTF8, 0, argv[2], -1, path, MAX_PATH);
        CoInitializeEx(nullptr, COINIT_MULTITHREADED); int rc = refuse(path); CoUninitialize(); return rc;
    }
    if (argc < 3) { puts("usage: media <api> <file> [<video reference> <audio reference>]"); return 1; }
    WCHAR path[MAX_PATH]; MultiByteToWideChar(CP_UTF8, 0, argv[2], -1, path, MAX_PATH);
    CoInitializeEx(nullptr, COINIT_MULTITHREADED); MFStartup(MF_VERSION, 0);
    if (again) {
        int bad = 0, frames = 0; quiet = true;
        for (int i = 0; i < loops; i++) {
            Result r; HRESULT hr = decode(argv[1], path, r);
            if (!i) frames = r.frames;
            if (FAILED(hr) || !r.frames || r.repeated || r.backwards || r.frames != frames) {
                if (bad++ < 3) printf("film %d: %08lx, %d frames after %d in the first, %d repeated, %d backwards\n", i, hr, r.frames, frames, r.repeated, r.backwards);
            }
        }
        printf("%d of %d films with frames too many or too few\n", bad, loops);
        MFShutdown(); CoUninitialize();
        return bad ? 3 : 0;
    }
    if (loops) {
        PROCESS_MEMORY_COUNTERS_EX first = {}, last = {}; DWORD h0 = 0, h1; quiet = true; limit = 6; int failed = 0;
        for (int i = 0; i < loops; i++) {
            Result r; if (FAILED(decode(argv[1], path, r))) failed++;
            // The first rounds load DLLs and fill caches.
            if (i == loops / 5) { GetProcessHandleCount(GetCurrentProcess(), &h0); GetProcessMemoryInfo(GetCurrentProcess(), (PROCESS_MEMORY_COUNTERS *)&first, sizeof(first)); }
        }
        GetProcessHandleCount(GetCurrentProcess(), &h1); GetProcessMemoryInfo(GetCurrentProcess(), (PROCESS_MEMORY_COUNTERS *)&last, sizeof(last));
        printf("%d of %d failed, handles %lu to %lu, resident %zu to %zu KB, private %zu to %zu KB\n", failed, loops, h0, h1,
            first.WorkingSetSize / 1024, last.WorkingSetSize / 1024, first.PrivateUsage / 1024, last.PrivateUsage / 1024);
        MFShutdown(); CoUninitialize();
        return failed ? 2 : h1 > h0 + 20 ? 3 : 0;
    }
    Result r;
    if (argc > 3 && *argv[3]) r.ref = fopen(argv[3], "rb");
    if (argc > 4) { std::vector<BYTE> a = read_file(argv[4]); r.ref_audio.assign((short *)a.data(), (short *)(a.data() + a.size() / 2 * 2)); }
    double cpu = cpu_ms(); ULONGLONG start = GetTickCount64();
    HRESULT hr = decode(argv[1], path, r);
    bool ok = r.report(cpu_ms() - cpu, GetTickCount64() - start);
    printf("result %08lx\n", hr);
    MFShutdown(); CoUninitialize();
    return FAILED(hr) ? 2 : ok ? 0 : 3;
}
