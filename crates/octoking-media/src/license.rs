pub const THIRD_PARTY_NOTICE_SUMMARY: &str = "\
OctoKing Media Player Architecture & Licensing

1. Independent Multimedia Abstraction:
   OctoKing isolates playback inside `octoking-media` with an engine-agnostic trait.
   No VideoLAN code or binaries are statically linked into `octoking.exe`.

2. Dynamic libVLC Runtime Engine (Optional, LGPLv2.1+ / GPLv2+ Plugins):
   - When present in `<AppDir>\\media_engine\\vlc\\`, `OCTOKING_VLC_DIR`, or a system VLC install,
     `libvlc` / `libvlccore` are dynamically loaded at runtime ONLY when Media Player opens.
   - Core libVLC is licensed under LGPLv2.1 or later; upstream VLC plugin bundles include LGPLv2.1+
     and GPLv2+ modules (`licenses\\vlc\\COPYING.txt`, `licenses\\vlc\\AUTHORS.txt`).
   - User Replacement Rights: Drop a compatible `libvlc` build into `media_engine\\vlc\\` beside
     `octoking.exe` to upgrade or relink without modifying OctoKing itself.
   - Upstream VLC Sources: https://www.videolan.org/vlc/download-sources.html
   - Non-Endorsement: VideoLAN and VLC are trademarks of VideoLAN. OctoKing is independent software.

3. Built-In Fallback Audio Engine (MIT / Apache-2.0 / MPL-2.0):
   - Always compiled offline inside `octoking.exe` via `octoking-audio` (`cpal`, `hound`, `symphonia`)
     to play WAV, MP3, FLAC, OGG, M4A, and AAC even when libVLC is not installed.";

#[derive(Debug, Clone, Copy)]
pub struct ThirdPartyLicenseEntry {
    pub name: &'static str,
    pub license: &'static str,
    pub notes: &'static str,
}

pub const LICENSE_REGISTER: &[ThirdPartyLicenseEntry] = &[
    ThirdPartyLicenseEntry {
        name: "OctoKing Suite & octoking-media",
        license: "MIT License",
        notes: "Copyright (c) 2026 David William Beck. Offline desktop suite.",
    },
    ThirdPartyLicenseEntry {
        name: "VideoLAN libVLC (dynamic)",
        license: "LGPLv2.1+ (plugins mix LGPLv2.1+ & GPLv2+)",
        notes: "Loaded lazily via libloading; replaceable in media_engine/vlc/. See COPYING.txt.",
    },
    ThirdPartyLicenseEntry {
        name: "cpal & hound",
        license: "Apache-2.0",
        notes: "Lazy audio device I/O and WAV encoding/decoding.",
    },
    ThirdPartyLicenseEntry {
        name: "symphonia",
        license: "MPL-2.0",
        notes: "Pure-Rust decoding for MP3, FLAC, OGG/Vorbis, AAC/M4A, WAV.",
    },
    ThirdPartyLicenseEntry {
        name: "libloading",
        license: "ISC",
        notes: "Runtime dynamic library loader for libvlc / libvlccore.",
    },
];
