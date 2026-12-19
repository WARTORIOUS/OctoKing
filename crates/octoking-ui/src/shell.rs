use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, CornerRadius, Id, Key, LayerId, Layout, Order, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use octoking_core::{
    platform, IconId, IpcRequest, IpcServerHandle, ModuleCategory, ModuleCommand, ModuleMeta,
    ModuleRegistry, NotifyLevel, OctoModule, ServiceContext, SettingsStore,
};

use crate::common::{
    draw_bottom_right_grip, draw_maximize_glyph, interact_remaining_resize_handles,
    interact_top_resize_handles, notify_accent_color, paint_horizontal_gradient,
    paint_titlebar_button, panic_message, render_confirm_close_modal, render_credits_modal,
    spawn_octoking_module, ConfirmCloseOutcome, CreditsWindowState, NotificationToast,
    PpmDumpState, ShortcutCallbacks,
};
use crate::icons::IconCache;
use crate::theme::{active_palette, apply_theme, RetroPalette, ThemePreset};
use crate::widgets::{
    classic_button, classic_separator, classic_toggle_button, classic_vertical_separator,
    draw_bevel_rect,
};
use crate::win_icon::WinIconCache;

const ICON_CELL_W: f32 = 88.0;
const ICON_CELL_H: f32 = 74.0;
const ICON_PAD_X: f32 = 12.0;
const ICON_PAD_Y: f32 = 12.0;
const ICON_STEP_X: f32 = ICON_CELL_W + 8.0;
const ICON_STEP_Y: f32 = ICON_CELL_H + 6.0;
const START_MENU_DEFAULT_SIZE: [f32; 2] = [380.0, 440.0];
const START_MENU_MIN_SIZE: [f32; 2] = [300.0, 260.0];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustomDesktopItem {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
    pub is_folder: bool,
}

#[derive(Clone)]
enum DesktopIconEntry {
    BuiltIn {
        id: String,
        label: String,
        icon: IconId,
        is_module: bool,
    },
    Custom(CustomDesktopItem),
}

impl DesktopIconEntry {
    fn id(&self) -> &str {
        match self {
            Self::BuiltIn { id, .. } => id,
            Self::Custom(item) => &item.id,
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::BuiltIn { label, .. } => label,
            Self::Custom(item) => &item.label,
        }
    }
}

struct NewFolderModal {
    open: bool,
    name: String,
    base_dir: PathBuf,
}

struct RenameDesktopItemModal {
    item_id: String,
    label: String,
}

enum PendingDesktopDialog {
    AddFile,
    LinkFolder,
}

const WIN_MIN_W: f32 = 240.0;
const WIN_MIN_H: f32 = 160.0;
const WIN_VISIBLE_HANDLE_W: f32 = 80.0;
const WIN_VISIBLE_HANDLE_H: f32 = 32.0;

struct WindowInstance {
    id: u64,
    module_id: String,
    title: String,
    icon: IconId,
    rect: Rect,
    restore_rect: Option<Rect>,
    minimized: bool,
    maximized: bool,
    module: Option<Box<dyn OctoModule>>,
    crashed: Option<String>,
}

pub fn marquee_selected_ids(
    marquee: Rect,
    items: &[(String, Rect)],
    base_selection: &HashSet<String>,
) -> HashSet<String> {
    let mut selected = base_selection.clone();
    for (id, rect) in items {
        if marquee.intersects(*rect) {
            selected.insert(id.clone());
        }
    }
    selected
}

pub fn clamp_group_drag_delta(
    positions: &[[f32; 2]],
    delta: Vec2,
    max_rel_x: f32,
    max_rel_y: f32,
) -> Vec2 {
    if positions.is_empty() {
        return Vec2::ZERO;
    }
    let mut min_dx = f32::NEG_INFINITY;
    let mut max_dx = f32::INFINITY;
    let mut min_dy = f32::NEG_INFINITY;
    let mut max_dy = f32::INFINITY;
    for &[px, py] in positions {
        min_dx = min_dx.max(-px);
        max_dx = max_dx.min(max_rel_x - px);
        min_dy = min_dy.max(-py);
        max_dy = max_dy.min(max_rel_y - py);
    }
    if min_dx > max_dx {
        min_dx = 0.0;
        max_dx = 0.0;
    }
    if min_dy > max_dy {
        min_dy = 0.0;
        max_dy = 0.0;
    }
    Vec2::new(delta.x.clamp(min_dx, max_dx), delta.y.clamp(min_dy, max_dy))
}

pub fn snap_position_to_grid(pos: [f32; 2], max_rel_x: f32, max_rel_y: f32) -> [f32; 2] {
    let col = ((pos[0] - ICON_PAD_X) / ICON_STEP_X).round().max(0.0);
    let row = ((pos[1] - ICON_PAD_Y) / ICON_STEP_Y).round().max(0.0);
    [
        (ICON_PAD_X + col * ICON_STEP_X).clamp(0.0, max_rel_x),
        (ICON_PAD_Y + row * ICON_STEP_Y).clamp(0.0, max_rel_y),
    ]
}

fn desktop_icon_max_rows(desktop_height: f32) -> usize {
    let usable = desktop_height - ICON_PAD_Y * 2.0 - ICON_CELL_H;
    if usable < 0.0 {
        1
    } else {
        (usable / ICON_STEP_Y).floor() as usize + 1
    }
}

fn clamp_window_rect(rect: Rect, desktop_rect: Rect) -> Rect {
    let max_w = desktop_rect.width().max(WIN_MIN_W);
    let max_h = desktop_rect.height().max(WIN_MIN_H);
    let w = rect.width().clamp(WIN_MIN_W, max_w);
    let h = rect.height().clamp(WIN_MIN_H, max_h);
    let min_x = desktop_rect.left();
    let max_x = (desktop_rect.right() - WIN_VISIBLE_HANDLE_W.min(w)).max(min_x);
    let min_y = desktop_rect.top();
    let max_y = (desktop_rect.bottom() - WIN_VISIBLE_HANDLE_H.min(h)).max(min_y);
    let x = rect.left().clamp(min_x, max_x);
    let y = rect.top().clamp(min_y, max_y);
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}

fn compute_cascade_rects(count: usize, desktop_rect: Rect) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let step = 28.0;
    let pad = 16.0;
    let avail_w = (desktop_rect.width() - pad * 2.0).max(WIN_MIN_W);
    let avail_h = (desktop_rect.height() - pad * 2.0).max(WIN_MIN_H);
    let win_w = (desktop_rect.width() * 0.68).clamp(WIN_MIN_W, avail_w);
    let win_h = (desktop_rect.height() * 0.68).clamp(WIN_MIN_H, avail_h);
    let max_steps_x = ((desktop_rect.width() - pad - win_w) / step).floor().max(0.0) as usize;
    let max_steps_y = ((desktop_rect.height() - pad - win_h) / step).floor().max(0.0) as usize;
    let wrap = max_steps_x.min(max_steps_y) + 1;
    (0..count)
        .map(|i| {
            let s = (i % wrap) as f32;
            let raw = Rect::from_min_size(
                Pos2::new(
                    desktop_rect.left() + pad + s * step,
                    desktop_rect.top() + pad + s * step,
                ),
                Vec2::new(win_w, win_h),
            );
            clamp_window_rect(raw, desktop_rect)
        })
        .collect()
}

fn compute_tile_rects(count: usize, desktop_rect: Rect) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let cols = (count as f32).sqrt().ceil() as usize;
    let rows = count.div_ceil(cols);
    let cell_w = desktop_rect.width() / cols as f32;
    let cell_h = desktop_rect.height() / rows as f32;
    (0..count)
        .map(|i| {
            let r = i / cols;
            let c = i % cols;
            let is_last_in_last_row = r == rows - 1 && i == count - 1;
            let x0 = desktop_rect.left() + c as f32 * cell_w;
            let x1 = if is_last_in_last_row {
                desktop_rect.right()
            } else {
                desktop_rect.left() + (c + 1) as f32 * cell_w
            };
            let y0 = desktop_rect.top() + r as f32 * cell_h;
            let y1 = if r == rows - 1 {
                desktop_rect.bottom()
            } else {
                desktop_rect.top() + (r + 1) as f32 * cell_h
            };
            Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
        })
        .collect()
}

fn next_cycle_window_id(sorted_ids: &[u64], active_id: Option<u64>, reverse: bool) -> Option<u64> {
    if sorted_ids.is_empty() {
        return None;
    }
    let len = sorted_ids.len();
    let idx = active_id.and_then(|id| sorted_ids.iter().position(|&w| w == id));
    let next_idx = match (idx, reverse) {
        (Some(i), false) => (i + 1) % len,
        (Some(i), true) => (i + len - 1) % len,
        (None, false) => 0,
        (None, true) => len - 1,
    };
    Some(sorted_ids[next_idx])
}

pub struct OctoShell {
    registry: ModuleRegistry,
    service_ctx: ServiceContext,
    icons: IconCache,
    win_icons: WinIconCache,
    windows: Vec<WindowInstance>,
    next_window_id: u64,
    active_window_id: Option<u64>,
    theme: ThemePreset,
    start_menu_open: bool,
    start_menu_size: [f32; 2],
    start_button_rect: Option<Rect>,
    launcher_search: String,
    selected_category: Option<ModuleCategory>,
    credits: CreditsWindowState,
    always_on_top: bool,
    desktop_shortcuts_checked: bool,
    notifications: Vec<NotificationToast>,
    ipc_rx: Option<mpsc::Receiver<IpcRequest>>,
    _ipc_server: Option<IpcServerHandle>,
    shortcuts: Option<ShortcutCallbacks>,
    confirm_close_id: Option<u64>,
    desktop_icon_positions: HashMap<String, [f32; 2]>,
    custom_desktop_items: Vec<CustomDesktopItem>,
    selected_desktop_icons: HashSet<String>,
    snap_to_grid: bool,
    marquee_start: Option<Pos2>,
    marquee_current: Option<Pos2>,
    marquee_base_selection: HashSet<String>,
    desktop_has_focus: bool,
    new_folder_modal: NewFolderModal,
    rename_modal: Option<RenameDesktopItemModal>,
    pending_desktop_dialog: Option<PendingDesktopDialog>,
    last_desktop_click: Option<(String, Instant)>,
    cascade_offset: usize,
    pending_open_requests: Vec<(String, Option<PathBuf>, bool)>,
    last_desktop_rect: Rect,
    pending_move_to_top: VecDeque<u64>,
    /// Desktop Hub is shown full screen (persisted as `desktop_fullscreen`).
    fullscreen: bool,
    startup_fullscreen_pending: bool,
    ppm_dump: PpmDumpState,
}

