use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Probes image or video pixel dimensions `(width, height)` by reading only the
/// minimal container/header bytes needed. Never spawns external processes or
/// decodes full media frames.
pub fn probe_dimensions(path: &Path) -> Option<(u32, u32)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    probe_dimensions_with_ext(path, &ext)
}

pub fn probe_dimensions_with_ext(path: &Path, ext: &str) -> Option<(u32, u32)> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::with_capacity(8192, file);
    probe_reader(&mut reader, ext)
}

pub fn probe_reader<R: Read + Seek>(reader: &mut R, ext: &str) -> Option<(u32, u32)> {
    match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" => probe_png(reader),
        "bmp" => probe_bmp(reader),
        "gif" => probe_gif(reader),
        "jpg" | "jpeg" => probe_jpeg(reader),
        "webp" => probe_webp(reader),
        "mp4" | "mov" | "m4v" | "3gp" => probe_mp4(reader),
        "mkv" | "webm" => probe_mkv(reader),
        "avi" => probe_avi(reader),
        _ => None,
    }
}

fn probe_png<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let mut buf = [0u8; 24];
    reader.read_exact(&mut buf).ok()?;
    if &buf[0..8] != b"\x89PNG\r\n\x1a\n" || &buf[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
    let h = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

fn probe_bmp<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let mut buf = [0u8; 26];
    reader.read_exact(&mut buf).ok()?;
    if &buf[0..2] != b"BM" {
        return None;
    }
    let dib_size = u32::from_le_bytes([buf[14], buf[15], buf[16], buf[17]]);
    if dib_size == 12 {
        // OS/2 BITMAPCOREHEADER
        let w = u16::from_le_bytes([buf[18], buf[19]]) as u32;
        let h = u16::from_le_bytes([buf[20], buf[21]]) as u32;
        (w > 0 && h > 0).then_some((w, h))
    } else if dib_size >= 40 {
        // BITMAPINFOHEADER / V4 / V5 (height can be negative for top-down)
        let w = i32::from_le_bytes([buf[18], buf[19], buf[20], buf[21]]).unsigned_abs();
        let h = i32::from_le_bytes([buf[22], buf[23], buf[24], buf[25]]).unsigned_abs();
        (w > 0 && h > 0).then_some((w, h))
    } else {
        None
    }
}

fn probe_gif<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let mut buf = [0u8; 10];
    reader.read_exact(&mut buf).ok()?;
    if &buf[0..6] != b"GIF87a" && &buf[0..6] != b"GIF89a" {
        return None;
    }
    let w = u16::from_le_bytes([buf[6], buf[7]]) as u32;
    let h = u16::from_le_bytes([buf[8], buf[9]]) as u32;
    (w > 0 && h > 0).then_some((w, h))
}

fn probe_webp<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let mut header = [0u8; 30];
    reader.read_exact(&mut header).ok()?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return None;
    }
    let chunk_id = &header[12..16];
    let payload = &header[20..30];
    match chunk_id {
        b"VP8 " => {
            if payload[3] == 0x9D && payload[4] == 0x01 && payload[5] == 0x2A {
                let w = (u16::from_le_bytes([payload[6], payload[7]]) & 0x3FFF) as u32;
                let h = (u16::from_le_bytes([payload[8], payload[9]]) & 0x3FFF) as u32;
                (w > 0 && h > 0).then_some((w, h))
            } else {
                None
            }
        }
        b"VP8L" => {
            if payload[0] == 0x2F {
                let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                let w = (bits & 0x3FFF) + 1;
                let h = ((bits >> 14) & 0x3FFF) + 1;
                (w > 0 && h > 0).then_some((w, h))
            } else {
                None
            }
        }
        b"VP8X" => {
            let w = (payload[4] as u32 | ((payload[5] as u32) << 8) | ((payload[6] as u32) << 16)) + 1;
            let h = (payload[7] as u32 | ((payload[8] as u32) << 8) | ((payload[9] as u32) << 16)) + 1;
            (w > 0 && h > 0).then_some((w, h))
        }
        _ => None,
    }
}

