// D3D11: a film played as games do it. Media Foundation gets the game's device, decodes the
// clip of native/clip.m and hands out NV12 textures of that device; their numbers are looked at.
// Then twice more with textures that a second device opens, which is how the engine Unity does it.
// It asks for them at the reader on AMD's GPUs, and at the decoder on all others.
#include "common.h"
#include <d3d11_4.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <string>

#define STEP(name, call) do { HRESULT step = (call); if (!check(name, SUCCEEDED(step), "0x%08lx", (unsigned long)step)) return finish(1); } while (0)

static ID3D11Device *device, *other;
static ID3D11DeviceContext *context, *other_context;
static IMFDXGIDeviceManager *manager;

enum way { PLAIN, SHARED_BY_READER, SHARED_BY_DECODER };
static int play(way how);

int main(int argc, char **argv)
{
    start("movie-d3d11", argc, argv);
    if (!check_hr("device", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                                              nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context)))
        return finish(3);
    if (!check_hr("other_device", D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &other, nullptr, &other_context)))
        return finish(3);
    ID3D11Multithread *threads = nullptr;
    if (SUCCEEDED(context->QueryInterface(&threads)))
        threads->SetMultithreadProtected(TRUE);
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    STEP("startup", MFStartup(MF_VERSION));
    UINT token;
    STEP("manager", MFCreateDXGIDeviceManager(&token, &manager));
    STEP("manager_device", manager->ResetDevice(device, token));
    if (play(PLAIN) || play(SHARED_BY_READER) || play(SHARED_BY_DECODER))
        return 1;
    return finish(0);
}

