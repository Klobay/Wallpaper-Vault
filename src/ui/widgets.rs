//! Buttons, menus, fields and dialogs. Nothing here knows about wallpapers.

use super::theme::{icons, *};
use eframe::egui::{self, *};

pub const H: f32 = 26.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Primary,
    /// No box until hovered.
    Quiet,
}

pub struct Btn<'a> {
    label: &'a str,
    icon: Option<Icon>,
    kind: Kind,
    on: bool,
    enabled: bool,
    tip: &'a str,
    width: Option<f32>,
    height: f32,
}

pub fn btn(label: &str) -> Btn<'_> {
    Btn { label, icon: None, kind: Kind::Normal, on: false, enabled: true, tip: "", width: None, height: H }
}
/// Icon only. The tip doubles as its name for screen readers.
pub fn icon_btn(icon: Icon, tip: &str) -> Btn<'_> {
    Btn { icon: Some(icon), tip, ..btn("") }
}

impl<'a> Btn<'a> {
    pub fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn quiet(mut self) -> Self {
        self.kind = Kind::Quiet;
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    pub fn tip(mut self, t: &'a str) -> Self {
        self.tip = t;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn measure(&self, ui: &Ui) -> f32 {
        let s = skin();
        let ic = 11.0 * s.u;
        if self.label.is_empty() {
            return self.width.unwrap_or(self.height);
        }
        let t = line(ui.painter(), self.label, s.font(), s.ink, f32::INFINITY).size().x;
        self.width.unwrap_or(t + 20.0 + if self.icon.is_some() { ic + 6.0 } else { 0.0 })
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let s = skin();
        let w = self.measure(ui);
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (r, resp) = ui.allocate_exact_size(vec2(w, self.height), sense);
        let name = if self.label.is_empty() { self.tip } else { self.label };
        resp.widget_info(|| WidgetInfo::selected(Role::Button, self.enabled, self.on, name));
        if ui.is_rect_visible(r) {
            let p = ui.painter();
            let hot = self.enabled && (resp.hovered() || resp.has_focus());
            let down = self.enabled && resp.is_pointer_button_down_on();
            let filled = self.on || (self.kind == Kind::Primary && self.enabled) || (hot && self.kind != Kind::Primary);
            let fg = if !self.enabled {
                s.mid
            } else if filled {
                s.paper
            } else {
                s.ink
            };
            let line_c = if self.enabled { s.ink } else { s.mid };
            if filled || self.kind != Kind::Quiet {
                pixel_box(p, r, if filled { s.ink } else { s.paper }, line_c);
            }
            // Primary is already filled, so hover shows as an inner ring instead.
            if hot && self.kind == Kind::Primary || resp.has_focus() || (self.on && hot) {
                pixel_box(p, r.shrink(2.0 * s.u), s.ink, s.paper);
            }
            let r = if down { r.translate(vec2(0.0, s.u)) } else { r };
            let ic = 11.0 * s.u;
            match (self.icon, self.label) {
                (Some(i), "") => icon(p, r.center(), i, fg),
                (i, label) => {
                    let g = line(p, label, s.font(), fg, r.width() - 12.0);
                    let extra = if i.is_some() { ic + 6.0 } else { 0.0 };
                    let x = r.center().x - (g.size().x + extra) / 2.0;
                    if let Some(i) = i {
                        icon(p, pos2(x + ic / 2.0, r.center().y), i, fg);
                    }
                    text(p, pos2(x + extra, r.center().y), Align2::LEFT_CENTER, label, s.font(), fg, r.width() - 12.0);
                }
            }
        }
        if self.tip.is_empty() { resp } else { resp.on_hover_text(self.tip) }
    }
}

/// A row in a menu.
pub fn item(ui: &mut Ui, ic: Option<Icon>, label: &str, key: &str) -> Response {
    let s = skin();
    let font = |t: &str| line(ui.painter(), t, s.font(), s.ink, f32::INFINITY).size().x;
    let need = 34.0 + font(label) + if key.is_empty() { 10.0 } else { 34.0 + font(key) };
    let w = need.max(ui.available_width());
    let (r, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, label));
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    if hot {
        fill(p, r, s.ink);
    }
    let fg = if hot { s.paper } else { s.ink };
    if let Some(i) = ic {
        icon(p, pos2(r.min.x + 14.0, r.center().y), i, fg);
    }
    text(p, pos2(r.min.x + 28.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), fg, w);
    let dim = if hot { s.paper } else { s.mid };
    text(p, pos2(r.max.x - 8.0, r.center().y), Align2::RIGHT_CENTER, key, s.font(), dim, w);
    resp
}

pub fn menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::menu(resp).show(|ui| list(ui, 220.0, add));
}
pub fn context_menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::context_menu(resp).show(|ui| list(ui, 220.0, add));
}
fn list(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.set_max_width(width);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ScrollArea::vertical().max_height(340.0).show(ui, add);
}
pub fn menu_line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    hline(ui.painter(), r.x_range(), r.center().y);
}

