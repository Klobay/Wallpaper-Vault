//! Loads pictures off the interface thread and keeps their textures.

use crate::model::Id;
use crate::store::{self, Store};
use eframe::egui::{ColorImage, Context, TextureFilter, TextureHandle, TextureOptions};
use image::{DynamicImage, RgbImage};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

const KEEP: usize = 300;
const FULL: u32 = 2560;

pub enum Pic {
    Ready(TextureHandle),
    Loading,
    Broken,
}

type Queue = Arc<(Mutex<Vec<(Id, PathBuf)>>, Condvar)>;

pub struct Media {
    ctx: Context,
    queue: Queue,
    thumbs_rx: Receiver<(Id, Option<ColorImage>)>,
    thumbs: HashMap<Id, (TextureHandle, u64)>,
    waiting: HashSet<Id>,
    broken: HashSet<Id>,
    frame: u64,
    full_tx: Sender<(Id, Result<RgbImage, String>)>,
    full_rx: Receiver<(Id, Result<RgbImage, String>)>,
    full: Option<Full>,
}

struct Full {
    id: Id,
    /// None while loading, then the picture at no more than `FULL` pixels a side.
    got: Option<Result<(Arc<RgbImage>, TextureHandle), String>>,
}

pub fn smooth() -> TextureOptions {
    TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR }
}

pub fn color_image(i: &RgbImage) -> ColorImage {
    ColorImage::from_rgb([i.width() as usize, i.height() as usize], i.as_raw())
}

impl Media {
    pub fn new(ctx: &Context, store: PathBuf) -> Self {
        let queue: Queue = Default::default();
        let (tx, thumbs_rx) = channel();
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4));
        for _ in 0..threads {
            let (queue, tx, ctx, root) = (queue.clone(), tx.clone(), ctx.clone(), store.clone());
            std::thread::spawn(move || {
                let Ok(store) = Store::open(root) else { return };
                loop {
                    let (id, file) = {
                        let mut q = queue.0.lock().unwrap();
                        loop {
                            // newest request first: that is what is on screen now
                            match q.pop() {
                                Some(x) => break x,
                                None => q = queue.1.wait(q).unwrap(),
                            }
                        }
                    };
                    let img = store.load_thumb(&id, &file).ok().map(|i| color_image(&i.to_rgb8()));
                    if tx.send((id, img)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        let (full_tx, full_rx) = channel();
        Media {
            ctx: ctx.clone(),
            queue,
            thumbs_rx,
            thumbs: HashMap::new(),
            waiting: HashSet::new(),
            broken: HashSet::new(),
            frame: 0,
            full_tx,
            full_rx,
            full: None,
        }
    }

    pub fn begin(&mut self) {
        self.frame += 1;
        while let Ok((id, img)) = self.thumbs_rx.try_recv() {
            self.waiting.remove(&id);
            match img {
                Some(i) => {
                    let t = self.ctx.load_texture(&id, i, smooth());
                    self.thumbs.insert(id, (t, self.frame));
                }
                None => {
                    self.broken.insert(id);
                }
            }
        }
        while let Ok((id, r)) = self.full_rx.try_recv() {
            if let Some(f) = self.full.as_mut().filter(|f| f.id == id) {
                f.got = Some(r.map(|i| {
                    let t = self.ctx.load_texture("full", color_image(&i), smooth());
                    (Arc::new(i), t)
                }));
            }
        }
        if self.thumbs.len() > KEEP {
            let mut ages: Vec<u64> = self.thumbs.values().map(|t| t.1).collect();
            ages.sort_unstable();
            let cut = ages[self.thumbs.len() - KEEP].min(self.frame - 1);
            self.thumbs.retain(|_, t| t.1 >= cut);
        }
    }

    pub fn thumb(&mut self, id: &str, file: &std::path::Path) -> Pic {
        if let Some(t) = self.thumbs.get_mut(id) {
            t.1 = self.frame;
            return Pic::Ready(t.0.clone());
        }
        if self.broken.contains(id) {
            return Pic::Broken;
        }
        if self.waiting.insert(id.to_string()) {
            self.queue.0.lock().unwrap().push((id.to_string(), file.to_path_buf()));
            self.queue.1.notify_one();
        }
        Pic::Loading
    }

    /// The large version. Only one is kept at a time.
    pub fn full(&mut self, id: &str, file: &std::path::Path) -> Option<Result<(Arc<RgbImage>, TextureHandle), String>> {
        if self.full.as_ref().is_none_or(|f| f.id != id) {
            self.full = Some(Full { id: id.to_string(), got: None });
            let (id, file, tx, ctx) = (id.to_string(), file.to_path_buf(), self.full_tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let r = store::load(&file).map(|i| {
                    let small = i.width().max(i.height()) <= FULL;
                    (if small { i } else { DynamicImage::thumbnail(&i, FULL, FULL) }).to_rgb8()
                });
                let _ = tx.send((id, r));
                ctx.request_repaint();
            });
        }
        self.full.as_ref().and_then(|f| f.got.clone())
    }

    pub fn forget_full(&mut self) {
        self.full = None;
    }
}
