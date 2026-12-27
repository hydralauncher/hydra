# usage: frames.py HH:MM:SS HH:MM:SS [log]  -- frame times from Metal's HUD lines of the newest RDR2 run
import sys,re,glob,os
a,b=sys.argv[1:3]
R=os.environ.get('RUNS','.')+'/'
log=sys.argv[3] if len(sys.argv)>3 else max((f for f in glob.glob(R+'1174180*.log') if re.search(r'-\d{4}-\d{6}\.log$',f)),key=os.path.getmtime)
rows=[]
for l in open(log,errors='replace'):
    m=re.match(r'(\S+) (\d\d:\d\d:\d\d)\.\d+ .*metal-HUD: (.*)',l)
    if m:
        try: rows+=[(m[2],float(x)) for x in m[3].split(',')[3:][0::2]]
        except ValueError: pass
inside=(lambda t:a<=t<b) if a<b else (lambda t:t>=a or t<b)
sel=[(t,x) for t,x in rows if inside(t)]
if not sel: sys.exit('no frames')
f=sorted(x for _,x in sel); w=f[int(len(f)*.99):]
print(os.path.basename(log)); print(len(f),'frames, %.0f s, avg %.1f fps, 1%% low %.1f, longest %.0f ms'%(sum(f)/1000,1000*len(f)/sum(f),1000*len(w)/sum(w),f[-1]))
print('50 ms and more:',' '.join('%s=%.0f'%(t,x) for t,x in sel if x>=50) or 'none')
