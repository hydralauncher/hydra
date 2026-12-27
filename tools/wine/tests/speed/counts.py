#!/usr/bin/env python3
"""counts.py <counts.txt> <runtime folder> [more lib folders]: names for the output of counts.exe.
llvm-nm (of llvm-mingw) is taken from LLVM_NM, else from the path."""
import sys, subprocess, bisect, os, collections
NM = os.environ.get('LLVM_NM', 'llvm-nm')
dirs = [sys.argv[2] + '/lib/wine/aarch64-windows'] + sys.argv[3:]
sy = {}; t = collections.Counter(); fp = collections.Counter()
for l in open(sys.argv[1]):
    p = l.split()
    if len(p) != 4: print(l.strip()); continue
    n, f, m, r = int(p[0]), int(p[1]), p[2].lower(), int(p[3], 16)
    if m not in sy:
        s = []
        for d in dirs:
            if os.path.exists(f'{d}/{m}'):
                for x in subprocess.run([NM, '-n', f'{d}/{m}'], capture_output=True, text=True).stdout.splitlines():
                    x = x.split()
                    if len(x) == 3 and x[1] in 'Tt': s.append((int(x[0], 16) & 0xfffffff, x[2]))
                break
        sy[m] = sorted(s)
    s = sy[m]; i = bisect.bisect_right(s, (r, '~')) - 1
    k = f'{m} ' + (s[i][1] + (f'+{r - s[i][0]:x}' if r - s[i][0] else '') if i >= 0 else hex(r))
    t[k] += n; fp[k] += f
print(f'total {sum(t.values())} calls/s, {sum(fp.values())} of them with the AFP bits set')
for k, n in t.most_common(60): print(f'{n:10} {fp[k]:10} {k}')
