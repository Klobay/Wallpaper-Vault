//! Buttons, menus, fields and dialogs. Nothing here knows about wallpapers.
//!
//! Labels are written in lower case, like the rest of the interface. Names people typed are left alone.

use super::theme::{icons, *};
use eframe::egui::{self, *};

pub const H: f32 = 32.0;

pub struct Btn<'a> {
    label: &'a str,
    icon: Option<Icon>,
    primary: bool,
    /// No box until hovered.
    quiet: bool,
    on: bool,
    enabled: bool,
    tip: &'a str,
    width: Option<f32>,
    height: f32,
}

pub fn btn(label: &str) -> Btn<'_> {
    Btn { label, icon: None, primary: false, quiet: false, on: false, enabled: true, tip: "", width: None, height: H }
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
        self.primary = true;
        self
    }
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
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
        self.width.unwrap_or(t + 26.0 + if self.icon.is_some() { ic + 8.0 } else { 0.0 })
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
            let hot = ui.ctx().animate_bool(resp.id, self.enabled && resp.hovered());
            let down = self.enabled && resp.is_pointer_button_down_on();
            let full = (self.primary || self.on) && self.enabled;
            // Buttons light up under the pointer. The ones that are already lit lift instead.
            let lit = if full { 1.0 } else { hot };
            let base = if self.quiet { Color32::TRANSPARENT } else { s.paper };
            let edge = if self.quiet { Color32::TRANSPARENT } else { s.edge };
            let fg = if self.enabled { s.ink.lerp_to_gamma(s.paper, lit) } else { s.mid.gamma_multiply(0.6) };
            let lift = if down { 1.0 } else { -hot };
            let r = r.translate(vec2(0.0, lift)).shrink(if down { 1.0 } else { 0.0 });
            panel(p, r, RADIUS, base.lerp_to_gamma(s.ink, lit), edge.lerp_to_gamma(s.ink, lit));
            if resp.has_focus() {
                outline(p, r.expand(3.0), RADIUS + 3, 1.5, s.ink);
            }
            let ic = 11.0 * s.u;
            match (self.icon, self.label) {
                (Some(i), "") => icon(p, r.center(), i, fg),
                (i, label) => {
                    let g = line(p, label, s.font(), fg, r.width() - 12.0);
                    let extra = if i.is_some() { ic + 8.0 } else { 0.0 };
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
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, label));
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        fill(p, r, RADIUS, s.tint(0.12));
    }
    if let Some(i) = ic {
        icon(p, pos2(r.min.x + 15.0, r.center().y), i, s.ink);
    }
    text(p, pos2(r.min.x + 30.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), s.ink, w);
    text(p, pos2(r.max.x - 9.0, r.center().y), Align2::RIGHT_CENTER, key, s.small(), s.mid, w);
    resp
}

pub fn menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::menu(resp).show(|ui| list(ui, 236.0, add));
}
pub fn context_menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::context_menu(resp).show(|ui| list(ui, 236.0, add));
}
fn list(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.set_max_width(width);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ScrollArea::vertical().max_height(340.0).show(ui, add);
}
pub fn menu_line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    hline(ui.painter(), r.x_range(), r.center().y);
}

