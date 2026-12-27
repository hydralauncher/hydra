/* The file frametap writes and hydralab/frames.py reads. */
#ifndef FRAMETAP_H
#define FRAMETAP_H
#include <stdint.h>

#define TAP_MAGIC 0x70615464u /* "dTap" */
#define TAP_FRAMES (1 << 18)
enum { TAP_DXGI = 1, TAP_D3D9, TAP_D3D8, TAP_OPENGL, TAP_VULKAN };

typedef struct {
  uint32_t magic;
  volatile long count; /* may pass TAP_FRAMES; later frames aren't kept */
  int64_t frequency;
  struct {
    int64_t time;
    uint32_t api, chain;
  } frames[TAP_FRAMES];
} tap_file;
#endif