static int play(way how)
{
    const bool share = how != PLAIN;
    IMFAttributes *attributes = nullptr;
    STEP("attributes", MFCreateAttributes(&attributes, 3));
    if (how == SHARED_BY_READER)
        attributes->SetUINT32(MF_SA_D3D11_SHARED_WITHOUT_MUTEX, TRUE);
    attributes->SetUnknown(MF_SOURCE_READER_D3D_MANAGER, manager);
    attributes->SetUINT32(MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, TRUE);
    // Beside the program
    wchar_t path[MAX_PATH];
    GetModuleFileNameW(nullptr, path, MAX_PATH);
    std::wstring clip(path);
    clip = clip.substr(0, clip.find_last_of(L'\\') + 1) + L"clip.mp4";
    IMFSourceReader *reader = nullptr;
    STEP("open", MFCreateSourceReaderFromURL(clip.c_str(), attributes, &reader));
    IMFMediaType *type = nullptr;
    GUID kept = {};
    if (how == PLAIN && SUCCEEDED(reader->GetNativeMediaType((DWORD)MF_SOURCE_READER_FIRST_VIDEO_STREAM, 0, &type)))
    {
        type->GetGUID(MF_MT_SUBTYPE, &kept);
        info("kept_as", "%.4s", (const char *)&kept.Data1);
        type->Release();
    }
    STEP("type", MFCreateMediaType(&type));
    type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    type->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
    STEP("type_set", reader->SetCurrentMediaType((DWORD)MF_SOURCE_READER_FIRST_VIDEO_STREAM, nullptr, type));
    if (how == SHARED_BY_DECODER)
    {
        IMFTransform *decoder = nullptr;
        IMFAttributes *output = nullptr;
        STEP("decoder", reader->GetServiceForStream((DWORD)MF_SOURCE_READER_FIRST_VIDEO_STREAM, GUID_NULL, IID_PPV_ARGS(&decoder)));
        STEP("decoder_attributes", decoder->GetOutputStreamAttributes(0, &output));
        output->SetUINT32(MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT);
        output->SetUINT32(MF_SA_D3D11_BINDFLAGS, D3D11_BIND_DECODER | D3D11_BIND_SHADER_RESOURCE);
        output->SetUINT32(MF_SA_D3D11_SHARED_WITHOUT_MUTEX, TRUE);
        output->Release(), decoder->Release();
    }
    const char *const names[][4] = {{"shared_handle", "frames", "textures", "pictures"},
                                    {"shared_handle", "shared_frames", "shared_textures", "shared_pictures"},
                                    {"decoder_shared_handle", "decoder_shared_frames", "decoder_shared_textures", "decoder_shared_pictures"}};

    int frames = 0, textures = 0, wrong = 0;
    ID3D11Texture2D *staging = nullptr;
    for (int i = 0; i < 200; ++i)
    {
        DWORD flags = 0;
        IMFSample *sample = nullptr;
        HRESULT hr = reader->ReadSample((DWORD)MF_SOURCE_READER_FIRST_VIDEO_STREAM, 0, nullptr, &flags, nullptr, &sample);
        if (!check_hr("read", hr) || (flags & MF_SOURCE_READERF_ENDOFSTREAM))
            break;
        if (!sample)
            continue;
        IMFMediaBuffer *buffer = nullptr;
        IMFDXGIBuffer *shared = nullptr;
        ID3D11Texture2D *texture = nullptr;
        UINT slice = 0;
        sample->GetBufferByIndex(0, &buffer);
        const int n = frames++;
        if (buffer && SUCCEEDED(buffer->QueryInterface(&shared)) && SUCCEEDED(shared->GetResource(IID_PPV_ARGS(&texture))))
        {
            shared->GetSubresourceIndex(&slice);
            D3D11_TEXTURE2D_DESC desc;
            texture->GetDesc(&desc);
            if (!textures++)
            {
                info("texture", "format %u, %ux%u, %u pictures, bind flags %#x", desc.Format, desc.Width, desc.Height, desc.ArraySize, desc.BindFlags);
                desc.ArraySize = 1, desc.Usage = D3D11_USAGE_STAGING, desc.BindFlags = 0, desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ, desc.MiscFlags = 0;
                if (!check_hr("staging", (share ? other : device)->CreateTexture2D(&desc, nullptr, &staging)))
                    return finish(1);
            }
            ID3D11DeviceContext *reads = share ? other_context : context;
            if (share)
            {
                // What the first device does has to be over.
                const D3D11_QUERY_DESC over = {D3D11_QUERY_EVENT, 0};
                ID3D11Query *query = nullptr;
                BOOL done = FALSE;
                device->CreateQuery(&over, &query);
                context->End(query);
                while (context->GetData(query, &done, sizeof done, 0) == S_FALSE)
                    Sleep(0);
                query->Release();
                IDXGIResource *resource = nullptr;
                HANDLE handle = nullptr;
                texture->QueryInterface(&resource);
                HRESULT got = resource->GetSharedHandle(&handle);
                resource->Release();
                if (!check(names[how][0], SUCCEEDED(got) && handle, "0x%08lx, handle %p, flags %#x", (unsigned long)got, handle, desc.MiscFlags))
                    return finish(1);
                texture->Release(), texture = nullptr;
                if (!check_hr("shared_open", other->OpenSharedResource(handle, IID_PPV_ARGS(&texture))))
                    return finish(1);
            }
            reads->CopySubresourceRegion(staging, 0, 0, 0, 0, texture, slice, nullptr);
            D3D11_MAPPED_SUBRESOURCE map;
            if (!check_hr("map", reads->Map(staging, 0, D3D11_MAP_READ, 0, &map)))
                return finish(1);
            const BYTE *luma = (BYTE *)map.pData, *chroma = luma + map.RowPitch * desc.Height;
            const int got[6] = {luma[60 * map.RowPitch + 80], luma[180 * map.RowPitch + 240], chroma[30 * map.RowPitch + 80],
                                chroma[30 * map.RowPitch + 81], chroma[90 * map.RowPitch + 240], chroma[90 * map.RowPitch + 241]};
            const int want[6] = {81, 40 + 6 * n, 90, 240, 128, 128};
            bool bad = false;
            for (int k = 0; k < 6; ++k)
                bad |= abs(got[k] - want[k]) > 6; // the codec keeps no exact numbers
            if (bad && !wrong++)
                info("first_wrong", "frame %d: %d %d, %d %d, %d %d", n, got[0], got[1], got[2], got[3], got[4], got[5]);
            reads->Unmap(staging, 0);
        }
        if (texture) texture->Release();
        if (shared) shared->Release();
        if (buffer) buffer->Release();
        sample->Release();
    }
    if (staging) staging->Release();
    type->Release(), reader->Release(), attributes->Release();
    check(names[how][1], frames == 30, "%d of 30", frames);
    check(names[how][2], textures == frames && textures, "%d of %d frames came as textures", textures, frames);
    check(names[how][3], !wrong, "%d frames with other numbers", wrong);
    return 0;
}
