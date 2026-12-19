use std::path::{Path, PathBuf};

use octoking_core::ModuleMeta;

#[derive(Debug, Clone)]
struct ShortcutEntry {
    file_stem: String,
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    display_name: String,
    args: String,
    icon_id: String,
    description: String,
}

fn build_entries(modules: &[ModuleMeta]) -> Vec<ShortcutEntry> {
    let mut entries = vec![ShortcutEntry {
        file_stem: "OctoKing".to_string(),
        display_name: "OctoKing".to_string(),
        args: String::new(),
        icon_id: "octopus".to_string(),
        description: "OctoKing Classic '98-Style Software Suite".to_string(),
    }];

    for m in modules {
        entries.push(ShortcutEntry {
            file_stem: m.name.to_string(),
            display_name: m.name.to_string(),
            args: format!("--module {}", m.id),
            icon_id: m.id.to_string(),
            description: m.description.to_string(),
        });
    }
    entries
}

fn find_icon_file(exe_dir: &Path, icon_id: &str, ext: &str) -> Option<PathBuf> {
    let candidates = [
        exe_dir.join("assets").join("icons").join(format!("{icon_id}.{ext}")),
        PathBuf::from("assets").join("icons").join(format!("{icon_id}.{ext}")),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

pub fn install_shortcuts(modules: &[ModuleMeta], include_desktop: bool) -> Result<usize, String> {
    let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new("."));
    let entries = build_entries(modules);

    #[cfg(target_os = "windows")]
    {
        install_windows_shortcuts(&exe_path, exe_dir, &entries, include_desktop)
    }

    #[cfg(target_os = "linux")]
    {
        install_linux_shortcuts(&exe_path, exe_dir, &entries, include_desktop)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (exe_dir, include_desktop);
        install_macos_shortcuts(&exe_path, &entries)
    }
}

pub fn uninstall_shortcuts(modules: &[ModuleMeta]) -> Result<usize, String> {
    let entries = build_entries(modules);

    #[cfg(target_os = "windows")]
    {
        uninstall_windows_shortcuts(&entries)
    }

    #[cfg(target_os = "linux")]
    {
        uninstall_linux_shortcuts(&entries)
    }

    #[cfg(target_os = "macos")]
    {
        uninstall_macos_shortcuts(&entries)
    }
}

const SHORTCUT_FOLDER_NAME: &str = "OctoKing";

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn windows_start_menu_dir(appdata: &Path) -> PathBuf {
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(SHORTCUT_FOLDER_NAME)
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux", test)), allow(dead_code))]
fn windows_desktop_folder(desktop: &Path) -> PathBuf {
    desktop.join(SHORTCUT_FOLDER_NAME)
}

#[cfg(target_os = "windows")]
fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

#[cfg(target_os = "windows")]
fn install_windows_shortcuts(
    exe_path: &Path,
    exe_dir: &Path,
    entries: &[ShortcutEntry],
    include_desktop: bool,
) -> Result<usize, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "APPDATA environment variable is not set".to_string())?;
    let start_menu_dir = windows_start_menu_dir(&appdata);
    std::fs::create_dir_all(&start_menu_dir).map_err(|e| e.to_string())?;

    let mut script = String::from("$ws = New-Object -ComObject WScript.Shell\n");
    let mut created = 0usize;

    let desktop_dir = if include_desktop {
        match dirs::desktop_dir() {
            Some(desktop) => {
                let folder = windows_desktop_folder(&desktop);
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                Some(folder)
            }
            None => None,
        }
    } else {
        None
    };

    for entry in entries {
        let mut target_dirs = vec![start_menu_dir.clone()];
        if let Some(desk) = desktop_dir.as_ref() {
            target_dirs.push(desk.clone());
        }

        let icon_path = find_icon_file(exe_dir, &entry.icon_id, "ico");
        for dir in target_dirs {
            let lnk_path = dir.join(format!("{}.lnk", entry.file_stem));
            script.push_str(&format!(
                "$s = $ws.CreateShortcut('{}')\n",
                ps_escape(&lnk_path.display().to_string())
            ));
            script.push_str(&format!(
                "$s.TargetPath = '{}'\n",
                ps_escape(&exe_path.display().to_string())
            ));
            script.push_str(&format!(
                "$s.WorkingDirectory = '{}'\n",
                ps_escape(&exe_dir.display().to_string())
            ));
            if !entry.args.is_empty() {
                script.push_str(&format!("$s.Arguments = '{}'\n", ps_escape(&entry.args)));
            }
            script.push_str(&format!(
                "$s.Description = '{}'\n",
                ps_escape(&entry.description)
            ));
            if let Some(ico) = icon_path.as_ref() {
                script.push_str(&format!(
                    "$s.IconLocation = '{},0'\n",
                    ps_escape(&ico.display().to_string())
                ));
            }
            script.push_str("$s.Save()\n");
            created += 1;
        }
    }

    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("PowerShell shortcut creation failed: {stderr}"));
    }

    Ok(created)
}

