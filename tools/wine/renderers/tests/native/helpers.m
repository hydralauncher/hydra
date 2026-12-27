// Do the helper pixels at the edge of a triangle take part in quad_broadcast?
//
//   helpers
//
// KosmicKrisp's shaders read one word of device memory at the top and take the value of the first
// pixel of the quad, so that all four agree on it. Where a triangle covers only a part of the quad,
// that first pixel may be a helper, which writes nothing. This draws thousands of thin triangles and
// lets every covered pixel say what it got from each of the four: which pixel that was, and the word
// that it read itself. Also with a pixel that the shader has discarded, after the read as in the
// driver, and for each sample of a multisampled target. Counts the quads whose first pixel was a
// helper: without any, the test proves nothing. Uses only Metal, opens no window, and ends with 0 if
// all is well.
#import <Metal/Metal.h>
#include <stdio.h>
#include <stdlib.h>

enum { SIDE = 512, TRIANGLES = 6000, WORD = 0x5a17 };

static NSString *const text = @
  "#include <metal_stdlib>\n"
  "using namespace metal;\n"
  "struct V { float4 at [[position]]; uint id [[flat]]; };\n"
  "vertex V vs(uint i [[vertex_id]], device const float2 *p [[buffer(0)]]) { return {float4(p[i], 0.5, 1), i / 3}; }\n"
  "struct F { uint4 who [[color(0)]]; uint4 words [[color(1)]]; uint4 self [[color(2)]]; };\n"
  // Bits 0 and 1: which pixel of its quad; the triangle and the quad above, to see that nobody else answered
  "static uint name(float4 at, uint id) { const uint2 p = uint2(at.xy); return (p.x & 1) | (p.y & 1) << 1 | (p.x >> 1) << 2 | (p.y >> 1) << 10 | (id & 0x1fff) << 18; }\n"
  "static F body(float4 at, uint id, device const uint *word) {\n"
  "  const uint mine = *word, n = name(at, id);\n"
  "  F f;\n"
  "  f.words = uint4(quad_broadcast(mine, 0), quad_broadcast(mine, 1), quad_broadcast(mine, 2), quad_broadcast(mine, 3));\n"
  "  f.who = uint4(quad_broadcast(n, 0), quad_broadcast(n, 1), quad_broadcast(n, 2), quad_broadcast(n, 3));\n"
  "  f.self = uint4(n, 1, uint(simd_is_helper_thread()), 0);\n"
  "  return f;\n"
  "}\n"
  "fragment F plain(V in [[stage_in]], device const uint *word [[buffer(0)]]) { return body(in.at, in.id, word); }\n"
  "fragment F discards(V in [[stage_in]], device const uint *word [[buffer(0)]]) {\n"
  "  const F f = body(in.at, in.id, word);\n"
  "  if (((uint(in.at.x) ^ uint(in.at.y)) & 1) == 0) discard_fragment();\n"
  "  return f;\n"
  "}\n"
  "fragment F samples(V in [[stage_in]], uint s [[sample_id]], device const uint *word [[buffer(0)]]) {\n"
  "  F f = body(in.at, in.id, word); f.self.w = s; return f;\n"
  "}\n"
  // One sample of a multisampled target as a plain picture, to read it back
  "fragment F one(V in [[stage_in]], constant uint &s [[buffer(0)]], texture2d_ms<uint> a [[texture(0)]], texture2d_ms<uint> b [[texture(1)]], texture2d_ms<uint> c [[texture(2)]]) {\n"
  "  const uint2 p = uint2(in.at.xy); return {a.read(p, s), b.read(p, s), c.read(p, s)};\n"
  "}\n";

static id<MTLDevice> device;
static id<MTLLibrary> library;

static id<MTLRenderPipelineState> pipeline(NSString *fragment, NSUInteger samples) {
  MTLRenderPipelineDescriptor *d = [MTLRenderPipelineDescriptor new];
  d.vertexFunction = [library newFunctionWithName:@"vs"];
  d.fragmentFunction = [library newFunctionWithName:fragment];
  d.rasterSampleCount = samples;
  for (int i = 0; i < 3; i++) d.colorAttachments[i].pixelFormat = MTLPixelFormatRGBA32Uint;
  NSError *error = nil;
  id<MTLRenderPipelineState> made = [device newRenderPipelineStateWithDescriptor:d error:&error];
  if (!made) fprintf(stderr, "%s\n", error.localizedDescription.UTF8String), exit(2);
  return made;
}

static void targets(__strong id<MTLTexture> *made, NSUInteger samples) {
  MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA32Uint width:SIDE height:SIDE mipmapped:NO];
  d.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
  d.storageMode = MTLStorageModePrivate;
  if (samples > 1) d.textureType = MTLTextureType2DMultisample, d.sampleCount = samples;
  for (int i = 0; i < 3; i++) made[i] = [device newTextureWithDescriptor:d];
}

