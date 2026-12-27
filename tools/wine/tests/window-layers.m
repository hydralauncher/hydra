/* A library to insert into wine: prints what its Metal layers show, each time that changes.
 *
 * It looks only at its own process, because reading the screen needs the user's permission. When a
 * renderer takes a drawable, it prints the color that the one before has in its middle and corners,
 * and whether the layer's view is visible in a window and as large as the client area. "occluded"
 * means that macOS shows nothing of the window, for example because the screen is locked. */
#import <AppKit/AppKit.h>
#import <IOSurface/IOSurface.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <objc/runtime.h>

static id<CAMetalDrawable> (*next)(CAMetalLayer *, SEL);

static const char *color(IOSurfaceRef s, size_t x, size_t y)
{
    const unsigned char *c = (unsigned char *)IOSurfaceGetBaseAddress(s) + y * IOSurfaceGetBytesPerRow(s) + x * 4;
    int bgr = IOSurfaceGetPixelFormat(s) == 'BGRA', r = c[bgr ? 2 : 0], g = c[1], b = c[bgr ? 0 : 2];
    return r > 250 && !g && !b ? "red" : !r && g > 250 && !b ? "green" : !r && !g && b > 250 ? "blue" : "other";
}

static void report(CAMetalLayer *layer, id<MTLTexture> shown)
{
    static NSString *last;
    IOSurfaceRef s = shown.iosurface;
    size_t w = shown.width, h = shown.height;
    NSString *pixels = [NSString stringWithFormat:@"unreadable (format %lu, surface %x)", shown.pixelFormat, s ? IOSurfaceGetPixelFormat(s) : 0];
    CALayer *l = layer;

    if (s && IOSurfaceGetBytesPerElement(s) == 4 && !IOSurfaceLock(s, kIOSurfaceLockReadOnly, NULL)) {
        pixels = [NSString stringWithFormat:@"%s %s %s %s %s", color(s, w / 2, h / 2), color(s, 1, 1), color(s, w - 2, 1), color(s, 1, h - 2), color(s, w - 2, h - 2)];
        IOSurfaceUnlock(s, kIOSurfaceLockReadOnly, NULL);
    }
    while (l && ![l.delegate isKindOfClass:[NSView class]]) l = l.superlayer;
    NSView *view = (NSView *)l.delegate;
    NSWindow *window = view.window;
    NSSize client = window.contentView.bounds.size, size = [view convertSize:view.bounds.size toView:nil];
    NSString *line = [NSString stringWithFormat:@"layer: %@, %zux%zu | %s, view %.0fx%.0f, client area %.0fx%.0f%s", pixels, w, h,
        !window ? "NO WINDOW" : window.visible && !view.hiddenOrHasHiddenAncestor && !layer.hidden ? "visible" : "HIDDEN",
        size.width, size.height, client.width, client.height, window.occlusionState & NSWindowOcclusionStateVisible ? "" : ", occluded"];
    if (![line isEqual:last]) fprintf(stderr, "%s\n", line.UTF8String);
    last = line;
}

static id<CAMetalDrawable> next_drawable(CAMetalLayer *layer, SEL sel)
{
    static id<MTLTexture> before;
    id<MTLTexture> shown;
    id<CAMetalDrawable> drawable = next(layer, sel);
    @synchronized([NSWindow class]) { shown = before; before = drawable.texture; }
    if (shown) dispatch_async(dispatch_get_main_queue(), ^{ report(layer, shown); });
    return drawable;
}

__attribute__((constructor)) static void start(void)
{
    Method m = class_getInstanceMethod([CAMetalLayer class], @selector(nextDrawable));
    next = (void *)method_setImplementation(m, (IMP)next_drawable);
}
