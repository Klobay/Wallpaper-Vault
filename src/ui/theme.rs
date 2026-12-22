//! The look: two colors, dither patterns for tone, bitmap type and icons.
//!
//! Wallpapers are the only thing on screen with colors of their own.

use crate::dither::bayer;
use eframe::egui::{self, epaint, *};
use std::cell::Cell;

pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    pub ink: Color32,
    pub paper: Color32,
    /// Secondary text. The only third color.
    pub mid: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const THEMES: [Theme; 5] = [
    Theme { key: "night", name: "Night", ink: rgb(0xffffff), paper: rgb(0x000000), mid: rgb(0xa0a0a0) },
    Theme { key: "paper", name: "Paper", ink: rgb(0x000000), paper: rgb(0xffffff), mid: rgb(0x5a5a5a) },
    Theme { key: "pocket", name: "Pocket", ink: rgb(0x18281c), paper: rgb(0xb9c77c), mid: rgb(0x3d5333) },
    Theme { key: "amber", name: "Amber", ink: rgb(0xffb000), paper: rgb(0x180a00), mid: rgb(0xbd7d10) },
    Theme { key: "bench", name: "Bench", ink: rgb(0xffffff), paper: rgb(0x0050a0), mid: rgb(0xb8d4f0) },
];

pub fn theme(key: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.key == key).unwrap_or(&THEMES[0])
}

/// Everything drawing code needs, refreshed once per frame.
#[derive(Clone, Copy)]
pub struct Skin {
    pub ink: Color32,
    pub paper: Color32,
    pub mid: Color32,
    /// One interface pixel, in points. Always a whole number of screen pixels.
    pub u: f32,
    pub body: f32,
    pub title: f32,
    dots: [TextureId; 17],
}

thread_local!(static SKIN: Cell<Option<Skin>> = const { Cell::new(None) });

pub fn skin() -> Skin {
    SKIN.get().expect("skin is set at the start of every frame")
}

const DISPLAY: &str = "display";

impl Skin {
    pub fn font(&self) -> FontId {
        FontId::new(self.body, FontFamily::Proportional)
    }
    pub fn big(&self) -> FontId {
        FontId::new(self.title, FontFamily::Name(DISPLAY.into()))
    }
}

/// Bitmap fonts are only crisp at multiples of their grid. Uses one if it is close enough.
fn snap(target: f32, grid: f32, ppp: f32) -> f32 {
    let k = (target * ppp / grid).round().max(1.0);
    let s = k * grid / ppp;
    if (s - target).abs() <= target * 0.2 { s } else { (target * ppp).round() / ppp }
}

pub struct Look {
    dots: Vec<TextureHandle>,
    fallback: bool,
    applied: Option<(&'static str, u32)>,
}

impl Look {
    pub fn new(ctx: &Context) -> Self {
        fonts(ctx, &[]);
        let opt = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
        let dots = (0..=16)
            .map(|level| {
                let px = (0..16).map(|i| {
                    let on = bayer(i % 4, i / 4, 4) < level as f32 / 16.0;
                    if on { Color32::WHITE } else { Color32::TRANSPARENT }
                });
                ctx.load_texture(format!("dots{level}"), ColorImage::new([4, 4], px.collect()), opt)
            })
            .collect();
        Look { dots, fallback: false, applied: None }
    }

    /// Loads system fonts once a name needs letters the bitmap fonts do not have.
    pub fn cover<'a>(&mut self, ctx: &Context, names: impl Iterator<Item = &'a str>) {
        if self.fallback {
            return;
        }
        if names.flat_map(str::chars).any(|c| c as u32 > 0x24f && !(0x2010..0x2060).contains(&(c as u32))) {
            self.fallback = true;
            let found: Vec<Vec<u8>> = crate::platform::system_fonts().iter().filter_map(|p| std::fs::read(p).ok()).collect();
            fonts(ctx, &found);
        }
    }

    pub fn begin(&mut self, ctx: &Context, t: &'static Theme) {
        let ppp = ctx.pixels_per_point();
        let s = Skin {
            ink: t.ink,
            paper: t.paper,
            mid: t.mid,
            u: ppp.round().max(1.0) / ppp,
            body: snap(12.0, 11.0, ppp),
            title: snap(30.0, 15.0, ppp),
            dots: std::array::from_fn(|i| self.dots[i].id()),
        };
        SKIN.set(Some(s));
        let now = Some((t.key, ppp.to_bits()));
        if self.applied != now {
            self.applied = now;
            ctx.all_styles_mut(|st| style(st, &s));
        }
    }
}

