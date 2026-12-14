pub mod studio;
pub mod widgets;

use std::path::Path;
use std::time::Duration;

use egui::{CornerRadius, Id, Key, Modifiers, Pos2, ScrollArea, TextEdit, Vec2};
use octoking_audio::{
    list_input_devices, list_output_devices, AudioPlayer, AudioRecorder, DeviceInfo,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_raised, bevel_frame_sunken, classic_button, classic_menu_bar,
    classic_status_bar, classic_status_pane, classic_toggle_button, classic_toolbar_strip,
    classic_vertical_separator, draw_bevel_rect,
};

use crate::studio::{SoundEffect, SoundStudio};
use crate::widgets::{
    draw_layer_waveform, draw_led_and_vu, draw_time_ruler, format_time_ms,
    render_custom_speed_modal, render_echo_settings_modal, CustomSpeedModal, EchoSettingsModal,
    ModalOutcome, PlaybackStatus, TimelineView, WaveformAction,
};

const AUDIO_FILTER_EXTS: &[&str] = &["wav", "mp3", "flac", "ogg", "m4a", "aac"];

pub struct SoundModule {
    studio: SoundStudio,
    input_devices: Vec<DeviceInfo>,
    output_devices: Vec<DeviceInfo>,
    selected_input: Option<String>,
    selected_output: Option<String>,
    recorder: Option<AudioRecorder>,
    player: Option<AudioPlayer>,
    playback_sample_rate: u32,
    playback_total_secs: f32,
    loop_playback: bool,
    zoom: f32,
    scroll_frac: f32,
    live_peak_smoothed: f32,
    status_note: String,
    drag_anchor: Option<(Pos2, f32)>,
    custom_speed_modal: CustomSpeedModal,
    echo_modal: EchoSettingsModal,
    devices_initialized: bool,
}

impl Default for SoundModule {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundModule {
    pub fn new() -> Self {
        Self {
            studio: SoundStudio::new(),
            input_devices: Vec::new(),
            output_devices: Vec::new(),
            selected_input: None,
            selected_output: None,
            recorder: None,
            player: None,
            playback_sample_rate: 44_100,
            playback_total_secs: 0.0,
            loop_playback: false,
            zoom: 1.0,
            scroll_frac: 0.0,
            live_peak_smoothed: 0.0,
            status_note: "Ready".to_string(),
            drag_anchor: None,
            custom_speed_modal: CustomSpeedModal::default(),
            echo_modal: EchoSettingsModal::default(),
            devices_initialized: false,
        }
    }

    fn refresh_devices(&mut self) {
        self.input_devices = list_input_devices();
        self.output_devices = list_output_devices();

        self.selected_input = pick_preferred_device(&self.input_devices, self.selected_input.as_deref());
        self.selected_output =
            pick_preferred_device(&self.output_devices, self.selected_output.as_deref());

        self.status_note = match (self.input_devices.is_empty(), self.output_devices.is_empty()) {
            (true, true) => "No audio input/output devices detected (file & DSP mode)".to_string(),
            (true, false) => "No microphone detected; output speaker ready".to_string(),
            (false, true) => "Microphone ready; no output speaker detected".to_string(),
            (false, false) => format!(
                "Devices ready ({} in / {} out)",
                self.input_devices.len(),
                self.output_devices.len()
            ),
        };
    }

    fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    fn is_playing(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| !p.is_finished() && !p.is_paused())
    }

