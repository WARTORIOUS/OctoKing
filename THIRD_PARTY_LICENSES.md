# Third-Party Software & License Register — Project OctoKing

OctoKing itself is licensed under the **MIT License** ([LICENSE](LICENSE)) by David William Beck.
Where optional external multimedia libraries are loaded at runtime or Rust crates are linked, their respective licenses, notices, and replacement rights apply.

---

## 1. Runtime Multimedia Engine: VideoLAN `libVLC` (Optional / Dynamic)

- **Component:** `libvlc` / `libvlccore` (verified against VideoLAN VLC **3.0.24**)
- **Loading Mechanism:** Dynamically loaded at runtime via `libloading` (`LoadLibrary` / `dlopen`) ONLY when `OctoKing Media Player` (`--module player`) initializes. Never loaded at OctoKing startup.
- **License:**
  - `libvlc` public API / core interface: **GNU Lesser General Public License v2.1 or later (LGPLv2.1+)**.
  - Full upstream VLC plugin set (`plugins\`, 360 modules in VLC 3.0.24): contains **LGPLv2.1+** and **GPLv2+** modules (codec, demux, access, filter, visualization, etc.). When distributing a bundled plugin folder (`media_engine\vlc\plugins\`), audit or prune GPL plugins if you require pure-LGPL redistribution, or distribute under GPLv2+ terms with full source offer.
- **Included Upstream Texts:**
  - [licenses/LGPL-2.1-NOTICE.txt](licenses/LGPL-2.1-NOTICE.txt)
  - [licenses/vlc/COPYING.txt](licenses/vlc/COPYING.txt) (upstream GPLv2 text shipped with VLC 3.0.24)
  - [licenses/vlc/AUTHORS.txt](licenses/vlc/AUTHORS.txt)
- **User Modification & Replacement Rights (LGPL Compliance):**
  Users may replace or upgrade the runtime `libvlc` binaries without recompiling `octoking.exe` by placing a compatible `libvlc` directory inside:
  - `<OctoKing App Folder>\media_engine\vlc\` (checked first, before `OCTOKING_VLC_DIR` or system installs), or removing it to run strictly with OctoKing's built-in MIT native audio engine (`octoking-audio`).
- **Corresponding Source Code:**
  Upstream VideoLAN VLC sources are published at <https://www.videolan.org/vlc/download-sources.html>.
- **Codec Patents & Protocol Notice:**
  Video/audio codec plugins (such as H.264/AVC, H.265/HEVC, AAC, MPEG-2/4) may be subject to regional third-party patent licensing depending on how and where binaries are redistributed.
- **Trademark Non-Endorsement:**
  "VLC" and "VideoLAN" are trademarks of the VideoLAN organization. OctoKing is an independent project and is neither affiliated with nor endorsed by VideoLAN.

---

## 2. Direct Rust Crate Dependencies (`Cargo.toml`)

All linked Rust crates use permissive open-source licenses (`MIT` / `Apache-2.0` / `MPL-2.0`):

| Crate | Purpose in OctoKing | Typical License |
| :--- | :--- | :--- |
| `eframe`, `egui` (`0.31`) | Cross-platform desktop UI & OpenGL viewport | `MIT OR Apache-2.0` |
| `serde`, `serde_json` (`1`) | Settings, playlist & index serialization | `MIT OR Apache-2.0` |
| `rfd` (`0.15`) | Native OS Open/Save file dialogs | `MIT` |
| `arboard` (`3`) | Cross-platform text & RGBA image clipboard | `MIT OR Apache-2.0` |
| `image` (`0.25`) | PNG, JPEG, BMP, GIF, WebP decoding & encoding | `MIT OR Apache-2.0` |
| `dirs` (`6`) | OS standard config & user folder paths | `MIT OR Apache-2.0` |
| `open` (`5`) | Cross-platform URL/file launcher | `MIT` |
| `chrono` (`0.4`) | Timestamps & clock display | `MIT OR Apache-2.0` |
| `cpal` (`0.15`) | Lazy native audio input/output streams | `Apache-2.0` |
| `hound` (`3.5`) | WAV reading & 16-bit/32-float export | `Apache-2.0` |
| `symphonia` (`0.5`) | Pure-Rust audio decode (MP3, FLAC, OGG, AAC/M4A, WAV) | `MPL-2.0` |
| `zip` (`2`) | Pure-Rust ZIP archive inspection & creation | `MIT` |
| `libloading` (`0.8`) | Runtime dynamic library loading (`libvlc`) | `ISC` |
| `cozy-chess` (`0.3`) | High-performance pure-Rust chess move generation & rules | `MIT` |
