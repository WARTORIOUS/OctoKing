use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use octoking_core::{
    platform::format_explorer_arg, start_listener, try_forward, CliArgs, IconId, IpcRequest,
    ModuleCategory, ModuleMeta, ModuleRegistry, OctoModule, ServiceContext, SettingsStore,
};

struct DummyModule {
    meta: ModuleMeta,
}

impl OctoModule for DummyModule {
    fn meta(&self) -> ModuleMeta {
        self.meta.clone()
    }

    fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut ServiceContext) {}
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("octoking_test_{tag}_{nanos}_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn lazy_instantiation_leaves_other_modules_unloaded() {
    let notepad_count = Arc::new(AtomicUsize::new(0));
    let paint_count = Arc::new(AtomicUsize::new(0));
    let search_count = Arc::new(AtomicUsize::new(0));
    let calc_count = Arc::new(AtomicUsize::new(0));

    let mut registry = ModuleRegistry::new();

    let notepad_meta = ModuleMeta {
        id: "notepad",
        name: "OctoKing Notepad",
        description: "Text editor",
        category: ModuleCategory::Accessories,
        icon: IconId::Notepad,
        default_size: [640.0, 480.0],
        supported_extensions: &["txt", "md"],
    };
    let n_ref = Arc::clone(&notepad_count);
    let n_meta_clone = notepad_meta.clone();
    registry.register(notepad_meta, move || {
        n_ref.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyModule {
            meta: n_meta_clone.clone(),
        })
    });

    let paint_meta = ModuleMeta {
        id: "paint",
        name: "OctoKing Paint",
        description: "Pixel editor",
        category: ModuleCategory::Graphics,
        icon: IconId::Paint,
        default_size: [720.0, 520.0],
        supported_extensions: &["png", "bmp"],
    };
    let p_ref = Arc::clone(&paint_count);
    let p_meta_clone = paint_meta.clone();
    registry.register(paint_meta, move || {
        p_ref.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyModule {
            meta: p_meta_clone.clone(),
        })
    });

    let search_meta = ModuleMeta {
        id: "search",
        name: "OctoKing Search",
        description: "File search",
        category: ModuleCategory::SystemTools,
        icon: IconId::Search,
        default_size: [680.0, 480.0],
        supported_extensions: &[],
    };
    let s_ref = Arc::clone(&search_count);
    let s_meta_clone = search_meta.clone();
    registry.register(search_meta, move || {
        s_ref.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyModule {
            meta: s_meta_clone.clone(),
        })
    });

    let calc_meta = ModuleMeta {
        id: "calculator",
        name: "OctoKing Calc",
        description: "Calculator",
        category: ModuleCategory::Accessories,
        icon: IconId::Calculator,
        default_size: [340.0, 420.0],
        supported_extensions: &[],
    };
    let c_ref = Arc::clone(&calc_count);
    let c_meta_clone = calc_meta.clone();
    registry.register(calc_meta, move || {
        c_ref.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyModule {
            meta: c_meta_clone.clone(),
        })
    });

    assert_eq!(registry.all_meta().len(), 4);
    assert_eq!(registry.instantiation_count("notepad"), 0);
    assert_eq!(registry.instantiation_count("paint"), 0);
    assert_eq!(registry.instantiation_count("search"), 0);
    assert_eq!(registry.instantiation_count("calculator"), 0);

    let instance = registry.instantiate("notepad").expect("notepad registered");
    assert_eq!(instance.meta().id, "notepad");
    assert_eq!(registry.instantiation_count("notepad"), 1);
    assert_eq!(registry.instantiation_count("paint"), 0);
    assert_eq!(registry.instantiation_count("search"), 0);
    assert_eq!(registry.instantiation_count("calculator"), 0);

    assert_eq!(notepad_count.load(Ordering::SeqCst), 1);
    assert_eq!(paint_count.load(Ordering::SeqCst), 0);
    assert_eq!(search_count.load(Ordering::SeqCst), 0);
    assert_eq!(calc_count.load(Ordering::SeqCst), 0);

    assert_eq!(registry.find_for_extension(".TXT").unwrap().id, "notepad");
    assert_eq!(registry.find_for_extension("png").unwrap().id, "paint");
    assert!(registry.find_for_extension("unknown").is_none());
}

