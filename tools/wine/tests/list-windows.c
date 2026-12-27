/* list-windows <title> <width> <height>: finds an on-screen window of a wine process
 * that is at least that large, and prints every window such a process has. macOS
 * gives titles only to programs with the screen recording permission; without it the
 * size decides. */
#include <CoreGraphics/CoreGraphics.h>
#include <libproc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv)
{
    CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
    int found = 0, want_w = atoi(argv[2]), want_h = atoi(argv[3]);
    for (CFIndex i = 0; i < CFArrayGetCount(list); i++) {
        CFDictionaryRef d = CFArrayGetValueAtIndex(list, i);
        CGRect r; int pid = 0, id = 0; char path[PROC_PIDPATHINFO_MAXSIZE] = "", title[256] = "";
        CFStringRef s = CFDictionaryGetValue(d, kCGWindowName);
        CGRectMakeWithDictionaryRepresentation(CFDictionaryGetValue(d, kCGWindowBounds), &r);
        CFNumberGetValue(CFDictionaryGetValue(d, kCGWindowOwnerPID), kCFNumberIntType, &pid);
        CFNumberGetValue(CFDictionaryGetValue(d, kCGWindowNumber), kCFNumberIntType, &id);
        proc_pidpath(pid, path, sizeof(path));
        if (!strstr(path, "/wine.app/")) continue;
        if (s) CFStringGetCString(s, title, sizeof(title), kCFStringEncodingUTF8);
        printf("macOS window %d: pid %d at %.0f,%.0f size %.0fx%.0f title \"%s\" owner %s\n", id, pid,
               r.origin.x, r.origin.y, r.size.width, r.size.height, title, strstr(path, "/wine.app/"));
        found |= (!*title || !strcmp(title, argv[1])) && r.size.width >= want_w && r.size.height >= want_h;
    }
    return !found;
}
