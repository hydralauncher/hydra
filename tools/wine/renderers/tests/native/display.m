// DXMT keeps the colours of a display (display_color.c) until macOS tells of a change.
// This runs that file by itself, counts how often a profile is read, and has each kind of
// change told: the profile's by a distributed notification with a name of our own, so that
// no other program hears it, and a new colour space inside this process.
#import <Cocoa/Cocoa.h>
#import <ColorSync/ColorSync.h>
#define DISPLAY_PROFILE_NOTIFICATION CFSTR("gg.hydralauncher.test.display-profile")
#include "display_color.c"

static int reads, failures;
static int newest[3]; // by display, counted from the main one
static bool known = true;

static bool
read_colors(CGDirectDisplayID display, struct display_colors *colors) {
  reads++;
  ColorSyncProfileRef profile = ColorSyncProfileCreateWithDisplayID(display);
  if (profile)
    CFRelease(profile);
  colors->red[0] = newest[display - CGMainDisplayID()] = reads;
  return known;
}

static void
expect(const char *what, int got, int wanted) {
  printf("%s  %-52s %d\n", got == wanted ? "pass" : "FAIL", what, got);
  failures += got != wanted;
}

static int
reads_in(int calls, CGDirectDisplayID display) {
  int before = reads;
  struct display_colors colors;
  for (int i = 0; i < calls; i++)
    get_display_colors(display, &colors, read_colors);
  expect("    the newest colours are given", colors.red[0] == newest[display - CGMainDisplayID()], 1);
  return reads - before;
}

static void
run_loop(double seconds) {
  CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false);
}

int
main(void) {
  @autoreleasepool {
    CGDirectDisplayID display = CGMainDisplayID();
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    expect("reads in 100 calls before the run loop runs", reads_in(100, display), 100);
    double before = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start) / 1e3 / 100;
    run_loop(0.2);
    expect("reads in 100 calls after", reads_in(100, display), 1);
    start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    struct display_colors colors;
    for (int i = 0; i < 100000; i++)
      get_display_colors(display, &colors, read_colors);
    printf("      a call takes %.1f us with reading, %.3f us without\n", before,
           (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start) / 1e3 / 100000);

    CFNotificationCenterPostNotification(
        CFNotificationCenterGetDistributedCenter(), DISPLAY_PROFILE_NOTIFICATION, NULL, NULL, true
    );
    run_loop(0.5);
    expect("reads in 100 calls after a new profile", reads_in(100, display), 1);
    [[NSNotificationCenter defaultCenter] postNotificationName:NSScreenColorSpaceDidChangeNotification object:nil];
    expect("reads in 100 calls after a new colour space", reads_in(100, display), 1);
    display_reconfigured(display, kCGDisplaySetModeFlag, NULL);
    expect("reads in 100 calls after a reconfiguration", reads_in(100, display), 1);
    expect("reads in 100 calls for another display", reads_in(100, display + 1), 1);
    expect("reads in 100 calls for the first one again", reads_in(100, display), 0);
    known = false;
    expect("reads in 100 calls for a display without a profile", reads_in(100, display + 2), 100);
  }
  return failures != 0;
}