#[cfg(target_os = "windows")]
fn uninstall_windows_shortcuts(entries: &[ShortcutEntry]) -> Result<usize, String> {
    let mut removed = 0usize;
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        let start_menu_dir = windows_start_menu_dir(&appdata);
        if start_menu_dir.exists() {
            if let Ok(read_dir) = std::fs::read_dir(&start_menu_dir) {
                removed += read_dir.count();
            }
            std::fs::remove_dir_all(&start_menu_dir).map_err(|e| e.to_string())?;
        }
    }

    if let Some(desktop) = dirs::desktop_dir() {
        let desktop_folder = windows_desktop_folder(&desktop);
        if desktop_folder.exists() {
            if let Ok(read_dir) = std::fs::read_dir(&desktop_folder) {
                removed += read_dir.count();
            }
            std::fs::remove_dir_all(&desktop_folder).map_err(|e| e.to_string())?;
        }

        // Also clean up any legacy loose desktop shortcuts from older versions.
        for entry in entries {
            let lnk = desktop.join(format!("{}.lnk", entry.file_stem));
            if lnk.exists() {
                std::fs::remove_file(&lnk).map_err(|e| e.to_string())?;
                removed += 1;
            }
        }
    }

    Ok(removed)
}

#[cfg(target_os = "linux")]
fn install_linux_shortcuts(
    exe_path: &Path,
    exe_dir: &Path,
    entries: &[ShortcutEntry],
    include_desktop: bool,
) -> Result<usize, String> {
    let apps_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(".local/share"))
        .join("applications");
    std::fs::create_dir_all(&apps_dir).map_err(|e| e.to_string())?;

    let desktop_dir = if include_desktop {
        match dirs::desktop_dir() {
            Some(desktop) => {
                let folder = windows_desktop_folder(&desktop);
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                Some(folder)
            }
            None => None,
        }
    } else {
        None
    };

    let mut created = 0usize;
    for entry in entries {
        let exec_line = if entry.args.is_empty() {
            format!("\"{}\"", exe_path.display())
        } else {
            format!("\"{}\" {}", exe_path.display(), entry.args)
        };
        let icon_line = find_icon_file(exe_dir, &entry.icon_id, "png")
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "utilities-terminal".to_string());

        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={}\n\
             Comment={}\n\
             Exec={}\n\
             Icon={}\n\
             Terminal=false\n\
             Categories=Utility;\n",
            entry.display_name, entry.description, exec_line, icon_line
        );

        let filename = format!("octoking-{}.desktop", entry.icon_id);
        std::fs::write(apps_dir.join(&filename), &content).map_err(|e| e.to_string())?;
        created += 1;

        if let Some(desk) = desktop_dir.as_ref() {
            std::fs::write(desk.join(&filename), &content).map_err(|e| e.to_string())?;
            created += 1;
        }
    }
    Ok(created)
}

