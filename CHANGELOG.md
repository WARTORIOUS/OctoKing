# Changelog — OctoKing

## v0.6.0 (2026-12-14)

### OctoKing Media Player (`crates/octoking-mod-player/`, `player`)
- **Video-Only Full Screen (`F`) vs App Window Full Screen (`Shift+F`)**: Separated true video full screen from full-screening the whole player window. Pressing `F`, clicking **`Video FS`** on the toolbar, clicking **`Video Fullscreen (F)`** inside the video pane, or double-clicking the video canvas now fills the entire screen with an edge-to-edge black video canvas and an auto-hiding `2.5s` HUD overlay (with Seek, Previous/Play/Pause/Next, Volume/Mute, Aspect Ratio cycle, and `Exit Full Screen (Esc)`), cleanly restoring the window's previous fullscreen state on exit or `Esc` without accidental exits when clicking HUD controls. Added a right-click context menu on the video canvas and unit tests covering fullscreen state transitions.

### Desktop Hub, Click-to-Front, Taskbar & Standalone Shell (`octoking-ui`, `src/main.rs`)
- **Persistent Desktop Hub Full Screen (`F11`)**: Added a **`Full Screen`** / **`Exit Full`** tray button on the taskbar, `Full Screen   F11` in the Desktop right-click menu, and `F11` keyboard toggle. Desktop fullscreen state is saved in `"desktop_fullscreen"` (and on exit) and applied cleanly at launch via `ViewportBuilder::with_fullscreen(true)`. Also added **`Full Screen`** (`F11`) to Standalone native app utility strips.
- **Click-to-Front & Windows-Default Taskbar (`shell.rs`)**: Tracked `active_window_id` cleanly so clicking any covered or background window (even when a tooltip was showing) brings it to front and activates it. Taskbar items now stay in stable left-to-right creation order (`win.id`) instead of jumping on Z-order changes, clicking any background, covered, minimized, or unfocused taskbar item always brings it to front first (only minimizing if already the active focused window), and right-clicking any taskbar item opens a classic window context menu (`Bring to Front`/`Restore`, `Minimize`, `Maximize`/`Restore Size`, `Pop Out to Native Window`, `Close`).

