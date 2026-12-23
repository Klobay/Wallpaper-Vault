//! Wallpaper through `IDesktopWallpaper`, lock screen through WinRT, both called directly.

use super::{Backend, Monitor};
use crate::core::{Cmd, Core};
use crate::model::Fit;
use eframe::egui::{Context, ViewportCommand};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper,
    IDesktopWallpaper,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
use windows::core::{HSTRING, PCWSTR, w};

pub const REAL: bool = true;

pub struct Desktop(IDesktopWallpaper);

fn say(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| match e.message().trim() {
        "" => format!("{what} (error {:#010x})", e.code().0),
        m => format!("{what}: {m}"),
    }
}

pub fn backend() -> Result<Box<dyn Backend>, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let d = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).map_err(say("Windows wallpaper service is unavailable"))?;
        Ok(Box::new(Desktop(d)))
    }
}

fn position(fit: Fit) -> DESKTOP_WALLPAPER_POSITION {
    match fit {
        Fit::Fill => DWPOS_FILL,
        Fit::Fit => DWPOS_FIT,
        Fit::Stretch => DWPOS_STRETCH,
        Fit::Center => DWPOS_CENTER,
        Fit::Tile => DWPOS_TILE,
        Fit::Span => DWPOS_SPAN,
    }
}

impl Backend for Desktop {
    fn monitors(&mut self) -> Result<Vec<Monitor>, String> {
        let oops = say("Could not read the displays");
        let mut out = vec![];
        unsafe {
            for i in 0..self.0.GetMonitorDevicePathCount().map_err(&oops)? {
                let Ok(p) = self.0.GetMonitorDevicePathAt(i) else { continue };
                let id = p.to_string().unwrap_or_default();
                // Fails for displays Windows remembers but that are not attached.
                let rect = self.0.GetMonitorRECT(PCWSTR(p.0));
                CoTaskMemFree(Some(p.0 as _));
                let Ok(r) = rect else { continue };
                if !id.is_empty() && r.right > r.left && r.bottom > r.top {
                    out.push(Monitor { id, x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top });
                }
            }
        }
        out.sort_by_key(|m| (m.x, m.y));
        Ok(out)
    }

    fn set(&mut self, jobs: &[(Option<String>, PathBuf)], fit: Fit) -> Result<(), String> {
        self.set_fit(fit)?;
        for (mon, file) in jobs {
            let file = HSTRING::from(file.as_path());
            let mon = mon.as_ref().map(HSTRING::from);
            let mon = mon.as_ref().map_or(PCWSTR::null(), |m| PCWSTR(m.as_ptr()));
            unsafe { self.0.SetWallpaper(mon, &file) }.map_err(say("Could not set the wallpaper"))?;
        }
        Ok(())
    }

    fn set_fit(&mut self, fit: Fit) -> Result<(), String> {
        unsafe { self.0.SetPosition(position(fit)) }.map_err(say("Could not change the fit"))
    }

    fn set_lock(&mut self, file: &Path) -> Result<(), String> {
        let run = || {
            let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
            LockScreen::SetImageFileAsync(&f)?.join()
        };
        run().map_err(say("Could not set the lock screen"))
    }
}

/// True for the first copy. A second copy brings the first one's window forward and gets false.
pub fn claim_single_instance() -> bool {
    unsafe {
        // Leaked on purpose: the mutex must live as long as the process.
        let Ok(_mutex) = CreateMutexW(None, false, w!("WallpaperVault.SingleInstance")) else { return true };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(win) = FindWindowW(w!("Window Class"), w!("Wallpaper Vault")) {
            let _ = ShowWindow(win, if IsIconic(win).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(win);
        }
        false
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Wallpaper Vault");

fn run_command() -> Option<String> {
    Some(format!("\"{}\" --hidden", std::env::current_exe().ok()?.display()))
}

/// Only counts if the entry points at this exe, so a moved portable copy shows as off.
pub fn autostart() -> bool {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)) };
    let text = String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]);
    r == ERROR_SUCCESS && Some(text.trim_end_matches('\0')) == run_command().as_deref()
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let r = unsafe {
        if on {
            let cmd = HSTRING::from(run_command().ok_or("Could not find the app's own path")?);
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(cmd.as_ptr() as _), (cmd.len() as u32 + 1) * 2)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if r == ERROR_SUCCESS { Ok(()) } else { Err(format!("Windows refused the change (error {}).", r.0)) }
}

