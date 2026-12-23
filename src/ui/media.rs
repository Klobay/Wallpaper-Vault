//! Loads pictures off the interface thread and keeps their textures.

use crate::model::Id;
use crate::store::{self, Store};
use eframe::egui::{Color32, ColorImage, Context, TextureFilter, TextureHandle, TextureOptions};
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
    moods: HashMap<Id, Color32>,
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

/// Average color, counting vivid pixels most, brought up to full brightness.
fn mood(i: &ColorImage) -> Color32 {
    let mut sum = [1.0f32; 3];
    for c in i.pixels().iter().step_by(7) {
        let c = [c.r(), c.g(), c.b()].map(f32::from);
        let (hi, lo) = (c.iter().copied().fold(0.0, f32::max), c.iter().copied().fold(255.0, f32::min));
        let weight = (hi - lo) / 255.0 + 0.02;
        (0..3).for_each(|k| sum[k] += c[k] * weight);
    }
    let k = 235.0 / sum.iter().copied().fold(1.0, f32::max);
    let [r, g, b] = sum.map(|v| (v * k) as u8);
    Color32::from_rgb(r, g, b)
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
            moods: HashMap::new(),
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
                    self.moods.insert(id.clone(), mood(&i));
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

    /// The color a picture is remembered by, once its thumbnail has loaded.
    pub fn mood(&mut self, id: &str, file: &std::path::Path) -> Option<Color32> {
        if !self.moods.contains_key(id) {
            self.thumb(id, file);
        }
        self.moods.get(id).copied()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mood_follows_the_vivid_part() {
        let mut px = vec![Color32::from_gray(90); 700];
        px.extend(vec![Color32::from_rgb(120, 10, 20); 300]);
        let c = mood(&ColorImage::new([100, 10], px));
        assert!(c.r() > 200 && c.g() < 140 && c.b() < 140, "{c:?}");
        let grey = mood(&ColorImage::new([10, 10], vec![Color32::BLACK; 100]));
        assert_eq!((grey.r(), grey.g()), (grey.g(), grey.b()));
    }
}
