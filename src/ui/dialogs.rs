//! Settings, slideshow setup, dithering and renaming.

use super::deck::every;
use super::media::color_image;
use super::theme::*;
use super::widgets::*;
use super::{App, Dialog, Frame};
use crate::core::Job;
use crate::dither::{self, COLORS, Pattern, Recipe};
use crate::model::{Id, *};
use crate::platform;
use crate::show;
use eframe::egui::{self, *};
use image::RgbImage;
use image::imageops::{self, FilterType};

const MINUTES: [u32; 13] = [1, 2, 5, 10, 15, 20, 30, 45, 60, 120, 240, 480, 1440];
const ZOOMS: [u32; 4] = [100, 125, 150, 200];

pub struct Studio {
    id: Id,
    recipe: Recipe,
    made: Option<(Recipe, TextureHandle)>,
}

impl Studio {
    pub fn new(id: &str, recipe: Recipe) -> Self {
        Studio { id: id.to_string(), recipe, made: None }
    }

    /// Same number of dither pixels as the saved file would have, as far as the source allows.
    fn preview(&mut self, ctx: &Context, src: &RgbImage, full: u32) -> &TextureHandle {
        if self.made.as_ref().is_none_or(|m| m.0 != self.recipe) {
            let k = (full.max(1).div_ceil(self.recipe.pixel) as f32 / src.width() as f32).min(1.0);
            let dim = |v: u32| ((v as f32 * k).round() as u32).max(1);
            let small = imageops::resize(src, dim(src.width()), dim(src.height()), FilterType::Triangle);
            let out = dither::dither(&small, &self.recipe);
            let opt = TextureOptions { magnification: TextureFilter::Nearest, ..super::media::smooth() };
            self.made = Some((self.recipe, ctx.load_texture("dither", color_image(&out), opt)));
        }
        &self.made.as_ref().unwrap().1
    }
}

impl App {
    pub(super) fn dialogs(&mut self, ctx: &Context, f: &Frame) {
        let Some(mut d) = self.dialog.take() else { return };
        let close = match &mut d {
            Dialog::Settings { autostart } => self.settings(ctx, f, autostart),
            Dialog::Show(s) => self.show_setup(ctx, f, s),
            Dialog::Dither(s) => self.studio(ctx, f, s),
            Dialog::Rename { id, name } => self.rename(ctx, id, name),
        };
        if !close {
            self.dialog = Some(d);
        } else if self.viewing.is_none() {
            self.media.forget_full();
        }
    }