fn probe_jpeg<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let mut soi = [0u8; 2];
    reader.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }

    let mut exif_swap = false;
    let mut b = [0u8; 1];

    loop {
        // Find next 0xFF marker prefix
        if reader.read_exact(&mut b).is_err() {
            break;
        }
        if b[0] != 0xFF {
            continue;
        }
        // Skip fill 0xFF bytes
        loop {
            if reader.read_exact(&mut b).is_err() {
                return None;
            }
            if b[0] != 0xFF {
                break;
            }
        }

        let marker = b[0];
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            // EOI or SOS
            break;
        }

        let mut len_buf = [0u8; 2];
        reader.read_exact(&mut len_buf).ok()?;
        let seg_len = u16::from_be_bytes(len_buf) as usize;
        if seg_len < 2 {
            break;
        }
        let payload_len = seg_len - 2;

        if marker == 0xE1 && payload_len >= 14 && payload_len <= 65536 {
            let mut app1 = vec![0u8; payload_len];
            reader.read_exact(&mut app1).ok()?;
            if let Some(swap) = parse_exif_orientation_swap(&app1) {
                exif_swap = swap;
            }
        } else if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) {
            if payload_len < 5 {
                return None;
            }
            let mut sof = [0u8; 5];
            reader.read_exact(&mut sof).ok()?;
            let h = u16::from_be_bytes([sof[1], sof[2]]) as u32;
            let w = u16::from_be_bytes([sof[3], sof[4]]) as u32;
            if w > 0 && h > 0 {
                return Some(if exif_swap { (h, w) } else { (w, h) });
            }
            return None;
        } else {
            reader.seek(SeekFrom::Current(payload_len as i64)).ok()?;
        }
    }

    None
}

