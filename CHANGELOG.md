# Changelog — OctoKing

## v0.10.0 (2026-12-19)

### New Tentacle #16: OctoKing Reader (`crates/octoking-mod-reader/`, `--module reader`)
- **Embedded Verbatim *The Book of Jules* (`assets/book_of_jules.md`, 51,754 bytes)**: Included via `include_str!` and loaded automatically on open with `File -> Open Default: The Book of Jules` and a `Book of Jules` toolbar button to return anytime.
- **Zero-New-Crate Multi-Format Rich-Text Parser (`src/parser.rs`)**: Supports **Markdown** (`.md`/`.markdown`, split-paren heading joining, inline bold/italic/code, links & autolinks, blockquotes, fenced code blocks, lists, dividers), **Plain Text** (`.txt`/`.log`), pure-Rust **RTF** (`.rtf`), pure-Rust **HTML** (`.html`/`.htm` with entity decoding & script/style/head stripping), and **EPUB** (`.epub` via workspace `zip`), plus `find_matches` and `to_plain_text()` export.
- **4 Reading Themes & Classic '98 Reader UI (`src/themes.rs`, `src/lib.rs`)**: Added `Classic Paper` (default), `Warm Sepia`, `Midnight Ink`, and `Classic '98`; `File`/`View`/`Navigate`/`Help` menus; font size (`11–28pt`), **Line Spacing** (`Normal 1.0x` / `1.5x` / `Double 2.0x` for all text line heights), **New-Line / Paragraph Spacing** (`Normal 1.0x` / `1.5x` / `Double 2.0x` for explicit `\n` breaks, paragraph gaps, and heading spacing — available in both `View` menu and toolbar `Lines:` / `Para:` cycle buttons, shown in status bar as `L:`/`P:`), column width (`Narrow`/`Comfort`/`Wide`), and monospace body toggles; collapsible **Contents & Bookmarks** sidebar; **`Ctrl+F` Find in Book** bar with highlights & `N / M matches`; `egui::text::LayoutJob` typography with clickable links; foreground **About The Book of Jules & Memorial** archival modal (noting speculative philosophical writing and linking to archival PDF/web records); status bar (`title`, active chapter, word count & read time, scroll %, theme/font/spacing); and `"reader"` persistence (`#[serde(default)]`).
- **Live OpenGL QA Fix**: Caught and fixed a horizontal `egui::Frame` inheritance bug in `render_reader_page` by wrapping the inner page body in `ui.vertical(...)`, adding full-width quote/code frames, and guarding active TOC index at scroll offset `0.0`.
- **Core & Pixel-Art Icon**: Added `IconId::Reader`, CLI aliases (`book`, `ebook`, `book-reader`), updated `CliArgs::help_text()`, and generated matching open-book `assets/icons/reader.ico` (2,070 bytes) and `assets/icons/reader_64.png` (276 bytes).

### Media Player 150% Volume Sync Fix (`crates/octoking-media/`, `crates/octoking-mod-player/`)
- **Continuous `libVLC` Volume & Mute Sync (`vlc_backend.rs`)**: Dynamically loads optional `libvlc_audio_get_volume` / `libvlc_audio_get_mute`, adds pure testable `evaluate_volume_sync(...)` (`NotReady` / `NeedsApply` / `Synced`), arms sync on `open_path`, `open_url`, `play`, `set_volume`, `set_muted`, and `select_audio_track`, and continuously detects & corrects volume drift (`> 1`) or mute mismatch during `Buffering`/`Playing` (`st == 2 || st == 3`). Clamps visualizer analyzed gain to `0.0..=1.5`.
- **Track-Load Re-Apply & Native Backend Guards (`octoking-mod-player/src/lib.rs`, `native_backend.rs`)**: Explicitly re-applies `set_volume`, `set_muted`, `set_rate`, and `set_eq` right after `open_path`/`open_url` in `PlayerModule::play_index()`, with early-return no-op guards in `NativeAudioBackend` to avoid redundant audio stream restarts. Verified via unit tests (`volume_150_amplifies_buffer_and_persists_across_tracks`, `player_prefs_round_trip_preserves_150_percent_volume`, and `evaluate_volume_sync` cases).

