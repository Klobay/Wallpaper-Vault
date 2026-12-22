//! Everything that talks to the operating system.

use crate::model::Fit;
use std::path::PathBuf;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod preview;
#[cfg(not(windows))]
pub use self::preview::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Lives on the engine thread. COM objects never cross threads.
pub trait Backend {
    fn monitors(&mut self) -> Result<Vec<Monitor>, String>;
    /// `None` as the display means all of them.
    fn set(&mut self, jobs: &[(Option<String>, PathBuf)], fit: Fit) -> Result<(), String>;
    fn set_fit(&mut self, fit: Fit) -> Result<(), String>;
    fn set_lock(&mut self, file: &std::path::Path) -> Result<(), String>;
}