    fn is_paused(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| !p.is_finished() && p.is_paused())
    }

    fn stop_playback(&mut self) {
        if let Some(mut player) = self.player.take() {
            player.stop();
        }
        self.live_peak_smoothed = 0.0;
    }

    fn stop_recording(&mut self, ctx: Option<&mut ServiceContext>) {
        if let Some(rec) = self.recorder.take() {
            let captured = rec.stop();
            self.live_peak_smoothed = 0.0;
            let frames = captured.frame_count();
            let dur = captured.duration_secs();
            let sr = captured.sample_rate;
            match self.studio.add_recorded_buffer(captured) {
                Ok(_) => {
                    self.status_note = format!("Recorded {dur:.2}s ({frames} frames @ {sr} Hz)");
                }
                Err(err) => {
                    self.status_note = err.clone();
                    if let Some(c) = ctx {
                        c.notify_warn(err);
                    }
                }
            }
        }
    }

    fn stop_all_audio(&mut self, ctx: Option<&mut ServiceContext>) {
        if self.recorder.is_some() {
            self.stop_recording(ctx);
        }
        self.stop_playback();
    }

    fn toggle_record(&mut self, ctx: &mut ServiceContext) {
        if self.is_recording() {
            self.stop_recording(Some(ctx));
            return;
        }
        self.stop_playback();
        match AudioRecorder::start(self.selected_input.as_deref()) {
            Ok(rec) => {
                self.status_note = format!(
                    "Recording from {} ({} Hz)...",
                    self.selected_input.as_deref().unwrap_or("Default Mic"),
                    rec.sample_rate()
                );
                self.recorder = Some(rec);
                self.live_peak_smoothed = 0.0;
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_warn(err);
            }
        }
    }

    fn start_or_toggle_play(&mut self, ctx: &mut ServiceContext) {
        if self.is_recording() {
            self.stop_recording(Some(ctx));
        }

        if let Some(player) = &self.player {
            if !player.is_finished() {
                if player.is_paused() {
                    player.resume();
                    self.status_note = "Playback resumed".to_string();
                } else {
                    player.pause();
                    self.live_peak_smoothed = 0.0;
                    self.status_note = "Playback paused".to_string();
                }
                return;
            }
        }

        self.stop_playback();
        let mix = self.studio.project.mixdown();
        if mix.frame_count() == 0 {
            let msg = "Nothing to play (add, record, or unmute a layer)".to_string();
            self.status_note = msg.clone();
            ctx.notify_info(msg);
            return;
        }

        let total_frames = mix.frame_count();
        let sr = mix.sample_rate.max(1);
        let total_secs = mix.duration_secs();
        let start_secs = if self.studio.cursor_secs >= total_secs - 0.01 {
            self.studio.cursor_secs = 0.0;
            0.0
        } else {
            self.studio.cursor_secs.max(0.0)
        };
        let start_frame = ((start_secs * sr as f32).round() as usize).min(total_frames.saturating_sub(1));

        let mut player = AudioPlayer::new();
        match player.play(
            mix,
            self.selected_output.as_deref(),
            start_frame,
            self.loop_playback,
        ) {
            Ok(()) => {
                self.playback_sample_rate = sr;
                self.playback_total_secs = total_secs;
                self.player = Some(player);
                self.live_peak_smoothed = 0.0;
                self.status_note = format!(
                    "Playing on {}",
                    self.selected_output
                        .as_deref()
                        .unwrap_or("Default Speaker")
                );
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_warn(err);
            }
        }
    }

    fn rewind_to_start(&mut self, ctx: &mut ServiceContext) {
        let was_playing = self.is_playing();
        self.studio.cursor_secs = 0.0;
        if was_playing {
            self.stop_playback();
            self.start_or_toggle_play(ctx);
        } else if let Some(mut p) = self.player.take() {
            p.stop();
        }
        self.status_note = "Rewound to 00:00.000".to_string();
    }

    fn apply_dsp(&mut self, effect: SoundEffect, ctx: &mut ServiceContext) {
        self.stop_all_audio(Some(ctx));
        match self.studio.apply_effect(effect) {
            Ok(label) => {
                self.status_note = format!("Applied: {label}");
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_warn(err);
            }
        }
    }

    fn update_window_title(&self, ctx: &mut ServiceContext) {
        let name = self
            .studio
            .current_file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string());
        let star = if self.studio.dirty { "*" } else { "" };
        ctx.push_command(ModuleCommand::SetTitle(format!(
            "OctoKing Sound Studio - {name}{star}"
        )));
    }

    fn action_new_project(&mut self, ctx: &mut ServiceContext) {
        self.stop_all_audio(Some(ctx));
        self.studio.new_project();
        self.zoom = 1.0;
        self.scroll_frac = 0.0;
        self.status_note = "New project".to_string();
        self.update_window_title(ctx);
    }

    fn action_open_audio(&mut self, ctx: &mut ServiceContext) {
        let Some(path) = ctx.open_file(
            "Open Audio File",
            &[("Audio Files", AUDIO_FILTER_EXTS), ("All Files", &["*"])],
        ) else {
            return;
        };
        if let Err(err) = self.on_open_file(&path, ctx) {
            self.status_note = err.clone();
            ctx.notify_error(err);
        }
    }

    fn action_import_layer(&mut self, ctx: &mut ServiceContext) {
        let Some(path) = ctx.open_file(
            "Import Audio Layer",
            &[("Audio Files", AUDIO_FILTER_EXTS), ("All Files", &["*"])],
        ) else {
            return;
        };
        self.stop_all_audio(Some(ctx));
        match self.studio.import_layer_file(&path) {
            Ok(_) => {
                ctx.settings.add_recent_file(path.clone());
                self.status_note = format!("Imported layer: {}", path.display());
                self.update_window_title(ctx);
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_error(err);
            }
        }
    }

    fn action_export_wav(&mut self, float_32: bool, ctx: &mut ServiceContext) {
        let default_name = self
            .studio
            .current_file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| format!("{}.wav", s.to_string_lossy()))
            .unwrap_or_else(|| "octoking_mixdown.wav".to_string());
        let title = if float_32 {
            "Export Mixdown WAV (32-bit Float)"
        } else {
            "Export Mixdown WAV (16-bit PCM)"
        };
        let Some(path) = ctx.save_file(title, &default_name, &[("WAV Audio", &["wav"])]) else {
            return;
        };
        let res = if float_32 {
            self.studio.export_wav_f32(&path)
        } else {
            self.studio.export_wav_i16(&path)
        };
        match res {
            Ok(()) => {
                ctx.settings.add_recent_file(path.clone());
                self.status_note = format!("Exported WAV: {}", path.display());
                ctx.notify_info(format!("Exported {}", path.display()));
                self.update_window_title(ctx);
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_error(err);
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &mut ServiceContext) {
        let dropped = ctx.egui_ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        for file in dropped {
            let Some(path) = file.path else {
                continue;
            };
            let is_supported = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| AUDIO_FILTER_EXTS.iter().any(|k| k.eq_ignore_ascii_case(ext)));
            if !is_supported {
                continue;
            }
            self.stop_all_audio(Some(ctx));
            if self.studio.project.layers.is_empty() {
                if let Err(err) = self.on_open_file(&path, ctx) {
                    self.status_note = err.clone();
                    ctx.notify_error(err);
                }
            } else {
                match self.studio.import_layer_file(&path) {
                    Ok(_) => {
                        self.status_note = format!("Dropped layer: {}", path.display());
                        self.update_window_title(ctx);
                    }
                    Err(err) => {
                        self.status_note = err.clone();
                        ctx.notify_error(err);
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ui: &egui::Ui, ctx: &mut ServiceContext) {
        if ui.ctx().wants_keyboard_input() {
            return;
        }
        let (undo_pressed, redo_pressed, space_pressed) = ui.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let undo = ctrl && !i.modifiers.shift && i.key_pressed(Key::Z);
            let redo = (ctrl && i.key_pressed(Key::Y))
                || (ctrl && i.modifiers.shift && i.key_pressed(Key::Z));
            let space = i.modifiers == Modifiers::NONE && i.key_pressed(Key::Space);
            (undo, redo, space)
        });

        if undo_pressed && self.studio.undo() {
            self.status_note = "Undo".to_string();
        } else if redo_pressed && self.studio.redo() {
            self.status_note = "Redo".to_string();
        } else if space_pressed {
            self.start_or_toggle_play(ctx);
        }
    }

    fn poll_audio_engines(&mut self, ctx: &mut ServiceContext) {
        if let Some(rec) = &self.recorder {
            let peak = rec.live_peak();
            self.live_peak_smoothed = peak.max(self.live_peak_smoothed * 0.80);
            ctx.egui_ctx
                .request_repaint_after(Duration::from_millis(33));
            return;
        }

        let mut finished_now = false;
        let mut active_playing = false;
        if let Some(player) = &self.player {
            if player.is_finished() {
                finished_now = true;
            } else if !player.is_paused() {
                let pos_secs =
                    player.position_frame() as f32 / self.playback_sample_rate.max(1) as f32;
                self.studio.cursor_secs = pos_secs.min(self.playback_total_secs.max(0.0));
                let peak = player.live_peak();
                self.live_peak_smoothed = peak.max(self.live_peak_smoothed * 0.80);
                active_playing = true;
            }
        }

        if finished_now {
            self.studio.cursor_secs = self.playback_total_secs.max(0.0);
            self.stop_playback();
            self.status_note = "Playback finished".to_string();
        } else if active_playing {
            ctx.egui_ctx
                .request_repaint_after(Duration::from_millis(33));
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Project").clicked() {
                    ui.close_menu();
                    self.action_new_project(ctx);
                }
                if ui.button("Open Audio...").clicked() {
                    ui.close_menu();
                    self.action_open_audio(ctx);
                }
                if ui.button("Import Layer...").clicked() {
                    ui.close_menu();
                    self.action_import_layer(ctx);
                }
                ui.separator();
                if ui.button("Export Mixdown WAV (16-bit PCM)...").clicked() {
                    ui.close_menu();
                    self.action_export_wav(false, ctx);
                }
                if ui.button("Export Mixdown WAV (32-bit Float)...").clicked() {
                    ui.close_menu();
                    self.action_export_wav(true, ctx);
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(self.studio.can_undo(), egui::Button::new("Undo (Ctrl+Z)"))
                    .clicked()
                {
                    ui.close_menu();
                    if self.studio.undo() {
                        self.status_note = "Undo".to_string();
                    }
                }
                if ui
                    .add_enabled(self.studio.can_redo(), egui::Button::new("Redo (Ctrl+Y)"))
                    .clicked()
                {
                    ui.close_menu();
                    if self.studio.redo() {
                        self.status_note = "Redo".to_string();
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.studio.selection.is_some(),
                        egui::Button::new("Clear Selection"),
                    )
                    .clicked()
                {
                    ui.close_menu();
                    self.studio.clear_selection();
                }
                if ui.button("Trim to Selection").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::TrimToSelection, ctx);
                }
                if ui.button("Delete Selection").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::DeleteSelection, ctx);
                }
                if ui.button("Silence Selection").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::Silence, ctx);
                }
            });

            ui.menu_button("Effects", |ui| {
                if ui.button("Speed Up (1.25x)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::ChangeSpeed(1.25), ctx);
                }
                if ui.button("Speed Up (1.5x)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::ChangeSpeed(1.5), ctx);
                }
                if ui.button("Speed Up (2.0x)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::ChangeSpeed(2.0), ctx);
                }
                if ui.button("Slow Down (0.75x)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::ChangeSpeed(0.75), ctx);
                }
                if ui.button("Slow Down (0.5x)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::ChangeSpeed(0.5), ctx);
                }
                if ui.button("Custom Speed...").clicked() {
                    ui.close_menu();
                    self.custom_speed_modal.open = true;
                    self.custom_speed_modal.just_opened = true;
                }
                ui.separator();
                if ui.button("Reverse").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::Reverse, ctx);
                }
                if ui.button("Echo (Classic '98)").clicked() {
                    ui.close_menu();
                    self.apply_dsp(
                        SoundEffect::Echo {
                            delay_ms: 250.0,
                            decay: 0.45,
                            mix: 0.50,
                        },
                        ctx,
                    );
                }
                if ui.button("Echo Settings...").clicked() {
                    ui.close_menu();
                    self.echo_modal.open = true;
                    self.echo_modal.just_opened = true;
                }
                ui.separator();
                if ui.button("Fade In").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::FadeIn, ctx);
                }
                if ui.button("Fade Out").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::FadeOut, ctx);
                }
                if ui.button("Normalize").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::Normalize(0.95), ctx);
                }
                if ui.button("Amplify +3dB").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::AmplifyDb(3.0), ctx);
                }
                if ui.button("Amplify -3dB").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::AmplifyDb(-3.0), ctx);
                }
                if ui.button("Warm Radio Filter").clicked() {
                    ui.close_menu();
                    self.apply_dsp(SoundEffect::RadioFilter, ctx);
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits & About OctoKing").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_transport_panel(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        bevel_frame_raised(ui, |ui| {
            let (cur_secs, total_secs, sample_rate, status) = if let Some(rec) = &self.recorder {
                let elapsed = rec.elapsed_secs();
                (
                    elapsed,
                    self.studio.project.duration_secs().max(elapsed),
                    rec.sample_rate(),
                    PlaybackStatus::Recording,
                )
            } else if self.is_playing() {
                (
                    self.studio.cursor_secs,
                    self.studio.project.duration_secs(),
                    self.studio.project.sample_rate,
                    PlaybackStatus::Playing,
                )
            } else if self.is_paused() {
                (
                    self.studio.cursor_secs,
                    self.studio.project.duration_secs(),
                    self.studio.project.sample_rate,
                    PlaybackStatus::Paused,
                )
            } else {
                (
                    self.studio.cursor_secs,
                    self.studio.project.duration_secs(),
                    self.studio.project.sample_rate,
                    PlaybackStatus::Stopped,
                )
            };

            draw_led_and_vu(
                ui,
                cur_secs,
                total_secs,
                sample_rate,
                self.studio.project.layers.len(),
                status,
                self.live_peak_smoothed,
                &palette,
            );

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let rec_label = if self.is_recording() {
                    "● Stop Rec"
                } else {
                    "● Record"
                };
                if classic_toggle_button(ui, rec_label, self.is_recording()).clicked() {
                    self.toggle_record(ctx);
                }

                let play_label = if self.is_playing() {
                    "|| Pause"
                } else if self.is_paused() {
                    "> Resume"
                } else {
                    "> Play"
                };
                if classic_toggle_button(ui, play_label, self.is_playing()).clicked() {
                    self.start_or_toggle_play(ctx);
                }

                if classic_button(ui, "[] Stop").clicked() {
                    self.stop_all_audio(Some(ctx));
                    self.status_note = "Stopped".to_string();
                }

                if classic_toggle_button(ui, "Loop", self.loop_playback).clicked() {
                    self.loop_playback = !self.loop_playback;
                    if let Some(player) = &self.player {
                        player.set_loop(self.loop_playback);
                    }
                }

                if classic_button(ui, "|< Rewind").clicked() {
                    self.rewind_to_start(ctx);
                }

                classic_vertical_separator(ui);

                ui.label("Mic:");
                let in_label = self
                    .selected_input
                    .as_deref()
                    .unwrap_or("(No input mic)");
                egui::ComboBox::from_id_salt("sound_input_device")
                    .selected_text(in_label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        if self.input_devices.is_empty() {
                            ui.label("No input devices available");
                        } else {
                            for dev in &self.input_devices {
                                let label = if dev.is_default {
                                    format!("{} (Default)", dev.name)
                                } else {
                                    dev.name.clone()
                                };
                                let selected = self.selected_input.as_deref() == Some(dev.name.as_str());
                                if ui.selectable_label(selected, label).clicked() {
                                    self.selected_input = Some(dev.name.clone());
                                }
                            }
                        }
                    });

                ui.label("Spk:");
                let out_label = self
                    .selected_output
                    .as_deref()
                    .unwrap_or("(No output speaker)");
                egui::ComboBox::from_id_salt("sound_output_device")
                    .selected_text(out_label)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        if self.output_devices.is_empty() {
                            ui.label("No output devices available");
                        } else {
                            for dev in &self.output_devices {
                                let label = if dev.is_default {
                                    format!("{} (Default)", dev.name)
                                } else {
                                    dev.name.clone()
                                };
                                let selected =
                                    self.selected_output.as_deref() == Some(dev.name.as_str());
                                if ui.selectable_label(selected, label).clicked() {
                                    self.selected_output = Some(dev.name.clone());
                                }
                            }
                        }
                    });

                if classic_button(ui, "Refresh Devices").clicked() {
                    self.refresh_devices();
                }
            });
        });
    }

    fn render_toolbars(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        // Layer & Project Toolbar
        classic_toolbar_strip(ui, |ui| {
            if classic_button(ui, "+ New Layer").clicked() {
                self.studio.add_empty_layer();
                self.status_note = "Added empty layer".to_string();
            }
            if classic_button(ui, "+ Import Audio Layer").clicked() {
                self.action_import_layer(ctx);
            }
            if classic_button(ui, "Duplicate").clicked() {
                match self.studio.duplicate_active_layer() {
                    Ok(_) => self.status_note = "Duplicated active layer".to_string(),
                    Err(e) => {
                        self.status_note = e.clone();
                        ctx.notify_warn(e);
                    }
                }
            }
            if classic_button(ui, "Mix Down Layers").clicked() {
                self.stop_all_audio(Some(ctx));
                match self.studio.mixdown_layers() {
                    Ok(_) => self.status_note = "Mixed down layers to stereo".to_string(),
                    Err(e) => {
                        self.status_note = e.clone();
                        ctx.notify_warn(e);
                    }
                }
            }

            classic_vertical_separator(ui);

            if ui
                .add_enabled_ui(self.studio.can_undo(), |ui| classic_button(ui, "Undo (Ctrl+Z)"))
                .inner
                .clicked()
                && self.studio.undo()
            {
                self.status_note = "Undo".to_string();
            }
            if ui
                .add_enabled_ui(self.studio.can_redo(), |ui| classic_button(ui, "Redo (Ctrl+Y)"))
                .inner
                .clicked()
                && self.studio.redo()
            {
                self.status_note = "Redo".to_string();
            }

            classic_vertical_separator(ui);

            if ui
                .add_enabled_ui(self.studio.selection.is_some(), |ui| {
                    classic_button(ui, "Clear Sel")
                })
                .inner
                .clicked()
            {
                self.studio.clear_selection();
            }

            ui.label("Zoom:");
            ui.add(
                egui::Slider::new(&mut self.zoom, 1.0..=16.0)
                    .fixed_decimals(1)
                    .suffix("x"),
            );
            if self.zoom <= 1.01 {
                self.scroll_frac = 0.0;
            }
        });

        // DSP Effects Toolbar (Row 1: Speed, Reverse & Echo)
        classic_toolbar_strip(ui, |ui| {
            ui.label("Speed:");
            for factor in [0.5_f32, 0.75, 1.25, 1.5, 2.0] {
                if classic_button(ui, &format!("{factor}x")).clicked() {
                    self.apply_dsp(SoundEffect::ChangeSpeed(factor), ctx);
                }
            }
            if classic_button(ui, "Custom Speed...").clicked() {
                self.custom_speed_modal.open = true;
                self.custom_speed_modal.just_opened = true;
            }

            classic_vertical_separator(ui);

            if classic_button(ui, "Reverse").clicked() {
                self.apply_dsp(SoundEffect::Reverse, ctx);
            }
            if classic_button(ui, "Echo").clicked() {
                self.apply_dsp(
                    SoundEffect::Echo {
                        delay_ms: 250.0,
                        decay: 0.45,
                        mix: 0.50,
                    },
                    ctx,
                );
            }
            if classic_button(ui, "Echo Settings...").clicked() {
                self.echo_modal.open = true;
                self.echo_modal.just_opened = true;
            }
        });

        // DSP Effects Toolbar (Row 2: Dynamics, Filter & Selection Edits)
        classic_toolbar_strip(ui, |ui| {
            ui.label("Tone:");
            if classic_button(ui, "Fade In").clicked() {
                self.apply_dsp(SoundEffect::FadeIn, ctx);
            }
            if classic_button(ui, "Fade Out").clicked() {
                self.apply_dsp(SoundEffect::FadeOut, ctx);
            }
            if classic_button(ui, "Normalize").clicked() {
                self.apply_dsp(SoundEffect::Normalize(0.95), ctx);
            }
            if classic_button(ui, "+3dB").clicked() {
                self.apply_dsp(SoundEffect::AmplifyDb(3.0), ctx);
            }
            if classic_button(ui, "-3dB").clicked() {
                self.apply_dsp(SoundEffect::AmplifyDb(-3.0), ctx);
            }
            if classic_button(ui, "Warm Radio").clicked() {
                self.apply_dsp(SoundEffect::RadioFilter, ctx);
            }

            classic_vertical_separator(ui);

            if classic_button(ui, "Trim").clicked() {
                self.apply_dsp(SoundEffect::TrimToSelection, ctx);
            }
            if classic_button(ui, "Delete Sel").clicked() {
                self.apply_dsp(SoundEffect::DeleteSelection, ctx);
            }
            if classic_button(ui, "Silence").clicked() {
                self.apply_dsp(SoundEffect::Silence, ctx);
            }
        });
    }

    fn render_tracks(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        let rec_elapsed = self.recorder.as_ref().map(|r| r.elapsed_secs()).unwrap_or(0.0);
        let timeline_secs = self
            .studio
            .project
            .duration_secs()
            .max(rec_elapsed)
            .max(1.0);
        let view = TimelineView {
            timeline_secs,
            zoom: self.zoom,
            scroll_frac: self.scroll_frac,
        };

        const CONTROLS_W: f32 = 250.0;

        // Time ruler header aligned over the waveform column
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(CONTROLS_W, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.strong(format!("Tracks ({})", self.studio.project.layers.len()));
                    if self.zoom > 1.01 {
                        ui.add(
                            egui::Slider::new(&mut self.scroll_frac, 0.0..=1.0)
                                .show_value(false)
                                .text("Pan"),
                        );
                    }
                },
            );
            if let Some(seek_secs) = draw_time_ruler(
                ui,
                view,
                self.studio.cursor_secs,
                self.studio.selection,
                &palette,
            ) {
                self.studio.cursor_secs = seek_secs;
                if self.is_playing() {
                    self.stop_playback();
                    self.start_or_toggle_play(ctx);
                }
            }
        });

        let scroll_h = (ui.available_height() - 40.0).max(80.0);
        bevel_frame_sunken(ui, |ui| {
            ScrollArea::vertical()
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.studio.project.layers.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.heading("OctoKing Sound Studio");
                            ui.add_space(6.0);
                            ui.label("Click Record, + New Layer, + Import Audio Layer, or drop an audio file here.");
                        });
                        return;
                    }

                    let layer_ids: Vec<u64> =
                        self.studio.project.layers.iter().map(|l| l.id).collect();
                    let layer_count = layer_ids.len();

                    let mut pending_select: Option<u64> = None;
                    let mut pending_move_up: Option<u64> = None;
                    let mut pending_move_down: Option<u64> = None;
                    let mut pending_delete: Option<u64> = None;
                    let mut pending_waveform_action: Option<(u64, WaveformAction)> = None;

                    for (idx, layer_id) in layer_ids.iter().copied().enumerate() {
                        let is_active = self.studio.active_layer_id == Some(layer_id);

                        // Extract current layer params before borrowing `self.studio` for peaks/undo.
                        let (
                            mut name_buf,
                            mut muted,
                            mut solo,
                            mut vol_pct,
                            mut pan_val,
                            mut offset_val,
                            dur_secs,
                        ) = {
                            let l = &self.studio.project.layers[idx];
                            (
                                l.name.clone(),
                                l.muted,
                                l.solo,
                                l.volume * 100.0,
                                l.pan,
                                l.offset_secs,
                                l.buffer.duration_secs(),
                            )
                        };

                        let row_bg = if is_active {
                            palette.panel_bg_alt
                        } else {
                            palette.panel_bg
                        };

                        let frame_resp = egui::Frame::new()
                            .fill(row_bg)
                            .inner_margin(egui::Margin::same(4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Left controls column
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(CONTROLS_W, 86.0),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                let sel_tag = if is_active { ">" } else { " " };
                                                if classic_toggle_button(ui, sel_tag, is_active)
                                                    .clicked()
                                                {
                                                    pending_select = Some(layer_id);
                                                }

                                                let name_resp = ui.add_sized(
                                                    Vec2::new(112.0, 20.0),
                                                    TextEdit::singleline(&mut name_buf),
                                                );
                                                if name_resp.gained_focus() {
                                                    pending_select = Some(layer_id);
                                                    self.studio.push_undo();
                                                }
                                                if name_resp.changed() {
                                                    self.studio.project.layers[idx].name =
                                                        name_buf.clone();
                                                    self.studio.dirty = true;
                                                }

                                                if classic_toggle_button(ui, "M", muted).clicked() {
                                                    self.studio.push_undo();
                                                    muted = !muted;
                                                    self.studio.project.layers[idx].muted = muted;
                                                    self.studio.dirty = true;
                                                }
                                                if classic_toggle_button(ui, "S", solo).clicked() {
                                                    self.studio.push_undo();
                                                    solo = !solo;
                                                    self.studio.project.layers[idx].solo = solo;
                                                    self.studio.dirty = true;
                                                }
                                            });

                                            ui.horizontal(|ui| {
                                                ui.label("Vol:");
                                                let vol_resp = ui.add_sized(
                                                    Vec2::new(115.0, 18.0),
                                                    egui::Slider::new(&mut vol_pct, 0.0..=200.0)
                                                        .fixed_decimals(0)
                                                        .suffix("%"),
                                                );
                                                if vol_resp.drag_started()
                                                    || (vol_resp.changed()
                                                        && !ui.input(|i| i.pointer.any_down()))
                                                {
                                                    self.studio.push_undo();
                                                }
                                                if vol_resp.changed() {
                                                    self.studio.project.layers[idx].volume =
                                                        (vol_pct / 100.0).clamp(0.0, 2.0);
                                                    self.studio.dirty = true;
                                                }

                                                ui.label("Off:");
                                                let off_resp = ui.add(
                                                    egui::DragValue::new(&mut offset_val)
                                                        .speed(0.05)
                                                        .range(0.0..=3600.0)
                                                        .suffix("s"),
                                                );
                                                if off_resp.drag_started()
                                                    || (off_resp.changed()
                                                        && !ui.input(|i| i.pointer.any_down()))
                                                {
                                                    self.studio.push_undo();
                                                }
                                                if off_resp.changed() {
                                                    self.studio.project.layers[idx].offset_secs =
                                                        offset_val.max(0.0);
                                                    self.studio.dirty = true;
                                                }
                                            });

                                            ui.horizontal(|ui| {
                                                ui.label("Pan:");
                                                let pan_resp = ui.add_sized(
                                                    Vec2::new(105.0, 18.0),
                                                    egui::Slider::new(&mut pan_val, -1.0..=1.0)
                                                        .fixed_decimals(2),
                                                );
                                                if pan_resp.drag_started()
                                                    || (pan_resp.changed()
                                                        && !ui.input(|i| i.pointer.any_down()))
                                                {
                                                    self.studio.push_undo();
                                                }
                                                if pan_resp.changed() {
                                                    self.studio.project.layers[idx].pan =
                                                        pan_val.clamp(-1.0, 1.0);
                                                    self.studio.dirty = true;
                                                }

                                                if ui
                                                    .add_enabled_ui(idx > 0, |ui| {
                                                        classic_button(ui, "Up")
                                                    })
                                                    .inner
                                                    .clicked()
                                                {
                                                    pending_move_up = Some(layer_id);
                                                }
                                                if ui
                                                    .add_enabled_ui(idx + 1 < layer_count, |ui| {
                                                        classic_button(ui, "Dn")
                                                    })
                                                    .inner
                                                    .clicked()
                                                {
                                                    pending_move_down = Some(layer_id);
                                                }
                                                if classic_button(ui, "Del").clicked() {
                                                    pending_delete = Some(layer_id);
                                                }
                                            });
                                        },
                                    );

                                    // Right waveform canvas
                                    let cursor_secs = self.studio.cursor_secs;
                                    let selection = self.studio.selection;
                                    let peaks = self.studio.layer_peaks(layer_id);
                                    if let Some(action) = draw_layer_waveform(
                                        ui,
                                        peaks,
                                        offset_val,
                                        dur_secs,
                                        view,
                                        cursor_secs,
                                        selection,
                                        is_active,
                                        muted,
                                        &mut self.drag_anchor,
                                        &palette,
                                    ) {
                                        pending_waveform_action = Some((layer_id, action));
                                    }
                                });
                            });

                        draw_bevel_rect(
                            ui.painter(),
                            frame_resp.response.rect,
                            !is_active,
                            &palette,
                        );
                        if frame_resp.response.clicked() {
                            pending_select = Some(layer_id);
                        }
                        ui.add_space(3.0);
                    }

                    if let Some(id) = pending_select {
                        self.studio.active_layer_id = Some(id);
                    }
                    if let Some(id) = pending_move_up {
                        self.studio.move_layer_up(id);
                    }
                    if let Some(id) = pending_move_down {
                        self.studio.move_layer_down(id);
                    }
                    if let Some(id) = pending_delete {
                        self.studio.delete_layer(id);
                        self.status_note = "Deleted layer".to_string();
                    }
                    if let Some((layer_id, action)) = pending_waveform_action {
                        self.studio.active_layer_id = Some(layer_id);
                        match action {
                            WaveformAction::Seek(t) => {
                                self.studio.cursor_secs = t;
                                if self.is_playing() {
                                    self.stop_playback();
                                    self.start_or_toggle_play(ctx);
                                }
                            }
                            WaveformAction::Select(a, b) => {
                                self.studio.set_selection(a, b);
                                self.studio.cursor_secs = a.min(b);
                            }
                        }
                    }
                });
        });
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        let layer_info = if let Some(layer) = self.studio.active_layer() {
            format!(
                "Layer: {} | {} | {}ch",
                layer.name,
                format_time_ms(layer.buffer.duration_secs()),
                layer.buffer.channels
            )
        } else {
            "Layer: None".to_string()
        };

        let sel_info = match self.studio.selection {
            Some((s, e)) => format!("Sel: {:.3}s - {:.3}s", s, e),
            None => "Sel: None".to_string(),
        };

        let sr_info = format!("{} Hz", self.studio.project.sample_rate);
        let dirty_info = if self.studio.dirty {
            "Modified"
        } else {
            "Saved"
        };

        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &layer_info, 190.0);
            classic_status_pane(ui, &sel_info, 140.0);
            classic_status_pane(ui, &sr_info, 74.0);
            classic_status_pane(ui, &self.status_note, 220.0);
            classic_status_pane(ui, dirty_info, 64.0);
        });
    }

    fn render_modals(&mut self, ctx: &mut ServiceContext) {
        let base_id = Id::new("octoking_sound_module");
        match render_custom_speed_modal(&ctx.egui_ctx, &mut self.custom_speed_modal, base_id) {
            ModalOutcome::Apply(factor) => {
                self.apply_dsp(SoundEffect::ChangeSpeed(factor), ctx);
            }
            ModalOutcome::Cancel | ModalOutcome::None => {}
        }

        match render_echo_settings_modal(&ctx.egui_ctx, &mut self.echo_modal, base_id) {
            ModalOutcome::Apply((delay_ms, decay, mix)) => {
                self.apply_dsp(
                    SoundEffect::Echo {
                        delay_ms,
                        decay,
                        mix,
                    },
                    ctx,
                );
            }
            ModalOutcome::Cancel | ModalOutcome::None => {}
        }
    }
}