fn fonts(ctx: &Context, extra: &[Vec<u8>]) {
    let mut f = FontDefinitions::empty();
    let mut body = vec!["departure".to_string()];
    f.font_data.insert("departure".into(), FontData::from_static(include_bytes!("../../assets/DepartureMono.ttf")).into());
    f.font_data.insert("jersey".into(), FontData::from_static(include_bytes!("../../assets/Jersey15.ttf")).into());
    for (i, data) in extra.iter().enumerate() {
        f.font_data.insert(format!("sys{i}"), FontData::from_owned(data.clone()).into());
        body.push(format!("sys{i}"));
    }
    let mut display = vec!["jersey".to_string()];
    display.extend(body.iter().cloned());
    f.families.insert(FontFamily::Name(DISPLAY.into()), display);
    f.families.insert(FontFamily::Proportional, body.clone());
    f.families.insert(FontFamily::Monospace, body);
    ctx.set_fonts(f);
}

fn style(st: &mut egui::Style, s: &Skin) {
    let line = Stroke::new(s.u, s.ink);
    st.animation_time = 0.0;
    for f in st.text_styles.values_mut() {
        *f = s.font();
    }
    st.interaction.tooltip_delay = 0.4;
    st.interaction.selectable_labels = false;
    let sp = &mut st.spacing;
    sp.item_spacing = vec2(6.0, 6.0);
    sp.menu_margin = Margin::same(3);
    sp.scroll = egui::style::ScrollStyle::solid();
    sp.scroll.bar_width = 9.0;
    sp.scroll.bar_inner_margin = 6.0;
    sp.scroll.bar_outer_margin = 0.0;
    sp.scroll.foreground_color = true;

    let v = &mut st.visuals;
    v.dark_mode = s.paper.intensity() < 0.5;
    v.override_text_color = Some(s.ink);
    v.weak_text_color = Some(s.mid);
    v.panel_fill = s.paper;
    v.window_fill = s.paper;
    v.window_stroke = Stroke::new(s.u * 2.0, s.ink);
    v.extreme_bg_color = s.paper;
    v.window_shadow = epaint::Shadow::NONE;
    v.popup_shadow = epaint::Shadow::NONE;
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.selection.bg_fill = s.ink;
    v.selection.stroke = Stroke::new(s.u, s.paper);
    v.text_cursor.stroke = Stroke::new(s.u * 2.0, s.ink);
    v.text_cursor.blink = true;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open]
    {
        w.bg_fill = s.ink;
        w.weak_bg_fill = s.paper;
        w.bg_stroke = line;
        w.fg_stroke = Stroke::new(s.u, s.ink);
        w.corner_radius = CornerRadius::ZERO;
        w.expansion = 0.0;
    }
    v.widgets.inactive.fg_stroke.color = s.mid; // resting scroll bar
}

/* ---- drawing ---- */

pub fn snap_rect(p: &Painter, r: Rect) -> Rect {
    let k = p.pixels_per_point();
    let f = |v: f32| (v * k).round() / k;
    Rect::from_min_max(pos2(f(r.min.x), f(r.min.y)), pos2(f(r.max.x), f(r.max.y)))
}

pub fn fill(p: &Painter, r: Rect, c: Color32) {
    solid(p, [snap_rect(p, r)], c);
}

/// Hard-edged rectangles. egui's own rectangles are feathered, which swallows single pixels.
fn solid(p: &Painter, rects: impl IntoIterator<Item = Rect>, c: Color32) {
    let mut m = Mesh::default();
    rects.into_iter().for_each(|r| m.add_colored_rect(r, c));
    p.add(Shape::mesh(m));
}

/// Dither pattern, `level` of 16 pixels set. Anchored to the screen so neighbours line up.
pub fn dots(p: &Painter, r: Rect, level: usize, c: Color32) {
    let s = skin();
    let r = snap_rect(p, r);
    let tile = s.u * 2.0 * 4.0;
    let mut m = Mesh::with_texture(s.dots[level.min(16)]);
    m.add_rect_with_uv(r, Rect::from_min_max((r.min.to_vec2() / tile).to_pos2(), (r.max.to_vec2() / tile).to_pos2()), c);
    p.add(Shape::mesh(m));
}

/// Square outline, `w` interface pixels thick, inside the rectangle.
pub fn outline(p: &Painter, r: Rect, w: f32, c: Color32) {
    p.rect_stroke(snap_rect(p, r), 0.0, Stroke::new(w * skin().u, c), StrokeKind::Inside);
}

/// Box with its corners stepped in by two pixels, the way 1-bit systems drew rounded buttons.
pub fn pixel_box(p: &Painter, r: Rect, bg: Color32, line: Color32) {
    let u = skin().u;
    let r = snap_rect(p, r);
    let (a, b) = (r.min, r.max);
    let n = 2.0 * u;
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let dot = |x: f32, y: f32| bar(x, y, x + u, y + u);
    solid(p, [bar(a.x + u, a.y + u, b.x - u, b.y - u)], bg);
    let edges = [
        bar(a.x + n, a.y, b.x - n, a.y + u),
        bar(a.x + n, b.y - u, b.x - n, b.y),
        bar(a.x, a.y + n, a.x + u, b.y - n),
        bar(b.x - u, a.y + n, b.x, b.y - n),
        dot(a.x + u, a.y + u),
        dot(b.x - n, a.y + u),
        dot(a.x + u, b.y - n),
        dot(b.x - n, b.y - n),
    ];
    solid(p, edges, line);
}

