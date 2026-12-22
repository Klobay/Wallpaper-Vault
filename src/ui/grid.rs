//! The wall of thumbnails and the bar of actions above it.

use super::sidebar::cover_uv;
use super::theme::{icons, *};
use super::widgets::*;
use super::{App, Dragged, Frame, Id2, View, media::Pic};
use crate::core::Cmd;
use crate::model::{Id, Image, *};
use crate::show;
use eframe::egui::*;
use std::collections::HashSet;

const PAD: f32 = 16.0;
const GAP: f32 = 14.0;
const CAPTION: f32 = 24.0;

pub fn plural(n: usize) -> String {
    if n == 1 { "1 wallpaper".into() } else { format!("{n} wallpapers") }
}

impl App {
    pub(super) fn grid(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let area = ui.max_rect();
        let head = Rect::from_min_size(area.min, vec2(area.width(), 96.0));
        ui.scope_builder(UiBuilder::new().max_rect(head.shrink2(vec2(PAD, 0.0))), |ui| self.header(ui, f, items, ids));
        hline(ui.painter(), area.x_range(), head.max.y);
        let body = Rect::from_min_max(pos2(area.min.x, head.max.y + skin().u), area.max);
        if items.is_empty() {
            self.empty(ui, f, body);
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| self.wall(ui, f, items, ids));
    }

