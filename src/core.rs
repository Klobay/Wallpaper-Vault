//! Shared state and the two background threads.
//!
//! The *engine* owns the operating system backend and the slideshow clock. The *worker* does slow
//! file work (importing, dithering). The interface only ever reads snapshots and sends commands,
//! so nothing here can freeze the window, and the slideshow runs whether or not it is visible.

use crate::dither::{self, Recipe};
use crate::model::*;
use crate::platform::{Backend, Monitor};
use crate::show;
use crate::store::{self, ImportError, Store};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub enum Cmd {
    Save,
    Apply(Vec<Id>),
    Lock(Id),
    Fit,
    Rescan,
    Next,
    Back,
    Quit(Sender<()>),
}

pub enum Job {
    /// Files and directories. Loose files go to `folder`, a directory becomes its own folder.
    Import { folder: Option<Id>, paths: Vec<PathBuf> },
    Dither { id: Id, recipe: Recipe },
    Inspect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub text: String,
    pub undo: bool,
}

#[derive(Clone, Default)]
pub struct Live {
    pub monitors: Vec<Monitor>,
    pub notices: Vec<Notice>,
    /// What the worker is doing: label, done, total.
    pub job: Option<(String, usize, usize)>,
    /// Newest folder made by an import, so the window can open it.
    pub open: Option<Id>,
}

