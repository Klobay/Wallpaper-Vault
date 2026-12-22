//! Folders on top, displays below.

use super::theme::{icons, *};
use super::widgets::*;
use super::{App, Dragged, Frame, View, media::Pic};
use crate::core::Cmd;
use crate::model::*;
use crate::show;
use eframe::egui::{self, *};

const ROW: f32 = 28.0;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, f: &Frame) {
        let r = ui.max_rect();
        vline(ui.painter(), r.max.x - skin().u, r.y_range());
        let displays = 132.0 + map_height(f);
        let top = Rect::from_min_max(r.min + vec2(8.0, 10.0), pos2(r.max.x - 8.0, r.max.y - displays));
        let low = Rect::from_min_max(pos2(r.min.x, top.max.y), pos2(r.max.x - skin().u, r.max.y));
        ui.scope_builder(UiBuilder::new().max_rect(top), |ui| self.folders(ui, f));
        ui.scope_builder(UiBuilder::new().max_rect(low), |ui| self.displays(ui, f));
    }

    fn folders(&mut self, ui: &mut Ui, f: &Frame) {
        let s = skin();
        let all = f.v.images().count();
        let fav = f.v.images().filter(|i| i.fav).count();
        for (view, ic, name, n) in
            [(View::All, icons::GRID, "All wallpapers", all), (View::Favorites, icons::STAR, "Favorites", fav)]
        {
            if folder_row(ui, ic, name, n, self.view == view, false).clicked() {
                self.go(view);
            }
        }
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        text(ui.painter(), pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, "Folders", s.font(), s.mid, 120.0);
        let b = Rect::from_min_max(pos2(r.max.x - 28.0, r.min.y + 1.0), r.max - vec2(2.0, 1.0));
        let add = ui.put(b, |ui: &mut Ui| icon_btn(icons::PLUS, "Add a folder").quiet().show(ui));
        menu(&add, |ui| {
            if item(ui, Some(icons::PLUS), "New folder", "Ctrl+N").clicked() {
                self.editing = Some((None, String::new()));
            }
            if item(ui, Some(icons::FOLDER), "Import folders...", "").clicked() {
                self.pick(None, true);
            }
        });

        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for fo in &f.v.folders {
                if matches!(&self.editing, Some((Some(id), _)) if *id == fo.id) {
                    self.name_field(ui);
                    continue;
                }
                let on = self.view == View::Folder(fo.id.clone());
                let resp = folder_row(ui, icons::FOLDER, &fo.name, fo.items.len(), on, true);
                if let Some(d) = resp.dnd_release_payload::<Dragged>() {
                    self.move_to(&d.0, &fo.id);
                }
                if resp.double_clicked() {
                    self.editing = Some((Some(fo.id.clone()), fo.name.clone()));
                } else if resp.clicked() {
                    self.go(View::Folder(fo.id.clone()));
                }
                context_menu(&resp, |ui| self.folder_menu(ui, fo));
            }
            if matches!(self.editing, Some((None, _))) {
                self.name_field(ui);
            } else if f.v.folders.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    if btn("New folder").icon(icons::PLUS).show(ui).clicked() {
                        self.editing = Some((None, String::new()));
                    }
                });
            }
        });
    }

    fn folder_menu(&mut self, ui: &mut Ui, fo: &Folder) {
        if item(ui, Some(icons::PLUS), "Add images...", "").clicked() {
            self.pick(Some(fo.id.clone()), false);
        }
        if !fo.items.is_empty() && item(ui, Some(icons::PLAY), "Play as slideshow...", "").clicked() {
            self.open_show(Source::Folder(fo.id.clone()));
        }
        if item(ui, Some(icons::PENCIL), "Rename", "").clicked() {
            self.editing = Some((Some(fo.id.clone()), fo.name.clone()));
        }
        menu_line(ui);
        if item(ui, Some(icons::TRASH), "Delete folder", "").clicked() {
            self.core.delete_folder(&fo.id);
        }
    }

    fn name_field(&mut self, ui: &mut Ui) {
        let Some((id, name)) = &mut self.editing else { return };
        let fid = egui::Id::unique("folder name");
        let resp = field(ui, fid, name, "Folder name", ui.available_width() - 2.0, None);
        let fresh = !ui.ctx().data(|d| d.get_temp::<bool>(fid).unwrap_or(false));
        if fresh {
            ui.ctx().data_mut(|d| d.insert_temp(fid, true));
            resp.request_focus();
            resp.scroll_to_me(None);
            let mut st = TextEdit::load_state(ui.ctx(), fid).unwrap_or_default();
            st.cursor.set_char_range(Some(text::CCursorRange::two(
                text::CCursor::new(0),
                text::CCursor::new(name.chars().count()),
            )));
            TextEdit::store_state(ui.ctx(), fid, st);
            return;
        }
        if resp.lost_focus() {
            ui.ctx().data_mut(|d| d.insert_temp(fid, false));
            let (id, name) = (id.clone(), name.trim().to_string());
            self.editing = None;
            if name.is_empty() || ui.input(|i| i.key_pressed(Key::Escape)) {
                return;
            }
            match id {
                Some(id) => self.core.edit(|v| v.rename_folder(&id, &name)),
                None => {
                    let id = self.core.edit(|v| v.add_folder(&name));
                    self.go(View::Folder(id));
                }
            }
        }
    }

    fn displays(&mut self, ui: &mut Ui, f: &Frame) {
        let s = skin();
        let r = ui.max_rect();
        hline(ui.painter(), r.x_range(), r.min.y);
        let inner = r.shrink2(vec2(12.0, 0.0));
        text(ui.painter(), pos2(inner.min.x + 4.0, r.min.y + 20.0), Align2::LEFT_CENTER, "Displays", s.font(), s.mid, 120.0);
        let b = Rect::from_center_size(pos2(inner.max.x - 12.0, r.min.y + 20.0), vec2(26.0, 26.0));
        if ui.put(b, |ui: &mut Ui| icon_btn(icons::REFRESH, "Look for displays again").quiet().show(ui)).clicked() {
            self.core.send(Cmd::Rescan);
        }
        let target = show::effective(&f.v.target, &f.mons);
        let map = Rect::from_min_size(pos2(inner.min.x, r.min.y + 38.0), vec2(inner.width(), map_height(f)));
        self.map(ui, f, map, &target);

        let mut opts = vec!["All displays".to_string()];
        let mut targets = vec![Target::All];
        if f.mons.len() > 1 {
            opts.push("Different on each".into());
            targets.push(Target::Each);
            for (i, m) in f.mons.iter().enumerate() {
                opts.push(format!("Only display {}", i + 1));
                targets.push(Target::One(m.id.clone()));
            }
        }
        let low = Rect::from_min_max(pos2(inner.min.x, map.max.y + 14.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(low), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            let w = low.width() - 46.0;
            let now = targets.iter().position(|t| *t == target).unwrap_or(0);
            let mut line = |label: &str, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(46.0, H), Sense::hover());
                    text(ui.painter(), r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, label, s.font(), s.ink, 46.0);
                    add(ui);
                });
            };
            line("Use", &mut |ui| {
                if let Some(i) = select(ui, "Displays to change", now, &opts, w) {
                    self.core.edit(|v| v.target = targets[i].clone());
                }
            });
            line("Fit", &mut |ui| {
                let fits: Vec<String> = Fit::ALL.iter().map(|x| x.label().to_string()).collect();
                let at = Fit::ALL.iter().position(|x| *x == f.v.fit).unwrap_or(0);
                if let Some(i) = select(ui, "Picture fit", at, &fits, w) {
                    self.core.edit(|v| v.fit = Fit::ALL[i]);
                    self.core.send(Cmd::Fit);
                }
            });
        });
    }

    /// The real arrangement, each display showing what is on it.
    fn map(&mut self, ui: &mut Ui, f: &Frame, area: Rect, target: &Target) {
        let s = skin();
        if f.mons.is_empty() {
            text(ui.painter(), area.center(), Align2::CENTER_CENTER, "No displays found", s.font(), s.mid, area.width());
            return;
        }
        let (all, k) = map_scale(f);
        let origin = area.center() - all.size() * k / 2.0;
        for (i, m) in f.mons.iter().enumerate() {
            let min = origin + (pos2(m.x as f32, m.y as f32) - all.min) * k;
            let r = snap_rect(ui.painter(), Rect::from_min_size(min, vec2(m.w as f32, m.h as f32) * k).shrink(s.u * 1.5));
            let resp = ui.interact(r, ui.scope_id().with(&m.id), Sense::click());
            let on = matches!(target, Target::All | Target::Each) || *target == Target::One(m.id.clone());
            let img = f.v.screens.get(&m.id).and_then(|id| f.v.find(id));
            let name = img.map_or("Nothing set from here yet", |i| i.name.as_str());
            fill(ui.painter(), r, s.paper);
            match img.map(|i| self.media.thumb(&i.id, &i.file)) {
                Some(Pic::Ready(t)) => {
                    ui.painter().image(t.id(), r, cover_uv(t.resolution_vec2(), r.size()), Color32::WHITE);
                }
                _ => dots(ui.painter(), r, 4, s.ink),
            }
            if !on {
                dots(ui.painter(), r, 8, s.paper);
            }
            outline(ui.painter(), r, if on { 2.0 } else { 1.0 }, if on || resp.hovered() { s.ink } else { s.mid });
            let tag = Rect::from_center_size(r.center(), vec2(18.0, 18.0));
            pixel_box(ui.painter(), tag, if on { s.ink } else { s.paper }, s.ink);
            let c = if on { s.paper } else { s.ink };
            text(ui.painter(), tag.center(), Align2::CENTER_CENTER, &(i + 1).to_string(), s.font(), c, 18.0);
            resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Display {}", i + 1)));
            if resp.clicked() && f.mons.len() > 1 {
                let one = Target::One(m.id.clone());
                let next = if *target == one { Target::All } else { one };
                self.core.edit(|v| v.target = next);
            }
            resp.on_hover_text(format!("Display {}, {}x{}\n{name}", i + 1, m.w, m.h));
        }
    }
}

