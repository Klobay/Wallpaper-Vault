//! Stand-in for systems other than Windows. The whole app runs, but the desktop is left alone.
//!
//! `VAULT_DISPLAYS=2560x1440+0+0,1080x1920+2560+0` pretends to have those displays.

use super::{Backend, Monitor};
use crate::model::Fit;
use std::path::{Path, PathBuf};

pub const REAL: bool = false;

pub struct Preview;

pub fn backend() -> Result<Box<dyn Backend>, String> {
    Ok(Box::new(Preview))
}

impl Backend for Preview {
    fn monitors(&mut self) -> Result<Vec<Monitor>, String> {
        let spec = std::env::var("VAULT_DISPLAYS").unwrap_or_else(|_| "1920x1080+0+0".into());
        Ok(spec
            .split(',')
            .enumerate()
            .filter_map(|(i, s)| {
                let n: Vec<i32> = s.split(['x', '+']).filter_map(|n| n.trim().parse().ok()).collect();
                let [w, h, x, y] = n[..] else { return None };
                Some(Monitor { id: format!("preview-{i}"), x, y, w, h })
            })
            .collect())
    }
    fn set(&mut self, _: &[(Option<String>, PathBuf)], _: Fit) -> Result<(), String> {
        Ok(())
    }
    fn set_fit(&mut self, _: Fit) -> Result<(), String> {
        Ok(())
    }
    fn set_lock(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
}

pub fn claim_single_instance() -> bool {
    true
}
pub fn autostart() -> bool {
    false
}
pub fn set_autostart(_: bool) -> Result<(), String> {
    Err("Starting with the system only works on Windows.".into())
}
pub fn reveal(path: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
}
pub fn open_dir(path: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
pub fn system_fonts() -> Vec<PathBuf> {
    vec!["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into()]
}

pub struct Tray;
impl Tray {
    pub fn new(_: &std::sync::Arc<crate::core::Core>, _: &eframe::egui::Context) -> Option<Tray> {
        None
    }
    pub fn sync(&mut self, _: bool, _: bool, _: Option<&str>) {}
}
