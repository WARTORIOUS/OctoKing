# OctoKing Architecture & Module Guide ("One Brain. Many Tentacles.")

OctoKing is a modular Cargo workspace compiled into **one native standalone executable** (`octoking.exe`) using genuine lazy module instantiation. Every applet ("tentacle") is an independent Rust crate implementing `OctoModule` while sharing one engine, UI theme, service layer, and IPC pipeline.

## Workspace Layout

```
octoking/
├── Cargo.toml                      # Workspace + root binary `octoking`
├── src/
│   ├── main.rs                     # CLI routing, IPC handoff, registry setup, eframe launch
│   └── shortcuts.rs                # Cross-platform Start Menu & Desktop\OctoKing folder shortcut installer
├── crates/
│   ├── octoking-core/              # Central engine, OctoModule trait, ModuleRegistry, Services, CLI, IPC
│   ├── octoking-ui/                # Classic '98 theme, bevel widgets, pixel icons, Shell, Taskbar, Credits
│   ├── octoking-audio/             # Shared audio I/O, cpal device capture/playback, DSP, & multi-layer mixer
│   ├── octoking-media/             # Isolated multimedia engine abstraction (lazy dynamic libVLC + native fallback + lazy transcoder)
│   ├── octoking-mod-notepad/       # Multi-tab plain-text editor (id: "notepad")
│   ├── octoking-mod-paint/         # Classic pixel-editing canvas (id: "paint")
│   ├── octoking-mod-search/        # Parallel file search + index + pure-Rust media/Shorts probe (id: "search")
│   ├── octoking-mod-calc/          # Standard/Scientific/Programmer calculator (id: "calculator", alias "calc")
│   ├── octoking-mod-explorer/      # Dual-pane file explorer + async loader + live preview (id: "explorer")
│   ├── octoking-mod-sound/         # Waveform player, recorder, SFX DSP, & multi-layer mixer (id: "sound")
│   ├── octoking-mod-image-viewer/  # Image viewer with slideshow, zoom/pan, crop, & LUT controls (id: "image-viewer")
│   ├── octoking-mod-archive/       # ZIP archive browser, safe extractor, quick-view, & creator (id: "archive")
│   ├── octoking-mod-player/        # Winamp-inspired music & video player + EQ + playlists (id: "player")
│   ├── octoking-mod-programs/      # Get Additional Programs catalogue for PasteKing & SpeakKing (id: "programs")
│   ├── octoking-mod-minesweeper/   # Classic mine-sweeping logic game (id: "minesweeper")
│   ├── octoking-mod-solitaire/     # Classic Klondike card solitaire (id: "solitaire")
│   ├── octoking-mod-sudoku/        # 9x9 unique-solution Sudoku, daily & custom puzzles (id: "sudoku")
│   ├── octoking-mod-puzzles/       # Tim's Puzzle Box: Picross, Codebreaker & Riddle Vault (id: "puzzles")
│   ├── octoking-mod-chess/         # Classic chess via cozy-chess vs Purple Octopus AI (id: "chess")
│   └── octoking-mod-reader/        # Rich-text ebook & document reader + embedded Book of Jules (id: "reader")
├── assets/icons/                   # Original pixel-art multi-res .ico & .png icons
├── licenses/                       # Third-party license notices (LGPLv2.1+ notice & upstream VLC COPYING/AUTHORS)
└── packaging/
    ├── generate_icons.py           # Procedural icon generator
    ├── stage_vlc_runtime.ps1       # Stages isolated GUI-free media_engine/vlc/ runtime
    └── octoking_setup.iss          # Inno Setup installer creating tidy OctoKing Start Menu & optional Desktop folders
```

## Module Contract: Inputs & Outputs

Every tentacle implements `octoking_core::OctoModule` in `crates/octoking-core/src/module.rs`:

```rust
pub trait OctoModule: Send {
    fn meta(&self) -> ModuleMeta;
    fn on_init(&mut self, _ctx: &mut ServiceContext) {}
    fn on_open_file(&mut self, _path: &Path, _ctx: &mut ServiceContext) -> Result<(), String> { Ok(()) }
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext);
    fn on_shutdown(&mut self) {}
    fn has_unsaved_changes(&self) -> bool { false }
}
```

### Inputs to a Module (`&mut ServiceContext`)
`crates/octoking-core/src/services.rs` exposes shared OS and suite capabilities without duplicating dependencies across modules:
- **UI Context (`ctx.egui_ctx`)**: repaint requests, input state, fonts, and keyboard shortcuts.
- **Settings (`ctx.settings: SettingsStore`)**:
  - `data_dir()`: portable folder (`octoking_data/` when `portable.flag` or `octoking_data` sits beside `octoking.exe`) or user config directory (`dirs::config_dir()/OctoKing`).
  - `pinned_modules`, `theme_id`, `recent_files` (`add_recent_file`), and per-module typed JSON storage (`get_module_pref::<T>(id)` / `set_module_pref(id, &val)`), persisted via `ctx.settings.save()`.
- **Clipboard (`ClipboardService`, lazy-initialized on first use)**:
  - `clipboard_get_text()` / `clipboard_set_text(text)`
  - `clipboard_get_image_rgba()` / `clipboard_set_image_rgba(width, height, rgba)`
- **Native File Dialogues**:
  - `open_file(title, filters)`, `save_file(title, default_name, filters)`, `pick_folder(title)` (backed by `rfd`).