### New Tentacle: Get Additional Programs (`crates/octoking-mod-programs/`, `--module programs`)
- Added **Get Additional Programs** (module #10, `IconId::Programs` pixel art icon, Start Menu & optional Desktop shortcuts, aliases `get-programs`, `more`, `more-programs`, `additional`, `pasteking`, `speakking`) featuring a cleanly padded scrollable catalogue for **PasteKing** and **SpeakKing: Two Free, Offline Tools for Your Computer** with direct browser links to GitHub Releases, SourceForge, source repositories, PasteKing video tutorial, `dwbeck.com`, GitHub portfolio, YouTube, PayPal, and clipboard link copy.

### Packaging & Verification
- Bumped `Cargo.toml` and `packaging/octoking_setup.iss` to `0.6.0`.
- `cargo test --workspace`: **91 / 91 tests passed** (`0` failed); `cargo clippy` on modified crates (`-D warnings`): `0` warnings.
- Stripped release binary (`octoking.exe`): **13,117,440 bytes** (`12.51 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.6.0.exe`): **5,692,676 bytes** (`5.43 MiB`).
- Verified live OpenGL rendered UI across Standalone & Desktop **Get Additional Programs** and **Media Player** (`Video FS` / `Video Fullscreen (F)`).

## v0.5.0 (2026-12-12)

### Multi-Window Focus & Stability Fixes (`octoking-ui`, `explorer`, `archive`)
- **Click-Behind Window Focus & Z-Order (`shell.rs`)**: Added pre-pass geometric hit-testing (`topmost_window_at`) on pointer press respecting `Order::Foreground`/`Tooltip`/`Debug` layers so clicking any window behind the active window reliably brings it to front. Added deterministic `sync_window_z_order`, `.constrain(false)` + outer `ui.set_clip_rect(local_rect)` to prevent overflowing child widgets from stealing clicks, and per-window `UiBuilder::id_salt(("octo_win_body", win_id))` isolation with guaranteed positive content bounds.
- **Modal & Drag-State Hardening (`explorer`, `archive`)**: Replaced unwrap-based drag confirmation handling in Explorer with `if let Some(pending)`, and scoped per-instance `egui::Window` / `Area` IDs in Explorer and Archive Manager so multiple open windows never collide.

### Isolated Multimedia Engine (`crates/octoking-media/`)
- **Engine-Agnostic Abstraction (`MediaBackend`)**: Keeps `libVLC` completely isolated from `octoking-core` and `octoking-ui`, preserving freedom to swap or add backends later.
- **Lazy Dynamic `libVLC` Loader (`vlc_backend.rs`)**: Dynamically loads VideoLAN `libVLC` via `libloading` (`<AppDir>\media_engine\vlc`, `OCTOKING_VLC_DIR`, or OS VLC install) ONLY when OctoKing Media Player opens—zero VLC startup cost otherwise. Includes safe `RV32`/`BGRA`->`RGBA` embedded video frame callbacks, 10-band equalizer, audio/subtitle tracks, network stream support, and automatic offline fallback (`native_backend.rs` via `octoking-audio`) when `libVLC` is absent.
- **Playlists & Lazy Conversion (`playlist.rs`, `transcode.rs`, `license.rs`)**: Added `.m3u`/`.m3u8` playlist I/O, a lazily initialized background media transcoder (`WAV`, `MP3`, `FLAC`, `OGG`, `MP4`), and a third-party license register.

### OctoKing Media Player (`crates/octoking-mod-player/`, `--module player`)
- **Winamp-Inspired Media Deck & Video Player**: Dark retro LCD (`MM:SS` / `-MM:SS`), live 16-bar Spectrum/Oscilloscope visualizer with peak caps, seek bar, volume (`0–150%`) + mute, playback speed (`0.5x–2.0x`), Shuffle/Repeat, 10-band EQ + 9 presets, drag-and-drop playlists + folder scan + playback history, network URL stream modal, embedded video viewport with Fullscreen (`F`), Aspect Ratio, multiple audio/subtitle tracks + `.srt`/`.ass` loading, lazy `Convert / Extract Audio...` modal, `Media Engine & Licenses...` modal, and Explorer context-menu handoff (`Open in OctoKing Media Player`; CLI aliases `media`, `music`, `media-player`, `winamp`).

### Licensing, Distribution & Verification
- Added [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md), [`licenses/LGPL-2.1-NOTICE.txt`](licenses/LGPL-2.1-NOTICE.txt), upstream VLC [`COPYING.txt`](licenses/vlc/COPYING.txt) & [`AUTHORS.txt`](licenses/vlc/AUTHORS.txt), and [`packaging/stage_vlc_runtime.ps1`](packaging/stage_vlc_runtime.ps1) (preserving LGPLv2.1+ replacement rights via `media_engine\vlc\` without VideoLAN endorsement or Qt GUI bloat).
- Bumped `Cargo.toml` and `packaging/octoking_setup.iss` to `0.5.0`.
- `cargo test --workspace`: **85 / 85 tests passed** (`0` failed); `cargo clippy --workspace --all-targets --no-deps`: exit code `0`.
- Stripped release binary (`octoking.exe`): **12,974,592 bytes** (`12.37 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.5.0.exe`): **5,660,787 bytes** (`5.40 MiB`).
- Verified live OpenGL rendered UI across the Classic '98 Desktop Hub and Standalone OctoKing Media Player.

## v0.4.0 (2026-12-12)

### Desktop Hub, Start Menu & Credits (`octoking-ui`)
- **Start Menu Polish & Resize (`shell.rs`)**: Fixed right-edge clipping of pinned favourite buttons by reserving explicit pin width + scrollbar gutter, replaced `[Pin]` text with a custom `24x24` `egui::Painter` pushpin bevel icon button (tilted muted grey when unpinned, upright green/gold when pinned), dynamically rendered all non-empty `ModuleCategory::ALL` tabs (including `Audio & Video`), and added Top/Right/Top-Right Start Menu resizing persisted in `"desktop_start_size"`.
- **Expandable Credits & About (`common.rs`, `credits.rs`, `standalone.rs`)**: Made the Credits & About dialog draggable, 8-edge/corner resizable (with bottom-right grip and titlebar Maximize/Restore button), and internally scrollable (`ScrollArea::vertical()`) so nothing clips at any size.
- **Custom Desktop Shortcuts & Real Windows Icons (`win_icon.rs`, `shell.rs`)**: Added `CustomDesktopItem` (`"desktop_custom_items"`) with Desktop right-click **Add to Desktop >** (`Add File / Program...`, `Link Existing Folder...`, `New Folder on Desktop...`), OS drag-and-drop pinning, **Arrange Icons**, and **Snap to Grid** (`"desktop_snap_to_grid"`). Added lazy native Win32 32x32 RGBA icon extraction (`SHGetFileInfoW` + `GetIconInfo`/`GetDIBits` with `hbmMask` alpha handling and OctoKing pixel fallbacks). Custom folders always launch inside **OctoKing Explorer**; supported files open in OctoKing modules.
- **Rubber-Band Marquee Multi-Select & Group Drag (`shell.rs`)**: Upgraded desktop selection to `HashSet<String>` with empty-background navy marquee drag selection, `Ctrl+Click` toggle, relative-offset-preserving multi-icon group drag + grid snapping, and `Enter`/`Delete` keyboard actions.

### OctoKing Explorer (`explorer`)
- **File Type Sorting & Toolbar Sort (`ops.rs`, `lib.rs`)**: Added `SortColumn::FileType` (lowercase extension sort with Name tie-breaker and `folders_first` support), a `Type` column in the 6-column Details layout (backward-compatible with legacy 5-column `"col_widths"` prefs), and a toolbar **`Sort:`** dropdown + **`Asc ^`/`Desc v`** toggle working in both Details and Icons views.
- **Multi-Select & Click-and-Drag Move / Copy (`lib.rs`, `ops.rs`)**: Added `Ctrl+Click`, `Shift+Click`, `Ctrl+A`, and rubber-band marquee multi-selection, plus >6px click-and-drag Move (hold `Ctrl` to Copy) onto right-pane subfolders, sidebar Quick Access/Drives/Subfolders, and top Path breadcrumbs with `can_drop_into` safety checks, target highlights, and an `Order::Tooltip` drag badge.

### Packaging & Verification
- Bumped `Cargo.toml` and `packaging/octoking_setup.iss` to `0.4.0`.
- `cargo test --workspace`: **77 / 77 tests passed** (`0` failed) across `octoking-audio` (5), `octoking-core` (5), `octoking-mod-archive` (3), `octoking-mod-calc` (5), `octoking-mod-explorer` (11), `octoking-mod-image-viewer` (6), `octoking-mod-notepad` (4), `octoking-mod-paint` (12), `octoking-mod-search` (14), `octoking-mod-sound` (6), and `octoking-ui` (6).
- `cargo clippy --workspace --all-targets --no-deps`: exit code `0`.
- Stripped release binary (`octoking.exe`): **12,410,368 bytes** (`11.84 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.4.0.exe`): **5,542,360 bytes** (`5.29 MiB`).
- Verified live OpenGL rendered UI across Desktop Hub, Start Menu (with pushpin buttons and `Audio & Video`), and Standalone Explorer (`Sort:` toolbar and `Type` column).

## v0.3.0 (2026-12-12)

### Shared Audio Library (`octoking-audio`)
- Added `crates/octoking-audio/` (`buffer`, `io`, `device`, `dsp`, `mixer`) as a reusable workspace library so any tentacle can decode WAV/MP3/FLAC/OGG/M4A/AAC (`symphonia`), export 16-bit/32-bit WAV (`hound`), enumerate & drive `cpal` input/output devices lazily on background threads, apply non-destructive DSP effects, and mix multi-layer projects without duplicating audio dependencies.

### Four New Tentacles (8 Modules Total)
- **OctoKing Explorer (`explorer`)**: Dual-pane classic file explorer with non-blocking async directory loading (`mpsc` + `AtomicBool` cancel), Quick Access, Windows/Unix drive roots, subfolder tree, clickable breadcrumbs, editable address bar, live filter, Details/Icons view toggle, lazy visible-row media resolution probing, collapsible Preview pane (8 KB text snippet, 512 px background image thumbnail, media resolution/aspect metadata), Cut/Copy/Paste with collision-safe `name (Copy).ext`, `F2` Rename, New Folder, Delete confirmation, `Deep Search Here...`, and `Open in OctoKing ...` context-menu integration.
- **OctoKing Sound Studio (`sound`)**: Retro Sound Recorder & multi-layer audio studio with live mic capture & playback, input/output device selectors, LED status & peak VU meter, seekable time ruler, zoomable multi-layer waveform timeline (mute/solo/pan/offset), selection editing (Trim, Delete, Silence), DSP effects (Speed/Pitch presets & custom factor, Reverse, Echo + Echo Settings, Fade In/Out, Normalize, `+3dB`/`-3dB`, Warm Radio Filter), 40-step Undo/Redo, and WAV (`i16`/`f32`) export.
- **OctoKing Image Viewer (`image-viewer`)**: Fast image viewer (PNG, JPEG, BMP, GIF, WebP) with sorted sibling Prev/Next (`Left`/`Right`, `Home`/`End`), configurable `1–15s` Slideshow (`Space`), cursor-anchored mouse-wheel Zoom & click-drag Pan, non-destructive 90° CW/CCW Rotate, Flip H/V, interactive Crop mode, Brightness/Contrast LUT sliders, `Save As Copy...`, `Edit in Paint`, `Open Location`, and collapsible Info panel.
- **OctoKing Archive Manager (`archive`)**: Classic `.zip` browser, extractor, and creator with draggable/auto-fit sortable columns (`Name`, `Uncompressed`, `Compressed`, `Ratio`, `Modified`), live filter, checkboxes, strict zip-slip path traversal protection on `Extract All...`/`Extract Selected...`, Quick View preview (`notepad`, `image-viewer`, or OS default), and `Create New ZIP...` staging mode with Stored/Fast/Normal/Best Deflate compression.

### Packaging & Polish
- Updated `Cargo.toml` and `packaging/octoking_setup.iss` to `0.3.0` with Start Menu and optional Desktop shortcuts + `.ico` assets for all 8 tentacles.
- Fixed UI layout & wrapping polish across Explorer (vertical sidebar layout & status reserve), Sound Studio (split DSP toolbar strips & status bevel reserve), and Image Viewer (per-button toolbar enable states & Info panel right-border alignment).

### Verification
- `cargo test --workspace`: **67 / 67 tests passed** (`0` failed) across `octoking-audio` (5), `octoking-core` (5), `octoking-mod-archive` (3), `octoking-mod-calc` (5), `octoking-mod-explorer` (7), `octoking-mod-image-viewer` (6), `octoking-mod-notepad` (4), `octoking-mod-paint` (12), `octoking-mod-search` (14), and `octoking-mod-sound` (6).
- Stripped release binary (`octoking.exe`): **12,153,344 bytes** (`11.59 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.3.0.exe`): **5,489,899 bytes** (`5.24 MiB`).
- Verified live OpenGL rendered UI across Desktop Hub and Standalone Explorer, Sound Studio, Image Viewer, and Archive Manager windows.

## v0.2.0 (2026-12-12)

### Core & Desktop Shell (`octoking-core`, `octoking-ui`, `octoking`)
- **Standalone Native OS Window Mode vs Desktop Hub (`--in-desktop`)**:
  - Launching `octoking.exe --module <id>` (or `--open <file>`) now opens a clean independent native OS window (`StandaloneShell`) with a per-module 64x64 taskbar/window icon and a slim 26px bottom utility strip (**Pin Top**, **Credits**, **Desktop**), eliminating duplicated inner Win98 titlebars.
  - Launching `octoking.exe` with no arguments opens/focuses the Classic '98 Desktop Hub (`OctoShell`); pass `--in-desktop --module <id>` to launch or forward a tentacle inside the Desktop Hub via single-instance IPC.
  - Added a `^` **Pop Out** button to internal Desktop Hub window titlebars to spawn a standalone native OS window.
- **Classic '98 Desktop Hub Upgrades**:
  - Fixed doubled desktop icon text by rendering dedicated shadow and foreground text galleys.
  - Made desktop icons draggable and persisted their positions in settings (`"desktop_icons"`), plus an **"Arrange Icons"** desktop context menu option.
  - Upgraded internal windows with 8-direction resize edges/corners, a bottom-right diagonal grip, and fixed popup/modal Z-order handling (`Order::Foreground`).
- **Windows `reveal_in_folder` Fix**: Normalized slashes, stripped `\\?\` / `\\?\UNC\` extended prefixes, and passed properly formatted `/select,"..."` arguments to `explorer.exe`.

### Tentacle Polish
- **OctoKing Paint (`paint`)**:
  - `File -> New` (`Ctrl+N`) immediately resets to a blank canvas at the current size (undoable); `File -> New Canvas Size...` (`Ctrl+Shift+N`) opens the preset/dimensions dialog (`320x240` through `1920x1080` and `1080x1920 Shorts`).
  - Added interactive 7x7 navy canvas border resize handles (Right-Middle, Bottom-Middle, Bottom-Right) supporting Crop/Pad or `Shift`-drag Bilinear scaling.
  - Added 7x7 corner resize handles on floating selections (`Shift` for aspect-ratio lock), `Edit -> Paste from File...`, and upgraded `Image -> Resize / Stretch...` with Pixels/`%` toggle, Keep Aspect Ratio, and Bilinear / Nearest / Crop/Pad modes.
  - Anchored dialogs (`New Canvas`, `Resize / Stretch`, `Edit Colors`) centered in `Order::Foreground` with `Enter`/`Esc` keyboard support.
- **OctoKing Search (`search`)**:
  - Added draggable column splitters, double-click auto-fit column widths, synchronized horizontal header/body scrolling, and truncated cell tooltips.
  - Added full right-click row context menu (**Open**, **Open in OctoKing Notepad/Paint**, **Open File Location**, **Copy Full Path**, **Copy Filename**, **Copy Folder Path**, **Toggle Details Pane**).
  - Renamed `"Reveal Folder"` to `"Open Location"` (with path existence checks) and added a collapsible **`Details`** pane with a vertical resize splitter showing full metadata and media resolution/orientation details.

### Verification
- `cargo test --workspace`: **39 / 39 tests passed** (`0` failed, `0` warnings).
- Stripped release binary (`octoking.exe`): **7,470,592 bytes** (`7.12 MiB`).
- Verified live OpenGL rendered UI across Desktop Hub and Standalone Paint, Notepad, Search, and Calc windows.

## v0.1.0 (Stage 1 Release — 2026-12-12)

### Core Architecture ("One Brain. Many Tentacles.")
- Built single-executable Cargo workspace (`octoking.exe`, 6.92 MiB stripped release binary) with `octoking-core` and `octoking-ui`.
- Implemented genuine lazy module registration (`ModuleRegistry` + `OctoModule` trait) and clean `on_shutdown()` resource disposal.
- Implemented cross-platform single-instance loopback IPC (`octoking.ipc`) so launching Start Menu or file shortcuts opens tentacles inside the existing OctoKing window (`~71–82 ms` handoff).
- Added built-in cross-platform shortcut installer (`--install-shortcuts`, `--uninstall-shortcuts`) and Windows Inno Setup installer (`packaging/octoking_setup.iss`).
- Added Classic '98 desktop shell with overlapping movable/resizable internal windows, Start launcher with search & pinned favourites, OS-level **Pin Top** toggle, theme presets, and centred **Credits** dialog (`www.dwbeck.com`, `dwbeck.com/blog/pasteking.html`, `paypal.me/dwbeck`).

### Stage 1 Tentacles
- **OctoKing Paint (`paint`)**: RGBA canvas, 1x–8x nearest-neighbour zoom, grid, rectangular Select (drag-move + RGBA clipboard Copy/Paste), Pencil, Brush, Eraser, iterative scanline Fill Bucket, Airbrush, Eyedropper, Magnifier, Line/Rect/RoundedRect/Ellipse/Polygon, embedded 8x8 Bitmap Text, 25-step Undo/Redo, 28-colour palette, PNG/JPEG/BMP/GIF I/O.
- **OctoKing Notepad (`notepad`)**: Multi-tab editor, per-tab Undo/Redo, Find & Replace, Go To Line, `F5` Time/Date, Word Wrap, font switching, UTF-8/BOM handling, Recent Files, recessed status bar.
- **OctoKing Search (`search`)**: Multi-threaded parallel file scanner + saveable local JSON folder index cache, wildcard/substring/regex-lite matching, extension + Kind filters, size/date filters, and pure-Rust header probing (`PNG`, `BMP`, `GIF`, `JPEG` + EXIF orientation, `WebP`, `AVI`, `MKV`/`WebM`, `MP4`/`MOV`/`M4V` including `tkhd` 3x3 rotation matrix detection for vertical Shorts vs landscape videos).
- **OctoKing Calc (`calculator`)**: Standard, Scientific (Deg/Rad, trig, logs, factorial, parentheses precedence), and Programmer (`HEX`/`DEC`/`OCT`/`BIN`, word width, bitwise ops) modes, memory functions, and collapsible History Tape.

### Verification
- `cargo test --workspace`: **30 / 30 tests passed** (`0` failed).
- Verified genuine OpenGL rendered UI across Desktop, Paint, Notepad, Search, and Calc screenshots.
