//! The look: soft dark cards over a slowly moving dither, pixel type for headings.
//! The background picks up the color of the wallpaper in use. Pictures are never drawn over with effects.

use crate::dither::bayer;
use eframe::egui::{self, epaint, *};
use std::cell::Cell;

pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    /// Text and filled buttons.
    pub ink: Color32,
    /// Behind everything.
    pub paper: Color32,
    /// Secondary text.
    pub mid: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const THEMES: [Theme; 5] = [
    Theme { key: "night", name: "night", ink: rgb(0xe8e8e8), paper: rgb(0x0b0b0b), mid: rgb(0x8c8c8c) },
    Theme { key: "paper", name: "paper", ink: rgb(0x1a1a1a), paper: rgb(0xe9e9e6), mid: rgb(0x595957) },
    Theme { key: "pocket", name: "pocket", ink: rgb(0xc4d68a), paper: rgb(0x0d140b), mid: rgb(0x869a5c) },
    Theme { key: "amber", name: "amber", ink: rgb(0xffbe4d), paper: rgb(0x120a03), mid: rgb(0xb58238) },
    Theme { key: "bench", name: "bench", ink: rgb(0xe3eeff), paper: rgb(0x081730), mid: rgb(0x86a3cf) },
];

pub fn theme(key: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.key == key).unwrap_or(&THEMES[0])
}

pub const CARD_RADIUS: u8 = 12;
pub const RADIUS: u8 = 6;

/// Everything drawing code needs, refreshed once per frame.
#[derive(Clone, Copy)]
pub struct Skin {
    pub ink: Color32,
    pub paper: Color32,
    pub mid: Color32,
    /// Card surface, seen through a little.
    pub card: Color32,
    /// Solid surface for menus and dialogs.
    pub raised: Color32,
    /// Hairline around cards.
    pub line: Color32,
    /// Outline of things that can be clicked.
    pub edge: Color32,
    pub dark: bool,
    /// One pixel of an icon, in points. Always a whole number of screen pixels.
    pub u: f32,
    ppp: f32,
    dots: [TextureId; 17],
    fade: TextureId,
}

thread_local!(static SKIN: Cell<Option<Skin>> = const { Cell::new(None) });

pub fn skin() -> Skin {
    SKIN.get().expect("skin is set at the start of every frame")
}

const DISPLAY: &str = "display";
const BOLD: &str = "bold";
const ITALIC: &str = "italic";

impl Skin {
    pub fn font(&self) -> FontId {
        FontId::new(13.0, FontFamily::Proportional)
    }
    pub fn small(&self) -> FontId {
        FontId::new(11.0, FontFamily::Proportional)
    }
    pub fn bold(&self) -> FontId {
        FontId::new(13.0, FontFamily::Name(BOLD.into()))
    }
    pub fn bold_small(&self) -> FontId {
        FontId::new(11.0, FontFamily::Name(BOLD.into()))
    }
    pub fn italic(&self) -> FontId {
        FontId::new(13.0, FontFamily::Name(ITALIC.into()))
    }
    pub fn big(&self) -> FontId {
        self.pixel(16.0)
    }
    /// Pixel type, at the nearest size where its pixels are whole screen pixels.
    pub fn pixel(&self, size: f32) -> FontId {
        FontId::new(pixel_size(size, self.ppp), FontFamily::Name(DISPLAY.into()))
    }
    /// `ink` laid thinly over whatever is behind it.
    pub fn tint(&self, a: f32) -> Color32 {
        self.ink.gamma_multiply(a)
    }
}

fn pixel_size(size: f32, ppp: f32) -> f32 {
    (size * ppp / 8.0).round().max(1.0) * 8.0 / ppp
}

