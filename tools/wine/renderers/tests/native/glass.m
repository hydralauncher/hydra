// What a renderer handed to macOS, seen from inside the test's own process.
//
// It is the Unix half of a Wine builtin, hydraglass.dll (native/glass.c), which the
// present-* programs load when run.py asks them to: a signed Wine ignores
// DYLD_INSERT_LIBRARIES. It stands between the renderer and Core Animation at the two places every
// Metal presentation passes, whatever the renderer: -[CAMetalLayer nextDrawable]
// and the drawable itself. For each drawable that is presented it writes a line
// to the file RENDERERS_GLASS names:
//
//   frame <n> shown=<s> asked=<s> waited=<s> size=<w>x<h> format=<n> sync=<0|1> layer=<w>x<h> window=<0|1> space=<name> colors=<rgb>,..
//
//   shown   when the frame reached the display, on Core Animation's clock; 0 if it never did
//   asked   when the renderer got the drawable
//   waited  how long nextDrawable took for it
//   window  1 if the layer is in a window that is on screen
//   space   the layer's colour space
//   colors  the middle of the four quarters (top left, top right, bottom left,
//           bottom right) and of the whole picture, only with RENDERERS_GLASS_COLORS=1,
//           which holds framebufferOnly off. One frame is read at a time, after it
//           was presented; the frames that come meanwhile say "-", so that reading
//           keeps no more than one drawable from the renderer. Linear light is
//           encoded as sRGB, so that the numbers compare with the program's.
//
// With RENDERERS_GLASS_PICTURES=<file> it also keeps every eighth frame, or as many as
// RENDERERS_GLASS_EVERY says: number, width and height as 32-bit numbers, the time asked as
// a double, then red, green and blue of every other pixel of every other line. tests/pictures.py
// compares two such files.
//
// Reading one's own drawables needs no screen recording permission.
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#include <math.h>
#include <stdatomic.h>
#include <stdio.h>

static FILE *out, *pictures;
static int every = 8;
static bool read_colors;
static atomic_int frames;
static atomic_flag reading = ATOMIC_FLAG_INIT;
static dispatch_queue_t reader;
static id (*next_drawable)(id, SEL);
static void (*set_framebuffer_only)(id, SEL, BOOL);

static float half_float(uint16_t h) {
  int e = (h >> 10) & 31, m = h & 1023;
  float v = e ? ldexpf(1024 + m, e - 25) : ldexpf(m, -24);
  return h & 0x8000 ? -v : v;
}

static int byte(float v) { return v <= 0 ? 0 : v >= 1 ? 255 : (int)(v * 255 + 0.5f); }

// A layer in a linear colour space holds light, not the usual encoded values.
static float encode(float v, bool linear) {
  return !linear ? v : v <= 0.0031308f ? v * 12.92f : 1.055f * powf(v, 1 / 2.4f) - 0.055f;
}

static bool decode(MTLPixelFormat format, const uint8_t *p, bool linear, int rgb[3]) {
  uint32_t v;
  memcpy(&v, p, 4);
  switch (format) {
    case MTLPixelFormatBGRA8Unorm: case MTLPixelFormatBGRA8Unorm_sRGB:
      rgb[0] = p[2], rgb[1] = p[1], rgb[2] = p[0]; return true;
    case MTLPixelFormatRGBA8Unorm: case MTLPixelFormatRGBA8Unorm_sRGB:
      rgb[0] = p[0], rgb[1] = p[1], rgb[2] = p[2]; return true;
    case MTLPixelFormatRGB10A2Unorm:
      for (int i = 0; i < 3; i++) rgb[i] = byte((v >> (10 * i) & 1023) / 1023.0f); return true;
    case MTLPixelFormatBGR10A2Unorm:
      for (int i = 0; i < 3; i++) rgb[2 - i] = byte((v >> (10 * i) & 1023) / 1023.0f); return true;
    case MTLPixelFormatRGBA16Float:
      for (int i = 0; i < 3; i++) rgb[i] = byte(encode(half_float(((const uint16_t *)p)[i]), linear)); return true;
    default: return false;
  }
}

static void colors_of(id<MTLTexture> texture, bool linear, char *text, size_t room) {
  static id<MTLCommandQueue> queue;
  if (!queue) queue = [texture.device newCommandQueue];
  NSUInteger w = texture.width, h = texture.height;
  const NSUInteger points[5][2] = {{w / 4, h / 4}, {w * 3 / 4, h / 4}, {w / 4, h * 3 / 4}, {w * 3 / 4, h * 3 / 4}, {w / 2, h / 2}};
  id<MTLBuffer> buffer = [texture.device newBufferWithLength:5 * 256 options:MTLResourceStorageModeShared];
  id<MTLCommandBuffer> commands = [queue commandBuffer];
  id<MTLBlitCommandEncoder> blit = [commands blitCommandEncoder];
  for (int i = 0; i < 5; i++)
    [blit copyFromTexture:texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(points[i][0], points[i][1], 0) sourceSize:MTLSizeMake(1, 1, 1)
                 toBuffer:buffer destinationOffset:i * 256 destinationBytesPerRow:256 destinationBytesPerImage:256];
  [blit endEncoding];
  [commands commit];
  [commands waitUntilCompleted];
  size_t used = 0;
  for (int i = 0; i < 5; i++) {
    int rgb[3];
    const uint8_t *p = (const uint8_t *)buffer.contents + i * 256;
    if (commands.status == MTLCommandBufferStatusCompleted && decode(texture.pixelFormat, p, linear, rgb))
      used += snprintf(text + used, room - used, "%s%02x%02x%02x", i ? "," : "", rgb[0], rgb[1], rgb[2]);
    else
      used += snprintf(text + used, room - used, "%s?", i ? "," : "");
  }
}

