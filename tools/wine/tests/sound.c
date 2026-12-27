/* Plays a very quiet tone the ways games do. The driver's own log (WINEDEBUG=trace+coreaudio) tells how loud it was at
 * the output; test.sh compares that with the line this program prints for each stream:
 *   <name>: expect <peak> */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <audiopolicy.h>
#include <spatialaudioclient.h>
#include <mmsystem.h>
#include <math.h>
#include <stdio.h>

#define LEVEL 0.004f
#define CHECK(hr) do { HRESULT h_ = (hr); if (FAILED(h_)) { printf("%s: %s failed, %08lx\n", name, #hr, h_); return 1; } } while (0)

DEFINE_GUID(subtype_float, 3, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71);
DEFINE_GUID(subtype_pcm, 1, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71);

static IMMDevice *device;

static float tone(unsigned frame, unsigned rate) { return LEVEL * sinf(6.2831853f * 440.0f * frame / rate); }

struct volumes { float master, channel; BOOL mute; };

/* like Wwise: shared, woken by an event, four buffers of 1024 frames, first filled before the start */
static int stream(const char *name, unsigned channels, DWORD mask, unsigned bits, unsigned rate, BOOL silent, const struct volumes *v)
{
    WAVEFORMATEXTENSIBLE f = {{WAVE_FORMAT_EXTENSIBLE}};
    HANDLE event = CreateEventW(NULL, FALSE, FALSE, NULL);
    IAudioClient *client;
    IAudioRenderClient *render;
    ISimpleAudioVolume *volume;
    IAudioStreamVolume *streams;
    unsigned written = 0, c, i;
    UINT32 size, padding;
    float gain = v ? (v->mute ? 0 : v->master * v->channel) : 1;

    f.Format.nChannels = channels;
    f.Format.nSamplesPerSec = rate;
    f.Format.wBitsPerSample = f.Samples.wValidBitsPerSample = bits;
    f.Format.nBlockAlign = channels * bits / 8;
    f.Format.nAvgBytesPerSec = f.Format.nBlockAlign * rate;
    f.Format.cbSize = 22;
    f.dwChannelMask = mask;
    f.SubFormat = bits == 32 ? subtype_float : subtype_pcm;

    CHECK(IMMDevice_Activate(device, &IID_IAudioClient, CLSCTX_ALL, NULL, (void **)&client));
    CHECK(IAudioClient_Initialize(client, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK |
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 10000000ull * 4096 / rate, 0, &f.Format, NULL));
    CHECK(IAudioClient_SetEventHandle(client, event));
    CHECK(IAudioClient_GetBufferSize(client, &size));
    CHECK(IAudioClient_GetService(client, &IID_IAudioRenderClient, (void **)&render));
    CHECK(IAudioClient_GetService(client, &IID_ISimpleAudioVolume, (void **)&volume));
    CHECK(IAudioClient_GetService(client, &IID_IAudioStreamVolume, (void **)&streams));
    CHECK(ISimpleAudioVolume_SetMasterVolume(volume, v ? v->master : 1.0f, NULL));
    CHECK(ISimpleAudioVolume_SetMute(volume, v && v->mute, NULL));
    for (c = 0; c < channels; c++) CHECK(IAudioStreamVolume_SetChannelVolume(streams, c, v ? v->channel : 1.0f));

    printf("%s: expect %.6f\n", name, silent ? 0 : LEVEL * gain);
    fflush(stdout);
    for (;;)
    {
        CHECK(IAudioClient_GetCurrentPadding(client, &padding));
        while (size - padding >= 1024 && written < rate * 5 / 2)
        {
            BYTE *data;
            CHECK(IAudioRenderClient_GetBuffer(render, 1024, &data));
            for (i = 0; i < 1024 * channels; i++)
            {
                float s = tone(written + i / channels, rate);
                if (bits == 32) ((float *)data)[i] = s;
                else ((short *)data)[i] = s * 32767;
            }
            CHECK(IAudioRenderClient_ReleaseBuffer(render, 1024, silent ? AUDCLNT_BUFFERFLAGS_SILENT : 0));
            if ((written += 1024) == 4096 || (written == 3072 && size < 4096)) CHECK(IAudioClient_Start(client));
            padding += 1024;
        }
        if (written >= rate * 5 / 2) break;
        if (WaitForSingleObject(event, 2000)) { printf("%s: the event never came\n", name); return 1; }
    }
    CHECK(IAudioClient_Stop(client));
    ISimpleAudioVolume_SetMute(volume, FALSE, NULL);
    ISimpleAudioVolume_SetMasterVolume(volume, 1.0f, NULL);
    IAudioStreamVolume_Release(streams);
    ISimpleAudioVolume_Release(volume);
    IAudioRenderClient_Release(render);
    IAudioClient_Release(client);
    CloseHandle(event);
    return 0;
}

