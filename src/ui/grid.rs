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

const PAD: f32 = 18.0;
const GAP: f32 = 14.0;
/// Room under the last row for the floating actions.
const FOOT: f32 = 76.0;
const CORNER: u8 = 8;

pub fn plural(n: usize) -> String {
    if n == 1 { "1 wallpaper".into() } else { format!("{n} wallpapers") }
}

impl App {
    pub(super) fn grid(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let area = ui.max_rect();
        let head = Rect::from_min_size(area.min, vec2(area.width(), 80.0));
        ui.scope_builder(UiBuilder::new().max_rect(head.shrink2(vec2(PAD, 0.0))), |ui| self.header(ui, f, items, ids));
        let body = Rect::from_min_max(pos2(area.min.x, head.max.y), pos2(area.max.x, area.max.y - 1.0));
        if items.is_empty() {
            self.empty(ui, f, body);
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| self.wall(ui, f, items, ids));
        let up = ui.ctx().animate_bool(ui.scope_id().with("actions"), !self.sel.is_empty());
        if !self.sel.is_empty() {
            self.actions(ui, f, ids, area, up);
        }
    }

    fn header(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let s = skin();
        let r = ui.max_rect();
        let title = match &self.view {
            View::All => "all wallpapers",
            View::Favorites => "favorites",
            View::Folder(id) => f.v.folder(id).map_or("", |x| x.name.as_str()),
        };
        // Right side first, so the title knows how much room is left.
        let y = r.min.y + 38.0;
        let wide = r.width() > 720.0;
        let add = btn("add images").icon(icons::PLUS).primary();
        let pick = btn("select all").enabled(!ids.is_empty()).tip("Ctrl+A");
        let (aw, pw, sw) = (add.measure(ui), pick.measure(ui), 108.0);
        let fw = (r.width() * 0.2).clamp(110.0, 260.0);
        let at = |x: f32, w: f32| Rect::from_min_size(pos2(x, y - H / 2.0), vec2(w, H));
        let mut x = r.max.x - aw;
        if ui.put(at(x, aw), |ui: &mut Ui| add.show(ui)).clicked() {
            self.pick(self.target_folder(), false);
        }
        if wide {
            x -= pw + 8.0;
            if ui.put(at(x, pw), |ui: &mut Ui| pick.show(ui)).clicked() {
                self.sel = ids.iter().cloned().collect();
            }
        }
        x -= sw + 8.0;
        let sorts: Vec<String> = Sort::ALL.iter().map(|x| x.label().to_lowercase()).collect();
        let now = Sort::ALL.iter().position(|x| *x == f.v.settings.sort).unwrap_or(0);
        ui.scope_builder(UiBuilder::new().max_rect(at(x, sw)), |ui| {
            if let Some(i) = select(ui, "Sort", now, &sorts, sw) {
                self.core.edit(|v| v.settings.sort = Sort::ALL[i]);
            }
        });
        x -= fw + 8.0;
        ui.scope_builder(UiBuilder::new().max_rect(at(x, fw)), |ui| {
            field(ui, Id2::search(), &mut self.search, "search", fw, Some(icons::SEARCH));
        });

        // Pixel type only looks right at whole steps: large if it fits, otherwise the next one down.
        let room = x - r.min.x - 16.0;
        let large = line(ui.painter(), title, s.pixel(24.0), s.ink, f32::INFINITY).size().x <= room;
        let font = s.pixel(if large { 24.0 } else { 16.0 });
        text(ui.painter(), pos2(r.min.x, y - 9.0), Align2::LEFT_CENTER, title, font, s.ink, room);
        let mb = items.iter().map(|i| i.bytes).sum::<u64>() as f64 / 1e6;
        let t = match (items.len(), mb) {
            (0, _) => "nothing here".into(),
            (n, m) if m >= 1000.0 => format!("{}, {:.1} GB", plural(n), m / 1000.0),
            (n, m) => format!("{}, {m:.*} MB", plural(n), if m < 10.0 { 1 } else { 0 }),
        };
        text(ui.painter(), pos2(r.min.x, y + 15.0), Align2::LEFT_CENTER, &t, s.italic(), s.mid, room);
    }

