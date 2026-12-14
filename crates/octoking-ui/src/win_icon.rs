use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{ColorImage, TextureHandle, TextureOptions};

/// Lazily extracts and caches 32x32 RGBA native Windows shell icons for files,
/// executables, and folders. Falls back to `None` on non-Windows or on error.
#[derive(Default)]
pub struct WinIconCache {
    textures: HashMap<PathBuf, Option<TextureHandle>>,
}

impl WinIconCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, ctx: &egui::Context, path: &Path) -> Option<&TextureHandle> {
        if !self.textures.contains_key(path) {
            let tex = load_native_icon_texture(ctx, path);
            self.textures.insert(path.to_path_buf(), tex);
        }
        self.textures.get(path).and_then(|opt| opt.as_ref())
    }

    pub fn invalidate(&mut self, path: &Path) {
        self.textures.remove(path);
    }
}

fn load_native_icon_texture(ctx: &egui::Context, path: &Path) -> Option<TextureHandle> {
    let (w, h, rgba) = extract_icon_rgba_32(path)?;
    let image = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    Some(ctx.load_texture(
        format!("octoking_win_icon_{}", path.display()),
        image,
        TextureOptions::LINEAR,
    ))
}

#[cfg(target_os = "windows")]
fn extract_icon_rgba_32(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    win32::extract_shell_icon_rgba(path).map(|(w, h, rgba)| {
        if w == 32 && h == 32 {
            (w, h, rgba)
        } else {
            (32, 32, resize_rgba_bilinear(&rgba, w, h, 32, 32))
        }
    })
}

#[cfg(not(target_os = "windows"))]
fn extract_icon_rgba_32(_path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    None
}