fn map_scale(f: &Frame) -> (Rect, f32) {
    let all = f.mons.iter().fold(Rect::NOTHING, |r, m| {
        r.union(Rect::from_min_size(pos2(m.x as f32, m.y as f32), vec2(m.w as f32, m.h as f32)))
    });
    (all, (204.0 / all.width()).min(92.0 / all.height()))
}

fn map_height(f: &Frame) -> f32 {
    if f.mons.is_empty() {
        return 40.0;
    }
    let (all, k) = map_scale(f);
    (all.height() * k).max(40.0)
}

/// Texture area that fills `to` without distortion.
pub fn cover_uv(from: Vec2, to: Vec2) -> Rect {
    let k = (to.x / from.x).max(to.y / from.y);
    Rect::from_center_size(pos2(0.5, 0.5), to / (from * k))
}

fn folder_row(ui: &mut Ui, ic: Icon, name: &str, n: usize, on: bool, drop: bool) -> Response {
    let s = skin();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{name}, {n} wallpapers")));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    let r = r.shrink2(vec2(1.0, 1.0));
    let dropping = drop && resp.dnd_hover_payload::<Dragged>().is_some();
    let fill_it = on || dropping;
    if fill_it {
        pixel_box(p, r, s.ink, s.ink);
    } else if resp.hovered() || resp.has_focus() {
        pixel_box(p, r, s.paper, s.ink);
    }
    let fg = if fill_it { s.paper } else { s.ink };
    icon(p, pos2(r.min.x + 15.0, r.center().y), ic, fg);
    let c = text(
        p,
        pos2(r.max.x - 9.0, r.center().y),
        Align2::RIGHT_CENTER,
        &n.to_string(),
        s.font(),
        if fill_it { s.paper } else { s.mid },
        60.0,
    );
    text(p, pos2(r.min.x + 29.0, r.center().y), Align2::LEFT_CENTER, name, s.font(), fg, c.min.x - r.min.x - 37.0);
    resp
}
