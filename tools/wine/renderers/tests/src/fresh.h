// Shaders that no cache has seen: the same with another number in them, signed again.
#pragma once
#include "scene.h"

// The checksum of a DXBC container: MD5, but for how the end is padded.
static void md5_block(UINT s[4], const UINT m[16])
{
    static const int turns[16] = {7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21};
    static UINT k[64];
    if (!k[0])
        for (int i = 0; i < 64; ++i)
        {
            // floor(2^32 * |sin(i + 1)|), by the series, for want of a libm to trust.
            double x = i + 1, two_pi = 6.283185307179586476925286766559;
            x -= two_pi * (int)(x / two_pi);
            double term = x, sum = x;
            for (int n = 1; n < 24; ++n)
                term *= -x * x / ((2 * n) * (2 * n + 1)), sum += term;
            k[i] = (UINT)(unsigned long long)((sum < 0 ? -sum : sum) * 4294967296.0);
        }
    UINT a = s[0], b = s[1], c = s[2], d = s[3];
    for (int i = 0; i < 64; ++i)
    {
        UINT f, w;
        switch (i / 16)
        {
            case 0: f = (b & c) | (~b & d), w = i; break;
            case 1: f = (d & b) | (~d & c), w = (5 * i + 1) % 16; break;
            case 2: f = b ^ c ^ d, w = (3 * i + 5) % 16; break;
            default: f = c ^ (b | ~d), w = 7 * i % 16; break;
        }
        f += a + k[i] + m[w];
        a = d, d = c, c = b;
        int t = turns[i / 16 * 4 + i % 4];
        b += f << t | f >> (32 - t);
    }
    s[0] += a, s[1] += b, s[2] += c, s[3] += d;
}

static void sign(BYTE *container, size_t size)
{
    UINT s[4] = {0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476}, block[16];
    const BYTE *p = container + 20;
    UINT length = (UINT)size - 20, bits = length * 8, left = length % 64;
    for (UINT i = 0; i + 64 <= length; i += 64)
        memcpy(block, p + i, 64), md5_block(s, block);
    BYTE last[64] = {};
    p += length - left;
    if (left >= 56)
    {
        memcpy(last, p, left);
        last[left] = 0x80;
        memcpy(block, last, 64), md5_block(s, block);
        memset(last, 0, 64);
        memcpy(last, &bits, 4);
    }
    else
    {
        memcpy(last, &bits, 4);
        memcpy(last + 4, p, left);
        last[4 + left] = 0x80;
    }
    bits = bits >> 2 | 1;
    memcpy(last + 60, &bits, 4);
    memcpy(block, last, 64), md5_block(s, block);
    memcpy(container + 4, s, 16);
}

// A copy of a shader with another number in place of its mark.
static BYTE *variant(const code &from, float number)
{
    alignas(8) static BYTE copy[32768];
    const float mark = 1234.5678f;
    int found = 0;
    memcpy(copy, from.data, from.size);
    for (size_t i = 0; i + 4 <= from.size; i += 4)
        if (!memcmp(copy + i, &mark, 4))
            memcpy(copy + i, &number, 4), ++found;
    if (!memcmp(copy, "DXBC", 4))
        sign(copy, from.size);
    return found ? copy : nullptr;
}
