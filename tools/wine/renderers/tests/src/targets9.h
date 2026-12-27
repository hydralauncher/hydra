// What selfread.cpp and aliased.cpp share: a Direct3D 9 device whose window never shows, full-screen
// rectangles, and a count of wrong pixels by where they lie in the GPU's 32-pixel tiles.
#pragma once
#include "common.h"
#include <d3d9.h>
#include "../shaders/targets9.h"

static const int width = 1920, height = 981; // the last row of tiles is cut, as on many screens
static IDirect3DDevice9 *dev;
static IDirect3DVertexShader9 *vs_quad, *vs_mesh;
static IDirect3DPixelShader9 *ps_noise, *ps_soften, *ps_copy, *ps_light, *ps_differ, *ps_three;
static IDirect3DVertexDeclaration9 *quad_layout, *mesh_layout;
static IDirect3DVertexBuffer9 *quad_vertices;

struct target { IDirect3DTexture9 *texture; IDirect3DSurface9 *surface; };

static target make_target(D3DFORMAT format, DWORD usage = D3DUSAGE_RENDERTARGET, int rows = height)
{
    target t = {};
    if (check_hr("CreateTexture", dev->CreateTexture(width, rows, 1, usage, format, D3DPOOL_DEFAULT, &t.texture, nullptr)))
        t.texture->GetSurfaceLevel(0, &t.surface);
    return t;
}

static bool open_device()
{
    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
    HWND window = CreateWindowA("static", "", WS_OVERLAPPEDWINDOW, 0, 0, width, height, nullptr, nullptr, nullptr, nullptr);
    D3DPRESENT_PARAMETERS pp = {.BackBufferWidth = width, .BackBufferHeight = height, .BackBufferFormat = D3DFMT_A8R8G8B8,
                                .SwapEffect = D3DSWAPEFFECT_DISCARD, .hDeviceWindow = window, .Windowed = TRUE};
    if (!check("Direct3DCreate9", d3d != nullptr) ||
        !check_hr("CreateDevice", d3d->CreateDevice(0, D3DDEVTYPE_HAL, window, D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev)))
        return false;
    HRESULT hr = S_OK;
    auto vertex = [&](const void *code, IDirect3DVertexShader9 **to) { if (SUCCEEDED(hr)) hr = dev->CreateVertexShader((const DWORD *)code, to); };
    auto pixel = [&](const void *code, IDirect3DPixelShader9 **to) { if (SUCCEEDED(hr)) hr = dev->CreatePixelShader((const DWORD *)code, to); };
    vertex(targets9_quad, &vs_quad), vertex(targets9_mesh, &vs_mesh);
    pixel(targets9_noise, &ps_noise), pixel(targets9_soften, &ps_soften), pixel(targets9_copy, &ps_copy);
    pixel(targets9_light, &ps_light), pixel(targets9_differ, &ps_differ), pixel(targets9_three, &ps_three);
    const D3DVERTEXELEMENT9 two[] = {{0, 0, D3DDECLTYPE_FLOAT2, 0, D3DDECLUSAGE_POSITION, 0}, D3DDECL_END()};
    const D3DVERTEXELEMENT9 four[] = {{0, 0, D3DDECLTYPE_FLOAT4, 0, D3DDECLUSAGE_POSITION, 0}, D3DDECL_END()};
    const float corners[8] = {0, 0, 1, 0, 0, 1, 1, 1};
    void *data;
    if (SUCCEEDED(hr)) hr = dev->CreateVertexDeclaration(two, &quad_layout);
    if (SUCCEEDED(hr)) hr = dev->CreateVertexDeclaration(four, &mesh_layout);
    if (SUCCEEDED(hr)) hr = dev->CreateVertexBuffer(sizeof(corners), 0, 0, D3DPOOL_DEFAULT, &quad_vertices, nullptr);
    if (SUCCEEDED(hr)) hr = quad_vertices->Lock(0, 0, &data, 0);
    if (SUCCEEDED(hr)) memcpy(data, corners, sizeof(corners)), hr = quad_vertices->Unlock();
    if (!check_hr("shaders and vertices", hr)) return false;
    dev->SetRenderState(D3DRS_CULLMODE, D3DCULL_NONE);
    for (DWORD s = 0; s < 2; ++s) {
        dev->SetSamplerState(s, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP);
        dev->SetSamplerState(s, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP);
    }
    return true;
}

// Draws over everything. The texture coordinate runs from 0 to (1, rows), moved by `shift` pixels.
static void draw_quad(IDirect3DPixelShader9 *ps, const float (&k)[4], float depth = .5f, float rows = 1, float shift = 0)
{
    const float c[8] = {-1.f / width, 1.f / height, depth, 0, 1, rows, shift / width, shift / height};
    dev->SetVertexShader(vs_quad);
    dev->SetVertexDeclaration(quad_layout);
    dev->SetStreamSource(0, quad_vertices, 0, 8);
    dev->SetVertexShaderConstantF(0, c, 2);
    dev->SetPixelShaderConstantF(0, k, 1);
    dev->SetPixelShader(ps);
    dev->DrawPrimitive(D3DPT_TRIANGLESTRIP, 0, 2);
}

struct wrong_pixels {
    long all = 0, rows[32] = {};
    void add(int y) { ++all, ++rows[y % 32]; }
    void check_none(const char *name) const
    {
        int most = 0;
        for (int i = 1; i < 32; ++i) if (rows[i] > rows[most]) most = i;
        check(name, !all, "%ld wrong pixels, %ld of them on row %d of 32", all, rows[most], most);
    }
};
