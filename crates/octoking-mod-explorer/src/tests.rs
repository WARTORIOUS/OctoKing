use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use octoking_mod_search::filter::FileKind;

use crate::fs_worker::{start_folder_load, ExplorerEntry, FolderLoadMessage};
use crate::ops::{
    can_drop_into, clamp_col_width, compute_auto_fit_width, copy_entry_recursive,
    create_new_folder, delete_entry, format_type_cell, matches_live_filter, move_entry,
    normalize_col_widths, paste_entries, rename_entry, resize_col_width, sort_entries,
    unique_copy_path, ClipboardOp, SortColumn, AUTO_FIT_CAP, COL_WIDTH_MAX, COL_WIDTH_MIN,
    DEFAULT_COL_WIDTHS,
};
use crate::ExplorerPrefs;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "octoking_explorer_test_{prefix}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_entry(name: &str, is_dir: bool, is_hidden: bool, size: u64, modified: Option<u64>) -> ExplorerEntry {
    let ext = if is_dir {
        String::new()
    } else {
        Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default()
    };
    ExplorerEntry {
        path: PathBuf::from(format!("C:\\test\\{name}")),
        name_lower: name.to_ascii_lowercase(),
        name: name.to_string(),
        kind: if is_dir {
            FileKind::All
        } else {
            FileKind::classify(&ext)
        },
        ext,
        is_dir,
        is_hidden,
        size,
        modified_secs: modified,
        created_secs: modified,
        readonly: false,
        dims: None,
        dims_probed: false,
    }
}

#[test]
fn test_new_folder_rename_and_delete() {
    let tmp = TempDirGuard::new("crud");
    let root = tmp.path();

    // New folder
    let created = create_new_folder(root, "Projects").expect("create folder");
    assert!(created.is_dir());

    // Duplicate & invalid names rejected
    assert!(create_new_folder(root, "Projects").is_err());
    assert!(create_new_folder(root, "   ").is_err());
    assert!(create_new_folder(root, "a/b").is_err());
    assert!(create_new_folder(root, "..").is_err());

    // Rename folder
    let renamed = rename_entry(&created, "Archives").expect("rename folder");
    assert!(renamed.is_dir());
    assert!(!created.exists());

    // Create file inside, rename file, then delete folder recursively
    let file_a = renamed.join("notes.txt");
    fs::write(&file_a, "hello octoking").unwrap();
    let file_b = rename_entry(&file_a, "readme.md").expect("rename file");
    assert!(file_b.is_file());
    assert!(!file_a.exists());

    // Delete folder recursively
    delete_entry(&renamed).expect("delete folder");
    assert!(!renamed.exists());
}

#[test]
fn test_copy_recursive_and_collision_safe_paste() {
    let tmp = TempDirGuard::new("copy_paste");
    let root = tmp.path();

    let src_dir = root.join("src_folder");
    fs::create_dir_all(src_dir.join("nested")).unwrap();
    fs::write(src_dir.join("root.txt"), "root").unwrap();
    fs::write(src_dir.join("nested").join("deep.txt"), "deep").unwrap();

    // Paste into same folder -> collision-safe "(Copy)" & "(Copy 2)"
    let p1 = paste_entries(std::slice::from_ref(&src_dir), ClipboardOp::Copy, root)
        .expect("paste copy 1");
    assert_eq!(p1.len(), 1);
    assert_eq!(p1[0], root.join("src_folder (Copy)"));
    assert_eq!(
        fs::read_to_string(p1[0].join("nested").join("deep.txt")).unwrap(),
        "deep"
    );

    let p2 = paste_entries(std::slice::from_ref(&src_dir), ClipboardOp::Copy, root)
        .expect("paste copy 2");
    assert_eq!(p2[0], root.join("src_folder (Copy 2)"));

    // File collision-safe naming preserves extension
    let img = root.join("photo.png");
    fs::write(&img, b"PNG").unwrap();
    assert_eq!(
        unique_copy_path(root, "photo.png", false),
        root.join("photo (Copy).png")
    );
    let pasted_file =
        paste_entries(std::slice::from_ref(&img), ClipboardOp::Copy, root).expect("paste file");
    assert_eq!(pasted_file[0], root.join("photo (Copy).png"));

    // Reject copying a directory into itself
    let self_dst = src_dir.join("nested").join("src_folder");
    assert!(copy_entry_recursive(&src_dir, &self_dst).is_err());
}