    /// Floats over the pictures, so selecting something never moves them.
    fn actions(&mut self, ui: &mut Ui, f: &Frame, ids: &[Id], area: Rect, up: f32) {
        let s = skin();
        let sel = self.sel.clone();
        let picked: Vec<Id> = ids.iter().filter(|i| sel.contains(*i)).cloned().collect();
        if picked.is_empty() {
            return;
        }
        let one = (picked.len() == 1).then(|| picked[0].clone());
        let each = show::wanted(&f.v.target, f.v.fit, &f.mons) > 1;
        let wide = area.width() > 780.0;
        let set_tip = match (&one, each) {
            (None, false) => "Select one image, or choose \"different on each\" under displays",
            (_, true) => "One image per display, in the order shown",
            _ => "",
        };
        let set = btn("set wallpaper").icon(icons::DISPLAY).primary().enabled(one.is_some() || each).tip(set_tip);
        let play = btn("slideshow").icon(icons::PLAY);
        let named = |label: &'static str, ic: Icon, tip: &'static str| if wide { btn(label).icon(ic) } else { icon_btn(ic, tip) };
        let lock = named("lock screen", icons::LOCK, "set as lock screen").enabled(one.is_some());
        let dither = named("dither", icons::DITHER, "dither").enabled(one.is_some());

        let label = if wide { format!("{} selected", picked.len()) } else { picked.len().to_string() };
        let lw = line(ui.painter(), &label, s.bold(), s.ink, 200.0).size().x + 14.0;
        let gap = 6.0;
        let inner = lw + [&set, &play, &lock, &dither].map(|b| b.measure(ui)).iter().sum::<f32>() + 4.0 * H + 8.0 * gap;
        let size = vec2(inner + 24.0, H + 20.0);
        let bar = Rect::from_center_size(pos2(area.center().x, area.max.y - 14.0 - size.y / 2.0 + (1.0 - up) * 16.0), size);
        let shadow = epaint::Shadow { offset: [0, 8], blur: 28, spread: 2, color: Color32::from_black_alpha(170) };
        ui.painter().add(shadow.as_shape(bar, CornerRadius::same(CARD_RADIUS)));
        panel(ui.painter(), bar, CARD_RADIUS, s.raised, s.edge);
        // Clicks between the buttons must not reach the pictures below.
        ui.interact(bar, ui.scope_id().with("action bar"), Sense::click_and_drag());

        let row = bar.shrink2(vec2(12.0, 10.0));
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let (r, _) = ui.allocate_exact_size(vec2(lw, H), Sense::hover());
            text(ui.painter(), r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &label, s.bold(), s.ink, 200.0);
            if set.show(ui).clicked() {
                self.set_wallpaper(picked.clone());
            }
            if play.show(ui).clicked() {
                self.open_show(if one.is_some() { self.view_source() } else { Source::Picked(picked.clone()) });
            }
            if lock.show(ui).clicked() {
                self.core.send(Cmd::Lock(picked[0].clone()));
            }
            if dither.show(ui).clicked() {
                self.open_dither(&picked[0]);
            }
            let fav = f.v.images().filter(|i| sel.contains(&i.id)).all(|i| i.fav);
            let (ic, tip) = if fav { (icons::STAR_ON, "remove from favorites") } else { (icons::STAR, "add to favorites") };
            if icon_btn(ic, tip).show(ui).clicked() {
                self.toggle_fav(&sel);
            }
            let mv = icon_btn(icons::FOLDER, "move to folder").show(ui);
            menu(&mv, |ui| self.move_menu(ui, f, &sel));
            if icon_btn(icons::TRASH, "delete").show(ui).clicked() {
                self.delete(&sel);
            }
            if icon_btn(icons::CLOSE, "clear selection").quiet().show(ui).clicked() {
                self.clear();
            }
        });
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
        if item(ui, Some(icons::PLUS), "new folder", "").clicked() {
            let id = self.core.edit(|v| v.add_folder("New folder"));
            self.move_to(ids, &id);
            self.go(View::Folder(id.clone()));
            self.editing = Some((Some(id), "New folder".into()));
        }
    }

    fn wall(&mut self, ui: &mut Ui, f: &Frame, items: &[&Image], ids: &[Id]) {
        let full = ui.available_width();
        // The scroll bar takes its own space, so this width never changes under the cards.
        let width = full - PAD * 2.0;
        let cols = (((width + GAP) / (204.0 + GAP)).floor() as usize).max(1);
        self.columns = cols;
        let k = ui.pixels_per_point();
        let cw = ((width - GAP * (cols - 1) as f32) / cols as f32 * k).floor() / k;
        let ch = (cw * 10.0 / 16.0 * k).round() / k;
        let rows = items.len().div_ceil(cols);
        let tall = rows as f32 * (ch + GAP) - GAP + 4.0 + FOOT;
        let cell = |i: usize| vec2((i % cols) as f32 * (cw + GAP), (i / cols) as f32 * (ch + GAP));

        ScrollArea::vertical().id_salt(format!("{:?}", self.view)).auto_shrink([false, false]).show_viewport(ui, |ui, vis| {
            let (space, back) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::click());
            let o = space.min + vec2(PAD, 4.0);
            if back.clicked() {
                self.clear();
            }
            if std::mem::take(&mut self.reveal)
                && let Some(i) = self.cursor.as_ref().and_then(|c| ids.iter().position(|i| i == c))
            {
                ui.scroll_to_rect(Rect::from_min_size(o + cell(i), vec2(cw, ch)).expand(GAP), None);
            }
            let first = ((vis.min.y - 4.0) / (ch + GAP)).floor().max(0.0) as usize * cols;
            let last = (((vis.max.y - 4.0) / (ch + GAP)).ceil().max(0.0) as usize * cols).min(items.len());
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
        let near = resp.contains_pointer();
        let hot = ui.ctx().animate_bool(resp.id, near);
        let p = ui.painter().clone();
        let pic = r.translate(vec2(0.0, -3.0 * hot));
        if hot > 0.0 {
            let shadow = epaint::Shadow { offset: [0, 8], blur: 22, spread: 0, color: Color32::from_black_alpha((150.0 * hot) as u8) };
            p.add(shadow.as_shape(pic, CornerRadius::same(CORNER)));
        }

        // White on a dark fade in every color scheme: it sits on the picture, not on the interface.
        let (light, soft) = (Color32::WHITE, Color32::from_gray(200));
        match self.media.thumb(&img.id, &img.file) {
            Pic::Ready(t) => picture(&p, pic, CORNER, t.id(), cover_uv(t.resolution_vec2(), pic.size())),
            other => {
                fill(&p, pic, CORNER, Color32::from_gray(24));
                dots(&p, pic, CORNER, 2, Color32::from_gray(70));
                if matches!(other, Pic::Broken) {
                    text(&p, pic.center(), Align2::CENTER_CENTER, "file is missing", s.italic(), light, pic.width() - 16.0);
                }
            }
        }
        fade(&p, pic.with_min_y(pic.max.y - 46.0), CORNER);
        let y = pic.max.y - 14.0;
        let mut end = pic.max.x - 10.0;
        if hot > 0.0 && img.w > 0 {
            let size = format!("{}x{}", img.w, img.h);
            end = text(&p, pos2(end, y), Align2::RIGHT_CENTER, &size, s.small(), soft.gamma_multiply(hot), 90.0).min.x - 8.0;
        }
        if img.fav {
            icon(&p, pos2(end - 5.0, y), icons::STAR_ON, light);
            end -= 18.0;
        }
        text(&p, pos2(pic.min.x + 10.0, y), Align2::LEFT_CENTER, &img.name, s.small(), light, end - pic.min.x - 10.0);

        let cursor = self.cursor.as_ref() == Some(&img.id);
        if on {
            // Dark gap inside the frame, so the frame reads on any picture.
            outline(&p, pic, CORNER, 3.5, Color32::from_black_alpha(200));
            outline(&p, pic, CORNER, 2.0, s.ink);
        } else {
            let edge = if resp.has_focus() || cursor { s.ink } else { s.line.lerp_to_gamma(s.ink, hot * 0.6) };
            outline(&p, pic, CORNER, 1.0, edge);
        }

        // Where it is showing right now.
        let shown: Vec<usize> = (0..f.mons.len()).filter(|n| f.v.screens.get(&f.mons[*n].id) == Some(&img.id)).collect();
        if !shown.is_empty() {
            let t = if shown.len() == f.mons.len() {
                "now".to_string()
            } else {
                format!("on {}", shown.iter().map(|n| (n + 1).to_string()).collect::<Vec<_>>().join(" "))
            };
            let w = line(&p, &t, s.bold_small(), Color32::BLACK, 120.0).size().x + 14.0;
            let b = Rect::from_min_size(pic.min + vec2(9.0, 9.0), vec2(w, 19.0));
            fill(&p, b, 4, light);
            text(&p, b.center(), Align2::CENTER_CENTER, &t, s.bold_small(), Color32::BLACK, 120.0);
        }

        // Registered after the card, so it wins the click.
        let mut m = ui.input(|i| i.modifiers);
        if near || on || !self.sel.is_empty() {
            let tick_box = Rect::from_min_size(pos2(pic.max.x - 28.0, pic.min.y + 8.0), Vec2::splat(20.0));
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
            if show::wanted(&f.v.target, f.v.fit, &f.mons) > 1 && item(ui, Some(icons::DISPLAY), "set on displays", "Enter").clicked() {
                self.set_wallpaper(picked.clone());
            }
            if item(ui, Some(icons::PLAY), "play as slideshow...", "").clicked() {
                self.open_show(Source::Picked(picked));
            }
        } else {
            if item(ui, Some(icons::DISPLAY), "set wallpaper", "Enter").clicked() {
                self.set_wallpaper(vec![img.id.clone()]);
            }
            if item(ui, Some(icons::LOCK), "set as lock screen", "").clicked() {
                self.core.send(Cmd::Lock(img.id.clone()));
            }
            if item(ui, Some(icons::EYE), "view", "Space").clicked() {
                self.open_viewer(&img.id);
            }
            if item(ui, Some(icons::DITHER), "dither...", "D").clicked() {
                self.open_dither(&img.id);
            }
            if item(ui, Some(icons::PENCIL), "rename...", "F2").clicked() {
                self.open_rename(&img.id);
            }
            if item(ui, Some(icons::FOLDER), "show file", "").clicked() {
                crate::platform::reveal(&img.file);
            }
        }
        menu_line(ui);
        if item(ui, Some(icons::STAR), if img.fav { "remove from favorites" } else { "add to favorites" }, "S").clicked() {
            self.toggle_fav(&sel);
        }
        if item(ui, Some(icons::TRASH), "delete", "Del").clicked() {
            self.delete(&sel);
        }
    }

    fn empty(&mut self, ui: &mut Ui, f: &Frame, r: Rect) {
        let s = skin();
        let p = ui.painter();
        // A dithered hill, thinning out towards the text.
        let bands = 7;
        let h = r.height() * 0.4 / bands as f32;
        for i in 0..bands {
            let y = r.max.y - PAD - h * (bands - i) as f32;
            dots(p, Rect::from_min_max(pos2(r.min.x + PAD, y), pos2(r.max.x - PAD, y + h)), 0, i + 1, s.edge);
        }
        let searching = !self.search.trim().is_empty();
        let (title, hint) = match &self.view {
            _ if searching => ("no matches", format!("Nothing here is called \"{}\".", self.search.trim())),
            View::Favorites => ("no favorites yet", "Select a wallpaper and press S to star it.".into()),
            View::All if f.v.folders.is_empty() => ("your vault is empty", "Drop images or whole folders into this window.".into()),
            _ => ("nothing in here yet", "Drop images into this window, or pick them from your files.".into()),
        };
        let c = pos2(r.center().x, r.min.y + r.height() * 0.24);
        text(p, c, Align2::CENTER_CENTER, title, s.pixel(24.0), s.ink, r.width() - 40.0);
        text(p, c + vec2(0.0, 34.0), Align2::CENTER_CENTER, &hint, s.italic(), s.mid, r.width() - 40.0);
        let bar = Rect::from_center_size(c + vec2(0.0, 80.0), vec2(330.0, H));
        ui.scope_builder(UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mid = |ui: &mut Ui, w: f32| ui.add_space((330.0 - w) / 2.0);
            if searching {
                let b = btn("clear search");
                mid(ui, b.measure(ui));
                if b.show(ui).clicked() {
                    self.search.clear();
                }
            } else if self.view != View::Favorites {
                let a = btn("add images").icon(icons::PLUS).primary();
                let b = btn("import folders").icon(icons::FOLDER);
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
