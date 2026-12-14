# OctoKing — Classic '98-Style Software Suite

**"One Brain. Many Tentacles."**

OctoKing is a lightweight, zero-bloat native desktop suite written in Rust and inspired by classic late-1990s software aesthetics. All applications live inside **one standalone executable** (`octoking.exe`), load lazily on demand, reuse one shared engine and retro widget library, and run **100% offline with zero telemetry, zero ads, and zero cloud dependencies**.

---

## Included Tentacles (10 Modules)

- **OctoKing Paint (`--module paint`)**
  - Classic pixel-editing canvas with 1x–8x nearest-neighbour zoom and pixel grid overlay.
  - Select (drag-move, corner resize handles with `Shift` aspect lock, Cut/Copy/Paste RGBA via system clipboard, `Paste from File...`), Pencil, Brush, Eraser, iterative scanline Fill Bucket, Airbrush/Spray, Eyedropper, Magnifier, Line, Rectangle, Rounded Rectangle, Ellipse, Polygon, and crisp embedded 8x8 pixel Bitmap Text.
  - `Ctrl+N` quick blank reset, `Ctrl+Shift+N` New Canvas Size presets (including `1080x1920 Shorts`), draggable canvas border resize handles (Crop/Pad or `Shift`-scale), 28-colour '98 palette, custom RGB editor, 25-step Undo/Redo, Image flip/rotate/invert/resize (Pixels or `%`, Bilinear/Nearest/Crop/Pad), and PNG / JPEG / BMP / GIF file I/O.
- **OctoKing Notepad (`--module notepad`)**
  - Multi-tab plain-text editor with fast startup and low memory use.
  - Per-tab Undo/Redo, Find & Replace (`Ctrl+F` / `Ctrl+H`), Go To Line (`Ctrl+G`), `F5` Time/Date stamp, Word Wrap, Monospace/Proportional toggle, UTF-8/BOM handling, Recent Files, and classic status bar (`Ln`, `Col`, chars, words).
- **OctoKing Search (`--module search`)**
  - Fast parallel local file scanner with live progress, Saveable Folder Index cache (`Build / Refresh Index`), and zero background daemon when closed.
  - Draggable & double-click auto-fit table columns, synchronized horizontal scrolling, right-click row context menu, **Open Location** action, and collapsible **Details** pane.
  - Filter by filename/wildcard/regex-lite, extension, **Kind** (`Images`, `Movies / Videos`, `Music / Audio`, `All Documents`, `PDFs`, `Docs`, `Spreadsheets`, `Archives`, `Code`, `Executables`), size, and modified date.
  - **Media & Video Property Intelligence (Pure Rust header probes)**: detects image & video resolution (`SD`, `HD`, `Full HD`, `4K`) and **Orientation / Style** (**Normal / Landscape** vs **Shorts / Vertical** vs **Square**), including 90°/270° rotated phone/Shorts MP4 tracks via ISO BMFF `tkhd` transformation matrices!
- **OctoKing Calc (`--module calculator`)**
  - Three modes: **Standard**, **Scientific** (Deg/Rad trig, powers, logs, `n!`, operator precedence with parentheses), and **Programmer** (`HEX`/`DEC`/`OCT`/`BIN` live simultaneous readouts, `QWORD`/`DWORD`/`WORD`/`BYTE`, bitwise ops).
  - Memory (`MC`/`MR`/`MS`/`M+`/`M-`), collapsible calculation History Tape, and full keyboard support.
- **OctoKing Explorer (`--module explorer`)**
  - Classic dual-pane file explorer with Quick Access, drive roots, subfolder tree, clickable breadcrumbs, editable address bar, live filter, and non-blocking async folder loading.
  - Virtualized Details table (draggable & double-click auto-fit `Name`, `Type`, `Kind`, `Size`, `Modified`, `Media / Info` columns, ASCII sort markers, lazy visible-row media resolution probing), Icon grid view, and toolbar **`Sort:`** dropdown + **`Asc ^`/`Desc v`** toggle across both Details and Icons views.
  - Multi-selection (`Ctrl+Click`, `Shift+Click`, `Ctrl+A`, and rubber-band marquee selection) plus click-and-drag **Move** (hold `Ctrl` to **Copy**) onto subfolder rows/tiles, sidebar Quick Access/Drives/Subfolders, or top Path breadcrumbs.
  - Collapsible Preview pane (8 KB text snippet, lazy 512 px image thumbnail, media resolution/aspect metadata), full file operations (Cut/Copy/Paste, `F2` Rename, New Folder, Delete confirmation), `Deep Search Here...` integration, and `Open in OctoKing ...` context-menu handoff to Notepad, Paint, Image Viewer, Sound Studio, Media Player, and Archive Manager.
