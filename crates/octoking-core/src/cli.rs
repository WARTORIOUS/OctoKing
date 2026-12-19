use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub module: Option<String>,
    pub open_file: Option<PathBuf>,
    pub in_desktop: bool,
    pub new_instance: bool,
    pub list_modules: bool,
    pub install_shortcuts: bool,
    pub uninstall_shortcuts: bool,
    pub desktop_shortcuts: bool,
    pub show_help: bool,
    pub show_version: bool,
    pub error: Option<String>,
}

impl CliArgs {
    pub fn parse() -> Self {
        Self::parse_from(std::env::args().skip(1))
    }

    pub fn parse_from<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut parsed = Self::default();
        let mut iter = args.into_iter().map(Into::into);

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "-h" | "--help" => parsed.show_help = true,
                "-V" | "--version" => parsed.show_version = true,
                "--in-desktop" => parsed.in_desktop = true,
                "--new-instance" => parsed.new_instance = true,
                "--list-modules" => parsed.list_modules = true,
                "--install-shortcuts" => parsed.install_shortcuts = true,
                "--uninstall-shortcuts" => parsed.uninstall_shortcuts = true,
                "--desktop-shortcuts" => parsed.desktop_shortcuts = true,
                "--module" | "--app" => match iter.next() {
                    Some(val) if !val.starts_with('-') => {
                        parsed.module = Some(normalize_module_alias(&val));
                    }
                    _ => {
                        parsed.error = Some(format!("Missing value for {arg}"));
                        return parsed;
                    }
                },
                "--open" => match iter.next() {
                    Some(val) => {
                        parsed.open_file = Some(PathBuf::from(val));
                    }
                    None => {
                        parsed.error = Some("Missing path for --open".to_string());
                        return parsed;
                    }
                },
                s if s.starts_with("--module=") || s.starts_with("--app=") => {
                    if let Some((_, val)) = s.split_once('=') {
                        if val.is_empty() {
                            parsed.error = Some("Empty module identifier".to_string());
                            return parsed;
                        }
                        parsed.module = Some(normalize_module_alias(val));
                    }
                }
                s if s.starts_with("--open=") => {
                    if let Some((_, val)) = s.split_once('=') {
                        if val.is_empty() {
                            parsed.error = Some("Empty path for --open".to_string());
                            return parsed;
                        }
                        parsed.open_file = Some(PathBuf::from(val));
                    }
                }
                s if s.starts_with('-') => {
                    parsed.error = Some(format!("Unknown argument: {s}"));
                    return parsed;
                }
                positional => {
                    if parsed.open_file.is_none() {
                        parsed.open_file = Some(PathBuf::from(positional));
                    } else {
                        parsed.error = Some(format!("Unexpected extra argument: {positional}"));
                        return parsed;
                    }
                }
            }
        }

        parsed
    }

    pub fn help_text() -> &'static str {
        "OctoKing — Classic '98-Style Software Suite (One Brain. Many Tentacles.)\n\
         \n\
         USAGE:\n\
             octoking [OPTIONS] [FILE]\n\
         \n\
         OPTIONS:\n\
             --module, --app <ID>     Launch a specific module (notepad, paint, search, calculator, explorer, sound, image-viewer, archive, player, programs, minesweeper, solitaire, sudoku, puzzles, chess, reader)\n\
             --open <PATH>            Open a file in the target or matching module\n\
             --in-desktop             Open module inside the Classic '98 Desktop Hub\n\
             --new-instance           Start a separate instance instead of forwarding via IPC\n\
             --list-modules           Print registered modules and exit\n\
             --install-shortcuts      Create Start Menu shortcuts for OctoKing and all modules\n\
             --desktop-shortcuts      Also place shortcuts on the Desktop (with --install-shortcuts)\n\
             --uninstall-shortcuts    Remove OctoKing Start Menu and Desktop shortcuts\n\
             -h, --help               Show this help message\n\
             -V, --version            Show version information"
    }
}

pub fn normalize_module_alias(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "calc" => "calculator".to_string(),
        "sound-recorder" | "recorder" => "sound".to_string(),
        "viewer" => "image-viewer".to_string(),
        "zip" => "archive".to_string(),
        "book" | "ebook" | "book-reader" => "reader".to_string(),
        _ => trimmed,
    }
}