static id<MTLRenderCommandEncoder> pass(id<MTLCommandBuffer> c, __strong id<MTLTexture> *into) {
  MTLRenderPassDescriptor *d = [MTLRenderPassDescriptor new];
  for (int i = 0; i < 3; i++) {
    d.colorAttachments[i].texture = into[i];
    d.colorAttachments[i].loadAction = MTLLoadActionClear;
    d.colorAttachments[i].storeAction = MTLStoreActionStore;
  }
  return [c renderCommandEncoderWithDescriptor:d];
}

int main(void) { @autoreleasepool {
  device = MTLCreateSystemDefaultDevice();
  NSError *error = nil;
  library = [device newLibraryWithSource:text options:nil error:&error];
  if (!library) return fprintf(stderr, "%s\n", error.localizedDescription.UTF8String), 2;
  id<MTLCommandQueue> queue = [device newCommandQueue];
  id<MTLBuffer> points = [device newBufferWithLength:TRIANGLES * 3 * 8 options:0], word = [device newBufferWithLength:256 options:0];
  float *p = points.contents;
  srand48(11);
  for (int i = 0; i < TRIANGLES; i++) {
    const float x = (float)drand48() * 2 - 1, y = (float)drand48() * 2 - 1, reach = i % 2 ? 0.02f : 0.2f;
    for (int k = 0; k < 3; k++) *p++ = x + reach * ((float)drand48() - 0.5f), *p++ = y + (i % 3 ? 0.01f : 0.1f) * ((float)drand48() - 0.5f);
  }
  *(uint32_t *)word.contents = WORD;
  id<MTLTexture> single[3], many[3];
  targets(single, 1), targets(many, 4);
  id<MTLBuffer> back[3];
  for (int i = 0; i < 3; i++) back[i] = [device newBufferWithLength:SIDE * SIDE * 16 options:0];
  id<MTLRenderPipelineState> one = pipeline(@"one", 1);
  const float whole[6] = {-1, -1, 3, -1, -1, 3};
  int failed = 0;
  const struct { NSString *name; NSUInteger samples; } modes[] = {{@"plain", 1}, {@"discards", 1}, {@"samples", 4}};
  for (int m = 0; m < 3; m++) {
    id<MTLRenderPipelineState> state = pipeline(modes[m].name, modes[m].samples);
    uint64_t seen = 0, first_helper = 0, any_helper = 0, wrong_who = 0, wrong_word = 0;
    for (uint32_t s = 0; s < modes[m].samples; s++) {
      id<MTLCommandBuffer> c = [queue commandBuffer];
      id<MTLRenderCommandEncoder> e = pass(c, modes[m].samples > 1 ? many : single);
      [e setRenderPipelineState:state];
      [e setVertexBuffer:points offset:0 atIndex:0];
      [e setFragmentBuffer:word offset:0 atIndex:0];
      [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:TRIANGLES * 3];
      [e endEncoding];
      if (modes[m].samples > 1) {
        e = pass(c, single);
        [e setRenderPipelineState:one];
        [e setVertexBytes:whole length:sizeof whole atIndex:0];
        [e setFragmentBytes:&s length:4 atIndex:0];
        for (NSUInteger i = 0; i < 3; i++) [e setFragmentTexture:many[i] atIndex:i];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
      }
      id<MTLBlitCommandEncoder> b = [c blitCommandEncoder];
      for (int i = 0; i < 3; i++)
        [b copyFromTexture:single[i] sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(SIDE, SIDE, 1)
                  toBuffer:back[i] destinationOffset:0 destinationBytesPerRow:SIDE * 16 destinationBytesPerImage:0];
      [b endEncoding];
      [c commit], [c waitUntilCompleted];
      if (c.status != MTLCommandBufferStatusCompleted) return fprintf(stderr, "%s\n", c.error.description.UTF8String), 2;
      const uint32_t (*who)[4] = back[0].contents, (*words)[4] = back[1].contents, (*self)[4] = back[2].contents;
      for (int y = 0; y < SIDE; y++)
        for (int x = 0; x < SIDE; x++) {
          const int i = y * SIDE + x;
          if (!self[i][1]) continue;
          seen++;
          bool helper = false;
          for (uint32_t k = 0; k < 4; k++) {
            wrong_who += who[i][k] != ((self[i][0] & ~3u) | k);
            wrong_word += words[i][k] != WORD;
            // Not covered by the same triangle, or covered later by another one: only the first is certain,
            // and a pixel that nothing covers is one
            const int j = ((y & ~1) | (k >> 1)) * SIDE + ((x & ~1) | (k & 1));
            const bool empty = !self[j][1];
            helper |= empty;
            if (!k) first_helper += empty;
          }
          any_helper += helper;
        }
    }
    printf("%s: %llu pixels, %llu of them in a quad with a helper, %llu where the first pixel is one; %llu answers from the wrong pixel, %llu wrong words\n",
           modes[m].name.UTF8String, seen, any_helper, first_helper, wrong_who, wrong_word);
    if (wrong_who || wrong_word) failed = 1, printf("  WRONG\n");
    if (first_helper < 1000) failed = 1, printf("  WRONG: too few helpers to prove anything\n");
  }
  return failed;
} }
