use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::filter::{
    wildcard_match, FileKind, MediaOrientation, PatternMode, RegexLite, ResolutionTier, SearchQuery,
};
use crate::indexer::{build_index_sync, load_index, query_index, save_index};
use crate::media_probe::probe_reader;
use crate::scanner::scan_sync;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tid = format!("{:?}", std::thread::current().id());
        let clean_tid: String = tid.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let path = std::env::temp_dir().join(format!("octoking_search_{prefix}_{nanos}_{clean_tid}"));
        fs::create_dir_all(&path).unwrap();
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

// ============================================================================
// Wildcard / Pattern / FileKind / Resolution Tests
// ============================================================================

#[test]
fn test_wildcard_and_pattern_matching() {
    assert!(wildcard_match("*.mp4", "Vacation_2025.MP4", false));
    assert!(!wildcard_match("*.mp4", "Vacation_2025.MP4", true));
    assert!(wildcard_match("vid_??_clip*", "VID_01_clip_final.mkv", false));
    assert!(!wildcard_match("vid_??_clip*", "vid_1_clip.mkv", false));
    assert!(wildcard_match("*shorts*", "my_shorts_video.mp4", false));

    let re = RegexLite::compile(r"^clip_\d+\.(mp4|mkv)$", false).unwrap();
    assert!(re.is_match("CLIP_42.MP4"));
    assert!(re.is_match("clip_007.mkv"));
    assert!(!re.is_match("clip_abc.mp4"));
    assert!(!re.is_match("extra_clip_42.mp4"));

    let mut q = SearchQuery {
        pattern: "vacation".to_string(),
        pattern_mode: PatternMode::WildcardOrSubstring,
        case_sensitive: false,
        ..Default::default()
    };
    q.prepare();
    assert!(q.matches_text("Summer_Vacation_01.mp4"));
    assert!(!q.matches_text("Winter_Trip.mp4"));

    let mut q_exact = SearchQuery {
        pattern: "notes.txt".to_string(),
        pattern_mode: PatternMode::Exact,
        case_sensitive: false,
        ..Default::default()
    };
    q_exact.prepare();
    assert!(q_exact.matches_text("Notes.txt"));
    assert!(!q_exact.matches_text("my_notes.txt"));
}

#[test]
fn test_file_kind_classification() {
    assert_eq!(FileKind::classify("png"), FileKind::Images);
    assert_eq!(FileKind::classify(".JPG"), FileKind::Images);
    assert_eq!(FileKind::classify("mp4"), FileKind::Videos);
    assert_eq!(FileKind::classify("MKV"), FileKind::Videos);
    assert_eq!(FileKind::classify("flac"), FileKind::Audio);
    assert_eq!(FileKind::classify("pdf"), FileKind::Pdfs);
    assert_eq!(FileKind::classify("docx"), FileKind::Docs);
    assert_eq!(FileKind::classify("csv"), FileKind::Spreadsheets);
    assert_eq!(FileKind::classify("zip"), FileKind::Archives);
    assert_eq!(FileKind::classify("rs"), FileKind::Code);
    assert_eq!(FileKind::classify("exe"), FileKind::Executables);
    assert_eq!(FileKind::classify("unknownbin"), FileKind::All);

    assert!(FileKind::AllDocuments.matches_ext("pdf"));
    assert!(FileKind::AllDocuments.matches_ext("docx"));
    assert!(FileKind::AllDocuments.matches_ext("xlsx"));
    assert!(FileKind::AllDocuments.matches_ext("pptx"));
    assert!(!FileKind::AllDocuments.matches_ext("mp4"));
}

#[test]
fn test_orientation_and_resolution_tiers() {
    assert!(MediaOrientation::Landscape.matches(1920, 1080));
    assert!(!MediaOrientation::Vertical.matches(1920, 1080));
    assert!(MediaOrientation::Vertical.matches(1080, 1920));
    assert!(MediaOrientation::Square.matches(1080, 1080));

    // Both landscape 1920x1080 and vertical Shorts 1080x1920 should count as Full HD (1080p+)
    assert!(ResolutionTier::FullHd.matches(1920, 1080));
    assert!(ResolutionTier::FullHd.matches(1080, 1920));
    assert!(ResolutionTier::Hd.matches(1080, 1920));
    assert!(!ResolutionTier::FourK.matches(1080, 1920));
    assert!(ResolutionTier::FourK.matches(2160, 3840));
    assert!(ResolutionTier::Sd.matches(480, 854));
}