#[cfg(target_os = "linux")]
fn uninstall_linux_shortcuts(entries: &[ShortcutEntry]) -> Result<usize, String> {
    let mut removed = 0usize;
    let apps_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(".local/share"))
        .join("applications");
    let desktop_dir = dirs::desktop_dir();
    if let Some(desktop) = desktop_dir.as_ref() {
        let desktop_folder = windows_desktop_folder(desktop);
        if desktop_folder.exists() {
            if let Ok(read_dir) = std::fs::read_dir(&desktop_folder) {
                removed += read_dir.count();
            }
            std::fs::remove_dir_all(&desktop_folder).map_err(|e| e.to_string())?;
        }
    }

    for entry in entries {
        let filename = format!("octoking-{}.desktop", entry.icon_id);
        for dir in [Some(&apps_dir), desktop_dir.as_ref()]
            .into_iter()
            .flatten()
        {
            let target = dir.join(&filename);
            if target.exists() {
                std::fs::remove_file(target).map_err(|e| e.to_string())?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

#[cfg(target_os = "macos")]
fn install_macos_shortcuts(exe_path: &Path, entries: &[ShortcutEntry]) -> Result<usize, String> {
    let apps_dir = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Applications")
        .join("OctoKing");
    std::fs::create_dir_all(&apps_dir).map_err(|e| e.to_string())?;
    let mut created = 0usize;
    for entry in entries {
        let script_path = apps_dir.join(format!("{}.command", entry.file_stem));
        let cmd = if entry.args.is_empty() {
            format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", exe_path.display())
        } else {
            format!(
                "#!/bin/sh\nexec \"{}\" {} \"$@\"\n",
                exe_path.display(),
                entry.args
            )
        };
        std::fs::write(&script_path, cmd).map_err(|e| e.to_string())?;
        created += 1;
    }
    Ok(created)
}

#[cfg(target_os = "macos")]
fn uninstall_macos_shortcuts(_entries: &[ShortcutEntry]) -> Result<usize, String> {
    let apps_dir = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Applications")
        .join("OctoKing");
    if apps_dir.exists() {
        let count = std::fs::read_dir(&apps_dir).map(|r| r.count()).unwrap_or(0);
        std::fs::remove_dir_all(&apps_dir).map_err(|e| e.to_string())?;
        return Ok(count);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octoking_core::{IconId, ModuleCategory};

    #[test]
    fn build_entries_includes_master_and_modules() {
        let modules = vec![
            ModuleMeta {
                id: "notepad",
                name: "OctoKing Notepad",
                description: "Classic multi-tab plain-text editor",
                category: ModuleCategory::Accessories,
                icon: IconId::Notepad,
                default_size: [720.0, 520.0],
                supported_extensions: &["txt"],
            },
            ModuleMeta {
                id: "reader",
                name: "OctoKing Reader",
                description: "Classic rich-text ebook & document reader",
                category: ModuleCategory::Documents,
                icon: IconId::File,
                default_size: [760.0, 620.0],
                supported_extensions: &["epub", "md", "txt"],
            },
        ];

        let entries = build_entries(&modules);
        assert_eq!(entries.len(), 3);

        assert_eq!(entries[0].file_stem, "OctoKing");
        assert_eq!(entries[0].display_name, "OctoKing");
        assert_eq!(entries[0].args, "");
        assert_eq!(entries[0].icon_id, "octopus");

        assert_eq!(entries[1].file_stem, "OctoKing Notepad");
        assert_eq!(entries[1].args, "--module notepad");
        assert_eq!(entries[1].icon_id, "notepad");

        assert_eq!(entries[2].file_stem, "OctoKing Reader");
        assert_eq!(entries[2].args, "--module reader");
        assert_eq!(entries[2].icon_id, "reader");
    }

    #[test]
    fn windows_start_menu_and_desktop_helpers_use_octoking_folder() {
        let appdata = Path::new(r"C:\Users\Example\AppData\Roaming");
        let start_menu = windows_start_menu_dir(appdata);
        assert_eq!(
            start_menu,
            appdata
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("OctoKing")
        );
        assert_eq!(
            start_menu.file_name().and_then(|n| n.to_str()),
            Some("OctoKing")
        );

        let desktop = Path::new(r"C:\Users\Example\Desktop");
        let desktop_folder = windows_desktop_folder(desktop);
        assert_eq!(desktop_folder, desktop.join("OctoKing"));
        assert_eq!(
            desktop_folder.file_name().and_then(|n| n.to_str()),
            Some("OctoKing")
        );
    }
}
