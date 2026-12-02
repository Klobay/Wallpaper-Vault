const { app, BrowserWindow, ipcMain, dialog, Tray, Menu, nativeImage, screen } = require('electron');
const path = require('path'), fs = require('fs'), { execFile } = require('child_process'), { pathToFileURL } = require('url');

if (!app.requestSingleInstanceLock()) app.quit();

const U = app.getPath('userData'), LIB = path.join(U, 'library'), TH = path.join(U, 'thumbs'), DBF = path.join(U, 'db.json');
[LIB, TH].forEach(d => fs.mkdirSync(d, { recursive: true }));
const EXT = ['jpg', 'jpeg', 'png', 'bmp'];

let db = { folders: [], target: 'all', ss: { active: false, ids: [], min: 10, shuffle: true, cur: null } };
try { db = Object.assign(db, JSON.parse(fs.readFileSync(DBF, 'utf8'))); } catch (e) {}
const save = () => fs.writeFileSync(DBF, JSON.stringify(db));
const uid = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
const thumb = i => path.join(TH, i.id + '.jpg');
const find = id => { for (const f of db.folders) { const i = f.items.find(x => x.id === id); if (i) return i; } };
const rm = i => { for (const p of [i.file, thumb(i)]) try { fs.unlinkSync(p); } catch (e) {} };
const view = () => ({
  folders: db.folders.map(f => ({ id: f.id, name: f.name, items: f.items.map(i => ({ id: i.id, name: i.name, src: pathToFileURL(fs.existsSync(thumb(i)) ? thumb(i) : i.file).href })) })),
  ss: db.ss, target: db.target, err,
  mons: mons.map(m => ({ id: m.id, x: m.l, y: m.t, w: m.r - m.l, h: m.b - m.t }))
});

/* ---- Windows: per-monitor wallpaper (IDesktopWallpaper COM) + lock screen (WinRT), via PowerShell ---- */
const PS_COM = `
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)] public struct RC { public int left, top, right, bottom; }
[ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IDW {
  void SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string m, [MarshalAs(UnmanagedType.LPWStr)] string w);
  [return: MarshalAs(UnmanagedType.LPWStr)] string GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string m);
  [return: MarshalAs(UnmanagedType.LPWStr)] string GetMonitorDevicePathAt(uint i);
  uint GetMonitorDevicePathCount();
  RC GetMonitorRECT([MarshalAs(UnmanagedType.LPWStr)] string m);
  void SetBackgroundColor(uint c);
  uint GetBackgroundColor();
  void SetPosition(int p);
}
[ComImport, Guid("C2CF3110-460E-4FC1-B9D0-8A1C0C9CC4BD")] public class DWC { }
public static class WP {
  static IDW D() { return (IDW)(new DWC()); }
  public static string List() {
    var d = D(); var n = d.GetMonitorDevicePathCount(); var sb = new System.Text.StringBuilder();
    for (uint i = 0; i < n; i++) {
      var id = d.GetMonitorDevicePathAt(i);
      try { var r = d.GetMonitorRECT(id); sb.Append(id + "|" + r.left + "|" + r.top + "|" + r.right + "|" + r.bottom + (char)10); } catch { }
    }
    return sb.ToString();
  }
  public static void Set(string m, string p) { D().SetWallpaper(string.IsNullOrEmpty(m) ? null : m, p); }
  public static void Pos(int p) { D().SetPosition(p); }
}
'@
`;
const PS_LOCK = `
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$m = [System.WindowsRuntimeSystemExtensions].GetMethods()
$t1 = ($m | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq ('IAsyncOperation' + [char]96 + '1') })[0]
$t0 = ($m | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and -not $_.IsGenericMethod -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' })[0]
[void][Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
[void][Windows.System.UserProfile.LockScreen, Windows.System.UserProfile, ContentType = WindowsRuntime]
$op = [Windows.Storage.StorageFile]::GetFileFromPathAsync($env:WP)
$tk = $t1.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @($op)); [void]$tk.Wait(-1); $f = $tk.Result
$a2 = [Windows.System.UserProfile.LockScreen]::SetImageFileAsync($f)
$tk2 = $t0.Invoke($null, @($a2)); [void]$tk2.Wait(-1)
`;
const SCRIPTS = {
  list: PS_COM + '[Console]::Out.Write([WP]::List())',
  set: PS_COM + "[WP]::Pos(4)\nforeach ($l in ($env:JOB -split [char]10)) { if ($l) { $p = $l.Split('|', 2); [WP]::Set($p[0], $p[1]) } }",
  lock: PS_LOCK
};
// run inside try/catch so a failure comes back as a short readable message instead of CLIXML
const wrapPS = b => "$ErrorActionPreference = 'Stop'\ntry {\n" + b + "\n} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }";
const ENC = Object.fromEntries(Object.entries(SCRIPTS).map(([k, v]) => [k, Buffer.from(wrapPS(v), 'utf16le').toString('base64')]));
let err = '', mons = [];
const ps = (act, env = {}) => new Promise(res => execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', ENC[act]],
  { env: { ...process.env, ...env }, windowsHide: true, maxBuffer: 1 << 20 },
  (e, out, se) => { if (e) err = (String(se || e.message).trim().split(/\r?\n/)[0] || 'failed').slice(0, 160); res(e ? '' : out); }));