### Outputs from a Module (`ModuleCommand` & Notifications)
Instead of manipulating windows or processes directly, a module emits commands queued on `ServiceContext`:
- `ctx.push_command(ModuleCommand::OpenModule { module_id, file })` — e.g., Search opening an image in `"paint"` or text in `"notepad"` inside the same OctoKing process!
- `ctx.push_command(ModuleCommand::OpenPathExternal(path))` / `RevealInFolder(path)` / `OpenUrl(url)`
- `ctx.push_command(ModuleCommand::ShowCredits)` — opens the shared centred Credits & Settings window
- `ctx.push_command(ModuleCommand::SetTitle(title))` — updates the module's internal window title
- `ctx.notify_info(msg)` / `ctx.notify_warn(msg)` / `ctx.notify_error(msg)` — renders a taskbar toast without boilerplate
- `ctx.push_command(ModuleCommand::RequestClose)`

### Shared UI Chrome (`octoking-ui`)
All modules reuse the same retro '98 widget primitives in `crates/octoking-ui/src/widgets.rs` and `theme.rs`:
- `active_palette(ui.ctx())` (`ClassicTeal`, `ClassicSlate`, `RetroDark`)
- `bevel_frame_raised`, `bevel_frame_sunken`, `draw_bevel_rect`
- `classic_button`, `classic_button_sized`, `classic_toggle_button`
- `classic_menu_bar`, `classic_toolbar_strip`, `classic_status_bar`, `classic_status_pane`
- `classic_separator`, `classic_vertical_separator`

### Shared Audio Engine (`octoking-audio`)
Any tentacle can depend on `octoking-audio` (`crates/octoking-audio/`) to reuse hardware audio I/O, decoding/encoding, DSP effects, and multi-track mixing without duplicating `cpal`, `symphonia`, or `hound` dependencies:
- `buffer.rs` (`AudioBuffer`): interleaved `f32` PCM buffer with channel conversion (`to_mono`, `to_stereo`), resampling, peak calculation (`waveform_peaks`), and RMS/peak metering.
- `io.rs` (`load_audio_file`, `save_wav_i16`, `save_wav_f32`): decodes WAV, MP3, FLAC, OGG/Vorbis, M4A/AAC via `symphonia` and exports 16-bit PCM / 32-bit float WAV via `hound`.
- `device.rs` (`list_input_devices`, `list_output_devices`, `AudioRecorder`, `AudioPlayer`): lazy `cpal` device enumeration, background-thread recording/playback, pause/resume/seek, and atomic live peak/progress polling.
- `dsp.rs`: non-destructive buffer transforms (`change_speed`, `reverse`, `add_echo`, `fade_in`, `fade_out`, `normalize`, `amplify_db`, `radio_filter`, `trim`, `delete_range`, `silence_range`).
- `mixer.rs` (`AudioLayer`, `AudioProject`): multi-layer timeline with per-layer time offset, volume, stereo pan, mute/solo, and stereo `mixdown()`.

### Genuine Lazy Loading & Single-Instance IPC
1. **Lazy Registry**: `ModuleRegistry::register(meta, factory)` stores only static `ModuleMeta` and a lightweight closure `Box<dyn Fn() -> Box<dyn OctoModule> + Send + Sync>`. Launching OctoKing or `--module notepad` constructs ONLY the requested module (verified by `lazy_instantiation_leaves_other_modules_unloaded` in `octoking-core`).
2. **Shutdown Cleanup**: Closing an internal window calls `module.on_shutdown()` and drops `Box<dyn OctoModule>`, freeing undo buffers, GPU textures, or scan threads immediately.
3. **Single-Instance IPC**: When a second shortcut (e.g. `octoking.exe --module paint`) runs, `octoking_core::ipc::try_forward` connects to the active loopback port stored in `<data_dir>/octoking.ipc`, hands over the module + file request, and exits immediately unless `--new-instance` is passed.

---

## How to Add a New Tentacle (Step-by-Step)

1. **Create the crate** under `crates/octoking-mod-<name>/`:
   - Add `"crates/octoking-mod-<name>"` to `[workspace].members` in root `Cargo.toml`, and add `octoking-mod-<name> = { path = "crates/octoking-mod-<name>" }` to `[dependencies]`.
   - Reuse workspace crates (`octoking-core`, `octoking-ui`, `octoking-audio`, `egui`, `serde`, `serde_json`, `chrono`, `image`) rather than adding duplicate crates.
2. **Implement `OctoModule`**:
   - Define `pub struct MyModule { ... }` with `pub fn new() -> Self` doing **minimal work**; defer device/file initialization to `on_init` and drop heavy caches in `on_shutdown`.
   - Wire Help -> Credits to `ctx.push_command(ModuleCommand::ShowCredits)`.
   - Reuse `octoking_ui::widgets` and `active_palette(ui.ctx())` so your module automatically adapts to all themes.
3. **Add an Icon & Register the Factory**:
   - Optionally add an `IconId` variant in `crates/octoking-core/src/module.rs` + sprite in `crates/octoking-ui/src/icons.rs` and `packaging/generate_icons.py`.
   - Register `ModuleMeta` + closure `|| Box::new(MyModule::new())` in `build_registry()` inside `src/main.rs`.
4. **Update Installer & Tests**:
   - Add an `[Icons]` line pointing to `{app}\{#MyAppExeName}` with `Parameters: "--module <id>"` in `packaging/octoking_setup.iss` (`--install-shortcuts` picks it up automatically from `ModuleRegistry`!).
   - Add unit tests inside your crate and run `cargo test --workspace`.