fn parse_exif_orientation_swap(app1: &[u8]) -> Option<bool> {
    if app1.len() < 14 || &app1[0..6] != b"Exif\0\0" {
        return None;
    }
    let tiff = &app1[6..];
    let little_endian = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let bytes = tiff.get(off..off + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([bytes[0], bytes[1]])
        } else {
            u16::from_be_bytes([bytes[0], bytes[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let bytes = tiff.get(off..off + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        } else {
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        })
    };

    if read_u16(2)? != 0x002A {
        return None;
    }
    let ifd0_off = read_u32(4)? as usize;
    let count = read_u16(ifd0_off)? as usize;
    for i in 0..count {
        let entry_off = ifd0_off + 2 + i * 12;
        let tag = read_u16(entry_off)?;
        if tag == 0x0112 {
            let orientation = read_u16(entry_off + 8)?;
            return Some(matches!(orientation, 5 | 6 | 7 | 8));
        }
    }
    None
}

// ============================================================================
// ISO BMFF (MP4 / MOV / M4V / 3GP)
// ============================================================================

fn probe_mp4<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    reader.seek(SeekFrom::Start(0)).ok()?;

    let mut pos = 0u64;
    while pos + 8 <= file_len {
        let (box_type, payload_start, box_end) = read_bmff_box_header(reader, pos, file_len)?;
        if &box_type == b"moov" {
            if let Some(dims) = parse_moov(reader, payload_start, box_end) {
                return Some(dims);
            }
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
        reader.seek(SeekFrom::Start(pos)).ok()?;
    }
    None
}

fn read_bmff_box_header<R: Read + Seek>(
    reader: &mut R,
    pos: u64,
    parent_end: u64,
) -> Option<([u8; 4], u64, u64)> {
    reader.seek(SeekFrom::Start(pos)).ok()?;
    let mut hdr = [0u8; 8];
    reader.read_exact(&mut hdr).ok()?;
    let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
    let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];

    let (payload_start, box_end) = if size32 == 1 {
        let mut ext = [0u8; 8];
        reader.read_exact(&mut ext).ok()?;
        let size64 = u64::from_be_bytes(ext);
        if size64 < 16 {
            return None;
        }
        (pos + 16, pos.saturating_add(size64).min(parent_end))
    } else if size32 == 0 {
        (pos + 8, parent_end)
    } else {
        if size32 < 8 {
            return None;
        }
        (pos + 8, pos.saturating_add(size32).min(parent_end))
    };

    if payload_start > box_end {
        return None;
    }
    Some((box_type, payload_start, box_end))
}

fn parse_moov<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    while pos + 8 <= end {
        let (box_type, payload_start, box_end) = read_bmff_box_header(reader, pos, end)?;
        if &box_type == b"trak" {
            if let Some(dims) = parse_trak(reader, payload_start, box_end) {
                return Some(dims);
            }
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    None
}

struct TkhdInfo {
    width: u32,
    height: u32,
    rotated_90_270: bool,
}

fn parse_trak<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    let mut tkhd: Option<TkhdInfo> = None;
    let mut is_video_track = false;
    let mut stsd_dims: Option<(u32, u32)> = None;

    while pos + 8 <= end {
        let (box_type, payload_start, box_end) = read_bmff_box_header(reader, pos, end)?;
        match &box_type {
            b"tkhd" => {
                tkhd = parse_tkhd(reader, payload_start, box_end);
            }
            b"mdia" => {
                let (vid, s_dims) = parse_mdia(reader, payload_start, box_end);
                is_video_track = vid;
                stsd_dims = s_dims;
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }

    let rotated = tkhd.as_ref().map(|t| t.rotated_90_270).unwrap_or(false);
    let raw_dims = match tkhd {
        Some(ref t) if t.width > 0 && t.height > 0 => Some((t.width, t.height)),
        _ if is_video_track => stsd_dims,
        _ => None,
    }?;

    let (w, h) = raw_dims;
    if w == 0 || h == 0 {
        return None;
    }
    Some(if rotated { (h, w) } else { (w, h) })
}

fn parse_tkhd<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<TkhdInfo> {
    let len = (end - start) as usize;
    if len < 84 {
        return None;
    }
    reader.seek(SeekFrom::Start(start)).ok()?;
    let mut ver_flags = [0u8; 4];
    reader.read_exact(&mut ver_flags).ok()?;
    let version = ver_flags[0];

    let skip_after_version = match version {
        0 => 20 + 16, // creation/mod/id/res/dur (20) + reserved/layer/alt/vol/res (16)
        1 => 32 + 16, // 64-bit times & dur (32) + reserved/layer/alt/vol/res (16)
        _ => return None,
    };

    let needed = 4 + skip_after_version + 36 + 8;
    if len < needed {
        return None;
    }

    reader
        .seek(SeekFrom::Start(start + 4 + skip_after_version as u64))
        .ok()?;
    let mut buf = [0u8; 44];
    reader.read_exact(&mut buf).ok()?;

    let read_i32 = |idx: usize| -> i32 {
        i32::from_be_bytes([
            buf[idx * 4],
            buf[idx * 4 + 1],
            buf[idx * 4 + 2],
            buf[idx * 4 + 3],
        ])
    };
    let read_u32 = |off: usize| -> u32 {
        u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    };

    // 3x3 fixed-point 16.16 matrix: [a, b, 0, c, d, 0, tx, ty, w]
    let a = read_i32(0);
    let b = read_i32(1);
    let c = read_i32(3);
    let d = read_i32(4);

    let rotated_90_270 =
        b.unsigned_abs() > a.unsigned_abs() && c.unsigned_abs() > d.unsigned_abs();

    let w_fp = read_u32(36);
    let h_fp = read_u32(40);
    let width = ((w_fp as u64 + 0x8000) >> 16) as u32;
    let height = ((h_fp as u64 + 0x8000) >> 16) as u32;

    Some(TkhdInfo {
        width,
        height,
        rotated_90_270,
    })
}

fn parse_mdia<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> (bool, Option<(u32, u32)>) {
    let mut pos = start;
    let mut is_video = false;
    let mut stsd_dims = None;

    while pos + 8 <= end {
        let Some((box_type, payload_start, box_end)) = read_bmff_box_header(reader, pos, end)
        else {
            break;
        };
        match &box_type {
            b"hdlr" => {
                if box_end >= payload_start + 12 {
                    let mut buf = [0u8; 12];
                    if reader.seek(SeekFrom::Start(payload_start)).is_ok()
                        && reader.read_exact(&mut buf).is_ok()
                        && &buf[8..12] == b"vide"
                    {
                        is_video = true;
                    }
                }
            }
            b"minf" => {
                stsd_dims = parse_minf(reader, payload_start, box_end);
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }

    (is_video, stsd_dims)
}

fn parse_minf<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    while pos + 8 <= end {
        let (box_type, payload_start, box_end) = read_bmff_box_header(reader, pos, end)?;
        if &box_type == b"stbl" {
            return parse_stbl(reader, payload_start, box_end);
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    None
}

fn parse_stbl<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    while pos + 8 <= end {
        let (box_type, payload_start, box_end) = read_bmff_box_header(reader, pos, end)?;
        if &box_type == b"stsd" {
            return parse_stsd(reader, payload_start, box_end);
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    None
}

fn parse_stsd<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    if end - start < 8 {
        return None;
    }
    reader.seek(SeekFrom::Start(start)).ok()?;
    let mut hdr = [0u8; 8];
    reader.read_exact(&mut hdr).ok()?;
    let entry_count = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    if entry_count == 0 {
        return None;
    }

    let entry_start = start + 8;
    let (_coding, entry_payload, entry_end) = read_bmff_box_header(reader, entry_start, end)?;
    if entry_end - entry_payload < 28 {
        return None;
    }
    reader.seek(SeekFrom::Start(entry_payload)).ok()?;
    let mut vis = [0u8; 28];
    reader.read_exact(&mut vis).ok()?;
    // VisualSampleEntry: 6 reserved + 2 data_ref_idx + 16 pre_defined/reserved + 2 width + 2 height
    let w = u16::from_be_bytes([vis[24], vis[25]]) as u32;
    let h = u16::from_be_bytes([vis[26], vis[27]]) as u32;
    (w > 0 && h > 0).then_some((w, h))
}

// ============================================================================
// EBML (MKV / WebM)
// ============================================================================

fn probe_mkv<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    reader.seek(SeekFrom::Start(0)).ok()?;
    scan_ebml(reader, 0, file_len)
}

fn read_ebml_id<R: Read>(reader: &mut R) -> Option<(u32, u64)> {
    let mut first = [0u8; 1];
    reader.read_exact(&mut first).ok()?;
    let b0 = first[0];
    if b0 == 0 {
        return None;
    }
    let lz = b0.leading_zeros() as usize;
    if lz > 3 {
        return None;
    }
    let len = lz + 1;
    let mut val = b0 as u32;
    if len > 1 {
        let mut rest = [0u8; 3];
        reader.read_exact(&mut rest[..len - 1]).ok()?;
        for &byte in &rest[..len - 1] {
            val = (val << 8) | byte as u32;
        }
    }
    Some((val, len as u64))
}

fn read_ebml_size<R: Read>(reader: &mut R) -> Option<(Option<u64>, u64)> {
    let mut first = [0u8; 1];
    reader.read_exact(&mut first).ok()?;
    let b0 = first[0];
    if b0 == 0 {
        return None;
    }
    let lz = b0.leading_zeros() as usize;
    if lz > 7 {
        return None;
    }
    let len = lz + 1;
    let mask = if lz == 7 { 0u8 } else { (1u8 << (7 - lz)) - 1 };
    let mut val = (b0 & mask) as u64;
    let mut all_ones = val == mask as u64;
    if len > 1 {
        let mut rest = [0u8; 7];
        reader.read_exact(&mut rest[..len - 1]).ok()?;
        for &byte in &rest[..len - 1] {
            if byte != 0xFF {
                all_ones = false;
            }
            val = (val << 8) | byte as u64;
        }
    }
    if all_ones {
        Some((None, len as u64))
    } else {
        Some((Some(val), len as u64))
    }
}

fn read_ebml_uint<R: Read>(reader: &mut R, size: u64) -> Option<u64> {
    if size == 0 || size > 8 {
        return None;
    }
    let mut buf = [0u8; 8];
    let n = size as usize;
    reader.read_exact(&mut buf[..n]).ok()?;
    let mut val = 0u64;
    for &b in &buf[..n] {
        val = (val << 8) | b as u64;
    }
    Some(val)
}

fn scan_ebml<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    while pos < end {
        reader.seek(SeekFrom::Start(pos)).ok()?;
        let (id, id_len) = read_ebml_id(reader)?;
        let (size_opt, size_len) = read_ebml_size(reader)?;
        let payload_start = pos + id_len + size_len;
        let elem_end = match size_opt {
            Some(sz) => payload_start.saturating_add(sz).min(end),
            None => end,
        };
        if payload_start > elem_end {
            break;
        }

        match id {
            // Segment (0x18538067), Tracks (0x1654AE6B), TrackEntry (0xAE)
            0x18538067 | 0x1654AE6B | 0xAE => {
                if let Some(dims) = scan_ebml(reader, payload_start, elem_end) {
                    return Some(dims);
                }
            }
            // Video (0xE0)
            0xE0 => {
                if let Some(dims) = parse_ebml_video(reader, payload_start, elem_end) {
                    return Some(dims);
                }
            }
            _ => {}
        }

        if elem_end <= pos {
            break;
        }
        pos = elem_end;
    }
    None
}

fn parse_ebml_video<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pixel_w: Option<u32> = None;
    let mut pixel_h: Option<u32> = None;
    let mut display_w: Option<u32> = None;
    let mut display_h: Option<u32> = None;
    let mut display_unit: u64 = 0;

    let mut pos = start;
    while pos < end {
        reader.seek(SeekFrom::Start(pos)).ok()?;
        let (id, id_len) = read_ebml_id(reader)?;
        let (size_opt, size_len) = read_ebml_size(reader)?;
        let payload_start = pos + id_len + size_len;
        let sz = size_opt.unwrap_or(end.saturating_sub(payload_start));
        let elem_end = payload_start.saturating_add(sz).min(end);

        match id {
            0xB0 => pixel_w = read_ebml_uint(reader, sz).map(|v| v as u32),
            0xBA => pixel_h = read_ebml_uint(reader, sz).map(|v| v as u32),
            0x54B0 => display_w = read_ebml_uint(reader, sz).map(|v| v as u32),
            0x54BA => display_h = read_ebml_uint(reader, sz).map(|v| v as u32),
            0x54B2 => {
                if let Some(u) = read_ebml_uint(reader, sz) {
                    display_unit = u;
                }
            }
            _ => {}
        }

        if elem_end <= pos {
            break;
        }
        pos = elem_end;
    }

    match (pixel_w, pixel_h, display_w, display_h) {
        (Some(pw), Some(ph), Some(dw), Some(dh))
            if pw > 0 && ph > 0 && display_unit == 0 && dw == ph && dh == pw =>
        {
            // Explicit pixel display swap
            Some((dw, dh))
        }
        (Some(pw), Some(ph), _, _) if pw > 0 && ph > 0 => Some((pw, ph)),
        (_, _, Some(dw), Some(dh)) if dw > 0 && dh > 0 => Some((dw, dh)),
        _ => None,
    }
}

// ============================================================================
// RIFF AVI
// ============================================================================

fn probe_avi<R: Read + Seek>(reader: &mut R) -> Option<(u32, u32)> {
    let file_len = reader.seek(SeekFrom::End(0)).ok()?;
    reader.seek(SeekFrom::Start(0)).ok()?;
    let mut riff = [0u8; 12];
    reader.read_exact(&mut riff).ok()?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"AVI " {
        return None;
    }
    let riff_size = u32::from_le_bytes([riff[4], riff[5], riff[6], riff[7]]) as u64;
    let riff_end = 8u64.saturating_add(riff_size).min(file_len);
    scan_avi_chunks(reader, 12, riff_end)
}

fn scan_avi_chunks<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<(u32, u32)> {
    let mut pos = start;
    while pos + 8 <= end {
        reader.seek(SeekFrom::Start(pos)).ok()?;
        let mut hdr = [0u8; 8];
        reader.read_exact(&mut hdr).ok()?;
        let fourcc = &hdr[0..4];
        let size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
        let padded_size = (size + 1) & !1;
        let payload_start = pos + 8;
        let chunk_end = payload_start.saturating_add(padded_size).min(end);

        if fourcc == b"LIST" && size >= 4 {
            let mut list_type = [0u8; 4];
            reader.read_exact(&mut list_type).ok()?;
            if &list_type == b"hdrl" {
                if let Some(dims) = scan_avi_chunks(reader, payload_start + 4, chunk_end) {
                    return Some(dims);
                }
            }
        } else if fourcc == b"avih" && size >= 40 {
            let mut avih = [0u8; 40];
            reader.read_exact(&mut avih).ok()?;
            let w = u32::from_le_bytes([avih[32], avih[33], avih[34], avih[35]]);
            let h = u32::from_le_bytes([avih[36], avih[37], avih[38], avih[39]]);
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }

        if chunk_end <= pos {
            break;
        }
        pos = chunk_end;
    }
    None
}