### Tidy `OctoKing` Start Menu & Desktop Shortcut Folders (`packaging/octoking_setup.iss`, `src/shortcuts.rs`)
- **Inno Setup Installer**: Bumped to `0.10.0`, enabled program group selection (`DisableProgramGroupPage=no`, `AlwaysShowGroupOnReadyPage=yes`), added `[Dirs]` and `[UninstallDelete]` (`dirifempty`), added **OctoKing Reader** to `{group}`, and moved all 17 optional `{autodesktop}` shortcuts cleanly inside `{autodesktop}\OctoKing\`.
- **`--install-shortcuts` / `--uninstall-shortcuts`**: Extracted `windows_start_menu_dir` and `windows_desktop_folder` helpers placing Windows and Linux Desktop shortcuts inside `<Desktop>/OctoKing/` (while still cleaning up any legacy loose desktop shortcuts on uninstall), with unit tests in `src/shortcuts.rs`.

### Packaging & Verification
- `cargo test --workspace`: **170 / 170 tests passed** (`0` failed, `0` ignored): `octoking` (2), `octoking-audio` (5), `octoking-core` (5), `octoking-media` (14), `octoking-mod-archive` (3), `octoking-mod-calc` (5), `octoking-mod-chess` (8), `octoking-mod-explorer` (11), `octoking-mod-image-viewer` (6), `octoking-mod-minesweeper` (11), `octoking-mod-notepad` (4), `octoking-mod-paint` (12), `octoking-mod-player` (11), `octoking-mod-programs` (3), `octoking-mod-puzzles` (7), `octoking-mod-reader` (8), `octoking-mod-search` (14), `octoking-mod-solitaire` (6), `octoking-mod-sound` (6), `octoking-mod-sudoku` (12), `octoking-ui` (17).
- `cargo clippy -p octoking-mod-reader --all-targets --no-deps -- -D warnings`: **exit 0, 0 warnings**; `cargo clippy --workspace --all-targets --no-deps`: **exit 0, 0 errors**.
- Stripped release binary (`octoking.exe`): **16,910,336 bytes** (`16.13 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.10.0.exe`): **6,189,416 bytes** (`5.90 MiB`).
- Verified live OpenGL rendered UI across Standalone **OctoKing Reader** (*The Book of Jules*, TOC, quote cards, links, status bar) and the 16-icon **Desktop Hub** (including the open-book **OctoKing Reader** icon).

## v0.9.0 (2026-12-19)

### Desktop Hub Z-Order Fix & Window Polish (`crates/octoking-ui/src/shell.rs`)
- **Click-Behind-to-Front Z-Order Fix**: Replaced multi-window `sync_window_z_order` calls (which put every visible window into `egui`'s `wants_to_be_on_top` set with equal sort keys) with a `pending_move_to_top: VecDeque<u64>` queue flushed **at most one visible window per frame** after rendering both taskbar and windows. Verified via headless `egui::Context::run` (`0.31.1`) unit tests confirming clicking a window behind another brings it cleanly to the top of `Order::Middle` and clicking back returns focus.
- **Cleaner 4-Button Internal Window Titlebar**: Removed the internal `'T'` pin button (`pinned_internal`, `toggle_internal_pin`, `pin_rect`) from Desktop Hub internal windows for a clean classic `[ ^ | _ | □ | X ]` titlebar (`Pop Out`, `Minimize`, `Maximize`, `Close`). Taskbar OS-level **Pin Top** (`WindowLevel::AlwaysOnTop`) and Start Menu pushpins remain intact.
- **Window Management, Clamping, Start Menu & Icon Wrapping**: Added **Cascade Windows**, **Tile Windows**, and **Show Desktop (Minimize All)** to the Desktop right-click menu, **`Ctrl+Tab` / `Ctrl+Shift+Tab`** keyboard window cycling (in stable creation order), centralized `clamp_window_rect` keeping drag handles visible during drag/resize/viewport/F11 transitions, Start Menu dismissal (`Esc`, click outside, right-click desktop, opening Credits), and overlap-free desktop icon wrapping (`ICON_STEP_Y`).

### Real Audio-Reactive Analyzer (`crates/octoking-media/`)
- **Pure-Rust Radix-2 FFT + Waveform Analyzer (`src/analyzer.rs`, zero new crates)**: Added `AudioVisFrame`, `analyze_mono_window(samples, sample_rate)` (Hann-windowed radix-2 FFT mapped to 16 log-spaced bands `45 Hz`–`12000 Hz`, `-60..0 dB` normalization, peak-preserving 64-sample signed waveform, silence gate, and `(bass, mid, treble)` band energies), and `PrecomputedTrackAnalysis` with cancellable background decoding via `octoking_audio::load_audio_file` (~25 fps with linear interpolation).
- **Wired into Both Backends**: Extended `MediaBackend` with default `waveform_samples()` and `band_energies()` methods. Wired live PCM window analysis into `NativeAudioBackend` and cancellable background precomputation into `LibVlcBackend` (smoothly falling back only while decoding or on streams/unsupported containers; cleared immediately on `stop()`).

### Retro Audio-Reactive Visualizers & Default Music Player (`crates/octoking-mod-player/`)
- **6 Classic Retro Audio-Reactive Visualizers (`src/visualizers.rs`)**: Added `VisPreset` (`Neon Alchemy` default, `Bars & Waves`, `Cosmic Tunnel`, `Plasma Ribbons`, `OctoKing Pulse`, `Retro Oscilloscope`) with smooth 16-band spectrum + peak caps, 64-sample waveform, beat-transient pulse, ambient idle drift, cycle hotkey **`V`**, **`Auto-Cycle (30s)`**, and backward-compatible `PlayerPrefs` persistence (`#[serde(default)]`).
- **Stage & Fullscreen Visualizer Integration (`src/lib.rs`)**: Enabled `show_video: true` by default so **Neon Alchemy** renders immediately in the stage viewport; clears `video_texture` on track switch or stop so switching from video to audio immediately shows the visualizer; added `Vis: <Preset>` / `Fullscreen (F)` overlay controls, Fullscreen HUD `Vis:` + `Auto-Cycle` toggles, right-click `Visualization` submenu, and updated `Video & Visuals` menu labels.
- **Per-User Default Music Player Registration (`src/file_assoc.rs`)**: Added **`Tools -> Set as Default Music Player...`** modal registering `.mp3, .wav, .flac, .ogg, .m4a, .aac, .wma, .opus, .m3u, .m3u8` under per-user `HKCU` registry keys (no admin prompt required) pointing to standalone `octoking.exe --module player --open "%1"`, with `Register & Open Default Apps`, `Register Only`, and `Remove Registration` controls plus friendly non-Windows fallbacks. No trademark endorsement implied for Microsoft, Windows Media Player, VideoLAN, or Winamp.