async function refreshMons() {
  const out = await ps('list');
  mons = out.split('\n').map(x => x.trim()).filter(Boolean).map(l => { const [id, a, b, c, d] = l.split('|'); return { id, l: +a, t: +b, r: +c, b: +d }; })
    .filter(m => m.id && m.r > m.l).sort((p, q) => p.l - q.l || p.t - q.t);
  push();
}
// which image goes to which monitor (m = '' means all monitors)
function plan(ids) {
  const t = db.target;
  if (t === 'each' && mons.length > 1) return mons.map((m, i) => ({ m: m.id, img: ids[i % ids.length] }));
  if (t === 'all' || t === 'each' || !mons.some(m => m.id === t)) return [{ m: '', img: ids[0] }];
  return [{ m: t, img: ids[0] }];
}
const apply = jobs => ps('set', { JOB: jobs.filter(j => find(j.img)).map(j => j.m + '|' + find(j.img).file).join('\n') });
const setLock = async id => { const i = find(id); if (i) await ps('lock', { WP: i.file }); };

/* ---- slideshow ---- */
let timer = null, win, tray, quitting = false;
const push = () => win && !win.isDestroyed() && win.webContents.send('state', view());
async function tick() {
  const s = db.ss, ids = s.ids.filter(find); if (!ids.length) return stop();
  const n = db.target === 'each' && mons.length > 1 ? mons.length : 1;
  const picks = [];
  if (s.shuffle) {
    let pool = ids.filter(x => n > 1 || x !== s.cur); if (!pool.length) pool = ids.slice();
    pool.sort(() => Math.random() - 0.5);
    for (let k = 0; k < n; k++) picks.push(pool[k % pool.length]);
  } else {
    const i0 = s.idx || 0;
    for (let k = 0; k < n; k++) picks.push(ids[(i0 + k) % ids.length]);
    s.idx = (i0 + n) % ids.length;
  }
  s.cur = picks[0]; save();
  await apply(plan(picks));
  if (s.lock) await setLock(picks[0]);
  push();
}
function run() { clearInterval(timer); if (db.ss.active) timer = setInterval(tick, db.ss.min * 60000); }
function stop() { db.ss.active = false; clearInterval(timer); save(); push(); updateTray(); }
const prune = () => { db.ss.ids = db.ss.ids.filter(find); if (db.ss.active && !db.ss.ids.length) stop(); };

