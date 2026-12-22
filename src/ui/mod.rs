//! The window. Reads a snapshot of the library each frame and sends commands back to `Core`.

mod deck;
mod dialogs;
mod grid;
mod media;
mod sidebar;
mod theme;
mod viewer;
mod widgets;

use crate::core::{Cmd, Core, Job};
use crate::dither::Recipe;
use crate::model::{Id, Image, *};
use crate::platform::{self, Monitor, Tray};
use eframe::egui::{self, *};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{icons, *};
use widgets::*;

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    All,
    Favorites,
    Folder(Id),
}

/// Smallest window the layout is made for.
pub const MIN_SIZE: Vec2 = vec2(860.0, 580.0);

/// Images being dragged onto a folder.
pub struct Dragged(pub HashSet<Id>);

enum Dialog {
    Settings { autostart: bool },
    Show(Show),
    Dither(dialogs::Studio),
    Rename { id: Id, name: String },
}

struct Toast {
    text: String,
    undo: bool,
    until: Instant,
}

/// Everything a frame needs, taken once at its start.
pub struct Frame {
    pub v: Arc<Vault>,
    pub mons: Vec<Monitor>,
    pub job: Option<(String, usize, usize)>,
}

pub struct App {
    core: Arc<Core>,
    look: Look,
    media: media::Media,
    tray: Option<Tray>,
    view: View,
    sel: HashSet<Id>,
    /// Keyboard position and the fixed end of a shift selection.
    cursor: Option<Id>,
    anchor: Option<Id>,
    /// Bring the cursor into view on the next frame.
    reveal: bool,
    columns: usize,
    search: String,
    /// Folder being named, with the text so far. A missing id means a new folder.
    editing: Option<(Option<Id>, String)>,
    viewing: Option<viewer::Viewer>,
    dialog: Option<Dialog>,
    toasts: Vec<Toast>,
    hide: u8,
    zoom: u32,
    /// Frames until the window size is checked against the new zoom.
    settle: u8,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, core: Arc<Core>, hidden: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        let c = ctx.clone();
        core.on_change(move || c.request_repaint());
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.theme_preference = ThemePreference::Dark;
        });
        let tray = Tray::new(&core, &ctx);
        if !platform::REAL {
            core.notify("Preview build: the desktop only changes on Windows.");
        }
        App {
            look: Look::new(&ctx),
            media: media::Media::new(&ctx, core.store.root.clone()),
            tray,
            view: View::All,
            sel: HashSet::new(),
            cursor: None,
            anchor: None,
            reveal: false,
            columns: 1,
            search: String::new(),
            editing: None,
            viewing: None,
            dialog: None,
            toasts: vec![],
            hide: if hidden { 2 } else { 0 },
            zoom: 0,
            settle: 0,
            core,
        }
    }

    fn go(&mut self, view: View) {
        if self.view != view {
            self.view = view;
            self.clear();
        }
        self.viewing = None;
    }
    fn clear(&mut self) {
        self.sel.clear();
        self.cursor = None;
        self.anchor = None;
    }

    /// Images in the current view, filtered and sorted.
    fn items<'a>(&self, v: &'a Vault) -> Vec<&'a Image> {
        let q = self.search.trim().to_lowercase();
        let mut out: Vec<&Image> = match &self.view {
            View::All => v.images().collect(),
            View::Favorites => v.images().filter(|i| i.fav).collect(),
            View::Folder(id) => v.folder(id).map_or(vec![], |f| f.items.iter().collect()),
        };
        if !q.is_empty() {
            out.retain(|i| i.name.to_lowercase().contains(&q));
        }
        match v.settings.sort {
            // Within one second, later in the list means added later.
            Sort::Newest => {
                out.reverse();
                out.sort_by_key(|i| std::cmp::Reverse(i.added));
            }
            Sort::Oldest => out.sort_by_key(|i| i.added),
            Sort::Name => out.sort_by_cached_key(|i| i.name.to_lowercase()),
            Sort::Largest => out.sort_by_key(|i| std::cmp::Reverse(i.w as u64 * i.h as u64)),
        }
        out
    }

    /* ---- actions, shared by buttons, menus and keys ---- */

    fn set_wallpaper(&self, ids: Vec<Id>) {
        if !ids.is_empty() {
            self.core.send(Cmd::Apply(ids));
        }
    }
    fn open_viewer(&mut self, id: &str) {
        self.viewing = Some(viewer::Viewer::new(id));
        self.cursor = Some(id.to_string());
    }
    fn toggle_fav(&self, ids: &HashSet<Id>) {
        self.core.edit(|v| {
            // mixed selection: make them all favorites first
            let on = !v.images().filter(|i| ids.contains(&i.id)).all(|i| i.fav);
            for f in &mut v.folders {
                f.items.iter_mut().filter(|i| ids.contains(&i.id)).for_each(|i| i.fav = on);
            }
        });
    }
    fn delete(&mut self, ids: &HashSet<Id>) {
        self.core.delete_images(ids);
        self.clear();
    }
    fn undo(&mut self) {
        self.toasts.retain(|t| !t.undo);
        self.core.undo();
    }
    fn move_to(&mut self, ids: &HashSet<Id>, to: &str) {
        let n = self.core.edit(|v| v.move_images(ids, to));
        if n > 0 {
            let name = self.core.vault().folder(to).map_or(String::new(), |f| f.name.clone());
            self.core.notify(format!("Moved {n} to {name}"));
        }
        self.clear();
    }
    fn open_dither(&mut self, id: &str) {
        self.dialog = Some(Dialog::Dither(dialogs::Studio::new(id, Recipe::default())));
    }
    fn open_show(&mut self, source: Source) {
        let v = self.core.vault();
        self.dialog = Some(Dialog::Show(Show { source, ..v.show.clone() }));
    }
    fn target_folder(&self) -> Option<Id> {
        match &self.view {
            View::Folder(id) => Some(id.clone()),
            _ => None,
        }
    }
    fn import(&self, folder: Option<Id>, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.core.job(Job::Import { folder, paths });
        }
    }
    /// The system dialog blocks, so it gets its own thread.
    fn pick(&self, folder: Option<Id>, directories: bool) {
        let core = self.core.clone();
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new().set_title(if directories { "Import folders" } else { "Add images" });
            let got = if directories { d.pick_folders() } else { d.add_filter("Images", &crate::store::FORMATS).pick_files() };
            if let Some(paths) = got {
                core.job(Job::Import { folder, paths });
            }
        });
    }

    /* ---- frame ---- */

    fn keys(&mut self, ctx: &Context, items: &[Id]) {
        if self.dialog.is_some() || self.editing.is_some() || Popup::is_any_open(ctx) {
            return;
        }
        let typing = ctx.text_edit_focused();
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        const NONE: Modifiers = Modifiers::NONE;
        const CTRL: Modifiers = Modifiers::COMMAND;
        if hit(CTRL, Key::F) {
            self.viewing = None;
            ctx.memory_mut(|m| m.request_focus(Id2::search()));
        }
        if typing {
            if hit(NONE, Key::Escape) {
                self.search.clear();
                ctx.memory_mut(|m| m.surrender_focus(Id2::search()));
            }
            return;
        }
        if hit(CTRL, Key::Z) {
            self.undo();
        }
        if hit(CTRL, Key::N) {
            self.editing = Some((None, String::new()));
        }
        let at = self.cursor.as_ref().and_then(|c| items.iter().position(|i| i == c));

        if self.viewing.is_some() {
            if hit(NONE, Key::Escape) || hit(NONE, Key::Space) {
                self.viewing = None;
                self.reveal = true;
                return;
            }
            let step = hit(NONE, Key::ArrowRight) as isize - hit(NONE, Key::ArrowLeft) as isize;
            self.step_viewer(items, step);
        } else {
            if hit(NONE, Key::Escape) {
                self.clear();
            }
            if hit(CTRL, Key::A) {
                self.sel = items.iter().cloned().collect();
            }
            let cols = self.columns as isize;
            for (key, d) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1), (Key::ArrowUp, -cols), (Key::ArrowDown, cols)] {
                let shift = ctx.input(|i| i.modifiers.shift);
                if hit(if shift { Modifiers::SHIFT } else { NONE }, key) && !items.is_empty() {
                    let to = at.map_or(0, |a| a as isize + d);
                    if (0..items.len() as isize).contains(&to) {
                        self.click(items, to as usize, Modifiers { shift, ..NONE });
                        self.reveal = true;
                    }
                }
            }
        }
        let ids = match &self.viewing {
            Some(v) => HashSet::from([v.id.clone()]),
            None => self.sel.clone(),
        };
        if ids.is_empty() {
            return;
        }
        let one = (ids.len() == 1).then(|| ids.iter().next().unwrap().clone());
        // A focused button gets Enter and Space itself.
        let free = ctx.memory(|m| m.focused().is_none());
        if free && hit(NONE, Key::Enter) {
            self.set_wallpaper(items.iter().filter(|i| ids.contains(*i)).cloned().collect());
        }
        if hit(NONE, Key::S) {
            self.toggle_fav(&ids);
        }
        if hit(NONE, Key::Delete) {
            if self.viewing.is_some() {
                self.delete_viewed(items);
            } else {
                self.delete(&ids);
            }
        }
        if let Some(id) = one {
            if free && self.viewing.is_none() && hit(NONE, Key::Space) {
                self.open_viewer(&id);
            }
            if hit(NONE, Key::D) {
                self.open_dither(&id);
            }
            if hit(NONE, Key::F2) {
                self.open_rename(&id);
            }
        }
    }

    fn open_rename(&mut self, id: &str) {
        if let Some(i) = self.core.vault().find(id) {
            self.dialog = Some(Dialog::Rename { id: id.to_string(), name: i.name.clone() });
        }
    }

    /// Click rules: plain selects one, Ctrl toggles, Shift extends from the last plain click.
    fn click(&mut self, items: &[Id], at: usize, m: Modifiers) {
        let id = items[at].clone();
        let from = self.anchor.as_ref().and_then(|a| items.iter().position(|i| i == a));
        if let (true, Some(from)) = (m.shift, from) {
            self.sel = items[from.min(at)..=from.max(at)].iter().cloned().collect();
        } else if m.command {
            if !self.sel.remove(&id) {
                self.sel.insert(id.clone());
            }
            self.anchor = Some(id.clone());
        } else {
            self.sel = HashSet::from([id.clone()]);
            self.anchor = Some(id.clone());
        }
        self.cursor = Some(id);
    }

    fn title_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let s = skin();
        let r = ui.max_rect();
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag = ui.interact(r, ui.scope_id().with("drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if drag.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        title_strip(ui.painter(), r.shrink2(vec2(6.0, 0.0)), "Wallpaper Vault", 14.0);
        let at = |ui: &mut Ui, x: f32, icon: Icon, tip: &str| {
            let b = Rect::from_center_size(pos2(x, r.center().y), vec2(30.0, 22.0));
            fill(ui.painter(), b, s.paper);
            ui.put(b.shrink2(vec2(3.0, 0.0)), |ui: &mut Ui| icon_btn(icon, tip).quiet().height(22.0).show(ui)).clicked()
        };
        if at(ui, r.min.x + 28.0, icons::GEAR, "Settings") {
            self.dialog = Some(Dialog::Settings { autostart: platform::autostart() });
        }
        if at(ui, r.max.x - 88.0, icons::MINIMIZE, "Minimize") {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if at(ui, r.max.x - 58.0, icons::MAXIMIZE, if max { "Restore" } else { "Maximize" }) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        }
        if at(ui, r.max.x - 28.0, icons::CLOSE, "Close") {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        hline(ui.painter(), r.x_range(), r.max.y - s.u);
    }

    /// The window draws its own frame, so it also has to offer its own resize edges.
    fn edges(&self, ctx: &Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let r = ctx.viewport_rect();
        let Some(p) = ctx.input(|i| i.pointer.interact_pos()) else { return };
        let m = 5.0;
        let (w, e, n, s) = (p.x < r.min.x + m, p.x > r.max.x - m, p.y < r.min.y + m, p.y > r.max.y - m);
        use {CursorIcon as C, ResizeDirection as D};
        let (dir, cursor) = match (n, s, w, e) {
            (true, _, true, _) => (D::NorthWest, C::ResizeNwSe),
            (true, _, _, true) => (D::NorthEast, C::ResizeNeSw),
            (_, true, true, _) => (D::SouthWest, C::ResizeNeSw),
            (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
            (true, ..) => (D::North, C::ResizeVertical),
            (_, true, ..) => (D::South, C::ResizeVertical),
            (_, _, true, _) => (D::West, C::ResizeHorizontal),
            (_, _, _, true) => (D::East, C::ResizeHorizontal),
            _ => return,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    /// Applies the interface size, no larger than the screen has room for.
    fn resize(&mut self, ctx: &Context, zoom: u32) {
        if self.zoom != zoom {
            self.zoom = zoom;
            let room = ctx.input(|i| i.viewport().monitor_size).map(|m| m * ctx.zoom_factor());
            // Some of the height belongs to the taskbar.
            let most = room.map_or(2.0, |m| (m.x / MIN_SIZE.x).min(m.y * 0.94 / MIN_SIZE.y));
            ctx.set_zoom_factor((zoom as f32 / 100.0).min(most).max(1.0));
            self.settle = 2;
        } else if self.settle > 0 {
            self.settle -= 1;
            ctx.request_repaint();
            if self.settle == 0 {
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_SIZE));
                let now = ctx.viewport_rect().size();
                if now.x < MIN_SIZE.x || now.y < MIN_SIZE.y {
                    let size = now.max(MIN_SIZE);
                    // Grow around the middle, so the window does not run off the screen.
                    if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(r.min - (size - now) / 2.0));
                    }
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                }
            }
        }
    }

    fn drops(&mut self, ctx: &Context) {
        let (over, dropped) = ctx.input(|i| {
            let d: Vec<PathBuf> = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect();
            (!i.raw.hovered_files.is_empty(), d)
        });
        self.import(self.target_folder(), dropped);
        if over {
            let s = skin();
            let p = ctx.layer_painter(LayerId::new(Order::Tooltip, egui::Id::unique("drop")));
            let r = ctx.content_rect().shrink(12.0);
            dots(&p, r, 10, s.paper);
            outline(&p, r, 3.0, s.ink);
            let v = self.core.vault();
            let to = self.target_folder().and_then(|id| v.folder(&id).map(|f| f.name.clone()));
            let t = format!("Drop to add to {}", to.as_deref().unwrap_or("Unsorted"));
            let b = Rect::from_center_size(r.center(), vec2(line(&p, &t, s.big(), s.ink, 700.0).size().x + 48.0, 64.0));
            pixel_box(&p, b, s.paper, s.ink);
            text(&p, b.center(), Align2::CENTER_CENTER, &t, s.big(), s.ink, 700.0);
        }
    }

    fn toasts(&mut self, ctx: &Context, f: &Frame) {
        for n in self.core.take_notices() {
            let secs = if n.undo { 8 } else { 3 + n.text.len() as u64 / 25 };
            // Only the newest delete can be undone from its message.
            if n.undo {
                self.toasts.retain(|t| !t.undo);
            }
            self.toasts.push(Toast { text: n.text, undo: n.undo, until: Instant::now() + Duration::from_secs(secs) });
        }
        let over = self.toasts.len().saturating_sub(3);
        self.toasts.drain(..over);
        self.toasts.retain(|t| t.until > Instant::now());
        if let Some(t) = self.toasts.iter().map(|t| t.until).min() {
            ctx.request_repaint_after(t.saturating_duration_since(Instant::now()));
        }
        if self.toasts.is_empty() && f.job.is_none() {
            return;
        }
        let s = skin();
        let mut undo = false;
        Area::new(egui::Id::unique("toasts")).order(Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -76.0)).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                if let Some((label, done, total)) = &f.job {
                    let (r, _) = ui.allocate_exact_size(vec2(300.0, 30.0), Sense::hover());
                    pixel_box(ui.painter(), r, s.paper, s.ink);
                    text(ui.painter(), r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, label, s.font(), s.ink, 130.0);
                    if *total > 0 {
                        let bar = Rect::from_min_max(pos2(r.min.x + 134.0, r.min.y + 8.0), pos2(r.max.x - 62.0, r.max.y - 8.0));
                        progress(ui.painter(), bar, *done as f32 / *total as f32);
                        let t = format!("{done}/{total}");
                        text(ui.painter(), r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, &t, s.font(), s.ink, 60.0);
                    }
                }
                let max = (ctx.content_rect().width() - 80.0).min(620.0);
                for t in &self.toasts {
                    let g = line(ui.painter(), &t.text, s.font(), s.paper, max);
                    let w = g.size().x + 28.0 + if t.undo { 62.0 } else { 0.0 };
                    let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
                    pixel_box(ui.painter(), r, s.ink, s.ink);
                    text(ui.painter(), r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, &t.text, s.font(), s.paper, max);
                    if t.undo {
                        let b = Rect::from_min_max(pos2(r.max.x - 62.0, r.min.y + 4.0), pos2(r.max.x - 5.0, r.max.y - 4.0));
                        undo |= ui.put(b, |ui: &mut Ui| btn("Undo").width(57.0).height(22.0).show(ui)).clicked();
                    }
                }
            });
        });
        if undo {
            self.undo();
        }
    }
}