#[test]
fn test_move_via_cut_paste() {
    let tmp = TempDirGuard::new("move");
    let root = tmp.path();

    let dir_a = create_new_folder(root, "A").unwrap();
    let dir_b = create_new_folder(root, "B").unwrap();
    let file_x = dir_a.join("clip.mp4");
    fs::write(&file_x, b"fake video").unwrap();

    let moved =
        paste_entries(std::slice::from_ref(&file_x), ClipboardOp::Cut, &dir_b).expect("cut paste");
    assert_eq!(moved[0], dir_b.join("clip.mp4"));
    assert!(!file_x.exists());
    assert!(moved[0].is_file());

    // Direct move_entry check
    let back = dir_a.join("clip_moved.mp4");
    move_entry(&moved[0], &back).expect("move_entry");
    assert!(!moved[0].exists());
    assert!(back.is_file());
}

#[test]
fn test_folder_first_sorting() {
    let mut entries = vec![
        make_entry("zebra.txt", false, false, 100, Some(10)),
        make_entry("alpha", true, false, 0, Some(5)),
        make_entry("beta.png", false, false, 500, Some(20)),
        make_entry("docs", true, false, 0, Some(15)),
    ];

    // Folders first, Name ascending
    sort_entries(&mut entries, SortColumn::Name, true, true);
    let names_asc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names_asc, vec!["alpha", "docs", "beta.png", "zebra.txt"]);

    // Folders still first even when Name descending!
    sort_entries(&mut entries, SortColumn::Name, false, true);
    let names_desc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names_desc, vec!["docs", "alpha", "zebra.txt", "beta.png"]);

    // Size descending with folders first
    sort_entries(&mut entries, SortColumn::Size, false, true);
    let by_size: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(by_size, vec!["docs", "alpha", "beta.png", "zebra.txt"]);

    // Folders mixed when folders_first = false
    sort_entries(&mut entries, SortColumn::Name, true, false);
    let mixed: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(mixed, vec!["alpha", "beta.png", "docs", "zebra.txt"]);
}

#[test]
fn test_live_filter_and_hidden_matching() {
    let visible_vid = make_entry("Vacation_Clip.MP4", false, false, 1024, None);
    let hidden_cfg = make_entry(".env", false, true, 64, None);

    assert!(matches_live_filter(&visible_vid, "", false));
    assert!(matches_live_filter(&visible_vid, "vacation", false));
    assert!(matches_live_filter(&visible_vid, "*.mp4", false));
    assert!(!matches_live_filter(&visible_vid, "*.png", false));

    assert!(!matches_live_filter(&hidden_cfg, "", false));
    assert!(matches_live_filter(&hidden_cfg, "", true));
    assert!(matches_live_filter(&hidden_cfg, "env", true));
}

#[test]
fn test_column_resize_clamping_and_autofit() {
    assert_eq!(clamp_col_width(10.0), COL_WIDTH_MIN);
    assert_eq!(clamp_col_width(9999.0), COL_WIDTH_MAX);
    assert_eq!(clamp_col_width(f32::NAN), COL_WIDTH_MIN);

    assert_eq!(resize_col_width(100.0, -80.0), COL_WIDTH_MIN);
    assert_eq!(resize_col_width(200.0, 50.0), 250.0);
    assert_eq!(resize_col_width(200.0, f32::INFINITY), 200.0);

    let fit = compute_auto_fit_width(60.0, [120.0, 310.0, 90.0], 18.0, AUTO_FIT_CAP);
    assert_eq!(fit, 328.0);

    let capped = compute_auto_fit_width(60.0, [2000.0], 18.0, AUTO_FIT_CAP);
    assert_eq!(capped, AUTO_FIT_CAP);
}