    fn settings(&mut self, ctx: &Context, f: &Frame, autostart: &mut bool) -> bool {
        let set = &f.v.settings;
        dialog(ctx, "Settings", 540.0, |ui| {
            let s = skin();
            row(ui, "Colors", |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for t in &THEMES {
                    let on = t.key == set.theme;
                    let (r, resp) = ui.allocate_exact_size(vec2(68.0, 64.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t.name));
                    let p = ui.painter();
                    let b = Rect::from_min_size(r.min, vec2(68.0, 44.0));
                    fill(p, b, t.paper);
                    for (i, level) in [2, 5, 8, 12].into_iter().enumerate() {
                        let x = b.min.x + 6.0 + i as f32 * 14.0;
                        dots(p, Rect::from_min_max(pos2(x, b.min.y + 6.0), pos2(x + 14.0, b.max.y - 6.0)), level, t.ink);
                    }
                    let hot = resp.hovered() || resp.has_focus();
                    outline(p, b, if on { 3.0 } else if hot { 2.0 } else { 1.0 }, if on || hot { s.ink } else { s.mid });
                    let c = if on { s.ink } else { s.mid };
                    text(p, pos2(b.center().x, r.max.y - 8.0), Align2::CENTER_CENTER, t.name, s.font(), c, 68.0);
                    if resp.clicked() {
                        self.core.edit(|v| v.settings.theme = t.key.into());
                    }
                }
            });
            row(ui, "Size", |ui| {
                let now = ZOOMS.iter().position(|z| *z == set.zoom).unwrap_or(0);
                if let Some(i) = segments(ui, now, &["100%", "125%", "150%", "200%"]) {
                    self.core.edit(|v| v.settings.zoom = ZOOMS[i]);
                }
            });
            row(ui, "Background", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut tray = set.tray;
                    if checkbox(ui, &mut tray, "Keep a slideshow running after closing").clicked() {
                        self.core.edit(|v| v.settings.tray = tray);
                    }
                    let mut on = *autostart;
                    if checkbox(ui, &mut on, "Start with Windows, in the tray").clicked() {
                        match platform::set_autostart(on) {
                            Ok(()) => *autostart = on,
                            Err(e) => self.core.notify(e),
                        }
                    }
                });
            });
            row(ui, "Library", |ui| {
                if btn("Open library folder").show(ui).clicked() {
                    platform::open_dir(&self.core.store.root);
                }
            });
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            hline(ui.painter(), r.x_range(), r.min.y);
            ui.add_space(4.0);
            let keys = [
                ("Enter", "Set wallpaper"),
                ("Space", "View large"),
                ("S", "Favorite"),
                ("D", "Dither"),
                ("F2", "Rename"),
                ("Del", "Delete"),
                ("Ctrl+A", "Select all"),
                ("Ctrl+F", "Search"),
                ("Ctrl+N", "New folder"),
                ("Ctrl+Z", "Undo delete"),
            ];
            let half = ui.available_width() / 2.0;
            for pair in keys.chunks(2) {
                let (r, _) = ui.allocate_exact_size(vec2(half * 2.0, 14.0), Sense::hover());
                for (i, (k, what)) in pair.iter().enumerate() {
                    let x = r.min.x + half * i as f32;
                    text(ui.painter(), pos2(x, r.center().y), Align2::LEFT_CENTER, k, s.font(), s.ink, 60.0);
                    text(ui.painter(), pos2(x + 64.0, r.center().y), Align2::LEFT_CENTER, what, s.font(), s.mid, half - 64.0);
                }
            }
            ui.add_space(4.0);
            note(ui, concat!("Wallpaper Vault ", env!("CARGO_PKG_VERSION")));
        })
        .1
    }

    fn show_setup(&mut self, ctx: &Context, f: &Frame, d: &mut Show) -> bool {
        let v = &f.v;
        let mut start = false;
        let mut cancel = false;
        let title = if v.show.on { "Edit slideshow" } else { "Start slideshow" };
        let (_, close) = dialog(ctx, title, 440.0, |ui| {
            let mut names = vec![];
            let mut sources = vec![];
            if let Source::Picked(ids) = &d.source {
                names.push(format!("{} picked images", ids.len()));
                sources.push(d.source.clone());
            }
            names.push("All wallpapers".into());
            sources.push(Source::All);
            names.push("Favorites".into());
            sources.push(Source::Favorites);
            for fo in &v.folders {
                names.push(fo.name.clone());
                sources.push(Source::Folder(fo.id.clone()));
            }
            let n = show::pool(v, &d.source).len();
            row(ui, "Images from", |ui| {
                let now = sources.iter().position(|s| *s == d.source).unwrap_or(0);
                if let Some(i) = select(ui, "Images from", now, &names, 250.0) {
                    d.source = sources[i].clone();
                }
            });
            row(ui, "Change every", |ui| {
                let (lo, hi) = (d.minutes <= MINUTES[0], d.minutes >= MINUTES[MINUTES.len() - 1]);
                match stepper(ui, "time", &every(d.minutes), 110.0, lo, hi) {
                    1 => d.minutes = *MINUTES.iter().find(|m| **m > d.minutes).unwrap_or(&d.minutes),
                    -1 => d.minutes = *MINUTES.iter().rev().find(|m| **m < d.minutes).unwrap_or(&d.minutes),
                    _ => {}
                }
            });
            row(ui, "Order", |ui| {
                if let Some(i) = segments(ui, !d.shuffle as usize, &["Shuffle", "In order"]) {
                    d.shuffle = i == 0;
                }
            });
            row(ui, "Lock screen", |ui| {
                checkbox(ui, &mut d.lock, "Change it too");
            });
            ui.add_space(2.0);
            let tell = match n {
                0 => "There is nothing in there yet. Pick another source.".into(),
                1 => "Only one image, so the wallpaper will not change.".to_string(),
                n => {
                    let per = show::wanted(&v.target, v.fit, &f.mons) as u32;
                    let round = (n as u32).div_ceil(per) * d.minutes;
                    format!("{n} images. Every one is shown within {}.", rough(round))
                }
            };
            note(ui, &tell);
            ui.add_space(2.0);
            footer(ui, |ui| {
                let label = if v.show.on { "Save and restart" } else { "Start slideshow" };
                start = btn(label).primary().enabled(n > 0).show(ui).clicked();
                cancel = btn("Cancel").show(ui).clicked();
            });
        });
        if start {
            self.core.start_show(d.clone());
        }
        close || start || cancel
    }

    fn studio(&mut self, ctx: &Context, f: &Frame, d: &mut Studio) -> bool {
        let Some(img) = f.v.find(&d.id) else { return true };
        let src = self.media.full(&img.id, &img.file);
        let mut save = false;
        let mut cancel = false;
        let mut cropped = false;
        let room = ctx.content_rect();
        let width = (room.width() - 80.0).min(860.0);
        let (_, close) = dialog(ctx, "Dither", width, |ui| {
            let s = skin();
            let side = 236.0;
            let h = 340.0f32.min(room.height() - 190.0).max(230.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - side - 16.0, h), Sense::hover());
                dots(ui.painter(), r, 2, s.ink);
                match &src {
                    Some(Ok((rgb, _))) => {
                        let t = d.preview(ctx, rgb, img.w);
                        // Whole steps only: any other scale turns the pattern into moire.
                        let ppp = ui.pixels_per_point();
                        let sz = t.resolution_vec2() / ppp;
                        let k = (r.width() / sz.x).min(r.height() / sz.y).floor().max(1.0);
                        let at = snap_rect(ui.painter(), Rect::from_center_size(r.center(), sz * k));
                        cropped = !r.expand(1.0).contains_rect(at);
                        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                        ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).image(t.id(), at, uv, Color32::WHITE);
                    }
                    Some(Err(_)) => {
                        text(ui.painter(), r.center(), Align2::CENTER_CENTER, "This file is missing or damaged", s.font(), s.ink, 300.0);
                    }
                    None => {
                        text(ui.painter(), r.center(), Align2::CENTER_CENTER, "Loading", s.font(), s.ink, 300.0);
                    }
                }
                outline(ui.painter(), r, 1.0, s.ink);

                ui.vertical(|ui| {
                    ui.set_width(side);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let head = |ui: &mut Ui, t: &str| {
                        let (r, _) = ui.allocate_exact_size(vec2(side, 16.0), Sense::hover());
                        text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, t, s.font(), s.mid, side);
                    };
                    head(ui, "Colors");
                    let names: Vec<String> = COLORS.iter().map(|c| c.label().to_string()).collect();
                    let now = COLORS.iter().position(|c| *c == d.recipe.colors).unwrap_or(0);
                    if let Some(i) = select(ui, "Colors", now, &names, side) {
                        d.recipe.colors = COLORS[i];
                    }
                    ui.add_space(4.0);
                    head(ui, "Pattern");
                    let labels = Pattern::ALL.map(|p| p.label());
                    let now = Pattern::ALL.iter().position(|p| *p == d.recipe.pattern).unwrap_or(0);
                    if let Some(i) = segments(ui, now, &labels) {
                        d.recipe.pattern = Pattern::ALL[i];
                    }
                    ui.add_space(4.0);
                    head(ui, "Pixel size");
                    let p = d.recipe.pixel;
                    match stepper(ui, "pixel size", &p.to_string(), 80.0, p <= 1, p >= 24) {
                        1 => d.recipe.pixel += if p >= 8 { 4 } else { 1 },
                        -1 => d.recipe.pixel -= if p > 8 { 4 } else { 1 },
                        _ => {}
                    }
                    ui.add_space(4.0);
                    head(ui, "Contrast");
                    let c = d.recipe.contrast;
                    d.recipe.contrast += stepper(ui, "contrast", &format!("{c:+}"), 80.0, c <= -5, c >= 5);
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 190.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, H), Sense::hover());
                let t = if cropped { "Showing the middle at full detail. Saves the whole image." } else { "The original stays." };
                text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, t, s.font(), s.mid, w);
                footer(ui, |ui| {
                    save = btn("Save a copy").primary().enabled(matches!(src, Some(Ok(_)))).show(ui).clicked();
                    cancel = btn("Cancel").show(ui).clicked();
                });
            });
        });
        if save {
            self.core.job(Job::Dither { id: d.id.clone(), recipe: d.recipe });
        }
        close || save || cancel
    }

    fn rename(&mut self, ctx: &Context, id: &str, name: &mut String) -> bool {
        let fid = egui::Id::unique("rename");
        let mut ok = false;
        let mut cancel = false;
        let (_, close) = dialog(ctx, "Rename wallpaper", 380.0, |ui| {
            let r = field(ui, fid, name, "Name", ui.available_width(), None);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                ok = true;
            } else if !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            footer(ui, |ui| {
                ok |= btn("Rename").primary().enabled(!name.trim().is_empty()).show(ui).clicked();
                cancel = btn("Cancel").show(ui).clicked();
            });
        });
        let new = name.trim();
        if ok && !new.is_empty() {
            self.core.edit(|v| {
                if let Some(i) = v.find_mut(id) {
                    i.name = new.to_string();
                }
            });
        }
        close || ok || cancel
    }
}

fn rough(m: u32) -> String {
    match m {
        0..=90 => every(m),
        91..=2880 => format!("{} hours", (m + 30) / 60),
        _ => format!("{} days", (m + 720) / 1440),
    }
}
