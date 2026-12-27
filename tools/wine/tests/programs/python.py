# Python: extension modules, processes, threads, database, TLS library, windows
import asyncio, concurrent.futures, ctypes, hashlib, multiprocessing, os, platform, sqlite3, ssl, struct, subprocess, sys, tempfile, zlib

def work(n):
    h = 0
    for i in range(n): h = (h * 31 + i) & 0xffffffff
    return h

def test(name, f): f(); print("ok:", name, flush=True)

def database():
    path = os.path.join(tempfile.mkdtemp(), "é.db"); d = sqlite3.connect(path); d.execute("pragma journal_mode=wal"); d.execute("create table t(a, b)")
    d.executemany("insert into t values(?, ?)", ((i, str(i)) for i in range(50000))); d.commit(); assert d.execute("select sum(a), count(b) from t").fetchone() == (1249975000, 50000)
    e = sqlite3.connect(path); assert e.execute("select count(*) from t").fetchone()[0] == 50000; e.close(); d.close(); os.remove(path)
def processes():
    want = work(200000)
    with multiprocessing.Pool(6) as pool: assert pool.map(work, [200000] * 24) == [want] * 24
def threads():
    with concurrent.futures.ThreadPoolExecutor(16) as pool: assert len(set(pool.map(lambda i: hashlib.sha256(b"x" * 5000000).hexdigest(), range(64)))) == 1
def network():
    async def main():
        async def answer(r, w): w.write((await r.readline()).upper()); await w.drain(); w.close()
        s = await asyncio.start_server(answer, "127.0.0.1", 0); port = s.sockets[0].getsockname()[1]
        async def ask(): r, w = await asyncio.open_connection("127.0.0.1", port); w.write(b"hello\n"); x = await r.readline(); w.close(); return x
        assert await asyncio.gather(*[ask() for _ in range(100)]) == [b"HELLO\n"] * 100; p = await asyncio.create_subprocess_exec("cmd", "/c", "echo", "hi", stdout=-1); assert b"hi" in (await p.communicate())[0]
    asyncio.run(main())
def native(): assert ctypes.windll.kernel32.GetCurrentProcessId() == os.getpid(); cb = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int))(lambda a, b: a[0] - b[0]); arr = (ctypes.c_int * 5)(5, 1, 4, 2, 3); ctypes.cdll.msvcrt.qsort(arr, 5, 4, cb); assert list(arr) == [1, 2, 3, 4, 5]
def window():
    import tkinter
    r = tkinter.Tk(); c = tkinter.Canvas(r, width=200, height=100); c.pack(); c.create_oval(10, 10, 90, 90, fill="red"); b = tkinter.Button(r, text="x", command=r.quit); b.pack(); r.update(); r.after(200, b.invoke); r.mainloop(); r.destroy()

if __name__ == "__main__":
    print(sys.version, platform.platform(), struct.calcsize("P") * 8, "bit", ssl.OPENSSL_VERSION)
    for f in (database, processes, threads, network, native, window): test(f.__name__, f)
    assert zlib.decompress(zlib.compress(b"abc" * 100000)) == b"abc" * 100000; print("result: PASSED")
