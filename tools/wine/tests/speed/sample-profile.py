#!/usr/bin/env python3
"""Where a program on our runtime spends its time, from a profile made by sample(1) and the memory map of vmmap(1).

sample-profile.py <sample file> <vmmap file> [--nm <symbols>] [--thread <name part>] [--threads]

Without --thread it shows the busiest thread: its samples by module (anonymous is translated code and other
memory without a file), how much is inside FEX, and FEX's functions. --threads lists every thread first.
--nm takes the output of "llvm-nm -C --defined-only" of the unstripped libarm64ecfex.dll that the program runs;
without it FEX's functions stay unnamed. A program stopped by vmmap or a debugger shows as one hot instruction.
"""
import re, sys, bisect, collections
args = sys.argv[1:]
def opt(name, has_value=True):
    if name not in args: return None
    i = args.index(name); v = args[i + 1] if has_value else True
    del args[i:i + (2 if has_value else 1)]; return v
nm = opt('--nm'); want = opt('--thread'); every = opt('--threads', False)
if len(args) != 2: sys.exit(__doc__)
samp, vm = args
mods = []
for l in open(vm):
    m = re.match(r'mapped file\s+([0-9a-f]+)-([0-9a-f]+).*?(/\S.*)$', l)
    if m: mods.append((int(m[1],16), int(m[2],16), m[3].rsplit('/',1)[-1]))
mods.sort()
FEX = ('xtajit64.dll', 'xtajit.dll', 'libarm64ecfex.dll', 'libwow64fex.dll')
fexbase = min((a for a, b, n in mods if n in FEX), default=0)
syms = []
if nm:
    for l in open(nm):
        p = l.rstrip('\n').split(' ', 2)
        if len(p) == 3 and p[1] in 'tT':
            try: syms.append((int(p[0], 16), p[2]))
            except ValueError: pass
    syms.sort()
def fexsym(a):
    r = 0x180000000 + a - fexbase; i = bisect.bisect_right(syms, (r, '~')) - 1
    return re.sub(r'\(.*', '', syms[i][1])[:90] if i >= 0 else 'FEX +%#x' % ((a - fexbase) & ~0xfff)
def module(a):
    i = bisect.bisect_right(mods, (a, 1 << 62, '')) - 1
    if i >= 0 and mods[i][0] <= a < mods[i][1]: return mods[i][2]
    return 'anonymous'
threads = collections.OrderedDict(); cur = None; stack = []
for l in open(samp):
    if l.startswith('Total number') or l.startswith('Sort by'): break
    m = re.match(r'^([ +!:|]*?)(\d+) (.*)$', l.rstrip('\n'))
    if not m: continue
    depth, n, rest = len(m[1]), int(m[2]), m[3]
    if rest.startswith('Thread_'):
        cur = threads.setdefault(' '.join(rest.split()[:3])[:42], []); stack = []; continue
    if cur is None: continue
    a = re.search(r'\[0x([0-9a-f]+)\]', rest)
    name = rest.split('  (in ')[0].strip(); lib = re.search(r'\(in ([^)]+)\)', rest)
    fr = (name, lib[1] if lib else '', int(a[1],16) if a else 0)
    while stack and stack[-1][0] >= depth: stack.pop()
    stack.append((depth, fr)); cur.append((n, [f for d, f in stack]))
def leaves(rows):
    out = []
    for i, (n, st) in enumerate(rows):
        kids = 0
        for n2, st2 in rows[i+1:]:
            if len(st2) <= len(st): break
            if len(st2) == len(st) + 1: kids += n2
        if n - kids > 0: out.append((n - kids, st))
    return out
def kind(fr):
    name, lib, a = fr
    if lib and lib != '<unknown binary>': return lib
    return module(a)
IDLE = ('mach_msg2_trap', '__workq_kernreturn', 'read', '__psynch_cvwait', 'kevent', '__semwait_signal', 'semaphore_wait_trap',
        '__select', 'poll', '__psynch_mutexwait', 'semaphore_timedwait_trap', '__ulock_wait', '__ulock_wait2', 'kevent_id')
best = None; listing = []
for t, rows in threads.items():
    lv = leaves(rows); busy = sum(n for n, st in lv if st[-1][0] not in IDLE)
    top = collections.Counter()
    for n, st in lv:
        if st[-1][0] not in IDLE: top[kind(st[-1])] += n
    listing.append((busy, t, ', '.join('%s %d' % kv for kv in top.most_common(3))))
    if want and want not in t: continue
    if best is None or busy > best[0]: best = (busy, t, lv)
if every:
    print('-- threads by busy samples')
    for busy, t, top in sorted(listing, reverse=True)[:25]:
        if busy: print(f'  {busy:6d}  {t:42s} {top}')
if best is None: sys.exit('no such thread')
busy, t, lv = best; total = sum(n for n, st in lv)
print(f'thread {t}: {total} samples, {busy} busy')
bymod = collections.Counter(); fexself = collections.Counter(); fexincl = collections.Counter(); under = collections.Counter(); unixfn = collections.Counter()
for n, st in lv:
    k = kind(st[-1]); bymod[k] += n
    seen = set(); infex = False
    for fr in st:
        if kind(fr) in FEX:
            infex = True; s = fexsym(fr[2])
            if s not in seen: seen.add(s); fexincl[s] += n
    if k in FEX: fexself[fexsym(st[-1][2])] += n
    under['inside FEX (incl. what it calls)' if infex else 'outside FEX: ' + k] += n
    for fr in st:
        if fr[1] == 'ntdll.so' and fr[0] not in ('__wine_syscall_dispatcher', '__wine_unix_call_dispatcher'): unixfn[fr[0]] += n; break
def show(title, c, k=14):
    print('--', title)
    for name, n in c.most_common(k): print(f'  {n:6d} {100*n/total:5.1f}%  {name}')
show('leaf module', bymod); show('FEX or not', under); show('FEX functions, inclusive', fexincl, 40); show('FEX functions, self', fexself, 25); show('first ntdll.so function below the dispatcher', unixfn, 12)