/// Drop-down. Returns the option that was picked.
pub fn select(ui: &mut Ui, name: &str, now: usize, options: &[String], width: f32) -> Option<usize> {
    let s = skin();
    let (r, resp) = ui.allocate_exact_size(vec2(width, H), Sense::click());
    let label = options.get(now).map_or("", |o| o.as_str());
    resp.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("{name}: {label}")));
    let p = ui.painter();
    let hot = resp.hovered() || resp.has_focus() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    let (bg, fg) = if hot { (s.ink, s.paper) } else { (s.paper, s.ink) };
    pixel_box(p, r, bg, s.ink);
    text(p, pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), fg, width - 36.0);
    icon(p, pos2(r.max.x - 14.0, r.center().y), icons::DOWN, fg);
    let mut picked = None;
    Popup::menu(&resp).show(|ui| {
        list(ui, width - 10.0, |ui| {
            for (i, o) in options.iter().enumerate() {
                if item(ui, (i == now).then_some(icons::CHECK), o, "").clicked() {
                    picked = Some(i);
                }
            }
        })
    });
    picked
}

/// A few choices side by side, exactly one of them on.
pub fn segments(ui: &mut Ui, now: usize, options: &[&str]) -> Option<usize> {
    let mut picked = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = -skin().u;
        for (i, o) in options.iter().enumerate() {
            if btn(o).on(i == now).show(ui).clicked() && i != now {
                picked = Some(i);
            }
        }
    });
    picked
}

pub fn checkbox(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let s = skin();
    let w = line(ui.painter(), label, s.font(), s.ink, f32::INFINITY).size().x;
    let (r, resp) = ui.allocate_exact_size(vec2(w + 26.0, H), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let b = Rect::from_center_size(pos2(r.min.x + 8.0, r.center().y), Vec2::splat(15.0 * s.u));
    tick(ui.painter(), b, *on, resp.hovered() || resp.has_focus());
    text(ui.painter(), pos2(r.min.x + 24.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), s.ink, f32::INFINITY);
    resp
}

pub fn tick(p: &Painter, r: Rect, on: bool, hot: bool) {
    let s = skin();
    fill(p, r, if on { s.ink } else { s.paper });
    outline(p, r, if hot { 2.0 } else { 1.0 }, s.ink);
    if on {
        icon(p, r.center(), icons::CHECK, s.paper);
    }
}

/// Minus, value, plus. Returns -1, 0 or 1.
pub fn stepper(ui: &mut Ui, name: &str, value: &str, width: f32, lo: bool, hi: bool) -> i32 {
    let s = skin();
    let mut d = 0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = -s.u;
        if btn("-").width(H).enabled(!lo).tip(&format!("Less {name}")).show(ui).clicked() {
            d = -1;
        }
        let (r, _) = ui.allocate_exact_size(vec2(width, H), Sense::hover());
        hline(ui.painter(), r.x_range(), r.min.y);
        hline(ui.painter(), r.x_range(), r.max.y - s.u);
        text(ui.painter(), r.center(), Align2::CENTER_CENTER, value, s.font(), s.ink, width);
        if btn("+").width(H).enabled(!hi).tip(&format!("More {name}")).show(ui).clicked() {
            d = 1;
        }
    });
    d
}

