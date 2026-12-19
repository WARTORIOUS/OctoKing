use std::path::Path;

pub const AUDIO_EXTENSIONS: &[&str] = &[
    ".mp3", ".wav", ".flac", ".ogg", ".m4a", ".aac", ".wma", ".opus", ".m3u", ".m3u8",
];

/// Strip Windows extended-length path prefixes (`\\?\`, `\\?\UNC\`) and normalize `/` to `\`.
pub fn clean_windows_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.into_owned()
    };
    stripped.replace('/', r"\")
}

/// Build the per-user shell open command launching standalone OctoKing Media Player.
pub fn build_player_open_command(exe_path: &Path) -> String {
    format!(
        "\"{}\" --module player --open \"%1\"",
        clean_windows_path(exe_path)
    )
}

/// Resolve `<exe_dir>\assets\icons\player.ico,0` if present, else `<clean_exe>,0`.
pub fn resolve_player_icon_spec(exe_path: &Path) -> String {
    if let Some(dir) = exe_path.parent() {
        let ico = dir.join("assets").join("icons").join("player.ico");
        if ico.is_file() {
            return format!("{},0", clean_windows_path(&ico));
        }
    }
    format!("{},0", clean_windows_path(exe_path))
}

#[cfg(target_os = "windows")]
mod win {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use super::{build_player_open_command, resolve_player_icon_spec, AUDIO_EXTENSIONS};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const PROG_ID: &str = "OctoKing.MediaPlayer.Audio";
    const PROG_ID_KEY: &str = r"HKCU\Software\Classes\OctoKing.MediaPlayer.Audio";
    const APP_KEY: &str = r"HKCU\Software\Classes\Applications\octoking.exe";
    const CLIENT_KEY: &str = r"HKCU\Software\Clients\Media\OctoKing Media Player";
    const CAPS_KEY: &str = r"HKCU\Software\Clients\Media\OctoKing Media Player\Capabilities";
    const CAPS_KEY_REL: &str = r"Software\Clients\Media\OctoKing Media Player\Capabilities";
    const REG_APPS_KEY: &str = r"HKCU\Software\RegisteredApplications";
    const APP_DISPLAY_NAME: &str = "OctoKing Media Player";

    fn run_reg(args: &[&str]) -> Result<(), String> {
        let out = Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch reg.exe: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            Err(format!("reg.exe failed ({:?}): {detail}", out.status.code()))
        }
    }

    fn reg_add_default(key: &str, data: &str) -> Result<(), String> {
        run_reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", data, "/f"])
    }

    fn reg_add_value(key: &str, name: &str, data: &str) -> Result<(), String> {
        run_reg(&["add", key, "/v", name, "/t", "REG_SZ", "/d", data, "/f"])
    }

    fn reg_delete_key_ignore_missing(key: &str) {
        let _ = run_reg(&["delete", key, "/f"]);
    }

    fn reg_delete_value_ignore_missing(key: &str, name: &str) {
        let _ = run_reg(&["delete", key, "/v", name, "/f"]);
    }

    pub fn is_registered() -> bool {
        Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Classes\OctoKing.MediaPlayer.Audio\shell\open\command",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success())
    }

    pub fn register_default_music_player() -> Result<String, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Unable to locate current executable: {e}"))?;
        let cmd = build_player_open_command(&exe);
        let icon = resolve_player_icon_spec(&exe);

        // ProgID registration (per-user HKCU, no admin required)
        reg_add_default(PROG_ID_KEY, "OctoKing Media Player Audio")?;
        reg_add_default(&format!(r"{PROG_ID_KEY}\DefaultIcon"), &icon)?;
        reg_add_default(&format!(r"{PROG_ID_KEY}\shell\open\command"), &cmd)?;

        // Applications\octoking.exe registration
        reg_add_value(APP_KEY, "FriendlyAppName", APP_DISPLAY_NAME)?;
        reg_add_default(&format!(r"{APP_KEY}\shell\open\command"), &cmd)?;
        let supported_key = format!(r"{APP_KEY}\SupportedTypes");
        for ext in AUDIO_EXTENSIONS {
            reg_add_value(&supported_key, ext, "")?;
        }

        // OpenWithProgids per audio extension
        for ext in AUDIO_EXTENSIONS {
            let owp_key = format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids");
            reg_add_value(&owp_key, PROG_ID, "")?;
        }

        // Default Apps capabilities & RegisteredApplications entry
        reg_add_value(CAPS_KEY, "ApplicationName", APP_DISPLAY_NAME)?;
        reg_add_value(
            CAPS_KEY,
            "ApplicationDescription",
            "Classic '98-style standalone music & media player",
        )?;
        let file_assoc_key = format!(r"{CAPS_KEY}\FileAssociations");
        for ext in AUDIO_EXTENSIONS {
            reg_add_value(&file_assoc_key, ext, PROG_ID)?;
        }
        reg_add_value(REG_APPS_KEY, APP_DISPLAY_NAME, CAPS_KEY_REL)?;

        Ok(format!(
            "Registered OctoKing Media Player for {} audio/playlist types (per-user, no admin required).",
            AUDIO_EXTENSIONS.len()
        ))
    }

    pub fn unregister_default_music_player() -> Result<String, String> {
        reg_delete_key_ignore_missing(PROG_ID_KEY);
        reg_delete_key_ignore_missing(APP_KEY);
        reg_delete_key_ignore_missing(CLIENT_KEY);
        reg_delete_value_ignore_missing(REG_APPS_KEY, APP_DISPLAY_NAME);
        for ext in AUDIO_EXTENSIONS {
            let owp_key = format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids");
            reg_delete_value_ignore_missing(&owp_key, PROG_ID);
        }
        Ok("Removed OctoKing Media Player file association registration.".to_string())
    }

    pub fn open_default_apps_settings() -> Result<(), String> {
        Command::new("explorer")
            .arg("ms-settings:defaultapps")
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Default Apps settings: {e}"))
    }
}

