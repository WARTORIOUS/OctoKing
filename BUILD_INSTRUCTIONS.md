# Build & Packaging Instructions — OctoKing

## Prerequisites

- **Rust toolchain** (`1.85+` stable recommended; verified with Rust `1.99.0` on `x86_64-pc-windows-msvc`)
- **Windows:** Visual Studio 2022 Build Tools (Desktop C++ workload / Windows SDK)
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Linux:** `pkg-config`, `libgtk-3-dev` (for `rfd`), `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libgl-dev`
- **Optional (Icons & Windows Installer):** Python 3.10+ (stdlib only) and Inno Setup 6 (`ISCC.exe`)

## Running & Testing

```powershell
# Run full automated test suite (all crates)
cargo test --workspace

# Run in debug mode (opens OctoKing Desktop Hub)
cargo run

# Run directly into a specific module (lazy loads ONLY that module)
cargo run -- --module paint
cargo run -- --module notepad --open "README.md"
cargo run -- --module search
cargo run -- --module calculator
```

## Release Build (Single Executable)

```powershell
cargo build --release
```

Output executable:
- Windows: `target\release\octoking.exe`
- macOS / Linux: `target/release/octoking`

Release profile (`Cargo.toml`) enables `opt-level = 3`, `lto = "thin"`, `strip = true`, and `codegen-units = 1`.

## Icons & Start Menu Installer (Windows)

```powershell
# 1. Regenerate multi-res pixel-art .ico and .png files into assets\icons\
python packaging\generate_icons.py

# 2. Build Windows Setup installer (Start Menu "OctoKing" shortcuts -> single octoking.exe)
& "ISCC.exe" packaging\octoking_setup.iss
```

Built-in OS shortcut CLI (also accessible in-app from Credits):
- `octoking.exe --install-shortcuts` (adds Start Menu folder; add `--desktop-shortcuts` for Desktop icons)
- `octoking.exe --uninstall-shortcuts`