pub struct Look {
    dots: Vec<TextureHandle>,
    /// Transparent to black, top to bottom. Behind names on pictures.
    fade: TextureHandle,
    scan: TextureHandle,
    vignette: TextureHandle,
    waves: Waves,
    glow: Color32,
    fallback: bool,
    applied: Option<(&'static str, u32)>,
}

impl Look {
    pub fn new(ctx: &Context) -> Self {
        fonts(ctx, &[]);
        let tile = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
        let dots = (0..=16)
            .map(|level| {
                let px = (0..16).map(|i| {
                    let on = bayer(i % 4, i / 4, 4) < level as f32 / 16.0;
                    if on { Color32::WHITE } else { Color32::TRANSPARENT }
                });
                ctx.load_texture(format!("dots{level}"), ColorImage::new([4, 4], px.collect()), tile)
            })
            .collect();
        let fade = (0..32).map(|i| Color32::from_black_alpha((i as f32 / 31.0 * 215.0) as u8)).collect();
        let scan = vec![Color32::TRANSPARENT, Color32::TRANSPARENT, Color32::from_black_alpha(36)];
        const N: usize = 64;
        let vignette = (0..N * N).map(|i| {
            let at = |v: usize| (v as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let d = at(i % N).hypot(at(i / N)) / std::f32::consts::SQRT_2;
            Color32::from_black_alpha((((d - 0.55) / 0.45).clamp(0.0, 1.0) * 150.0) as u8)
        });
        Look {
            dots,
            fade: ctx.load_texture("fade", ColorImage::new([1, 32], fade), TextureOptions::LINEAR),
            scan: ctx.load_texture("scan", ColorImage::new([1, 3], scan), tile),
            vignette: ctx.load_texture("vignette", ColorImage::new([N, N], vignette.collect()), TextureOptions::LINEAR),
            waves: Waves::default(),
            glow: Color32::from_gray(200),
            fallback: false,
            applied: None,
        }
    }

    /// Loads system fonts once a name needs letters the bundled fonts do not have.
    pub fn cover<'a>(&mut self, ctx: &Context, names: impl Iterator<Item = &'a str>) {
        if self.fallback {
            return;
        }
        let have = |c: char| matches!(c as u32, 0..=0x24f | 0x300..=0x52f | 0x1e00..=0x1eff | 0x2010..=0x2060);
        if names.flat_map(str::chars).any(|c| !have(c)) {
            self.fallback = true;
            let found: Vec<Vec<u8>> = crate::platform::system_fonts().iter().filter_map(|p| std::fs::read(p).ok()).collect();
            fonts(ctx, &found);
        }
    }

    pub fn begin(&mut self, ctx: &Context, t: &'static Theme) {
        let ppp = ctx.pixels_per_point();
        let mix = |k: f32| t.paper.lerp_to_gamma(t.ink, k);
        let s = Skin {
            ink: t.ink,
            paper: t.paper,
            mid: t.mid,
            card: mix(0.03).gamma_multiply(0.84),
            raised: mix(0.045),
            line: mix(0.13),
            edge: mix(0.24),
            dark: t.paper.intensity() < 0.5,
            u: ppp.round().max(1.0) / ppp,
            ppp,
            dots: std::array::from_fn(|i| self.dots[i].id()),
            fade: self.fade.id(),
        };
        SKIN.set(Some(s));
        let now = Some((t.key, ppp.to_bits()));
        if self.applied != now {
            self.applied = now;
            ctx.all_styles_mut(|st| style(st, &s));
        }
    }

    /// The moving dither behind the cards, in the color of the current wallpaper, seen through scanlines.
    pub fn background(&mut self, ctx: &Context, p: &Painter, r: Rect, moving: bool, mood: Option<Color32>) {
        let s = skin();
        p.rect_filled(r, 0.0, s.paper);
        let want = mood.unwrap_or(s.ink);
        // Drifts to a new color instead of jumping.
        self.glow = if moving { self.glow.lerp_to_gamma(want, 0.06) } else { want };
        let mouse = ctx.pointer_latest_pos().map_or(pos2(0.5, 0.5), |m| ((m - r.min) / r.size()).to_pos2());
        let (t, cell) = self.waves.draw(ctx, r.size(), mouse, moving);
        let size = t.resolution_vec2() * cell;
        let all = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let p = p.with_clip_rect(r);
        p.image(t.id(), Rect::from_min_size(r.min, size), all, self.glow.gamma_multiply(if s.dark { 0.3 } else { 0.35 }));
        if s.dark {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, r.height() / (3.0 * s.u)));
            p.image(self.scan.id(), r, uv, Color32::WHITE);
            p.image(self.vignette.id(), r, all, Color32::WHITE);
        }
    }
}

/// Four sine waves and a glow under the pointer, thresholded with a Bayer matrix.
#[derive(Default)]
struct Waves {
    size: [usize; 2],
    /// Points per dither cell.
    cell: f32,
    /// Distance of every cell from the middle.
    far: Vec<f32>,
    tex: Option<TextureHandle>,
    last: f64,
    phase: f32,
}

/// Seconds between background frames.
const BEAT: f64 = 0.06;