/// Title bar pinstripes.
pub fn stripes(p: &Painter, r: Rect) {
    let s = skin();
    let r = snap_rect(p, r);
    let n = (r.height() / (s.u * 3.0)).ceil() as usize;
    let at = |i: usize| r.min.y + i as f32 * s.u * 3.0;
    solid(p, (0..n).map(|i| Rect::from_min_max(pos2(r.min.x, at(i)), pos2(r.max.x, at(i) + s.u))), s.ink);
}

pub fn hline(p: &Painter, x: Rangef, y: f32) {
    fill(p, Rect::from_x_y_ranges(x, Rangef::new(y, y + skin().u)), skin().ink);
}
pub fn vline(p: &Painter, x: f32, y: Rangef) {
    fill(p, Rect::from_x_y_ranges(Rangef::new(x, x + skin().u), y), skin().ink);
}

/// One line of text, cut with an ellipsis at `max`. Returns where it landed.
pub fn text(p: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, c: Color32, max: f32) -> Rect {
    let g = line(p, s, font, c, max);
    let r = align.anchor_size(pos, g.size());
    let k = p.pixels_per_point();
    let at = pos2((r.min.x * k).round() / k, (r.min.y * k).round() / k);
    p.galley(at, g, c);
    Rect::from_min_size(at, r.size())
}

pub fn line(p: &Painter, s: &str, font: FontId, c: Color32, max: f32) -> std::sync::Arc<Galley> {
    let mut job = epaint::text::LayoutJob::single_section(s.to_string(), TextFormat::simple(font, c));
    job.wrap = epaint::text::TextWrapping { max_width: max.max(0.0), max_rows: 1, break_anywhere: true, ..Default::default() };
    p.layout_job(job)
}

/* ---- icons ---- */

pub type Icon = &'static [&'static str; 11];

pub fn icon(p: &Painter, center: Pos2, i: Icon, c: Color32) {
    let u = skin().u;
    let o = snap_rect(p, Rect::from_center_size(center, Vec2::splat(11.0 * u))).min;
    let mut runs = vec![];
    for (y, row) in i.iter().enumerate() {
        let b = row.as_bytes();
        let mut x = 0;
        while x < b.len() {
            if b[x] != b'#' {
                x += 1;
                continue;
            }
            let from = x;
            while x < b.len() && b[x] == b'#' {
                x += 1;
            }
            let min = o + vec2(from as f32, y as f32) * u;
            runs.push(Rect::from_min_size(min, vec2((x - from) as f32, 1.0) * u));
        }
    }
    solid(p, runs, c);
}

