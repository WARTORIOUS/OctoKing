use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, ColorImage, CornerRadius, FontId, Id, Key, Layout, Modifiers, Order,
    Pos2, Rect, RichText, ScrollArea, Sense, Slider, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2, ViewportCommand,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_media::{
    create_backend, is_playlist_extension, load_m3u_file, pick_shuffle_index, save_m3u_file,
    scan_media_folder, start_conversion, AspectRatio, BackendPreference, ConvertFormat, ConvertJob,
    ConvertProgress, EqPreset, EqSettings, MediaBackend, PlaybackSnapshot, PlaylistEntry,
    EQ_FREQS, LICENSE_REGISTER, THIRD_PARTY_NOTICE_SUMMARY,
};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_separator,
    classic_status_bar, classic_status_pane, classic_toggle_button, classic_toolbar_strip,
};
use serde::{Deserialize, Serialize};

mod file_assoc;
mod visualizers;
use visualizers::{VisPreset, VisRenderState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    fn short_label(self) -> &'static str {
        match self {
            Self::Off => "REP: OFF",
            Self::All => "REP: ALL",
            Self::One => "REP: ONE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum VisualizerMode {
    #[default]
    Spectrum,
    Oscilloscope,
    Off,
}

impl VisualizerMode {
    fn next(self) -> Self {
        match self {
            Self::Spectrum => Self::Oscilloscope,
            Self::Oscilloscope => Self::Off,
            Self::Off => Self::Spectrum,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryTab {
    Playlist,
    History,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PlayerPrefs {
    volume: Option<f32>,
    shuffle: Option<bool>,
    repeat: Option<RepeatMode>,
    show_eq: Option<bool>,
    show_playlist: Option<bool>,
    show_video: Option<bool>,
    eq: Option<EqSettings>,
    backend: Option<BackendPreference>,
    history: Option<Vec<PlaylistEntry>>,
    #[serde(default)]
    vis_preset: Option<VisPreset>,
    #[serde(default)]
    vis_auto_cycle: Option<bool>,
}

struct ConvertDialogState {
    open: bool,
    input_path: String,
    output_path: String,
    format: ConvertFormat,
    bitrate_kbps: u32,
    status: String,
    rx: Option<Receiver<ConvertProgress>>,
}

impl Default for ConvertDialogState {
    fn default() -> Self {
        Self {
            open: false,
            input_path: String::new(),
            output_path: String::new(),
            format: ConvertFormat::Wav,
            bitrate_kbps: 192,
            status: String::new(),
            rx: None,
        }
    }
}

/// Winamp-inspired audio & video player with lazy libVLC + built-in Rust fallback.
pub struct PlayerModule {
    initialized: bool,
    backend_pref: BackendPreference,
    backend: Option<Box<dyn MediaBackend>>,
    snapshot: PlaybackSnapshot,

    playlist: Vec<PlaylistEntry>,
    current_index: Option<usize>,
    playlist_filter: String,
    history: Vec<PlaylistEntry>,
    library_tab: LibraryTab,

    volume: f32,
    muted: bool,
    rate: f32,
    shuffle: bool,
    repeat: RepeatMode,
    eq: EqSettings,
    aspect: AspectRatio,

    show_eq: bool,
    show_playlist: bool,
    show_video: bool,
    fullscreen: bool,
    /// True while the video is shown full screen (no player chrome, just the picture).
    video_fullscreen: bool,
    fs_restore_window_fs: bool,
    fs_last_activity: f64,
    fs_ctx: Option<egui::Context>,
    remaining_time_mode: bool,
    vis_mode: VisualizerMode,
    vis_peaks: [f32; 16],
    vis_preset: VisPreset,
    vis_auto_cycle: bool,
    vis_state: VisRenderState,
    marquee_phase: f32,

    seek_dragging: bool,
    seek_preview_secs: f64,

    video_texture: Option<TextureHandle>,
    url_dialog_open: bool,
    url_input: String,
    licenses_dialog_open: bool,
    default_player_dialog_open: bool,
    default_player_registered: bool,
    default_player_status: String,
    convert: ConvertDialogState,
    status_note: String,
}

impl Default for PlayerModule {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerModule {
    pub fn new() -> Self {
        Self {
            initialized: false,
            backend_pref: BackendPreference::Auto,
            backend: None,
            snapshot: PlaybackSnapshot::default(),
            playlist: Vec::new(),
            current_index: None,
            playlist_filter: String::new(),
            history: Vec::new(),
            library_tab: LibraryTab::Playlist,
            volume: 0.9,
            muted: false,
            rate: 1.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            eq: EqSettings::default(),
            aspect: AspectRatio::Auto,
            show_eq: true,
            show_playlist: true,
            show_video: true,
            fullscreen: false,
            video_fullscreen: false,
            fs_restore_window_fs: false,
            fs_last_activity: 0.0,
            fs_ctx: None,
            remaining_time_mode: false,
            vis_mode: VisualizerMode::Spectrum,
            vis_peaks: [0.0; 16],
            vis_preset: VisPreset::default(),
            vis_auto_cycle: false,
            vis_state: VisRenderState::new(),
            marquee_phase: 0.0,
            seek_dragging: false,
            seek_preview_secs: 0.0,
            video_texture: None,
            url_dialog_open: false,
            url_input: "https://".to_string(),
            licenses_dialog_open: false,
            default_player_dialog_open: false,
            default_player_registered: false,
            default_player_status: String::new(),
            convert: ConvertDialogState::default(),
            status_note: "Ready — open an MP3, FLAC, WAV, or video file".to_string(),
        }
    }

    fn ensure_initialized(&mut self, ctx: &ServiceContext) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        if let Some(prefs) = ctx.settings.get_module_pref::<PlayerPrefs>("player") {
            if let Some(v) = prefs.volume {
                self.volume = v.clamp(0.0, 1.5);
            }
            if let Some(s) = prefs.shuffle {
                self.shuffle = s;
            }
            if let Some(r) = prefs.repeat {
                self.repeat = r;
            }
            if let Some(eq) = prefs.show_eq {
                self.show_eq = eq;
            }
            if let Some(pl) = prefs.show_playlist {
                self.show_playlist = pl;
            }
            if let Some(vid) = prefs.show_video {
                self.show_video = vid;
            }
            if let Some(eq_cfg) = prefs.eq {
                self.eq = eq_cfg;
            }
            if let Some(b) = prefs.backend {
                self.backend_pref = b;
            }
            if let Some(hist) = prefs.history {
                self.history = hist;
            }
            if let Some(vp) = prefs.vis_preset {
                self.vis_preset = vp;
            }
            if let Some(ac) = prefs.vis_auto_cycle {
                self.vis_auto_cycle = ac;
            }
        }
        self.ensure_backend();
    }

    fn ensure_backend(&mut self) {
        if self.backend.is_some() {
            return;
        }
        let mut backend = create_backend(self.backend_pref);
        backend.set_volume(self.volume);
        backend.set_muted(self.muted);
        let _ = backend.set_rate(self.rate);
        backend.set_aspect_ratio(self.aspect);
        backend.set_eq(&self.eq);
        self.status_note = format!("Engine: {}", backend.backend_name());
        self.backend = Some(backend);
    }

    fn switch_backend(&mut self, pref: BackendPreference, ctx: &mut ServiceContext) {
        if self.backend_pref == pref && self.backend.is_some() {
            return;
        }
        self.backend_pref = pref;
        if let Some(mut old) = self.backend.take() {
            old.shutdown();
        }
        self.video_texture = None;
        self.snapshot = PlaybackSnapshot::default();
        self.ensure_backend();
        self.save_prefs(ctx);
        if let Some(idx) = self.current_index {
            self.play_index(idx, ctx);
        }
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let prefs = PlayerPrefs {
            volume: Some(self.volume),
            shuffle: Some(self.shuffle),
            repeat: Some(self.repeat),
            show_eq: Some(self.show_eq),
            show_playlist: Some(self.show_playlist),
            show_video: Some(self.show_video),
            eq: Some(self.eq.clone()),
            backend: Some(self.backend_pref),
            history: Some(self.history.iter().take(40).cloned().collect()),
            vis_preset: Some(self.vis_preset),
            vis_auto_cycle: Some(self.vis_auto_cycle),
        };
        let _ = ctx.settings.set_module_pref("player", &prefs);
        let _ = ctx.settings.save();
    }

    fn push_history(&mut self, entry: PlaylistEntry, ctx: &mut ServiceContext) {
        self.history.retain(|e| e.target != entry.target);
        self.history.insert(0, entry.clone());
        self.history.truncate(40);
        if !entry.is_url {
            ctx.settings.add_recent_file(PathBuf::from(&entry.target));
        }
        self.save_prefs(ctx);
    }

    fn stop_playback(&mut self) {
        if let Some(b) = self.backend.as_mut() {
            b.stop();
        }
        self.video_texture = None;
    }

    fn play_index(&mut self, idx: usize, ctx: &mut ServiceContext) {
        let Some(entry) = self.playlist.get(idx).cloned() else {
            return;
        };
        self.ensure_backend();
        self.current_index = Some(idx);
        // Clear any stale video texture so switching to audio shows the live visualizer immediately.
        self.video_texture = None;

        if !entry.is_url && octoking_media::is_video_extension(
            Path::new(&entry.target)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or(""),
        ) {
            self.show_video = true;
        }

        let res = if let Some(backend) = self.backend.as_mut() {
            let open_res = if entry.is_url {
                backend.open_url(&entry.target)
            } else {
                backend.open_path(Path::new(&entry.target))
            };
            if open_res.is_ok() {
                backend.set_volume(self.volume);
                backend.set_muted(self.muted);
                let _ = backend.set_rate(self.rate);
                backend.set_eq(&self.eq);
            }
            open_res
        } else {
            Err("Media backend unavailable".to_string())
        };

        match res {
            Ok(()) => {
                self.status_note = format!("Playing: {}", entry.title);
                self.push_history(entry.clone(), ctx);
                ctx.push_command(ModuleCommand::SetTitle(format!(
                    "{} - OctoKing Media Player",
                    entry.title
                )));
            }
            Err(err) => {
                self.status_note = err.clone();
                ctx.notify_error(err);
            }
        }
    }

    fn enqueue_and_play_paths(&mut self, paths: Vec<PathBuf>, clear_first: bool, ctx: &mut ServiceContext) {
        if clear_first {
            self.playlist.clear();
            self.current_index = None;
        }
        let first_new = self.playlist.len();
        for p in paths {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if is_playlist_extension(ext) {
                if let Ok(items) = load_m3u_file(&p) {
                    self.playlist.extend(items);
                }
            } else if p.is_dir() {
                self.playlist.extend(scan_media_folder(&p));
            } else {
                self.playlist.push(PlaylistEntry::from_path(&p));
            }
        }
        if self.playlist.len() > first_new {
            self.play_index(first_new, ctx);
        }
    }

    fn next_track_index(&self, manual: bool) -> Option<usize> {
        let len = self.playlist.len();
        if len == 0 {
            return None;
        }
        if !manual && self.repeat == RepeatMode::One {
            return self.current_index.or(Some(0));
        }
        if self.shuffle {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64;
            return pick_shuffle_index(len, self.current_index, nanos);
        }
        match self.current_index {
            None => Some(0),
            Some(i) if i + 1 < len => Some(i + 1),
            Some(_) if self.repeat == RepeatMode::All || manual => Some(0),
            Some(_) => None,
        }
    }

    fn prev_track_index(&self) -> Option<usize> {
        let len = self.playlist.len();
        if len == 0 {
            return None;
        }
        match self.current_index {
            None | Some(0) => Some(len - 1),
            Some(i) => Some(i - 1),
        }
    }

    fn step_next(&mut self, manual: bool, ctx: &mut ServiceContext) {
        if let Some(next_idx) = self.next_track_index(manual) {
            self.play_index(next_idx, ctx);
        } else {
            self.stop_playback();
        }
    }

    fn step_prev(&mut self, ctx: &mut ServiceContext) {
        if let Some(prev_idx) = self.prev_track_index() {
            self.play_index(prev_idx, ctx);
        }
    }

    fn toggle_play_pause(&mut self, ctx: &mut ServiceContext) {
        if self.snapshot.is_playing {
            if let Some(b) = self.backend.as_mut() {
                let _ = b.pause(true);
            }
        } else if self.snapshot.is_paused {
            if let Some(b) = self.backend.as_mut() {
                let _ = b.pause(false);
            }
        } else if let Some(idx) = self.current_index {
            self.play_index(idx, ctx);
        } else if !self.playlist.is_empty() {
            self.play_index(0, ctx);
        } else if let Some(path) = pick_media_dialog(ctx) {
            self.enqueue_and_play_paths(vec![path], false, ctx);
        }
    }

    fn poll_playback_and_video(&mut self, ctx: &mut ServiceContext) {
        if let Some(b) = self.backend.as_mut() {
            self.snapshot = b.state();
            if self.snapshot.meta.video_dims.is_some() {
                self.show_video = true;
            }
            if let Some(frame) = b.take_video_frame() {
                let img = ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                if let Some(tex) = self.video_texture.as_mut() {
                    tex.set(img, TextureOptions::LINEAR);
                } else {
                    self.video_texture = Some(ctx.egui_ctx.load_texture(
                        "octoking_player_video",
                        img,
                        TextureOptions::LINEAR,
                    ));
                }
            }

            // Smooth Winamp peak caps & stage visualizer state
            let levels = b.spectrum_levels();
            for (peak, &lvl) in self.vis_peaks.iter_mut().zip(levels.iter()) {
                if lvl >= *peak {
                    *peak = lvl;
                } else {
                    *peak = (*peak - 0.025).max(0.0);
                }
            }
        }

        let dt = ctx.egui_ctx.input(|i| i.unstable_dt).clamp(0.0, 0.1);
        let (vis_levels, vis_wave, vis_bands) = self
            .backend
            .as_ref()
            .map(|b| (b.spectrum_levels(), b.waveform_samples(), b.band_energies()))
            .unwrap_or(([0.0; 16], [0.0; 64], (0.0, 0.0, 0.0)));
        self.vis_state.update(
            dt,
            self.snapshot.is_playing,
            vis_levels,
            vis_wave,
            vis_bands,
            self.vis_auto_cycle,
            &mut self.vis_preset,
        );

        if self.snapshot.is_ended {
            self.step_next(false, ctx);
        }

        if let Some(ref rx) = self.convert.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ConvertProgress::Started(s) => self.convert.status = s,
                    ConvertProgress::Finished(Ok(out)) => {
                        self.convert.status = format!("Saved: {}", out.display());
                        self.convert.rx = None;
                        ctx.notify_info(format!(
                            "Converted audio to {}",
                            out.file_name().and_then(|n| n.to_str()).unwrap_or("output")
                        ));
                        break;
                    }
                    ConvertProgress::Finished(Err(err)) => {
                        self.convert.status = format!("Error: {err}");
                        self.convert.rx = None;
                        ctx.notify_error(err);
                        break;
                    }
                }
            }
        }

        if self.snapshot.is_playing || self.convert.rx.is_some() {
            self.marquee_phase += 0.03;
            ctx.egui_ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.show_video || self.video_fullscreen {
            ctx.egui_ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui, ctx: &mut ServiceContext) {
        if ui.ctx().wants_keyboard_input() {
            return;
        }
        let mut open_req = false;
        let mut toggle_play = false;
        let mut toggle_vfs = false;
        let mut cycle_vis = false;
        let mut toggle_window_fs = false;
        let mut exit_window_fs = false;

        ui.ctx().input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                open_req = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Space) {
                toggle_play = true;
            }
            if i.consume_key(Modifiers::NONE, Key::V) {
                cycle_vis = true;
            }
            if i.consume_key(Modifiers::SHIFT, Key::F) {
                toggle_window_fs = true;
            } else if i.consume_key(Modifiers::NONE, Key::F) {
                toggle_vfs = true;
            } else if !self.video_fullscreen && self.fullscreen && i.consume_key(Modifiers::NONE, Key::Escape) {
                exit_window_fs = true;
            }
        });

        if open_req {
            if let Some(path) = pick_media_dialog(ctx) {
                self.enqueue_and_play_paths(vec![path], false, ctx);
            }
        }
        if toggle_play {
            self.toggle_play_pause(ctx);
        }
        if cycle_vis {
            self.vis_preset = self.vis_preset.next();
            self.save_prefs(ctx);
        }
        if toggle_vfs {
            let egui_ctx = ui.ctx().clone();
            self.set_video_fullscreen(!self.video_fullscreen, &egui_ctx);
        }
        if toggle_window_fs {
            self.fullscreen = !self.fullscreen;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        }
        if exit_window_fs {
            self.fullscreen = false;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open Media File...   Ctrl+O").clicked() {
                    ui.close_menu();
                    if let Some(path) = pick_media_dialog(ctx) {
                        self.enqueue_and_play_paths(vec![path], true, ctx);
                    }
                }
                if ui.button("Add Files to Playlist...").clicked() {
                    ui.close_menu();
                    if let Some(path) = pick_media_dialog(ctx) {
                        self.enqueue_and_play_paths(vec![path], false, ctx);
                    }
                }
                if ui.button("Open Folder...").clicked() {
                    ui.close_menu();
                    if let Some(dir) = ctx.pick_folder("Open Media Folder") {
                        self.enqueue_and_play_paths(vec![dir], true, ctx);
                    }
                }
                if ui.button("Open Network Stream...").clicked() {
                    ui.close_menu();
                    self.url_dialog_open = true;
                }
                classic_separator(ui);
                if ui.button("Open M3U Playlist...").clicked() {
                    ui.close_menu();
                    if let Some(p) = ctx.open_file("Open Playlist", &[("M3U Playlist", &["m3u", "m3u8"])]) {
                        if let Ok(items) = load_m3u_file(&p) {
                            self.playlist = items;
                            if !self.playlist.is_empty() {
                                self.play_index(0, ctx);
                            }
                        }
                    }
                }
                if ui.button("Save M3U Playlist...").clicked() {
                    ui.close_menu();
                    if let Some(p) = ctx.save_file("Save Playlist", "playlist.m3u8", &[("M3U8", &["m3u8", "m3u"])]) {
                        match save_m3u_file(&p, &self.playlist) {
                            Ok(()) => ctx.notify_info("Saved playlist"),
                            Err(e) => ctx.notify_error(e),
                        }
                    }
                }
                let recents = ctx.settings.recent_files.clone();
                if !recents.is_empty() {
                    ui.menu_button("Recent Files", |ui| {
                        let mut open_p: Option<PathBuf> = None;
                        for p in recents.iter().take(10) {
                            let label = p.file_name().and_then(|n| n.to_str()).unwrap_or("File");
                            if ui.button(label).clicked() {
                                open_p = Some(p.clone());
                                ui.close_menu();
                            }
                        }
                        if let Some(p) = open_p {
                            self.enqueue_and_play_paths(vec![p], false, ctx);
                        }
                    });
                }
            });

            ui.menu_button("Playback", |ui| {
                if ui.button("Play / Pause   Space").clicked() {
                    ui.close_menu();
                    self.toggle_play_pause(ctx);
                }
                if ui.button("Stop").clicked() {
                    ui.close_menu();
                    self.stop_playback();
                }
                if ui.button("Previous Track").clicked() {
                    ui.close_menu();
                    self.step_prev(ctx);
                }
                if ui.button("Next Track").clicked() {
                    ui.close_menu();
                    self.step_next(true, ctx);
                }
                classic_separator(ui);
                ui.menu_button("Playback Speed", |ui| {
                    for spd in [0.5_f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
                        let active = (self.rate - spd).abs() < 0.02;
                        if ui.selectable_label(active, format!("{spd:.2}x")).clicked() {
                            self.rate = spd;
                            if let Some(b) = self.backend.as_mut() {
                                let _ = b.set_rate(spd);
                            }
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Media Backend", |ui| {
                    for pref in BackendPreference::ALL {
                        if ui
                            .selectable_label(self.backend_pref == *pref, pref.label())
                            .clicked()
                        {
                            self.switch_backend(*pref, ctx);
                            ui.close_menu();
                        }
                    }
                });
            });

            ui.menu_button("Video & Visuals", |ui| {
                if ui.checkbox(&mut self.show_video, "Show Video / Visualizer Stage").clicked() {
                    ui.close_menu();
                    self.save_prefs(ctx);
                }
                if ui.button("Stage / Video Fullscreen   F").clicked() {
                    ui.close_menu();
                    let egui_ctx = ui.ctx().clone();
                    self.set_video_fullscreen(!self.video_fullscreen, &egui_ctx);
                }
                if ui.button("App Window Fullscreen   Shift+F").clicked() {
                    ui.close_menu();
                    self.fullscreen = !self.fullscreen;
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
                }
                ui.menu_button("Visualization", |ui| {
                    for &preset in VisPreset::ALL {
                        if ui
                            .selectable_label(self.vis_preset == preset, preset.label())
                            .clicked()
                        {
                            self.vis_preset = preset;
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                    }
                    classic_separator(ui);
                    if ui
                        .checkbox(&mut self.vis_auto_cycle, "Auto-Cycle (30s)")
                        .clicked()
                    {
                        self.save_prefs(ctx);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Aspect Ratio", |ui| {
                    for ar in AspectRatio::ALL {
                        if ui.selectable_label(self.aspect == *ar, ar.label()).clicked() {
                            self.aspect = *ar;
                            if let Some(b) = self.backend.as_mut() {
                                b.set_aspect_ratio(*ar);
                            }
                            ui.close_menu();
                        }
                    }
                });
                if !self.snapshot.audio_tracks.is_empty() {
                    ui.menu_button("Audio Track", |ui| {
                        let tracks = self.snapshot.audio_tracks.clone();
                        for t in tracks {
                            if ui
                                .selectable_label(self.snapshot.active_audio_track == t.id, &t.name)
                                .clicked()
                            {
                                if let Some(b) = self.backend.as_mut() {
                                    let _ = b.select_audio_track(t.id);
                                }
                                ui.close_menu();
                            }
                        }
                    });
                }
                if !self.snapshot.subtitle_tracks.is_empty() {
                    ui.menu_button("Subtitle Track", |ui| {
                        let tracks = self.snapshot.subtitle_tracks.clone();
                        for t in tracks {
                            if ui
                                .selectable_label(
                                    self.snapshot.active_subtitle_track == t.id,
                                    &t.name,
                                )
                                .clicked()
                            {
                                if let Some(b) = self.backend.as_mut() {
                                    let _ = b.select_subtitle_track(t.id);
                                }
                                ui.close_menu();
                            }
                        }
                    });
                }
                if ui.button("Load Subtitle File (.srt/.ass/.vtt)...").clicked() {
                    ui.close_menu();
                    if let Some(sub) = ctx.open_file("Load Subtitle", &[("Subtitles", &["srt", "ass", "ssa", "vtt", "sub"])]) {
                        if let Some(b) = self.backend.as_mut() {
                            match b.add_subtitle_file(&sub) {
                                Ok(()) => ctx.notify_info("Loaded subtitle file"),
                                Err(e) => ctx.notify_error(e),
                            }
                        }
                    }
                }
            });

            ui.menu_button("Tools", |ui| {
                if ui.checkbox(&mut self.show_eq, "Show 10-Band Equalizer").clicked() {
                    self.save_prefs(ctx);
                    ui.close_menu();
                }
                if ui.checkbox(&mut self.show_playlist, "Show Playlist & History").clicked() {
                    self.save_prefs(ctx);
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Convert / Extract Audio...").clicked() {
                    ui.close_menu();
                    self.convert.open = true;
                    if self.convert.input_path.is_empty() {
                        if let Some(idx) = self.current_index {
                            if let Some(entry) = self.playlist.get(idx) {
                                if !entry.is_url {
                                    self.convert.input_path = entry.target.clone();
                                    let out_p = Path::new(&entry.target).with_extension(self.convert.format.ext());
                                    self.convert.output_path = out_p.to_string_lossy().into_owned();
                                }
                            }
                        }
                    }
                }
                classic_separator(ui);
                if ui.button("Set as Default Music Player...").clicked() {
                    ui.close_menu();
                    self.default_player_registered = file_assoc::is_registered();
                    self.default_player_status.clear();
                    self.default_player_dialog_open = true;
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Media Engine & Licenses...").clicked() {
                    ui.close_menu();
                    self.licenses_dialog_open = true;
                }
                if ui.button("Credits & About OctoKing").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_winamp_deck(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Classic dark OLED/Winamp display header
            let display_h = 74.0;
            let avail_w = ui.available_width();
            let (lcd_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, display_h), Sense::hover());
            let bg = Color32::from_rgb(10, 18, 22);
            let border_c = Color32::from_rgb(42, 60, 68);
            ui.painter().rect_filled(lcd_rect, CornerRadius::ZERO, bg);
            ui.painter()
                .rect_stroke(lcd_rect, CornerRadius::ZERO, Stroke::new(1.0_f32, border_c), egui::StrokeKind::Inside);

            // Left section: glowing green time + state
            let time_rect = Rect::from_min_size(
                lcd_rect.min + Vec2::new(8.0, 6.0),
                Vec2::new(142.0, display_h - 12.0),
            );
            let time_resp = ui.interact(
                time_rect,
                ui.id().with("lcd_time_toggle"),
                Sense::click(),
            );
            if time_resp.clicked() {
                self.remaining_time_mode = !self.remaining_time_mode;
            }
            let pos_s = if self.seek_dragging {
                self.seek_preview_secs
            } else {
                self.snapshot.position_secs
            };
            let dur_s = self.snapshot.duration_secs.max(0.0);
            let time_str = if self.remaining_time_mode && dur_s > 0.0 {
                format!("-{}", format_mm_ss((dur_s - pos_s).max(0.0)))
            } else {
                format_mm_ss(pos_s)
            };
            let state_badge = if self.snapshot.is_playing {
                "PLAY >"
            } else if self.snapshot.is_paused {
                "PAUSE ||"
            } else {
                "STOP []"
            };
            ui.painter().text(
                Pos2::new(time_rect.left(), time_rect.top()),
                Align2::LEFT_TOP,
                state_badge,
                FontId::monospace(10.5),
                Color32::from_rgb(80, 200, 120),
            );
            ui.painter().text(
                Pos2::new(time_rect.left(), time_rect.top() + 14.0),
                Align2::LEFT_TOP,
                &time_str,
                FontId::monospace(24.0),
                Color32::from_rgb(90, 255, 110),
            );
            ui.painter().text(
                Pos2::new(time_rect.left(), time_rect.bottom() - 13.0),
                Align2::LEFT_TOP,
                format!("TOTAL {}", format_mm_ss(dur_s)),
                FontId::monospace(10.0),
                Color32::from_rgb(130, 195, 150),
            );

            // Spectrum / Oscilloscope box (middle-left)
            let vis_w = 180.0_f32.min((avail_w - 280.0).max(96.0));
            let vis_rect = Rect::from_min_size(
                Pos2::new(time_rect.right() + 6.0, lcd_rect.top() + 6.0),
                Vec2::new(vis_w, display_h - 12.0),
            );
            ui.painter()
                .rect_filled(vis_rect, CornerRadius::ZERO, Color32::from_rgb(5, 10, 12));
            let vis_resp = ui
                .interact(vis_rect, ui.id().with("winamp_vis"), Sense::click())
                .on_hover_text("Click to cycle Spectrum / Oscilloscope / Off");
            if vis_resp.clicked() {
                self.vis_mode = self.vis_mode.next();
            }

            let levels = self
                .backend
                .as_ref()
                .map(|b| b.spectrum_levels())
                .unwrap_or([0.0; 16]);

            match self.vis_mode {
                VisualizerMode::Spectrum => {
                    let bar_gap = 2.0;
                    let bar_w = ((vis_rect.width() - 6.0 - bar_gap * 15.0) / 16.0).max(2.0);
                    for (i, (&val, &cap)) in levels.iter().zip(self.vis_peaks.iter()).enumerate() {
                        let x0 = vis_rect.left() + 3.0 + i as f32 * (bar_w + bar_gap);
                        let h_total = (vis_rect.height() - 6.0).max(4.0);
                        let bh = (val.clamp(0.0, 1.0) * h_total).max(2.0);
                        let bar_rect = Rect::from_min_max(
                            Pos2::new(x0, vis_rect.bottom() - 3.0 - bh),
                            Pos2::new(x0 + bar_w, vis_rect.bottom() - 3.0),
                        );
                        let bar_col = if val > 0.8 {
                            Color32::from_rgb(245, 70, 50)
                        } else if val > 0.55 {
                            Color32::from_rgb(245, 215, 60)
                        } else {
                            Color32::from_rgb(70, 235, 110)
                        };
                        ui.painter().rect_filled(bar_rect, CornerRadius::ZERO, bar_col);
                        let cap_y = (vis_rect.bottom() - 3.0 - cap.clamp(0.0, 1.0) * h_total)
                            .clamp(vis_rect.top() + 3.0, vis_rect.bottom() - 4.0);
                        ui.painter().line_segment(
                            [Pos2::new(x0, cap_y), Pos2::new(x0 + bar_w, cap_y)],
                            Stroke::new(1.5_f32, Color32::from_rgb(220, 255, 230)),
                        );
                    }
                }
                VisualizerMode::Oscilloscope => {
                    let mid_y = vis_rect.center().y;
                    let amp = vis_rect.height() * 0.4;
                    let mut pts = Vec::with_capacity(16);
                    for (i, &val) in levels.iter().enumerate() {
                        let x = vis_rect.left() + 4.0 + (i as f32 / 15.0) * (vis_rect.width() - 8.0);
                        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                        pts.push(Pos2::new(x, mid_y + sign * val * amp));
                    }
                    ui.painter()
                        .add(egui::Shape::line(pts, Stroke::new(1.5_f32, Color32::from_rgb(90, 255, 130))));
                }
                VisualizerMode::Off => {
                    ui.painter().text(
                        vis_rect.center(),
                        Align2::CENTER_CENTER,
                        "VIS OFF",
                        FontId::monospace(10.0),
                        Color32::from_rgb(70, 110, 90),
                    );
                }
            }

            // Right section: Title + Codec + Active Engine badge
            let info_rect = Rect::from_min_max(
                Pos2::new(vis_rect.right() + 10.0, lcd_rect.top() + 6.0),
                Pos2::new(lcd_rect.right() - 8.0, lcd_rect.bottom() - 6.0),
            );
            let title = if self.snapshot.meta.title.is_empty() {
                "OctoKing Media Player — Drop MP3, FLAC, MP4, MKV or URL here".to_string()
            } else if self.snapshot.meta.artist.is_empty() {
                self.snapshot.meta.title.clone()
            } else {
                format!("{} — {}", self.snapshot.meta.artist, self.snapshot.meta.title)
            };
            let title_clip = ui.painter().with_clip_rect(info_rect);
            title_clip.text(
                info_rect.min,
                Align2::LEFT_TOP,
                &title,
                FontId::monospace(12.5),
                Color32::from_rgb(130, 255, 150),
            );
            let codec = if self.snapshot.meta.codec_summary.is_empty() {
                format!(
                    "Engine: {}",
                    self.backend
                        .as_ref()
                        .map(|b| b.backend_name())
                        .unwrap_or("Idle")
                )
            } else {
                self.snapshot.meta.codec_summary.clone()
            };
            title_clip.text(
                Pos2::new(info_rect.left(), info_rect.top() + 22.0),
                Align2::LEFT_TOP,
                &codec,
                FontId::monospace(10.5),
                Color32::from_rgb(180, 220, 200),
            );
            let flags = format!(
                "{}x speed • Vol {}%{}",
                self.rate,
                (self.volume * 100.0).round() as i32,
                if self.muted { " (MUTED)" } else { "" }
            );
            title_clip.text(
                Pos2::new(info_rect.left(), info_rect.bottom() - 14.0),
                Align2::LEFT_TOP,
                &flags,
                FontId::monospace(10.0),
                Color32::from_rgb(130, 175, 160),
            );
        });

        ui.add_space(3.0);

        // Seek scrubber row
        let dur = self.snapshot.duration_secs.max(0.0);
        let mut slider_val = if self.seek_dragging {
            self.seek_preview_secs
        } else {
            self.snapshot.position_secs
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Seek:").small());
            let seek_w = (ui.available_width() - 4.0).max(120.0);
            ui.spacing_mut().slider_width = seek_w;
            let max_range = dur.max(1.0);
            let resp = ui.add_enabled(
                dur > 0.01,
                Slider::new(&mut slider_val, 0.0..=max_range).show_value(false),
            );
            if resp.dragged() {
                self.seek_dragging = true;
                self.seek_preview_secs = slider_val;
            }
            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                self.seek_dragging = false;
                if let Some(b) = self.backend.as_mut() {
                    let _ = b.seek_secs(slider_val);
                }
            }
        });

        // Main transport & volume toolbar
        classic_toolbar_strip(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if classic_button(ui, "|<").on_hover_text("Previous Track").clicked() {
                    self.step_prev(ctx);
                }
                if classic_button(ui, ">").on_hover_text("Play").clicked() {
                    if self.snapshot.is_paused {
                        if let Some(b) = self.backend.as_mut() {
                            let _ = b.pause(false);
                        }
                    } else if !self.snapshot.is_playing {
                        self.toggle_play_pause(ctx);
                    }
                }
                if classic_button(ui, "||").on_hover_text("Pause").clicked() {
                    if let Some(b) = self.backend.as_mut() {
                        let _ = b.pause(!self.snapshot.is_paused);
                    }
                }
                if classic_button(ui, "[]").on_hover_text("Stop").clicked() {
                    self.stop_playback();
                }
                if classic_button(ui, ">|").on_hover_text("Next Track").clicked() {
                    self.step_next(true, ctx);
                }
                if classic_button(ui, "^ Open").on_hover_text("Open Media File").clicked() {
                    if let Some(p) = pick_media_dialog(ctx) {
                        self.enqueue_and_play_paths(vec![p], true, ctx);
                    }
                }

                ui.label(RichText::new("|").color(palette.bevel_shadow));

                ui.label(RichText::new("Vol:").small());
                ui.spacing_mut().slider_width = 90.0;
                let mut vol_pct = (self.volume * 100.0).round();
                if ui.add(Slider::new(&mut vol_pct, 0.0..=150.0).suffix("%")).changed() {
                    self.volume = (vol_pct / 100.0).clamp(0.0, 1.5);
                    if let Some(b) = self.backend.as_mut() {
                        b.set_volume(self.volume);
                    }
                    self.save_prefs(ctx);
                }
                if classic_toggle_button(ui, "Mute", self.muted).clicked() {
                    self.muted = !self.muted;
                    if let Some(b) = self.backend.as_mut() {
                        b.set_muted(self.muted);
                    }
                }

                ui.label(RichText::new("|").color(palette.bevel_shadow));

                if classic_toggle_button(ui, "SHUF", self.shuffle).clicked() {
                    self.shuffle = !self.shuffle;
                    self.save_prefs(ctx);
                }
                if classic_toggle_button(ui, self.repeat.short_label(), self.repeat != RepeatMode::Off).clicked() {
                    self.repeat = self.repeat.next();
                    self.save_prefs(ctx);
                }
                if classic_toggle_button(ui, "EQ", self.show_eq).clicked() {
                    self.show_eq = !self.show_eq;
                    self.save_prefs(ctx);
                }
                if classic_toggle_button(ui, "PL", self.show_playlist).clicked() {
                    self.show_playlist = !self.show_playlist;
                    self.save_prefs(ctx);
                }
                if classic_toggle_button(ui, "VID", self.show_video)
                    .on_hover_text("Show / hide Video & Visualizer Stage")
                    .clicked()
                {
                    self.show_video = !self.show_video;
                    self.save_prefs(ctx);
                }
                if classic_button(ui, "Full (F)")
                    .on_hover_text("Stage / Video Fullscreen (F). Press Esc or double-click to exit.")
                    .clicked()
                {
                    let egui_ctx = ctx.egui_ctx.clone();
                    self.set_video_fullscreen(!self.video_fullscreen, &egui_ctx);
                }
            });
        });
    }

    fn stage_caption(&self) -> String {
        if let Some(entry) = self.current_index.and_then(|i| self.playlist.get(i)) {
            if self.snapshot.is_paused {
                format!("Paused — {}", entry.title)
            } else {
                format!("Ready — {}  (V: switch visual)", entry.title)
            }
        } else {
            format!("{} — Ready  (Press V to switch visual)", self.vis_preset.label())
        }
    }

    fn render_vis_context_menu(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        ui.menu_button("Visualization", |ui| {
            for &preset in VisPreset::ALL {
                if ui
                    .selectable_label(self.vis_preset == preset, preset.label())
                    .clicked()
                {
                    self.vis_preset = preset;
                    self.save_prefs(ctx);
                    ui.close_menu();
                }
            }
            classic_separator(ui);
            if ui
                .checkbox(&mut self.vis_auto_cycle, "Auto-Cycle (30s)")
                .clicked()
            {
                self.save_prefs(ctx);
                ui.close_menu();
            }
        });
    }

    fn render_video_pane(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        bevel_frame_sunken(ui, |ui| {
            let h = 210.0_f32.min((ui.available_height() * 0.45).max(120.0));
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().max(120.0), h),
                Sense::click(),
            );
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
            if let Some(tex) = self.video_texture.as_ref() {
                let raw_sz = tex.size_vec2();
                let img_aspect = self
                    .aspect
                    .target_ratio()
                    .unwrap_or_else(|| (raw_sz.x / raw_sz.y.max(1.0)).max(0.1));
                let box_aspect = rect.width() / rect.height().max(1.0);
                let fit_sz = if box_aspect > img_aspect {
                    Vec2::new(rect.height() * img_aspect, rect.height())
                } else {
                    Vec2::new(rect.width(), rect.width() / img_aspect)
                };
                let dst = Rect::from_center_size(rect.center(), fit_sz);
                ui.painter().image(
                    tex.id(),
                    dst,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                let caption = self.stage_caption();
                self.vis_state.render(
                    ui.painter(),
                    rect,
                    self.vis_preset,
                    self.snapshot.is_playing,
                    &caption,
                );
            }
            let pointer_in_pane = ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| rect.contains(p));
            let mut enter_fs = resp.double_clicked();
            let mut save_prefs = false;
            if resp.hovered() || pointer_in_pane || self.video_texture.is_none() {
                let overlay_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 6.0, (rect.bottom() - 28.0).max(rect.top() + 4.0)),
                    Pos2::new(rect.right() - 6.0, (rect.bottom() - 4.0).max(rect.top() + 26.0)),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(overlay_rect),
                    |ui| {
                        ui.horizontal(|ui| {
                            if self.video_texture.is_none() {
                                let vis_lbl = format!("Vis: {}", self.vis_preset.label());
                                if classic_button(ui, &vis_lbl)
                                    .on_hover_text("Cycle visualizer preset (V)")
                                    .clicked()
                                {
                                    self.vis_preset = self.vis_preset.next();
                                    save_prefs = true;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if classic_button(ui, "Fullscreen (F)")
                                    .on_hover_text("Expand stage cleanly to fill the screen (F)")
                                    .clicked()
                                {
                                    enter_fs = true;
                                }
                            });
                        });
                    },
                );
            }
            if save_prefs {
                self.save_prefs(ctx);
            }
            resp.context_menu(|ui| {
                if ui.button("Stage / Video Fullscreen   F").clicked() {
                    enter_fs = true;
                    ui.close_menu();
                }
                if ui.button("Play / Pause   Space").clicked() {
                    self.toggle_play_pause(ctx);
                    ui.close_menu();
                }
                self.render_vis_context_menu(ui, ctx);
                ui.menu_button("Aspect Ratio", |ui| {
                    for ar in AspectRatio::ALL {
                        if ui.selectable_label(self.aspect == *ar, ar.label()).clicked() {
                            self.aspect = *ar;
                            if let Some(b) = self.backend.as_mut() {
                                b.set_aspect_ratio(*ar);
                            }
                            ui.close_menu();
                        }
                    }
                });
            });
            if enter_fs {
                let egui_ctx = ui.ctx().clone();
                self.set_video_fullscreen(true, &egui_ctx);
            }
        });
    }

    /// Enter/leave true video full screen: the OS window goes full screen and a black
    /// foreground layer shows only the picture (plus auto-hiding controls). Leaving restores
    /// whatever full-screen state the window had before (so Desktop Hub stays as it was).
    fn set_video_fullscreen(&mut self, on: bool, egui_ctx: &egui::Context) {
        if on == self.video_fullscreen {
            return;
        }
        if on {
            self.fs_restore_window_fs = egui_ctx
                .input(|i| i.viewport().fullscreen)
                .unwrap_or(self.fullscreen);
            self.video_fullscreen = true;
            self.show_video = true;
            self.fs_ctx = Some(egui_ctx.clone());
            egui_ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        } else {
            self.video_fullscreen = false;
            self.fullscreen = self.fs_restore_window_fs;
            egui_ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fs_restore_window_fs));
            self.fs_ctx = None;
        }
        self.fs_last_activity = egui_ctx.input(|i| i.time);
        egui_ctx.request_repaint();
    }

    fn render_video_fullscreen(&mut self, base_id: Id, ctx: &mut ServiceContext) {
        if !self.video_fullscreen {
            return;
        }
        let egui_ctx = ctx.egui_ctx.clone();
        if egui_ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.set_video_fullscreen(false, &egui_ctx);
            return;
        }

        let screen = egui_ctx.screen_rect();
        let now = egui_ctx.input(|i| i.time);
        if egui_ctx.input(|i| {
            i.pointer.delta() != Vec2::ZERO || i.pointer.any_down() || i.raw_scroll_delta != Vec2::ZERO
        }) {
            self.fs_last_activity = now;
        }
        let controls_visible = !self.snapshot.is_playing || now - self.fs_last_activity < 2.5;
        if controls_visible && self.snapshot.is_playing {
            egui_ctx.request_repaint_after(Duration::from_millis(250));
        }

        let dur = self.snapshot.duration_secs.max(0.0);
        let mut slider_val = if self.seek_dragging {
            self.seek_preview_secs
        } else {
            self.snapshot.position_secs
        };
        let title = self
            .current_index
            .and_then(|i| self.playlist.get(i))
            .map(|e| e.title.clone())
            .unwrap_or_else(|| "OctoKing Media Player".to_string());
        let mut exit = false;

        egui::Area::new(base_id.with("video_fullscreen"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(&egui_ctx, |ui| {
                ui.set_clip_rect(screen);
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);

                if let Some(tex) = self.video_texture.as_ref() {
                    let raw_sz = tex.size_vec2();
                    let img_aspect = self
                        .aspect
                        .target_ratio()
                        .unwrap_or_else(|| (raw_sz.x / raw_sz.y.max(1.0)).max(0.1));
                    let box_aspect = rect.width() / rect.height().max(1.0);
                    let fit = if box_aspect > img_aspect {
                        Vec2::new(rect.height() * img_aspect, rect.height())
                    } else {
                        Vec2::new(rect.width(), rect.width() / img_aspect)
                    };
                    ui.painter().image(
                        tex.id(),
                        Rect::from_center_size(rect.center(), fit),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    let caption = self.stage_caption();
                    self.vis_state.render(
                        ui.painter(),
                        rect,
                        self.vis_preset,
                        self.snapshot.is_playing,
                        &caption,
                    );
                }

                let bar = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.bottom() - 82.0),
                    rect.right_bottom(),
                );
                let over_hud = controls_visible
                    && resp
                        .interact_pointer_pos()
                        .or_else(|| ui.input(|i| i.pointer.interact_pos()))
                        .is_some_and(|p| bar.contains(p));
                if resp.double_clicked() && !over_hud {
                    exit = true;
                }
                resp.context_menu(|ui| {
                    if ui.button("Exit Fullscreen   Esc").clicked() {
                        exit = true;
                        ui.close_menu();
                    }
                    if ui.button("Play / Pause   Space").clicked() {
                        self.toggle_play_pause(ctx);
                        ui.close_menu();
                    }
                    self.render_vis_context_menu(ui, ctx);
                    ui.menu_button("Aspect Ratio", |ui| {
                        for ar in AspectRatio::ALL {
                            if ui.selectable_label(self.aspect == *ar, ar.label()).clicked() {
                                self.aspect = *ar;
                                if let Some(b) = self.backend.as_mut() {
                                    b.set_aspect_ratio(*ar);
                                }
                                ui.close_menu();
                            }
                        }
                    });
                });
                if !controls_visible {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                    return;
                }

                ui.painter().text(
                    rect.left_top() + Vec2::new(16.0, 12.0),
                    Align2::LEFT_TOP,
                    &title,
                    FontId::proportional(15.0),
                    Color32::WHITE,
                );

                ui.painter()
                    .rect_filled(bar, CornerRadius::ZERO, Color32::from_black_alpha(205));
                let inner = bar.shrink2(Vec2::new(16.0, 8.0));
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| {
                        ui.horizontal(|ui| {
                            let pos_txt = format_mm_ss(slider_val);
                            ui.label(RichText::new(pos_txt).monospace().color(Color32::WHITE));
                            ui.spacing_mut().slider_width = (inner.width() - 130.0).max(100.0);
                            let resp = ui.add_enabled(
                                dur > 0.01,
                                Slider::new(&mut slider_val, 0.0..=dur.max(1.0)).show_value(false),
                            );
                            if resp.dragged() {
                                self.seek_dragging = true;
                                self.seek_preview_secs = slider_val;
                            }
                            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                                self.seek_dragging = false;
                                if let Some(b) = self.backend.as_mut() {
                                    let _ = b.seek_secs(slider_val);
                                }
                            }
                            ui.label(RichText::new(format_mm_ss(dur)).monospace().color(Color32::WHITE));
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if classic_button(ui, "|<").on_hover_text("Previous").clicked() {
                                self.step_prev(ctx);
                            }
                            let play_lbl = if self.snapshot.is_playing { "||" } else { ">" };
                            if classic_button(ui, play_lbl).on_hover_text("Play / Pause (Space)").clicked() {
                                self.toggle_play_pause(ctx);
                            }
                            if classic_button(ui, ">|").on_hover_text("Next").clicked() {
                                self.step_next(true, ctx);
                            }
                            ui.label(RichText::new("Vol").color(Color32::WHITE));
                            ui.spacing_mut().slider_width = 110.0;
                            let mut vol_pct = (self.volume * 100.0).round();
                            if ui.add(Slider::new(&mut vol_pct, 0.0..=150.0).suffix("%")).changed() {
                                self.volume = (vol_pct / 100.0).clamp(0.0, 1.5);
                                if let Some(b) = self.backend.as_mut() {
                                    b.set_volume(self.volume);
                                }
                            }
                            if classic_toggle_button(ui, "Mute", self.muted).clicked() {
                                self.muted = !self.muted;
                                if let Some(b) = self.backend.as_mut() {
                                    b.set_muted(self.muted);
                                }
                            }
                            if self.video_texture.is_none() {
                                let vis_lbl = format!("Vis: {}", self.vis_preset.label());
                                if classic_button(ui, &vis_lbl)
                                    .on_hover_text("Cycle visualizer preset (V)")
                                    .clicked()
                                {
                                    self.vis_preset = self.vis_preset.next();
                                    self.save_prefs(ctx);
                                }
                                if classic_toggle_button(ui, "Auto-Cycle", self.vis_auto_cycle)
                                    .on_hover_text("Automatically cycle visualizers every 30 seconds")
                                    .clicked()
                                {
                                    self.vis_auto_cycle = !self.vis_auto_cycle;
                                    self.save_prefs(ctx);
                                }
                            } else {
                                let ar_label = format!("Aspect: {}", self.aspect.label());
                                if classic_button(ui, &ar_label)
                                    .on_hover_text("Cycle video aspect ratio")
                                    .clicked()
                                {
                                    let idx = AspectRatio::ALL
                                        .iter()
                                        .position(|a| *a == self.aspect)
                                        .unwrap_or(0);
                                    let next_ar = AspectRatio::ALL[(idx + 1) % AspectRatio::ALL.len()];
                                    self.aspect = next_ar;
                                    if let Some(b) = self.backend.as_mut() {
                                        b.set_aspect_ratio(next_ar);
                                    }
                                }
                            }
                            if classic_button(ui, "Exit Full Screen (Esc)").clicked() {
                                exit = true;
                            }
                        });
                    },
                );
            });

        if exit {
            self.set_video_fullscreen(false, &egui_ctx);
        }
    }

    fn render_eq_pane(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let mut changed = false;
        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if classic_toggle_button(ui, if self.eq.enabled { "EQ: ON" } else { "EQ: OFF" }, self.eq.enabled).clicked() {
                    self.eq.enabled = !self.eq.enabled;
                    changed = true;
                }
                ui.label(RichText::new("Presets:").small());
                for preset in EqPreset::ALL {
                    if classic_button(ui, preset.label()).clicked() {
                        self.eq.enabled = true;
                        self.eq.bands_db = preset.bands_db();
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Pre").small());
                    if ui
                        .add(
                            Slider::new(&mut self.eq.preamp_db, -12.0..=12.0)
                                .vertical()
                                .show_value(false),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.label(RichText::new(format!("{:+.0}", self.eq.preamp_db)).small());
                });
                ui.separator();
                for (idx, freq) in EQ_FREQS.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(*freq).small());
                        if ui
                            .add(
                                Slider::new(&mut self.eq.bands_db[idx], -12.0..=12.0)
                                    .vertical()
                                    .show_value(false),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        ui.label(RichText::new(format!("{:+.0}", self.eq.bands_db[idx])).small());
                    });
                }
            });
        });

        if changed {
            if let Some(b) = self.backend.as_mut() {
                b.set_eq(&self.eq);
            }
            self.save_prefs(ctx);
        }
    }

    fn render_playlist_pane(&mut self, ui: &mut Ui, ctx: &mut ServiceContext, avail_h: f32) {
        let palette = active_palette(ui.ctx());
        let mut play_idx: Option<usize> = None;
        let mut remove_idx: Option<usize> = None;
        let mut move_dir: Option<(usize, isize)> = None;
        let mut open_hist_entry: Option<PlaylistEntry> = None;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if classic_toggle_button(
                    ui,
                    &format!("Playlist ({})", self.playlist.len()),
                    self.library_tab == LibraryTab::Playlist,
                )
                .clicked()
                {
                    self.library_tab = LibraryTab::Playlist;
                }
                if classic_toggle_button(
                    ui,
                    &format!("History ({})", self.history.len()),
                    self.library_tab == LibraryTab::History,
                )
                .clicked()
                {
                    self.library_tab = LibraryTab::History;
                }
                ui.label(RichText::new("|").color(palette.bevel_shadow));
                if classic_button(ui, "+ File").clicked() {
                    if let Some(p) = pick_media_dialog(ctx) {
                        self.enqueue_and_play_paths(vec![p], false, ctx);
                    }
                }
                if classic_button(ui, "+ Folder").clicked() {
                    if let Some(d) = ctx.pick_folder("Add Media Folder to Playlist") {
                        self.enqueue_and_play_paths(vec![d], false, ctx);
                    }
                }
                if classic_button(ui, "+ URL").clicked() {
                    self.url_dialog_open = true;
                }
                if classic_button(ui, "Clear").clicked() {
                    self.playlist.clear();
                    self.current_index = None;
                }
                ui.label(RichText::new("Filter:").small());
                ui.add(
                    egui::TextEdit::singleline(&mut self.playlist_filter)
                        .desired_width(140.0)
                        .hint_text("Track name..."),
                );
            });

            classic_separator(ui);
            let list_h = (avail_h - 40.0).max(80.0);
            let q = self.playlist_filter.trim().to_ascii_lowercase();

            ScrollArea::vertical()
                .id_salt("player_playlist_scroll")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| match self.library_tab {
                    LibraryTab::Playlist => {
                        if self.playlist.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("Playlist is empty. Use + File, + Folder, + URL, or drop media files here.")
                                    .color(palette.text_muted),
                            );
                        }
                        for idx in 0..self.playlist.len() {
                            let entry = &self.playlist[idx];
                            if !q.is_empty() && !entry.title.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            let is_cur = self.current_index == Some(idx);
                            ui.horizontal(|ui| {
                                let label = format!("{:>2}. {}", idx + 1, entry.title);
                                let row = ui.selectable_label(is_cur, label);
                                if row.double_clicked() {
                                    play_idx = Some(idx);
                                }
                                row.context_menu(|ui| {
                                    if ui.button("Play").clicked() {
                                        play_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                    if !entry.is_url && ui.button("Open File Location").clicked() {
                                        ctx.push_command(ModuleCommand::RevealInFolder(
                                            PathBuf::from(&entry.target),
                                        ));
                                        ui.close_menu();
                                    }
                                    if ui.button("Remove").clicked() {
                                        remove_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if classic_button(ui, "x").clicked() {
                                        remove_idx = Some(idx);
                                    }
                                    if idx + 1 < self.playlist.len() && classic_button(ui, "v").clicked() {
                                        move_dir = Some((idx, 1));
                                    }
                                    if idx > 0 && classic_button(ui, "^").clicked() {
                                        move_dir = Some((idx, -1));
                                    }
                                });
                            });
                        }
                    }
                    LibraryTab::History => {
                        if self.history.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("No playback history yet.")
                                    .color(palette.text_muted),
                            );
                        }
                        for entry in &self.history {
                            if !q.is_empty() && !entry.title.to_ascii_lowercase().contains(&q) {
                                continue;
                            }
                            if ui.selectable_label(false, &entry.title).double_clicked() {
                                open_hist_entry = Some(entry.clone());
                            }
                        }
                    }
                });
        });

        if let Some((idx, delta)) = move_dir {
            let new_idx = (idx as isize + delta) as usize;
            if new_idx < self.playlist.len() {
                self.playlist.swap(idx, new_idx);
                if self.current_index == Some(idx) {
                    self.current_index = Some(new_idx);
                } else if self.current_index == Some(new_idx) {
                    self.current_index = Some(idx);
                }
            }
        }
        if let Some(idx) = remove_idx {
            self.playlist.remove(idx);
            if self.current_index == Some(idx) {
                self.current_index = None;
            } else if let Some(cur) = self.current_index {
                if cur > idx {
                    self.current_index = Some(cur - 1);
                }
            }
        }
        if let Some(idx) = play_idx {
            self.play_index(idx, ctx);
        }
        if let Some(entry) = open_hist_entry {
            self.playlist.push(entry);
            self.play_index(self.playlist.len() - 1, ctx);
        }
    }

    fn render_dialogs(&mut self, egui_ctx: &egui::Context, base_id: Id, ctx: &mut ServiceContext) {
        if self.url_dialog_open {
            let mut open = self.url_dialog_open;
            let mut play_url: Option<String> = None;
            egui::Window::new("Open Network Stream")
                .id(base_id.with("player_url_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.set_min_width(360.0);
                    ui.label("Enter HTTP/HTTPS/RTSP stream URL (requires libVLC):");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.url_input).desired_width(340.0),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Add & Play").clicked() || enter {
                            play_url = Some(self.url_input.trim().to_string());
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            self.url_dialog_open = false;
                        }
                    });
                });
            if !open {
                self.url_dialog_open = false;
            }
            if let Some(url) = play_url.filter(|u| u.len() > 4) {
                self.url_dialog_open = false;
                self.playlist.push(PlaylistEntry::from_url(&url));
                self.play_index(self.playlist.len() - 1, ctx);
            }
        }

        if self.convert.open {
            let mut open = self.convert.open;
            let mut start_job: Option<ConvertJob> = None;
            egui::Window::new("Convert / Extract Audio")
                .id(base_id.with("player_convert_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(430.0)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.label("Source Media File:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.convert.input_path)
                                .desired_width(310.0),
                        );
                        if classic_button(ui, "Browse...").clicked() {
                            if let Some(p) = pick_media_dialog(ctx) {
                                self.convert.output_path = p
                                    .with_extension(self.convert.format.ext())
                                    .to_string_lossy()
                                    .into_owned();
                                self.convert.input_path = p.to_string_lossy().into_owned();
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Format:");
                        egui::ComboBox::from_id_salt(base_id.with("fmt_combo"))
                            .selected_text(self.convert.format.label())
                            .show_ui(ui, |ui| {
                                for fmt in ConvertFormat::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.convert.format,
                                            *fmt,
                                            fmt.label(),
                                        )
                                        .changed()
                                        && !self.convert.output_path.is_empty()
                                    {
                                        let out_p = Path::new(&self.convert.output_path)
                                            .with_extension(fmt.ext());
                                        self.convert.output_path =
                                            out_p.to_string_lossy().into_owned();
                                    }
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        ui.label("Bitrate (kbps):");
                        for br in [128_u32, 192, 256, 320] {
                            ui.selectable_value(
                                &mut self.convert.bitrate_kbps,
                                br,
                                format!("{br}"),
                            );
                        }
                    });

                    ui.add_space(4.0);
                    ui.label("Output File:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.convert.output_path)
                                .desired_width(310.0),
                        );
                        if classic_button(ui, "Save As...").clicked() {
                            if let Some(p) = ctx.save_file(
                                "Save Converted Media",
                                &format!("converted.{}", self.convert.format.ext()),
                                &[(self.convert.format.label(), &[self.convert.format.ext()])],
                            ) {
                                self.convert.output_path = p.to_string_lossy().into_owned();
                            }
                        }
                    });

                    if !self.convert.status.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(&self.convert.status).small());
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let busy = self.convert.rx.is_some();
                        if ui
                            .add_enabled(!busy, egui::Button::new("Start Conversion"))
                            .clicked()
                        {
                            start_job = Some(ConvertJob {
                                input: PathBuf::from(self.convert.input_path.trim()),
                                output: PathBuf::from(self.convert.output_path.trim()),
                                format: self.convert.format,
                                audio_bitrate_kbps: self.convert.bitrate_kbps,
                            });
                        }
                        if classic_button(ui, "Close").clicked() {
                            self.convert.open = false;
                        }
                    });
                });
            if !open {
                self.convert.open = false;
            }
            if let Some(job) = start_job {
                self.convert.rx = Some(start_conversion(job));
            }
        }

        if self.licenses_dialog_open {
            let mut open = self.licenses_dialog_open;
            egui::Window::new("Media Engine & Third-Party Licenses")
                .id(base_id.with("player_licenses_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([520.0, 380.0])
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    let details = self
                        .backend
                        .as_ref()
                        .map(|b| b.backend_details())
                        .unwrap_or_else(|| "Engine not loaded".to_string());
                    ui.label(RichText::new(format!("Active Engine: {details}")).strong());
                    ui.add_space(6.0);
                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for entry in LICENSE_REGISTER {
                            ui.label(RichText::new(format!("{} — {}", entry.name, entry.license)).strong());
                            ui.label(RichText::new(entry.notes).small());
                            ui.add_space(4.0);
                        }
                        classic_separator(ui);
                        ui.label(RichText::new(THIRD_PARTY_NOTICE_SUMMARY).small());
                    });
                    ui.add_space(6.0);
                    if classic_button(ui, "Close").clicked() {
                        self.licenses_dialog_open = false;
                    }
                });
            if !open {
                self.licenses_dialog_open = false;
            }
        }

        if self.default_player_dialog_open {
            let mut open = self.default_player_dialog_open;
            let mut action_register_open = false;
            let mut action_register_only = false;
            let mut action_unregister = false;
            egui::Window::new("Set as Default Music Player")
                .id(base_id.with("player_default_assoc_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(450.0)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.set_min_width(420.0);
                    ui.label(
                        "Register OctoKing Media Player per-user (no administrator prompt required) \
                         so opening these audio & playlist files launches the standalone player:",
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(file_assoc::AUDIO_EXTENSIONS.join(", "))
                            .monospace()
                            .small(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Launch command: --module player --open \"%1\"")
                            .small()
                            .color(active_palette(ui.ctx()).text_muted),
                    );
                    ui.add_space(6.0);
                    classic_separator(ui);
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Status:").strong());
                        if self.default_player_registered {
                            ui.label(
                                RichText::new("Registered")
                                    .strong()
                                    .color(Color32::from_rgb(32, 148, 62)),
                            );
                        } else {
                            ui.label(
                                RichText::new("Not registered")
                                    .strong()
                                    .color(Color32::from_rgb(180, 112, 24)),
                            );
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "On Windows 10/11, click \"Register & Open Default Apps\" to register \
                             OctoKing and open Settings so you can select OctoKing Media Player as \
                             your default music player.",
                        )
                        .small(),
                    );

                    if !self.default_player_status.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(&self.default_player_status).small());
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if classic_button(ui, "Register & Open Default Apps").clicked() {
                            action_register_open = true;
                        }
                        if classic_button(ui, "Register Only").clicked() {
                            action_register_only = true;
                        }
                        if ui
                            .add_enabled(
                                self.default_player_registered,
                                egui::Button::new("Remove Registration"),
                            )
                            .clicked()
                        {
                            action_unregister = true;
                        }
                        if classic_button(ui, "Close").clicked() {
                            self.default_player_dialog_open = false;
                        }
                    });
                });
            if !open {
                self.default_player_dialog_open = false;
            }
            if action_register_open || action_register_only {
                match file_assoc::register_default_music_player() {
                    Ok(msg) => {
                        self.default_player_registered = file_assoc::is_registered();
                        if action_register_open {
                            match file_assoc::open_default_apps_settings() {
                                Ok(()) => {
                                    let combined = format!("{msg} Opened Windows Default Apps.");
                                    self.default_player_status = combined.clone();
                                    ctx.notify_info(combined);
                                }
                                Err(err) => {
                                    let combined = format!("{msg} ({err})");
                                    self.default_player_status = combined.clone();
                                    ctx.notify_error(combined);
                                }
                            }
                        } else {
                            self.default_player_status = msg.clone();
                            ctx.notify_info(msg);
                        }
                    }
                    Err(err) => {
                        self.default_player_status = err.clone();
                        ctx.notify_error(err);
                    }
                }
            }
            if action_unregister {
                match file_assoc::unregister_default_music_player() {
                    Ok(msg) => {
                        self.default_player_registered = file_assoc::is_registered();
                        self.default_player_status = msg.clone();
                        ctx.notify_info(msg);
                    }
                    Err(err) => {
                        self.default_player_status = err.clone();
                        ctx.notify_error(err);
                    }
                }
            }
        }
    }
}

