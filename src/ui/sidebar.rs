//! Folders on top, then the displays, then the slideshow.

use super::theme::{icons, *};
use super::widgets::*;
use super::{App, Dragged, Frame, View, media::Pic};
use crate::core::Cmd;
use crate::model::*;
use crate::show;
use eframe::egui::{self, *};

const ROW: f32 = 36.0;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, f: &Frame) {
        let r = ui.max_rect();
        card(ui.painter(), r);
        let inner = r.shrink(14.0);
        let play = Rect::from_min_max(pos2(inner.min.x, inner.max.y - super::deck::height(f)), inner.max);
        let shown = Rect::from_min_max(pos2(inner.min.x, play.min.y - 14.0 - 114.0 - map_height(f)), pos2(inner.max.x, play.min.y - 14.0));
        let top = Rect::from_min_max(inner.min - vec2(4.0, 4.0), pos2(inner.max.x + 4.0, shown.min.y - 10.0));
        ui.scope_builder(UiBuilder::new().max_rect(top), |ui| self.folders(ui, f));
        ui.scope_builder(UiBuilder::new().max_rect(shown), |ui| self.displays(ui, f));
        ui.scope_builder(UiBuilder::new().max_rect(play), |ui| self.deck(ui, f));
    }

    fn folders(&mut self, ui: &mut Ui, f: &Frame) {
        let s = skin();
        ui.spacing_mut().item_spacing.y = 2.0;
        let all = f.v.images().count();
        let fav = f.v.images().filter(|i| i.fav).count();
        for (view, ic, name, n) in
            [(View::All, icons::GRID, "all wallpapers", all), (View::Favorites, icons::STAR, "favorites", fav)]
        {
            if folder_row(ui, Face::Icon(ic), name, n, self.view == view, false).clicked() {
                self.go(view);
            }
        }
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        text(ui.painter(), pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, "folders", s.big(), s.ink, 160.0);
        let b = Rect::from_center_size(pos2(r.max.x - 18.0, r.center().y), Vec2::splat(28.0));
        let add = ui.put(b, |ui: &mut Ui| icon_btn(icons::PLUS, "add a folder").quiet().height(28.0).show(ui));
        menu(&add, |ui| {
            if item(ui, Some(icons::PLUS), "new folder", "Ctrl+N").clicked() {
                self.editing = Some((None, String::new()));
            }
            if item(ui, Some(icons::FOLDER), "import folders...", "").clicked() {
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
                let face = match fo.items.last().map(|i| self.media.thumb(&i.id, &i.file)) {
                    Some(Pic::Ready(t)) => Face::Cover(t),
                    _ => Face::Icon(icons::FOLDER),
                };
                let resp = folder_row(ui, face, &fo.name, fo.items.len(), on, true);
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
                    if btn("new folder").icon(icons::PLUS).show(ui).clicked() {
                        self.editing = Some((None, String::new()));
                    }
                });
            }
        });
    }

    fn folder_menu(&mut self, ui: &mut Ui, fo: &Folder) {
        if item(ui, Some(icons::PLUS), "add images...", "").clicked() {
            self.pick(Some(fo.id.clone()), false);
        }
        if !fo.items.is_empty() && item(ui, Some(icons::PLAY), "play as slideshow...", "").clicked() {
            self.open_show(Source::Folder(fo.id.clone()));
        }
        if item(ui, Some(icons::PENCIL), "rename", "").clicked() {
            self.editing = Some((Some(fo.id.clone()), fo.name.clone()));
        }
        menu_line(ui);
        if item(ui, Some(icons::TRASH), "delete folder", "").clicked() {
            self.core.delete_folder(&fo.id);
        }
    }

    fn name_field(&mut self, ui: &mut Ui) {
        let Some((id, name)) = &mut self.editing else { return };
        let fid = egui::Id::unique("folder name");
        let resp = field(ui, fid, name, "folder name", ui.available_width() - 2.0, None);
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
        let inner = ui.max_rect();
        let y = inner.min.y + 14.0;
        text(ui.painter(), pos2(inner.min.x + 4.0, y), Align2::LEFT_CENTER, "displays", s.italic(), s.mid, 120.0);
        let b = Rect::from_center_size(pos2(inner.max.x - 14.0, y), Vec2::splat(28.0));
        if ui.put(b, |ui: &mut Ui| icon_btn(icons::REFRESH, "look for displays again").quiet().height(28.0).show(ui)).clicked() {
            self.core.send(Cmd::Rescan);
        }
        let target = show::effective(&f.v.target, &f.mons);
        let map = Rect::from_min_size(pos2(inner.min.x, inner.min.y + 32.0), vec2(inner.width(), map_height(f)));
        self.map(ui, f, map, &target);

        let mut opts = vec!["all displays".to_string()];
        let mut targets = vec![Target::All];
        if f.mons.len() > 1 {
            opts.push("different on each".into());
            targets.push(Target::Each);
            for (i, m) in f.mons.iter().enumerate() {
                opts.push(format!("only display {}", i + 1));
                targets.push(Target::One(m.id.clone()));
            }
        }
        let low = Rect::from_min_max(pos2(inner.min.x, map.max.y + 12.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(low), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            let w = low.width() - 40.0;
            let now = targets.iter().position(|t| *t == target).unwrap_or(0);
            let mut line = |label: &str, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(40.0, H), Sense::hover());
                    text(ui.painter(), r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, label, s.italic(), s.mid, 40.0);
                    add(ui);
                });
            };
            line("use", &mut |ui| {
                if let Some(i) = select(ui, "Displays to change", now, &opts, w) {
                    self.core.edit(|v| v.target = targets[i].clone());
                }
            });
            line("fit", &mut |ui| {
                let fits: Vec<String> = Fit::ALL.iter().map(|x| x.label().to_lowercase()).collect();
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
            text(ui.painter(), area.center(), Align2::CENTER_CENTER, "no displays found", s.font(), s.mid, area.width());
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
            let name = img.map_or("nothing set from here yet", |i| i.name.as_str());
            match img.map(|i| self.media.thumb(&i.id, &i.file)) {
                Some(Pic::Ready(t)) => picture(ui.painter(), r, 4, t.id(), cover_uv(t.resolution_vec2(), r.size())),
                _ => dots(ui.painter(), r, 4, 3, s.edge),
            }
            if !on {
                fill(ui.painter(), r, 4, s.paper.gamma_multiply(0.7));
            }
            let edge = if on || resp.hovered() { s.ink } else { s.edge };
            outline(ui.painter(), r, 4, if on { 1.5 } else { 1.0 }, edge);
            let tag = Rect::from_center_size(r.center(), vec2(18.0, 18.0));
            panel(ui.painter(), tag, 4, if on { s.ink } else { s.raised }, if on { s.ink } else { s.edge });
            let c = if on { s.paper } else { s.mid };
            text(ui.painter(), tag.center(), Align2::CENTER_CENTER, &(i + 1).to_string(), s.bold(), c, 18.0);
            resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Display {}", i + 1)));
            if resp.clicked() && f.mons.len() > 1 {
                let one = Target::One(m.id.clone());
                let next = if *target == one { Target::All } else { one };
                self.core.edit(|v| v.target = next);
            }
            resp.on_hover_text(format!("display {}, {}x{}\n{name}", i + 1, m.w, m.h));
        }
    }
}

