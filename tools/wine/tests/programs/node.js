// Node.js: its JIT, threads, processes, files, network and WebAssembly
const fs = require('fs'), os = require('os'), path = require('path'), zlib = require('zlib'), crypto = require('crypto'), http = require('http'), assert = require('assert');
const { Worker, isMainThread, workerData, parentPort } = require('worker_threads'), { spawn, execFileSync } = require('child_process');
const work = n => { let h = 0; for (let i = 0; i < n; i++) h = (Math.imul(h, 31) + i ^ (h >>> 7)) | 0; return h; };
if (!isMainThread) { parentPort.postMessage(work(workerData)); return; }
if (process.argv[2] === 'child') { process.stdin.on('data', d => process.stdout.write(d.toString().toUpperCase())); return; }
const sleep = ms => new Promise(r => setTimeout(r, ms)), test = async (name, f) => { const t = Date.now(); await f(); console.log(`ok: ${name}, ${Date.now() - t} ms`); };
(async () => {
  console.log(process.version, process.arch, os.cpus().length, 'cores', os.release());
  await test('JIT', () => { const a = work(1000); for (let i = 0; i < 300; i++) assert.equal(work(1000), a); assert.equal(work(5e7), work(5e7)); });
  await test('threads', async () => { const want = work(1e7); const r = await Promise.all(Array.from({ length: 12 }, () => new Promise((ok, no) => new Worker(__filename, { workerData: 1e7 }).on('message', ok).on('error', no)))); r.forEach(x => assert.equal(x, want)); });
  await test('processes and pipes', async () => { const p = spawn(process.execPath, [__filename, 'child']); let out = ''; p.stdout.on('data', d => out += d); p.stdin.end('hello'); await new Promise(r => p.on('close', r)); assert.equal(out, 'HELLO'); assert.match(execFileSync('cmd', ['/c', 'echo', 'hi']).toString(), /hi/); });
  await test('packing and hashes', () => { const b = crypto.randomBytes(8 << 20); assert(zlib.gunzipSync(zlib.gzipSync(b)).equals(b)); assert(zlib.brotliDecompressSync(zlib.brotliCompressSync(b.subarray(0, 1 << 18))).equals(b.subarray(0, 1 << 18))); assert.equal(crypto.createHash('sha256').update('abc').digest('hex').slice(0, 8), 'ba7816bf'); });
  await test('HTTP', async () => { const s = http.createServer((q, r) => r.end('x'.repeat(100000))).listen(0, '127.0.0.1'); await new Promise(r => s.on('listening', r)); const n = await Promise.all(Array.from({ length: 50 }, () => new Promise((ok, no) => http.get({ port: s.address().port, host: '127.0.0.1' }, r => { let l = 0; r.on('data', d => l += d.length).on('end', () => ok(l)); }).on('error', no)))); n.forEach(x => assert.equal(x, 100000)); s.closeAllConnections(); s.close(); });
  await test('watching a folder', async () => { const d = fs.mkdtempSync(path.join(os.tmpdir(), 'watch')); fs.mkdirSync(path.join(d, 'sub')); const seen = new Set(), w = fs.watch(d, { recursive: true }, (e, f) => seen.add(f)); fs.writeFileSync(path.join(d, 'a'), '1'); fs.writeFileSync(path.join(d, 'sub', 'b'), '2'); for (let i = 0; i < 50 && seen.size < 2; i++) await sleep(100); w.close(); assert(seen.has('a') && seen.has('sub\\b'), [...seen].join()); fs.rmSync(d, { recursive: true }); });
  await test('WebAssembly', async () => { const m = await WebAssembly.instantiate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 7, 1, 96, 2, 127, 127, 1, 127, 3, 2, 1, 0, 7, 7, 1, 3, 97, 100, 100, 0, 0, 10, 9, 1, 7, 0, 32, 0, 32, 1, 106, 11])); assert.equal(m.instance.exports.add(40, 2), 42); });
  console.log('result: PASSED'); process.exit(0);
})().catch(e => { console.log('FAILED:', e); process.exit(1); });
