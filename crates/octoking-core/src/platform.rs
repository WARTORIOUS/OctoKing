use std::path::Path;
use std::process::Command;

pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http:// and https:// URLs are supported".to_string());
    }
    open::that(url).map_err(|e| e.to_string())
}

pub fn open_path_external(path: &Path) -> Result<(), String> {
    open::that(path).map_err(|e| e.to_string())
}

/// Format the argument passed to Windows Explorer (`/select,"<path>"` for files,
/// `"<path>"` for directories) with `\\?\` prefix stripped and slashes normalized.
pub fn format_explorer_arg(path: &Path, is_dir: bool) -> String {
    let normalized = path.to_string_lossy().replace('/', "\\");
    let clean = if let Some(unc) = normalized.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = normalized.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        normalized
    };

    if is_dir {
        format!("\"{clean}\"")
    } else {
        format!("/select,\"{clean}\"")
    }
}

pub fn reveal_in_folder(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if path.exists() {
            let is_dir = path.is_dir();
            let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let arg = format_explorer_arg(&resolved, is_dir);
            Command::new("explorer")
                .raw_arg(arg)
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    #[cfg(target_os = "macos")]
    {
        if path.exists() {
            Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    let target = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    open::that(target).map_err(|e| e.to_string())
}
