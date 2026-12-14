use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use egui::{Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use octoking_core::{
    platform, IconId, ModuleCategory, ModuleCommand, ModuleMeta, ModuleRegistry, NotifyLevel,
    OctoModule, ServiceContext, SettingsStore,
};

use crate::common::{
    notify_accent_color, panic_message, render_confirm_close_modal, render_credits_modal,
    spawn_octoking_desktop, spawn_octoking_module, ConfirmCloseOutcome, CreditsWindowState,
    NotificationToast, PpmDumpState, ShortcutCallbacks,
};
use crate::icons::IconCache;
use crate::theme::{active_palette, apply_theme, RetroPalette, ThemePreset};
use crate::widgets::{classic_button, classic_vertical_separator, draw_bevel_rect};

pub struct StandaloneShell {
    registry: ModuleRegistry,
    meta: ModuleMeta,
    module: Option<Box<dyn OctoModule>>,
    crashed: Option<String>,
    service_ctx: ServiceContext,
    icons: IconCache,
    theme: ThemePreset,
    current_title: String,
    always_on_top: bool,
    fullscreen: bool,
    credits: CreditsWindowState,
    desktop_shortcuts_checked: bool,
    shortcuts: Option<ShortcutCallbacks>,
    notifications: Vec<NotificationToast>,
    confirm_close_open: bool,
    allow_close: bool,
    ppm_dump: PpmDumpState,
}

impl StandaloneShell {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut registry: ModuleRegistry,
        settings: SettingsStore,
        module_id: &str,
        initial_file: Option<PathBuf>,
        shortcuts: Option<ShortcutCallbacks>,
    ) -> Self {
        let theme = ThemePreset::from_id(&settings.theme_id);
        apply_theme(&cc.egui_ctx, theme);

        let meta = registry
            .find_by_id(module_id)
            .map(|d| d.meta.clone())
            .unwrap_or(ModuleMeta {
                id: "notepad",
                name: "OctoKing",
                description: "",
                category: ModuleCategory::Accessories,
                icon: IconId::Octopus,
                default_size: [800.0, 560.0],
                supported_extensions: &[],
            });

        let mut service_ctx = ServiceContext::new(cc.egui_ctx.clone(), settings);
        let mut notifications = Vec::new();
        let mut crashed: Option<String> = None;
        let mut instance = registry.instantiate(meta.id);

        if let Some(mod_box) = instance.as_mut() {
            let init_res = catch_unwind(AssertUnwindSafe(|| {
                mod_box.on_init(&mut service_ctx);
            }));
            if let Err(err) = init_res {
                crashed = Some(panic_message(err));
            }
        } else {
            crashed = Some(format!("Failed to instantiate module '{}'.", meta.name));
        }

        if crashed.is_none() {
            if let (Some(mod_box), Some(path)) = (instance.as_mut(), initial_file.as_deref()) {
                let open_res = catch_unwind(AssertUnwindSafe(|| {
                    mod_box.on_open_file(path, &mut service_ctx)
                }));
                match open_res {
                    Ok(Ok(())) => {
                        service_ctx.settings.add_recent_file(path.to_path_buf());
                        let _ = service_ctx.settings.save();
                    }
                    Ok(Err(e)) => {
                        NotificationToast::push(
                            &mut notifications,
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

        if crashed.is_some() {
            instance = None;
        }

        let current_title = if let Some(path) = initial_file.as_deref() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                format!("{} - {name}", meta.name)
            } else {
                meta.name.to_string()
            }
        } else {
            meta.name.to_string()
        };

        let mut shell = Self {
            registry,
            meta,
            module: instance,
            crashed,
            service_ctx,
            icons: IconCache::new(),
            theme,
            current_title: current_title.clone(),
            always_on_top: false,
            fullscreen: false,
            credits: CreditsWindowState::default(),
            desktop_shortcuts_checked: false,
            shortcuts,
            notifications,
            confirm_close_open: false,
            allow_close: false,
            ppm_dump: PpmDumpState::from_env(),
        };

        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(current_title));
        shell.drain_service_commands(&cc.egui_ctx);
        shell
    }

    fn restart_module(&mut self, ctx: &egui::Context) {
        if let Some(mut old) = self.module.take() {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                old.on_shutdown();
            }));
        }
        self.crashed = None;
        let mut instance = self.registry.instantiate(self.meta.id);
        if let Some(mod_box) = instance.as_mut() {
            let init_res = catch_unwind(AssertUnwindSafe(|| {
                mod_box.on_init(&mut self.service_ctx);
            }));
            if let Err(err) = init_res {
                self.crashed = Some(panic_message(err));
                instance = None;
            }
        } else {
            self.crashed = Some(format!("Failed to instantiate module '{}'.", self.meta.name));
        }
        self.module = instance;
        self.drain_service_commands(ctx);
    }

    fn open_dropped_file(&mut self, ctx: &egui::Context, path: &Path) {
        let Some(mut mod_box) = self.module.take() else {
            return;
        };
        let open_res = catch_unwind(AssertUnwindSafe(|| {
            mod_box.on_open_file(path, &mut self.service_ctx)
        }));
        match open_res {
            Ok(Ok(())) => {
                self.module = Some(mod_box);
                self.service_ctx.settings.add_recent_file(path.to_path_buf());
                let _ = self.service_ctx.settings.save();
            }
            Ok(Err(err)) => {
                self.module = Some(mod_box);
                NotificationToast::push(
                    &mut self.notifications,
                    NotifyLevel::Warn,
                    format!("Could not open '{}': {err}", path.display()),
                );
            }
            Err(err) => {
                self.crashed = Some(panic_message(err));
                NotificationToast::push(
                    &mut self.notifications,
                    NotifyLevel::Error,
                    format!("Module '{}' recovered from a crash.", self.meta.name),
                );
            }
        }
        self.drain_service_commands(ctx);
    }

    fn request_close(&mut self, ctx: &egui::Context) {
        let unsaved = self
            .module
            .as_ref()
            .is_some_and(|m| m.has_unsaved_changes());
        if unsaved && !self.allow_close {
            self.confirm_close_open = true;
        } else {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn drain_service_commands(&mut self, ctx: &egui::Context) {
        let cmds = self.service_ctx.take_commands();
        for cmd in cmds {
            match cmd {
                ModuleCommand::OpenModule { module_id, file } => {
                    if let Err(err) = spawn_octoking_module(&module_id, file.as_deref()) {
                        NotificationToast::push(&mut self.notifications, NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::OpenPathExternal(path) => {
                    if let Err(err) = platform::open_path_external(&path) {
                        NotificationToast::push(&mut self.notifications, NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::RevealInFolder(path) => {
                    if let Err(err) = platform::reveal_in_folder(&path) {
                        NotificationToast::push(&mut self.notifications, NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::OpenUrl(url) => {
                    if let Err(err) = platform::open_url(&url) {
                        NotificationToast::push(&mut self.notifications, NotifyLevel::Error, err);
                    }
                }
                ModuleCommand::ShowCredits => {
                    self.credits.rect = None;
                    self.credits.maximized = false;
                    self.credits.open = true;
                }
                ModuleCommand::SetTitle(title) => {
                    if self.current_title != title {
                        self.current_title = title.clone();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
                    }
                }
                ModuleCommand::Notify { level, message } => {
                    NotificationToast::push(&mut self.notifications, level, message);
                }
                ModuleCommand::RequestClose => {
                    self.request_close(ctx);
                }
            }
        }
    }

    fn render_utility_strip(&mut self, ctx: &egui::Context) {
        NotificationToast::retain_recent(&mut self.notifications, ctx);
        let palette = active_palette(ctx);

        egui::TopBottomPanel::bottom("octoking_standalone_strip")
            .exact_height(26.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(egui::Margin::symmetric(4, 2)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect().expand2(Vec2::new(4.0, 2.0));
                ui.painter().line_segment(
                    [bar_rect.left_top(), bar_rect.right_top()],
                    Stroke::new(1.0_f32, palette.bevel_light),
                );

                let right_reserve = 226.0;
                let left_w = (ui.available_width() - right_reserve - 4.0).max(40.0);

                ui.horizontal(|ui| {
                    // Left: active status / notification
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect());
                            if let Some(latest) = self.notifications.last() {
                                let accent = notify_accent_color(latest.level, &palette);
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(4.0, 14.0), Sense::hover());
                                ui.painter().rect_filled(dot_rect, CornerRadius::ZERO, accent);
                                let msg_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(&latest.message)
                                            .small()
                                            .color(palette.text_primary),
                                    )
                                    .truncate(),
                                );
                                msg_resp.on_hover_text(&latest.message);
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{} • 100% Offline", self.meta.name))
                                            .small()
                                            .color(palette.text_muted),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );

                    // Right: Pin Top, Credits, Desktop
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if strip_button(
                            ui,
                            Some((&mut self.icons, IconId::Octopus)),
                            "Desktop",
                            false,
                            None,
                            78.0,
                            &palette,
                        ) {
                            if let Err(err) = spawn_octoking_desktop() {
                                NotificationToast::push(
                                    &mut self.notifications,
                                    NotifyLevel::Error,
                                    err,
                                );
                            }
                        }

                        classic_vertical_separator(ui);

                        if strip_button(
                            ui,
                            Some((&mut self.icons, IconId::Credits)),
                            "Credits",
                            self.credits.open,
                            None,
                            68.0,
                            &palette,
                        ) {
                            self.credits.toggle();
                            if self.credits.open && self.credits.rect.is_none() {
                                self.credits.maximized = false;
                            }
                        }

                        let pin_label = if self.always_on_top { "Pinned" } else { "Pin Top" };
                        let pin_colors = if self.always_on_top {
                            Some((palette.pin_active_bg, palette.pin_active_text))
                        } else {
                            None
                        };
                        if strip_button(
                            ui,
                            None,
                            pin_label,
                            self.always_on_top,
                            pin_colors,
                            58.0,
                            &palette,
                        ) {
                            self.always_on_top = !self.always_on_top;
                            let level = if self.always_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                        }

                        let fs_label = if self.fullscreen {
                            "Exit Full"
                        } else {
                            "Full Screen"
                        };
                        let fs_colors = if self.fullscreen {
                            Some((palette.pin_active_bg, palette.pin_active_text))
                        } else {
                            None
                        };
                        if strip_button(
                            ui,
                            None,
                            fs_label,
                            self.fullscreen,
                            fs_colors,
                            68.0,
                            &palette,
                        ) {
                            let next = !self.fullscreen;
                            self.fullscreen = next;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(next));
                        }
                    });
                });
            });
    }
}

impl eframe::App for StandaloneShell {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            let unsaved = self
                .module
                .as_ref()
                .is_some_and(|m| m.has_unsaved_changes());
            if unsaved {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm_close_open = true;
            }
        }

        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                self.open_dropped_file(ctx, &path);
            }
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            let now = ctx
                .input(|i| i.viewport().fullscreen)
                .unwrap_or(self.fullscreen);
            self.fullscreen = !now;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }

        // Bottom 26px utility strip first so CentralPanel receives exact remaining area
        self.render_utility_strip(ctx);

        let palette = active_palette(ctx);
        let mut restart_requested = false;
        let mut close_requested = false;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.panel_bg).inner_margin(0))
            .show(ctx, |ui| {
                if let Some(err) = self.crashed.clone() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("This tentacle encountered an unexpected error.")
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).small().color(palette.text_muted));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if classic_button(ui, "Restart Module").clicked() {
                                restart_requested = true;
                            }
                            if classic_button(ui, "Close").clicked() {
                                close_requested = true;
                            }
                        });
                    });
                } else if let Some(mut mod_box) = self.module.take() {
                    let res = catch_unwind(AssertUnwindSafe(|| {
                        mod_box.ui(ui, &mut self.service_ctx);
                    }));
                    match res {
                        Ok(()) => {
                            self.module = Some(mod_box);
                        }
                        Err(err) => {
                            self.crashed = Some(panic_message(err));
                            NotificationToast::push(
                                &mut self.notifications,
                                NotifyLevel::Error,
                                format!("Module '{}' recovered from a crash.", self.meta.name),
                            );
                        }
                    }
                }
            });

        if restart_requested {
            self.restart_module(ctx);
        }
        if close_requested {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        self.drain_service_commands(ctx);

        let screen_rect = ctx.screen_rect();
        if self.credits.open {
            render_credits_modal(
                ctx,
                screen_rect,
                &mut self.credits,
                &mut self.icons,
                &mut self.theme,
                &mut self.desktop_shortcuts_checked,
                &mut self.service_ctx,
                self.shortcuts.as_ref(),
                &mut self.notifications,
            );
        }

        if self.confirm_close_open {
            match render_confirm_close_modal(ctx, screen_rect, &self.current_title) {
                ConfirmCloseOutcome::Pending => {}
                ConfirmCloseOutcome::DiscardAndClose => {
                    self.confirm_close_open = false;
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ConfirmCloseOutcome::Cancel => {
                    self.confirm_close_open = false;
                }
            }
        }

        if self.ppm_dump.update(ctx) {
            self.allow_close = true;
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(mut mod_box) = self.module.take() {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                mod_box.on_shutdown();
            }));
        }
        let _ = self.service_ctx.settings.save();
    }
}

