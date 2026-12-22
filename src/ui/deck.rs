//! What the slideshow is doing, at the foot of the side card.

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

pub fn height(f: &Frame) -> f32 {
    if f.v.show.on { 124.0 } else { 104.0 }
}

impl App {
    pub(super) fn deck(&mut self, ui: &mut Ui, f: &Frame) {
        let s = skin();
        let r = ui.max_rect();
        let show = &f.v.show;
        panel(ui.painter(), r, 8, s.tint(0.035), s.line);
        let inner = r.shrink(11.0);
        let foot = Rect::from_min_max(pos2(inner.min.x, inner.max.y - H), inner.max);
        let p = ui.painter();
        if !show.on {
            text(p, inner.min + vec2(0.0, 8.0), Align2::LEFT_CENTER, "slideshow is off", s.font(), s.ink, inner.width());
            text(p, inner.min + vec2(0.0, 27.0), Align2::LEFT_CENTER, "runs even when closed", s.italic(), s.mid, inner.width());
            let any = f.v.images().next().is_some();
            let b = btn("start slideshow").icon(icons::PLAY).enabled(any).width(foot.width());
            if ui.put(foot, |ui: &mut Ui| b.show(ui)).clicked() {
                self.open_show(show.source.clone());
            }
            return;
        }

        let now = show.history.last().and_then(|h| h.first()).and_then(|id| f.v.find(id));
        let pic = Rect::from_min_size(inner.min, vec2(56.0, 38.0));
        match now.map(|i| self.media.thumb(&i.id, &i.file)) {
            Some(Pic::Ready(t)) => picture(p, pic, 5, t.id(), cover_uv(t.resolution_vec2(), pic.size())),
            _ => dots(p, pic, 5, 3, s.edge),
        }
        let x = pic.max.x + 10.0;
        let total = show.minutes.max(1) as u64 * 60;
        let left = show.next_at.saturating_sub(crate::model::now()).min(total);
        let clock = match (show.paused, left) {
            (true, _) => "paused".into(),
            (_, l) if l >= 3600 => format!("{}:{:02}:{:02}", l / 3600, l / 60 % 60, l % 60),
            (_, l) => format!("{}:{:02}", l / 60, l % 60),
        };
        let name = now.map_or("starting", |i| i.name.as_str());
        text(p, pos2(x, pic.min.y + 9.0), Align2::LEFT_CENTER, name, s.font(), s.ink, inner.max.x - x);
        text(p, pos2(x, pic.max.y - 9.0), Align2::LEFT_CENTER, &format!("next {clock}"), s.italic(), s.mid, inner.max.x - x);
        let how = if show.shuffle { "shuffling" } else { "playing" };
        let tip = format!("{how} {}, every {}", source_name(&f.v, &show.source), every(show.minutes));
        ui.interact(pic.with_max_x(inner.max.x), ui.scope_id().with("now"), Sense::hover()).on_hover_text(tip);
        let bar = Rect::from_min_size(pos2(inner.min.x, pic.max.y + 10.0), vec2(inner.width(), 4.0));
        progress(ui.painter(), bar, if show.paused { 0.0 } else { 1.0 - left as f32 / total as f32 });

        ui.scope_builder(UiBuilder::new().max_rect(foot).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = (foot.width() - 5.0 * H) / 4.0;
            if icon_btn(icons::PREV, "previous wallpaper").enabled(show.history.len() > 1).show(ui).clicked() {
                self.core.send(Cmd::Back);
            }
            let (ic, tip) = if show.paused { (icons::PLAY, "resume") } else { (icons::PAUSE, "pause") };
            if icon_btn(ic, tip).primary().show(ui).clicked() {
                self.core.pause_show(!show.paused);
            }
            if icon_btn(icons::NEXT, "next wallpaper").show(ui).clicked() {
                self.core.send(Cmd::Next);
            }
            if icon_btn(icons::PENCIL, "edit slideshow").quiet().show(ui).clicked() {
                self.open_show(show.source.clone());
            }
            if icon_btn(icons::STOP, "stop slideshow").quiet().show(ui).clicked() {
                self.core.stop_show();
            }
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
