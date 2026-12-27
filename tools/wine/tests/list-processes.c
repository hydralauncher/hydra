/* list-processes <folder>: lists the processes whose program file is in the folder, with
 * the architecture macOS runs them as. Exit code 0: at least one, and none under Rosetta. */
#include <libproc.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/sysctl.h>

#ifndef P_TRANSLATED
#define P_TRANSLATED 0x00020000 /* running under Rosetta */
#endif

int main(int argc, char **argv)
{
    char dir[PATH_MAX], path[PROC_PIDPATHINFO_MAXSIZE], args[4096];
    static int pids[65536];
    int found = 0, translated = 0, i, count;

    if (argc != 2 || !realpath(argv[1], dir)) return 2;
    strlcat(dir, "/", sizeof(dir));
    count = proc_listallpids(pids, sizeof(pids));
    for (i = 0; i < count; i++) {
        struct kinfo_proc info = {0};
        size_t size = sizeof(info);
        if (proc_pidpath(pids[i], path, sizeof(path)) <= 0 || strncmp(path, dir, strlen(dir))) continue;
        if (sysctl((int[]){CTL_KERN, KERN_PROC, KERN_PROC_PID, pids[i]}, 4, &info, &size, NULL, 0) || !size) continue;
        /* argc, then the path that was started, then argv[0] */
        size = sizeof(args); memset(args, 0, sizeof(args));
        const char *name = strrchr(path, '/') + 1;
        if (!sysctl((int[]){CTL_KERN, KERN_PROCARGS2, pids[i]}, 3, args, &size, NULL, 0)) {
            char *p = args + sizeof(int), *end = args + sizeof(args) - 1;
            p += strnlen(p, end - p);
            while (p < end && !*p) p++;
            if (*p) name = p;
        }
        int t = !!(info.kp_proc.p_flag & P_TRANSLATED);
        printf("  pid %d p_flag %08x %s %s\n", pids[i], info.kp_proc.p_flag, t ? "ROSETTA" : "native", name);
        found++; translated += t;
    }
    printf("%d processes, %d under Rosetta\n", found, translated);
    return !found || translated;
}
