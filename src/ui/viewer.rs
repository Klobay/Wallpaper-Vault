//! One wallpaper, large: either the whole picture or exactly as a display will show it.

use super::grid::plural;
use super::theme::{icons, *};
use super::widgets::*;
use super::{App, Frame};
use crate::core::Cmd;
use crate::model::{Id, Image, *};
use crate::platform::Monitor;
use eframe::egui::*;
use std::collections::HashSet;

pub struct Viewer {
    pub id: Id,
    /// None shows the whole picture, otherwise the index of a display.
    display: Option<usize>,
}

impl Viewer {
    pub fn new(id: &str) -> Self {
        Viewer { id: id.to_string(), display: None }
    }
}

/// Where Windows puts the picture, in display pixels relative to the display's corner.
pub fn placements(fit: Fit, img: Vec2, m: &Monitor, mons: &[Monitor]) -> Vec<Rect> {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(m.w as f32, m.h as f32));
    let ratio = screen.size() / img;
    let centered = |area: Rect, k: f32| vec![Rect::from_center_size(area.center(), img * k)];
    match fit {
        Fit::Fill => centered(screen, ratio.max_elem()),
        Fit::Fit => centered(screen, ratio.min_elem()),
        Fit::Stretch => vec![screen],
        Fit::Center => centered(screen, 1.0),
        Fit::Tile => {
            let (nx, ny) = (ratio.x.ceil().min(64.0) as usize, ratio.y.ceil().min(64.0) as usize);
            let at = |i: usize| pos2((i % nx) as f32 * img.x, (i / nx) as f32 * img.y);
            (0..nx * ny).map(|i| Rect::from_min_size(at(i), img)).collect()
        }
        Fit::Span => {
            let rect = |m: &Monitor| Rect::from_min_size(pos2(m.x as f32, m.y as f32), vec2(m.w as f32, m.h as f32));
            let all = mons.iter().fold(Rect::NOTHING, |r, m| r.union(rect(m))).translate(-vec2(m.x as f32, m.y as f32));
            centered(all, (all.size() / img).max_elem())
        }
    }
}

impl App {
    pub(super) fn step_viewer(&mut self, items: &[Id], d: isize) {
        let Some(v) = &mut self.viewing else { return };
        if d == 0 || items.is_empty() {
            return;
        }
        let at = items.iter().position(|i| *i == v.id).unwrap_or(0) as isize;
        v.id = items[(at + d).rem_euclid(items.len() as isize) as usize].clone();
        self.cursor = Some(v.id.clone());
        self.sel = HashSet::from([v.id.clone()]);
    }

    /// Deletes what is on screen and moves on to its neighbour.
    pub(super) fn delete_viewed(&mut self, items: &[Id]) {
        let Some(id) = self.viewing.as_ref().map(|v| v.id.clone()) else { return };
        self.step_viewer(items, if items.last() == Some(&id) { -1 } else { 1 });
        let next = self.viewing.as_ref().map(|v| v.id.clone()).filter(|n| *n != id);
        self.core.delete_images(&HashSet::from([id]));
        match next {
            Some(n) => self.sel = HashSet::from([n]),
            None => {
                self.viewing = None;
                self.clear();
            }
        }
    }

