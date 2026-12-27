// Writes down how fast a game's pictures come, in the same way for every renderer and for
// Wine's own OpenGL. The format is in README.md, "Frame record".
//
// Wine's Mac driver loads this library if HYDRA_FRAME_LOG is set, before the first window.
// Without that variable nothing is loaded and nothing costs time. It stands where every picture
// passes: -[CAMetalLayer nextDrawable] for Metal, -[NSOpenGLContext flushBuffer] for OpenGL.
// What it learns there goes to a queue of its own, which counts and writes.
#import <AppKit/AppKit.h>
#import <IOKit/IOKitLib.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <stdatomic.h>
#include <sys/stat.h>
#include <time.h>

enum { LAYERS = 16, USUAL = 60, HITCHES = 20 };
static const long LIMIT = 20 << 20;
static const int edges[] = {4, 6, 8, 10, 12, 14, 16, 18, 20, 25, 33, 50, 100, 250, 1000};
enum { PLACES = sizeof edges / sizeof *edges + 1 };

struct frame {
  const void *surface; // never followed, only compared
  double shown;        // when it reached the display, 0 if it never did
  uint32_t width, height;
  uint64_t metal;      // what Metal has allocated, 0 for OpenGL
  bool sync, opengl;
};

struct surface {
  const void *surface;
  int frames, shown, hitches, kept, next, places[PLACES];
  double last, sum, most, usual[USUAL];
  struct frame latest;
};

// Used on the queue only.
static struct surface surfaces[LAYERS];
static FILE *out;
static long written;
static uint64_t second_began, gpu_before, all_frames, all_shown, all_hitches, all_places[PLACES];

static dispatch_queue_t queue;
static atomic_int missed; // times that macOS had no drawable to give
static char folder[PATH_MAX];
static id (*next_drawable)(id, SEL);
static void (*flush_buffer)(id, SEL);

static uint64_t wall_ms(void) { return clock_gettime_nsec_np(CLOCK_REALTIME) / 1000000; }

static void put(const char *line) {
  if (!out || written < 0) return;
  written += strlen(line);
  if (written > LIMIT) line = "{\"type\":\"full\"}\n", written = -1;
  fputs(line, out);
  fflush(out);
}

static const char *list(const uint64_t *values, char text[PLACES * 21 + 3]) {
  size_t used = 0;
  for (int i = 0; i < PLACES; i++) used += sprintf(text + used, "%c%llu", i ? ',' : '[', values[i]);
  strcpy(text + used, "]");
  return text;
}

// Which library talks to the graphics card here. The D3D library above it is the launcher's choice.
static const char *renderer(bool opengl) {
  static const char *const known[][2] = {{"/winemetal.so", "dxmt"}, {"/mtld3d.so", "mtld3d"}, {"/d9mtmetal.so", "d9mt"},
                                         {"/libvulkan_kosmickrisp.dylib", "kosmickrisp"}, {"/libMoltenVK.dylib", "moltenvk"}};
  if (opengl) return "opengl";
  for (size_t k = 0; k < sizeof known / sizeof *known; k++)
    for (uint32_t i = 0; i < _dyld_image_count(); i++) {
      const char *name = _dyld_get_image_name(i), *file = name ? strrchr(name, '/') : NULL;
      if (file && !strcmp(file, known[k][0])) return known[k][1];
    }
  return "unknown";
}

static bool begin_file(bool opengl) {
  static bool tried;
  if (tried) return out;
  tried = true;
  char path[PATH_MAX + 40], line[600], program[200] = "";
  snprintf(path, sizeof path, "%s/frames-%d.jsonl", folder, getpid());
  if (!(out = fopen(path, "a"))) return false;
  // The name of the file only, and only if JSON can take it as it is
  const char *name = getprogname();
  for (const char *c = name; c && *c; c++)
    if (*c == '/' || *c == '\\') name = c + 1;
  bool plain = name && *name;
  for (const char *c = name; c && *c; c++) plain &= (unsigned char)*c >= 32 && *c != '"';
  if (plain) snprintf(program, sizeof program, ",\"program\":\"%.150s\"", name);
  int used = snprintf(line, sizeof line, "{\"type\":\"start\",\"v\":1,\"t\":%llu,\"pid\":%d%s,\"renderer\":\"%s\",\"hist_ms\":", wall_ms(), getpid(), program, renderer(opengl));
  for (int i = 0; i < PLACES - 1; i++) used += snprintf(line + used, sizeof line - used, "%c%d", i ? ',' : '[', edges[i]);
  snprintf(line + used, sizeof line - used, "]}\n");
  put(line);
  return out;
}