// ============================================================================
// Synthetic Binary Header Media Probe Tests
// ============================================================================

fn build_synthetic_png(w: u32, h: u32) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    data.extend_from_slice(&13u32.to_be_bytes());
    data.extend_from_slice(b"IHDR");
    data.extend_from_slice(&w.to_be_bytes());
    data.extend_from_slice(&h.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0]);
    data
}

fn build_synthetic_bmp_v3(w: i32, h: i32) -> Vec<u8> {
    let mut data = vec![0u8; 54];
    data[0..2].copy_from_slice(b"BM");
    data[14..18].copy_from_slice(&40u32.to_le_bytes());
    data[18..22].copy_from_slice(&w.to_le_bytes());
    data[22..26].copy_from_slice(&h.to_le_bytes());
    data
}

fn build_synthetic_avi(w: u32, h: u32) -> Vec<u8> {
    let mut avih_payload = vec![0u8; 56];
    avih_payload[32..36].copy_from_slice(&w.to_le_bytes());
    avih_payload[36..40].copy_from_slice(&h.to_le_bytes());

    let mut avih_chunk = Vec::new();
    avih_chunk.extend_from_slice(b"avih");
    avih_chunk.extend_from_slice(&(avih_payload.len() as u32).to_le_bytes());
    avih_chunk.extend_from_slice(&avih_payload);

    let mut hdrl_list = Vec::new();
    hdrl_list.extend_from_slice(b"LIST");
    hdrl_list.extend_from_slice(&((4 + avih_chunk.len()) as u32).to_le_bytes());
    hdrl_list.extend_from_slice(b"hdrl");
    hdrl_list.extend_from_slice(&avih_chunk);

    let mut riff = Vec::new();
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&((4 + hdrl_list.len()) as u32).to_le_bytes());
    riff.extend_from_slice(b"AVI ");
    riff.extend_from_slice(&hdrl_list);
    riff
}