### Packaging & Verification
- Bumped `Cargo.toml` and `packaging/octoking_setup.iss` to `0.9.0`.
- `cargo test --workspace`: **155 / 155 tests passed** (`0` failed): `octoking-audio` (5), `octoking-core` (5), `octoking-media` (10), `octoking-mod-archive` (3), `octoking-mod-calc` (5), `octoking-mod-chess` (8), `octoking-mod-explorer` (11), `octoking-mod-image-viewer` (6), `octoking-mod-minesweeper` (11), `octoking-mod-notepad` (4), `octoking-mod-paint` (12), `octoking-mod-player` (10), `octoking-mod-programs` (3), `octoking-mod-puzzles` (7), `octoking-mod-search` (14), `octoking-mod-solitaire` (6), `octoking-mod-sound` (6), `octoking-mod-sudoku` (12), `octoking-ui` (17).
- `cargo clippy -p octoking-ui -p octoking-media -p octoking-mod-player --all-targets --no-deps -- -D warnings`: **0 warnings, 0 errors**; `cargo clippy --workspace --all-targets --no-deps`: **exit 0, 0 errors** (pre-existing `crates/octoking-core/src/ipc.rs:72` lint noted).
- Stripped release binary (`octoking.exe`): **16,311,808 bytes** (`15.56 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.9.0.exe`): **6,059,239 bytes** (`5.78 MiB`).
- Verified live OpenGL rendered UI across Desktop Hub (`[ ^ | _ | □ | X ]` 4-button titlebar, no `'T'` button) and Standalone **OctoKing Media Player** (`Neon Alchemy` visualizer, `Vis:`/`Fullscreen (F)` controls, EQ, Playlist, `Tools` menu).