impl OctoShell {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        registry: ModuleRegistry,
        settings: SettingsStore,
        initial_module: Option<String>,
        initial_file: Option<PathBuf>,
        shortcuts: Option<ShortcutCallbacks>,
        ipc: Option<(IpcServerHandle, mpsc::Receiver<IpcRequest>)>,
    ) -> Self {
        let theme = ThemePreset::from_id(&settings.theme_id);
        apply_theme(&cc.egui_ctx, theme);

        let desktop_icon_positions = settings
            .get_module_pref::<HashMap<String, [f32; 2]>>("desktop_icons")
            .unwrap_or_default();
        let custom_desktop_items = settings
            .get_module_pref::<Vec<CustomDesktopItem>>("desktop_custom_items")
            .unwrap_or_default();
        let start_menu_size = settings
            .get_module_pref::<[f32; 2]>("desktop_start_size")
            .unwrap_or(START_MENU_DEFAULT_SIZE);
        let snap_to_grid = settings
            .get_module_pref::<bool>("desktop_snap_to_grid")
            .unwrap_or(false);
        let fullscreen = settings
            .get_module_pref::<bool>("desktop_fullscreen")
            .unwrap_or(false);
        let default_folders_dir = settings.data_dir().join("DesktopFolders");

        let service_ctx = ServiceContext::new(cc.egui_ctx.clone(), settings);
        let (ipc_server, ipc_rx) = match ipc {
            Some((srv, rx)) => (Some(srv), Some(rx)),
            None => (None, None),
        };

        let mut shell = Self {
            registry,
            service_ctx,
            icons: IconCache::new(),
            win_icons: WinIconCache::new(),
            windows: Vec::new(),
            next_window_id: 1,
            active_window_id: None,
            theme,
            start_menu_open: std::env::var_os("OCTOKING_OPEN_START_MENU").is_some(),
            start_menu_size,
            start_button_rect: None,
            launcher_search: String::new(),
            selected_category: None,
            credits: CreditsWindowState::default(),
            always_on_top: false,
            desktop_shortcuts_checked: false,
            notifications: Vec::new(),
            ipc_rx,
            _ipc_server: ipc_server,
            shortcuts,
            confirm_close_id: None,
            desktop_icon_positions,
            custom_desktop_items,
            selected_desktop_icons: HashSet::new(),
            snap_to_grid,
            marquee_start: None,
            marquee_current: None,
            marquee_base_selection: HashSet::new(),
            desktop_has_focus: true,
            new_folder_modal: NewFolderModal {
                open: false,
                name: "New Folder".to_string(),
                base_dir: default_folders_dir,
            },
            rename_modal: None,
            pending_desktop_dialog: None,
            last_desktop_click: None,
            cascade_offset: 0,
            pending_open_requests: Vec::new(),
            last_desktop_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0)),
            pending_move_to_top: VecDeque::new(),
            fullscreen,
            startup_fullscreen_pending: fullscreen,
            ppm_dump: PpmDumpState::from_env(),
        };

        if let Some(mod_id) = initial_module {
            let maximize = true;
            shell.pending_open_requests.push((mod_id, initial_file, maximize));
        } else if let Some(file) = initial_file {
            let target_id = file
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|ext| shell.registry.find_for_extension(ext))
                .map(|m| m.id.to_string())
                .unwrap_or_else(|| "notepad".to_string());
            shell.pending_open_requests.push((target_id, Some(file), true));
        }

        shell
    }

    fn push_notification(&mut self, level: NotifyLevel, message: impl Into<String>) {
        NotificationToast::push(&mut self.notifications, level, message);
    }

    fn open_module(&mut self, module_id: &str, file: Option<PathBuf>, maximize: bool) {
        let Some(desc) = self.registry.find_by_id(module_id) else {
            self.push_notification(
                NotifyLevel::Error,
                format!("Module '{module_id}' is not registered."),
            );
            return;
        };
        let meta = desc.meta.clone();

        let Some(mut instance) = self.registry.instantiate(meta.id) else {
            self.push_notification(
                NotifyLevel::Error,
                format!("Failed to instantiate module '{}'.", meta.name),
            );
            return;
        };

        let mut crashed: Option<String> = None;
        let init_res = catch_unwind(AssertUnwindSafe(|| {
            instance.on_init(&mut self.service_ctx);
        }));
        if let Err(err) = init_res {
            crashed = Some(panic_message(err));
        }

        if crashed.is_none() {
            if let Some(path) = file.as_deref() {
                let open_res = catch_unwind(AssertUnwindSafe(|| {
                    instance.on_open_file(path, &mut self.service_ctx)
                }));
                match open_res {
                    Ok(Ok(())) => {
                        self.service_ctx.settings.add_recent_file(path.to_path_buf());
                        let _ = self.service_ctx.settings.save();
                    }
                    Ok(Err(e)) => {
                        self.push_notification(
                            NotifyLevel::Warn,
                            format!("Could not open '{}': {e}", path.display()),
                        );
                    }
                    Err(err) => {
                        crashed = Some(panic_message(err));
                    }
                }
            }
        }

        let desktop = self.last_desktop_rect;
        let step = (self.cascade_offset % 7) as f32 * 26.0;
        self.cascade_offset += 1;

        let default_w = meta.default_size[0].min((desktop.width() - 24.0).max(280.0));
        let default_h = meta.default_size[1].min((desktop.height() - 24.0).max(200.0));
        let pos = Pos2::new(
            (desktop.left() + 80.0 + step).min((desktop.right() - default_w).max(desktop.left())),
            (desktop.top() + 36.0 + step).min((desktop.bottom() - default_h).max(desktop.top())),
        );
        let normal_rect = Rect::from_min_size(pos, Vec2::new(default_w, default_h));
        let rect = if maximize { desktop } else { normal_rect };

        let win_id = self.next_window_id;
        self.next_window_id += 1;

        let title = if let Some(path) = file.as_deref() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                format!("{} - {name}", meta.name)
            } else {
                meta.name.to_string()
            }
        } else {
            meta.name.to_string()
        };

        let win = WindowInstance {
            id: win_id,
            module_id: meta.id.to_string(),
            title,
            icon: meta.icon,
            rect,
            restore_rect: if maximize { Some(normal_rect) } else { None },
            minimized: false,
            maximized: maximize,
            module: if crashed.is_some() { None } else { Some(instance) },
            crashed,
        };

        self.windows.push(win);
        self.focus_window(win_id);
        self.desktop_has_focus = false;
        self.drain_service_commands(win_id);
    }

    /// Turn Desktop Hub full screen on/off and remember the choice for next launch.
    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        let _ = self
            .service_ctx
            .settings
            .set_module_pref("desktop_fullscreen", &on);
        let _ = self.service_ctx.settings.save();
    }

    fn enqueue_move_to_top(&mut self, win_id: u64) {
        self.pending_move_to_top.retain(|&id| id != win_id);
        self.pending_move_to_top.push_back(win_id);
    }

    fn flush_pending_z_order(&mut self, ctx: &egui::Context) {
        while let Some(win_id) = self.pending_move_to_top.pop_front() {
            if self.windows.iter().any(|w| w.id == win_id && !w.minimized) {
                ctx.move_to_top(LayerId::new(Order::Middle, Id::new(("octo_win", win_id))));
                ctx.request_repaint();
                break;
            }
        }
    }

    fn focus_window(&mut self, win_id: u64) {
        if let Some(idx) = self.windows.iter().position(|w| w.id == win_id) {
            let mut win = self.windows.remove(idx);
            win.minimized = false;
            self.windows.push(win);
            self.active_window_id = Some(win_id);
            self.desktop_has_focus = false;
            self.start_menu_open = false;
            self.enqueue_move_to_top(win_id);
        }
    }

    fn cascade_windows(&mut self, desktop_rect: Rect) {
        let visible_indices: Vec<usize> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.minimized)
            .map(|(i, _)| i)
            .collect();
        let rects = compute_cascade_rects(visible_indices.len(), desktop_rect);
        for (idx, rect) in visible_indices.iter().copied().zip(rects) {
            let win = &mut self.windows[idx];
            win.maximized = false;
            win.restore_rect = None;
            win.rect = rect;
        }
        if let Some(&top_idx) = visible_indices.last() {
            let top_id = self.windows[top_idx].id;
            self.focus_window(top_id);
        }
    }

    fn tile_windows(&mut self, desktop_rect: Rect) {
        let visible_indices: Vec<usize> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.minimized)
            .map(|(i, _)| i)
            .collect();
        let rects = compute_tile_rects(visible_indices.len(), desktop_rect);
        for (idx, rect) in visible_indices.iter().copied().zip(rects) {
            let win = &mut self.windows[idx];
            win.maximized = false;
            win.restore_rect = None;
            win.rect = rect;
        }
        if let Some(&top_idx) = visible_indices.last() {
            let top_id = self.windows[top_idx].id;
            self.focus_window(top_id);
        }
    }

    fn minimize_all_windows(&mut self) {
        for win in &mut self.windows {
            win.minimized = true;
        }
        self.pending_move_to_top.clear();
        self.active_window_id = None;
        self.desktop_has_focus = true;
        self.start_menu_open = false;
    }

    fn clamp_all_windows_to_desktop(&mut self, desktop_rect: Rect) {
        for win in &mut self.windows {
            if win.maximized {
                win.rect = desktop_rect;
                if let Some(rest) = win.restore_rect.as_mut() {
                    *rest = clamp_window_rect(*rest, desktop_rect);
                }
            } else {
                win.rect = clamp_window_rect(win.rect, desktop_rect);
            }
        }
    }

    fn refresh_active_after_hide(&mut self, hidden_id: u64) {
        if self.active_window_id == Some(hidden_id) {
            self.active_window_id = self
                .windows
                .iter()
                .rev()
                .find(|w| !w.minimized)
                .map(|w| w.id);
        }
    }

    fn request_close_window(&mut self, win_id: u64, force: bool) {
        if !force {
            if let Some(win) = self.windows.iter().find(|w| w.id == win_id) {
                if let Some(module) = win.module.as_ref() {
                    if module.has_unsaved_changes() {
                        self.confirm_close_id = Some(win_id);
                        return;
                    }
                }
            }
        }

        if let Some(idx) = self.windows.iter().position(|w| w.id == win_id) {
            let mut win = self.windows.remove(idx);
            if let Some(mut module) = win.module.take() {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    module.on_shutdown();
                }));
            }
            if self.confirm_close_id == Some(win_id) {
                self.confirm_close_id = None;
            }
            self.pending_move_to_top.retain(|&id| id != win_id);
            self.refresh_active_after_hide(win_id);
        }
    }

    fn drain_service_commands(&mut self, source_win_id: u64) {
        let cmds = self.service_ctx.take_commands();
        for cmd in cmds {
            match cmd {
                ModuleCommand::OpenModule { module_id, file } => {
                    self.pending_open_requests.push((module_id, file, false));
                }
                ModuleCommand::OpenPathExternal(path) => {
                    if let Err(err) = platform::open_path_external(&path) {
                        self.push_notification(NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::RevealInFolder(path) => {
                    if let Err(err) = platform::reveal_in_folder(&path) {
                        self.push_notification(NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::OpenUrl(url) => {
                    if let Err(err) = platform::open_url(&url) {
                        self.push_notification(NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::ShowCredits => {
                    self.credits.open = true;
                }
                ModuleCommand::SetTitle(title) => {
                    if let Some(win) = self.windows.iter_mut().find(|w| w.id == source_win_id) {
                        win.title = title;
                    }
                }
                ModuleCommand::Notify { level, message } => {
                    self.push_notification(level, message);
                }
                ModuleCommand::RequestClose => {
                    self.request_close_window(source_win_id, false);
                }
            }
        }
    }

    fn process_pending_opens(&mut self) {
        let pending = std::mem::take(&mut self.pending_open_requests);
        for (mod_id, file, max) in pending {
            self.open_module(&mod_id, file, max);
        }
    }

    fn poll_ipc(&mut self, ctx: &egui::Context) {
        let mut incoming = Vec::new();
        if let Some(rx) = self.ipc_rx.as_ref() {
            while let Ok(req) = rx.try_recv() {
                incoming.push(req);
            }
        }
        if incoming.is_empty() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);

        for req in incoming {
            match (req.module_id, req.open_file) {
                (Some(mod_id), file) => {
                    self.open_module(&mod_id, file, false);
                }
                (None, Some(file)) => {
                    let target_id = file
                        .extension()
                        .and_then(|e| e.to_str())
                        .and_then(|ext| self.registry.find_for_extension(ext))
                        .map(|m| m.id.to_string())
                        .unwrap_or_else(|| "notepad".to_string());
                    self.open_module(&target_id, Some(file), false);
                }
                (None, None) => {}
            }
        }
    }

    fn save_desktop_positions(&mut self) {
        let _ = self
            .service_ctx
            .settings
            .set_module_pref("desktop_icons", &self.desktop_icon_positions);
        let _ = self.service_ctx.settings.save();
    }

    fn save_custom_desktop_items(&mut self) {
        let _ = self
            .service_ctx
            .settings
            .set_module_pref("desktop_custom_items", &self.custom_desktop_items);
        let _ = self.service_ctx.settings.save();
    }

    fn desktop_entries(&self) -> Vec<DesktopIconEntry> {
        let mut entries: Vec<DesktopIconEntry> = self
            .registry
            .all_meta()
            .into_iter()
            .map(|m| DesktopIconEntry::BuiltIn {
                id: m.id.to_string(),
                label: m.name.to_string(),
                icon: m.icon,
                is_module: true,
            })
            .collect();
        entries.push(DesktopIconEntry::BuiltIn {
            id: "__credits".to_string(),
            label: "Credits & About".to_string(),
            icon: IconId::Credits,
            is_module: false,
        });
        for item in &self.custom_desktop_items {
            entries.push(DesktopIconEntry::Custom(item.clone()));
        }
        entries
    }

    fn next_custom_item_id(&self) -> String {
        let mut n = 1usize;
        loop {
            let candidate = format!("custom_{n}");
            if !self.custom_desktop_items.iter().any(|i| i.id == candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    fn add_custom_desktop_item(
        &mut self,
        path: PathBuf,
        label_override: Option<String>,
        is_folder: bool,
        drop_pos: Option<Pos2>,
    ) {
        if let Some(existing) = self
            .custom_desktop_items
            .iter()
            .find(|item| item.path == path)
            .cloned()
        {
            self.selected_desktop_icons.clear();
            self.selected_desktop_icons.insert(existing.id);
            self.push_notification(
                NotifyLevel::Info,
                format!("'{}' is already on the Desktop.", existing.label),
            );
            return;
        }

        let label = label_override.unwrap_or_else(|| {
            path.file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| path.display().to_string())
        });
        let id = self.next_custom_item_id();
        let item = CustomDesktopItem {
            id: id.clone(),
            label: label.clone(),
            path,
            is_folder,
        };
        self.custom_desktop_items.push(item);

        if let Some(pos) = drop_pos {
            let desktop = self.last_desktop_rect;
            let max_rel_x = (desktop.width() - ICON_CELL_W).max(0.0);
            let max_rel_y = (desktop.height() - ICON_CELL_H).max(0.0);
            let rel = [
                (pos.x - desktop.left() - ICON_CELL_W * 0.5).clamp(0.0, max_rel_x),
                (pos.y - desktop.top() - ICON_CELL_H * 0.5).clamp(0.0, max_rel_y),
            ];
            let final_rel = if self.snap_to_grid {
                snap_position_to_grid(rel, max_rel_x, max_rel_y)
            } else {
                rel
            };
            self.desktop_icon_positions.insert(id.clone(), final_rel);
            self.save_desktop_positions();
        }

        self.save_custom_desktop_items();
        self.selected_desktop_icons.clear();
        self.selected_desktop_icons.insert(id);
        self.desktop_has_focus = true;
        self.push_notification(NotifyLevel::Info, format!("Added '{label}' to Desktop."));
    }

    fn remove_custom_desktop_items(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let id_set: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let before = self.custom_desktop_items.len();
        for item in &self.custom_desktop_items {
            if id_set.contains(item.id.as_str()) {
                self.win_icons.invalidate(&item.path);
            }
        }
        self.custom_desktop_items
            .retain(|item| !id_set.contains(item.id.as_str()));
        if self.custom_desktop_items.len() == before {
            return;
        }
        for id in ids {
            self.desktop_icon_positions.remove(id);
            self.selected_desktop_icons.remove(id);
        }
        self.save_custom_desktop_items();
        self.save_desktop_positions();
    }

    fn launch_desktop_item(&mut self, id: &str) {
        if id == "__credits" {
            self.credits.open = true;
            return;
        }
        if self.registry.find_by_id(id).is_some() {
            self.pending_open_requests
                .push((id.to_string(), None, false));
            return;
        }
        if let Some(item) = self
            .custom_desktop_items
            .iter()
            .find(|i| i.id == id)
            .cloned()
        {
            if item.is_folder || item.path.is_dir() {
                self.pending_open_requests
                    .push(("explorer".to_string(), Some(item.path), false));
            } else {
                let matched_mod = item
                    .path
                    .extension()
                    .and_then(|e| e.to_str())
                    .and_then(|ext| self.registry.find_for_extension(ext))
                    .map(|m| m.id.to_string());
                if let Some(mod_id) = matched_mod {
                    self.pending_open_requests
                        .push((mod_id, Some(item.path), false));
                } else if let Err(err) = platform::open_path_external(&item.path) {
                    self.push_notification(NotifyLevel::Error, err);
                }
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let drop_pos =
            ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
        let over_window = drop_pos.is_some_and(|pos| {
            self.windows
                .iter()
                .any(|w| !w.minimized && w.rect.contains(pos))
                || (self.credits.open
                    && (self.credits.maximized || self.credits.rect.is_some_and(|r| r.contains(pos))))
        });

        for file in dropped {
            let Some(path) = file.path else {
                continue;
            };
            if over_window {
                if path.is_dir() {
                    self.open_module("explorer", Some(path), false);
                } else {
                    let target_id = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .and_then(|ext| self.registry.find_for_extension(ext))
                        .map(|m| m.id.to_string())
                        .unwrap_or_else(|| "notepad".to_string());
                    self.open_module(&target_id, Some(path), false);
                }
            } else {
                let is_folder = path.is_dir();
                self.add_custom_desktop_item(path, None, is_folder, drop_pos);
            }
        }
    }

    fn process_pending_desktop_dialog(&mut self) {
        let Some(action) = self.pending_desktop_dialog.take() else {
            return;
        };
        match action {
            PendingDesktopDialog::AddFile => {
                if let Some(path) = self
                    .service_ctx
                    .open_file("Add File or Program to Desktop", &[])
                {
                    let is_folder = path.is_dir();
                    self.add_custom_desktop_item(path, None, is_folder, None);
                }
            }
            PendingDesktopDialog::LinkFolder => {
                if let Some(path) = self.service_ctx.pick_folder("Link Folder to Desktop") {
                    self.add_custom_desktop_item(path, None, true, None);
                }
            }
        }
    }

    fn apply_theme_preset(&mut self, ctx: &egui::Context, preset: ThemePreset) {
        self.theme = preset;
        apply_theme(ctx, preset);
        self.service_ctx.settings.theme_id = preset.id().to_string();
        if let Err(err) = self.service_ctx.settings.save() {
            self.push_notification(NotifyLevel::Warn, format!("Could not save theme: {err}"));
        }
    }

    fn render_desktop_icons(&mut self, ui: &mut Ui, desktop_rect: Rect) {
        let palette = active_palette(ui.ctx());
        let entries = self.desktop_entries();

        let max_rows = desktop_icon_max_rows(desktop_rect.height());
        let max_rel_x = (desktop_rect.width() - ICON_CELL_W).max(0.0);
        let max_rel_y = (desktop_rect.height() - ICON_CELL_H).max(0.0);

        let mut layout_items: Vec<(DesktopIconEntry, [f32; 2], Rect)> =
            Vec::with_capacity(entries.len());
        let mut marquee_items: Vec<(String, Rect)> = Vec::with_capacity(entries.len());
        for (idx, entry) in entries.into_iter().enumerate() {
            let col = idx / max_rows;
            let row = idx % max_rows;
            let default_rel = [
                (ICON_PAD_X + col as f32 * ICON_STEP_X).clamp(0.0, max_rel_x),
                (ICON_PAD_Y + row as f32 * ICON_STEP_Y).clamp(0.0, max_rel_y),
            ];
            let saved_rel = self
                .desktop_icon_positions
                .get(entry.id())
                .copied()
                .unwrap_or(default_rel);
            let rel = [
                saved_rel[0].clamp(0.0, max_rel_x),
                saved_rel[1].clamp(0.0, max_rel_y),
            ];
            let pos = desktop_rect.min + Vec2::new(rel[0], rel[1]);
            let rect = Rect::from_min_size(pos, Vec2::new(ICON_CELL_W, ICON_CELL_H));
            marquee_items.push((entry.id().to_string(), rect));
            layout_items.push((entry, rel, rect));
        }

        if let (Some(start), Some(curr)) = (self.marquee_start, self.marquee_current) {
            let m_rect = Rect::from_two_pos(start, curr).intersect(desktop_rect);
            self.selected_desktop_icons =
                marquee_selected_ids(m_rect, &marquee_items, &self.marquee_base_selection);
        }

        let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
        let mut launch_ids: Vec<String> = Vec::new();
        let mut standalone_id: Option<String> = None;
        let mut open_explorer_path: Option<PathBuf> = None;
        let mut reveal_path: Option<PathBuf> = None;
        let mut rename_item: Option<(String, String)> = None;
        let mut remove_ids: Vec<String> = Vec::new();
        let mut group_drag_delta = Vec2::ZERO;
        let mut any_drag_stopped = false;

        for (entry, _rel, rect) in &layout_items {
            let id = entry.id().to_string();
            let resp = ui.interact(
                *rect,
                Id::new(("desktop_icon", id.as_str())),
                Sense::click_and_drag(),
            );
            let selected = self.selected_desktop_icons.contains(&id);

            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() + 22.0),
                Vec2::splat(32.0),
            );
            let tex_id = match entry {
                DesktopIconEntry::BuiltIn { icon, .. } => {
                    self.icons.get(ui.ctx(), *icon, 32).id()
                }
                DesktopIconEntry::Custom(item) => {
                    if let Some(native_tex) = self.win_icons.get(ui.ctx(), &item.path) {
                        native_tex.id()
                    } else {
                        let fallback = if item.is_folder || item.path.is_dir() {
                            IconId::Folder
                        } else {
                            IconId::File
                        };
                        self.icons.get(ui.ctx(), fallback, 32).id()
                    }
                }
            };
            ui.painter().image(
                tex_id,
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );

            let label = entry.label().to_string();
            let font = egui::TextStyle::Small.resolve(ui.style());
            let fg_color = if selected {
                palette.selection_text
            } else {
                palette.desktop_icon_text
            };
            let fg_galley =
                ui.painter()
                    .layout(label.clone(), font.clone(), fg_color, ICON_CELL_W - 6.0);
            let label_pos = Pos2::new(
                rect.center().x - fg_galley.size().x * 0.5,
                icon_rect.bottom() + 4.0,
            );
            let label_bg_rect =
                Rect::from_min_size(label_pos, fg_galley.size()).expand2(Vec2::new(3.0, 1.0));
            if selected {
                ui.painter()
                    .rect_filled(label_bg_rect, CornerRadius::ZERO, palette.selection_bg);
            } else {
                let shadow_color = Color32::from_rgba_unmultiplied(0, 0, 0, 180);
                let shadow_galley =
                    ui.painter()
                        .layout(label, font, shadow_color, ICON_CELL_W - 6.0);
                ui.painter()
                    .galley(label_pos + Vec2::new(1.0, 1.0), shadow_galley, shadow_color);
            }
            ui.painter().galley(label_pos, fg_galley, fg_color);

            if resp.secondary_clicked() {
                self.start_menu_open = false;
                self.desktop_has_focus = true;
                if !self.selected_desktop_icons.contains(&id) {
                    self.selected_desktop_icons.clear();
                    self.selected_desktop_icons.insert(id.clone());
                }
            }

            let entry_for_menu = entry.clone();
            resp.context_menu(|ui| match &entry_for_menu {
                DesktopIconEntry::BuiltIn {
                    id,
                    label,
                    is_module,
                    ..
                } => {
                    ui.label(RichText::new(label).strong());
                    classic_separator(ui);
                    if ui.button("Open").clicked() {
                        launch_ids.push(id.clone());
                        ui.close_menu();
                    }
                    if *is_module && ui.button("Open in Standalone Window").clicked() {
                        standalone_id = Some(id.clone());
                        ui.close_menu();
                    }
                }
                DesktopIconEntry::Custom(item) => {
                    ui.label(RichText::new(&item.label).strong());
                    classic_separator(ui);
                    if ui.button("Open").clicked() {
                        launch_ids.push(item.id.clone());
                        ui.close_menu();
                    }
                    if ui.button("Open in OctoKing Explorer").clicked() {
                        let target = if item.is_folder || item.path.is_dir() {
                            item.path.clone()
                        } else {
                            item.path
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| item.path.clone())
                        };
                        open_explorer_path = Some(target);
                        ui.close_menu();
                    }
                    if ui.button("Open File Location").clicked() {
                        reveal_path = Some(item.path.clone());
                        ui.close_menu();
                    }
                    classic_separator(ui);
                    if ui.button("Rename Label...").clicked() {
                        rename_item = Some((item.id.clone(), item.label.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Remove from Desktop").clicked() {
                        remove_ids.push(item.id.clone());
                        ui.close_menu();
                    }
                }
            });

            if resp.drag_started() {
                self.start_menu_open = false;
                self.desktop_has_focus = true;
                self.last_desktop_click = None;
                if !self.selected_desktop_icons.contains(&id) {
                    if !ctrl_held {
                        self.selected_desktop_icons.clear();
                    }
                    self.selected_desktop_icons.insert(id.clone());
                }
            }
            if resp.dragged() {
                group_drag_delta += resp.drag_delta();
                self.last_desktop_click = None;
            }
            if resp.drag_stopped() {
                self.last_desktop_click = None;
                any_drag_stopped = true;
            } else if resp.clicked() && !resp.dragged() {
                self.start_menu_open = false;
                self.desktop_has_focus = true;
                let now = Instant::now();
                if ctrl_held {
                    if !self.selected_desktop_icons.remove(&id) {
                        self.selected_desktop_icons.insert(id.clone());
                    }
                    self.last_desktop_click = None;
                } else {
                    let is_double = self.last_desktop_click.as_ref().is_some_and(|(prev, t)| {
                        prev == &id && now.duration_since(*t) < Duration::from_millis(450)
                    });
                    self.selected_desktop_icons.clear();
                    self.selected_desktop_icons.insert(id.clone());
                    if is_double {
                        self.last_desktop_click = None;
                        launch_ids.push(id);
                    } else {
                        self.last_desktop_click = Some((id, now));
                    }
                }
            }
        }

        if group_drag_delta != Vec2::ZERO && !self.selected_desktop_icons.is_empty() {
            let selected_positions: Vec<(String, [f32; 2])> = layout_items
                .iter()
                .filter(|(entry, _, _)| self.selected_desktop_icons.contains(entry.id()))
                .map(|(entry, rel, _)| (entry.id().to_string(), *rel))
                .collect();
            let raw_coords: Vec<[f32; 2]> =
                selected_positions.iter().map(|(_, pos)| *pos).collect();
            let clamped =
                clamp_group_drag_delta(&raw_coords, group_drag_delta, max_rel_x, max_rel_y);
            for (item_id, pos) in selected_positions {
                let new_rel = [
                    (pos[0] + clamped.x).clamp(0.0, max_rel_x),
                    (pos[1] + clamped.y).clamp(0.0, max_rel_y),
                ];
                self.desktop_icon_positions.insert(item_id, new_rel);
            }
        }

        if any_drag_stopped {
            if self.snap_to_grid {
                for (entry, rel, _) in &layout_items {
                    if self.selected_desktop_icons.contains(entry.id()) {
                        let cur = self
                            .desktop_icon_positions
                            .get(entry.id())
                            .copied()
                            .unwrap_or(*rel);
                        let snapped = snap_position_to_grid(cur, max_rel_x, max_rel_y);
                        self.desktop_icon_positions
                            .insert(entry.id().to_string(), snapped);
                    }
                }
            }
            self.save_desktop_positions();
        }

        // Paint active marquee box on top of icons
        if let (Some(start), Some(curr)) = (self.marquee_start, self.marquee_current) {
            let m_rect = Rect::from_two_pos(start, curr).intersect(desktop_rect);
            let fill = Color32::from_rgba_unmultiplied(
                palette.selection_bg.r(),
                palette.selection_bg.g(),
                palette.selection_bg.b(),
                72,
            );
            ui.painter().rect_filled(m_rect, CornerRadius::ZERO, fill);
            ui.painter().rect_stroke(
                m_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, palette.selection_bg),
                StrokeKind::Inside,
            );
        }

        for id in launch_ids {
            self.launch_desktop_item(&id);
        }
        if let Some(mod_id) = standalone_id {
            if let Err(err) = spawn_octoking_module(&mod_id, None) {
                self.push_notification(NotifyLevel::Error, err);
            }
        }
        if let Some(path) = open_explorer_path {
            self.pending_open_requests
                .push(("explorer".to_string(), Some(path), false));
        }
        if let Some(path) = reveal_path {
            if let Err(err) = platform::reveal_in_folder(&path) {
                self.push_notification(NotifyLevel::Error, err);
            }
        }
        if let Some((item_id, label)) = rename_item {
            self.rename_modal = Some(RenameDesktopItemModal { item_id, label });
        }
        if !remove_ids.is_empty() {
            self.remove_custom_desktop_items(&remove_ids);
        }
    }

    fn render_windows(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        let palette = active_palette(ctx);

        // Pre-pass hit-test: when clicking a visible window (including one behind
        // another), bring it cleanly to front BEFORE laying out any Area this frame
        // while never stealing clicks from Foreground modals/menus.
        if let Some(press_pos) = ctx.input(|i| {
            if i.pointer.any_pressed() {
                i.pointer
                    .press_origin()
                    .or_else(|| i.pointer.interact_pos())
                    .or_else(|| i.pointer.latest_pos())
            } else {
                None
            }
        }) {
            let over_overlay = ctx
                .layer_id_at(press_pos)
                .is_some_and(|l| l.order == Order::Foreground);
            if !over_overlay {
                let candidates: Vec<(u64, Rect, bool)> = self
                    .windows
                    .iter()
                    .map(|w| (w.id, w.rect, w.minimized))
                    .collect();
                if let Some(hit_id) = topmost_window_at(&candidates, press_pos) {
                    self.focus_window(hit_id);
                    self.credits.open = false;
                }
            }
        }

        let ids: Vec<u64> = self.windows.iter().map(|w| w.id).collect();
        let top_non_min = self.windows.iter().rev().find(|w| !w.minimized).map(|w| w.id);

        let mut bring_to_front: Option<u64> = None;
        let mut popout_module_id: Option<String> = None;
        let mut close_id: Option<u64> = None;
        let mut restart_id: Option<u64> = None;

        for win_id in ids {
            let Some(idx) = self.windows.iter().position(|w| w.id == win_id) else {
                continue;
            };
            if self.windows[idx].minimized {
                continue;
            }

            if self.windows[idx].maximized {
                self.windows[idx].rect = desktop_rect;
            } else {
                self.windows[idx].rect = clamp_window_rect(self.windows[idx].rect, desktop_rect);
            }

            let is_focused = !self.desktop_has_focus
                && !self.start_menu_open
                && !self.credits.open
                && self.active_window_id.unwrap_or_else(|| top_non_min.unwrap_or(0)) == win_id;
            let win_rect = self.windows[idx].rect;
            let area_id = Id::new(("octo_win", win_id));
            let layer_id = LayerId::new(Order::Middle, area_id);

            egui::Area::new(area_id)
                .order(Order::Middle)
                .constrain(false)
                .fixed_pos(win_rect.min)
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_min_size(win_rect.size());
                    ui.set_max_size(win_rect.size());

                    let local_rect = Rect::from_min_size(win_rect.min, win_rect.size());
                    ui.set_clip_rect(local_rect);
                    ui.painter()
                        .rect_filled(local_rect, CornerRadius::ZERO, palette.panel_bg);

                    let title_h = 22.0;
                    let border = 3.0;
                    let edge_hit = 7.0;
                    let corner_hit = 12.0;
                    let win_min_size = Vec2::new(WIN_MIN_W, WIN_MIN_H);

                    // Top edge & top corners interacted before titlebar buttons so buttons keep click priority
                    if !self.windows[idx].maximized
                        && interact_top_resize_handles(
                            ui,
                            ctx,
                            ("win_resize", win_id),
                            local_rect,
                            edge_hit,
                            corner_hit,
                            &mut self.windows[idx].rect,
                            desktop_rect,
                            win_min_size,
                        )
                    {
                        bring_to_front = Some(win_id);
                    }

                    let title_rect = Rect::from_min_size(
                        local_rect.min + Vec2::new(border, border),
                        Vec2::new(local_rect.width() - border * 2.0, title_h),
                    );

                    // Titlebar gradient
                    let (start_c, end_c, title_text_c) = if is_focused {
                        (
                            palette.title_active_start,
                            palette.title_active_end,
                            palette.title_active_text,
                        )
                    } else {
                        (
                            palette.title_inactive_start,
                            palette.title_inactive_end,
                            palette.title_inactive_text,
                        )
                    };
                    paint_horizontal_gradient(ui.painter(), title_rect, start_c, end_c);

                    // Titlebar icon
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(title_rect.left() + 4.0, title_rect.center().y - 8.0),
                        Vec2::splat(16.0),
                    );
                    let tex = self.icons.get(ctx, self.windows[idx].icon, 16);
                    ui.painter().image(
                        tex.id(),
                        icon_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );

                    // Titlebar buttons on right: [ ^ Pop Out | _ Min | □ Max | X Close ]
                    let btn_w = 16.0;
                    let btn_h = 14.0;
                    let btn_y = title_rect.center().y - btn_h * 0.5;
                    let close_rect = Rect::from_min_size(
                        Pos2::new(title_rect.right() - 3.0 - btn_w, btn_y),
                        Vec2::new(btn_w, btn_h),
                    );
                    let max_rect = Rect::from_min_size(
                        Pos2::new(close_rect.left() - 2.0 - btn_w, btn_y),
                        Vec2::new(btn_w, btn_h),
                    );
                    let min_rect = Rect::from_min_size(
                        Pos2::new(max_rect.left() - 2.0 - btn_w, btn_y),
                        Vec2::new(btn_w, btn_h),
                    );
                    let popout_rect = Rect::from_min_size(
                        Pos2::new(min_rect.left() - 4.0 - btn_w, btn_y),
                        Vec2::new(btn_w, btn_h),
                    );

                    // Title text clipped before buttons
                    let title_text_max_x = (popout_rect.left() - 6.0).max(icon_rect.right() + 4.0);
                    let title_clip = Rect::from_min_max(
                        Pos2::new(icon_rect.right() + 5.0, title_rect.top()),
                        Pos2::new(title_text_max_x, title_rect.bottom()),
                    );
                    let galley = ui.painter().layout_no_wrap(
                        self.windows[idx].title.clone(),
                        egui::TextStyle::Body.resolve(ui.style()),
                        title_text_c,
                    );
                    ui.painter().with_clip_rect(title_clip).galley(
                        Pos2::new(title_clip.left(), title_rect.center().y - galley.size().y * 0.5),
                        galley,
                        title_text_c,
                    );

                    // Titlebar drag & double-click
                    let drag_rect = Rect::from_min_max(
                        Pos2::new(title_rect.left(), title_rect.top() + 3.0),
                        Pos2::new(popout_rect.left() - 2.0, title_rect.bottom()),
                    );
                    let title_resp = ui.interact(
                        drag_rect,
                        Id::new(("title_drag", win_id)),
                        Sense::click_and_drag(),
                    );
                    if title_resp.clicked() || title_resp.drag_started() {
                        bring_to_front = Some(win_id);
                    }
                    if title_resp.double_clicked() {
                        let win = &mut self.windows[idx];
                        if win.maximized {
                            win.maximized = false;
                            if let Some(rest) = win.restore_rect.take() {
                                win.rect = clamp_window_rect(rest, desktop_rect);
                            }
                        } else {
                            win.restore_rect = Some(win.rect);
                            win.maximized = true;
                            win.rect = desktop_rect;
                        }
                    }
                    if title_resp.dragged() && !self.windows[idx].maximized {
                        let moved = self.windows[idx].rect.translate(title_resp.drag_delta());
                        self.windows[idx].rect = clamp_window_rect(moved, desktop_rect);
                    }

                    // Pop Out button (^)
                    let popout_resp = paint_titlebar_button(
                        ui,
                        popout_rect,
                        Id::new(("btn_popout", win_id)),
                        false,
                        &palette,
                        |p, r| {
                            let c = r.center();
                            let stroke = Stroke::new(1.6_f32, palette.text_primary);
                            p.line_segment(
                                [Pos2::new(c.x - 3.5, c.y + 1.5), Pos2::new(c.x, c.y - 2.5)],
                                stroke,
                            );
                            p.line_segment(
                                [Pos2::new(c.x, c.y - 2.5), Pos2::new(c.x + 3.5, c.y + 1.5)],
                                stroke,
                            );
                        },
                    )
                    .on_hover_text("Pop out to native window");
                    if popout_resp.clicked() {
                        popout_module_id = Some(self.windows[idx].module_id.clone());
                    }

                    // Minimize button
                    let min_resp =
                        paint_titlebar_button(ui, min_rect, Id::new(("btn_min", win_id)), false, &palette, |p, r| {
                            p.line_segment(
                                [Pos2::new(r.left() + 4.0, r.bottom() - 4.0), Pos2::new(r.right() - 4.0, r.bottom() - 4.0)],
                                Stroke::new(2.0_f32, palette.text_primary),
                            );
                        });
                    if min_resp.clicked() {
                        self.windows[idx].minimized = true;
                        self.refresh_active_after_hide(win_id);
                    }

                    // Maximize / Restore button
                    let is_max = self.windows[idx].maximized;
                    let max_resp =
                        paint_titlebar_button(ui, max_rect, Id::new(("btn_max", win_id)), false, &palette, |p, r| {
                            draw_maximize_glyph(p, r, is_max, palette.text_primary);
                        });
                    if max_resp.clicked() {
                        let win = &mut self.windows[idx];
                        if is_max {
                            win.maximized = false;
                            if let Some(rest) = win.restore_rect.take() {
                                win.rect = clamp_window_rect(rest, desktop_rect);
                            }
                        } else {
                            win.restore_rect = Some(win.rect);
                            win.maximized = true;
                            win.rect = desktop_rect;
                        }
                        bring_to_front = Some(win_id);
                    }

                    // Close button
                    let close_resp =
                        paint_titlebar_button(ui, close_rect, Id::new(("btn_close", win_id)), false, &palette, |p, r| {
                            let c = r.shrink(4.0);
                            p.line_segment([c.left_top(), c.right_bottom()], Stroke::new(1.6_f32, palette.text_primary));
                            p.line_segment([c.right_top(), c.left_bottom()], Stroke::new(1.6_f32, palette.text_primary));
                        });
                    if close_resp.clicked() {
                        close_id = Some(win_id);
                    }

                    // Content area (each window gets its own isolated id_salt & positive bounds)
                    let content_min = Pos2::new(local_rect.left() + border, title_rect.bottom() + 2.0);
                    let content_rect = Rect::from_min_max(
                        content_min,
                        Pos2::new(
                            (local_rect.right() - border).max(content_min.x + 120.0),
                            (local_rect.bottom() - border).max(content_min.y + 80.0),
                        ),
                    );

                    ui.scope_builder(
                        UiBuilder::new()
                            .id_salt(("octo_win_body", win_id))
                            .max_rect(content_rect),
                        |ui| {
                        ui.set_clip_rect(content_rect);
                        if let Some(err) = self.windows[idx].crashed.clone() {
                            ui.add_space(12.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("This tentacle encountered an unexpected error.").strong());
                                ui.add_space(4.0);
                                ui.label(RichText::new(err).small().color(palette.text_muted));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if classic_button(ui, "Restart Module").clicked() {
                                        restart_id = Some(win_id);
                                    }
                                    if classic_button(ui, "Close").clicked() {
                                        close_id = Some(win_id);
                                    }
                                });
                            });
                        } else if let Some(mut module) = self.windows[idx].module.take() {
                            let res = catch_unwind(AssertUnwindSafe(|| {
                                module.ui(ui, &mut self.service_ctx);
                            }));
                            match res {
                                Ok(()) => {
                                    self.windows[idx].module = Some(module);
                                }
                                Err(err) => {
                                    self.windows[idx].crashed = Some(panic_message(err));
                                    self.push_notification(
                                        NotifyLevel::Error,
                                        format!("Module '{}' recovered from a crash.", self.windows[idx].title),
                                    );
                                }
                            }
                        }
                    });

                    // Outer 3D window bevel
                    draw_bevel_rect(ui.painter(), local_rect, true, &palette);

                    // Remaining border/corner resize handles + bottom-right diagonal grip when not maximized
                    if !self.windows[idx].maximized {
                        draw_bottom_right_grip(ui.painter(), local_rect, &palette);
                        if interact_remaining_resize_handles(
                            ui,
                            ctx,
                            ("win_resize", win_id),
                            local_rect,
                            edge_hit,
                            corner_hit,
                            &mut self.windows[idx].rect,
                            desktop_rect,
                            win_min_size,
                        ) {
                            bring_to_front = Some(win_id);
                        }
                        self.windows[idx].rect =
                            clamp_window_rect(self.windows[idx].rect, desktop_rect);
                    }
                });

            if let Some(press_pos) = ctx.input(|i| {
                if i.pointer.any_pressed() {
                    i.pointer.interact_pos()
                } else {
                    None
                }
            }) {
                if win_rect.contains(press_pos)
                    && ctx.layer_id_at(press_pos).is_none_or(|l| l == layer_id)
                {
                    bring_to_front = Some(win_id);
                    self.start_menu_open = false;
                    self.desktop_has_focus = false;
                }
            }

            self.drain_service_commands(win_id);
        }

        if let Some(id) = bring_to_front {
            self.focus_window(id);
            self.credits.open = false;
        }
        if let Some(mod_id) = popout_module_id {
            if let Err(err) = spawn_octoking_module(&mod_id, None) {
                self.push_notification(NotifyLevel::Error, err);
            }
        }
        if let Some(id) = restart_id {
            if let Some(idx) = self.windows.iter().position(|w| w.id == id) {
                let mod_id = self.windows[idx].module_id.clone();
                let was_max = self.windows[idx].maximized;
                self.request_close_window(id, true);
                self.open_module(&mod_id, None, was_max);
            }
        }
        if let Some(id) = close_id {
            self.request_close_window(id, false);
        }
    }

    fn render_taskbar(&mut self, ctx: &egui::Context) {
        let palette = active_palette(ctx);
        let top_non_min = self.windows.iter().rev().find(|w| !w.minimized).map(|w| w.id);
        // Windows-style taskbar: clicking an unfocused, covered, or minimised item brings it to
        // front; only clicking the currently active, foreground window's item minimises it.
        let shell_focused = !self.desktop_has_focus && !self.start_menu_open && !self.credits.open;
        let active_id = self.active_window_id;
        let is_fullscreen = self.fullscreen;
        let mut toggle_fullscreen = false;

        let mut focus_id: Option<u64> = None;
        let mut minimize_id: Option<u64> = None;
        let mut toggle_max_id: Option<u64> = None;
        let mut close_win_id: Option<u64> = None;
        let mut popout_mod_id: Option<String> = None;

        egui::TopBottomPanel::bottom("octoking_taskbar")
            .exact_height(32.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(egui::Margin::symmetric(4, 3)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect().expand2(Vec2::new(4.0, 3.0));
                ui.painter().line_segment(
                    [bar_rect.left_top(), bar_rect.right_top()],
                    Stroke::new(1.0_f32, palette.bevel_light),
                );

                ui.horizontal(|ui| {
                    // Start [OctoKing] button
                    let start_resp = taskbar_icon_button_resp(
                        ui,
                        &mut self.icons,
                        IconId::Octopus,
                        "OctoKing",
                        self.start_menu_open,
                        92.0,
                        &palette,
                    );
                    self.start_button_rect = Some(start_resp.rect);
                    if start_resp.clicked() {
                        self.start_menu_open = !self.start_menu_open;
                        if self.start_menu_open {
                            self.active_window_id = None;
                        }
                    }

                    classic_vertical_separator(ui);

                    // Running window buttons stay in creation order (win.id ascending)
                    let tray_reserve = 365.0;
                    let avail_for_tasks = (ui.available_width() - tray_reserve).max(60.0);
                    let mut taskbar_order: Vec<usize> = (0..self.windows.len()).collect();
                    taskbar_order.sort_by_key(|&i| self.windows[i].id);

                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_for_tasks, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect());
                            let btn_w = if taskbar_order.is_empty() {
                                120.0
                            } else {
                                ((avail_for_tasks - 8.0) / taskbar_order.len() as f32).clamp(72.0, 156.0)
                            };
                            for idx in taskbar_order {
                                let win = &self.windows[idx];
                                let is_top = top_non_min == Some(win.id);
                                let is_focused_win = active_id == Some(win.id);
                                let is_active =
                                    !win.minimized && is_top && is_focused_win && shell_focused;
                                let resp = taskbar_icon_button_resp(
                                    ui,
                                    &mut self.icons,
                                    win.icon,
                                    &win.title,
                                    is_active,
                                    btn_w,
                                    &palette,
                                );
                                if resp.clicked() {
                                    match taskbar_click_action(
                                        is_top,
                                        is_focused_win,
                                        win.minimized,
                                        shell_focused,
                                    ) {
                                        TaskbarClick::Minimize => minimize_id = Some(win.id),
                                        TaskbarClick::Focus => focus_id = Some(win.id),
                                    }
                                }
                                let win_id = win.id;
                                let win_minimized = win.minimized;
                                let win_maximized = win.maximized;
                                let win_mod_id = win.module_id.clone();
                                resp.context_menu(|ui| {
                                    let front_lbl = if win_minimized {
                                        "Restore / Bring to Front"
                                    } else {
                                        "Bring to Front"
                                    };
                                    if ui.button(front_lbl).clicked() {
                                        focus_id = Some(win_id);
                                        ui.close_menu();
                                    }
                                    if ui
                                        .add_enabled(!win_minimized, egui::Button::new("Minimize"))
                                        .clicked()
                                    {
                                        minimize_id = Some(win_id);
                                        ui.close_menu();
                                    }
                                    let max_lbl = if win_maximized {
                                        "Restore Size"
                                    } else {
                                        "Maximize"
                                    };
                                    if ui.button(max_lbl).clicked() {
                                        toggle_max_id = Some(win_id);
                                        ui.close_menu();
                                    }
                                    if ui.button("Pop Out to Native Window").clicked() {
                                        popout_mod_id = Some(win_mod_id.clone());
                                        ui.close_menu();
                                    }
                                    classic_separator(ui);
                                    if ui.button("Close").clicked() {
                                        close_win_id = Some(win_id);
                                        ui.close_menu();
                                    }
                                });
                            }
                        },
                    );

                    // Right tray
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let tray_rect = Rect::from_min_size(
                            Pos2::new(ui.max_rect().right() - tray_reserve + 8.0, ui.max_rect().top()),
                            Vec2::new(tray_reserve - 10.0, 24.0),
                        );
                        let _ = tray_rect;

                        // Clock
                        let time_str = chrono::Local::now().format("%H:%M").to_string();
                        ui.label(RichText::new(time_str).small().strong());

                        classic_vertical_separator(ui);

                        // Loaded module indicator
                        let loaded_count = self.windows.iter().filter(|w| w.module.is_some()).count();
                        ui.label(
                            RichText::new(format!("Tentacles: {loaded_count}"))
                                .small()
                                .color(palette.text_muted),
                        );

                        classic_vertical_separator(ui);

                        // Credits quick button
                        if taskbar_icon_button(
                            ui,
                            &mut self.icons,
                            IconId::Credits,
                            "Credits",
                            self.credits.open,
                            68.0,
                            &palette,
                        ) {
                            self.credits.toggle();
                            if self.credits.open {
                                self.start_menu_open = false;
                                self.active_window_id = None;
                            }
                        }

                        // OS Always-on-top Pin toggle
                        let pin_label = if self.always_on_top { "Pinned" } else { "Pin Top" };
                        let (pin_rect, pin_resp) =
                            ui.allocate_exact_size(Vec2::new(62.0, 24.0), Sense::click());
                        if ui.is_rect_visible(pin_rect) {
                            let bg = if self.always_on_top {
                                palette.pin_active_bg
                            } else if pin_resp.hovered() {
                                palette.panel_bg_alt
                            } else {
                                palette.panel_bg
                            };
                            let fg = if self.always_on_top {
                                palette.pin_active_text
                            } else {
                                palette.text_primary
                            };
                            ui.painter().rect_filled(pin_rect, CornerRadius::ZERO, bg);
                            draw_bevel_rect(ui.painter(), pin_rect, !self.always_on_top, &palette);
                            let galley = ui.painter().layout_no_wrap(
                                pin_label.to_string(),
                                egui::TextStyle::Small.resolve(ui.style()),
                                fg,
                            );
                            ui.painter().galley(
                                pin_rect.center() - galley.size() * 0.5,
                                galley,
                                fg,
                            );
                        }
                        if pin_resp.clicked() {
                            self.always_on_top = !self.always_on_top;
                            let level = if self.always_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                        }

                        // Desktop Hub full screen toggle (also F11)
                        let fs_label = if is_fullscreen { "Exit Full" } else { "Full Screen" };
                        if tray_toggle_button(ui, fs_label, is_fullscreen, 74.0, &palette)
                            .on_hover_text("Toggle full screen (F11). OctoKing remembers your choice.")
                            .clicked()
                        {
                            toggle_fullscreen = true;
                        }
                    });
                });
            });

        if let Some(id) = minimize_id {
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                win.minimized = true;
            }
            self.refresh_active_after_hide(id);
        }
        if let Some(id) = focus_id {
            self.focus_window(id);
            self.credits.open = false;
        }
        if let Some(id) = toggle_max_id {
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                if win.maximized {
                    win.maximized = false;
                    if let Some(rest) = win.restore_rect.take() {
                        win.rect = clamp_window_rect(rest, self.last_desktop_rect);
                    }
                } else {
                    win.restore_rect = Some(win.rect);
                    win.maximized = true;
                    win.rect = self.last_desktop_rect;
                }
            }
            self.focus_window(id);
            self.credits.open = false;
        }
        if let Some(mod_id) = popout_mod_id {
            if let Err(err) = spawn_octoking_module(&mod_id, None) {
                self.push_notification(NotifyLevel::Error, err);
            }
        }
        if let Some(id) = close_win_id {
            self.request_close_window(id, false);
        }
        if toggle_fullscreen {
            let now = ctx
                .input(|i| i.viewport().fullscreen)
                .unwrap_or(self.fullscreen);
            self.set_fullscreen(ctx, !now);
        }
    }

    fn render_start_menu(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        if !self.start_menu_open {
            return;
        }
        let palette = active_palette(ctx);
        let min_w = START_MENU_MIN_SIZE[0];
        let min_h = START_MENU_MIN_SIZE[1];
        let max_w = (desktop_rect.width() - 8.0).max(min_w.min(desktop_rect.width().max(120.0)));
        let max_h = (desktop_rect.height() - 8.0).max(min_h.min(desktop_rect.height().max(120.0)));
        let menu_w = self.start_menu_size[0].clamp(min_w.min(max_w), max_w);
        let menu_h = self.start_menu_size[1].clamp(min_h.min(max_h), max_h);
        self.start_menu_size = [menu_w, menu_h];
        let menu_pos = Pos2::new(desktop_rect.left() + 2.0, desktop_rect.bottom() - menu_h);

        let all_meta = self.registry.all_meta();
        let mut launch_id: Option<String> = None;
        let mut open_credits = false;
        let mut exit_app = false;
        let mut pin_toggle_id: Option<String> = None;
        let mut save_start_size = false;

        egui::Area::new(Id::new("octoking_start_menu"))
            .order(Order::Foreground)
            .fixed_pos(menu_pos)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(menu_w, menu_h));
                ui.set_max_size(Vec2::new(menu_w, menu_h));

                let rect = Rect::from_min_size(menu_pos, Vec2::new(menu_w, menu_h));
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                // Top, Right, and Top-Right resize handles
                let edge_hit = 7.0;
                let corner_hit = 12.0;

                let top_right_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - corner_hit, rect.top()),
                    Vec2::splat(corner_hit),
                );
                let top_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right() - corner_hit, rect.top() + edge_hit),
                );
                let right_rect = Rect::from_min_max(
                    Pos2::new(rect.right() - edge_hit, rect.top() + corner_hit),
                    rect.max,
                );

                let tr_resp = ui.interact(
                    top_right_rect,
                    Id::new("start_menu_resize_tr"),
                    Sense::drag(),
                );
                if tr_resp.hovered() || tr_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeNeSw);
                }
                if tr_resp.dragged() {
                    let d = tr_resp.drag_delta();
                    self.start_menu_size[0] =
                        (self.start_menu_size[0] + d.x).clamp(min_w.min(max_w), max_w);
                    self.start_menu_size[1] =
                        (self.start_menu_size[1] - d.y).clamp(min_h.min(max_h), max_h);
                }
                if tr_resp.drag_stopped() {
                    save_start_size = true;
                }

                let top_resp =
                    ui.interact(top_rect, Id::new("start_menu_resize_top"), Sense::drag());
                if top_resp.hovered() || top_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if top_resp.dragged() {
                    let d = top_resp.drag_delta();
                    self.start_menu_size[1] =
                        (self.start_menu_size[1] - d.y).clamp(min_h.min(max_h), max_h);
                }
                if top_resp.drag_stopped() {
                    save_start_size = true;
                }

                let right_resp = ui.interact(
                    right_rect,
                    Id::new("start_menu_resize_right"),
                    Sense::drag(),
                );
                if right_resp.hovered() || right_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if right_resp.dragged() {
                    let d = right_resp.drag_delta();
                    self.start_menu_size[0] =
                        (self.start_menu_size[0] + d.x).clamp(min_w.min(max_w), max_w);
                }
                if right_resp.drag_stopped() {
                    save_start_size = true;
                }

                // Left classic navy branding banner
                let banner_w = 24.0;
                let banner_rect = Rect::from_min_size(
                    rect.min + Vec2::new(3.0, 3.0),
                    Vec2::new(banner_w, rect.height() - 6.0),
                );
                ui.painter()
                    .rect_filled(banner_rect, CornerRadius::ZERO, palette.title_active_start);
                // Paint stacked letters vertically from bottom to top cleanly
                for (i, ch) in "OCTOKING 98".chars().rev().enumerate() {
                    let g = ui.painter().layout_no_wrap(
                        ch.to_string(),
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    let y = banner_rect.bottom() - 16.0 - (i as f32 * 13.0);
                    if y > banner_rect.top() + 4.0 {
                        ui.painter().galley(
                            Pos2::new(banner_rect.center().x - g.size().x * 0.5, y),
                            g,
                            Color32::WHITE,
                        );
                    }
                }

                let inner_rect = Rect::from_min_max(
                    Pos2::new(banner_rect.right() + 6.0, rect.top() + 8.0),
                    Pos2::new(rect.right() - 8.0, rect.bottom() - 6.0),
                );

                ui.scope_builder(UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.set_clip_rect(inner_rect);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Find:").small());
                        let search_edit = egui::TextEdit::singleline(&mut self.launcher_search)
                            .hint_text("Filter tentacles...")
                            .desired_width(ui.available_width());
                        ui.add(search_edit);
                    });

                    ui.add_space(4.0);

                    // Category filter pills (all non-empty categories dynamically)
                    ui.horizontal_wrapped(|ui| {
                        if classic_toggle_button(ui, "All", self.selected_category.is_none())
                            .clicked()
                        {
                            self.selected_category = None;
                        }
                        for &cat in ModuleCategory::ALL {
                            if all_meta.iter().any(|m| m.category == cat)
                                && classic_toggle_button(
                                    ui,
                                    cat.label(),
                                    self.selected_category == Some(cat),
                                )
                                .clicked()
                            {
                                self.selected_category = Some(cat);
                            }
                        }
                    });

                    classic_separator(ui);

                    let list_h = (ui.available_height() - 40.0).max(80.0);
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let query = self.launcher_search.trim().to_ascii_lowercase();
                            let filtered: Vec<&ModuleMeta> = all_meta
                                .iter()
                                .filter(|m| {
                                    self.selected_category.is_none_or(|c| c == m.category)
                                        && (query.is_empty()
                                            || m.name.to_ascii_lowercase().contains(&query)
                                            || m.description.to_ascii_lowercase().contains(&query))
                                })
                                .collect();

                            // Pinned favourites first when unfiltered
                            if query.is_empty() && self.selected_category.is_none() {
                                let pinned: Vec<&ModuleMeta> = filtered
                                    .iter()
                                    .copied()
                                    .filter(|m| self.service_ctx.settings.is_pinned(m.id))
                                    .collect();
                                if !pinned.is_empty() {
                                    ui.label(
                                        RichText::new("Pinned Tentacles")
                                            .small()
                                            .strong()
                                            .color(palette.text_muted),
                                    );
                                    for meta in pinned {
                                        if let Some(action) = render_launcher_row(
                                            ui,
                                            &mut self.icons,
                                            meta,
                                            true,
                                            &palette,
                                        ) {
                                            match action {
                                                LauncherRowAction::Launch => {
                                                    launch_id = Some(meta.id.to_string())
                                                }
                                                LauncherRowAction::TogglePin => {
                                                    pin_toggle_id = Some(meta.id.to_string())
                                                }
                                            }
                                        }
                                    }
                                    classic_separator(ui);
                                }
                            }

                            ui.label(
                                RichText::new("Programs")
                                    .small()
                                    .strong()
                                    .color(palette.text_muted),
                            );
                            for meta in filtered {
                                let is_pinned = self.service_ctx.settings.is_pinned(meta.id);
                                if let Some(action) = render_launcher_row(
                                    ui,
                                    &mut self.icons,
                                    meta,
                                    is_pinned,
                                    &palette,
                                ) {
                                    match action {
                                        LauncherRowAction::Launch => {
                                            launch_id = Some(meta.id.to_string())
                                        }
                                        LauncherRowAction::TogglePin => {
                                            pin_toggle_id = Some(meta.id.to_string())
                                        }
                                    }
                                }
                            }
                        });

                    classic_separator(ui);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Credits & Settings").clicked() {
                            open_credits = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if classic_button(ui, "Exit").clicked() {
                                exit_app = true;
                            }
                        });
                    });
                });

                draw_bevel_rect(ui.painter(), rect, true, &palette);

                // Top-right corner resize grip
                let grip_r = rect.right() - 3.0;
                let grip_t = rect.top() + 3.0;
                for offset in [10.0_f32, 6.5, 3.0] {
                    ui.painter().line_segment(
                        [Pos2::new(grip_r - offset, grip_t), Pos2::new(grip_r, grip_t + offset)],
                        Stroke::new(1.0_f32, palette.bevel_light),
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(grip_r - offset + 1.0, grip_t),
                            Pos2::new(grip_r, grip_t + offset - 1.0),
                        ],
                        Stroke::new(1.0_f32, palette.bevel_shadow),
                    );
                }
            });

        if save_start_size {
            let _ = self
                .service_ctx
                .settings
                .set_module_pref("desktop_start_size", &self.start_menu_size);
            let _ = self.service_ctx.settings.save();
        }
        if let Some(id) = pin_toggle_id {
            self.service_ctx.settings.toggle_pin(&id);
            let _ = self.service_ctx.settings.save();
        }
        if let Some(id) = launch_id {
            self.start_menu_open = false;
            self.launcher_search.clear();
            self.open_module(&id, None, false);
        } else if open_credits {
            self.start_menu_open = false;
            self.credits.open = true;
        } else if exit_app {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            let menu_rect = Rect::from_min_size(menu_pos, Vec2::new(menu_w, menu_h));
            let no_modal_open = !self.new_folder_modal.open
                && self.rename_modal.is_none()
                && self.confirm_close_id.is_none();
            let esc_pressed = no_modal_open && ctx.input(|i| i.key_pressed(Key::Escape));
            let clicked_outside = no_modal_open
                && ctx.input(|i| {
                    if i.pointer.any_pressed() {
                        i.pointer
                            .press_origin()
                            .or_else(|| i.pointer.interact_pos())
                            .or_else(|| i.pointer.latest_pos())
                    } else {
                        None
                    }
                })
                .is_some_and(|pos| {
                    !menu_rect.contains(pos)
                        && self.start_button_rect.is_none_or(|r| !r.contains(pos))
                });
            if esc_pressed || clicked_outside {
                self.start_menu_open = false;
            }
        }
    }

    fn render_credits_window(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        render_credits_modal(
            ctx,
            desktop_rect,
            &mut self.credits,
            &mut self.icons,
            &mut self.theme,
            &mut self.desktop_shortcuts_checked,
            &mut self.service_ctx,
            self.shortcuts.as_ref(),
            &mut self.notifications,
        );
    }

    fn render_new_folder_modal(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        if !self.new_folder_modal.open {
            return;
        }
        let palette = active_palette(ctx);
        let dlg_size = Vec2::new(360.0_f32.min((desktop_rect.width() - 16.0).max(240.0)), 166.0);
        let pos = desktop_rect.center() - dlg_size * 0.5;
        let mut create_clicked = false;
        let mut cancel_clicked = false;
        let mut browse_clicked = false;

        egui::Area::new(Id::new("octoking_new_folder_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = Rect::from_min_size(pos, dlg_size);
                ui.set_min_size(dlg_size);
                ui.set_max_size(dlg_size);
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                let title_rect = Rect::from_min_size(
                    rect.min + Vec2::new(3.0, 3.0),
                    Vec2::new(rect.width() - 6.0, 22.0),
                );
                paint_horizontal_gradient(
                    ui.painter(),
                    title_rect,
                    palette.title_active_start,
                    palette.title_active_end,
                );
                let g = ui.painter().layout_no_wrap(
                    "New Folder on Desktop".to_string(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    palette.title_active_text,
                );
                ui.painter().galley(
                    Pos2::new(title_rect.left() + 6.0, title_rect.center().y - g.size().y * 0.5),
                    g,
                    palette.title_active_text,
                );
                let close_rect = Rect::from_min_size(
                    Pos2::new(title_rect.right() - 19.0, title_rect.center().y - 7.0),
                    Vec2::new(16.0, 14.0),
                );
                if paint_titlebar_button(
                    ui,
                    close_rect,
                    Id::new("new_folder_close_btn"),
                    false,
                    &palette,
                    |p, r| {
                        let c = r.shrink(4.0);
                        p.line_segment(
                            [c.left_top(), c.right_bottom()],
                            Stroke::new(1.6_f32, palette.text_primary),
                        );
                        p.line_segment(
                            [c.right_top(), c.left_bottom()],
                            Stroke::new(1.6_f32, palette.text_primary),
                        );
                    },
                )
                .clicked()
                {
                    cancel_clicked = true;
                }

                let body_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 12.0, title_rect.bottom() + 10.0),
                    Pos2::new(rect.right() - 12.0, rect.bottom() - 10.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(body_rect), |ui| {
                    ui.label("Folder name:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.new_folder_modal.name)
                            .desired_width(ui.available_width()),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        create_clicked = true;
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let base_str = self.new_folder_modal.base_dir.display().to_string();
                        ui.allocate_ui_with_layout(
                            Vec2::new((ui.available_width() - 78.0).max(80.0), 20.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("In: {base_str}"))
                                            .small()
                                            .color(palette.text_muted),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        if classic_button(ui, "Browse...").clicked() {
                            browse_clicked = true;
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Create").clicked() {
                            create_clicked = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });

                draw_bevel_rect(ui.painter(), rect, true, &palette);
            });

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel_clicked = true;
        }
        if browse_clicked {
            if let Some(dir) = self
                .service_ctx
                .pick_folder("Choose Parent Directory for New Folder")
            {
                self.new_folder_modal.base_dir = dir;
            }
        }
        if create_clicked {
            let trimmed = self.new_folder_modal.name.trim().to_string();
            if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
                self.push_notification(
                    NotifyLevel::Warn,
                    "Please enter a valid folder name without path separators.",
                );
            } else {
                let target = self.new_folder_modal.base_dir.join(&trimmed);
                match std::fs::create_dir_all(&target) {
                    Ok(()) => {
                        self.new_folder_modal.open = false;
                        self.add_custom_desktop_item(target, Some(trimmed), true, None);
                    }
                    Err(err) => {
                        self.push_notification(
                            NotifyLevel::Error,
                            format!("Could not create folder: {err}"),
                        );
                    }
                }
            }
        } else if cancel_clicked {
            self.new_folder_modal.open = false;
        }
    }

    fn render_rename_modal(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        let Some(mut modal) = self.rename_modal.take() else {
            return;
        };
        let palette = active_palette(ctx);
        let dlg_size = Vec2::new(320.0_f32.min((desktop_rect.width() - 16.0).max(220.0)), 130.0);
        let pos = desktop_rect.center() - dlg_size * 0.5;
        let mut confirm = false;
        let mut cancel = false;

        egui::Area::new(Id::new("octoking_rename_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = Rect::from_min_size(pos, dlg_size);
                ui.set_min_size(dlg_size);
                ui.set_max_size(dlg_size);
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                let title_rect = Rect::from_min_size(
                    rect.min + Vec2::new(3.0, 3.0),
                    Vec2::new(rect.width() - 6.0, 22.0),
                );
                paint_horizontal_gradient(
                    ui.painter(),
                    title_rect,
                    palette.title_active_start,
                    palette.title_active_end,
                );
                let g = ui.painter().layout_no_wrap(
                    "Rename Desktop Shortcut".to_string(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    palette.title_active_text,
                );
                ui.painter().galley(
                    Pos2::new(title_rect.left() + 6.0, title_rect.center().y - g.size().y * 0.5),
                    g,
                    palette.title_active_text,
                );

                let body_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 12.0, title_rect.bottom() + 12.0),
                    Pos2::new(rect.right() - 12.0, rect.bottom() - 12.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(body_rect), |ui| {
                    ui.label("Shortcut label:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut modal.label)
                            .desired_width(ui.available_width()),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        confirm = true;
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            confirm = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

                draw_bevel_rect(ui.painter(), rect, true, &palette);
            });

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel = true;
        }
        if confirm {
            let trimmed = modal.label.trim().to_string();
            if trimmed.is_empty() {
                self.push_notification(NotifyLevel::Warn, "Shortcut label cannot be empty.");
                self.rename_modal = Some(modal);
            } else {
                if let Some(item) = self
                    .custom_desktop_items
                    .iter_mut()
                    .find(|i| i.id == modal.item_id)
                {
                    item.label = trimmed;
                }
                self.save_custom_desktop_items();
            }
        } else if !cancel {
            self.rename_modal = Some(modal);
        }
    }

    fn render_confirm_close(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        let Some(win_id) = self.confirm_close_id else {
            return;
        };
        let Some(title) = self
            .windows
            .iter()
            .find(|w| w.id == win_id)
            .map(|w| w.title.clone())
        else {
            self.confirm_close_id = None;
            return;
        };

        match render_confirm_close_modal(ctx, desktop_rect, &title) {
            ConfirmCloseOutcome::Pending => {}
            ConfirmCloseOutcome::DiscardAndClose => self.request_close_window(win_id, true),
            ConfirmCloseOutcome::Cancel => self.confirm_close_id = None,
        }
    }

    fn render_notifications(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        NotificationToast::retain_recent(&mut self.notifications, ctx);
        if self.notifications.is_empty() {
            return;
        }

        let palette = active_palette(ctx);
        let toast_w = 290.0_f32.min(desktop_rect.width() - 16.0);
        let mut y_bottom = desktop_rect.bottom() - 8.0;
        let mut dismiss_idx: Option<usize> = None;

        for (i, toast) in self.notifications.iter().enumerate().rev() {
            let toast_h = 46.0;
            let pos = Pos2::new(desktop_rect.right() - toast_w - 8.0, y_bottom - toast_h);
            y_bottom = pos.y - 6.0;

            egui::Area::new(Id::new(("octoking_toast", i)))
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    let rect = Rect::from_min_size(pos, Vec2::new(toast_w, toast_h));
                    ui.set_min_size(rect.size());
                    ui.set_max_size(rect.size());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                    let accent = notify_accent_color(toast.level, &palette);
                    ui.painter().rect_filled(
                        Rect::from_min_size(rect.min + Vec2::new(3.0, 3.0), Vec2::new(6.0, rect.height() - 6.0)),
                        CornerRadius::ZERO,
                        accent,
                    );

                    let body = Rect::from_min_max(
                        Pos2::new(rect.left() + 14.0, rect.top() + 6.0),
                        Pos2::new(rect.right() - 24.0, rect.bottom() - 6.0),
                    );
                    ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                        ui.label(RichText::new(&toast.message).small());
                    });

                    let close_r = Rect::from_min_size(
                        Pos2::new(rect.right() - 20.0, rect.top() + 4.0),
                        Vec2::new(14.0, 14.0),
                    );
                    let resp = ui.interact(close_r, Id::new(("toast_x", i)), Sense::click());
                    let c = close_r.shrink(3.0);
                    ui.painter().line_segment([c.left_top(), c.right_bottom()], Stroke::new(1.2_f32, palette.text_primary));
                    ui.painter().line_segment([c.right_top(), c.left_bottom()], Stroke::new(1.2_f32, palette.text_primary));
                    if resp.clicked() {
                        dismiss_idx = Some(i);
                    }

                    draw_bevel_rect(ui.painter(), rect, true, &palette);
                });
        }

        if let Some(idx) = dismiss_idx {
            if idx < self.notifications.len() {
                self.notifications.remove(idx);
            }
        }
    }
}