impl Waves {
    fn draw(&mut self, ctx: &Context, room: Vec2, mouse: Pos2, moving: bool) -> (&TextureHandle, f32) {
        // Bigger cells on huge windows, so the work per frame stays bounded.
        let cell = (4.0f32).max((room.x * room.y / 130_000.0).sqrt().ceil());
        let size = [(room.x / cell).ceil().max(1.0) as usize, (room.y / cell).ceil().max(1.0) as usize];
        let now = ctx.input(|i| i.time);
        let resized = size != self.size;
        if resized {
            self.size = size;
            self.cell = cell;
            let (hw, hh) = (size[0] as f32 / 2.0, size[1] as f32 / 2.0);
            self.far = (0..size[0] * size[1]).map(|i| ((i % size[0]) as f32 - hw).hypot((i / size[0]) as f32 - hh)).collect();
        }
        if moving {
            ctx.request_repaint_after_secs(BEAT as f32);
        }
        if resized || self.tex.is_none() || moving && now - self.last >= BEAT * 0.8 {
            if moving {
                self.phase += (now - self.last).min(0.2) as f32 / 4.0;
            }
            self.last = now;
            let img = self.frame(mouse);
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::NEAREST),
                None => self.tex = Some(ctx.load_texture("waves", img, TextureOptions::NEAREST)),
            }
        }
        (self.tex.as_ref().expect("made above"), self.cell)
    }

    fn frame(&self, mouse: Pos2) -> ColorImage {
        let [w, h] = self.size;
        let s = self.phase;
        let (cx, cy) = (mouse.x * w as f32, mouse.y * h as f32);
        let across: Vec<f32> = (0..w).map(|i| (i as f32 * 0.04 + s).sin()).collect();
        let slant: Vec<f32> = (0..w + h).map(|i| (i as f32 * 0.03 + s * 0.5).sin()).collect();
        let mut px = Vec::with_capacity(w * h);
        for j in 0..h {
            let down = (j as f32 * 0.06 - s * 0.8).sin();
            for i in 0..w {
                let v = (across[i] + down + slant[i + j] + (self.far[j * w + i] * 0.05 - s).sin() + 4.0) / 8.0;
                let glow = (1.0 - (i as f32 - cx).hypot(j as f32 - cy) / 90.0).max(0.0);
                let on = v * v * 0.45 + glow * 0.25 > bayer(i as u32 % 4, j as u32 % 4, 4) * 0.55 + 0.12;
                px.push(if on { Color32::WHITE } else { Color32::TRANSPARENT });
            }
        }
        ColorImage::new([w, h], px)
    }
}

fn fonts(ctx: &Context, extra: &[Vec<u8>]) {
    let mut f = FontDefinitions::empty();
    let own: [(&str, &'static [u8]); 4] = [
        ("regular", include_bytes!("../../assets/JetBrainsMono-Regular.ttf")),
        (BOLD, include_bytes!("../../assets/JetBrainsMono-Bold.ttf")),
        (ITALIC, include_bytes!("../../assets/JetBrainsMono-Italic.ttf")),
        (DISPLAY, include_bytes!("../../assets/Silkscreen-Regular.ttf")),
    ];
    for (name, data) in own {
        f.font_data.insert(name.into(), FontData::from_static(data).into());
    }
    let mut rest = vec!["regular".to_string()];
    for (i, data) in extra.iter().enumerate() {
        f.font_data.insert(format!("sys{i}"), FontData::from_owned(data.clone()).into());
        rest.push(format!("sys{i}"));
    }
    for name in [BOLD, ITALIC, DISPLAY] {
        let list = std::iter::once(name.to_string()).chain(rest.iter().cloned()).collect();
        f.families.insert(FontFamily::Name(name.into()), list);
    }
    f.families.insert(FontFamily::Proportional, rest.clone());
    f.families.insert(FontFamily::Monospace, rest);
    ctx.set_fonts(f);
}

fn style(st: &mut egui::Style, s: &Skin) {
    st.animation_time = 0.16;
    for f in st.text_styles.values_mut() {
        *f = s.font();
    }
    st.interaction.tooltip_delay = 0.4;
    st.interaction.selectable_labels = false;
    let sp = &mut st.spacing;
    sp.item_spacing = vec2(8.0, 8.0);
    sp.menu_margin = Margin::same(5);
    sp.scroll = egui::style::ScrollStyle::solid();
    sp.scroll.bar_width = 6.0;
    sp.scroll.bar_inner_margin = 6.0;
    sp.scroll.bar_outer_margin = 0.0;
    sp.scroll.foreground_color = true;

    let v = &mut st.visuals;
    v.dark_mode = s.dark;
    v.override_text_color = Some(s.ink);
    v.weak_text_color = Some(s.mid);
    v.panel_fill = s.paper;
    v.window_fill = s.raised;
    v.window_stroke = Stroke::new(1.0, s.edge);
    v.extreme_bg_color = Color32::TRANSPARENT; // scroll bar track
    let shadow = epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color: Color32::from_black_alpha(150) };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    v.menu_corner_radius = CornerRadius::same(10);
    v.selection.bg_fill = s.tint(0.3);
    v.selection.stroke = Stroke::new(1.0, s.ink);
    v.text_cursor.stroke = Stroke::new(1.5, s.ink);
    v.text_cursor.blink = true;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open]
    {
        w.bg_fill = s.raised;
        w.weak_bg_fill = s.raised;
        w.bg_stroke = Stroke::new(1.0, s.edge);
        w.fg_stroke = Stroke::new(1.0, s.mid);
        w.corner_radius = CornerRadius::same(3);
        w.expansion = 0.0;
    }
    v.widgets.inactive.fg_stroke.color = s.edge; // resting scroll bar
}

