//! Slideshow controls along the bottom.

use super::sidebar::cover_uv;
use super::theme::{icons, *};
use super::widgets::*;
use super::{App, Frame, media::Pic};
use crate::core::Cmd;
use crate::model::*;
use eframe::egui::*;

pub fn every(m: u32) -> String {
    match m {
        1 => "1 minute".into(),
        m if m < 60 => format!("{m} minutes"),
        60 => "1 hour".into(),
        1440 => "1 day".into(),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

pub fn source_name(v: &Vault, s: &Source) -> String {
    match s {
        Source::All => "all wallpapers".into(),
        Source::Favorites => "favorites".into(),
        Source::Folder(id) => v.folder(id).map_or("a deleted folder".into(), |f| f.name.clone()),
        Source::Picked(ids) => format!("{} picked images", ids.len()),
    }
}

impl App {
    pub(super) fn deck(&mut self, ui: &mut Ui, f: &Frame) {
        let s = skin();
        let r = ui.max_rect();
        hline(ui.painter(), r.x_range(), r.min.y);
        let row = Rect::from_center_size(r.center(), vec2(r.width() - 24.0, 40.0));
        let show = &f.v.show;
        ui.scope_builder(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !show.on {
                let (t, _) = ui.allocate_exact_size(vec2(row.width() - 180.0, 40.0), Sense::hover());
                let p = ui.painter();
                text(p, t.min + vec2(4.0, 12.0), Align2::LEFT_CENTER, "Slideshow is off", s.font(), s.ink, t.width());
                let hint = "Change the desktop by itself, even with this window closed.";
                text(p, t.min + vec2(4.0, 29.0), Align2::LEFT_CENTER, hint, s.font(), s.mid, t.width());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let any = f.v.images().next().is_some();
                    if btn("Start slideshow").icon(icons::PLAY).enabled(any).show(ui).clicked() {
                        self.open_show(show.source.clone());
                    }
                });
                return;
            }
            let now = show.history.last().and_then(|h| h.first()).and_then(|id| f.v.find(id));
            let (r, _) = ui.allocate_exact_size(vec2(64.0, 40.0), Sense::hover());
            match now.map(|i| self.media.thumb(&i.id, &i.file)) {
                Some(Pic::Ready(t)) => drop(ui.painter().image(t.id(), r, cover_uv(t.resolution_vec2(), r.size()), Color32::WHITE)),
                _ => dots(ui.painter(), r, 4, s.ink),
            }
            outline(ui.painter(), r, 1.0, s.ink);

            let w = (row.width() * 0.3).clamp(180.0, 340.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            let p = ui.painter();
            let name = now.map_or("Starting", |i| i.name.as_str());
            text(p, r.min + vec2(6.0, 12.0), Align2::LEFT_CENTER, name, s.font(), s.ink, w - 12.0);
            let how = if show.shuffle { "Shuffling" } else { "Playing" };
            let sub = format!("{how} {}", source_name(&f.v, &show.source));
            text(p, r.min + vec2(6.0, 29.0), Align2::LEFT_CENTER, &sub, s.font(), s.mid, w - 12.0);

            if icon_btn(icons::PREV, "Previous wallpaper").enabled(show.history.len() > 1).show(ui).clicked() {
                self.core.send(Cmd::Back);
            }
            let (ic, tip) = if show.paused { (icons::PLAY, "Resume") } else { (icons::PAUSE, "Pause") };
            if icon_btn(ic, tip).show(ui).clicked() {
                self.core.pause_show(!show.paused);
            }
            if icon_btn(icons::NEXT, "Next wallpaper").show(ui).clicked() {
                self.core.send(Cmd::Next);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn("Stop").show(ui).clicked() {
                    self.core.stop_show();
                }
                if btn("Edit").show(ui).clicked() {
                    self.open_show(show.source.clone());
                }
                let total = show.minutes.max(1) as u64 * 60;
                let left = show.next_at.saturating_sub(crate::model::now()).min(total);
                let t = match (show.paused, left) {
                    (true, _) => "Paused".into(),
                    (_, l) if l >= 3600 => format!("{}:{:02}:{:02}", l / 3600, l / 60 % 60, l % 60),
                    (_, l) => format!("{}:{:02}", l / 60, l % 60),
                };
                let (r, _) = ui.allocate_exact_size(vec2(62.0, 40.0), Sense::hover());
                text(ui.painter(), r.center(), Align2::CENTER_CENTER, &t, s.font(), s.ink, 62.0);
                let w = ui.available_width() - 6.0;
                if w > 30.0 {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 14.0), Sense::hover());
                    let k = if show.paused { 0.0 } else { 1.0 - left as f32 / total as f32 };
                    progress(ui.painter(), r, k);
                    resp.on_hover_text(format!("Changes every {}", every(show.minutes)));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn intervals_read_naturally() {
        let e = super::every;
        assert_eq!([e(1), e(45), e(60), e(90), e(240), e(1440)], ["1 minute", "45 minutes", "1 hour", "1 h 30 min", "4 hours", "1 day"]);
    }
}