pub fn field(ui: &mut Ui, id: Id, value: &mut String, hint: &str, width: f32, ic: Option<Icon>) -> Response {
    let s = skin();
    let (r, _) = ui.allocate_exact_size(vec2(width, H), Sense::hover());
    let focus = ui.memory(|m| m.has_focus(id));
    pixel_box(ui.painter(), r, s.paper, s.ink);
    if focus {
        pixel_box(ui.painter(), r.shrink(s.u), s.paper, s.ink);
    }
    let left = if let Some(i) = ic {
        icon(ui.painter(), pos2(r.min.x + 15.0, r.center().y), i, if focus { s.ink } else { s.mid });
        28.0
    } else {
        9.0
    };
    let inner = Rect::from_min_max(pos2(r.min.x + left, r.min.y + 2.0), pos2(r.max.x - 8.0, r.max.y - 2.0));
    let edit = TextEdit::singleline(value)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(s.font())
        .hint_text(RichText::new(hint).color(s.mid))
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(0.0, inner.height()))
        .desired_width(inner.width());
    ui.put(inner, edit)
}

/// Solid part, then a dithered edge, over an empty track.
pub fn progress(p: &Painter, r: Rect, k: f32) {
    let s = skin();
    let r = snap_rect(p, r);
    outline(p, r, 1.0, s.ink);
    let r = r.shrink(3.0 * s.u);
    let step = 8.0 * s.u;
    let x = r.min.x + (r.width() * k.clamp(0.0, 1.0) / step).round() * step;
    let part = |a: f32, b: f32| Rect::from_min_max(pos2(a.max(r.min.x), r.min.y), pos2(b.clamp(r.min.x, r.max.x), r.max.y));
    for (i, level) in [16, 12, 8, 4].into_iter().enumerate() {
        let to = x - step * (3 - i) as f32;
        let from = if i == 0 { r.min.x } else { to - step };
        if to > from.max(r.min.x) {
            dots(p, part(from, to), level, s.ink);
        }
    }
}

/// Striped bar with a title set into it.
pub fn title_strip(p: &Painter, r: Rect, title: &str, pad: f32) {
    let s = skin();
    let u = s.u;
    let h = 16.0 * u;
    stripes(p, Rect::from_min_size(pos2(r.min.x, r.center().y - h / 2.0), vec2(r.width(), h)));
    let g = line(p, title, s.font(), s.ink, r.width() - 40.0);
    fill(p, Rect::from_center_size(r.center(), vec2(g.size().x + pad * 2.0, h + 2.0 * u)), s.paper);
    text(p, r.center(), Align2::CENTER_CENTER, title, s.font(), s.ink, r.width() - 40.0);
}

/// Modal window. Returns the content's result, and true if it should close.
pub fn dialog<R>(ctx: &Context, title: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let s = skin();
    let frame = egui::Frame::new().fill(s.paper).stroke(Stroke::new(s.u * 2.0, s.ink)).inner_margin(Margin::same(0));
    let mut shut = false;
    let m = Modal::new(Id::unique(("dialog", title))).frame(frame).backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| {
        let width = width.min(ctx.content_rect().width() - 40.0);
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let (r, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        let bar = r.shrink2(vec2(5.0, 0.0));
        title_strip(ui.painter(), bar, title, 10.0);
        let b = Rect::from_center_size(pos2(bar.max.x - 24.0, bar.center().y), vec2(28.0, 20.0));
        fill(ui.painter(), b, s.paper);
        shut = ui.put(b.shrink2(vec2(4.0, 0.0)), |ui: &mut Ui| icon_btn(icons::CLOSE, "Close").quiet().height(20.0).show(ui)).clicked();
        hline(ui.painter(), r.x_range(), r.max.y);
        let max = ctx.content_rect().height() - 110.0;
        ScrollArea::vertical()
            .max_height(max)
            .min_scrolled_height(max)
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        ui.set_width(width - 32.0);
                        add(ui)
                    })
                    .inner
            })
            .inner
    });
    let close = m.should_close() || shut;
    (m.inner, close)
}

/// Label on the left, control on the right, all controls starting at the same x.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    let s = skin();
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(112.0, H), Sense::hover());
        text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, label, s.font(), s.ink, 112.0);
        add(ui);
    });
}

pub fn note(ui: &mut Ui, t: &str) {
    ui.add(Label::new(RichText::new(t).color(skin().mid)).wrap());
}

/// Buttons at the end of a dialog, right to left.
pub fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), H), Layout::right_to_left(Align::Center), add);
}