static void keep_picture(id<MTLTexture> texture, bool linear, uint32_t number, double asked) {
  static id<MTLCommandQueue> queue;
  if (!queue) queue = [texture.device newCommandQueue];
  uint32_t w = (uint32_t)texture.width, h = (uint32_t)texture.height, head[3] = {number, w / 2, h / 2};
  size_t bytes = texture.pixelFormat == MTLPixelFormatRGBA16Float ? 8 : 4, pitch = (w * bytes + 255) & ~255ul;
  id<MTLBuffer> buffer = [texture.device newBufferWithLength:pitch * h options:MTLResourceStorageModeShared];
  id<MTLCommandBuffer> commands = [queue commandBuffer];
  id<MTLBlitCommandEncoder> blit = [commands blitCommandEncoder];
  [blit copyFromTexture:texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(w, h, 1)
               toBuffer:buffer destinationOffset:0 destinationBytesPerRow:pitch destinationBytesPerImage:pitch * h];
  [blit endEncoding];
  [commands commit];
  [commands waitUntilCompleted];
  if (commands.status != MTLCommandBufferStatusCompleted) return;
  NSMutableData *data = [NSMutableData dataWithBytes:head length:sizeof head];
  [data appendBytes:&asked length:sizeof asked];
  for (uint32_t y = 0; y < h / 2; y++)
    for (uint32_t x = 0; x < w / 2; x++) {
      int rgb[3] = {0, 0, 0};
      decode(texture.pixelFormat, (const uint8_t *)buffer.contents + 2 * y * pitch + 2 * x * bytes, linear, rgb);
      [data appendBytes:(uint8_t[]){rgb[0], rgb[1], rgb[2]} length:3];
    }
  fwrite(data.bytes, 1, data.length, pictures);
  fflush(pictures);
}

// Only reads, but off the main thread, which AppKit does not promise to allow.
static bool on_screen(CALayer *layer) {
  for (; layer && !layer.hidden; layer = layer.superlayer)
    if ([(id)layer.delegate isKindOfClass:NSView.class]) return ((NSView *)layer.delegate).window.visible;
  return false;
}

static id seen_next_drawable(CAMetalLayer *self, SEL selector) {
  if (read_colors && self.framebufferOnly) set_framebuffer_only(self, @selector(setFramebufferOnly:), NO);
  double called = CACurrentMediaTime();
  id<CAMetalDrawable> drawable = next_drawable(self, selector);
  if (!drawable) {
    fprintf(out, "none asked=%.6f waited=%.6f\n", CACurrentMediaTime(), CACurrentMediaTime() - called);
    return nil;
  }
  double asked = CACurrentMediaTime(), waited = asked - called;
  CGSize bounds = self.bounds.size;
  CGColorSpaceRef space = self.colorspace;
  NSString *space_name = space ? CFBridgingRelease(CGColorSpaceCopyName(space)) : nil;
  bool linear = [space_name containsString:@"Linear"];
  bool sync = self.displaySyncEnabled, window = on_screen(self);
  int number = atomic_fetch_add(&frames, 1);
  [drawable addPresentedHandler:^(id<MTLDrawable> done) {
    double shown = done.presentedTime;
    id<MTLTexture> texture = ((id<CAMetalDrawable>)done).texture;
    char line[320];
    snprintf(line, sizeof line, "frame %d shown=%.6f asked=%.6f waited=%.6f size=%lux%lu format=%lu sync=%d layer=%.0fx%.0f window=%d space=%s colors=", number, shown, asked, waited,
             (unsigned long)texture.width, (unsigned long)texture.height, (unsigned long)texture.pixelFormat, sync, bounds.width, bounds.height, window, space_name ? space_name.UTF8String : "none");
    if (!read_colors || atomic_flag_test_and_set(&reading)) {
      fprintf(out, "%s-\n", line);
      return;
    }
    NSString *start = @(line);
    dispatch_async(reader, ^{
      char colors[64];
      colors_of(texture, linear, colors, sizeof colors);
      static int due;
      if (pictures && number >= due) due = number + every, keep_picture(texture, linear, number, asked);
      fprintf(out, "%s%s\n", start.UTF8String, colors);
      atomic_flag_clear(&reading);
      (void)done; // keeps the drawable, and so its texture, from being used again until here
    });
  }];
  return drawable;
}

static void seen_set_framebuffer_only(id self, SEL selector, BOOL value) { set_framebuffer_only(self, selector, value && !read_colors); }

// What Wine looks for in a Unix library, for 64-bit and 32-bit programs. Loading is all there is to do.
__attribute__((visibility("default"))) const void *const __wine_unix_call_funcs[1], *const __wine_unix_call_wow64_funcs[1];

__attribute__((constructor)) static void begin(void) {
  const char *path = getenv("RENDERERS_GLASS"), *colors = getenv("RENDERERS_GLASS_COLORS");
  if (!path || !(out = fopen(path, "a"))) return;
  setlinebuf(out);
  read_colors = colors && *colors == '1';
  const char *file = getenv("RENDERERS_GLASS_PICTURES"), *step = getenv("RENDERERS_GLASS_EVERY");
  if (file) pictures = fopen(file, "wb");
  if (step && atoi(step) > 0) every = atoi(step);
  reader = dispatch_queue_create("renderers.glass", DISPATCH_QUEUE_SERIAL);
  Method next = class_getInstanceMethod(CAMetalLayer.class, @selector(nextDrawable));
  next_drawable = (void *)method_setImplementation(next, (IMP)seen_next_drawable);
  Method only = class_getInstanceMethod(CAMetalLayer.class, @selector(setFramebufferOnly:));
  set_framebuffer_only = (void *)method_setImplementation(only, (IMP)seen_set_framebuffer_only);
}