- **OctoKing Media Player (`--module player`)**
  - Classic Winamp-inspired dark LCD deck (`MM:SS` / `-MM:SS`), live 16-bar Spectrum/Oscilloscope visualizer with peak caps, seek bar, volume (`0–150%`) + mute, playback speed (`0.5x–2.0x`), Shuffle/Repeat, 10-band Audio Equalizer with 9 presets, playlists (`.m3u`/`.m3u8`, folder scan, drag-and-drop), network streams (`http`/`https`/`rtsp`), playback history & recent files, embedded video playback with **Video Fullscreen (video only: `F`, `Video FS` button, or double-click video)** plus **App Window Fullscreen (`Shift+F`)**, Aspect Ratio, multiple audio & subtitle tracks (`.srt`/`.ass`), and a lazily initialized **Convert / Extract Audio** tool (`WAV`, `MP3`, `FLAC`, `OGG`, `MP4`).
  - Powered by an isolated, lazily loaded dynamic VideoLAN `libVLC` backend (`octoking-media`) with automatic built-in offline audio fallback (`octoking-audio`) when `libVLC` is absent — zero VLC overhead at startup.
- **Get Additional Programs (`--module programs`)**
  - Lightweight offline-friendly catalogue window introducing **PasteKing** (one-click desktop helper for Windows) and **SpeakKing** (free offline text-to-speech reader powered by Kokoro-82M for Windows, Mac & Linux), with quick links to download pages on GitHub and SourceForge, video guide, `dwbeck.com`, and clipboard link copy.
- **OctoKing Sound Studio (`--module sound`)**
  - Classic Sound Recorder & multi-layer audio studio powered by the shared `octoking-audio` engine (`cpal` + `symphonia` + `hound`).
  - Live microphone recording and playback with input/output device selectors, LED status indicator, peak VU meter, seekable time ruler, and zoomable multi-layer waveform timeline with mute/solo/pan/offset controls.
  - Selection editing (Trim, Delete, Silence) and built-in DSP effects (Speed / Pitch presets & custom factor, Reverse, Echo, Fade In/Out, Normalize, Amplify dB, Radio Filter), 40-step Undo/Redo, plus MP3/FLAC/OGG/M4A/AAC/WAV decoding and WAV (`i16` / `f32`) export.
- **OctoKing Image Viewer (`--module image-viewer`)**
  - Fast retro image viewer supporting PNG, JPEG, BMP, GIF, and WebP with parent-directory Prev/Next navigation (`Left`/`Right`, `Home`/`End`) and configurable `1–15s` Slideshow (`Space`).
  - Cursor-anchored mouse-wheel Zoom (`Fit`, `100%`, `200%`, `400%`) and click-drag Pan, non-destructive 90° CW/CCW Rotate, Flip H/V, interactive Crop mode, Brightness/Contrast LUT sliders, `Save As Copy...`, `Edit in Paint` handoff, and collapsible Info panel.
- **OctoKing Archive Manager (`--module archive`)**
  - Classic `.zip` archive browser, extractor, and creator with draggable/auto-fit sortable columns, live filter, checkboxes, and hover tooltips.
  - `Extract All...` and `Extract Selected...` with strict zip-slip path traversal protection, Quick View preview (`notepad`, `image-viewer`, or OS default), and `Create New ZIP...` staging mode with Stored/Fast/Normal/Best Deflate compression levels.

---

## Shared Suite Features