// The time the GPU has worked for this process, in nanoseconds. Only the driver counts it, for
// each connection; the field for it in task_info stays 0 on Apple silicon.
static uint64_t gpu_time(void) {
  uint64_t sum = 0;
  char owner[32];
  io_iterator_t gpus, connections;
  io_object_t gpu, connection;
  snprintf(owner, sizeof owner, "pid %d,", getpid());
  if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &gpus)) return 0;
  while ((gpu = IOIteratorNext(gpus))) {
    if (!IORegistryEntryGetChildIterator(gpu, kIOServicePlane, &connections)) {
      while ((connection = IOIteratorNext(connections))) {
        NSString *creator = CFBridgingRelease(IORegistryEntryCreateCFProperty(connection, CFSTR("IOUserClientCreator"), NULL, 0));
        if ([creator isKindOfClass:NSString.class] && [creator hasPrefix:@(owner)]) {
          NSArray *usage = CFBridgingRelease(IORegistryEntryCreateCFProperty(connection, CFSTR("AppUsage"), NULL, 0));
          if ([usage isKindOfClass:NSArray.class])
            for (NSDictionary *queues in usage) sum += [queues[@"accumulatedGPUTime"] unsignedLongLongValue];
        }
        IOObjectRelease(connection);
      }
      IOObjectRelease(connections);
    }
    IOObjectRelease(gpu);
  }
  IOObjectRelease(gpus);
  return sum;
}

static uint64_t footprint(void) {
  task_vm_info_data_t info;
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  return task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) ? 0 : info.phys_footprint;
}

static int by_size(const void *a, const void *b) {
  double x = *(const double *)a, y = *(const double *)b;
  return (x > y) - (x < y);
}

static double usual(const struct surface *s) {
  double sorted[USUAL];
  memcpy(sorted, s->usual, s->kept * sizeof *sorted);
  qsort(sorted, s->kept, sizeof *sorted, by_size);
  return sorted[s->kept / 2];
}

static void write_second(uint64_t now) {
  int frames = 0;
  for (int i = 0; i < LAYERS; i++) frames += surfaces[i].frames;
  uint64_t gpu = gpu_time();
  char gpu_ms[32] = "null", times[80], line[900], text[PLACES * 21 + 3];
  if (gpu > gpu_before && frames) snprintf(gpu_ms, sizeof gpu_ms, "%.1f", (gpu - gpu_before) / 1e6 / frames);
  for (int i = 0; i < LAYERS; i++) {
    struct surface *s = &surfaces[i];
    if (!s->frames) continue;
    uint64_t places[PLACES];
    for (int k = 0; k < PLACES; k++) places[k] = s->places[k];
    strcpy(times, "\"ms\":null,\"ms_max\":null");
    if (s->sum > 0) snprintf(times, sizeof times, "\"ms\":%.1f,\"ms_max\":%.1f", s->sum / s->shown, s->most);
    snprintf(line, sizeof line,
             "{\"type\":\"second\",\"t\":%llu,\"layer\":%d,\"frames\":%d,\"shown\":%d,\"missed\":%d,%s,\"hist\":%s,\"gpu_ms\":%s,\"w\":%u,\"h\":%u,\"vsync\":%s,\"memory_mb\":%llu,\"metal_mb\":%llu,\"thermal\":%ld}\n",
             wall_ms(), i + 1, s->frames, s->shown, atomic_exchange(&missed, 0), times, list(places, text), gpu_ms, s->latest.width, s->latest.height, s->latest.sync ? "true" : "false",
             footprint() >> 20, s->latest.metal >> 20, (long)NSProcessInfo.processInfo.thermalState);
    put(line);
    s->frames = s->shown = s->hitches = 0, s->sum = s->most = 0;
    memset(s->places, 0, sizeof s->places);
  }
  second_began = now, gpu_before = gpu;
}

