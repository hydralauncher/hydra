// quit <pid>: asks a program to quit the way its Dock icon does
#import <AppKit/AppKit.h>

int main(int argc, char **argv)
{
    NSRunningApplication *app = argc > 1 ? [NSRunningApplication runningApplicationWithProcessIdentifier:atoi(argv[1])] : nil;
    BOOL sent = [app terminate];
    printf("%s: %s\n", argc > 1 ? argv[1] : "no process", !app ? "not an application" : sent ? "asked to quit" : "refused");
    return !sent;
}
