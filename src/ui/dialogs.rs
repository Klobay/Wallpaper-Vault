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
        dialog(ctx, "settings", 560.0, |ui| {
            let s = skin();
            row(ui, "colors", |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for t in &THEMES {
                    let on = t.key == set.theme;
                    let (r, resp) = ui.allocate_exact_size(vec2(68.0, 64.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, t.name));
                    let p = ui.painter();
                    let b = Rect::from_min_size(r.min, vec2(68.0, 42.0));
                    fill(p, b, 8, t.paper);
                    dots(p, b, 8, 3, t.ink.gamma_multiply(0.35));
                    let c = Rect::from_center_size(b.center(), vec2(44.0, 22.0));
                    panel(p, c, 5, t.paper.lerp_to_gamma(t.ink, 0.06), t.paper.lerp_to_gamma(t.ink, 0.25));
                    fill(p, Rect::from_min_size(c.min + vec2(6.0, 6.0), vec2(20.0, 3.0)), 1, t.ink);
                    fill(p, Rect::from_min_size(c.min + vec2(6.0, 13.0), vec2(30.0, 3.0)), 1, t.mid);
                    let hot = resp.hovered() || resp.has_focus();
                    outline(p, b, 8, if on { 2.0 } else { 1.0 }, if on || hot { s.ink } else { s.edge });
                    let c = if on { s.ink } else { s.mid };
                    text(p, pos2(b.center().x, r.max.y - 9.0), Align2::CENTER_CENTER, t.name, s.small(), c, 68.0);
                    if resp.clicked() {
                        self.core.edit(|v| v.settings.theme = t.key.into());
                    }
                }
            });
            row(ui, "size", |ui| {
                let now = ZOOMS.iter().position(|z| *z == set.zoom).unwrap_or(0);
                if let Some(i) = segments(ui, now, &["100%", "125%", "150%", "200%"]) {
                    self.core.edit(|v| v.settings.zoom = ZOOMS[i]);
                }
            });
            row(ui, "background", |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut tray = set.tray;
                    if checkbox(ui, &mut tray, "keep a slideshow running after closing").clicked() {
                        self.core.edit(|v| v.settings.tray = tray);
                    }
                    let mut motion = set.motion;
                    if checkbox(ui, &mut motion, "moving pattern behind the cards").clicked() {
                        self.core.edit(|v| v.settings.motion = motion);
                    }
                    let mut on = *autostart;
                    if checkbox(ui, &mut on, "start with Windows, in the tray").clicked() {
                        match platform::set_autostart(on) {
                            Ok(()) => *autostart = on,
                            Err(e) => self.core.notify(e),
                        }
                    }
                });
            });
            row(ui, "library", |ui| {
                if btn("open library folder").show(ui).clicked() {
                    platform::open_dir(&self.core.store.root);
                }
            });
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            hline(ui.painter(), r.x_range(), r.min.y);
            ui.add_space(4.0);
            let keys = [
                ("Enter", "set wallpaper"),
                ("Space", "view large"),
                ("S", "favorite"),
                ("D", "dither"),
                ("F2", "rename"),
                ("Del", "delete"),
                ("Ctrl+A", "select all"),
                ("Ctrl+F", "search"),
                ("Ctrl+N", "new folder"),
                ("Ctrl+Z", "undo delete"),
            ];
            let half = ui.available_width() / 2.0;
            for pair in keys.chunks(2) {
                let (r, _) = ui.allocate_exact_size(vec2(half * 2.0, 15.0), Sense::hover());
                for (i, (k, what)) in pair.iter().enumerate() {
                    let x = r.min.x + half * i as f32;
                    text(ui.painter(), pos2(x, r.center().y), Align2::LEFT_CENTER, k, s.font(), s.ink, 60.0);
                    text(ui.painter(), pos2(x + 68.0, r.center().y), Align2::LEFT_CENTER, what, s.italic(), s.mid, half - 68.0);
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
        let title = if v.show.on { "edit slideshow" } else { "start slideshow" };
        let (_, close) = dialog(ctx, title, 460.0, |ui| {
            let mut names = vec![];
            let mut sources = vec![];
            if let Source::Picked(ids) = &d.source {
                names.push(format!("{} picked images", ids.len()));
                sources.push(d.source.clone());
            }
            names.push("all wallpapers".into());
            sources.push(Source::All);
            names.push("favorites".into());
            sources.push(Source::Favorites);
            for fo in &v.folders {
                names.push(fo.name.clone());
                sources.push(Source::Folder(fo.id.clone()));
            }
            let n = show::pool(v, &d.source).len();
            row(ui, "images from", |ui| {
                let now = sources.iter().position(|s| *s == d.source).unwrap_or(0);
                if let Some(i) = select(ui, "images from", now, &names, 270.0) {
                    d.source = sources[i].clone();
                }
            });
            row(ui, "change every", |ui| {
                let (lo, hi) = (d.minutes <= MINUTES[0], d.minutes >= MINUTES[MINUTES.len() - 1]);
                match stepper(ui, "time", &every(d.minutes), 130.0, lo, hi) {
                    1 => d.minutes = *MINUTES.iter().find(|m| **m > d.minutes).unwrap_or(&d.minutes),
                    -1 => d.minutes = *MINUTES.iter().rev().find(|m| **m < d.minutes).unwrap_or(&d.minutes),
                    _ => {}
                }
            });
            row(ui, "order", |ui| {
                if let Some(i) = segments(ui, !d.shuffle as usize, &["shuffle", "in order"]) {
                    d.shuffle = i == 0;
                }
            });
            row(ui, "lock screen", |ui| {
                checkbox(ui, &mut d.lock, "change it too");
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
                let label = if v.show.on { "save and restart" } else { "start slideshow" };
                start = btn(label).primary().enabled(n > 0).show(ui).clicked();
                cancel = btn("cancel").show(ui).clicked();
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
        let (_, close) = dialog(ctx, "dither", width, |ui| {
            let s = skin();
            let side = 252.0;
            let h = 330.0f32.min(room.height() - 200.0).max(300.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - side - 16.0, h), Sense::hover());
                fill(ui.painter(), r, 0, s.paper);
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
                        text(ui.painter(), r.center(), Align2::CENTER_CENTER, "this file is missing or damaged", s.font(), s.ink, 300.0);
                    }
                    None => {
                        text(ui.painter(), r.center(), Align2::CENTER_CENTER, "loading", s.font(), s.ink, 300.0);
                    }
                }
                outline(ui.painter(), r, 0, 1.0, s.edge);

                ui.vertical(|ui| {
                    ui.set_width(side);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let head = |ui: &mut Ui, t: &str| {
                        let (r, _) = ui.allocate_exact_size(vec2(side, 16.0), Sense::hover());
                        text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, t, s.italic(), s.mid, side);
                    };
                    head(ui, "colors");
                    let names: Vec<String> = COLORS.iter().map(|c| c.label().to_lowercase()).collect();
                    let now = COLORS.iter().position(|c| *c == d.recipe.colors).unwrap_or(0);
                    if let Some(i) = select(ui, "colors", now, &names, side) {
                        d.recipe.colors = COLORS[i];
                    }
                    ui.add_space(4.0);
                    head(ui, "pattern");
                    let labels = Pattern::ALL.map(|p| p.label().to_lowercase());
                    let labels = labels.each_ref().map(|l| l.as_str());
                    let now = Pattern::ALL.iter().position(|p| *p == d.recipe.pattern).unwrap_or(0);
                    if let Some(i) = segments(ui, now, &labels) {
                        d.recipe.pattern = Pattern::ALL[i];
                    }
                    ui.add_space(4.0);
                    head(ui, "pixel size");
                    let p = d.recipe.pixel;
                    match stepper(ui, "pixel size", &p.to_string(), 80.0, p <= 1, p >= 24) {
                        1 => d.recipe.pixel += if p >= 8 { 4 } else { 1 },
                        -1 => d.recipe.pixel -= if p > 8 { 4 } else { 1 },
                        _ => {}
                    }
                    ui.add_space(4.0);
                    head(ui, "contrast");
                    let c = d.recipe.contrast;
                    d.recipe.contrast += stepper(ui, "contrast", &format!("{c:+}"), 80.0, c <= -5, c >= 5);
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 190.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, H), Sense::hover());
                let t = if cropped { "Showing the middle at full detail. Saves the whole image." } else { "The original stays." };
                text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, t, s.italic(), s.mid, w);
                footer(ui, |ui| {
                    save = btn("save a copy").primary().enabled(matches!(src, Some(Ok(_)))).show(ui).clicked();
                    cancel = btn("cancel").show(ui).clicked();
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
        let (_, close) = dialog(ctx, "rename wallpaper", 380.0, |ui| {
            let r = field(ui, fid, name, "name", ui.available_width(), None);
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                ok = true;
            } else if !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            footer(ui, |ui| {
                ok |= btn("rename").primary().enabled(!name.trim().is_empty()).show(ui).clicked();
                cancel = btn("cancel").show(ui).clicked();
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
