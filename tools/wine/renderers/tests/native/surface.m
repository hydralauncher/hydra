// A Metal layer for a window that nobody can see, so that a swap chain can be
// tested without a screen, a login or anything of winemac.drv.
//
// It is the Unix half of hydrasurface.dll. DXMT asks the process for the functions
// of winemac.drv by name; on Wine's null driver that library is not loaded, and
// these answer. The view and its layer are AppKit's and Core Animation's own, as those of
// winemac.drv are, and give drawables, but are in no window: the times and the pace of a
// display are not to be had here.
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>

struct window_data {
  void *hwnd, *cocoa_window, *cocoa_view, *client_cocoa_view;
};

static void nothing(void) {}
static struct window_data *window_data(void *hwnd) {
  static struct window_data data;
  data.hwnd = hwnd;
  return &data;
}
static void on_main(dispatch_block_t block) {
  if (NSThread.isMainThread) block();
  else dispatch_sync(dispatch_get_main_queue(), block);
}
static void *create_view(void *parent, void *device) {
  (void)parent;
  __block void *made;
  on_main(^{
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.device = (__bridge id<MTLDevice>)device;
    layer.framebufferOnly = YES;
    NSView *view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 320, 240)];
    view.layer = layer;
    view.wantsLayer = YES;
    made = (void *)CFBridgingRetain(view);
  });
  return made;
}
static void *layer_of(void *view) {
  __block void *layer;
  on_main(^{ layer = (__bridge void *)((__bridge NSView *)view).layer; });
  return layer;
}
static void release_view(void *view) {
  on_main(^{ CFRelease(view); });
}

// In the order of struct macdrv_functions_t, which winemac.drv exports under this name.
__attribute__((visibility("default"))) const void *const macdrv_functions[] = {
    nothing, window_data, nothing, nothing, nothing, nothing, create_view, layer_of, release_view, nothing,
};
__attribute__((visibility("default"))) const void *const __wine_unix_call_funcs[1], *const __wine_unix_call_wow64_funcs[1];
