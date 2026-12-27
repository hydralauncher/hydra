#!/bin/bash
# Keeps the unstripped files of a runtime in <runtime>.symbols, so that profiles and crash reports have names.
# Takes only files whose code is that of the runtime: a Mach-O by its UUID, a DLL by its code section.
# The copies are clones: they use disk space only once the next build replaces the originals.
#
# Usage: keep-symbols.sh <runtime>
. "$(dirname "$0")/lib.sh"
[ $# = 1 ] || die "usage: keep-symbols.sh <runtime>"
out=$(cd "$1" && pwd -P); to=$out.symbols
rm -rf "$to"; mkdir -p "$to"
python3 -I - "$out" "$OBJ:$DEPS/pe" "$to" <<'PY'
import collections, hashlib, os, struct, subprocess, sys
out, obj, to = sys.argv[1:]
RENAMED = {'xtajit64.dll': 'libarm64ecfex.dll', 'xtajit.dll': 'libwow64fex.dll'}

def identity(path):
    with open(path, 'rb') as f:
        d = f.read()
    if d[:4] == b'\xcf\xfa\xed\xfe':
        pos = 32
        for _ in range(struct.unpack_from('<I', d, 16)[0]):
            cmd, size = struct.unpack_from('<2I', d, pos)
            if cmd == 0x1b:
                return d[pos + 8:pos + 24]
            pos += size
    elif d[:2] == b'MZ':
        pe = struct.unpack_from('<I', d, 60)[0]
        if d[pe:pe + 4] != b'PE\0\0':
            return None
        machine, count = struct.unpack_from('<2H', d, pe + 4)
        table = pe + 24 + struct.unpack_from('<H', d, pe + 20)[0]
        for i in range(count):
            name, virtual, _, raw, start = struct.unpack_from('<8s4I', d, table + 40 * i)
            if name.rstrip(b'\0') == b'.text':
                return machine, hashlib.sha256(d[start:start + min(virtual, raw)]).digest()
    return None

built = collections.defaultdict(list)
for folder, _, files in (entry for root in obj.split(':') for entry in os.walk(root)):
    for f in files:
        if f.endswith(('.dll', '.exe', '.drv', '.sys', '.so', '.dylib')) or f in ('wineserver', 'wine'):
            built[f].append(os.path.join(folder, f))
kept, missing = 0, []
for folder, _, files in os.walk(out):
    for f in files:
        path = os.path.join(folder, f)
        if os.path.islink(path) or RENAMED.get(f, f) not in built:
            continue
        want = identity(path)
        if want is None:
            continue
        same = next((b for b in built[RENAMED.get(f, f)] if identity(b) == want), None)
        rel = os.path.relpath(path, out)
        if same is None:
            missing.append(rel)
            continue
        target = os.path.join(to, rel)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        subprocess.run(['cp', '-c', same, target], check=True)
        kept += 1
with open(os.path.join(to, 'MISSING'), 'w') as f:
    f.writelines(m + '\n' for m in sorted(missing))
print(f'==> {kept} files with symbols in {to}, {len(missing)} without a match')
PY