static void count(struct frame f) {
  if (!begin_file(f.opengl)) return;
  int i = 0;
  while (i < LAYERS && surfaces[i].surface && surfaces[i].surface != f.surface) i++;
  if (i == LAYERS) return;
  struct surface *s = &surfaces[i];
  s->surface = f.surface, s->latest = f, s->frames++, all_frames++;
  if (f.shown > 0) {
    s->shown++, all_shown++;
    if (s->last > 0 && f.shown > s->last) {
      double ms = (f.shown - s->last) * 1000, common = s->kept < 10 ? 0 : usual(s);
      int place = 0;
      while (place < PLACES - 1 && ms >= edges[place]) place++;
      s->places[place]++, all_places[place]++, s->sum += ms;
      if (ms > s->most) s->most = ms;
      if (common > 0 && ms >= common + 25 && ms >= common * 2.5) {
        all_hitches++;
        if (s->hitches++ < HITCHES) {
          char line[200];
          snprintf(line, sizeof line, "{\"type\":\"hitch\",\"t\":%llu,\"layer\":%d,\"ms\":%.1f,\"usual_ms\":%.1f}\n", wall_ms(), i + 1, ms, common);
          put(line);
        }
      }
      s->usual[s->next] = ms, s->next = (s->next + 1) % USUAL;
      if (s->kept < USUAL) s->kept++;
    }
    if (f.shown > s->last) s->last = f.shown;
  }
  uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
  if (!second_began) second_began = now, gpu_before = gpu_time();
  if (now - second_began >= NSEC_PER_SEC) write_second(now);
}

static id counted_next_drawable(CAMetalLayer *self, SEL selector) {
  id<CAMetalDrawable> drawable = next_drawable(self, selector);
  if (!drawable) {
    atomic_fetch_add(&missed, 1);
    return nil;
  }
  const void *surface = (__bridge void *)self;
  bool sync = self.displaySyncEnabled;
  [drawable addPresentedHandler:^(id<MTLDrawable> done) {
    id<MTLTexture> texture = ((id<CAMetalDrawable>)done).texture;
    struct frame f = {surface, done.presentedTime, (uint32_t)texture.width, (uint32_t)texture.height, texture.device.currentAllocatedSize, sync, false};
    dispatch_async(queue, ^{ count(f); });
  }];
  return drawable;
}

// OpenGL tells nobody when a picture is on the display, so the moment it was handed over counts.
static void counted_flush_buffer(NSOpenGLContext *self, SEL selector) {
  flush_buffer(self, selector);
  GLint sync = 0, size[2] = {0, 0};
  CGLContextObj context = self.CGLContextObj;
  CGLGetParameter(context, kCGLCPSwapInterval, &sync);
  CGLGetParameter(context, kCGLCPSurfaceBackingSize, size);
  struct frame f = {(__bridge void *)self, CACurrentMediaTime(), size[0], size[1], 0, sync, true};
  dispatch_async(queue, ^{ count(f); });
}

// Reached when the program ends in the ordinary way, not when it is killed or crashes.
__attribute__((destructor)) static void end(void) {
  if (!queue) return;
  dispatch_semaphore_t done = dispatch_semaphore_create(0);
  dispatch_async(queue, ^{
    if (out) {
      char line[900], text[PLACES * 21 + 3];
      write_second(clock_gettime_nsec_np(CLOCK_UPTIME_RAW));
      snprintf(line, sizeof line, "{\"type\":\"end\",\"t\":%llu,\"frames\":%llu,\"shown\":%llu,\"hitches\":%llu,\"hist\":%s}\n", wall_ms(), all_frames, all_shown, all_hitches, list(all_places, text));
      put(line);
      out = NULL; // what comes later is not written
    }
    dispatch_semaphore_signal(done);
  });
  // Other threads may be gone already, and the end of a game must not wait for this.
  dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC));
}

__attribute__((constructor)) static void begin(void) {
  const char *path = getenv("HYDRA_FRAME_LOG");
  struct stat info;
  if (!path || *path != '/' || strlen(path) >= sizeof folder || stat(path, &info) || !S_ISDIR(info.st_mode)) return;
  strcpy(folder, path);
  queue = dispatch_queue_create("gg.hydra.frames", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
  Method next = class_getInstanceMethod(CAMetalLayer.class, @selector(nextDrawable));
  next_drawable = (void *)method_setImplementation(next, (IMP)counted_next_drawable);
  Method flush = class_getInstanceMethod(NSOpenGLContext.class, @selector(flushBuffer));
  flush_buffer = (void *)method_setImplementation(flush, (IMP)counted_flush_buffer);
}