impl eframe::App for OctoShell {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ipc(ctx);
        self.handle_dropped_files(ctx);

        if self.startup_fullscreen_pending {
            self.startup_fullscreen_pending = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F11)) {
            let now = ctx
                .input(|i| i.viewport().fullscreen)
                .unwrap_or(self.fullscreen);
            self.set_fullscreen(ctx, !now);
        }

        // Keep clock reasonably fresh without spinning CPU
        ctx.request_repaint_after(Duration::from_secs(30));

        // Render bottom taskbar first so CentralPanel receives exact remaining desktop rect
        self.render_taskbar(ctx);

        let palette = active_palette(ctx);
        let mut desktop_rect = Rect::ZERO;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.desktop_bg).inner_margin(0))
            .show(ctx, |ui| {
                desktop_rect = ui.max_rect();
                if desktop_rect != self.last_desktop_rect
                    && desktop_rect.width() > 0.0
                    && desktop_rect.height() > 0.0
                {
                    self.clamp_all_windows_to_desktop(desktop_rect);
                }
                self.last_desktop_rect = desktop_rect;

                // Desktop background click, marquee drag & right-click context menu
                let bg_resp = ui.interact(
                    desktop_rect,
                    Id::new("octoking_desktop_bg"),
                    Sense::click_and_drag(),
                );
                let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                if bg_resp.drag_started() {
                    self.start_menu_open = false;
                    self.desktop_has_focus = true;
                    self.active_window_id = None;
                    if let Some(pos) = bg_resp
                        .interact_pointer_pos()
                        .or_else(|| ctx.input(|i| i.pointer.interact_pos()))
                    {
                        self.marquee_start = Some(pos);
                        self.marquee_current = Some(pos);
                        if ctrl_held {
                            self.marquee_base_selection = self.selected_desktop_icons.clone();
                        } else {
                            self.marquee_base_selection.clear();
                            self.selected_desktop_icons.clear();
                        }
                    }
                }
                if bg_resp.dragged() {
                    if let Some(pos) = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos())) {
                        self.marquee_current = Some(pos);
                    }
                }
                if bg_resp.drag_stopped() {
                    self.marquee_start = None;
                    self.marquee_current = None;
                    self.marquee_base_selection.clear();
                }
                if bg_resp.clicked() && !bg_resp.dragged() {
                    self.start_menu_open = false;
                    self.desktop_has_focus = true;
                    self.active_window_id = None;
                    if !ctrl_held {
                        self.selected_desktop_icons.clear();
                    }
                }
                if bg_resp.secondary_clicked() {
                    self.start_menu_open = false;
                }
                bg_resp.context_menu(|ui| {
                    ui.label(RichText::new("OctoKing Desktop").strong());
                    classic_separator(ui);
                    ui.menu_button("Add to Desktop", |ui| {
                        if ui.button("Add File / Program...").clicked() {
                            self.pending_desktop_dialog = Some(PendingDesktopDialog::AddFile);
                            ui.close_menu();
                        }
                        if ui.button("Link Existing Folder...").clicked() {
                            self.pending_desktop_dialog = Some(PendingDesktopDialog::LinkFolder);
                            ui.close_menu();
                        }
                        if ui.button("New Folder on Desktop...").clicked() {
                            self.new_folder_modal.name = "New Folder".to_string();
                            self.new_folder_modal.open = true;
                            ui.close_menu();
                        }
                    });
                    if ui.button("Arrange Icons").clicked() {
                        self.desktop_icon_positions.clear();
                        self.save_desktop_positions();
                        ui.close_menu();
                    }
                    if ui.checkbox(&mut self.snap_to_grid, "Snap to Grid").changed() {
                        let _ = self
                            .service_ctx
                            .settings
                            .set_module_pref("desktop_snap_to_grid", &self.snap_to_grid);
                        if self.snap_to_grid && !self.desktop_icon_positions.is_empty() {
                            let max_rel_x = (desktop_rect.width() - ICON_CELL_W).max(0.0);
                            let max_rel_y = (desktop_rect.height() - ICON_CELL_H).max(0.0);
                            for pos in self.desktop_icon_positions.values_mut() {
                                *pos = snap_position_to_grid(*pos, max_rel_x, max_rel_y);
                            }
                            let _ = self
                                .service_ctx
                                .settings
                                .set_module_pref("desktop_icons", &self.desktop_icon_positions);
                        }
                        let _ = self.service_ctx.settings.save();
                    }
                    classic_separator(ui);
                    let has_visible = self.windows.iter().any(|w| !w.minimized);
                    if ui
                        .add_enabled(has_visible, egui::Button::new("Cascade Windows"))
                        .clicked()
                    {
                        self.cascade_windows(desktop_rect);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(has_visible, egui::Button::new("Tile Windows"))
                        .clicked()
                    {
                        self.tile_windows(desktop_rect);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(has_visible, egui::Button::new("Show Desktop (Minimize All)"))
                        .clicked()
                    {
                        self.minimize_all_windows();
                        ui.close_menu();
                    }
                    classic_separator(ui);
                    for preset in ThemePreset::ALL {
                        let label = if *preset == self.theme {
                            format!("* {}", preset.label())
                        } else {
                            preset.label().to_string()
                        };
                        if ui.button(label).clicked() {
                            self.apply_theme_preset(ctx, *preset);
                            ui.close_menu();
                        }
                    }
                    classic_separator(ui);
                    let mut fs_checked = self.fullscreen;
                    if ui.checkbox(&mut fs_checked, "Full Screen   F11").changed() {
                        self.set_fullscreen(ctx, fs_checked);
                        ui.close_menu();
                    }
                    if ui.button("Credits & Settings...").clicked() {
                        self.credits.open = true;
                        self.active_window_id = None;
                        ui.close_menu();
                    }
                });

                self.render_desktop_icons(ui, desktop_rect);
            });

        // Ctrl+Tab / Ctrl+Shift+Tab window cycling (stable creation order)
        if !ctx.wants_keyboard_input()
            && !self.windows.is_empty()
            && !self.new_folder_modal.open
            && self.rename_modal.is_none()
            && self.confirm_close_id.is_none()
        {
            let cycle_reverse = if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT), Key::Tab)
            }) {
                Some(true)
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Tab)) {
                Some(false)
            } else {
                None
            };
            if let Some(reverse) = cycle_reverse {
                let mut sorted_ids: Vec<u64> = self.windows.iter().map(|w| w.id).collect();
                sorted_ids.sort_unstable();
                let current_active =
                    if self.desktop_has_focus || self.start_menu_open || self.credits.open {
                        None
                    } else {
                        self.active_window_id
                    };
                if let Some(target_id) = next_cycle_window_id(&sorted_ids, current_active, reverse)
                {
                    self.credits.open = false;
                    self.focus_window(target_id);
                }
            }
        }

        // Keyboard shortcuts for desktop selection (Enter opens selected, Delete removes custom shortcuts)
        if self.desktop_has_focus
            && !self.start_menu_open
            && !self.credits.open
            && !self.new_folder_modal.open
            && self.rename_modal.is_none()
            && self.confirm_close_id.is_none()
            && !ctx.wants_keyboard_input()
            && !self.selected_desktop_icons.is_empty()
        {
            if ctx.input(|i| i.key_pressed(Key::Enter)) {
                let ids: Vec<String> = self.selected_desktop_icons.iter().cloned().collect();
                for id in ids {
                    self.launch_desktop_item(&id);
                }
            } else if ctx.input(|i| i.key_pressed(Key::Delete)) {
                let ids: Vec<String> = self.selected_desktop_icons.iter().cloned().collect();
                self.remove_custom_desktop_items(&ids);
            }
        }

        self.process_pending_desktop_dialog();
        self.process_pending_opens();
        self.render_windows(ctx, desktop_rect);
        self.render_start_menu(ctx, desktop_rect);
        self.render_credits_window(ctx, desktop_rect);
        self.render_new_folder_modal(ctx, desktop_rect);
        self.render_rename_modal(ctx, desktop_rect);
        self.render_confirm_close(ctx, desktop_rect);
        self.render_notifications(ctx, desktop_rect);
        self.flush_pending_z_order(ctx);

        self.ppm_dump.update(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self
            .service_ctx
            .settings
            .set_module_pref("desktop_fullscreen", &self.fullscreen);
        for win in &mut self.windows {
            if let Some(mut module) = win.module.take() {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    module.on_shutdown();
                }));
            }
        }
        let _ = self.service_ctx.settings.save();
    }
}