fn pick_preferred_device(devices: &[DeviceInfo], current: Option<&str>) -> Option<String> {
    if let Some(cur) = current {
        if devices.iter().any(|d| d.name == cur) {
            return Some(cur.to_string());
        }
    }
    devices
        .iter()
        .find(|d| d.is_default)
        .or_else(|| devices.first())
        .map(|d| d.name.clone())
}

impl OctoModule for SoundModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "sound",
            name: "OctoKing Sound Studio",
            description: "Retro waveform recorder, audio editor, DSP effects, and multi-layer mixer.",
            category: ModuleCategory::AudioVideo,
            icon: IconId::Sound,
            default_size: [880.0, 600.0],
            supported_extensions: AUDIO_FILTER_EXTS,
        }
    }

    fn on_init(&mut self, _ctx: &mut ServiceContext) {
        self.devices_initialized = true;
        self.refresh_devices();
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.stop_all_audio(Some(ctx));
        let name = self.studio.open_audio_file(path)?;
        ctx.settings.add_recent_file(path.to_path_buf());
        self.zoom = 1.0;
        self.scroll_frac = 0.0;
        self.status_note = format!("Opened {name}");
        self.update_window_title(ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        if !self.devices_initialized {
            self.devices_initialized = true;
            self.refresh_devices();
        }

        self.handle_dropped_files(ctx);
        self.poll_audio_engines(ctx);
        self.handle_shortcuts(ui, ctx);

        let palette = active_palette(ui.ctx());
        let bg_rect = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(bg_rect, CornerRadius::ZERO, palette.panel_bg);

        self.render_menu_bar(ui, ctx);
        self.render_transport_panel(ui, ctx);
        self.render_toolbars(ui, ctx);
        self.render_tracks(ui, ctx);
        self.render_status_bar(ui);
        self.render_modals(ctx);
    }

    fn on_shutdown(&mut self) {
        self.stop_all_audio(None);
    }

    fn has_unsaved_changes(&self) -> bool {
        self.studio.dirty
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use octoking_audio::{load_audio_file, AudioBuffer, AudioLayer};
    use octoking_core::{OctoModule, ServiceContext, SettingsStore};

    use crate::studio::{SoundEffect, SoundStudio};
    use crate::SoundModule;

    fn sine_buffer(freq_hz: f32, sample_rate: u32, channels: u16, frames: usize) -> AudioBuffer {
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for f in 0..frames {
            let v = (2.0 * PI * freq_hz * (f as f32 / sample_rate as f32)).sin() * 0.5;
            for _ in 0..channels {
                samples.push(v);
            }
        }
        AudioBuffer {
            samples,
            channels,
            sample_rate,
        }
    }

    fn temp_wav_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "octoking_sound_mod_test_{tag}_{nanos}_{}.wav",
            std::process::id()
        ))
    }

    #[test]
    fn project_undo_and_redo() {
        let mut studio = SoundStudio::new();
        assert!(!studio.can_undo());
        assert!(!studio.can_redo());

        let id1 = studio
            .add_recorded_buffer(sine_buffer(440.0, 1000, 1, 100))
            .expect("recording layer added");
        assert_eq!(studio.project.layers.len(), 1);
        assert_eq!(studio.active_layer_id, Some(id1));
        assert!(studio.can_undo());

        studio.apply_effect(SoundEffect::Reverse).expect("reverse succeeds");
        let after_rev = studio.project.layers[0].buffer.samples.clone();

        assert!(studio.undo());
        assert_ne!(studio.project.layers[0].buffer.samples, after_rev);
        assert!(studio.can_redo());

        assert!(studio.redo());
        assert_eq!(studio.project.layers[0].buffer.samples, after_rev);

        assert!(studio.undo());
        assert!(studio.undo());
        assert_eq!(studio.project.layers.len(), 0);
    }

    #[test]
    fn multi_layer_mute_solo_and_mixdown() {
        let mut studio = SoundStudio::new();
        studio.project.sample_rate = 100;

        let id1 = studio.alloc_layer_id();
        studio.project.layers.push(AudioLayer {
            id: id1,
            name: "Track 1".to_string(),
            buffer: AudioBuffer {
                samples: vec![0.4, 0.4],
                channels: 1,
                sample_rate: 100,
            },
            offset_secs: 0.0,
            volume: 1.0,
            pan: -1.0,
            muted: false,
            solo: false,
        });

        let id2 = studio.alloc_layer_id();
        studio.project.layers.push(AudioLayer {
            id: id2,
            name: "Track 2".to_string(),
            buffer: AudioBuffer {
                samples: vec![0.6, 0.6],
                channels: 1,
                sample_rate: 100,
            },
            offset_secs: 0.02,
            volume: 0.5,
            pan: 1.0,
            muted: false,
            solo: false,
        });

        // Mute Track 1 -> only Track 2 audible
        studio.project.layers[0].muted = true;
        let muted_mix = studio.project.mixdown();
        assert_eq!(muted_mix.frame_count(), 4);
        assert!((muted_mix.samples[0] - 0.0).abs() < 1e-6);
        assert!((muted_mix.samples[5] - 0.3).abs() < 1e-6);

        // Unmute Track 1 and Solo Track 1 -> only Track 1 audible
        studio.project.layers[0].muted = false;
        studio.project.layers[0].solo = true;
        let solo_mix = studio.project.mixdown();
        assert!((solo_mix.samples[0] - 0.4).abs() < 1e-6);
        assert!((solo_mix.samples[5] - 0.0).abs() < 1e-6);

        // Mix down layers collapses stack into single stereo Mixdown layer and is undoable
        studio.project.layers[0].solo = false;
        let mixed_id = studio.mixdown_layers().expect("mixdown succeeds");
        assert_eq!(studio.project.layers.len(), 1);
        assert_eq!(studio.project.layers[0].id, mixed_id);
        assert_eq!(studio.project.layers[0].name, "Mixdown");
        assert_eq!(studio.project.layers[0].buffer.channels, 2);

        assert!(studio.undo());
        assert_eq!(studio.project.layers.len(), 2);
    }

    #[test]
    fn speed_reverse_and_echo_effects_on_layer() {
        let mut studio = SoundStudio::new();
        let buf = AudioBuffer {
            samples: vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
            channels: 1,
            sample_rate: 1000,
        };
        studio.add_recorded_buffer(buf).expect("add layer");

        // Speed Up 2.0x -> halves frame count
        studio
            .apply_effect(SoundEffect::ChangeSpeed(2.0))
            .expect("speed up");
        assert_eq!(studio.project.layers[0].buffer.frame_count(), 4);

        // Undo back to 8 frames, then Slow Down 0.5x -> doubles frame count
        assert!(studio.undo());
        assert_eq!(studio.project.layers[0].buffer.frame_count(), 8);
        studio
            .apply_effect(SoundEffect::ChangeSpeed(0.5))
            .expect("slow down");
        assert_eq!(studio.project.layers[0].buffer.frame_count(), 16);

        // Undo back to 8 frames, then Reverse
        assert!(studio.undo());
        studio.apply_effect(SoundEffect::Reverse).expect("reverse");
        assert_eq!(
            studio.project.layers[0].buffer.samples,
            vec![0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1]
        );

        // Echo on impulse layer
        let mut studio_echo = SoundStudio::new();
        let mut impulse = AudioBuffer::new_silent(1, 1000, 300);
        impulse.samples[0] = 1.0;
        studio_echo.add_recorded_buffer(impulse).expect("add impulse");
        studio_echo
            .apply_effect(SoundEffect::Echo {
                delay_ms: 100.0,
                decay: 0.5,
                mix: 0.5,
            })
            .expect("echo");
        let out = &studio_echo.project.layers[0].buffer.samples;
        assert!((out[0] - 1.0).abs() < 1e-6);
        assert!((out[100] - 0.25).abs() < 1e-6);
        assert!((out[200] - 0.125).abs() < 1e-6);
    }

    #[test]
    fn selection_trim_delete_silence_and_partial_reverse() {
        let mut studio = SoundStudio::new();
        let buf = AudioBuffer {
            samples: vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
            channels: 1,
            sample_rate: 10, // 0.1s per frame
        };
        studio.add_recorded_buffer(buf).expect("add buffer");

        // Select frames [2..6) -> 0.2s .. 0.6s
        studio.set_selection(0.2, 0.6);

        // Partial reverse only reverses [2..6)
        studio
            .apply_effect(SoundEffect::Reverse)
            .expect("partial reverse");
        assert_eq!(
            studio.project.layers[0].buffer.samples,
            vec![0.1, 0.2, 0.6, 0.5, 0.4, 0.3, 0.7, 0.8]
        );
        assert!(studio.undo());

        // Silence selection [2..4) -> 0.2s .. 0.4s
        studio.set_selection(0.2, 0.4);
        studio.apply_effect(SoundEffect::Silence).expect("silence");
        assert_eq!(
            studio.project.layers[0].buffer.samples,
            vec![0.1, 0.2, 0.0, 0.0, 0.5, 0.6, 0.7, 0.8]
        );
        assert!(studio.undo());

        // Delete selection [2..6)
        studio.set_selection(0.2, 0.6);
        studio
            .apply_effect(SoundEffect::DeleteSelection)
            .expect("delete selection");
        assert_eq!(
            studio.project.layers[0].buffer.samples,
            vec![0.1, 0.2, 0.7, 0.8]
        );
        assert!(studio.selection.is_none());
        assert!(studio.undo());

        // Trim to selection [2..5) -> 0.2s .. 0.5s
        studio.set_selection(0.2, 0.5);
        studio
            .apply_effect(SoundEffect::TrimToSelection)
            .expect("trim selection");
        assert_eq!(studio.project.layers[0].buffer.samples, vec![0.3, 0.4, 0.5]);
        assert!(studio.selection.is_none());
    }

    #[test]
    fn wav_export_and_load_round_trip() {
        let mut studio = SoundStudio::new();
        let tone = sine_buffer(440.0, 44_100, 2, 1024);
        studio
            .add_recorded_buffer(tone.clone())
            .expect("add tone layer");

        let path_i16 = temp_wav_path("i16");
        studio.export_wav_i16(&path_i16).expect("export i16 wav");
        assert!(!studio.dirty);

        let loaded_i16 = load_audio_file(&path_i16).expect("load i16 wav");
        assert_eq!(loaded_i16.channels, 2);
        assert_eq!(loaded_i16.sample_rate, 44_100);
        assert_eq!(loaded_i16.frame_count(), 1024);
        for (a, b) in tone.samples.iter().zip(loaded_i16.samples.iter()) {
            assert!((a - b).abs() < 1e-3);
        }
        let _ = std::fs::remove_file(&path_i16);

        let path_f32 = temp_wav_path("f32");
        studio.export_wav_f32(&path_f32).expect("export f32 wav");
        let mut reopened = SoundStudio::new();
        reopened
            .open_audio_file(&path_f32)
            .expect("open f32 wav into studio");
        assert_eq!(reopened.project.layers.len(), 1);
        assert!(!reopened.dirty);
        for (a, b) in tone
            .samples
            .iter()
            .zip(reopened.project.layers[0].buffer.samples.iter())
        {
            assert!((a - b).abs() < 1e-6);
        }
        let _ = std::fs::remove_file(&path_f32);
    }

    #[test]
    fn module_lifecycle_init_and_shutdown_do_not_panic() {
        let mut module = SoundModule::new();
        let mut ctx = ServiceContext::new(
            egui::Context::default(),
            SettingsStore::load_or_default(std::env::temp_dir().join("octoking_sound_test_cfg")),
        );
        module.on_init(&mut ctx);
        assert!(!module.has_unsaved_changes());
        assert_eq!(module.meta().id, "sound");
        module.on_shutdown();
    }
}