#[cfg(target_os = "windows")]
pub use win::{
    is_registered, open_default_apps_settings, register_default_music_player,
    unregister_default_music_player,
};

#[cfg(not(target_os = "windows"))]
pub fn is_registered() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn register_default_music_player() -> Result<String, String> {
    Err("Default music player registration is currently supported on Windows only. On macOS or Linux, assign OctoKing in your system's Default Applications settings.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn unregister_default_music_player() -> Result<String, String> {
    Err("Default music player registration is currently supported on Windows only.".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn open_default_apps_settings() -> Result<(), String> {
    Err("Opening Windows Default Apps settings is only available on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn audio_extensions_are_unique_and_dotted() {
        let mut seen = HashSet::new();
        for &ext in AUDIO_EXTENSIONS {
            assert!(ext.starts_with('.'), "extension must start with dot: {ext}");
            assert_eq!(ext, ext.to_ascii_lowercase(), "extension must be lowercase: {ext}");
            assert!(seen.insert(ext), "duplicate extension: {ext}");
        }
        assert!(seen.contains(".mp3"));
        assert!(seen.contains(".flac"));
        assert!(seen.contains(".m3u8"));
    }

    #[test]
    fn clean_path_and_open_command_strip_verbatim_and_handle_spaces() {
        let p = Path::new(r"\\?\C:\Program Files\OctoKing Suite/octoking.exe");
        assert_eq!(
            clean_windows_path(p),
            r"C:\Program Files\OctoKing Suite\octoking.exe"
        );
        assert_eq!(
            build_player_open_command(p),
            r#""C:\Program Files\OctoKing Suite\octoking.exe" --module player --open "%1""#
        );

        let unc = Path::new(r"\\?\UNC\server\share\OctoKing\octoking.exe");
        assert_eq!(
            clean_windows_path(unc),
            r"\\server\share\OctoKing\octoking.exe"
        );
    }

    #[test]
    fn resolve_player_icon_spec_prefers_assets_ico_when_present() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("octoking_file_assoc_test_{nonce}"));
        let exe = temp_dir.join("octoking.exe");
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).expect("create temp dir");

        let fallback = resolve_player_icon_spec(&exe);
        assert_eq!(fallback, format!("{},0", clean_windows_path(&exe)));

        let ico_dir = temp_dir.join("assets").join("icons");
        fs::create_dir_all(&ico_dir).expect("create ico dir");
        let ico_path = ico_dir.join("player.ico");
        fs::write(&ico_path, b"stub").expect("write stub ico");

        let resolved = resolve_player_icon_spec(&exe);
        assert_eq!(resolved, format!("{},0", clean_windows_path(&ico_path)));

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