enum LauncherRowAction {
    Launch,
    TogglePin,
}

fn render_launcher_row(
    ui: &mut Ui,
    icons: &mut IconCache,
    meta: &ModuleMeta,
    is_pinned: bool,
    palette: &RetroPalette,
) -> Option<LauncherRowAction> {
    let mut action = None;
    let row_h = 36.0;
    let total_w = ui.available_width();
    let pin_w = 24.0;
    let gutter = 14.0;
    let spacing = ui.spacing().item_spacing.x;
    let main_w = (total_w - pin_w - spacing - gutter).max(80.0);

    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(main_w, row_h), Sense::click());
        if ui.is_rect_visible(rect) {
            let hovered = resp.hovered();
            if hovered {
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.selection_bg);
            }
            let icon_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 4.0, rect.center().y - 12.0),
                Vec2::splat(24.0),
            );
            let tex = icons.get(ui.ctx(), meta.icon, 32);
            ui.painter().image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );

            let fg = if hovered {
                palette.selection_text
            } else {
                palette.text_primary
            };
            let sub_fg = if hovered {
                palette.selection_text
            } else {
                palette.text_muted
            };

            let name_galley = ui.painter().layout_no_wrap(
                meta.name.to_string(),
                egui::TextStyle::Body.resolve(ui.style()),
                fg,
            );
            ui.painter().galley(
                Pos2::new(icon_rect.right() + 6.0, rect.top() + 3.0),
                name_galley,
                fg,
            );

            let desc_clip = Rect::from_min_max(
                Pos2::new(icon_rect.right() + 6.0, rect.top() + 19.0),
                Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
            );
            let desc_galley = ui.painter().layout_no_wrap(
                meta.description.to_string(),
                egui::TextStyle::Small.resolve(ui.style()),
                sub_fg,
            );
            ui.painter()
                .with_clip_rect(desc_clip)
                .galley(desc_clip.min, desc_galley, sub_fg);
        }
        if resp.clicked() {
            action = Some(LauncherRowAction::Launch);
        }

        if draw_pushpin_button(ui, is_pinned, palette).clicked() {
            action = Some(LauncherRowAction::TogglePin);
        }
    });

    action
}