    fn header(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let s = skin();
        let r = ui.max_rect();
        let title = match &self.view {
            View::All => "All wallpapers",
            View::Favorites => "Favorites",
            View::Folder(id) => f.v.folder(id).map_or("", |x| x.name.as_str()),
        };
        // Right side first, so the title knows how much room is left.
        let y = r.min.y + 28.0;
        let add = btn("Add images").icon(icons::PLUS).primary();
        let (aw, sw) = (add.measure(ui), 104.0);
        let fw = (r.width() * 0.26).clamp(110.0, 210.0);
        let at = |x: f32, w: f32| Rect::from_min_size(pos2(x, y - H / 2.0), vec2(w, H));
        let mut x = r.max.x - aw;
        if ui.put(at(x, aw), |ui: &mut Ui| add.show(ui)).clicked() {
            self.pick(self.target_folder(), false);
        }
        x -= sw + 8.0;
        let sorts: Vec<String> = Sort::ALL.iter().map(|x| x.label().to_string()).collect();
        let now = Sort::ALL.iter().position(|x| *x == f.v.settings.sort).unwrap_or(0);
        ui.scope_builder(UiBuilder::new().max_rect(at(x, sw)), |ui| {
            if let Some(i) = select(ui, "Sort", now, &sorts, sw) {
                self.core.edit(|v| v.settings.sort = Sort::ALL[i]);
            }
        });
        x -= fw + 8.0;
        ui.scope_builder(UiBuilder::new().max_rect(at(x, fw)), |ui| {
            field(ui, Id2::search(), &mut self.search, "Search", fw, Some(icons::SEARCH));
        });
        text(ui.painter(), pos2(r.min.x, y), Align2::LEFT_CENTER, title, s.big(), s.ink, x - r.min.x - 16.0);

        // Second row keeps its height whether or not anything is selected.
        let row = Rect::from_min_max(pos2(r.min.x, r.min.y + 56.0), pos2(r.max.x, r.min.y + 56.0 + H));
        if self.sel.is_empty() {
            let mb = items.iter().map(|i| i.bytes).sum::<u64>() as f64 / 1e6;
            let t = match (items.len(), mb) {
                (0, _) => String::new(),
                (n, m) if m >= 1000.0 => format!("{}, {:.1} GB", plural(n), m / 1000.0),
                (n, m) => format!("{}, {m:.*} MB", plural(n), if m < 10.0 { 1 } else { 0 }),
            };
            text(ui.painter(), row.left_center(), Align2::LEFT_CENTER, &t, s.font(), s.mid, 300.0);
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            self.actions(ui, f, ids);
        });
    }

    fn actions(&mut self, ui: &mut Ui, f: &Frame, ids: &[Id]) {
        let s = skin();
        let sel = self.sel.clone();
        let picked: Vec<Id> = ids.iter().filter(|i| sel.contains(*i)).cloned().collect();
        let one = (picked.len() == 1).then(|| picked[0].clone());
        let each = show::wanted(&f.v.target, f.v.fit, &f.mons) > 1;
        let narrow = ui.available_width() < 560.0;
        let label = if narrow { picked.len().to_string() } else { format!("{} selected", picked.len()) };
        let w = line(ui.painter(), &label, s.font(), s.ink, 200.0).size().x;
        let (r, _) = ui.allocate_exact_size(vec2(w + 8.0, H), Sense::hover());
        text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, &label, s.font(), s.ink, 200.0);

        let set_tip = match (&one, each) {
            (None, false) => "Select one image, or choose \"Different on each\" under Displays",
            (_, true) => "One image per display, in the order shown",
            _ => "",
        };
        if btn("Set wallpaper").icon(icons::DISPLAY).primary().enabled(one.is_some() || each).tip(set_tip).show(ui).clicked() {
            self.set_wallpaper(picked.clone());
        }
        if btn("Slideshow").icon(icons::PLAY).show(ui).clicked() {
            self.open_show(if one.is_some() { self.view_source() } else { Source::Picked(picked.clone()) });
        }
        if icon_btn(icons::LOCK, "Set as lock screen").enabled(one.is_some()).show(ui).clicked() {
            self.core.send(Cmd::Lock(picked[0].clone()));
        }
        if icon_btn(icons::DITHER, "Dither").enabled(one.is_some()).show(ui).clicked() {
            self.open_dither(&picked[0]);
        }
        let fav = f.v.images().filter(|i| sel.contains(&i.id)).all(|i| i.fav);
        let (ic, tip) = if fav { (icons::STAR_ON, "Remove from favorites") } else { (icons::STAR, "Add to favorites") };
        if icon_btn(ic, tip).show(ui).clicked() {
            self.toggle_fav(&sel);
        }
        let mv = icon_btn(icons::FOLDER, "Move to folder").show(ui);
        menu(&mv, |ui| self.move_menu(ui, f, &sel));
        if icon_btn(icons::TRASH, "Delete").show(ui).clicked() {
            self.delete(&sel);
        }
        if icon_btn(icons::CLOSE, "Clear selection").quiet().show(ui).clicked() {
            self.clear();
        }
    }

    fn view_source(&self) -> Source {
        match &self.view {
            View::All => Source::All,
            View::Favorites => Source::Favorites,
            View::Folder(id) => Source::Folder(id.clone()),
        }
    }

    fn move_menu(&mut self, ui: &mut Ui, f: &Frame, ids: &HashSet<Id>) {
        for fo in &f.v.folders {
            let here = self.view == View::Folder(fo.id.clone());
            if !here && item(ui, Some(icons::FOLDER), &fo.name, "").clicked() {
                self.move_to(ids, &fo.id);
            }
        }
        if item(ui, Some(icons::PLUS), "New folder", "").clicked() {
            let id = self.core.edit(|v| v.add_folder("New folder"));
            self.move_to(ids, &id);
            self.go(View::Folder(id.clone()));
            self.editing = Some((Some(id), "New folder".into()));
        }
    }

    fn wall(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let full = ui.available_width();
        // The scroll bar takes its own space, so this width never changes under the cards.
        let width = full - PAD * 2.0 - 6.0;
        let cols = (((width + GAP) / (196.0 + GAP)).floor() as usize).max(1);
        self.columns = cols;
        let k = ui.pixels_per_point();
        let cw = ((width - GAP * (cols - 1) as f32) / cols as f32 * k).floor() / k;
        let ch = (cw * 10.0 / 16.0 * k).round() / k + CAPTION;
        let rows = items.len().div_ceil(cols);
        let tall = rows as f32 * (ch + GAP) - GAP + PAD * 2.0;
        let cell = |i: usize| vec2((i % cols) as f32 * (cw + GAP), (i / cols) as f32 * (ch + GAP));

        ScrollArea::vertical().id_salt(format!("{:?}", self.view)).auto_shrink([false, false]).show_viewport(ui, |ui, vis| {
            let (space, back) = ui.allocate_exact_size(vec2(cols as f32 * (cw + GAP), tall), Sense::click());
            let o = space.min + vec2(PAD, PAD);
            if back.clicked() {
                self.clear();
            }
            if std::mem::take(&mut self.reveal)
                && let Some(i) = self.cursor.as_ref().and_then(|c| ids.iter().position(|i| i == c))
            {
                ui.scroll_to_rect(Rect::from_min_size(o + cell(i), vec2(cw, ch)).expand(GAP), None);
            }
            let first = ((vis.min.y - PAD) / (ch + GAP)).floor().max(0.0) as usize * cols;
            let last = (((vis.max.y - PAD) / (ch + GAP)).ceil().max(0.0) as usize * cols).min(items.len());
            for i in first..last {
                let r = Rect::from_min_size(o + cell(i), vec2(cw, ch));
                self.card(ui, f, r, items[i], i, ids);
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, f: &Frame, r: Rect, img: &Image, at: usize, ids: &[Id]) {
        let s = skin();
        let r = snap_rect(ui.painter(), r);
        let resp = ui.interact(r, ui.scope_id().with(&img.id), Sense::click_and_drag());
        let on = self.sel.contains(&img.id);
        resp.widget_info(|| WidgetInfo::selected(Role::ListItem, true, on, &img.name));
        let pic = Rect::from_min_max(r.min, pos2(r.max.x, r.max.y - CAPTION));
        let tick_box = Rect::from_min_size(pic.min + vec2(8.0, 8.0), Vec2::splat(17.0 * s.u));
        let near = ui.rect_contains_pointer(r);
        let p = ui.painter().clone();

        match self.media.thumb(&img.id, &img.file) {
            Pic::Ready(t) => {
                p.image(t.id(), pic, cover_uv(t.resolution_vec2(), pic.size()), Color32::WHITE);
            }
            Pic::Loading => dots(&p, pic, 2, s.ink),
            Pic::Broken => {
                dots(&p, pic, 2, s.ink);
                let b = Rect::from_center_size(pic.center(), vec2(pic.width().min(140.0), 24.0));
                fill(&p, b, s.paper);
                text(&p, b.center(), Align2::CENTER_CENTER, "File is missing", s.font(), s.ink, b.width());
            }
        }
        let cursor = self.cursor.as_ref() == Some(&img.id);
        if on {
            // Paper gap inside the ink frame, so the frame reads on any picture.
            outline(&p, pic, 5.0, s.paper);
            outline(&p, pic, 3.0, s.ink);
        } else {
            outline(&p, pic, if near || resp.has_focus() || cursor { 2.0 } else { 1.0 }, if near { s.ink } else { s.mid });
        }

        // Where it is showing right now.
        let mut x = pic.max.x - 8.0;
        for (n, _) in f.mons.iter().enumerate().rev().filter(|(_, m)| f.v.screens.get(&m.id) == Some(&img.id)) {
            let b = Rect::from_min_size(pos2(x - 18.0, pic.min.y + 8.0), vec2(18.0, 18.0));
            pixel_box(&p, b, s.ink, s.paper);
            text(&p, b.center(), Align2::CENTER_CENTER, &(n + 1).to_string(), s.font(), s.paper, 18.0);
            x -= 20.0;
        }

        let cap = Rect::from_min_max(pos2(r.min.x, pic.max.y), r.max);
        if on {
            fill(&p, cap, s.ink);
        }
        let (fg, dim) = if on { (s.paper, s.paper) } else { (s.ink, s.mid) };
        let y = cap.center().y;
        let size = if img.w > 0 { format!("{}x{}", img.w, img.h) } else { String::new() };
        let mut end = text(&p, pos2(cap.max.x - 6.0, y), Align2::RIGHT_CENTER, &size, s.font(), dim, 90.0).min.x - 8.0;
        if img.fav {
            icon(&p, pos2(end - 5.0, y), icons::STAR_ON, fg);
            end -= 18.0;
        }
        text(&p, pos2(cap.min.x + 6.0, y), Align2::LEFT_CENTER, &img.name, s.font(), fg, end - cap.min.x - 6.0);

        // Registered after the card, so it wins the click.
        let mut m = ui.input(|i| i.modifiers);
        if near || on || !self.sel.is_empty() {
            let t = ui.interact(tick_box.expand(6.0), ui.scope_id().with((&img.id, "tick")), Sense::click());
            tick(&p, tick_box, on, t.hovered());
            if t.clicked() {
                self.click(ids, at, if m.shift { m } else { Modifiers::COMMAND });
                return;
            }
        }
        if resp.double_clicked() {
            self.click(ids, at, Modifiers::NONE);
            self.set_wallpaper(vec![img.id.clone()]);
        } else if resp.clicked() {
            self.click(ids, at, m);
        }
        if resp.secondary_clicked() && !on {
            m = Modifiers::NONE;
            self.click(ids, at, m);
        }
        if resp.drag_started() {
            if !on {
                self.click(ids, at, Modifiers::NONE);
            }
            resp.dnd_set_drag_payload(Dragged(self.sel.clone()));
        }
        context_menu(&resp, |ui| self.card_menu(ui, f, img, ids));
    }

    fn card_menu(&mut self, ui: &mut Ui, f: &Frame, img: &Image, ids: &[Id]) {
        let sel = self.sel.clone();
        if sel.len() > 1 {
            let picked: Vec<Id> = ids.iter().filter(|i| sel.contains(*i)).cloned().collect();
            if show::wanted(&f.v.target, f.v.fit, &f.mons) > 1 && item(ui, Some(icons::DISPLAY), "Set on displays", "Enter").clicked() {
                self.set_wallpaper(picked.clone());
            }
            if item(ui, Some(icons::PLAY), "Play as slideshow...", "").clicked() {
                self.open_show(Source::Picked(picked));
            }
        } else {
            if item(ui, Some(icons::DISPLAY), "Set wallpaper", "Enter").clicked() {
                self.set_wallpaper(vec![img.id.clone()]);
            }
            if item(ui, Some(icons::LOCK), "Set as lock screen", "").clicked() {
                self.core.send(Cmd::Lock(img.id.clone()));
            }
            if item(ui, Some(icons::EYE), "View", "Space").clicked() {
                self.open_viewer(&img.id);
            }
            if item(ui, Some(icons::DITHER), "Dither...", "D").clicked() {
                self.open_dither(&img.id);
            }
            if item(ui, Some(icons::PENCIL), "Rename...", "F2").clicked() {
                self.open_rename(&img.id);
            }
            if item(ui, Some(icons::FOLDER), "Show file", "").clicked() {
                crate::platform::reveal(&img.file);
            }
        }
        menu_line(ui);
        if item(ui, Some(icons::STAR), if img.fav { "Remove from favorites" } else { "Add to favorites" }, "S").clicked() {
            self.toggle_fav(&sel);
        }
        if item(ui, Some(icons::TRASH), "Delete", "Del").clicked() {
            self.delete(&sel);
        }
    }

    fn empty(&mut self, ui: &mut Ui, f: &Frame, r: Rect) {
        let s = skin();
        let p = ui.painter();
        // A dithered hill, thinning out towards the text.
        let bands = 9;
        let h = r.height() * 0.42 / bands as f32;
        for i in 0..bands {
            let y = r.max.y - h * (bands - i) as f32;
            dots(p, Rect::from_min_max(pos2(r.min.x, y), pos2(r.max.x - s.u, y + h)), i + 1, s.ink);
        }
        let searching = !self.search.trim().is_empty();
        let (title, hint) = match &self.view {
            _ if searching => ("No matches", format!("Nothing here is called \"{}\".", self.search.trim())),
            View::Favorites => ("No favorites yet", "Select a wallpaper and press S to star it.".into()),
            View::All if f.v.folders.is_empty() => ("Your vault is empty", "Drop images or whole folders into this window.".into()),
            _ => ("Nothing in here yet", "Drop images into this window, or pick them from your files.".into()),
        };
        let c = pos2(r.center().x, r.min.y + r.height() * 0.24);
        text(p, c, Align2::CENTER_CENTER, title, s.big(), s.ink, r.width() - 40.0);
        text(p, c + vec2(0.0, 32.0), Align2::CENTER_CENTER, &hint, s.font(), s.mid, r.width() - 40.0);
        let bar = Rect::from_center_size(c + vec2(0.0, 72.0), vec2(290.0, H));
        ui.scope_builder(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mid = |ui: &mut Ui, w: f32| ui.add_space((290.0 - w) / 2.0);
            if searching {
                let b = btn("Clear search");
                mid(ui, b.measure(ui));
                if b.show(ui).clicked() {
                    self.search.clear();
                }
            } else if self.view != View::Favorites {
                let a = btn("Add images").icon(icons::PLUS).primary();
                let b = btn("Import folders").icon(icons::FOLDER);
                mid(ui, a.measure(ui) + b.measure(ui) + 8.0);
                if a.show(ui).clicked() {
                    self.pick(self.target_folder(), false);
                }
                if b.show(ui).clicked() {
                    self.pick(None, true);
                }
            }
        });
    }
}
