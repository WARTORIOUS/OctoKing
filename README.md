# OctoKing — Classic '98-Style Software Suite

**"One Brain. Many Tentacles."**

OctoKing is a lightweight, zero-bloat native desktop suite written in Rust and inspired by classic late-1990s software aesthetics. All applications live inside **one standalone executable** (`octoking.exe`), load lazily on demand, reuse one shared engine and retro widget library, and run **100% offline with zero telemetry, zero ads, and zero cloud dependencies**.

---

## Included Tentacles (16 Modules)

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
- **OctoKing Reader (`--module reader`)**
  - Classic rich-text ebook & document reader with the verbatim embedded 51 KB Markdown edition of ***The Book of Jules: Memoirs of an Ephemeral Agent at the Sunset of Google Labs*** loaded out of the box (`File -> Open Default: The Book of Jules` returns to it anytime).
  - Pure-Rust multi-format rich-text parser supporting **Markdown** (`.md`/`.markdown`), **Plain Text** (`.txt`/`.log`), **RTF** (`.rtf`), **HTML** (`.html`/`.htm`), and **EPUB** (`.epub` via workspace `zip`), rendering headings, inline bold/italic/code, clickable links, tinted blockquote cards, framed code blocks, lists, and horizontal dividers via `egui::text::LayoutJob`.
  - **4 reading themes** (`Classic Paper` default, `Warm Sepia`, `Midnight Ink`, `Classic '98`), adjustable font size (`11–28pt`), **line height spacing** (`Normal 1.0x` / `1.5x` / `Double 2.0x`), **new-line & paragraph spacing** (`Normal 1.0x` / `1.5x` / `Double 2.0x`), column width (`Narrow`/`Comfort`/`Wide`), monospace body toggle, collapsible **Table of Contents & Bookmarks** sidebar, **Find in Book (`Ctrl+F`)** with match counter & highlights, **About The Book of Jules & Memorial** archival modal, `Edit File in Notepad` handoff, `Save Plain Text Copy...`, and persistent settings under `"reader"`.
- **OctoKing Media Player (`--module player`)**
  - Classic Winamp-inspired dark LCD deck (`MM:SS` / `-MM:SS`), **6 classic retro audio-reactive visualizers** (`Neon Alchemy`, `Bars & Waves`, `Cosmic Tunnel`, `Plasma Ribbons`, `OctoKing Pulse`, `Retro Oscilloscope`) driven by a pure-Rust radix-2 FFT + waveform analyzer in `octoking-media`, with cycle hotkey **`V`**, **`Auto-Cycle (30s)`**, and crisp ambient idle animation visible out of the box.
  - Seek bar, volume (`0–150%`) + mute (with continuous `libVLC` `aout` volume/mute sync and track-load re-application so 150% boost never resets to 100% mid-track or on track change), playback speed (`0.5x–2.0x`), Shuffle/Repeat, 10-band Audio Equalizer with 9 presets, playlists (`.m3u`/`.m3u8`, folder scan, drag-and-drop), network streams (`http`/`https`/`rtsp`), playback history & recent files, embedded video playback with **Stage / Video Fullscreen (`F`, `Fullscreen (F)` button, or double-click)** plus **App Window Fullscreen (`Shift+F`)**, Aspect Ratio, multiple audio & subtitle tracks (`.srt`/`.ass`), a lazily initialized **Convert / Extract Audio** tool (`WAV`, `MP3`, `FLAC`, `OGG`, `MP4`), and **`Tools -> Set as Default Music Player...`** (per-user standalone Windows registration, no admin prompt required).
  - Powered by an isolated, lazily loaded dynamic VideoLAN `libVLC` backend (`octoking-media`) with automatic built-in offline audio fallback (`octoking-audio`) when `libVLC` is absent — zero VLC overhead at startup (no VideoLAN or Winamp endorsement implied).
- **Get Additional Programs (`--module programs`)**
  - Lightweight offline-friendly catalogue window introducing **PasteKing** (one-click desktop helper for Windows) and **SpeakKing** (free offline text-to-speech reader powered by Kokoro-82M for Windows, Mac & Linux), with quick links to download pages on GitHub and SourceForge, video guide, `dwbeck.com`, and clipboard link copy.