fn draw_pushpin_button(ui: &mut Ui, is_pinned: bool, palette: &RetroPalette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let pressed = is_pinned || resp.is_pointer_button_down_on();
        let bg = if is_pinned {
            if resp.hovered() {
                Color32::from_rgb(0x36, 0x9C, 0x62)
            } else {
                palette.pin_active_bg
            }
        } else if resp.hovered() {
            palette.panel_bg_alt
        } else {
            palette.panel_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, palette);

        if is_pinned {
            ui.painter().rect_stroke(
                rect.shrink(2.0),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Color32::from_rgb(0xFF, 0xD8, 0x40)),
                StrokeKind::Inside,
            );
        }

        let shift = if pressed { Vec2::splat(0.5) } else { Vec2::ZERO };
        let c = rect.center() + shift;
        let painter = ui.painter();

        if is_pinned {
            let gold = Color32::from_rgb(0xFF, 0xD8, 0x40);
            let gold_hi = Color32::from_rgb(0xFF, 0xF4, 0xB8);
            // Upright pushpin: cap, waist, flange, and crisp vertical needle
            painter.line_segment(
                [Pos2::new(c.x - 4.0, c.y - 6.0), Pos2::new(c.x + 4.0, c.y - 6.0)],
                Stroke::new(2.2_f32, gold),
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, c.y - 2.5), Vec2::new(4.0, 5.0)),
                CornerRadius::ZERO,
                gold,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y - 4.5), Pos2::new(c.x - 1.0, c.y - 0.5)],
                Stroke::new(1.0_f32, gold_hi),
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.0, c.y + 0.5), Pos2::new(c.x + 5.0, c.y + 0.5)],
                Stroke::new(2.2_f32, gold),
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y + 1.5), Pos2::new(c.x, c.y + 7.5)],
                Stroke::new(1.5_f32, Color32::WHITE),
            );
        } else {
            let muted = palette.text_muted;
            // Tilted 45-deg pushpin pointing down-left
            painter.line_segment(
                [Pos2::new(c.x + 1.5, c.y - 6.0), Pos2::new(c.x + 6.0, c.y - 1.5)],
                Stroke::new(2.0_f32, muted),
            );
            painter.line_segment(
                [Pos2::new(c.x + 3.5, c.y - 3.5), Pos2::new(c.x + 0.5, c.y - 0.5)],
                Stroke::new(3.2_f32, muted),
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.5, c.y - 3.5), Pos2::new(c.x + 3.5, c.y + 2.5)],
                Stroke::new(2.0_f32, muted),
            );
            painter.line_segment(
                [Pos2::new(c.x - 0.5, c.y + 0.5), Pos2::new(c.x - 5.5, c.y + 5.5)],
                Stroke::new(1.4_f32, muted),
            );
        }
    }
    resp.on_hover_text(if is_pinned {
        "Unpin from Start Menu"
    } else {
        "Pin to Start Menu"
    })
}