fn strip_button(
    ui: &mut Ui,
    icon: Option<(&mut IconCache, IconId)>,
    label: &str,
    active: bool,
    active_colors: Option<(egui::Color32, egui::Color32)>,
    width: f32,
    palette: &RetroPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let pressed = active || resp.is_pointer_button_down_on();
        let (bg, fg) = if active {
            active_colors.unwrap_or((palette.panel_bg_alt, palette.text_primary))
        } else if resp.hovered() {
            (palette.panel_bg_alt, palette.text_primary)
        } else {
            (palette.panel_bg, palette.text_primary)
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        draw_bevel_rect(ui.painter(), rect, !pressed, palette);

        let shift = if pressed { Vec2::splat(1.0) } else { Vec2::ZERO };
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::TextStyle::Small.resolve(ui.style()),
            fg,
        );
        if let Some((cache, icon_id)) = icon {
            let total_w = 14.0 + 4.0 + galley.size().x;
            let start_x = rect.center().x - total_w * 0.5;
            let icon_rect = Rect::from_min_size(
                Pos2::new(start_x, rect.center().y - 7.0) + shift,
                Vec2::splat(14.0),
            );
            let tex = cache.get(ui.ctx(), icon_id, 16);
            ui.painter().image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            ui.painter().galley(
                Pos2::new(icon_rect.right() + 4.0, rect.center().y - galley.size().y * 0.5) + shift,
                galley,
                fg,
            );
        } else {
            ui.painter().galley(
                rect.center() - galley.size() * 0.5 + shift,
                galley,
                fg,
            );
        }
    }
    resp.clicked()
}