fn ebml_elem(id_bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(id_bytes);
    let len = payload.len() as u64;
    if len < 0x7F {
        out.push(0x80 | (len as u8));
    } else if len < 0x3FFF {
        let v = 0x4000u16 | (len as u16);
        out.extend_from_slice(&v.to_be_bytes());
    } else {
        let v = 0x10000000u32 | (len as u32);
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

fn build_synthetic_mkv(w: u16, h: u16) -> Vec<u8> {
    let pw = ebml_elem(&[0xB0], &w.to_be_bytes());
    let ph = ebml_elem(&[0xBA], &h.to_be_bytes());
    let mut video_payload = Vec::new();
    video_payload.extend_from_slice(&pw);
    video_payload.extend_from_slice(&ph);
    let video = ebml_elem(&[0xE0], &video_payload);
    let track_entry = ebml_elem(&[0xAE], &video);
    let tracks = ebml_elem(&[0x16, 0x54, 0xAE, 0x6B], &track_entry);
    let segment = ebml_elem(&[0x18, 0x53, 0x80, 0x67], &tracks);
    let ebml_hdr = ebml_elem(&[0x1A, 0x45, 0xDF, 0xA3], &[0x42, 0x86, 0x81, 0x01]);

    let mut out = Vec::new();
    out.extend_from_slice(&ebml_hdr);
    out.extend_from_slice(&segment);
    out
}

fn bmff_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(payload);
    out
}

fn build_synthetic_mp4(w: u32, h: u32, matrix: [i32; 9], prepend_mdat_bytes: usize) -> Vec<u8> {
    // tkhd version 0 payload: 4(ver/flags) + 20 + 16 + 36(matrix) + 8(w,h) = 84 bytes
    let mut tkhd_payload = vec![0u8; 84];
    for (i, val) in matrix.iter().enumerate() {
        let off = 4 + 36 + i * 4;
        tkhd_payload[off..off + 4].copy_from_slice(&val.to_be_bytes());
    }
    let w_fp = w << 16;
    let h_fp = h << 16;
    tkhd_payload[76..80].copy_from_slice(&w_fp.to_be_bytes());
    tkhd_payload[80..84].copy_from_slice(&h_fp.to_be_bytes());

    let tkhd = bmff_box(b"tkhd", &tkhd_payload);
    let trak = bmff_box(b"trak", &tkhd);
    let moov = bmff_box(b"moov", &trak);
    let ftyp = bmff_box(b"ftyp", b"isom\x00\x00\x02\x00isom");

    let mut out = Vec::new();
    out.extend_from_slice(&ftyp);
    if prepend_mdat_bytes > 0 {
        let mdat_payload = vec![0u8; prepend_mdat_bytes];
        out.extend_from_slice(&bmff_box(b"mdat", &mdat_payload));
    }
    out.extend_from_slice(&moov);
    out
}

#[test]
fn test_media_probe_png_bmp_avi_mkv() {
    let png = build_synthetic_png(1280, 720);
    assert_eq!(probe_reader(&mut Cursor::new(&png), "png"), Some((1280, 720)));

    // Top-down BMP (negative height)
    let bmp = build_synthetic_bmp_v3(640, -480);
    assert_eq!(probe_reader(&mut Cursor::new(&bmp), "bmp"), Some((640, 480)));

    let avi = build_synthetic_avi(1920, 1080);
    assert_eq!(probe_reader(&mut Cursor::new(&avi), "avi"), Some((1920, 1080)));

    let mkv = build_synthetic_mkv(1080, 1920);
    assert_eq!(probe_reader(&mut Cursor::new(&mkv), "mkv"), Some((1080, 1920)));
    assert_eq!(probe_reader(&mut Cursor::new(&mkv), "webm"), Some((1080, 1920)));
}

#[test]
fn test_media_probe_gif_webp_os2_bmp_and_jpeg_exif() {
    // GIF89a
    let mut gif = Vec::from(*b"GIF89a");
    gif.extend_from_slice(&320u16.to_le_bytes());
    gif.extend_from_slice(&240u16.to_le_bytes());
    assert_eq!(probe_reader(&mut Cursor::new(&gif), "gif"), Some((320, 240)));

    // OS/2 BMP (DIB size 12)
    let mut os2_bmp = vec![0u8; 26];
    os2_bmp[0..2].copy_from_slice(b"BM");
    os2_bmp[14..18].copy_from_slice(&12u32.to_le_bytes());
    os2_bmp[18..20].copy_from_slice(&800u16.to_le_bytes());
    os2_bmp[20..22].copy_from_slice(&600u16.to_le_bytes());
    assert_eq!(probe_reader(&mut Cursor::new(&os2_bmp), "bmp"), Some((800, 600)));

    // WebP VP8L (lossless)
    let mut webp_vp8l = vec![0u8; 30];
    webp_vp8l[0..4].copy_from_slice(b"RIFF");
    webp_vp8l[8..12].copy_from_slice(b"WEBP");
    webp_vp8l[12..16].copy_from_slice(b"VP8L");
    webp_vp8l[20] = 0x2F;
    let packed = (1080u32 - 1) | ((1920u32 - 1) << 14);
    webp_vp8l[21..25].copy_from_slice(&packed.to_le_bytes());
    assert_eq!(probe_reader(&mut Cursor::new(&webp_vp8l), "webp"), Some((1080, 1920)));

    // JPEG with APP1 EXIF Orientation = 6 (90° CW) and SOF0 4000x3000 -> 3000x4000
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&0x002Au16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset
    tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD entry
    tiff.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
    tiff.extend_from_slice(&3u16.to_le_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_le_bytes()); // count
    tiff.extend_from_slice(&6u16.to_le_bytes()); // value = 6
    tiff.extend_from_slice(&0u16.to_le_bytes());

    let mut app1_payload = Vec::from(*b"Exif\0\0");
    app1_payload.extend_from_slice(&tiff);
    let app1_len = (app1_payload.len() + 2) as u16;

    let mut jpeg = vec![0xFF, 0xD8];
    jpeg.extend_from_slice(&[0xFF, 0xE1]);
    jpeg.extend_from_slice(&app1_len.to_be_bytes());
    jpeg.extend_from_slice(&app1_payload);
    // SOF0: length=11, precision=8, height=3000, width=4000
    jpeg.extend_from_slice(&[0xFF, 0xC0]);
    jpeg.extend_from_slice(&11u16.to_be_bytes());
    jpeg.push(8);
    jpeg.extend_from_slice(&3000u16.to_be_bytes());
    jpeg.extend_from_slice(&4000u16.to_be_bytes());
    jpeg.extend_from_slice(&[3, 1, 0x11, 0]);
    assert_eq!(probe_reader(&mut Cursor::new(&jpeg), "jpg"), Some((3000, 4000)));
}

#[test]
fn test_media_probe_mp4_landscape_and_rotated_shorts() {
    let identity = [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30];
    // Include a large mdat box before moov to verify box skipping
    let mp4_landscape = build_synthetic_mp4(1920, 1080, identity, 64 * 1024);
    assert_eq!(
        probe_reader(&mut Cursor::new(&mp4_landscape), "mp4"),
        Some((1920, 1080))
    );

    // 90-degree rotated Shorts video: coded 1920x1080 + rotation matrix -> 1080x1920 Vertical/Shorts!
    let rot90 = [0, 1 << 16, 0, -(1 << 16), 0, 0, 0, 0, 1 << 30];
    let mp4_shorts = build_synthetic_mp4(1920, 1080, rot90, 4096);
    let dims = probe_reader(&mut Cursor::new(&mp4_shorts), "mp4").unwrap();
    assert_eq!(dims, (1080, 1920));
    assert!(MediaOrientation::Vertical.matches(dims.0, dims.1));
    assert!(ResolutionTier::FullHd.matches(dims.0, dims.1));
}

#[test]
fn test_media_probe_mp4_stsd_fallback() {
    // tkhd has 0x0, so probe should fall back to mdia -> hdlr(vide) -> minf -> stbl -> stsd
    let tkhd = bmff_box(b"tkhd", &[0u8; 84]);

    let mut hdlr_payload = vec![0u8; 24];
    hdlr_payload[8..12].copy_from_slice(b"vide");
    let hdlr = bmff_box(b"hdlr", &hdlr_payload);

    let mut avc1_payload = vec![0u8; 28];
    avc1_payload[24..26].copy_from_slice(&3840u16.to_be_bytes());
    avc1_payload[26..28].copy_from_slice(&2160u16.to_be_bytes());
    let avc1 = bmff_box(b"avc1", &avc1_payload);

    let mut stsd_payload = vec![0u8; 8];
    stsd_payload[4..8].copy_from_slice(&1u32.to_be_bytes());
    stsd_payload.extend_from_slice(&avc1);
    let stsd = bmff_box(b"stsd", &stsd_payload);
    let stbl = bmff_box(b"stbl", &stsd);
    let minf = bmff_box(b"minf", &stbl);
    let mut mdia_payload = Vec::new();
    mdia_payload.extend_from_slice(&hdlr);
    mdia_payload.extend_from_slice(&minf);
    let mdia = bmff_box(b"mdia", &mdia_payload);

    let mut trak_payload = Vec::new();
    trak_payload.extend_from_slice(&tkhd);
    trak_payload.extend_from_slice(&mdia);
    let trak = bmff_box(b"trak", &trak_payload);
    let moov = bmff_box(b"moov", &trak);

    let mut mp4 = bmff_box(b"ftyp", b"isom\x00\x00\x02\x00isom");
    mp4.extend_from_slice(&moov);
    assert_eq!(probe_reader(&mut Cursor::new(&mp4), "mp4"), Some((3840, 2160)));
}

// ============================================================================
// Index Save/Load/Query Round-Trip & Live Temp-Directory Scan Tests
// ============================================================================

#[test]
fn test_index_round_trip_and_query() {
    let root = TempDirGuard::new("idx_root");
    let data = TempDirGuard::new("idx_data");

    let sub = root.path().join("clips");
    fs::create_dir_all(&sub).unwrap();

    let identity = [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30];
    let rot90 = [0, 1 << 16, 0, -(1 << 16), 0, 0, 0, 0, 1 << 30];

    fs::write(
        root.path().join("readme.txt"),
        b"hello octoking",
    )
    .unwrap();
    fs::write(
        sub.join("landscape_hd.mp4"),
        build_synthetic_mp4(1280, 720, identity, 128),
    )
    .unwrap();
    fs::write(
        sub.join("phone_short.mp4"),
        build_synthetic_mp4(1920, 1080, rot90, 128),
    )
    .unwrap();

    let built = build_index_sync(root.path(), true);
    assert_eq!(built.entries.len(), 3);
    save_index(data.path(), &built).unwrap();

    let loaded = load_index(data.path(), root.path(), true).expect("index should load");
    assert_eq!(loaded.entries.len(), 3);

    let q_shorts = SearchQuery {
        kind: FileKind::Videos,
        orientation: MediaOrientation::Vertical,
        resolution_tier: ResolutionTier::FullHd,
        ..Default::default()
    };
    let hits = query_index(&loaded, q_shorts);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "phone_short.mp4");
    assert_eq!(hits[0].dims, Some((1080, 1920)));
}