#[cfg(target_os = "windows")]
fn resize_rgba_bilinear(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; dst_w * dst_h * 4];
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return out;
    }
    let scale_x = src_w as f32 / dst_w as f32;
    let scale_y = src_h as f32 / dst_h as f32;

    for dy in 0..dst_h {
        let sy = ((dy as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (src_h - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = sy - y0 as f32;

        for dx in 0..dst_w {
            let sx = ((dx as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (src_w - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(src_w - 1);
            let fx = sx - x0 as f32;

            let i00 = (y0 * src_w + x0) * 4;
            let i10 = (y0 * src_w + x1) * 4;
            let i01 = (y1 * src_w + x0) * 4;
            let i11 = (y1 * src_w + x1) * 4;

            let dst_idx = (dy * dst_w + dx) * 4;
            for c in 0..4 {
                let p00 = src[i00 + c] as f32;
                let p10 = src[i10 + c] as f32;
                let p01 = src[i01 + c] as f32;
                let p11 = src[i11 + c] as f32;
                let top = p00 + (p10 - p00) * fx;
                let bot = p01 + (p11 - p01) * fx;
                let val = top + (bot - top) * fy;
                out[dst_idx + c] = val.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
#[allow(clippy::upper_case_acronyms)]
mod win32 {
    use core::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type HWND = *mut c_void;
    type HICON = *mut c_void;
    type HBITMAP = *mut c_void;
    type HDC = *mut c_void;
    type HGDIOBJ = *mut c_void;
    type BOOL = i32;
    type DWORD = u32;
    type UINT = u32;
    type LONG = i32;
    type WORD = u16;

    const MAX_PATH: usize = 260;
    const SHGFI_ICON: UINT = 0x0000_0100;
    const SHGFI_LARGEICON: UINT = 0x0000_0000;
    const BI_RGB: DWORD = 0;
    const DIB_RGB_COLORS: UINT = 0;

    #[repr(C)]
    struct SHFILEINFOW {
        h_icon: HICON,
        i_icon: i32,
        dw_attributes: DWORD,
        sz_display_name: [u16; MAX_PATH],
        sz_type_name: [u16; 80],
    }

    #[repr(C)]
    struct ICONINFO {
        f_icon: BOOL,
        x_hotspot: DWORD,
        y_hotspot: DWORD,
        hbm_mask: HBITMAP,
        hbm_color: HBITMAP,
    }

    #[repr(C)]
    struct BITMAP {
        bm_type: LONG,
        bm_width: LONG,
        bm_height: LONG,
        bm_width_bytes: LONG,
        bm_planes: WORD,
        bm_bits_pixel: WORD,
        bm_bits: *mut c_void,
    }

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: DWORD,
        bi_width: LONG,
        bi_height: LONG,
        bi_planes: WORD,
        bi_bit_count: WORD,
        bi_compression: DWORD,
        bi_size_image: DWORD,
        bi_x_pels_per_meter: LONG,
        bi_y_pels_per_meter: LONG,
        bi_clr_used: DWORD,
        bi_clr_important: DWORD,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [DWORD; 1],
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(
            psz_path: *const u16,
            dw_file_attributes: DWORD,
            psfi: *mut SHFILEINFOW,
            cb_file_info: UINT,
            u_flags: UINT,
        ) -> usize;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetIconInfo(h_icon: HICON, piconinfo: *mut ICONINFO) -> BOOL;
        fn DestroyIcon(h_icon: HICON) -> BOOL;
        fn GetDC(h_wnd: HWND) -> HDC;
        fn ReleaseDC(h_wnd: HWND, h_dc: HDC) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetObjectW(h: HGDIOBJ, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: HDC,
            hbm: HBITMAP,
            start: UINT,
            c_lines: UINT,
            lpv_bits: *mut c_void,
            lpbmi: *mut BITMAPINFO,
            usage: UINT,
        ) -> i32;
        fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    }

    struct IconGuard(HICON);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DestroyIcon(self.0);
                }
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    ReleaseDC(core::ptr::null_mut(), self.0);
                }
            }
        }
    }

    fn top_down_bmi(width: LONG, height: LONG) -> BITMAPINFO {
        BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: size_of::<BITMAPINFOHEADER>() as DWORD,
                bi_width: width,
                bi_height: -height,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        }
    }

    fn get_bitmap_info(hbm: HBITMAP) -> Option<BITMAP> {
        let mut bm = unsafe { core::mem::zeroed::<BITMAP>() };
        let res = unsafe {
            GetObjectW(
                hbm,
                size_of::<BITMAP>() as i32,
                (&mut bm as *mut BITMAP).cast(),
            )
        };
        if res == 0 {
            None
        } else {
            Some(bm)
        }
    }

    pub fn extract_shell_icon_rgba(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut shfi = unsafe { core::mem::zeroed::<SHFILEINFOW>() };
        let ok = unsafe {
            SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut shfi,
                size_of::<SHFILEINFOW>() as UINT,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ok == 0 || shfi.h_icon.is_null() {
            return None;
        }
        let icon_guard = IconGuard(shfi.h_icon);

        let mut icon_info = unsafe { core::mem::zeroed::<ICONINFO>() };
        if unsafe { GetIconInfo(icon_guard.0, &mut icon_info) } == 0 {
            return None;
        }
        let mask_guard = BitmapGuard(icon_info.hbm_mask);
        let color_guard = BitmapGuard(icon_info.hbm_color);

        let hdc = unsafe { GetDC(core::ptr::null_mut()) };
        if hdc.is_null() {
            return None;
        }
        let dc_guard = DcGuard(hdc);

        if !color_guard.0.is_null() {
            let bm = get_bitmap_info(color_guard.0)?;
            let w = bm.bm_width;
            let h = bm.bm_height.abs();
            if w <= 0 || h <= 0 || w > 256 || h > 256 {
                return None;
            }
            let pixel_count = (w as usize) * (h as usize);
            let mut color_bgra = vec![0u8; pixel_count * 4];
            let mut bmi = top_down_bmi(w, h);
            let lines = unsafe {
                GetDIBits(
                    dc_guard.0,
                    color_guard.0,
                    0,
                    h as UINT,
                    color_bgra.as_mut_ptr().cast(),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            if lines == 0 {
                return None;
            }

            let all_alpha_zero = color_bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
            let mut mask_bgra: Option<Vec<u8>> = None;
            if all_alpha_zero && !mask_guard.0.is_null() {
                if let Some(mask_bm) = get_bitmap_info(mask_guard.0) {
                    if mask_bm.bm_width == w && mask_bm.bm_height.abs() >= h {
                        let mut buf = vec![0u8; pixel_count * 4];
                        let mut mask_bmi = top_down_bmi(w, h);
                        let m_lines = unsafe {
                            GetDIBits(
                                dc_guard.0,
                                mask_guard.0,
                                0,
                                h as UINT,
                                buf.as_mut_ptr().cast(),
                                &mut mask_bmi,
                                DIB_RGB_COLORS,
                            )
                        };
                        if m_lines > 0 {
                            mask_bgra = Some(buf);
                        }
                    }
                }
            }

            let mut rgba = vec![0u8; pixel_count * 4];
            for i in 0..pixel_count {
                let b = color_bgra[i * 4];
                let g = color_bgra[i * 4 + 1];
                let r = color_bgra[i * 4 + 2];
                let a = if let Some(ref mask) = mask_bgra {
                    // Legacy icon with 0-alpha channel: hbmMask 0 = foreground, 1 = transparent
                    if mask[i * 4 + 2] == 0 {
                        255
                    } else {
                        0
                    }
                } else {
                    color_bgra[i * 4 + 3]
                };

                if mask_bgra.is_some() && a == 0 {
                    rgba[i * 4] = 0;
                    rgba[i * 4 + 1] = 0;
                    rgba[i * 4 + 2] = 0;
                    rgba[i * 4 + 3] = 0;
                } else {
                    rgba[i * 4] = r;
                    rgba[i * 4 + 1] = g;
                    rgba[i * 4 + 2] = b;
                    rgba[i * 4 + 3] = a;
                }
            }
            Some((w as usize, h as usize, rgba))
        } else if !mask_guard.0.is_null() {
            // Pure monochrome icon: hbmMask holds AND mask (top half) + XOR mask (bottom half)
            let bm = get_bitmap_info(mask_guard.0)?;
            let w = bm.bm_width;
            let total_h = bm.bm_height.abs();
            let h = total_h / 2;
            if w <= 0 || h <= 0 || w > 256 || h > 256 {
                return None;
            }
            let mut mask_bgra = vec![0u8; (w as usize) * (total_h as usize) * 4];
            let mut bmi = top_down_bmi(w, total_h);
            let lines = unsafe {
                GetDIBits(
                    dc_guard.0,
                    mask_guard.0,
                    0,
                    total_h as UINT,
                    mask_bgra.as_mut_ptr().cast(),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            if lines == 0 {
                return None;
            }

            let wu = w as usize;
            let hu = h as usize;
            let mut rgba = vec![0u8; wu * hu * 4];
            for y in 0..hu {
                for x in 0..wu {
                    let and_white = mask_bgra[(y * wu + x) * 4 + 2] != 0;
                    let xor_white = mask_bgra[((y + hu) * wu + x) * 4 + 2] != 0;
                    let dst = (y * wu + x) * 4;
                    match (and_white, xor_white) {
                        (false, false) => {
                            rgba[dst..dst + 4].copy_from_slice(&[0, 0, 0, 255]);
                        }
                        (false, true) | (true, true) => {
                            rgba[dst..dst + 4].copy_from_slice(&[255, 255, 255, 255]);
                        }
                        (true, false) => {
                            rgba[dst..dst + 4].copy_from_slice(&[0, 0, 0, 0]);
                        }
                    }
                }
            }
            Some((wu, hu, rgba))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn extracts_native_windows_32x32_icon_for_exe_and_folder() {
        let exe = std::env::current_exe().expect("current_exe");
        let (w, h, rgba) = extract_icon_rgba_32(&exe).expect("exe icon");
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));

        let dir = std::env::temp_dir();
        let (dw, dh, dir_rgba) = extract_icon_rgba_32(&dir).expect("folder icon");
        assert_eq!((dw, dh), (32, 32));
        assert_eq!(dir_rgba.len(), 32 * 32 * 4);
        assert!(dir_rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }

    #[test]
    fn missing_path_returns_none_cleanly() {
        let missing = PathBuf::from(r"Z:\definitely_nonexistent_octoking_path_12345.xyz");
        assert!(extract_icon_rgba_32(&missing).is_none());
    }
}
