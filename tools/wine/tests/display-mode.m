// Prints the mode of the main display and the process in front whenever they change, with milliseconds since 1970, for
// some seconds. Changes nothing. display-mode <seconds>
#import <Cocoa/Cocoa.h>
#include <sys/time.h>

int main( int argc, char **argv )
{
    int turns = (argc > 1 ? atoi( argv[1] ) : 0) * 50;
    char last[64] = "", text[64];
    pid_t front = 0;

    do
    {
        @autoreleasepool
        {
            CGDisplayModeRef mode = CGDisplayCopyDisplayMode( CGMainDisplayID() );
            NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
            pid_t pid = [app processIdentifier];
            double rate = mode ? CGDisplayModeGetRefreshRate( mode ) : 0;
            struct timeval tv;

            gettimeofday( &tv, NULL );
            snprintf( text, sizeof(text), "%zux%zu@%d", CGDisplayModeGetWidth( mode ), CGDisplayModeGetHeight( mode ), rate ? (int)rate : 60 );
            CGDisplayModeRelease( mode );
            if (strcmp( text, last )) printf( "%lld macOS %s\n", tv.tv_sec * 1000ll + tv.tv_usec / 1000, text );
            if (pid != front) printf( "%lld front %d %s\n", tv.tv_sec * 1000ll + tv.tv_usec / 1000, pid,
                                       [[app bundleIdentifier] UTF8String] );
            fflush( stdout );
            strcpy( last, text ); front = pid;
            CFRunLoopRunInMode( kCFRunLoopDefaultMode, 0.02, false );
        }
    } while (--turns > 0);
    return 0;
}
