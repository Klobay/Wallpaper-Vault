//! The library itself: folders, images and settings, plus the pure operations on them.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Id = String;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn new_id() -> Id {
    static N: AtomicU32 = AtomicU32::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{t:x}{:03x}", N.fetch_add(1, Ordering::Relaxed) & 0xfff)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub id: Id,
    pub file: PathBuf,
    pub name: String,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub fav: bool,
    /// Content fingerprint, used to skip duplicates on import.
    #[serde(default)]
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: Id,
    pub name: String,
    pub items: Vec<Image>,
}

/// Which displays a wallpaper goes to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Target {
    #[default]
    All,
    Each,
    One(String),
}

impl From<String> for Target {
    fn from(s: String) -> Self {
        match s.as_str() {
            "all" | "" => Target::All,
            "each" => Target::Each,
            _ => Target::One(s),
        }
    }
}
impl From<Target> for String {
    fn from(t: Target) -> Self {
        match t {
            Target::All => "all".into(),
            Target::Each => "each".into(),
            Target::One(s) => s,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
    Tile,
    Span,
}

impl Fit {
    pub const ALL: [Fit; 6] = [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center, Fit::Tile, Fit::Span];
    pub fn label(self) -> &'static str {
        match self {
            Fit::Fill => "Fill",
            Fit::Fit => "Fit",
            Fit::Stretch => "Stretch",
            Fit::Center => "Center",
            Fit::Tile => "Tile",
            Fit::Span => "Span all",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    All,
    Favorites,
    Folder(Id),
    Picked(Vec<Id>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub on: bool,
    pub paused: bool,
    pub source: Source,
    pub minutes: u32,
    pub shuffle: bool,
    pub lock: bool,
    /// Unix time of the next change.
    pub next_at: u64,
    /// Images not shown yet in this shuffle round.
    pub bag: Vec<Id>,
    /// What was shown, newest last. One entry per change, one id per display.
    pub history: Vec<Vec<Id>>,
}

impl Default for Show {
    fn default() -> Self {
        Show {
            on: false,
            paused: false,
            source: Source::All,
            minutes: 10,
            shuffle: true,
            lock: false,
            next_at: 0,
            bag: vec![],
            history: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Name,
    Largest,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Newest, Sort::Oldest, Sort::Name, Sort::Largest];
    pub fn label(self) -> &'static str {
        match self {
            Sort::Newest => "Newest",
            Sort::Oldest => "Oldest",
            Sort::Name => "Name",
            Sort::Largest => "Largest",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub zoom: u32,
    pub sort: Sort,
    /// Closing the window while a slideshow runs keeps it going in the tray.
    pub tray: bool,
    /// The dither pattern behind the window's cards moves.
    pub motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: "night".into(), zoom: 100, sort: Sort::Newest, tray: true, motion: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vault {
    pub folders: Vec<Folder>,
    pub target: Target,
    pub fit: Fit,
    pub show: Show,
    pub settings: Settings,
    /// Display id to the image it is showing.
    pub screens: BTreeMap<String, Id>,
}

/// Something that was deleted, with enough detail to put it back.
#[derive(Clone, Debug)]
pub enum Removed {
    Images(Vec<(Id, usize, Image)>),
    Folder(usize, Folder),
}

impl Removed {
    pub fn images(&self) -> Vec<&Image> {
        match self {
            Removed::Images(v) => v.iter().map(|x| &x.2).collect(),
            Removed::Folder(_, f) => f.items.iter().collect(),
        }
    }
}

impl Vault {
    pub fn images(&self) -> impl Iterator<Item = &Image> {
        self.folders.iter().flat_map(|f| f.items.iter())
    }
    pub fn find(&self, id: &str) -> Option<&Image> {
        self.images().find(|i| i.id == id)
    }
    pub fn find_mut(&mut self, id: &str) -> Option<&mut Image> {
        self.folders.iter_mut().flat_map(|f| f.items.iter_mut()).find(|i| i.id == id)
    }
    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }
    pub fn folder_mut(&mut self, id: &str) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    /// Adds a folder. A name already in use gets a number, so two folders never look the same.
    pub fn add_folder(&mut self, name: &str) -> Id {
        let id = new_id();
        let name = self.free_name(name, None);
        self.folders.push(Folder { id: id.clone(), name, items: vec![] });
        id
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) {
        if name.trim().is_empty() {
            return;
        }
        let name = self.free_name(name, Some(id));
        if let Some(f) = self.folder_mut(id) {
            f.name = name;
        }
    }

    fn free_name(&self, name: &str, except: Option<&str>) -> String {
        let name = match name.trim() {
            "" => "Untitled",
            n => n,
        };
        let taken = |n: &str| self.folders.iter().any(|f| Some(f.id.as_str()) != except && f.name.eq_ignore_ascii_case(n));
        if !taken(name) {
            return name.to_string();
        }
        (2..).map(|k| format!("{name} {k}")).find(|n| !taken(n)).unwrap()
    }

    pub fn remove_images(&mut self, ids: &HashSet<Id>) -> Removed {
        let mut out = vec![];
        for f in &mut self.folders {
            for (at, img) in std::mem::take(&mut f.items).into_iter().enumerate() {
                if ids.contains(&img.id) {
                    out.push((f.id.clone(), at, img));
                } else {
                    f.items.push(img);
                }
            }
        }
        Removed::Images(out)
    }

    pub fn remove_folder(&mut self, id: &str) -> Option<Removed> {
        let at = self.folders.iter().position(|f| f.id == id)?;
        Some(Removed::Folder(at, self.folders.remove(at)))
    }

    pub fn restore(&mut self, r: Removed) {
        match r {
            Removed::Folder(at, f) => self.folders.insert(at.min(self.folders.len()), f),
            Removed::Images(v) => {
                let mut lost: Option<Id> = None;
                for (fid, at, img) in v {
                    // The folder may have been deleted since; never lose the image.
                    let fid = if self.folder(&fid).is_some() {
                        fid
                    } else {
                        lost.get_or_insert_with(|| self.add_folder("Restored")).clone()
                    };
                    let items = &mut self.folder_mut(&fid).unwrap().items;
                    items.insert(at.min(items.len()), img);
                }
            }
        }
    }

    pub fn move_images(&mut self, ids: &HashSet<Id>, to: &str) -> usize {
        if self.folder(to).is_none() {
            return 0;
        }
        let mut moved = vec![];
        for f in self.folders.iter_mut().filter(|f| f.id != to) {
            let (go, stay) = std::mem::take(&mut f.items).into_iter().partition(|i| ids.contains(&i.id));
            f.items = stay;
            moved.extend::<Vec<Image>>(go);
        }
        let n = moved.len();
        self.folder_mut(to).unwrap().items.extend(moved);
        n
    }
}

/* ---- version 1 (Electron) database ---- */

#[derive(Deserialize)]
struct V1 {
    #[serde(default)]
    folders: Vec<Folder>,
    #[serde(default)]
    target: Target,
    #[serde(default)]
    ss: V1Show,
}

#[derive(Deserialize, Default)]
struct V1Show {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    ids: Vec<Id>,
    min: Option<u32>,
    shuffle: Option<bool>,
    lock: Option<bool>,
}

/// Reads the `db.json` written by version 1.
pub fn from_v1(json: &str) -> serde_json::Result<Vault> {
    let v: V1 = serde_json::from_str(json)?;
    let on = v.ss.active && !v.ss.ids.is_empty();
    Ok(Vault {
        folders: v.folders,
        target: v.target,
        show: Show {
            on,
            source: if on { Source::Picked(v.ss.ids) } else { Source::All },
            minutes: v.ss.min.unwrap_or(10).max(1),
            shuffle: v.ss.shuffle.unwrap_or(true),
            lock: v.ss.lock.unwrap_or(false),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> Vault {
        let mut v = Vault::default();
        for (n, ids) in [("Night", vec!["a", "b", "c"]), ("Sea", vec!["d", "e"])] {
            let f = v.add_folder(n);
            v.folder_mut(&f).unwrap().items =
                ids.iter().map(|i| Image { id: i.to_string(), name: i.to_string(), ..Default::default() }).collect();
        }
        v
    }
    pub fn set(ids: &[&str]) -> HashSet<Id> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn delete_and_undo_restores_exact_order() {
        let mut v = sample();
        let before = v.folders.clone();
        let r = v.remove_images(&set(&["a", "c", "e"]));
        assert_eq!(r.images().len(), 3);
        assert_eq!(v.images().count(), 2);
        v.restore(r);
        assert_eq!(v.folders, before);

        let id = v.folders[0].id.clone();
        let r = v.remove_folder(&id).unwrap();
        v.restore(r);
        assert_eq!(v.folders, before);
    }

    #[test]
    fn undo_after_folder_is_gone_keeps_the_images() {
        let mut v = sample();
        let r = v.remove_images(&set(&["a", "b"]));
        let id = v.folders[0].id.clone();
        v.remove_folder(&id);
        v.restore(r);
        assert!(v.find("a").is_some() && v.find("b").is_some());
        assert_eq!(v.folders.iter().filter(|f| f.name.starts_with("Restored")).count(), 1);
    }

    #[test]
    fn move_ignores_unknown_target_and_same_folder() {
        let mut v = sample();
        assert_eq!(v.move_images(&set(&["a"]), "nope"), 0);
        assert_eq!(v.images().count(), 5);
        let sea = v.folders[1].id.clone();
        assert_eq!(v.move_images(&set(&["a", "d"]), &sea), 1);
        assert_eq!(v.folders[1].items.len(), 3);
    }

    #[test]
    fn folder_names_stay_unique() {
        let mut v = sample();
        v.add_folder("night");
        assert_eq!(v.folders[2].name, "night 2");
        let id = v.folders[0].id.clone();
        v.rename_folder(&id, "Night");
        assert_eq!(v.folders[0].name, "Night");
        v.rename_folder(&id, "  ");
        assert_eq!(v.folders[0].name, "Night");
    }

    #[test]
    fn reads_version_1_database() {
        let v = from_v1(
            r#"{"folders":[{"id":"f","name":"anime","items":[{"id":"i","file":"C:\\x\\i.png","name":"sakura"}]}],
            "target":"\\\\?\\DISPLAY#1","ss":{"active":true,"ids":["i"],"min":30,"shuffle":false,"lock":true,"cur":null,"idx":0}}"#,
        )
        .unwrap();
        assert_eq!(v.folders[0].items[0].name, "sakura");
        assert_eq!(v.target, Target::One("\\\\?\\DISPLAY#1".into()));
        assert!(v.show.on && v.show.lock && !v.show.shuffle);
        assert_eq!(v.show.minutes, 30);
        // and it survives the new format
        let again: Vault = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert_eq!(again, v);
        // the smallest file version 1 ever wrote
        assert!(from_v1(r#"{"folders":[]}"#).is_ok());
    }
}