pub fn reveal(path: &Path) {
    // explorer parses its own command line, so the quotes have to be exactly here
    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
}
pub fn open_dir(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// Fonts for names in scripts the bundled pixel fonts do not cover.
pub fn system_fonts() -> Vec<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    ["segoeui.ttf", "YuGothM.ttc", "msyh.ttc", "malgun.ttf"].map(|f| dir.join(f)).into()
}

/* ---- tray icon ---- */

pub struct Tray {
    icon: TrayIcon,
    next: MenuItem,
    pause: MenuItem,
    stop: MenuItem,
    shown: Option<(bool, bool, Option<String>)>,
}

thread_local! {
    /// A handle for the Quit entry, which has to remove the icon before the process ends.
    static ICON: std::cell::RefCell<Option<TrayIcon>> = const { std::cell::RefCell::new(None) };
}

fn show_window(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

impl Tray {
    pub fn new(core: &Arc<Core>, ctx: &Context) -> Option<Tray> {
        let open = MenuItem::with_id("open", "Open", true, None);
        let next = MenuItem::with_id("next", "Next wallpaper", false, None);
        let pause = MenuItem::with_id("pause", "Pause slideshow", false, None);
        let stop = MenuItem::with_id("stop", "Stop slideshow", false, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);
        let menu = Menu::new();
        let line = [PredefinedMenuItem::separator(), PredefinedMenuItem::separator()];
        menu.append_items(&[&open, &line[0], &next, &pause, &stop, &line[1], &quit]).ok()?;

        let art = image::load_from_memory(include_bytes!("../../assets/icon.png")).ok()?.thumbnail(32, 32).to_rgba8();
        let art = tray_icon::Icon::from_rgba(art.to_vec(), art.width(), art.height()).ok()?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Wallpaper Vault")
            .with_icon(art)
            .build()
            .ok()?;
        ICON.set(Some(icon.clone()));

        // These run on the interface thread, from the system's message loop, so they also
        // work while the window is hidden.
        let c = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_window(&c);
            }
        }));
        let (c, core) = (ctx.clone(), core.clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| match e.id().as_ref() {
            "open" => show_window(&c),
            "next" => core.send(Cmd::Next),
            "pause" => core.pause_show(!core.vault().show.paused),
            "stop" => core.stop_show(),
            "quit" => {
                core.quit();
                ICON.with_borrow(|i| i.as_ref().map(|i| i.set_visible(false).ok()));
                std::process::exit(0);
            }
            _ => {}
        })));
        Some(Tray { icon, next, pause, stop, shown: None })
    }

    pub fn sync(&mut self, on: bool, paused: bool, now: Option<&str>) {
        let want = Some((on, paused, now.map(str::to_string)));
        if self.shown == want {
            return;
        }
        self.shown = want;
        for i in [&self.next, &self.pause, &self.stop] {
            i.set_enabled(on);
        }
        self.pause.set_text(if paused { "Resume slideshow" } else { "Pause slideshow" });
        let tip = match (on, paused, now) {
            (true, false, Some(n)) => format!("Wallpaper Vault\nShowing {}", n.chars().take(60).collect::<String>()),
            (true, true, _) => "Wallpaper Vault\nSlideshow paused".into(),
            _ => "Wallpaper Vault".into(),
        };
        let _ = self.icon.set_tooltip(Some(tip));
    }
}