pub mod icons {
    use super::Icon;
    pub const STAR: Icon = &[
        ".....#.....", ".....#.....", "....#.#....", "....#.#....", "####...####", ".#.......#.", "..#.....#..", "..#..#..#..",
        ".#..#.#..#.", ".#.#...#.#.", ".##.....##.",
    ];
    pub const STAR_ON: Icon = &[
        ".....#.....", ".....#.....", "....###....", "....###....", "###########", ".#########.", "..#######..", "..#######..",
        ".####.####.", ".###...###.", ".##.....##.",
    ];
    pub const PLUS: Icon = &[
        "...........", ".....#.....", ".....#.....", ".....#.....", ".....#.....", ".#########.", ".....#.....", ".....#.....",
        ".....#.....", ".....#.....", "...........",
    ];
    pub const CLOSE: Icon = &[
        "...........", ".#.......#.", "..#.....#..", "...#...#...", "....#.#....", ".....#.....", "....#.#....", "...#...#...",
        "..#.....#..", ".#.......#.", "...........",
    ];
    pub const FOLDER: Icon = &[
        "...........", ".####......", "#....#.....", "#.....####.", "#.........#", "#.........#", "#.........#", "#.........#",
        "#.........#", "###########", "...........",
    ];
    pub const GRID: Icon = &[
        "#####.#####", "#...#.#...#", "#...#.#...#", "#...#.#...#", "#####.#####", "...........", "#####.#####", "#...#.#...#",
        "#...#.#...#", "#...#.#...#", "#####.#####",
    ];
    pub const TRASH: Icon = &[
        "....###....", ".#########.", "...........", "..#######..", "..#.#.#.#..", "..#.#.#.#..", "..#.#.#.#..", "..#.#.#.#..",
        "..#.#.#.#..", "..#.....#..", "..#######..",
    ];
    pub const LOCK: Icon = &[
        "...#####...", "..#.....#..", "..#.....#..", "..#.....#..", ".#########.", ".#.......#.", ".#...#...#.", ".#...#...#.",
        ".#.......#.", ".#########.", "...........",
    ];
    pub const DISPLAY: Icon = &[
        "###########", "#.........#", "#.........#", "#.........#", "#.........#", "#.........#", "###########", ".....#.....",
        ".....#.....", "..#######..", "...........",
    ];
    pub const PLAY: Icon = &[
        "..#........", "..###......", "..#####....", "..######...", "..#######..", "..########.", "..#######..", "..######...",
        "..#####....", "..###......", "..#........",
    ];
    pub const PAUSE: Icon = &[
        "...........", "..###.###..", "..###.###..", "..###.###..", "..###.###..", "..###.###..", "..###.###..", "..###.###..",
        "..###.###..", "..###.###..", "...........",
    ];
    pub const NEXT: Icon = &[
        "...........", ".#......##.", ".###....##.", ".#####..##.", ".######.##.", ".#########.", ".######.##.", ".#####..##.",
        ".###....##.", ".#......##.", "...........",
    ];
    pub const PREV: Icon = &[
        "...........", ".##......#.", ".##....###.", ".##..#####.", ".##.######.", ".#########.", ".##.######.", ".##..#####.",
        ".##....###.", ".##......#.", "...........",
    ];
    pub const SEARCH: Icon = &[
        "..####.....", ".#....#....", "#......#...", "#......#...", "#......#...", "#......#...", ".#....#....", "..####.#...",
        ".......##..", "........##.", ".........##",
    ];
    pub const DOWN: Icon = &[
        "...........", "...........", "...........", "...........", ".#########.", "..#######..", "...#####...", "....###....",
        ".....#.....", "...........", "...........",
    ];
    pub const LEFT: Icon = &[
        "...........", ".....#.....", "....#......", "...#.......", "..#........", ".#########.", "..#........", "...#.......",
        "....#......", ".....#.....", "...........",
    ];
    pub const CHECK: Icon = &[
        "...........", ".........#.", "........##.", ".......##..", "......##...", "#....##....", "##..##.....", ".####......",
        "..##.......", "...........", "...........",
    ];
    pub const GEAR: Icon = &[
        "....###....", ".##.###.##.", ".#########.", "..###.###..", "###.....###", "###.....###", "###.....###", "..###.###..",
        ".#########.", ".##.###.##.", "....###....",
    ];
    pub const DITHER: Icon = &[
        "#.#.#.#.#.#", ".#.#.#.#.#.", "#.#.#.#.#.#", ".#...#...#.", "#.#.#.#.#.#", "...#...#...", "#...#...#..", "...........",
        "..#...#...#", "...........", "#...#...#..",
    ];
    pub const REFRESH: Icon = &[
        "...####..#.", "..#....#.#.", ".#......##.", ".#....####.", "...........", "...........", ".####....#.", ".##......#.",
        ".#.#....#..", ".#..####...", "...........",
    ];
    pub const MINIMIZE: Icon = &[
        "...........", "...........", "...........", "...........", "...........", "...........", "...........", "...........",
        "..#######..", "...........", "...........",
    ];
    pub const MAXIMIZE: Icon = &[
        "...........", "...........", "..#######..", "..#######..", "..#.....#..", "..#.....#..", "..#.....#..", "..#.....#..",
        "..#######..", "...........", "...........",
    ];
    pub const PENCIL: Icon = &[
        "........##.", ".......#..#", "......#...#", ".....#...#.", "....#...#..", "...#...#...", "..#...#....", ".##..#.....",
        ".#.##......", ".##........", "...........",
    ];
    pub const EYE: Icon = &[
        "...........", "...........", "...#####...", ".##.....##.", "#...###...#", "#...###...#", "#...###...#", ".##.....##.",
        "...#####...", "...........", "...........",
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c: Color32| {
            let c = Rgba::from(c);
            0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05
        };
        let (a, b) = (l(a), l(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_theme_is_readable() {
        for t in THEMES {
            assert!(contrast(t.ink, t.paper) >= 7.0, "{} ink {}", t.name, contrast(t.ink, t.paper));
            assert!(contrast(t.mid, t.paper) >= 4.5, "{} mid {}", t.name, contrast(t.mid, t.paper));
        }
    }

    #[test]
    fn fonts_snap_to_whole_grid_steps() {
        assert_eq!(snap(12.0, 11.0, 1.0), 11.0);
        assert_eq!(snap(12.0, 11.0, 2.0), 11.0);
        assert_eq!(snap(30.0, 15.0, 1.0), 30.0);
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let s = snap(12.0, 11.0, ppp);
            assert!((9.5..=14.5).contains(&s), "{ppp}: {s}");
        }
    }
}