/* ---- drawing ---- */

pub fn snap_rect(p: &Painter, r: Rect) -> Rect {
    let k = p.pixels_per_point();
    let f = |v: f32| (v * k).round() / k;
    Rect::from_min_max(pos2(f(r.min.x), f(r.min.y)), pos2(f(r.max.x), f(r.max.y)))
}

pub fn fill(p: &Painter, r: Rect, radius: u8, c: Color32) {
    p.rect_filled(snap_rect(p, r), CornerRadius::same(radius), c);
}

/// Outline `w` points thick, inside the rectangle.
pub fn outline(p: &Painter, r: Rect, radius: u8, w: f32, c: Color32) {
    p.rect_stroke(snap_rect(p, r), CornerRadius::same(radius), Stroke::new(w, c), StrokeKind::Inside);
}

pub fn panel(p: &Painter, r: Rect, radius: u8, bg: Color32, line: Color32) {
    p.rect(snap_rect(p, r), CornerRadius::same(radius), bg, Stroke::new(1.0, line), StrokeKind::Inside);
}

/// One of the big surfaces the window is made of.
pub fn card(p: &Painter, r: Rect) {
    let s = skin();
    let shadow = epaint::Shadow { offset: [0, 8], blur: 30, spread: 0, color: Color32::from_black_alpha(if s.dark { 120 } else { 30 }) };
    p.add(shadow.as_shape(r, CornerRadius::same(CARD_RADIUS)));
    panel(p, r, CARD_RADIUS, s.card, s.line);
}

/// A picture with rounded corners.
pub fn picture(p: &Painter, r: Rect, radius: u8, tex: TextureId, uv: Rect) {
    p.add(epaint::RectShape::filled(snap_rect(p, r), CornerRadius::same(radius), Color32::WHITE).with_texture(tex, uv));
}

/// Darkens the bottom of a picture so a name can sit on it.
pub fn fade(p: &Painter, r: Rect, radius: u8) {
    let c = CornerRadius { nw: 0, ne: 0, sw: radius, se: radius };
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    p.add(epaint::RectShape::filled(snap_rect(p, r), c, Color32::WHITE).with_texture(skin().fade, uv));
}

/// Dither pattern, `level` of 16 pixels set. Anchored to the screen so neighbours line up.
pub fn dots(p: &Painter, r: Rect, radius: u8, level: usize, c: Color32) {
    let s = skin();
    let r = snap_rect(p, r);
    let tile = s.u * 2.0 * 4.0;
    let uv = Rect::from_min_max((r.min.to_vec2() / tile).to_pos2(), (r.max.to_vec2() / tile).to_pos2());
    p.add(epaint::RectShape::filled(r, CornerRadius::same(radius), c).with_texture(s.dots[level.min(16)], uv));
}

pub fn hline(p: &Painter, x: Rangef, y: f32) {
    p.rect_filled(snap_rect(p, Rect::from_x_y_ranges(x, Rangef::new(y, y + 1.0))), 0.0, skin().line);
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

/// Hard-edged rectangles. egui's own rectangles are feathered, which swallows single pixels.
fn solid(p: &Painter, rects: impl IntoIterator<Item = Rect>, c: Color32) {
    let mut m = Mesh::default();
    rects.into_iter().for_each(|r| m.add_colored_rect(r, c));
    p.add(Shape::mesh(m));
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
    pub const STOP: Icon = &[
        "...........", "...........", "..#######..", "..#######..", "..#######..", "..#######..", "..#######..", "..#######..",
        "..#######..", "...........", "...........",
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
    fn pixel_type_lands_on_whole_pixels() {
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            for size in [16.0, 24.0] {
                let s = pixel_size(size, ppp);
                assert!((s * ppp / 8.0).fract().abs() < 1e-3 && (s - size).abs() <= 4.0, "{ppp} {size} {s}");
            }
        }
    }

    #[test]
    fn background_is_a_sparse_pattern_that_moves() {
        let mut w = Waves { size: [80, 60], cell: 4.0, far: vec![0.0; 80 * 60], ..Default::default() };
        let a = w.frame(pos2(0.5, 0.5));
        let lit = a.pixels().iter().filter(|c| **c == Color32::WHITE).count();
        assert!((1..80 * 60 * 2 / 3).contains(&lit), "{lit}");
        w.phase = 1.0;
        assert_ne!(a.pixels(), w.frame(pos2(0.5, 0.5)).pixels());
    }
}