## v0.8.0 (2026-12-19)

### New Tentacle #15: OctoKing Chess (`crates/octoking-mod-chess/`, `--module chess`)
- **Open-Source Engine (`cozy-chess` `0.3.4`, MIT)**: Added full FIDE chess rules (castling, en passant, promotions, check, checkmate, stalemate, 50-move rule, insufficient material, threefold repetition), SAN move history, and an asynchronous background AI engine using tapered PeSTO Piece-Square Tables, iterative deepening Negamax + Alpha-Beta pruning, Quiescence search, MVV-LVA capture ordering, Zobrist Transposition Table, and a classic opening book.
- **5 Variable Difficulty Levels vs the Purple Octopus ("OctoKing")**: `Lv 1: Baby Squid (~600)`, `Lv 2: Casual Tentacle (~1000)`, `Lv 3: Clever Kraken (~1400)`, `Lv 4: Royal OctoKing (~1800)`, and `Lv 5: Deep Sea Master (~2100+)`, plus `2-Player Local` pass-and-play mode.
- **Expressive Animated Opponent & Crisp Custom Pieces**: Custom `egui::Painter` Staunton chess pieces (zero Unicode font glitches), 4 board themes (`Classic Walnut`, `Tournament Green`, `Retro Slate Blue`, `OctoKing Royal Purple`), animated crowned Purple Octopus portrait with mood expressions (`Idle`, `Thinking`, `HappyCapture`, `InCheck`, `Victorious`, `Defeated`, `Draw`) and playful speech bubble quips.
- **Gameplay, Modals & Persistence**: Drag-and-drop and click-to-move, legal-move dots & capture rings, Pawn Promotion picker, Game Over modal, Statistics modal, Engine Info modal (`Order::Foreground`), `Undo (Ctrl+Z)`, `Hint (H)`, `Flip`, `Copy FEN`, captured pieces & material advantage, and `"chess_prefs"` persistence.

### Core, Icons, Licensing & Packaging
- Added `IconId::Chess` (`chess.ico` / `chess_64.png`, CLI aliases `octochess`, `king-chess`), updated `THIRD_PARTY_LICENSES.md` (`cozy-chess` MIT), `README.md` (`15 Modules`), `ARCHITECTURE.md`, and `packaging/octoking_setup.iss` (Start Menu & optional Desktop shortcuts).
- `cargo test --workspace`: **135 / 135 tests passed** (`0` failed); `cargo clippy -p octoking-mod-chess --all-targets --no-deps -- -D warnings`: `0` warnings.
- Stripped release binary (`octoking.exe`): **16,137,728 bytes** (`15.39 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.8.0.exe`): **6,020,410 bytes** (`5.74 MiB`).
- Verified live OpenGL rendered UI across **OctoKing Chess** (board, Staunton pieces, animated Purple Octopus portrait & quip, unclipped `Copy FEN` & status bar) and the 15-icon **Desktop Hub**.

## v0.7.0 (2026-12-19)

