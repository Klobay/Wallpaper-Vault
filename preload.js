const { contextBridge, ipcRenderer, webUtils } = require('electron');
contextBridge.exposeInMainWorld('api', {
  do: (op, arg) => ipcRenderer.invoke('do', op, arg),
  on: cb => ipcRenderer.on('state', (e, s) => cb(s)),
  path: f => webUtils.getPathForFile(f)
});