async function addFiles(fid, files) {
  const f = db.folders.find(x => x.id === fid); if (!f) return;
  for (const p of files) {
    const ext = path.extname(p).slice(1).toLowerCase(); if (!EXT.includes(ext)) continue;
    const id = uid(), file = path.join(LIB, id + '.' + ext);
    fs.copyFileSync(p, file);
    try { const t = await nativeImage.createThumbnailFromPath(file, { width: 480, height: 300 }); fs.writeFileSync(path.join(TH, id + '.jpg'), t.toJPEG(80)); } catch (e) {}
    f.items.push({ id, file, name: path.basename(p, path.extname(p)) });
  }
}

const A = {
  get() {},
  addFolder: n => { db.folders.push({ id: uid(), name: n, items: [] }); },
  renameFolder: ({ id, name }) => { const f = db.folders.find(f => f.id === id); if (f && name) f.name = name; },
  delFolder: id => { const f = db.folders.find(f => f.id === id); if (!f) return; f.items.forEach(rm); db.folders = db.folders.filter(x => x !== f); prune(); },
  pick: async fid => { const r = await dialog.showOpenDialog(win, { properties: ['openFile', 'multiSelections'], filters: [{ name: 'Images', extensions: EXT }] }); if (!r.canceled) await addFiles(fid, r.filePaths); },
  add: ({ fid, files }) => addFiles(fid, files),
  delImgs: ids => { db.folders.forEach(f => { f.items = f.items.filter(i => { const d = ids.includes(i.id); if (d) rm(i); return !d; }); }); prune(); },
  move: ({ ids, to }) => {
    const t = db.folders.find(f => f.id === to); if (!t) return;
    db.folders.forEach(f => { if (f === t) return; f.items = f.items.filter(i => { if (ids.includes(i.id)) { t.items.push(i); return false; } return true; }); });
  },
  set: async ids => { ids = [].concat(ids); db.ss.cur = ids[0]; await apply(plan(ids)); },
  lock: id => setLock(id),
  target: t => { db.target = t; },
  mons: refreshMons,
  start: ({ ids, min, shuffle, lock }) => { db.ss = { active: true, ids, min, shuffle, lock: !!lock, cur: null, idx: 0 }; tick(); run(); },
  stop, next: () => tick()
};
ipcMain.handle('do', async (e, op, arg) => { err = ''; await A[op]?.(arg); save(); updateTray(); return view(); });

/* ---- window + tray ---- */
function mk() {
  win = new BrowserWindow({
    width: 1100, height: 720, minWidth: 760, minHeight: 520, backgroundColor: '#0b0b0b', autoHideMenuBar: true,
    icon: path.join(__dirname, 'icon.png'), titleBarStyle: 'hidden',
    titleBarOverlay: { color: '#0b0b0b', symbolColor: '#e8e8e8', height: 36 },
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true }
  });
  win.loadFile('index.html');
  win.on('close', e => { if (!quitting && db.ss.active) { e.preventDefault(); win.hide(); } });
}
function updateTray() {
  if (!tray) return;
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: 'Open', click: () => win.show() },
    { label: 'Next wallpaper', enabled: !!db.ss.active, click: tick },
    { label: 'Stop slideshow', enabled: !!db.ss.active, click: stop },
    { type: 'separator' },
    { label: 'Quit', click: () => { quitting = true; app.quit(); } }
  ]));
}
app.on('second-instance', () => win && win.show());
app.on('before-quit', () => { quitting = true; });
app.on('window-all-closed', () => app.quit());
app.whenReady().then(() => {
  mk();
  tray = new Tray(nativeImage.createFromPath(path.join(__dirname, 'icon.png')).resize({ width: 16, height: 16 }));
  tray.setToolTip('Wallpaper Vault'); tray.on('click', () => win.show());
  updateTray(); run();
  refreshMons();
  let dt; const rescan = () => { clearTimeout(dt); dt = setTimeout(refreshMons, 1500); };
  ['display-added', 'display-removed', 'display-metrics-changed'].forEach(ev => screen.on(ev, rescan));
});
