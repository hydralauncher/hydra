// Electron, as many launchers use it: several processes, a page, messages, a picture of the page, WebGL
const { app, BrowserWindow, ipcMain } = require('electron'), log = s => process.stdout.write(s + '\n');
const end = (s, c) => { log(s); app.exit(c); }; setTimeout(() => end('FAILED: no answer in 90 s', 1), 90000);
app.on('render-process-gone', (e, w, d) => end('FAILED: renderer ' + JSON.stringify(d), 1)); app.on('child-process-gone', (e, d) => log('gone: ' + JSON.stringify(d)));
ipcMain.on('page', async (e, m) => {
  log('ok: page says ' + JSON.stringify(m)); const p = await e.sender.capturePage(), b = p.toBitmap(), s = p.getSize(), i = (s.width * 20 + 20) * 4;
  log(`picture ${s.width}x${s.height}, pixel ${b[i + 2]},${b[i + 1]},${b[i]}`); log('GPU: ' + JSON.stringify(app.getGPUFeatureStatus())); end(m.sum === 499999500000 && b[i + 2] > 200 && b[i] < 60 ? 'result: PASSED' : 'FAILED: wrong', b[i + 2] > 200 ? 0 : 1);
});
app.whenReady().then(() => { log(`ok: Electron ${process.versions.electron}, Chromium ${process.versions.chrome}`); new BrowserWindow({ width: 400, height: 300, show: true, webPreferences: { nodeIntegration: true, contextIsolation: false } }).loadFile('index.html'); });