#[test]
fn test_live_temp_directory_scan_filters() {
    let root = TempDirGuard::new("live_scan");
    let nested = root.path().join("nested");
    fs::create_dir_all(&nested).unwrap();

    let identity = [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30];
    let rot90 = [0, 1 << 16, 0, -(1 << 16), 0, 0, 0, 0, 1 << 30];

    fs::write(root.path().join("notes.md"), b"# Notes").unwrap();
    fs::write(root.path().join("banner.png"), build_synthetic_png(1920, 1080)).unwrap();
    fs::write(
        nested.join("vlog.mp4"),
        build_synthetic_mp4(1920, 1080, identity, 64),
    )
    .unwrap();
    fs::write(
        nested.join("short_clip.mp4"),
        build_synthetic_mp4(1920, 1080, rot90, 64),
    )
    .unwrap();
    fs::write(nested.join("sd_clip.mkv"), build_synthetic_mkv(640, 480)).unwrap();

    // 1. Extension filter
    let q_ext = SearchQuery {
        extensions: SearchQuery::parse_extensions(".md, png"),
        include_subfolders: true,
        ..Default::default()
    };
    let res_ext = scan_sync(root.path(), q_ext);
    assert_eq!(res_ext.len(), 2);

    // 2. Kind filter (Videos)
    let q_vid = SearchQuery {
        kind: FileKind::Videos,
        include_subfolders: true,
        ..Default::default()
    };
    let res_vid = scan_sync(root.path(), q_vid);
    assert_eq!(res_vid.len(), 3);

    // 3. Resolution + Shorts filter
    let q_shorts = SearchQuery {
        kind: FileKind::Videos,
        orientation: MediaOrientation::Vertical,
        resolution_tier: ResolutionTier::FullHd,
        include_subfolders: true,
        ..Default::default()
    };
    let res_shorts = scan_sync(root.path(), q_shorts);
    assert_eq!(res_shorts.len(), 1);
    assert_eq!(res_shorts[0].name, "short_clip.mp4");
    assert_eq!(res_shorts[0].dims, Some((1080, 1920)));

    // 4. Non-recursive scan
    let q_top = SearchQuery {
        include_subfolders: false,
        ..Default::default()
    };
    let res_top = scan_sync(root.path(), q_top);
    assert_eq!(res_top.len(), 2);
}