/// Drop-down. Returns the option that was picked.
pub fn select(ui: &mut Ui, name: &str, now: usize, options: &[String], width: f32) -> Option<usize> {
    let s = skin();
    let (r, resp) = ui.allocate_exact_size(vec2(width, H), Sense::click());
    let label = options.get(now).map_or("", |o| o.as_str());
    resp.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("{name}: {label}")));
    let p = ui.painter();
    let open = resp.has_focus() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered() || open);
    panel(p, r, RADIUS, s.paper, s.edge.lerp_to_gamma(s.ink, hot * 0.8));
    text(p, pos2(r.min.x + 12.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), s.ink, width - 40.0);
    icon(p, pos2(r.max.x - 15.0, r.center().y), icons::DOWN, s.ink);
    let mut picked = None;
    Popup::menu(&resp).show(|ui| {
        list(ui, width - 12.0, |ui| {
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
        ui.spacing_mut().item_spacing.x = 6.0;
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
    let (r, resp) = ui.allocate_exact_size(vec2(w + 30.0, H), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let b = Rect::from_center_size(pos2(r.min.x + 10.0, r.center().y), Vec2::splat(18.0));
    tick(ui.painter(), b, *on, resp.hovered() || resp.has_focus());
    text(ui.painter(), pos2(r.min.x + 28.0, r.center().y), Align2::LEFT_CENTER, label, s.font(), s.ink, f32::INFINITY);
    resp
}

pub fn tick(p: &Painter, r: Rect, on: bool, hot: bool) {
    let s = skin();
    let edge = if hot || on { s.ink } else { s.mid };
    panel(p, r, 5, if on { s.ink } else { s.paper.gamma_multiply(0.6) }, edge);
    if on {
        icon(p, r.center(), icons::CHECK, s.paper);
    }
}

/// Minus, value, plus. Returns -1, 0 or 1.
pub fn stepper(ui: &mut Ui, name: &str, value: &str, width: f32, lo: bool, hi: bool) -> i32 {
    let s = skin();
    let mut d = 0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if btn("-").width(H).enabled(!lo).tip(&format!("less {name}")).show(ui).clicked() {
            d = -1;
        }
        let (r, _) = ui.allocate_exact_size(vec2(width, H), Sense::hover());
        text(ui.painter(), r.center(), Align2::CENTER_CENTER, value, s.font(), s.ink, width);
        if btn("+").width(H).enabled(!hi).tip(&format!("more {name}")).show(ui).clicked() {
            d = 1;
        }
    });
    d
}

pub fn field(ui: &mut Ui, id: Id, value: &mut String, hint: &str, width: f32, ic: Option<Icon>) -> Response {
    let s = skin();
    let (r, _) = ui.allocate_exact_size(vec2(width, H), Sense::hover());
    let focus = ui.memory(|m| m.has_focus(id));
    panel(ui.painter(), r, RADIUS, s.paper, if focus { s.ink } else { s.edge });
    let left = if let Some(i) = ic {
        icon(ui.painter(), pos2(r.min.x + 17.0, r.center().y), i, if focus { s.ink } else { s.mid });
        32.0
    } else {
        10.0
    };
    let inner = Rect::from_min_max(pos2(r.min.x + left, r.min.y + 2.0), pos2(r.max.x - 8.0, r.max.y - 2.0));
    let edit = TextEdit::singleline(value)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::ZERO)
        .font(s.font())
        .hint_text(RichText::new(hint).color(s.mid).font(s.italic()))
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(0.0, inner.height()))
        .desired_width(inner.width());
    ui.put(inner, edit)
}

pub fn progress(p: &Painter, r: Rect, k: f32) {
    let s = skin();
    fill(p, r, 2, s.tint(0.14));
    fill(p, r.with_max_x(r.min.x + r.width() * k.clamp(0.0, 1.0)), 2, s.ink);
}

/// Modal window. Returns the content's result, and true if it should close.
pub fn dialog<R>(ctx: &Context, title: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let s = skin();
    const PAD: f32 = 20.0;
    let frame = egui::Frame::new()
        .fill(s.raised)
        .stroke(Stroke::new(1.0, s.edge))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .shadow(ctx.global_style().visuals.window_shadow);
    let mut shut = false;
    let m = Modal::new(Id::unique(("dialog", title))).frame(frame).backdrop_color(Color32::from_black_alpha(165)).show(ctx, |ui| {
        let width = width.min(ctx.content_rect().width() - 40.0);
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let (r, _) = ui.allocate_exact_size(vec2(width, 54.0), Sense::hover());
        text(ui.painter(), pos2(r.min.x + PAD, r.center().y + 3.0), Align2::LEFT_CENTER, title, s.big(), s.ink, width - 80.0);
        let b = Rect::from_center_size(pos2(r.max.x - PAD - 8.0, r.center().y + 3.0), Vec2::splat(28.0));
        shut = ui.put(b, |ui: &mut Ui| icon_btn(icons::CLOSE, "close").quiet().height(28.0).show(ui)).clicked();
        let max = ctx.content_rect().height() - 100.0;
        ScrollArea::vertical()
            .max_height(max)
            .min_scrolled_height(max)
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin { left: PAD as i8, right: PAD as i8, top: 6, bottom: PAD as i8 })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        ui.set_width(width - PAD * 2.0);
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
        let (r, _) = ui.allocate_exact_size(vec2(116.0, H), Sense::hover());
        text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, label, s.italic(), s.mid, 116.0);
        add(ui);
    });
}

pub fn note(ui: &mut Ui, t: &str) {
    ui.add(Label::new(RichText::new(t).color(skin().mid).font(skin().italic())).wrap());
}

/// Buttons at the end of a dialog, right to left.
pub fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), H), Layout::right_to_left(Align::Center), add);
}
