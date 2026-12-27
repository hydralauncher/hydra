#!/usr/bin/env python3
"""Memory that FEX itself uses in a running program on our runtime, from vmmap(1).

fex-mem.py <pid>   or   fex-mem.py <file with vmmap output>

FEX keeps translated code in buffers of 128 MB; when one is full it starts an empty one and everything that still
runs is translated again. Each thread also has lookup tables of 64 KB for every 4 KB page of program code it ran,
up to 128 MB, which are thrown away when full. Both show here as regions of 128 MB without a file: executable
ones are code buffers, the others lookup tables. "used" is the part that was written to.
vmmap stops the program for about a second: run this at the end of a session, never during a measurement.
"""
import re, subprocess, sys
if len(sys.argv) != 2: sys.exit(__doc__)
text = open(sys.argv[1]).read() if not sys.argv[1].isdigit() else subprocess.run(["vmmap", sys.argv[1]], capture_output=True, text=True).stdout
def mb(s): return float(s[:-1]) * {"K": 1 / 1024, "M": 1, "G": 1024}[s[-1]]
code, tables = [], []
for l in text.splitlines():
    m = re.match(r"^(.*?)\s+([0-9a-f]{8,})-([0-9a-f]{8,})\s+\[\s*([\d.]+[KMG])\s+([\d.]+[KMG])\s+([\d.]+[KMG])\s+([\d.]+[KMG])\]\s+(\S+)", l)
    if not m or "mapped file" in m[1] or abs(mb(m[4]) - 128) > 0.01: continue
    prot = m[8].split("/")[0]
    if prot == "rwx": code.append(mb(m[6]))
    elif prot == "rw-": tables.append(mb(m[6]))
print(f"code buffers: {len(code)}, used MB: {' '.join('%.0f' % x for x in code) or '-'}")
used = sorted((x for x in tables if x >= 1), reverse=True)
print(f"lookup tables: {len(tables)} threads, {sum(tables):.0f} MB used in all; the largest: {' '.join('%.0f' % x for x in used[:8]) or '-'}")
