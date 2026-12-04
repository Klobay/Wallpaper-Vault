<div align="center">

<img src="docs/icon.png" width="96" alt="Wallpaper Vault icon">

# Wallpaper Vault

**Keep your wallpapers in folders, set one per monitor, and run a slideshow from the tray.**

[![Download](https://img.shields.io/github/v/release/Klobay/Wallpaper-Vault?style=for-the-badge&label=download&color=ffffff&labelColor=0b0b0b)](https://github.com/Klobay/Wallpaper-Vault/releases/latest)
[![License](https://img.shields.io/github/license/Klobay/Wallpaper-Vault?style=for-the-badge&color=3a3a3a&labelColor=0b0b0b)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows-3a3a3a?style=for-the-badge&labelColor=0b0b0b)
![Electron](https://img.shields.io/badge/electron-33-3a3a3a?style=for-the-badge&labelColor=0b0b0b)

[Website]([https://klobay.github.io/Wallpaper-Vault/](https://wallpapervault-website.onrender.com)) · [Download](https://github.com/Klobay/Wallpaper-Vault/releases/latest) · [Report a bug](https://github.com/Klobay/Wallpaper-Vault/issues)

<br>

<img src="docs/preview.png" alt="Wallpaper Vault interface" width="860">

</div>

<br>

## What it does

Wallpaper Vault is a small desktop app for people who collect wallpapers and are tired of digging through Downloads. Put everything in folders, pick what you want, and apply it. It runs on Windows and uses the native desktop wallpaper and lock screen APIs, so there is no background hack involved.

- **Folders.** Create, rename (double-click) and delete folders. Move images between them, or drag files into the window to add them.
- **One click to apply.** Select an image and hit *set wallpaper*, or just double-click it.
- **Multi-monitor.** The app draws your monitor layout. Apply one image to all screens, target a single monitor, or give each monitor a different image. It rescans when you plug in or remove a display.
- **Slideshow.** Choose an interval of 1, 5, 10, 15, 30 or 60 minutes, then shuffle or play in order. The slideshow keeps running from the system tray after you close the window.
- **Lock screen.** Set the lock screen from any image, or let the slideshow update it together with the desktop.
- **Its own library.** Imported images are copied into the app's storage together with thumbnails, so moving or deleting the originals never breaks a folder.
- **Tray controls.** Open the app, skip to the next wallpaper, stop the slideshow or quit from the tray menu.
- **Single instance.** Launching it twice just brings the existing window forward.

Supported formats: `jpg`, `jpeg`, `png`, `bmp`.

## Download

Grab the latest build from the [Releases page](https://github.com/Klobay/Wallpaper-Vault/releases/latest).

| Version | Description |
| --- | --- |
| **Portable** | A single `.exe`. Run it from anywhere, nothing is installed. |
| **Installer** | A standard setup that adds the app to your Start menu. |

> Windows only. Per-monitor wallpaper and lock screen control use Windows APIs through PowerShell.

If Windows SmartScreen warns about an unknown publisher, choose **More info** and then **Run anyway**. The app is not code-signed.

## Using it

1. Click **+ new folder** and name it.
2. Open the folder and click **+ add images**, or drag image files into the window.
3. Click images to select them. Use **select all** to grab the whole folder.
4. With one image selected, click **set wallpaper** or **lock screen**.
5. With several selected, pick an interval, choose shuffle, and click **▶ slideshow**.

When you have more than one monitor, use the **apply to** panel on the left to choose where wallpapers go. With *each monitor different*, every screen receives the next image from your selection.

| Action | How |
| --- | --- |
| Set wallpaper | Double-click an image |
| Rename a folder | Double-click its name |
| Deselect everything | `Esc` |
| Add images | Drag and drop into an open folder |
| Skip to next wallpaper | Slideshow panel or tray menu |

## Build from source

You need [Node.js](https://nodejs.org/) and Windows to use all features.

```bash
git clone https://github.com/Klobay/Wallpaper-Vault.git
cd Wallpaper-Vault
npm install
npm start
```

To produce the Windows builds:

```bash
npm run dist
```

The output lands in `dist/`. The build is configured in the `build` section of `package.json`, and `electron-builder` handles packaging.

## How it works

| File | Role |
| --- | --- |
| `main.js` | Main process. Library and database, slideshow timer, tray, and the PowerShell calls that talk to `IDesktopWallpaper` (per-monitor wallpaper) and the WinRT `LockScreen` API. |
| `preload.js` | Exposes a small, isolated bridge between the window and the main process. |
| `index.html` | The whole interface, including the dithered animated background. |

Your data lives in the app's user data folder: a `library/` directory with the imported images, a `thumbs/` directory with previews, and a `db.json` file with folders and slideshow settings.

## Contributing

Issues and pull requests are welcome. If you report a bug, include your Windows version and how many monitors you use.

## License

Released under the [MIT License](LICENSE). Made by [Merqace](https://github.com/Klobay).