### Four New Classic Games & Puzzles (14 Modules Total, `ModuleCategory::Games`)
- **OctoKing Minesweeper (`crates/octoking-mod-minesweeper/`, `--module minesweeper`)**: Classic mine-sweeping logic game with custom-painted 7-segment red LED counters (`-99` to `999`), clickable 3D smiley reset button (`Happy`, `Nervous`, `Cool`, `Dead`), first-click 3x3 safe generation, iterative flood-fill cascade, optional `?` marks, chording (middle-click, left+right, or clicking satisfied numbers), safe hint (`H`), `Beginner`/`Intermediate`/`Expert`/`Custom...` fields, foreground-ordered `Best Times` / `Custom Field` / `New Best Time!` modals, and persistent `"minesweeper_prefs"` settings.
- **OctoKing Solitaire (`crates/octoking-mod-solitaire/`, `--module solitaire`)**: Classic Klondike solitaire on a rich green baize felt table with procedural painted suits/pips/court emblems (zero Unicode suit glyphs), 6 selectable retro card backs, Draw 1 / Draw 3, Standard & Vegas scoring (with optional cumulative bankroll), deterministic SplitMix64 seeded Deals, drag-and-drop plus click/double-click/right-click auto-send, unlimited Undo (`Ctrl+Z`), smart pulsing-gold Hint (`H`), Auto-Complete, victory bouncing-card cascade, and persistent `"solitaire_prefs"` statistics.
- **OctoKing Sudoku (`crates/octoking-mod-sudoku/`, `--module sudoku`)**: Pure-Rust MRV bitmask solver and fast unique-solution generator (`count_solutions == 1`) across Easy/Medium/Hard/Expert plus deterministic Daily Puzzle (seeded from local date) and Custom Puzzle Entry (`Paste...`, `Validate & Play`). Features 3x3 pencil notes with auto-pruning, Auto-Fill Notes, toggleable peer/same-digit/conflict/mistake highlights, Smart Hint explanations (Naked/Hidden Singles & Reveal fallback), `P` pause curtain, Undo/Redo, clickable `1`–`9` remaining-count pad, and persistent `"sudoku_prefs"` statistics.
- **Tim's Puzzle Box (`crates/octoking-mod-puzzles/`, `--module puzzles`)**: 3-in-1 classic logic & riddle collection specially crafted for Tim:
  - **Picross / Nonograms**: 12 handcrafted color-reveal pixel-art puzzles (`5x5` and `10x10`) + random generator, bold 5-cell dividers, satisfied-line clue dimming, hover crosshairs, left-drag fill & right-drag painted `X` marks, Undo, Hint, Clear, and foreground Puzzle Picker.
  - **Codebreaker / Mastermind**: 4/5-peg modes, 6 colorblind-friendly labeled pegs (`R`, `G`, `B`, `Y`, `P`, `O`), 10 guesses, toggleable duplicates, duplicate-safe black/white scoring, and persistent stats.
  - **Tim's Riddle Vault**: 25 curated Logic/Wordplay/Lateral/Math riddles with category filter, normalized synonym-aware checker, 2-stage hints, Reveal Answer explanations, and `solved / 25` progress tracking.

### Core, Icons, Shell & Packaging
- Added `ModuleCategory::Games`, `IconId::{Minesweeper,Solitaire,Sudoku,Puzzles}`, CLI aliases (`mines`/`sweeper`, `klondike`/`cards`, `suduku`, `tim`/`tims-puzzles`/`riddles`/`nonogram`/`picross`/`mastermind`), 16x16 retro pixel-art sprites and `.ico`/`.png` assets, and Start Menu + optional Desktop `[Icons]` entries in `packaging/octoking_setup.iss`.
- Fixed Solitaire suit geometry/inverted pips, foundation slot opaque pre-blended fills, Jack emblem symmetry, and stock badge placement, and anchored Tim's Puzzle Box bottom status bar cleanly above the utility strip after live OpenGL visual QA.
- Bumped `Cargo.toml` and `packaging/octoking_setup.iss` to `0.7.0`.
- `cargo test --workspace`: **127 / 127 tests passed** (`0` failed); strict `cargo clippy -p octoking-mod-minesweeper -p octoking-mod-solitaire -p octoking-mod-sudoku -p octoking-mod-puzzles -p octoking-ui -p octoking --all-targets --no-deps -- -D warnings`: `0` warnings; workspace clippy: `0` errors.
- Stripped release binary (`octoking.exe`): **14,189,568 bytes** (`13.53 MiB`).
- Inno Setup installer (`OctoKing_Setup_v0.7.0.exe`): **5,896,937 bytes** (`5.62 MiB`).
- Verified live OpenGL rendered UI across Desktop Hub, Minesweeper, Solitaire, Sudoku, and Tim's Puzzle Box.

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