pub struct Core {
    vault: Mutex<Arc<Vault>>,
    live: Mutex<Live>,
    undo: Mutex<Vec<Removed>>,
    pub store: Store,
    engine: Sender<Cmd>,
    worker: Sender<Job>,
    wake: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn many(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

impl Core {
    pub fn start(store: Store, make: impl FnMut() -> Result<Box<dyn Backend>, String> + Send + 'static) -> Arc<Core> {
        store.empty_trash();
        let (vault, warn) = store.load_vault();
        let (engine, erx) = channel();
        let (worker, wrx) = channel();
        let core = Arc::new(Core {
            vault: Mutex::new(Arc::new(vault)),
            live: Mutex::default(),
            undo: Mutex::default(),
            store,
            engine,
            worker,
            wake: OnceLock::new(),
        });
        if let Some(w) = warn {
            core.notify(w);
        }
        let (a, b) = (core.clone(), core.clone());
        std::thread::spawn(move || Engine::new(a, Box::new(make)).run(erx));
        std::thread::spawn(move || b.work(wrx));
        core.job(Job::Inspect);
        core
    }

    /// Called whenever there is something new to draw.
    pub fn on_change(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake.set(Box::new(f));
    }
    fn wake(&self) {
        if let Some(f) = self.wake.get() {
            f();
        }
    }

    pub fn vault(&self) -> Arc<Vault> {
        lock(&self.vault).clone()
    }
    pub fn live(&self) -> Live {
        lock(&self.live).clone()
    }
    pub fn take_notices(&self) -> Vec<Notice> {
        std::mem::take(&mut lock(&self.live).notices)
    }
    pub fn take_open(&self) -> Option<Id> {
        lock(&self.live).open.take()
    }
    pub fn notify(&self, text: impl Into<String>) {
        lock(&self.live).notices.push(Notice { text: text.into(), undo: false });
        self.wake();
    }

    pub fn edit<R>(&self, f: impl FnOnce(&mut Vault) -> R) -> R {
        let r = f(Arc::make_mut(&mut *lock(&self.vault)));
        self.send(Cmd::Save);
        self.wake();
        r
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.engine.send(c);
    }
    pub fn job(&self, j: Job) {
        let _ = self.worker.send(j);
    }

    /// Saves and clears the trash. Safe to call more than once.
    pub fn quit(&self) {
        let (tx, rx) = channel();
        self.send(Cmd::Quit(tx));
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }

    /* ---- things the interface can ask for ---- */

    fn removed(&self, r: Removed, text: String) {
        for i in r.images() {
            self.store.discard(i);
        }
        lock(&self.undo).push(r);
        lock(&self.live).notices.push(Notice { text, undo: true });
        self.wake();
    }

    pub fn delete_images(&self, ids: &HashSet<Id>) {
        let r = self.edit(|v| v.remove_images(ids));
        let n = r.images().len();
        if n > 0 {
            self.removed(r, format!("Deleted {}", many(n, "wallpaper")));
        }
    }
    pub fn delete_folder(&self, id: &str) {
        if let Some(r) = self.edit(|v| v.remove_folder(id)) {
            let Removed::Folder(_, f) = &r else { return };
            let text = format!("Deleted {} and {}", f.name, many(f.items.len(), "wallpaper"));
            self.removed(r, text);
        }
    }
    pub fn undo(&self) {
        let Some(r) = lock(&self.undo).pop() else { return };
        for i in r.images() {
            self.store.recover(i);
        }
        let n = r.images().len();
        self.edit(|v| v.restore(r));
        self.notify(format!("Restored {}", many(n, "wallpaper")));
    }

    pub fn start_show(&self, new: Show) {
        self.edit(|v| v.show = Show { on: true, paused: false, bag: vec![], history: vec![], next_at: 0, ..new });
    }
    pub fn stop_show(&self) {
        self.edit(|v| v.show.on = false);
    }
    pub fn pause_show(&self, paused: bool) {
        self.edit(|v| {
            v.show.paused = paused;
            if !paused {
                v.show.next_at = now() + v.show.minutes as u64 * 60;
            }
        });
    }

    /* ---- worker thread ---- */

    fn progress(&self, p: Option<(String, usize, usize)>) {
        lock(&self.live).job = p;
        self.wake();
    }

    fn work(&self, rx: Receiver<Job>) {
        for job in rx {
            match job {
                Job::Import { folder, paths } => self.import(folder, paths),
                Job::Dither { id, recipe } => self.make_dither(&id, recipe),
                Job::Inspect => {
                    let todo: Vec<Image> = self.vault().images().filter(|i| i.hash.is_empty() && i.w == 0).cloned().collect();
                    for mut i in todo {
                        self.store.inspect(&mut i);
                        self.edit(|v| {
                            if let Some(x) = v.find_mut(&i.id) {
                                (x.w, x.h, x.bytes, x.added, x.hash) = (i.w, i.h, i.bytes, i.added, i.hash.clone());
                            }
                        });
                    }
                }
            }
            self.progress(None);
        }
    }

    fn import(&self, folder: Option<Id>, paths: Vec<PathBuf>) {
        self.progress(Some(("Looking for images".into(), 0, 0)));
        // (destination, files); None is the shared "Unsorted" folder
        let mut plan: Vec<(Result<Option<Id>, String>, Vec<PathBuf>)> = vec![(Ok(folder), vec![])];
        let (mut skipped, mut dup) = (0, 0);
        for p in paths {
            if p.is_dir() {
                let name = p.file_name().map_or("Imported".into(), |n| n.to_string_lossy().into_owned());
                plan.push((Err(name), store::images_in(&p)));
            } else if store::is_image(&p) {
                plan[0].1.push(p);
            } else {
                skipped += 1;
            }
        }
        let total: usize = plan.iter().map(|p| p.1.len()).sum();
        let (mut done, mut added, mut why) = (0, 0, None);
        for (to, files) in plan.into_iter().filter(|p| !p.1.is_empty()) {
            let fid = match to {
                Ok(Some(id)) => id,
                Ok(None) => {
                    let v = self.vault();
                    let have = v.folders.iter().find(|f| f.name == "Unsorted").map(|f| f.id.clone());
                    have.unwrap_or_else(|| self.edit(|v| v.add_folder("Unsorted")))
                }
                Err(name) => self.edit(|v| v.add_folder(&name)),
            };
            lock(&self.live).open = Some(fid.clone());
            for f in files {
                self.progress(Some(("Adding images".into(), done, total)));
                done += 1;
                let v = self.vault();
                let known = |h: &str| v.folder(&fid).is_some_and(|f| f.items.iter().any(|i| i.hash == h));
                match self.store.import(&f, known) {
                    Ok(img) => {
                        added += 1;
                        self.edit(|v| {
                            // deleted while importing: keep the image, do not lose it silently
                            let to = if v.folder(&fid).is_some() { fid.clone() } else { v.add_folder("Restored") };
                            v.folder_mut(&to).unwrap().items.push(img)
                        });
                    }
                    Err(ImportError::Duplicate) => dup += 1,
                    Err(ImportError::Failed(e)) => {
                        skipped += 1;
                        why = Some(format!("{}: {e}", f.file_name().unwrap_or_default().to_string_lossy()));
                    }
                }
            }
        }
        let mut msg = if added > 0 { format!("Added {}", many(added, "wallpaper")) } else { "Nothing new to add".into() };
        if dup > 0 {
            msg += &format!(", {dup} already in the folder");
        }
        if skipped > 0 {
            msg += &format!(", {} could not be read", many(skipped, "file"));
        }
        if let Some(w) = why {
            msg += &format!(" ({w})");
        }
        self.notify(msg);
    }

    fn make_dither(&self, id: &str, recipe: Recipe) {
        self.progress(Some(("Dithering".into(), 0, 0)));
        let v = self.vault();
        let Some((folder, img)) = v.folders.iter().find_map(|f| f.items.iter().find(|i| i.id == id).map(|i| (f.id.clone(), i)))
        else {
            return;
        };
        let made = store::load(&img.file).and_then(|src| {
            let out = dither::render(&src.to_rgb8(), &recipe);
            self.store.add_made(&out.into(), format!("{} dithered", img.name))
        });
        match made {
            Ok(new) => {
                let name = new.name.clone();
                let ok = self.edit(|v| v.folder_mut(&folder).map(|f| f.items.push(new.clone())).is_some());
                if ok {
                    self.notify(format!("Saved {name}"));
                } else {
                    self.store.discard(&new);
                }
            }
            Err(e) => self.notify(format!("Could not dither {}: {e}", img.name)),
        }
    }
}

/* ---- engine thread ---- */

type Make = Box<dyn FnMut() -> Result<Box<dyn Backend>, String>>;

struct Engine {
    core: Arc<Core>,
    make: Make,
    /// Dropped after a failure and made again: Explorer may not be up yet at sign-in, and can restart.
    os: Option<Box<dyn Backend>>,
    warned: bool,
    rng: show::Rng,
    dirty: bool,
    scanned: u64,
    save_failed: bool,
}

impl Engine {
    fn new(core: Arc<Core>, make: Make) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Engine { core, make, os: None, warned: false, rng: show::Rng::new(seed), dirty: false, scanned: 0, save_failed: false }
    }

    fn os(&mut self) -> Result<&mut Box<dyn Backend>, String> {
        if self.os.is_none() {
            self.os = Some((self.make)()?);
        }
        self.os.as_mut().ok_or_else(String::new)
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        self.watch();
        loop {
            let first = rx.recv_timeout(self.nap());
            if let Err(RecvTimeoutError::Disconnected) = first {
                return;
            }
            let mut quit = None;
            for c in first.into_iter().chain(rx.try_iter()) {
                match c {
                    Cmd::Quit(tx) => quit = Some(tx),
                    c => self.handle(c),
                }
            }
            if quit.is_none() {
                self.clock();
            }
            self.flush();
            if let Some(tx) = quit {
                self.core.store.empty_trash();
                let _ = tx.send(());
            }
        }
    }

    /// Never sleeps long: the wall clock jumps when the computer wakes up, and displays come and go.
    fn nap(&self) -> Duration {
        let s = &self.core.vault().show;
        let wait = if s.on && !s.paused { s.next_at.saturating_sub(now()).clamp(1, 15) } else { 15 };
        Duration::from_secs(wait)
    }

    fn flush(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let r = self.core.store.save(&self.core.vault());
        if let Err(e) = &r
            && !self.save_failed
        {
            self.core.notify(format!("Could not save the library: {e}"));
        }
        self.save_failed = r.is_err();
        self.dirty = r.is_err();
    }

    fn handle(&mut self, c: Cmd) {
        let r = match c {
            Cmd::Save => {
                self.dirty = true;
                Ok(())
            }
            Cmd::Apply(ids) => self.apply(&ids).map(|_| {
                let v = self.core.vault();
                let what = match (&ids[..], show::wanted(&v.target, v.fit, &self.core.live().monitors)) {
                    ([one], _) | ([one, ..], 1) => v.find(one).map_or(String::new(), |i| i.name.clone()),
                    _ => "a wallpaper on each display".into(),
                };
                self.core.notify(format!("Set {what}"));
            }),
            Cmd::Lock(id) => self.set_lock(&id).map(|_| self.core.notify("Lock screen set")),
            Cmd::Fit => {
                let fit = self.core.vault().fit;
                self.os().and_then(|o| o.set_fit(fit))
            }
            Cmd::Rescan => {
                self.scan().map(|_| self.core.notify(format!("Found {}", many(self.core.live().monitors.len(), "display"))))
            }
            Cmd::Next => self.step(false),
            Cmd::Back => self.step(true),
            Cmd::Quit(_) => Ok(()),
        };
        if let Err(e) = r {
            self.core.notify(e);
            // Finds out soon whether the connection to the desktop is still good.
            self.scanned = 0;
        }
    }

    fn scan(&mut self) -> Result<(), String> {
        self.scanned = now();
        match self.os().and_then(|o| o.monitors()) {
            Ok(m) => {
                let changed = lock(&self.core.live).monitors != m;
                if changed {
                    lock(&self.core.live).monitors = m;
                    self.core.wake();
                }
                self.warned = false;
                Ok(())
            }
            Err(e) => {
                self.os = None;
                Err(e)
            }
        }
    }

    /// Keeps the list of displays current. Reports a failure once, not every 15 seconds.
    fn watch(&mut self) {
        if now().saturating_sub(self.scanned) < 15 {
            return;
        }
        if let Err(e) = self.scan()
            && !std::mem::replace(&mut self.warned, true)
        {
            self.core.notify(e);
        }
    }

    fn clock(&mut self) {
        self.watch();
        let s = &self.core.vault().show;
        if s.on
            && !s.paused
            && now() >= s.next_at
            && let Err(e) = self.step(false)
        {
            self.core.notify(e);
        }
    }

    /// Moves the slideshow. Images whose file has vanished are skipped instead of stopping it.
    fn step(&mut self, back: bool) -> Result<(), String> {
        let v = self.core.vault();
        let mons = self.core.live().monitors;
        let mut s = v.show.clone();
        if !s.on {
            return Ok(());
        }
        let n = show::wanted(&v.target, v.fit, &mons);
        let usable = |id: &str| v.find(id).is_some_and(|i| i.file.exists());
        let ids = if back {
            match show::back(&mut s, usable) {
                Some(ids) => ids,
                None => return Ok(()),
            }
        } else {
            let pool: Vec<Id> = show::pool(&v, &s.source).into_iter().filter(|i| usable(i)).collect();
            if pool.is_empty() {
                self.core.edit(|v| v.show.on = false);
                return Err("Slideshow stopped: it has no images left.".into());
            }
            show::advance(&mut s, &pool, n, &mut self.rng)
        };
        let next_at = now() + s.minutes.max(1) as u64 * 60;
        self.core.edit(|v| {
            // only the fields this thread owns, in case the show was edited meanwhile
            (v.show.bag, v.show.history, v.show.next_at) = (s.bag, s.history, next_at);
        });
        self.apply(&ids)?;
        if s.lock {
            self.set_lock(&ids[0])?;
        }
        Ok(())
    }

    fn file(&self, id: &str) -> Result<PathBuf, String> {
        let v = self.core.vault();
        let i = v.find(id).ok_or("That wallpaper is no longer in the library.")?;
        if i.file.exists() { Ok(i.file.clone()) } else { Err(format!("The file for {} is missing.", i.name)) }
    }

    fn apply(&mut self, ids: &[Id]) -> Result<(), String> {
        let v = self.core.vault();
        let mons = self.core.live().monitors;
        let plan = show::plan(&v.target, v.fit, &mons, ids);
        let jobs = plan.iter().map(|(m, id)| Ok((m.clone(), self.file(id)?))).collect::<Result<Vec<_>, String>>()?;
        self.os()?.set(&jobs, v.fit)?;
        self.core.edit(|v| {
            for (m, id) in plan {
                match m {
                    Some(m) => drop(v.screens.insert(m, id)),
                    None => v.screens.extend(mons.iter().map(|m| (m.id.clone(), id.clone()))),
                }
            }
        });
        Ok(())
    }

    fn set_lock(&mut self, id: &str) -> Result<(), String> {
        let f = self.file(id)?;
        self.os()?.set_lock(&f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::{picture, temp};
    use std::time::Instant;

    type Log = Arc<Mutex<Vec<(Option<String>, PathBuf)>>>;
    struct Fake(Log);
    impl Backend for Fake {
        fn monitors(&mut self) -> Result<Vec<Monitor>, String> {
            Ok((0..2).map(|i| Monitor { id: format!("m{i}"), x: i * 100, y: 0, w: 100, h: 60 }).collect())
        }
        fn set(&mut self, jobs: &[(Option<String>, PathBuf)], _: Fit) -> Result<(), String> {
            lock(&self.0).extend(jobs.iter().cloned());
            Ok(())
        }
        fn set_fit(&mut self, _: Fit) -> Result<(), String> {
            Ok(())
        }
        fn set_lock(&mut self, _: &std::path::Path) -> Result<(), String> {
            Err("no lock screen here".into())
        }
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(20), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn setup(tag: &str) -> (Arc<Core>, Log) {
        let log = Log::default();
        let l = log.clone();
        let core = Core::start(temp(tag), move || Ok(Box::new(Fake(l.clone()))));
        until("displays", || core.live().monitors.len() == 2);
        (core, log)
    }

    fn fill(core: &Core, n: u32) -> Vec<Id> {
        let dir = core.store.root.join("My Pictures");
        std::fs::create_dir_all(dir.join("deeper")).unwrap();
        for k in 0..n {
            picture(&dir.join(if k % 2 == 0 { "deeper" } else { "" }), &format!("{k}.png"), 50 + k, 40);
        }
        std::fs::write(dir.join("broken.png"), "x").unwrap();
        core.job(Job::Import { folder: None, paths: vec![dir] });
        until("import", || core.live().notices.iter().any(|x| x.text.starts_with("Added")));
        core.vault().images().map(|i| i.id.clone()).collect()
    }

    #[test]
    fn importing_a_directory_makes_a_folder_and_reports_problems() {
        let (core, _) = setup("dir");
        assert_eq!(fill(&core, 4).len(), 4);
        let v = core.vault();
        assert_eq!(v.folders[0].name, "My Pictures");
        let n = core.take_notices().pop().unwrap().text;
        assert!(n.contains("Added 4 wallpapers") && n.contains("1 file could not be read"), "{n}");
        // again into the same folder: all duplicates
        let paths = store::images_in(&core.store.root.join("My Pictures"));
        core.job(Job::Import { folder: Some(v.folders[0].id.clone()), paths });
        until("second import", || core.live().notices.iter().any(|x| x.text.contains("4 already in the folder")));
        assert_eq!(core.vault().images().count(), 4);
        core.quit();
        std::fs::remove_dir_all(&core.store.root).unwrap();
    }

    #[test]
    fn slideshow_runs_steps_back_and_survives_restart() {
        let (core, log) = setup("show");
        let ids = fill(&core, 4);
        core.edit(|v| v.target = Target::Each);
        core.start_show(Show { minutes: 5, ..Default::default() });
        until("first change", || lock(&log).len() == 2);
        let v = core.vault();
        assert_ne!(v.screens["m0"], v.screens["m1"]);
        assert!(v.show.next_at > now() + 290);
        core.send(Cmd::Next);
        until("next", || lock(&log).len() == 4);
        core.send(Cmd::Back);
        until("back", || lock(&log).len() == 6);
        let seen = lock(&log).clone();
        assert_eq!(seen[4..], seen[..2]);
        core.quit();

        let saved = Store::open(core.store.root.clone()).unwrap().load_vault().0;
        assert!(saved.show.on);
        assert_eq!(saved.screens, core.vault().screens);

        // delete everything: the show stops by itself
        core.delete_images(&ids.into_iter().collect());
        core.send(Cmd::Next);
        until("stop", || !core.vault().show.on);
        core.undo();
        assert_eq!(core.vault().images().count(), 4);
        assert!(core.vault().images().all(|i| i.file.exists()));
        core.quit();
        std::fs::remove_dir_all(&core.store.root).unwrap();
    }

    #[test]
    fn failures_reach_the_user() {
        let (core, log) = setup("fail");
        let ids = fill(&core, 1);
        core.take_notices();
        core.send(Cmd::Lock(ids[0].clone()));
        until("lock error", || core.live().notices.iter().any(|n| n.text.contains("no lock screen")));
        std::fs::remove_file(&core.vault().find(&ids[0]).unwrap().file).unwrap();
        core.send(Cmd::Apply(ids));
        until("missing file", || core.live().notices.iter().any(|n| n.text.contains("missing")));
        assert!(lock(&log).is_empty());
        core.quit();
        std::fs::remove_dir_all(&core.store.root).unwrap();
    }

    #[test]
    fn desktop_that_is_not_ready_is_tried_again() {
        let mut tries = 0;
        let core = Core::start(temp("late"), move || {
            tries += 1;
            if tries < 3 { Err("desktop is busy".into()) } else { Ok(Box::new(Fake(Log::default()))) }
        });
        let said = |s: &str| core.live().notices.iter().filter(|n| n.text.contains(s)).count();
        until("first error", || said("busy") == 1);
        core.send(Cmd::Rescan);
        until("second error keeps its text", || said("busy") == 2);
        core.send(Cmd::Rescan);
        until("recovery", || said("Found 2 displays") == 1);
        core.quit();
        std::fs::remove_dir_all(&core.store.root).unwrap();
    }

    #[test]
    fn dither_saves_a_copy_next_to_the_original() {
        let (core, _) = setup("dither");
        let ids = fill(&core, 1);
        core.job(Job::Dither { id: ids[0].clone(), recipe: Recipe::default() });
        until("dither", || core.vault().images().count() == 2);
        let v = core.vault();
        let new = &v.folders[0].items[1];
        assert_eq!((new.name.as_str(), new.w, new.h), ("0 dithered", 50, 40));
        core.quit();
        std::fs::remove_dir_all(&core.store.root).unwrap();
    }
}
