#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod shortcuts;

use octoking_core::{
    start_listener, try_forward, CliArgs, IconId, IpcRequest, ModuleCategory, ModuleMeta,
    ModuleRegistry, SettingsStore,
};
use octoking_mod_archive::ArchiveModule;
use octoking_mod_calc::CalcModule;
use octoking_mod_chess::ChessModule;
use octoking_mod_explorer::ExplorerModule;
use octoking_mod_image_viewer::ImageViewerModule;
use octoking_mod_minesweeper::MinesweeperModule;
use octoking_mod_notepad::NotepadModule;
use octoking_mod_paint::PaintModule;
use octoking_mod_player::PlayerModule;
use octoking_mod_programs::ProgramsModule;
use octoking_mod_puzzles::PuzzlesModule;
use octoking_mod_reader::ReaderModule;
use octoking_mod_search::SearchModule;
use octoking_mod_solitaire::SolitaireModule;
use octoking_mod_sound::SoundModule;
use octoking_mod_sudoku::SudokuModule;
use octoking_ui::{OctoShell, ShortcutCallbacks, StandaloneShell};

fn module_icon_bytes(module_id: &str) -> &'static [u8] {
    match module_id {
        "notepad" => include_bytes!("../assets/icons/notepad_64.png"),
        "paint" => include_bytes!("../assets/icons/paint_64.png"),
        "search" => include_bytes!("../assets/icons/search_64.png"),
        "calculator" => include_bytes!("../assets/icons/calc_64.png"),
        "explorer" => include_bytes!("../assets/icons/explorer_64.png"),
        "sound" => include_bytes!("../assets/icons/sound_64.png"),
        "image-viewer" => include_bytes!("../assets/icons/image-viewer_64.png"),
        "archive" => include_bytes!("../assets/icons/archive_64.png"),
        "player" => include_bytes!("../assets/icons/player_64.png"),
        "programs" => include_bytes!("../assets/icons/programs_64.png"),
        "minesweeper" => include_bytes!("../assets/icons/minesweeper_64.png"),
        "solitaire" => include_bytes!("../assets/icons/solitaire_64.png"),
        "sudoku" => include_bytes!("../assets/icons/sudoku_64.png"),
        "puzzles" => include_bytes!("../assets/icons/puzzles_64.png"),
        "chess" => include_bytes!("../assets/icons/chess_64.png"),
        "reader" => include_bytes!("../assets/icons/reader_64.png"),
        _ => include_bytes!("../assets/icons/octoking_64.png"),
    }
}