fn map_scale(f: &Frame) -> (Rect, f32) {
    let all = f.mons.iter().fold(Rect::NOTHING, |r, m| {
        r.union(Rect::from_min_size(pos2(m.x as f32, m.y as f32), vec2(m.w as f32, m.h as f32)))
    });
    (all, (218.0 / all.width()).min(74.0 / all.height()))
}

fn map_height(f: &Frame) -> f32 {
    if f.mons.is_empty() {
        return 36.0;
    }
    let (all, k) = map_scale(f);
    (all.height() * k).max(36.0)
}

/// Texture area that fills `to` without distortion.
pub fn cover_uv(from: Vec2, to: Vec2) -> Rect {
    let k = (to.x / from.x).max(to.y / from.y);
    Rect::from_center_size(pos2(0.5, 0.5), to / (from * k))
}

/// What stands in front of a folder's name.
enum Face {
    Icon(Icon),
    Cover(TextureHandle),
}

fn folder_row(ui: &mut Ui, face: Face, name: &str, n: usize, on: bool, drop: bool) -> Response {
    let s = skin();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{name}, {n} wallpapers")));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    let dropping = drop && resp.dnd_hover_payload::<Dragged>().is_some();
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered() || resp.has_focus());
    let lit = ui.ctx().animate_bool(resp.id.with("on"), on);
    let edge = if dropping { s.ink } else { s.edge.gamma_multiply(lit) };
    panel(p, r, 8, s.tint(0.05 * hot + 0.09 * lit), edge);
    let slot = Rect::from_center_size(pos2(r.min.x + 24.0, r.center().y), vec2(32.0, 22.0));
    match face {
        Face::Icon(i) => icon(p, slot.center(), i, if on { s.ink } else { s.mid }),
        Face::Cover(t) => {
            picture(p, slot, 4, t.id(), cover_uv(t.resolution_vec2(), slot.size()));
            outline(p, slot, 4, 1.0, s.ink.gamma_multiply(0.25));
        }
    }
    let c = text(p, pos2(r.max.x - 10.0, r.center().y), Align2::RIGHT_CENTER, &n.to_string(), s.small(), s.mid, 60.0);
    let x = slot.max.x + 9.0;
    text(p, pos2(x, r.center().y), Align2::LEFT_CENTER, name, s.font(), s.ink, c.min.x - x - 8.0);
    resp
}