impl OctoModule for PlayerModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "player",
            name: "OctoKing Media Player",
            description: "Winamp-inspired music & video player with libVLC, EQ, playlists, and converter.",
            category: ModuleCategory::AudioVideo,
            icon: IconId::Player,
            default_size: [820.0, 620.0],
            supported_extensions: &[
                "mp3", "flac", "ogg", "m4a", "aac", "mp4", "mkv", "avi", "mov", "webm", "m3u",
                "m3u8",
            ],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.ensure_initialized(ctx);
        self.enqueue_and_play_paths(vec![path.to_path_buf()], true, ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
        self.poll_playback_and_video(ctx);
        self.handle_shortcuts(ui, ctx);

        let base_id = ui.id();
        self.render_menu_bar(ui, ctx);
        ui.add_space(2.0);
        self.render_winamp_deck(ui, ctx);

        if self.show_video {
            ui.add_space(3.0);
            self.render_video_pane(ui, ctx);
        }

        if self.show_eq {
            ui.add_space(3.0);
            self.render_eq_pane(ui, ctx);
        }

        let status_reserve = 32.0;
        let rem_h = (ui.available_height() - status_reserve).max(90.0);
        if self.show_playlist {
            ui.add_space(3.0);
            self.render_playlist_pane(ui, ctx, rem_h - 4.0);
        } else {
            let leftover = (ui.available_height() - status_reserve).max(0.0);
            if leftover > 0.0 {
                ui.add_space(leftover);
            }
        }

        let eng_name = self
            .backend
            .as_ref()
            .map(|b| b.backend_name())
            .unwrap_or("Idle");
        let track_count = format!(
            "Track {}/{}",
            self.current_index.map(|i| i + 1).unwrap_or(0),
            self.playlist.len()
        );
        let vol_lbl = format!("Vol {}%", (self.volume * 100.0).round() as i32);
        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, eng_name, 145.0);
            classic_status_pane(ui, &track_count, 96.0);
            classic_status_pane(ui, &vol_lbl, 78.0);
            let rem = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &self.status_note, rem);
        });

        self.render_dialogs(&ctx.egui_ctx.clone(), base_id, ctx);
        self.render_video_fullscreen(base_id, ctx);
    }

    fn on_shutdown(&mut self) {
        if self.video_fullscreen {
            // Closing the player while its video is full screen must hand the window back.
            if let Some(c) = self.fs_ctx.take() {
                c.send_viewport_cmd(ViewportCommand::Fullscreen(self.fs_restore_window_fs));
            }
            self.video_fullscreen = false;
        }
        if let Some(mut b) = self.backend.take() {
            b.shutdown();
        }
        self.video_texture = None;
        self.convert.rx = None;
    }
}