fn build_registry() -> ModuleRegistry {
    let mut registry = ModuleRegistry::new();

    registry.register(
        ModuleMeta {
            id: "notepad",
            name: "OctoKing Notepad",
            description: "Classic fast plain-text editor with tabs, find/replace, and encoding.",
            category: ModuleCategory::Accessories,
            icon: IconId::Notepad,
            default_size: [800.0, 560.0],
            supported_extensions: &["txt", "md", "log", "ini", "cfg", "json", "toml", "csv"],
        },
        || Box::new(NotepadModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "paint",
            name: "OctoKing Paint",
            description: "Classic pixel-editing studio with brushes, shapes, fill, and palette.",
            category: ModuleCategory::Graphics,
            icon: IconId::Paint,
            default_size: [960.0, 680.0],
            supported_extensions: &["png", "jpg", "jpeg", "bmp", "gif"],
        },
        || Box::new(PaintModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "search",
            name: "OctoKing Search",
            description: "Fast local file and text search across folders without indexing bloat.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Search,
            default_size: [960.0, 640.0],
            supported_extensions: &[],
        },
        || Box::new(SearchModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "calculator",
            name: "OctoKing Calc",
            description: "Standard, scientific, and programmer calculator with history.",
            category: ModuleCategory::Accessories,
            icon: IconId::Calculator,
            default_size: [400.0, 500.0],
            supported_extensions: &[],
        },
        || Box::new(CalcModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "explorer",
            name: "OctoKing Explorer",
            description: "Classic dual-pane file explorer with tree navigation and quick preview.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Explorer,
            default_size: [980.0, 660.0],
            supported_extensions: &[],
        },
        || Box::new(ExplorerModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "sound",
            name: "OctoKing Sound Studio",
            description: "Retro waveform recorder, audio editor, DSP effects, and multi-layer mixer.",
            category: ModuleCategory::AudioVideo,
            icon: IconId::Sound,
            default_size: [880.0, 600.0],
            supported_extensions: &["wav"],
        },
        || Box::new(SoundModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "player",
            name: "OctoKing Media Player",
            description: "Winamp-inspired music & video player with libVLC, EQ, playlists, and converter.",
            category: ModuleCategory::AudioVideo,
            icon: IconId::Player,
            default_size: [820.0, 620.0],
            supported_extensions: &[
                "mp3", "flac", "ogg", "m4a", "aac", "mp4", "mkv", "avi", "mov", "webm", "m3u",
                "m3u8",
            ],
        },
        || Box::new(PlayerModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "programs",
            name: "Get Additional Programs",
            description: "Free offline tools by David William Beck: PasteKing and SpeakKing, with links.",
            category: ModuleCategory::Internet,
            icon: IconId::Programs,
            default_size: [720.0, 640.0],
            supported_extensions: &[],
        },
        || Box::new(ProgramsModule::new()),
    );

    // Note: Paint retains png/jpg/jpeg/bmp/gif as default image editor; Image Viewer claims webp
    // and can open any image format explicitly or via Explorer/Search.
    registry.register(
        ModuleMeta {
            id: "image-viewer",
            name: "OctoKing Image Viewer",
            description: "Fast retro image viewer with zoom, pan, rotate, slideshow, and image info.",
            category: ModuleCategory::Graphics,
            icon: IconId::ImageViewer,
            default_size: [900.0, 640.0],
            supported_extensions: &["webp"],
        },
        || Box::new(ImageViewerModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "archive",
            name: "OctoKing Archive Manager",
            description: "Classic ZIP archive browser, extractor, and compressor.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Archive,
            default_size: [820.0, 560.0],
            supported_extensions: &["zip"],
        },
        || Box::new(ArchiveModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "minesweeper",
            name: "OctoKing Minesweeper",
            description: "Classic mine-sweeping logic game with custom boards and best times.",
            category: ModuleCategory::Games,
            icon: IconId::Minesweeper,
            default_size: [520.0, 560.0],
            supported_extensions: &[],
        },
        || Box::new(MinesweeperModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "solitaire",
            name: "OctoKing Solitaire",
            description: "Classic card solitaire with Draw 1/3, undo, hints, and stats.",
            category: ModuleCategory::Games,
            icon: IconId::Solitaire,
            default_size: [860.0, 640.0],
            supported_extensions: &[],
        },
        || Box::new(SolitaireModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "sudoku",
            name: "OctoKing Sudoku",
            description: "Classic 9x9 number puzzle with pencil marks, hints, and daily challenges.",
            category: ModuleCategory::Games,
            icon: IconId::Sudoku,
            default_size: [620.0, 680.0],
            supported_extensions: &[],
        },
        || Box::new(SudokuModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "puzzles",
            name: "Tim's Puzzle Box",
            description: "Collection of classic brainteasers, riddles, nonograms, and code puzzles.",
            category: ModuleCategory::Games,
            icon: IconId::Puzzles,
            default_size: [780.0, 640.0],
            supported_extensions: &[],
        },
        || Box::new(PuzzlesModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "chess",
            name: "OctoKing Chess",
            description: "Classic '98 chess powered by cozy-chess with 5 difficulties vs the Purple Octopus.",
            category: ModuleCategory::Games,
            icon: IconId::Chess,
            default_size: [920.0, 660.0],
            supported_extensions: &[],
        },
        || Box::new(ChessModule::new()),
    );

    registry.register(
        ModuleMeta {
            id: "reader",
            name: "OctoKing Reader",
            description: "Classic rich-text ebook & document reader with The Book of Jules built in.",
            category: ModuleCategory::Documents,
            icon: IconId::Reader,
            default_size: [940.0, 680.0],
            supported_extensions: &["epub", "rtf", "markdown", "html", "htm"],
        },
        || Box::new(ReaderModule::new()),
    );

    registry
}

