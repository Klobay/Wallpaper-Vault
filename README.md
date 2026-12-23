<div align="center">

<img src="docs/icon.png" width="96" alt="Wallpaper Vault icon">

# Wallpaper Vault

**Keep your wallpapers in folders, set one per display, and run a slideshow from the tray.**

[![Download](https://img.shields.io/github/v/release/Klobay/Wallpaper-Vault?style=for-the-badge&label=download&color=ffffff&labelColor=0b0b0b)](https://github.com/Klobay/Wallpaper-Vault/releases/latest)
[![License](https://img.shields.io/github/license/Klobay/Wallpaper-Vault?style=for-the-badge&color=3a3a3a&labelColor=0b0b0b)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows-3a3a3a?style=for-the-badge&labelColor=0b0b0b)
![Rust](https://img.shields.io/badge/rust-native-3a3a3a?style=for-the-badge&labelColor=0b0b0b)

[Website](https://wallpapervault-website.onrender.com) · [Download](https://github.com/Klobay/Wallpaper-Vault/releases/latest) · [Report a bug](https://github.com/Klobay/Wallpaper-Vault/issues)

<br>

<img src="docs/preview.png" alt="Wallpaper Vault interface" width="860">

</div>

<br>

## What it does

Wallpaper Vault is a small Windows app for people who collect wallpapers and are tired of digging through Downloads. Put everything in folders, pick what you want, and apply it. It is a single native program written in Rust, with no browser inside.

- **Library.** Imported images are copied into the app's own storage, so moving or deleting the originals never breaks a folder. Exact duplicates are skipped.
- **Folders, favorites, search and sorting.** Drag images onto a folder to move them. Drop a whole directory on the window to import it as a folder.
- **Several displays.** The app draws your layout with the wallpaper each display is showing. Use one image everywhere, a different one on each display, or only one display. Six fits: fill, fit, stretch, center, tile and span.
- **Large view.** See an image big, or exactly as it will be cropped on a given display.
- **Slideshow.** From one minute to one day, shuffled without repeats or in order, from a folder, your favorites, everything or a selection. Pause, go back, skip. It keeps running from the tray after you close the window.
- **Dither.** Turn any wallpaper into 1-bit or limited-color pixel art and save it as a copy.
- **Lock screen.** Set it from any image, or let the slideshow change it together with the desktop.
- **Undo.** Deleted wallpapers and folders come back with `Ctrl+Z` until you quit.
- **Looks.** Five color schemes and four interface sizes. The dithered backdrop takes on the color of the wallpaper you are using, and can be set to stand still.

Supported formats: `jpg`, `jpeg`, `jfif`, `png`, `bmp`, `webp`, `gif` (first frame).

## Download

Grab the latest build from the [Releases page](https://github.com/Klobay/Wallpaper-Vault/releases/latest).

| Version | Description |
| --- | --- |
| **Portable** | A single `.exe`. Run it from anywhere, nothing is installed. |
| **Installer** | Adds the app to your Start menu. Installs for your user only, no administrator rights needed. |

If Windows SmartScreen warns about an unknown publisher, choose **More info** and then **Run anyway**. The app is not code-signed.

### Coming from version 1

Quit and uninstall version 1 first, then install version 2. Your folders, images and slideshow settings are picked up on the first start. The old `db.json` is left as it was.

## Shortcuts

| Key | Action |
| --- | --- |
| `Enter` or double-click | Set wallpaper |
| `Space` | View large |
| `S` | Favorite |
| `D` | Dither |
| `F2` | Rename |
| `Del` | Delete |
| `Ctrl+Z` | Undo delete |
| `Ctrl+A` | Select all |
| `Ctrl+F` | Search |
| `Ctrl+N` | New folder |
| Arrow keys | Move the selection, with `Shift` to extend it |
| `Esc` | Close or deselect |

## Build from source

You need [Rust](https://rustup.rs/) 1.95 or newer, and [NSIS](https://nsis.sourceforge.io/) if you want the installer.

```bash
git clone https://github.com/Klobay/Wallpaper-Vault.git
cd Wallpaper-Vault
cargo test
cargo build --release
```

The portable app is `target/release/wallpaper-vault.exe`. To make the installer, create a `dist` folder and run `makensis installer.nsi`.

On Linux the app also builds and runs, as a preview for working on the interface: it does everything except change the desktop. Set `VAULT_DIR` to use a separate library and `VAULT_DISPLAYS=1920x1080+0+0,1080x1920+1920+0` to pretend to have displays.

## How it works

| Path | Role |
| --- | --- |
| `src/model.rs` | Folders, images, settings, undo, and reading version 1 databases |
| `src/show.rs` | Which image comes next, and on which display |
| `src/store.rs` | Files on disk: import, thumbnails, trash, saving |
| `src/dither.rs` | Palettes and dithering |
| `src/core.rs` | The background threads: slideshow clock, desktop changes, imports |
| `src/platform/` | `IDesktopWallpaper`, the WinRT lock screen, tray, start with Windows |
| `src/ui/` | The interface, drawn with [egui](https://github.com/emilk/egui) |
| `installer.nsi` | The installer |

Your data lives in `%APPDATA%\wallpaper-vault`: `library/` with the images, `thumbs/` with previews, and `vault.json` with folders and settings.

## Contributing

Issues and pull requests are welcome. If you report a bug, include your Windows version and how many displays you use.

## License

Released under the [MIT License](LICENSE). Made by [Merqace](https://github.com/Klobay). The bundled typefaces, JetBrains Mono and Silkscreen, are under the SIL Open Font License, see [assets/FONT-LICENSES.txt](assets/FONT-LICENSES.txt).