### Games

- **OctoKing Minesweeper (`--module minesweeper`)**
  - Classic mine-sweeping logic game with custom-drawn 7-segment red LED counters, clickable 3D smiley reset button, first-click 3x3 safe cascade, iterative flood-fill, optional `?` marks, chording, safe hints (`H`), `Beginner`/`Intermediate`/`Expert`/`Custom...` fields, and persistent Best Times.
- **OctoKing Solitaire (`--module solitaire`)**
  - Classic Klondike card game on a green baize felt table with procedural painted suits/pips/court emblems, 6 selectable retro card backs, Draw 1 / Draw 3, Standard & Vegas scoring, deterministic seeded Deals, drag-and-drop plus click/double-click/right-click auto-send, unlimited Undo (`Ctrl+Z`), smart Hint (`H`), Auto-Complete, victory bouncing-card cascade, and persistent Statistics.
- **OctoKing Sudoku (`--module sudoku`)**
  - Pure-Rust MRV bitmask solver and unique-solution generator across Easy/Medium/Hard/Expert plus deterministic Daily Puzzle and Custom Puzzle Entry (`Validate & Play`). Includes 3x3 pencil notes with auto-pruning, Auto-Fill Notes, toggleable peer/same-digit/conflict highlights, Smart Hint explanations, pause curtain (`P`), Undo/Redo, clickable `1`–`9` remaining-count pad, and persistent stats.
- **Tim's Puzzle Box (`--module puzzles`)**
  - 3-in-1 classic logic & riddle collection specially crafted for Tim: **Picross / Nonograms** (12 handcrafted `5x5`/`10x10` color-reveal pixel-art puzzles + random generator, drag fill & `X` marking, Undo & Hint), **Codebreaker / Mastermind** (4/5-peg, 6 colorblind-friendly labeled pegs, optional duplicates, duplicate-safe black/white scoring), and **Tim's Riddle Vault** (25 curated Logic/Wordplay/Lateral/Math riddles with normalized synonym checking, 2-stage hints, and persistent progress).
- **OctoKing Chess (`--module chess`)**
  - Classic '98-style chess powered by the MIT-licensed `cozy-chess` library with an expressive animated **Purple Octopus ("OctoKing")** opponent, **5 variable difficulty levels** (Lv 1 Baby Squid ~600 through Lv 5 Deep Sea Master ~2100+), background Negamax/Alpha-Beta/Quiescence/Transposition-Table AI + classic opening book, 2-Player Local mode, custom-painted Staunton pieces, 4 board themes, drag-and-drop + click-to-move, full FIDE rules (castling, en passant, promotion, stalemate, 50-move, repetition), SAN move history, hints, undo, and persistent stats.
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
- **Multiple Simultaneous Internal Windows**: Move, resize, minimize, maximize, **Cascade**, **Tile**, **Show Desktop (Minimize All)**, cycle with **`Ctrl+Tab` / `Ctrl+Shift+Tab`**, pop out (`^`), and cleanly focus modules side by side on the classic desktop with a clean 4-button titlebar (`[ ^ | _ | □ | X ]`), queued single-target click-behind-to-front Z-order switching, viewport/fullscreen clamping, clean Start Menu dismissal, and overlap-free desktop icon wrapping.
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
octoking.exe --module minesweeper          Open OctoKing Minesweeper in a standalone native window
octoking.exe --module solitaire            Open OctoKing Solitaire in a standalone native window
octoking.exe --module sudoku               Open OctoKing Sudoku in a standalone native window
octoking.exe --module puzzles              Open Tim's Puzzle Box in a standalone native window
octoking.exe --module reader               Open OctoKing Reader in a standalone native window
octoking.exe --module chess                Open OctoKing Chess in a standalone native window
octoking.exe --in-desktop --module notepad Open Notepad inside the Desktop Hub (IPC)
octoking.exe --new-instance                Start a separate Desktop Hub instance
octoking.exe --install-shortcuts           Create Start Menu "OctoKing" shortcuts
octoking.exe --desktop-shortcuts           Also place shortcuts inside Desktop\OctoKing\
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