#[test]
fn test_async_folder_loader_skips_upfront_media_probe() {
    let tmp = TempDirGuard::new("async_load");
    let root = tmp.path();
    fs::create_dir(root.join("SubFolder")).unwrap();
    fs::write(root.join("movie.mp4"), b"not-probed-upfront").unwrap();
    fs::write(root.join("notes.txt"), b"hello").unwrap();

    let mut handle = start_folder_load(root.to_path_buf(), None);
    let mut loaded = Vec::new();
    let mut done_seen = false;

    while let Ok(msg) = handle.rx.recv() {
        match msg {
            FolderLoadMessage::Batch(batch) => loaded.extend(batch),
            FolderLoadMessage::Done { error, .. } => {
                assert!(error.is_none());
                done_seen = true;
                break;
            }
        }
    }
    handle.join();

    assert!(done_seen);
    assert_eq!(loaded.len(), 3);
    let mp4 = loaded.iter().find(|e| e.name == "movie.mp4").unwrap();
    assert_eq!(mp4.kind, FileKind::Videos);
    assert!(!mp4.dims_probed);
    assert!(mp4.dims.is_none());
}

#[test]
fn test_sort_by_file_type() {
    let mut entries = vec![
        make_entry("notes.txt", false, false, 10, None),
        make_entry("z_folder", true, false, 0, None),
        make_entry("photo.JPG", false, false, 20, None),
        make_entry("clip.mp4", false, false, 30, None),
        make_entry("Alpha.txt", false, false, 40, None),
        make_entry("a_folder", true, false, 0, None),
        make_entry("manual.pdf", false, false, 50, None),
        make_entry("icon.bmp", false, false, 60, None),
    ];

    sort_entries(&mut entries, SortColumn::FileType, true, true);
    let asc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        asc,
        vec![
            "a_folder",
            "z_folder",
            "icon.bmp",
            "photo.JPG",
            "clip.mp4",
            "manual.pdf",
            "Alpha.txt",
            "notes.txt",
        ]
    );

    // Descending still keeps folders first, reverses extension & name tie-break
    sort_entries(&mut entries, SortColumn::FileType, false, true);
    let desc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        desc,
        vec![
            "z_folder",
            "a_folder",
            "notes.txt",
            "Alpha.txt",
            "manual.pdf",
            "clip.mp4",
            "photo.JPG",
            "icon.bmp",
        ]
    );

    assert_eq!(format_type_cell(&entries[0]), "Folder");
    assert_eq!(
        format_type_cell(&make_entry("photo.JPG", false, false, 1, None)),
        ".jpg"
    );
    assert_eq!(
        format_type_cell(&make_entry("Makefile", false, false, 1, None)),
        "File"
    );
}

#[test]
fn test_can_drop_into_rejects_self_descendant_and_same_parent() {
    let tmp = TempDirGuard::new("drop_guard");
    let root = tmp.path();
    let dir_a = create_new_folder(root, "DirA").unwrap();
    let dir_a_sub = create_new_folder(&dir_a, "Sub").unwrap();
    let dir_a_deep = create_new_folder(&dir_a_sub, "Deep").unwrap();
    let dir_b = create_new_folder(root, "DirB").unwrap();
    let file_in_a = dir_a.join("item.txt");
    fs::write(&file_in_a, "data").unwrap();

    // Empty sources rejected
    assert!(!can_drop_into(&[], &dir_b));

    // Self rejected
    assert!(!can_drop_into(std::slice::from_ref(&dir_a), &dir_a));

    // Descendant rejected
    assert!(!can_drop_into(std::slice::from_ref(&dir_a), &dir_a_sub));
    assert!(!can_drop_into(std::slice::from_ref(&dir_a), &dir_a_deep));

    // Same parent rejected
    assert!(!can_drop_into(std::slice::from_ref(&file_in_a), &dir_a));

    // Target is a file (not a directory) rejected
    assert!(!can_drop_into(std::slice::from_ref(&dir_b), &file_in_a));

    // Multi-source containing the target rejected
    assert!(!can_drop_into(
        &[file_in_a.clone(), dir_a_sub.clone()],
        &dir_a_sub
    ));

    // Valid target accepted
    assert!(can_drop_into(&[file_in_a, dir_a_sub], &dir_b));
}