fn main() -> eframe::Result<()> {
    let args = CliArgs::parse();

    if let Some(err) = args.error.as_ref() {
        eprintln!("Error: {err}\n\n{}", CliArgs::help_text());
        std::process::exit(2);
    }

    if args.show_help {
        println!("{}", CliArgs::help_text());
        return Ok(());
    }

    if args.show_version {
        println!("octoking {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let registry = build_registry();

    if args.list_modules {
        for meta in registry.all_meta() {
            println!(
                "{:<12} | {:<18} | {:<14} | {}",
                meta.id,
                meta.name,
                meta.category.label(),
                meta.description
            );
        }
        return Ok(());
    }

    let all_meta = registry.all_meta();
    if args.install_shortcuts {
        match shortcuts::install_shortcuts(&all_meta, args.desktop_shortcuts) {
            Ok(n) => println!("Installed {n} OctoKing shortcut(s)."),
            Err(e) => {
                eprintln!("Shortcut installation failed: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if args.uninstall_shortcuts {
        match shortcuts::uninstall_shortcuts(&all_meta) {
            Ok(n) => println!("Removed {n} OctoKing shortcut(s)."),
            Err(e) => {
                eprintln!("Shortcut removal failed: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if let Some(ref mod_id) = args.module {
        if registry.find_by_id(mod_id).is_none() {
            eprintln!("Unknown module '{mod_id}'. Use --list-modules to view available modules.");
            std::process::exit(2);
        }
    }

    let settings = SettingsStore::load_default_location();

    let standalone_module: Option<String> = if !args.in_desktop {
        if let Some(ref mod_id) = args.module {
            Some(mod_id.clone())
        } else if let Some(ref file) = args.open_file {
            let target_id = file
                .extension()
                .and_then(|e| e.to_str())
                .and_then(|ext| registry.find_for_extension(ext))
                .map(|m| m.id.to_string())
                .unwrap_or_else(|| "notepad".to_string());
            Some(target_id)
        } else {
            None
        }
    } else {
        None
    };

    if standalone_module.is_none() && !args.new_instance {
        let req = IpcRequest {
            module_id: args.module.clone(),
            open_file: args.open_file.clone(),
        };
        if try_forward(settings.data_dir(), &req) {
            return Ok(());
        }
    }

    let (window_title, initial_size, min_size, icon_bytes) =
        if let Some(ref mod_id) = standalone_module {
            let meta = registry.find_by_id(mod_id).map(|d| &d.meta);
            let title = meta
                .map(|m| m.name.to_string())
                .unwrap_or_else(|| "OctoKing".to_string());
            let size = meta.map(|m| m.default_size).unwrap_or([800.0, 560.0]);
            let min_sz = [size[0].min(360.0), size[1].min(320.0)];
            (title, size, min_sz, module_icon_bytes(mod_id))
        } else {
            let title = if let Some(ref mod_id) = args.module {
                registry
                    .find_by_id(mod_id)
                    .map(|d| d.meta.name.to_string())
                    .unwrap_or_else(|| "OctoKing".to_string())
            } else {
                "OctoKing — Classic '98-Style Software Suite".to_string()
            };
            (
                title,
                [1080.0, 740.0],
                [480.0, 360.0],
                module_icon_bytes("desktop"),
            )
        };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(&window_title)
        .with_inner_size(initial_size)
        .with_min_inner_size(min_size);
    if standalone_module.is_none()
        && std::env::var_os("OCTOKING_DUMP_PPM").is_none()
        && settings
            .get_module_pref::<bool>("desktop_fullscreen")
            .unwrap_or(false)
    {
        viewport = viewport.with_fullscreen(true);
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(icon_bytes) {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let new_instance = args.new_instance;
    let initial_module = args.module;
    let initial_file = args.open_file;
    let app_title = window_title;

    eframe::run_native(
        &app_title,
        native_options,
        Box::new(move |cc| {
            let meta_for_install = all_meta.clone();
            let meta_for_uninstall = all_meta.clone();
            let callbacks = ShortcutCallbacks {
                install: Box::new(move |desktop| {
                    shortcuts::install_shortcuts(&meta_for_install, desktop)
                }),
                uninstall: Box::new(move || shortcuts::uninstall_shortcuts(&meta_for_uninstall)),
            };

            if let Some(mod_id) = standalone_module {
                Ok(Box::new(StandaloneShell::new(
                    cc,
                    registry,
                    settings,
                    &mod_id,
                    initial_file,
                    Some(callbacks),
                )))
            } else {
                let ipc = if new_instance {
                    None
                } else {
                    start_listener(settings.data_dir(), cc.egui_ctx.clone())
                };

                Ok(Box::new(OctoShell::new(
                    cc,
                    registry,
                    settings,
                    initial_module,
                    initial_file,
                    Some(callbacks),
                    ipc,
                )))
            }
        }),
    )
}