fn taskbar_icon_button(
    ui: &mut Ui,
    icons: &mut IconCache,
    icon_id: IconId,
    label: &str,
    active: bool,
    width: f32,
    palette: &RetroPalette,
) -> bool {
    taskbar_icon_button_resp(ui, icons, icon_id, label, active, width, palette).clicked()
}

fn taskbar_icon_button_resp(
    ui: &mut Ui,
    icons: &mut IconCache,
    icon_id: IconId,
    label: &str,
    active: bool,
    width: f32,
    palette: &RetroPalette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let pressed = active || resp.is_pointer_button_down_on();
        let bg = if active || resp.hovered() {
            palette.panel_bg_alt
        } else {
            palette.panel_bg
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, palette);

        let shift = if pressed { Vec2::splat(1.0) } else { Vec2::ZERO };
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 5.0, rect.center().y - 8.0) + shift,
            Vec2::splat(16.0),
        );
        let tex = icons.get(ui.ctx(), icon_id, 16);
        ui.painter().image(
            tex.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );

        let text_clip = Rect::from_min_max(
            Pos2::new(icon_rect.right() + 4.0, rect.top() + 2.0),
            Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
        );
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::TextStyle::Small.resolve(ui.style()),
            palette.text_primary,
        );
        ui.painter().with_clip_rect(text_clip).galley(
            Pos2::new(text_clip.left(), rect.center().y - galley.size().y * 0.5) + shift,
            galley,
            palette.text_primary,
        );
    }
    resp
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskbarClick {
    Focus,
    Minimize,
}