// ============================================================================
// UI Polish Helpers: Column Width, Auto-Fit, Size & Media Detail Formatting
// ============================================================================

#[test]
fn test_column_width_clamp_and_resize() {
    use crate::{
        clamp_col_width, resize_col_width, COL_WIDTH_MAX, COL_WIDTH_MIN, DEFAULT_COL_WIDTHS,
    };

    for &w in &DEFAULT_COL_WIDTHS {
        assert!(w >= COL_WIDTH_MIN && w <= COL_WIDTH_MAX);
    }

    assert_eq!(clamp_col_width(10.0), COL_WIDTH_MIN);
    assert_eq!(clamp_col_width(-50.0), COL_WIDTH_MIN);
    assert_eq!(clamp_col_width(f32::NAN), COL_WIDTH_MIN);
    assert_eq!(clamp_col_width(250.0), 250.0);
    assert_eq!(clamp_col_width(2000.0), COL_WIDTH_MAX);
    assert_eq!(clamp_col_width(f32::INFINITY), COL_WIDTH_MAX);

    assert_eq!(resize_col_width(260.0, 40.0), 300.0);
    assert_eq!(resize_col_width(260.0, -300.0), COL_WIDTH_MIN);
    assert_eq!(resize_col_width(1350.0, 200.0), COL_WIDTH_MAX);
    assert_eq!(resize_col_width(120.0, f32::NAN), 120.0);
}

#[test]
fn test_column_auto_fit_helper() {
    use crate::{compute_auto_fit_width, AUTO_FIT_CAP, COL_WIDTH_MIN};

    // Empty rows -> fits to header width + padding (clamped to min)
    assert_eq!(compute_auto_fit_width(20.0, std::iter::empty(), 10.0, AUTO_FIT_CAP), COL_WIDTH_MIN);
    assert_eq!(compute_auto_fit_width(60.0, std::iter::empty(), 18.0, AUTO_FIT_CAP), 78.0);

    // Widest visible cell wins
    let fit = compute_auto_fit_width(50.0, [110.0, 340.0, 220.0], 18.0, AUTO_FIT_CAP);
    assert_eq!(fit, 358.0);

    // Respects clean cap and ignores non-finite values
    let capped = compute_auto_fit_width(50.0, [200.0, f32::NAN, f32::INFINITY, 2500.0], 18.0, AUTO_FIT_CAP);
    assert_eq!(capped, AUTO_FIT_CAP);
}