- **Genuine Lazy Loading**: Launching OctoKing or `--module notepad` constructs only the requested module; closed tentacles run `on_shutdown()` and release memory immediately.
- **Standalone Native Windows & Desktop Hub Mode**: Start Menu shortcuts and `--module <id>` launch clean standalone native OS windows with a slim utility strip (**Pin Top**, **Full Screen** / `F11`, **Credits**, **Desktop**). Launching `octoking.exe` with no arguments opens the Classic '98 **Desktop Hub** (featuring a **Full Screen** tray button & `F11` shortcut that remembers your fullscreen choice on restart, draggable persistent icons, rubber-band marquee multi-select + group drag, **Snap to Grid** / **Arrange Icons**, 8-direction internal window resizing, Windows-default creation-order taskbar with bring-to-front + right-click window menus, and a `^` Pop Out button), and `--in-desktop --module <id>` opens/forwards a tentacle inside an existing Desktop Hub via single-instance IPC (`octoking.ipc`).
- **Custom Desktop Shortcuts & Native Windows Icons**: Right-click the Desktop Hub (**Add to Desktop** -> `Add File / Program...`, `Link Existing Folder...`, `New Folder on Desktop...`) or drag-and-drop OS files/folders onto the desktop to pin custom shortcuts rendered with real extracted Windows icons. Folders always open inside **OctoKing Explorer**, while supported files open in their matching OctoKing tentacle.
- **Expandable Start Menu & Credits Window**: Resize the Start Menu from its top/right edges (with all categories including `Audio & Video` and right-aligned pushpin favourite icons), and freely drag, resize, or maximize the **Credits & About** window.
- **Pin to Top**: Keep OctoKing floating above other windows right from the utility strip or taskbar.
- **Multiple Simultaneous Internal Windows**: Move, resize, minimize, maximize, tile, pop out, and pin modules side by side on the classic desktop with rock-solid multi-window focus switching (clicking any window behind another brings it cleanly to front with isolated widget IDs and strict clipping).
- **Optional Isolated `media_engine\vlc\` Placement & LGPLv2.1+ Compliance**: `libVLC` loads dynamically only when Media Player is opened (never at suite startup). Place an optional runtime under `media_engine\vlc\` next to `octoking.exe` (or use an existing system VLC installation); user LGPLv2.1+ library replacement rights are preserved with full notices in `THIRD_PARTY_LICENSES.md` and `licenses/` (no VideoLAN endorsement implied).
- **Portable Mode**: Create an empty `portable.flag` file (or an `octoking_data/` folder) next to `octoking.exe` to keep all settings, recent files, and search indexes inside the app folder.

---

## Quick Start & CLI Flags

```text
octoking.exe                               Launch Classic '98 Desktop Hub
octoking.exe --module paint                Open OctoKing Paint in a standalone native window
octoking.exe --module notepad --open notes.txt
octoking.exe --module search               Open OctoKing Search in a standalone native window
octoking.exe --module calculator           Open OctoKing Calc in a standalone native window
octoking.exe --module explorer             Open OctoKing Explorer in a standalone native window
octoking.exe --module sound                Open OctoKing Sound Studio in a standalone native window
octoking.exe --module image-viewer         Open OctoKing Image Viewer in a standalone native window
octoking.exe --module archive              Open OctoKing Archive Manager in a standalone native window
octoking.exe --module player               Open OctoKing Media Player in a standalone native window
octoking.exe --module programs             Open Get Additional Programs in a standalone native window
octoking.exe --in-desktop --module notepad Open Notepad inside the Desktop Hub (IPC)
octoking.exe --new-instance                Start a separate Desktop Hub instance
octoking.exe --install-shortcuts           Create Start Menu "OctoKing" shortcuts
octoking.exe --desktop-shortcuts           Also place shortcuts on the Desktop
octoking.exe --uninstall-shortcuts         Remove OS shortcuts
octoking.exe --list-modules                Print registered modules
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for the exact `OctoModule` / `ServiceContext` / `ModuleCommand` interfaces and a step-by-step guide to adding new tentacles.

---

## Credits & Support

Created by **David William Beck** • Built with **Google Antigravity**

- Website: <https://www.dwbeck.com>
- PasteKing & SpeakKing: <https://www.dwbeck.com/blog/pasteking.html>
- Buy David a Coffee (PayPal): <https://www.paypal.me/dwbeck>

Licensed under the [MIT License](LICENSE). Third-party multimedia engine and crate notices are documented in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). Provided offline, as-is, with zero telemetry.