fn pick_media_dialog(ctx: &ServiceContext) -> Option<PathBuf> {
    ctx.open_file(
        "Open Audio / Video File",
        &[
            (
                "All Media",
                &[
                    "mp3", "flac", "wav", "ogg", "m4a", "aac", "wma", "opus", "mp4", "mkv", "avi",
                    "mov", "webm", "wmv", "m3u", "m3u8",
                ],
            ),
            ("Audio", &["mp3", "flac", "wav", "ogg", "m4a", "aac"]),
            ("Video", &["mp4", "mkv", "avi", "mov", "webm", "wmv"]),
            ("Playlists", &["m3u", "m3u8"]),
        ],
    )
}

fn format_mm_ss(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_next_prev_and_repeat_modes() {
        let mut p = PlayerModule::new();
        p.playlist = vec![
            PlaylistEntry::from_url("https://example.com/a.mp3"),
            PlaylistEntry::from_url("https://example.com/b.mp3"),
            PlaylistEntry::from_url("https://example.com/c.mp3"),
        ];
        p.current_index = Some(0);
        assert_eq!(p.next_track_index(false), Some(1));
        assert_eq!(p.prev_track_index(), Some(2));

        p.current_index = Some(2);
        p.repeat = RepeatMode::Off;
        assert_eq!(p.next_track_index(false), None);
        assert_eq!(p.next_track_index(true), Some(0));

        p.repeat = RepeatMode::All;
        assert_eq!(p.next_track_index(false), Some(0));

        p.repeat = RepeatMode::One;
        assert_eq!(p.next_track_index(false), Some(2));
    }

    #[test]
    fn eq_presets_and_duration_formatting() {
        assert_eq!(format_mm_ss(0.0), "00:00");
        assert_eq!(format_mm_ss(125.9), "02:05");
        assert_eq!(format_mm_ss(3661.0), "01:01:01");

        let eq = EqSettings {
            bands_db: EqPreset::Rock.bands_db(),
            ..Default::default()
        };
        assert!(eq.bands_db[0] > 4.0);
        assert!(eq.bands_db[3] < -2.0);
    }

    #[test]
    fn video_fullscreen_toggles_and_restores_window_fullscreen_state() {
        let mut p = PlayerModule::new();
        let egui_ctx = egui::Context::default();
        assert!(!p.video_fullscreen);
        assert!(p.show_video);

        // Entering from windowed mode: shows video pane and remembers restore=false
        p.set_video_fullscreen(true, &egui_ctx);
        assert!(p.video_fullscreen);
        assert!(p.show_video);
        assert!(!p.fs_restore_window_fs);

        // Exiting returns to windowed state
        p.set_video_fullscreen(false, &egui_ctx);
        assert!(!p.video_fullscreen);
        assert!(!p.fullscreen);

        // Entering while program window is already fullscreen: remembers restore=true
        p.fullscreen = true;
        p.set_video_fullscreen(true, &egui_ctx);
        assert!(p.video_fullscreen);
        assert!(p.fs_restore_window_fs);

        p.set_video_fullscreen(false, &egui_ctx);
        assert!(!p.video_fullscreen);
        assert!(p.fullscreen);
    }

    #[test]
    fn player_prefs_backward_compat_empty_json() {
        let prefs: PlayerPrefs = serde_json::from_str("{}").expect("deserialize empty prefs");
        assert!(prefs.volume.is_none());
        assert!(prefs.show_video.is_none());
        assert!(prefs.vis_preset.is_none());
        assert!(prefs.vis_auto_cycle.is_none());
    }

    #[test]
    fn player_prefs_round_trip_preserves_150_percent_volume() {
        let original = PlayerPrefs {
            volume: Some(1.5),
            ..Default::default()
        };
        let json = serde_json::to_string(&original).expect("serialize player prefs");
        let loaded: PlayerPrefs = serde_json::from_str(&json).expect("deserialize player prefs");
        let clamped = loaded.volume.expect("volume present").clamp(0.0, 1.5);
        assert!((clamped - 1.5).abs() < 1e-6);
    }
}