#[test]
fn test_move_vs_copy_execution_on_temp_dir() {
    let tmp = TempDirGuard::new("drag_move_copy");
    let root = tmp.path();
    let src_dir = create_new_folder(root, "Src").unwrap();
    let dst_dir = create_new_folder(root, "Dst").unwrap();

    let report = src_dir.join("report.txt");
    let conflict_src = src_dir.join("conflict.txt");
    let conflict_dst = dst_dir.join("conflict.txt");
    let sub_src = create_new_folder(&src_dir, "Sub").unwrap();
    fs::write(&report, "report-v1").unwrap();
    fs::write(&conflict_src, "new-version").unwrap();
    fs::write(&conflict_dst, "existing-version").unwrap();
    fs::write(sub_src.join("inside.txt"), "nested").unwrap();

    // Copy with collision uses "(Copy)" naming and preserves both
    let copied = paste_entries(
        std::slice::from_ref(&conflict_src),
        ClipboardOp::Copy,
        &dst_dir,
    )
    .expect("copy with collision-safe name");
    assert_eq!(copied, vec![dst_dir.join("conflict (Copy).txt")]);
    assert!(conflict_src.exists());
    assert_eq!(fs::read_to_string(&copied[0]).unwrap(), "new-version");
    assert_eq!(
        fs::read_to_string(&conflict_dst).unwrap(),
        "existing-version"
    );

    // Move non-colliding file + folder removes sources and creates destinations
    let moved = paste_entries(
        &[report.clone(), sub_src.clone()],
        ClipboardOp::Cut,
        &dst_dir,
    )
    .expect("move entries");
    assert_eq!(
        moved,
        vec![dst_dir.join("report.txt"), dst_dir.join("Sub")]
    );
    assert!(!report.exists());
    assert!(!sub_src.exists());
    assert_eq!(
        fs::read_to_string(dst_dir.join("report.txt")).unwrap(),
        "report-v1"
    );
    assert_eq!(
        fs::read_to_string(dst_dir.join("Sub").join("inside.txt")).unwrap(),
        "nested"
    );

    // Move colliding file returns clean error without overwriting or deleting source
    let err = paste_entries(
        std::slice::from_ref(&conflict_src),
        ClipboardOp::Cut,
        &dst_dir,
    )
    .expect_err("move collision should error");
    assert!(err.contains("already exists"));
    assert!(conflict_src.exists());
    assert_eq!(
        fs::read_to_string(&conflict_dst).unwrap(),
        "existing-version"
    );
}

#[test]
fn test_backward_compatible_col_widths_and_prefs() {
    let legacy_json = r#"{
        "last_dir": "C:\\Users",
        "view_mode": "Details",
        "col_widths": [300.0, 110.0, 90.0, 140.0, 200.0]
    }"#;
    let parsed: ExplorerPrefs = serde_json::from_str(legacy_json).expect("deserialize 5-col prefs");
    let widths = normalize_col_widths(parsed.col_widths.as_deref().unwrap());
    assert_eq!(
        widths,
        [300.0, DEFAULT_COL_WIDTHS[1], 110.0, 90.0, 140.0, 200.0]
    );

    let modern = [240.0, 72.0, 95.0, 88.0, 130.0, 180.0];
    assert_eq!(normalize_col_widths(&modern), modern);
    assert_eq!(normalize_col_widths(&[100.0]), DEFAULT_COL_WIDTHS);
}