#[test]
fn cli_parsing_supports_flags_aliases_and_positional_files() {
    let args = CliArgs::parse_from(["--module", "calc", "--open", "notes.txt"]);
    assert_eq!(args.module.as_deref(), Some("calculator"));
    assert_eq!(args.open_file, Some(PathBuf::from("notes.txt")));
    assert!(args.error.is_none());

    let args2 = CliArgs::parse_from(["--app=paint", "photo.png", "--new-instance"]);
    assert_eq!(args2.module.as_deref(), Some("paint"));
    assert_eq!(args2.open_file, Some(PathBuf::from("photo.png")));
    assert!(args2.new_instance);

    let args3 = CliArgs::parse_from(["--install-shortcuts", "--desktop-shortcuts"]);
    assert!(args3.install_shortcuts);
    assert!(args3.desktop_shortcuts);
    assert!(!args3.in_desktop);

    let args4 = CliArgs::parse_from(["--in-desktop", "--module", "paint"]);
    assert!(args4.in_desktop);
    assert_eq!(args4.module.as_deref(), Some("paint"));

    let args_err = CliArgs::parse_from(["--module"]);
    assert!(args_err.error.is_some());

    let args_rec = CliArgs::parse_from(["--module", "sound-recorder"]);
    assert_eq!(args_rec.module.as_deref(), Some("sound"));
    let args_rec2 = CliArgs::parse_from(["--app=recorder"]);
    assert_eq!(args_rec2.module.as_deref(), Some("sound"));
    let args_viewer = CliArgs::parse_from(["--module", "viewer"]);
    assert_eq!(args_viewer.module.as_deref(), Some("image-viewer"));
    let args_zip = CliArgs::parse_from(["--module", "zip"]);
    assert_eq!(args_zip.module.as_deref(), Some("archive"));
}

#[test]
fn format_explorer_arg_handles_spaces_slashes_and_extended_prefix() {
    use std::path::Path;

    assert_eq!(
        format_explorer_arg(Path::new(r"\\?\C:\My Folder\sub\hello world.txt"), false),
        r#"/select,"C:\My Folder\sub\hello world.txt""#
    );
    assert_eq!(
        format_explorer_arg(Path::new("C:/My Folder/Output Dir"), true),
        r#""C:\My Folder\Output Dir""#
    );
    assert_eq!(
        format_explorer_arg(Path::new(r"\\?\UNC\server\share\My File.png"), false),
        r#"/select,"\\server\share\My File.png""#
    );
}

#[test]
fn settings_store_round_trip() {
    let dir = temp_test_dir("settings");
    let mut store = SettingsStore::load_or_default(dir.clone());
    store.theme_id = "classic-slate".to_string();
    store.toggle_pin("paint");
    store.add_recent_file(PathBuf::from("sample.txt"));
    store
        .set_module_pref("notepad", &serde_json::json!({ "word_wrap": false, "font_size": 14 }))
        .unwrap();
    store.save().unwrap();

    let reloaded = SettingsStore::load_or_default(dir.clone());
    assert_eq!(reloaded.theme_id, "classic-slate");
    assert!(reloaded.is_pinned("paint"));
    assert_eq!(reloaded.recent_files, vec![PathBuf::from("sample.txt")]);
    let pref: serde_json::Value = reloaded.get_module_pref("notepad").unwrap();
    assert_eq!(pref["word_wrap"], false);
    assert_eq!(pref["font_size"], 14);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ipc_loopback_forwarding_and_cleanup() {
    let dir = temp_test_dir("ipc");
    let ctx = egui::Context::default();
    let (server, rx) = start_listener(&dir, ctx).expect("ipc listener starts");
    assert!(dir.join("octoking.ipc").exists());
    assert!(server.port() > 0);

    let req = IpcRequest {
        module_id: Some("notepad".to_string()),
        open_file: Some(PathBuf::from("hello.txt")),
    };
    assert!(try_forward(&dir, &req));

    let received = rx.recv_timeout(Duration::from_secs(2)).expect("receives IPC message");
    assert_eq!(received, req);

    drop(server);
    assert!(!dir.join("octoking.ipc").exists());
    assert!(!try_forward(&dir, &req));

    let _ = std::fs::remove_dir_all(&dir);
}