    pub(super) fn viewer(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image]) {
        let s = skin();
        let ids: Vec<Id> = items.iter().map(|i| i.id.clone()).collect();
        let Some(at) = self.viewing.as_ref().and_then(|v| ids.iter().position(|i| *i == v.id)) else {
            self.viewing = None;
            return;
        };
        let img = items[at];
        let area = ui.max_rect();
        let head = Rect::from_min_size(area.min, vec2(area.width(), 56.0));
        let foot = Rect::from_min_max(pos2(area.min.x, area.max.y - 48.0), area.max);
        let stage = Rect::from_min_max(pos2(area.min.x, head.max.y), pos2(area.max.x, foot.min.y));

        // header
        let y = head.center().y;
        let b = Rect::from_center_size(pos2(head.min.x + 29.0, y), vec2(H, H));
        if ui.put(b, |ui: &mut Ui| icon_btn(icons::LEFT, "Back (Esc)").show(ui)).clicked() {
            self.viewing = None;
            self.reveal = true;
            return;
        }
        let mut display = self.viewing.as_ref().and_then(|v| v.display).filter(|d| *d < f.mons.len());
        let mut opts = vec!["Whole image".to_string()];
        opts.extend((0..f.mons.len()).map(|i| if f.mons.len() == 1 { "On display".into() } else { format!("On display {}", i + 1) }));
        let sw = 140.0;
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(pos2(head.max.x - 16.0 - sw, y - H / 2.0), vec2(sw, H))), |ui| {
            if let Some(i) = select(ui, "Preview", display.map_or(0, |d| d + 1), &opts, sw) {
                display = i.checked_sub(1);
            }
        });
        if let Some(v) = &mut self.viewing {
            v.display = display;
        }
        let x = head.min.x + 56.0;
        text(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, &img.name, s.big(), s.ink, head.max.x - sw - 32.0 - x);

        // picture
        dots(ui.painter(), stage, 2, s.ink);
        let room = stage.shrink(24.0);
        let whole = vec2(img.w.max(1) as f32, img.h.max(1) as f32);
        let mon = display.map(|d| &f.mons[d]);
        let size = mon.map_or(whole, |m| vec2(m.w as f32, m.h as f32));
        let k = (room.width() / size.x).min(room.height() / size.y);
        let r = snap_rect(ui.painter(), Rect::from_center_size(room.center(), size * k));
        fill(ui.painter(), r, Color32::BLACK);
        match self.media.full(&img.id, &img.file) {
            None => {
                dots(ui.painter(), r, 6, s.paper);
                label_on(ui, r.center(), "Loading");
            }
            Some(Err(_)) => label_on(ui, r.center(), "This file is missing or damaged"),
            Some(Ok((_, t))) => {
                let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                let places = mon.map_or(vec![Rect::from_min_size(Pos2::ZERO, whole)], |m| placements(f.v.fit, whole, m, &f.mons));
                for q in places {
                    let q = Rect::from_min_size(r.min + q.min.to_vec2() * k, q.size() * k);
                    p.image(t.id(), q, uv, Color32::WHITE);
                }
            }
        }
        outline(ui.painter(), r.expand(2.0 * s.u), 2.0, s.ink);
        let click = ui.interact(r, ui.scope_id().with("picture"), Sense::click());
        if click.double_clicked() {
            self.set_wallpaper(vec![img.id.clone()]);
        }

        // footer
        hline(ui.painter(), foot.x_range(), foot.min.y);
        let row = Rect::from_center_size(foot.center(), vec2(foot.width() - 32.0, H));
        let one = HashSet::from([img.id.clone()]);
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if btn("Set wallpaper").icon(icons::DISPLAY).primary().show(ui).clicked() {
                self.set_wallpaper(vec![img.id.clone()]);
            }
            if icon_btn(icons::LOCK, "Set as lock screen").show(ui).clicked() {
                self.core.send(Cmd::Lock(img.id.clone()));
            }
            if icon_btn(icons::DITHER, "Dither (D)").show(ui).clicked() {
                self.open_dither(&img.id);
            }
            let (ic, tip) = if img.fav { (icons::STAR_ON, "Remove from favorites (S)") } else { (icons::STAR, "Add to favorites (S)") };
            if icon_btn(ic, tip).show(ui).clicked() {
                self.toggle_fav(&one);
            }
            if icon_btn(icons::TRASH, "Delete (Del)").show(ui).clicked() {
                self.delete_viewed(&ids);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_btn(icons::NEXT, "Next image").show(ui).clicked() {
                    self.step_viewer(&ids, 1);
                }
                if icon_btn(icons::PREV, "Previous image").show(ui).clicked() {
                    self.step_viewer(&ids, -1);
                }
                let mut t = format!("{} of {}", at + 1, plural(ids.len()));
                if ui.available_width() > 330.0 {
                    t = format!("{}x{}, {:.1} MB     {t}", img.w, img.h, img.bytes as f64 / 1e6);
                }
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, H), Sense::hover());
                text(ui.painter(), r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, &t, s.font(), s.mid, w - 16.0);
            });
        });
    }
}

fn label_on(ui: &Ui, c: Pos2, t: &str) {
    let s = skin();
    let w = line(ui.painter(), t, s.font(), s.ink, 400.0).size().x + 24.0;
    pixel_box(ui.painter(), Rect::from_center_size(c, vec2(w, 28.0)), s.paper, s.ink);
    text(ui.painter(), c, Align2::CENTER_CENTER, t, s.font(), s.ink, 400.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_matches_each_fit() {
        let m = |x, w, h| Monitor { id: String::new(), x, y: 0, w, h };
        let mons = [m(0, 1920, 1080), m(1920, 1920, 1080)];
        let at = |f, i: Vec2, d: usize| placements(f, i, &mons[d], &mons);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));

        let fill = at(Fit::Fill, vec2(1000.0, 1000.0), 0)[0];
        assert_eq!(fill.size(), vec2(1920.0, 1920.0));
        assert_eq!(fill.center(), screen.center());
        assert_eq!(at(Fit::Fit, vec2(1000.0, 1000.0), 0)[0].size(), vec2(1080.0, 1080.0));
        assert_eq!(at(Fit::Stretch, vec2(10.0, 90.0), 0), [screen]);
        assert_eq!(at(Fit::Center, vec2(200.0, 100.0), 0)[0], Rect::from_center_size(screen.center(), vec2(200.0, 100.0)));
        assert_eq!(at(Fit::Tile, vec2(960.0, 540.0), 0).len(), 4);
        // a 32:9 picture across two 16:9 displays: each sees its own half
        let wide = vec2(3840.0, 1080.0);
        assert_eq!(at(Fit::Span, wide, 0)[0], Rect::from_min_size(Pos2::ZERO, wide));
        assert_eq!(at(Fit::Span, wide, 1)[0].min.x, -1920.0);
    }
}