static int spatial(void)
{
    static const char name[] = "spatial";
    SpatialAudioObjectRenderStreamActivationParams params = {0};
    ISpatialAudioObjectRenderStream *out;
    ISpatialAudioClient *client;
    ISpatialAudioObject *left, *right;
    IAudioFormatEnumerator *formats;
    WAVEFORMATEX *format;
    PROPVARIANT arg;
    unsigned written = 0, i;

    CHECK(IMMDevice_Activate(device, &IID_ISpatialAudioClient, CLSCTX_ALL, NULL, (void **)&client));
    CHECK(ISpatialAudioClient_GetSupportedAudioObjectFormatEnumerator(client, &formats));
    CHECK(IAudioFormatEnumerator_GetFormat(formats, 0, &format));
    CHECK(ISpatialAudioClient_IsAudioObjectFormatSupported(client, format));
    params.ObjectFormat = format;
    params.StaticObjectTypeMask = AudioObjectType_FrontLeft | AudioObjectType_FrontRight;
    params.Category = AudioCategory_GameEffects;
    params.EventHandle = CreateEventW(NULL, FALSE, FALSE, NULL);
    PropVariantInit(&arg);
    arg.vt = VT_BLOB;
    arg.blob.cbSize = sizeof(params);
    arg.blob.pBlobData = (BYTE *)&params;
    CHECK(ISpatialAudioClient_ActivateSpatialAudioStream(client, &arg, &IID_ISpatialAudioObjectRenderStream, (void **)&out));
    CHECK(ISpatialAudioObjectRenderStream_ActivateSpatialAudioObject(out, AudioObjectType_FrontLeft, &left));
    CHECK(ISpatialAudioObjectRenderStream_ActivateSpatialAudioObject(out, AudioObjectType_FrontRight, &right));
    printf("%s: expect %.6f\n", name, LEVEL);
    fflush(stdout);
    CHECK(ISpatialAudioObjectRenderStream_Start(out));
    while (written < format->nSamplesPerSec * 5 / 2)
    {
        UINT32 dynamic, frames, bytes;
        BYTE *a, *b;
        if (WaitForSingleObject(params.EventHandle, 2000)) { printf("%s: the event never came\n", name); return 1; }
        CHECK(ISpatialAudioObjectRenderStream_BeginUpdatingAudioObjects(out, &dynamic, &frames));
        CHECK(ISpatialAudioObject_GetBuffer(left, &a, &bytes));
        CHECK(ISpatialAudioObject_GetBuffer(right, &b, &bytes));
        for (i = 0; i < frames; i++) ((float *)a)[i] = ((float *)b)[i] = tone(written + i, format->nSamplesPerSec);
        written += frames;
        CHECK(ISpatialAudioObjectRenderStream_EndUpdatingAudioObjects(out));
    }
    CHECK(ISpatialAudioObjectRenderStream_Stop(out));
    ISpatialAudioObject_Release(left);
    ISpatialAudioObject_Release(right);
    ISpatialAudioObjectRenderStream_Release(out);
    IAudioFormatEnumerator_Release(formats);
    ISpatialAudioClient_Release(client);
    return 0;
}

static int wave(void)
{
    static short data[48000 * 5 / 2 * 2];
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 2, 48000, 48000 * 4, 4, 16, 0};
    HANDLE event = CreateEventW(NULL, FALSE, FALSE, NULL);
    WAVEHDR header = {(char *)data, sizeof(data)};
    HWAVEOUT out;
    unsigned i;

    for (i = 0; i < 48000 * 5; i++) data[i] = tone(i / 2, 48000) * 32767;
    if (waveOutOpen(&out, WAVE_MAPPER, &f, (DWORD_PTR)event, 0, CALLBACK_EVENT)) { puts("wave: cannot open"); return 1; }
    printf("wave: expect %.6f\n", LEVEL);
    fflush(stdout);
    waveOutPrepareHeader(out, &header, sizeof(header));
    waveOutWrite(out, &header, sizeof(header));
    while (!(header.dwFlags & WHDR_DONE)) if (WaitForSingleObject(event, 5000)) { puts("wave: never done"); return 1; }
    waveOutUnprepareHeader(out, &header, sizeof(header));
    waveOutClose(out);
    return 0;
}

int main(void)
{
    static const struct volumes half = {0.5f, 1.0f, FALSE}, quarter = {0.5f, 0.5f, FALSE}, mute = {1.0f, 1.0f, TRUE};
    IMMDeviceEnumerator *enumerator;
    const char *name = "device";
    WAVEFORMATEX *mix;
    IAudioClient *client;
    int bad = 0;

    CoInitializeEx(NULL, COINIT_MULTITHREADED);
    CHECK(CoCreateInstance(&CLSID_MMDeviceEnumerator, NULL, CLSCTX_ALL, &IID_IMMDeviceEnumerator, (void **)&enumerator));
    if (IMMDeviceEnumerator_GetDefaultAudioEndpoint(enumerator, eRender, eConsole, &device)) { puts("no sound device"); return 77; }
    CHECK(IMMDevice_Activate(device, &IID_IAudioClient, CLSCTX_ALL, NULL, (void **)&client));
    CHECK(IAudioClient_GetMixFormat(client, &mix));
    printf("mix format: %u channels, %lu Hz\n", mix->nChannels, mix->nSamplesPerSec);
    IAudioClient_Release(client);

    bad |= stream("stereo", 2, 0x3, 32, 48000, FALSE, NULL);
    bad |= stream("stereo16", 2, 0x3, 16, 44100, FALSE, NULL);
    bad |= stream("mono", 1, 0x4, 32, 48000, FALSE, NULL);
    bad |= stream("5.1", 6, 0x3f, 32, 48000, FALSE, NULL);
    bad |= stream("5.1side", 6, 0x60f, 32, 48000, FALSE, NULL);
    bad |= stream("7.1", 8, 0x63f, 32, 48000, FALSE, NULL);
    bad |= stream("half", 2, 0x3, 32, 48000, FALSE, &half);
    bad |= stream("half16", 2, 0x3, 16, 48000, FALSE, &half);
    bad |= stream("quarter", 2, 0x3, 32, 48000, FALSE, &quarter);
    bad |= stream("half5.1", 6, 0x3f, 32, 48000, FALSE, &half);
    bad |= stream("muted", 2, 0x3, 32, 48000, FALSE, &mute);
    bad |= stream("silent", 2, 0x3, 32, 48000, TRUE, NULL);
    bad |= spatial();
    bad |= wave();
    return bad;
}