/// Windows-style taskbar button behaviour: clicking the active, focused window's button
/// minimises it; clicking any covered, background, minimised, or unfocused window's button
/// brings it to the front and activates it.
fn taskbar_click_action(
    is_top_visible: bool,
    is_active_focus: bool,
    minimized: bool,
    shell_focused: bool,
) -> TaskbarClick {
    if is_top_visible && is_active_focus && !minimized && shell_focused {
        TaskbarClick::Minimize
    } else {
        TaskbarClick::Focus
    }
}

/// Small bevelled text toggle used in the taskbar tray.
fn tray_toggle_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    width: f32,
    palette: &RetroPalette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if active {
            palette.pin_active_bg
        } else if resp.hovered() {
            palette.panel_bg_alt
        } else {
            palette.panel_bg
        };
        let fg = if active {
            palette.pin_active_text
        } else {
            palette.text_primary
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !active, palette);
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::TextStyle::Small.resolve(ui.style()),
            fg,
        );
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, fg);
    }
    resp
}

fn topmost_window_at(windows: &[(u64, Rect, bool)], pos: Pos2) -> Option<u64> {
    windows
        .iter()
        .rev()
        .find(|(_, rect, minimized)| !*minimized && rect.contains(pos))
        .map(|(id, _, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_click_activates_unless_window_is_already_active() {
        // Active, focused top window -> minimise (Windows default)
        assert_eq!(taskbar_click_action(true, true, false, true), TaskbarClick::Minimize);
        // Covered window -> bring to front
        assert_eq!(taskbar_click_action(false, false, false, true), TaskbarClick::Focus);
        // Behind a pinned window (active_focus=true, not top visible) -> bring to front
        assert_eq!(taskbar_click_action(false, true, false, true), TaskbarClick::Focus);
        // Minimised window -> restore + front
        assert_eq!(taskbar_click_action(true, true, true, true), TaskbarClick::Focus);
        // Top window but desktop/start/credits has focus -> first click activates, never minimises
        assert_eq!(taskbar_click_action(true, true, false, false), TaskbarClick::Focus);
        assert_eq!(taskbar_click_action(true, false, false, true), TaskbarClick::Focus);
    }

    #[test]
    fn taskbar_creation_order_stays_stable_when_windows_reorder_for_z_order() {
        let z_ordered_ids = [3_u64, 1, 2];
        let mut taskbar_order: Vec<usize> = (0..z_ordered_ids.len()).collect();
        taskbar_order.sort_by_key(|&i| z_ordered_ids[i]);
        let labels: Vec<u64> = taskbar_order.into_iter().map(|i| z_ordered_ids[i]).collect();
        assert_eq!(labels, vec![1, 2, 3]);
    }

    #[test]
    fn marquee_intersection_selects_overlapping_and_preserves_base() {
        let items = vec![
            (
                "notepad".to_string(),
                Rect::from_min_size(Pos2::new(12.0, 12.0), Vec2::new(88.0, 74.0)),
            ),
            (
                "paint".to_string(),
                Rect::from_min_size(Pos2::new(12.0, 92.0), Vec2::new(88.0, 74.0)),
            ),
            (
                "sound".to_string(),
                Rect::from_min_size(Pos2::new(108.0, 12.0), Vec2::new(88.0, 74.0)),
            ),
        ];

        let marquee = Rect::from_two_pos(Pos2::new(50.0, 50.0), Pos2::new(120.0, 110.0));
        let empty_base = HashSet::new();
        let selected = marquee_selected_ids(marquee, &items, &empty_base);
        assert!(selected.contains("notepad"));
        assert!(selected.contains("paint"));
        assert!(selected.contains("sound"));

        let small_marquee = Rect::from_two_pos(Pos2::new(15.0, 15.0), Pos2::new(40.0, 40.0));
        let mut base = HashSet::new();
        base.insert("sound".to_string());
        let with_base = marquee_selected_ids(small_marquee, &items, &base);
        assert_eq!(with_base.len(), 2);
        assert!(with_base.contains("notepad"));
        assert!(with_base.contains("sound"));
        assert!(!with_base.contains("paint"));
    }

    #[test]
    fn group_drag_delta_clamping_preserves_relative_offsets() {
        let positions = vec![[10.0, 20.0], [110.0, 80.0]];
        let clamped_left = clamp_group_drag_delta(&positions, Vec2::new(-30.0, -50.0), 500.0, 400.0);
        assert_eq!(clamped_left, Vec2::new(-10.0, -20.0));

        let clamped_right = clamp_group_drag_delta(&positions, Vec2::new(450.0, 380.0), 500.0, 400.0);
        assert_eq!(clamped_right, Vec2::new(390.0, 320.0));

        let ok = clamp_group_drag_delta(&positions, Vec2::new(25.0, -5.0), 500.0, 400.0);
        assert_eq!(ok, Vec2::new(25.0, -5.0));
    }

    #[test]
    fn snap_to_grid_aligns_and_clamps() {
        assert_eq!(snap_position_to_grid([12.0, 12.0], 800.0, 600.0), [12.0, 12.0]);
        assert_eq!(snap_position_to_grid([50.0, 48.0], 800.0, 600.0), [12.0, 12.0]);
        assert_eq!(snap_position_to_grid([75.0, 60.0], 800.0, 600.0), [108.0, 92.0]);
        assert_eq!(snap_position_to_grid([-20.0, 999.0], 200.0, 150.0), [12.0, 150.0]);
    }

    #[test]
    fn custom_desktop_item_serde_round_trip() {
        let items = vec![
            CustomDesktopItem {
                id: "custom_1".to_string(),
                label: "My Notes".to_string(),
                path: PathBuf::from(r"C:\Users\demo\notes.txt"),
                is_folder: false,
            },
            CustomDesktopItem {
                id: "custom_2".to_string(),
                label: "Projects".to_string(),
                path: PathBuf::from(r"D:\Projects"),
                is_folder: true,
            },
        ];
        let json = serde_json::to_string(&items).expect("serialize");
        let decoded: Vec<CustomDesktopItem> = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, items);
    }

    #[test]
    fn topmost_window_hit_test_selects_windows_behind_and_skips_minimized() {
        let back = Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(300.0, 220.0));
        let front = Rect::from_min_size(Pos2::new(180.0, 90.0), Vec2::new(300.0, 220.0));
        let hidden = Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(500.0, 400.0));
        let windows = vec![(1, back, false), (2, front, false), (3, hidden, true)];

        // Exposed region of window 1 (behind window 2) selects window 1
        assert_eq!(topmost_window_at(&windows, Pos2::new(60.0, 60.0)), Some(1));
        // Overlap region selects topmost non-minimized window 2
        assert_eq!(topmost_window_at(&windows, Pos2::new(210.0, 120.0)), Some(2));
        // Empty desktop misses all windows
        assert_eq!(topmost_window_at(&windows, Pos2::new(10.0, 10.0)), None);
    }

    fn make_test_shell(ctx: &egui::Context, desktop_rect: Rect) -> OctoShell {
        let settings = SettingsStore::load_or_default(
            std::env::temp_dir().join("octoking_shell_unit_test_unused"),
        );
        let service_ctx = ServiceContext::new(ctx.clone(), settings);
        OctoShell {
            registry: ModuleRegistry::new(),
            service_ctx,
            icons: IconCache::new(),
            win_icons: WinIconCache::new(),
            windows: Vec::new(),
            next_window_id: 1,
            active_window_id: None,
            theme: ThemePreset::ClassicTeal,
            start_menu_open: false,
            start_menu_size: START_MENU_DEFAULT_SIZE,
            start_button_rect: None,
            launcher_search: String::new(),
            selected_category: None,
            credits: CreditsWindowState::default(),
            always_on_top: false,
            desktop_shortcuts_checked: false,
            notifications: Vec::new(),
            ipc_rx: None,
            _ipc_server: None,
            shortcuts: None,
            confirm_close_id: None,
            desktop_icon_positions: HashMap::new(),
            custom_desktop_items: Vec::new(),
            selected_desktop_icons: HashSet::new(),
            snap_to_grid: false,
            marquee_start: None,
            marquee_current: None,
            marquee_base_selection: HashSet::new(),
            desktop_has_focus: true,
            new_folder_modal: NewFolderModal {
                open: false,
                name: "New Folder".to_string(),
                base_dir: PathBuf::from("."),
            },
            rename_modal: None,
            pending_desktop_dialog: None,
            last_desktop_click: None,
            cascade_offset: 0,
            pending_open_requests: Vec::new(),
            last_desktop_rect: desktop_rect,
            pending_move_to_top: VecDeque::new(),
            fullscreen: false,
            startup_fullscreen_pending: false,
            ppm_dump: PpmDumpState::from_env(),
        }
    }

    fn pointer_press_input(screen_rect: Rect, pos: Pos2, pressed: bool) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(screen_rect),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn clicking_window_behind_brings_it_to_top_in_egui_layer_order() {
        let ctx = egui::Context::default();
        let desktop_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0));
        let screen_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 732.0));
        apply_theme(&ctx, ThemePreset::ClassicTeal);

        let mut shell = make_test_shell(&ctx, desktop_rect);
        let win1_rect = Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(340.0, 260.0));
        let win2_rect = Rect::from_min_size(Pos2::new(180.0, 90.0), Vec2::new(340.0, 260.0));
        shell.windows.push(WindowInstance {
            id: 1,
            module_id: "win1".to_string(),
            title: "Window One".to_string(),
            icon: IconId::Notepad,
            rect: win1_rect,
            restore_rect: None,
            minimized: false,
            maximized: false,
            module: None,
            crashed: None,
        });
        shell.windows.push(WindowInstance {
            id: 2,
            module_id: "win2".to_string(),
            title: "Window Two".to_string(),
            icon: IconId::Paint,
            rect: win2_rect,
            restore_rect: None,
            minimized: false,
            maximized: false,
            module: None,
            crashed: None,
        });
        shell.active_window_id = Some(2);
        shell.desktop_has_focus = false;
        shell.enqueue_move_to_top(2);

        let win1_layer = LayerId::new(Order::Middle, Id::new(("octo_win", 1_u64)));
        let win2_layer = LayerId::new(Order::Middle, Id::new(("octo_win", 2_u64)));

        let run_frame = |shell: &mut OctoShell, raw: egui::RawInput| {
            let _ = ctx.run(raw, |ctx| {
                shell.render_taskbar(ctx);
                shell.render_windows(ctx, desktop_rect);
                shell.flush_pending_z_order(ctx);
            });
        };

        // Establish initial order with win 2 on top.
        run_frame(
            &mut shell,
            egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            },
        );
        run_frame(
            &mut shell,
            egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            },
        );
        assert_eq!(
            ctx.memory(|m| m.areas().top_layer_id(Order::Middle)),
            Some(win2_layer),
            "win 2 should initially be on top"
        );

        // Click exposed region of win 1 (behind win 2), then settle for a second frame.
        let exposed_win1 = Pos2::new(80.0, 120.0);
        assert!(win1_rect.contains(exposed_win1) && !win2_rect.contains(exposed_win1));
        run_frame(
            &mut shell,
            pointer_press_input(screen_rect, exposed_win1, true),
        );
        run_frame(
            &mut shell,
            pointer_press_input(screen_rect, exposed_win1, false),
        );
        assert_eq!(
            ctx.memory(|m| m.areas().top_layer_id(Order::Middle)),
            Some(win1_layer),
            "win 1 should move to top after clicking its exposed region"
        );
        assert_eq!(shell.active_window_id, Some(1));

        // Click exposed region of win 2, then verify win 2 returns to top.
        let exposed_win2 = Pos2::new(450.0, 200.0);
        assert!(win2_rect.contains(exposed_win2) && !win1_rect.contains(exposed_win2));
        run_frame(
            &mut shell,
            pointer_press_input(screen_rect, exposed_win2, true),
        );
        run_frame(
            &mut shell,
            pointer_press_input(screen_rect, exposed_win2, false),
        );
        assert_eq!(
            ctx.memory(|m| m.areas().top_layer_id(Order::Middle)),
            Some(win2_layer),
            "win 2 should return to top after clicking it"
        );
        assert_eq!(shell.active_window_id, Some(2));
    }

    #[test]
    fn flush_pending_z_order_pops_at_most_one_visible_window_per_frame() {
        let ctx = egui::Context::default();
        let desktop_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0));
        let mut shell = make_test_shell(&ctx, desktop_rect);
        for (id, minimized) in [(1_u64, true), (2_u64, false), (3_u64, false)] {
            shell.windows.push(WindowInstance {
                id,
                module_id: format!("m{id}"),
                title: format!("Win {id}"),
                icon: IconId::Notepad,
                rect: Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(300.0, 200.0)),
                restore_rect: None,
                minimized,
                maximized: false,
                module: None,
                crashed: None,
            });
        }
        // Queue: closed (99), minimized (1), visible (2), visible (3)
        shell.enqueue_move_to_top(99);
        shell.enqueue_move_to_top(1);
        shell.enqueue_move_to_top(2);
        shell.enqueue_move_to_top(3);
        // Re-enqueue 2 to verify deduplication moves it to back
        shell.enqueue_move_to_top(2);
        assert_eq!(
            shell.pending_move_to_top.iter().copied().collect::<Vec<_>>(),
            vec![99, 1, 3, 2]
        );

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            shell.render_windows(ctx, desktop_rect);
            shell.flush_pending_z_order(ctx);
        });
        // Skipped 99 & 1, flushed 3, left 2 for the next frame
        assert_eq!(
            shell.pending_move_to_top.iter().copied().collect::<Vec<_>>(),
            vec![2]
        );

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            shell.render_windows(ctx, desktop_rect);
            shell.flush_pending_z_order(ctx);
        });
        assert!(shell.pending_move_to_top.is_empty());
        assert_eq!(
            ctx.memory(|m| m.areas().top_layer_id(Order::Middle)),
            Some(LayerId::new(Order::Middle, Id::new(("octo_win", 2_u64))))
        );
    }

    #[test]
    fn cascade_rects_step_and_stay_inside_desktop() {
        let desktop = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0));
        assert!(compute_cascade_rects(0, desktop).is_empty());

        let rects = compute_cascade_rects(5, desktop);
        assert_eq!(rects.len(), 5);
        for (i, r) in rects.iter().enumerate() {
            assert!(
                r.left() >= desktop.left()
                    && r.top() >= desktop.top()
                    && r.right() <= desktop.right()
                    && r.bottom() <= desktop.bottom(),
                "cascade rect {i} escaped desktop: {r:?}"
            );
            if i > 0 {
                assert!(r.left() > rects[i - 1].left());
                assert!(r.top() > rects[i - 1].top());
            }
        }

        // Many windows wrap instead of marching off-screen
        let many = compute_cascade_rects(20, desktop);
        for r in many {
            assert!(desktop.contains_rect(r), "wrapped cascade rect escaped: {r:?}");
        }

        // Tiny desktop still clamps cleanly without panic
        let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(260.0, 180.0));
        for r in compute_cascade_rects(3, tiny) {
            assert!(r.left() >= tiny.left() && r.top() >= tiny.top());
            assert!(r.right() <= tiny.right() + 0.01 && r.bottom() <= tiny.bottom() + 0.01);
        }
    }

    #[test]
    fn tile_rects_cover_desktop_without_overlap() {
        let desktop = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0));
        assert!(compute_tile_rects(0, desktop).is_empty());

        for count in [1, 2, 3, 4, 5, 6] {
            let rects = compute_tile_rects(count, desktop);
            assert_eq!(rects.len(), count);
            let mut total_area = 0.0_f32;
            for i in 0..rects.len() {
                let r = rects[i];
                assert!(r.width() > 0.0 && r.height() > 0.0);
                assert!(r.left() >= desktop.left() - 0.01 && r.right() <= desktop.right() + 0.01);
                assert!(r.top() >= desktop.top() - 0.01 && r.bottom() <= desktop.bottom() + 0.01);
                total_area += r.width() * r.height();
                for (j, other) in rects.iter().enumerate().skip(i + 1) {
                    let inter = r.intersect(*other);
                    assert!(
                        !inter.is_positive(),
                        "tile count={count}: rects {i} ({r:?}) and {j} ({other:?}) overlap"
                    );
                }
            }
            let expected_area = desktop.width() * desktop.height();
            assert!(
                (total_area - expected_area).abs() < 1.0,
                "tile count={count}: area {total_area} != {expected_area}"
            );
        }
    }

    #[test]
    fn minimize_all_hides_windows_and_focuses_desktop() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 700.0));
        let mut shell = make_test_shell(&ctx, desktop);
        for id in [1_u64, 2_u64] {
            shell.windows.push(WindowInstance {
                id,
                module_id: format!("m{id}"),
                title: format!("Win {id}"),
                icon: IconId::Notepad,
                rect: Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(300.0, 200.0)),
                restore_rect: None,
                minimized: false,
                maximized: false,
                module: None,
                crashed: None,
            });
        }
        shell.active_window_id = Some(2);
        shell.desktop_has_focus = false;
        shell.start_menu_open = true;
        shell.enqueue_move_to_top(2);

        shell.minimize_all_windows();

        assert!(shell.windows.iter().all(|w| w.minimized));
        assert_eq!(shell.active_window_id, None);
        assert!(shell.desktop_has_focus);
        assert!(!shell.start_menu_open);
        assert!(shell.pending_move_to_top.is_empty());
    }

    #[test]
    fn clamp_window_rect_keeps_drag_handle_visible() {
        let desktop = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(800.0, 600.0));

        let off_left = Rect::from_min_size(Pos2::new(-500.0, -200.0), Vec2::new(300.0, 200.0));
        let c_left = clamp_window_rect(off_left, desktop);
        assert_eq!(c_left.min, Pos2::ZERO);

        let off_right = Rect::from_min_size(Pos2::new(999.0, 999.0), Vec2::new(300.0, 200.0));
        let c_right = clamp_window_rect(off_right, desktop);
        assert_eq!(c_right.left(), desktop.right() - WIN_VISIBLE_HANDLE_W);
        assert_eq!(c_right.top(), desktop.bottom() - WIN_VISIBLE_HANDLE_H);

        let huge = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(2000.0, 1500.0));
        let c_huge = clamp_window_rect(huge, desktop);
        assert_eq!(c_huge.size(), desktop.size());
    }

    #[test]
    fn next_cycle_window_id_cycles_forward_and_backward() {
        assert_eq!(next_cycle_window_id(&[], None, false), None);
        let ids = [1_u64, 3, 5];
        assert_eq!(next_cycle_window_id(&ids, None, false), Some(1));
        assert_eq!(next_cycle_window_id(&ids, None, true), Some(5));
        assert_eq!(next_cycle_window_id(&ids, Some(1), false), Some(3));
        assert_eq!(next_cycle_window_id(&ids, Some(5), false), Some(1));
        assert_eq!(next_cycle_window_id(&ids, Some(1), true), Some(5));
        assert_eq!(next_cycle_window_id(&ids, Some(3), true), Some(1));
    }

    #[test]
    fn desktop_icon_max_rows_prevents_vertical_overlap() {
        assert_eq!(desktop_icon_max_rows(50.0), 1);
        assert_eq!(desktop_icon_max_rows(320.0), 3);
        assert_eq!(desktop_icon_max_rows(350.0), 4);
        for h in [100.0_f32, 320.0, 350.0, 700.0] {
            let rows = desktop_icon_max_rows(h);
            let last_bottom = ICON_PAD_Y + (rows - 1) as f32 * ICON_STEP_Y + ICON_CELL_H;
            if rows > 1 {
                assert!(
                    last_bottom <= h - ICON_PAD_Y + 0.01,
                    "height {h}: {rows} rows overflow (last_bottom={last_bottom})"
                );
            }
        }
    }
}