#[test]
fn test_exact_byte_and_human_size_formatting() {
    use crate::{format_size_detailed, format_u64_with_commas};

    assert_eq!(format_u64_with_commas(0), "0");
    assert_eq!(format_u64_with_commas(999), "999");
    assert_eq!(format_u64_with_commas(1_000), "1,000");
    assert_eq!(format_u64_with_commas(1_488_123), "1,488,123");

    assert_eq!(format_size_detailed(0), "0 bytes");
    assert_eq!(format_size_detailed(1), "1 byte");
    assert_eq!(format_size_detailed(512), "512 bytes");
    assert_eq!(format_size_detailed(1536), "1.50 KB (1,536 bytes)");
    assert_eq!(format_size_detailed(1_488_123), "1.42 MB (1,488,123 bytes)");
    assert_eq!(
        format_size_detailed(2 * 1024 * 1024 * 1024 + 512),
        "2.00 GB (2,147,484,160 bytes)"
    );
}

#[test]
fn test_media_detail_summary_formatting() {
    use crate::format_media_detail_summary;

    assert_eq!(
        format_media_detail_summary(Some((1080, 1920)), FileKind::Videos, true).as_deref(),
        Some("1080 x 1920 px  |  9:16 Vertical / Shorts  |  Full HD")
    );
    assert_eq!(
        format_media_detail_summary(Some((1920, 1080)), FileKind::Images, true).as_deref(),
        Some("1920 x 1080 px  |  16:9 Landscape  |  Full HD")
    );
    assert_eq!(
        format_media_detail_summary(Some((3840, 2160)), FileKind::Videos, true).as_deref(),
        Some("3840 x 2160 px  |  16:9 Landscape  |  4K UHD")
    );
    assert_eq!(
        format_media_detail_summary(Some((1280, 720)), FileKind::Videos, true).as_deref(),
        Some("1280 x 720 px  |  16:9 Landscape  |  HD")
    );
    assert_eq!(
        format_media_detail_summary(Some((640, 480)), FileKind::Images, true).as_deref(),
        Some("640 x 480 px  |  4:3 Landscape  |  SD")
    );
    assert_eq!(
        format_media_detail_summary(Some((1080, 1080)), FileKind::Images, true).as_deref(),
        Some("1080 x 1080 px  |  1:1 Square  |  Full HD")
    );
    assert_eq!(
        format_media_detail_summary(None, FileKind::Videos, false).as_deref(),
        Some("Probing media dimensions...")
    );
    assert_eq!(
        format_media_detail_summary(None, FileKind::Videos, true).as_deref(),
        Some("Dimensions unavailable")
    );
    assert_eq!(format_media_detail_summary(None, FileKind::Docs, false), None);
}

#[test]
fn test_search_on_open_file_sets_look_in_and_clears_stale_status() {
    use octoking_core::{OctoModule, ServiceContext, SettingsStore};

    let root = TempDirGuard::new("open_file");
    let sub = root.path().join("sub");
    fs::create_dir_all(&sub).unwrap();
    let sample_file = sub.join("hello.txt");
    fs::write(&sample_file, b"hi").unwrap();

    let data_dir = TempDirGuard::new("open_file_data");
    let settings = SettingsStore::load_or_default(data_dir.path().to_path_buf());
    let mut ctx = ServiceContext::new(egui::Context::default(), settings);

    let mut module = crate::SearchModule::new();
    module.status_note = "Indexed query: 42 entries in 5 ms".to_string();
    module.last_scan_used_index = true;

    module.on_open_file(&sub, &mut ctx).unwrap();
    assert_eq!(module.look_in, sub.to_string_lossy());
    assert_eq!(module.status_note, "Ready");
    assert!(!module.last_scan_used_index);

    module.status_note = "Stale".to_string();
    module.on_open_file(&sample_file, &mut ctx).unwrap();
    assert_eq!(module.look_in, sub.to_string_lossy());
    assert_eq!(module.status_note, "Ready");
}