/// Fixed ids for widgets that code needs to focus.
pub struct Id2;
impl Id2 {
    pub fn search() -> egui::Id {
        egui::Id::unique("search")
    }
}

impl eframe::App for App {
    /// Also runs while the window is hidden in the tray.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let v = self.core.vault();
        if let Some(t) = &mut self.tray {
            let now = v.show.history.last().and_then(|h| h.first()).and_then(|id| v.find(id));
            t.sync(v.show.on, v.show.paused, now.map(|i| i.name.as_str()));
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.tray.is_some() && v.show.on && v.settings.tray {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        if self.hide > 0 {
            // eframe shows the window after the first frame, so ask twice
            self.hide -= 1;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let live = self.core.live();
        let f = Frame { v: self.core.vault(), mons: live.monitors, job: live.job };
        self.resize(&ctx, f.v.settings.zoom);
        let names = f.v.folders.iter().flat_map(|x| std::iter::once(x.name.as_str()).chain(x.items.iter().map(|i| i.name.as_str())));
        self.look.cover(&ctx, names);
        self.look.begin(&ctx, theme(&f.v.settings.theme));
        self.media.begin();
        if f.v.show.on && !f.v.show.paused {
            ctx.request_repaint_after(Duration::from_secs(1)); // countdown
        }

        // Things can disappear between frames.
        if let Some(id) = self.core.take_open() {
            self.go(View::Folder(id));
        }
        if matches!(&self.view, View::Folder(id) if f.v.folder(id).is_none()) {
            self.go(View::All);
        }
        let items = self.items(&f.v);
        let ids: Vec<Id> = items.iter().map(|i| i.id.clone()).collect();
        {
            let shown: HashSet<&Id> = ids.iter().collect();
            self.sel.retain(|i| shown.contains(i));
        }
        self.edges(&ctx);
        self.keys(&ctx, &ids);

        let s = skin();
        fill(ui.painter(), ui.max_rect(), s.paper);
        let bare = egui::Frame::NONE;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        Panel::top("title").exact_size(32.0).resizable(false).show_separator_line(false).frame(bare).show(ui, |ui| self.title_bar(ui));
        Panel::bottom("deck").exact_size(62.0).resizable(false).show_separator_line(false).frame(bare).show(ui, |ui| self.deck(ui, &f));
        Panel::left("side").exact_size(232.0).resizable(false).show_separator_line(false).frame(bare).show(ui, |ui| self.sidebar(ui, &f));
        CentralPanel::no_frame().show(ui, |ui| {
            if self.viewing.is_some() {
                self.viewer(ui, &f, &items);
            } else {
                self.grid(ui, &f, &items, &ids);
            }
        });
        outline(ui.painter(), ctx.viewport_rect(), 1.0, s.ink);
        if self.dialog.is_some() {
            dots(ui.painter(), ctx.content_rect(), 10, s.paper);
        }
        self.dialogs(&ctx, &f);
        self.drops(&ctx);
        self.toasts(&ctx, &f);

        if let Some(d) = DragAndDrop::payload::<Dragged>(&ctx)
            && let Some(p) = ctx.pointer_latest_pos()
        {
            let p2 = ctx.layer_painter(LayerId::new(Order::Tooltip, egui::Id::unique("ghost")));
            let t = if d.0.len() == 1 { "1 wallpaper".to_string() } else { format!("{} wallpapers", d.0.len()) };
            let w = line(&p2, &t, s.font(), s.paper, 300.0).size().x + 20.0;
            let r = Rect::from_min_size(p + vec2(14.0, 10.0), vec2(w, 24.0));
            pixel_box(&p2, r, s.ink, s.paper);
            text(&p2, r.center(), Align2::CENTER_CENTER, &t, s.font(), s.paper, 300.0);
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.core.quit();
    }
}
