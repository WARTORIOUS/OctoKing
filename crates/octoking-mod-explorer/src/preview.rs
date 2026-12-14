use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use egui::{ColorImage, TextureHandle, TextureOptions};
use octoking_mod_search::filter::FileKind;

use crate::fs_worker::ExplorerEntry;
use crate::ops::{
    format_media_detail_summary, format_size_detailed, format_timestamp_detailed,
    is_image_viewer_supported, is_text_previewable,
};

const TEXT_SNIPPET_MAX_BYTES: usize = 8192;
const THUMB_MAX_DIM: u32 = 512;

pub enum PreviewContent {
    None,
    Folder,
    Text {
        snippet: String,
        truncated: bool,
    },
    ImageLoading,
    ImageReady {
        texture: TextureHandle,
        orig_w: u32,
        orig_h: u32,
    },
    ImageError(String),
    MediaDetails,
    GenericFile,
}

struct ImageLoadResult {
    path: PathBuf,
    outcome: Result<(ColorImage, u32, u32), String>,
}

pub struct PreviewState {
    pub active_path: Option<PathBuf>,
    pub content: PreviewContent,
    rx: Option<mpsc::Receiver<ImageLoadResult>>,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            active_path: None,
            content: PreviewContent::None,
            rx: None,
        }
    }
}

impl PreviewState {
    pub fn clear(&mut self) {
        self.active_path = None;
        self.content = PreviewContent::None;
        self.rx = None;
    }

    pub fn invalidate_path(&mut self, path: &Path) {
        if self.active_path.as_deref() == Some(path) {
            self.clear();
        }
    }

    pub fn poll(&mut self, egui_ctx: &egui::Context) {
        let Some(ref rx) = self.rx else {
            return;
        };
        if let Ok(res) = rx.try_recv() {
            self.rx = None;
            if self.active_path.as_ref() == Some(&res.path) {
                self.content = match res.outcome {
                    Ok((img, orig_w, orig_h)) => {
                        let texture = egui_ctx.load_texture(
                            format!("octoking_explorer_preview_{}", res.path.display()),
                            img,
                            TextureOptions::LINEAR,
                        );
                        PreviewContent::ImageReady {
                            texture,
                            orig_w,
                            orig_h,
                        }
                    }
                    Err(err) => PreviewContent::ImageError(err),
                };
            }
        }
    }

    pub fn ensure_loaded(&mut self, entry: Option<&ExplorerEntry>, egui_ctx: &egui::Context) {
        let Some(entry) = entry else {
            if self.active_path.is_some() {
                self.clear();
            }
            return;
        };

        if self.active_path.as_ref() == Some(&entry.path) {
            return;
        }

        self.active_path = Some(entry.path.clone());
        self.rx = None;

        if entry.is_dir {
            self.content = PreviewContent::Folder;
            return;
        }

        if is_image_viewer_supported(&entry.ext) {
            self.content = PreviewContent::ImageLoading;
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            let path = entry.path.clone();
            let ctx = egui_ctx.clone();
            thread::spawn(move || {
                let outcome = load_thumbnail(&path);
                let _ = tx.send(ImageLoadResult { path, outcome });
                ctx.request_repaint();
            });
            return;
        }

        if is_text_previewable(&entry.ext) {
            self.content = load_text_snippet(&entry.path);
            return;
        }

        if entry.kind == FileKind::Videos || entry.kind == FileKind::Images {
            self.content = PreviewContent::MediaDetails;
            return;
        }

        self.content = PreviewContent::GenericFile;
    }
}

fn load_text_snippet(path: &Path) -> PreviewContent {
    let Ok(file) = File::open(path) else {
        return PreviewContent::GenericFile;
    };
    let mut buf = Vec::with_capacity(TEXT_SNIPPET_MAX_BYTES);
    let mut take = file.take((TEXT_SNIPPET_MAX_BYTES + 1) as u64);
    if take.read_to_end(&mut buf).is_err() {
        return PreviewContent::GenericFile;
    }
    let truncated = buf.len() > TEXT_SNIPPET_MAX_BYTES;
    if truncated {
        buf.truncate(TEXT_SNIPPET_MAX_BYTES);
    }
    if buf.contains(&0) {
        return PreviewContent::GenericFile;
    }
    let snippet = String::from_utf8_lossy(&buf).into_owned();
    PreviewContent::Text { snippet, truncated }
}

fn load_thumbnail(path: &Path) -> Result<(ColorImage, u32, u32), String> {
    let img = image::open(path).map_err(|e| format!("Could not decode image: {e}"))?;
    let orig_w = img.width();
    let orig_h = img.height();
    let thumb = if orig_w > THUMB_MAX_DIM || orig_h > THUMB_MAX_DIM {
        img.thumbnail(THUMB_MAX_DIM, THUMB_MAX_DIM)
    } else {
        img
    };
    let rgba = thumb.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok((color_image, orig_w, orig_h))
}

pub fn render_preview_details(
    ui: &mut egui::Ui,
    entry: &ExplorerEntry,
    preview: &PreviewState,
    text_muted: egui::Color32,
) {
    ui.columns(2, |cols| {
        // Left column: File Metadata / Properties
        cols[0].vertical(|ui| {
            egui::ScrollArea::vertical()
                .id_salt("explorer_preview_meta_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("explorer_preview_meta_grid")
                        .num_columns(2)
                        .spacing([10.0, 3.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Name:").strong());
                            ui.label(egui::RichText::new(&entry.name).strong());
                            ui.end_row();

                            ui.label(egui::RichText::new("Type:").strong());
                            let type_label = if entry.is_dir {
                                "Folder".to_string()
                            } else if entry.ext.is_empty() {
                                format!("{} (no ext)", entry.kind.label())
                            } else {
                                format!("{} (.{})", entry.kind.label(), entry.ext)
                            };
                            ui.label(type_label);
                            ui.end_row();

                            if !entry.is_dir {
                                ui.label(egui::RichText::new("Size:").strong());
                                ui.label(format_size_detailed(entry.size));
                                ui.end_row();
                            }

                            ui.label(egui::RichText::new("Modified:").strong());
                            ui.label(format_timestamp_detailed(entry.modified_secs));
                            ui.end_row();

                            ui.label(egui::RichText::new("Created:").strong());
                            ui.label(format_timestamp_detailed(entry.created_secs));
                            ui.end_row();

                            if let Some(media) = format_media_detail_summary(entry) {
                                ui.label(egui::RichText::new("Media:").strong());
                                ui.label(media);
                                ui.end_row();
                            }

                            let mut attrs = Vec::new();
                            if entry.readonly {
                                attrs.push("Read-Only");
                            }
                            if entry.is_hidden {
                                attrs.push("Hidden");
                            }
                            if !attrs.is_empty() {
                                ui.label(egui::RichText::new("Attributes:").strong());
                                ui.label(attrs.join(", "));
                                ui.end_row();
                            }
                        });
                });
        });

        // Right column: Visual / Text Preview
        cols[1].vertical(|ui| match &preview.content {
            PreviewContent::None | PreviewContent::Folder => {
                ui.label(
                    egui::RichText::new("Folder selected — double-click to open.")
                        .color(text_muted),
                );
            }
            PreviewContent::ImageLoading => {
                ui.label(egui::RichText::new("Loading thumbnail...").color(text_muted));
            }
            PreviewContent::ImageError(err) => {
                ui.label(egui::RichText::new(err).color(text_muted));
            }
            PreviewContent::ImageReady {
                texture,
                orig_w,
                orig_h,
            } => {
                let avail = ui.available_size();
                let max_w = (avail.x - 8.0).max(48.0);
                let max_h = (avail.y - 22.0).max(48.0);
                let tex_sz = texture.size_vec2();
                let scale = (max_w / tex_sz.x).min(max_h / tex_sz.y).min(1.0);
                let draw_sz = tex_sz * scale;
                ui.label(
                    egui::RichText::new(format!("Image Preview ({orig_w} x {orig_h})"))
                        .small()
                        .color(text_muted),
                );
                ui.image(egui::load::SizedTexture::new(texture.id(), draw_sz));
            }
            PreviewContent::Text { snippet, truncated } => {
                let header = if *truncated {
                    "Text Preview (first 8 KB):"
                } else {
                    "Text Preview:"
                };
                ui.label(egui::RichText::new(header).small().color(text_muted));
                egui::ScrollArea::both()
                    .id_salt("explorer_preview_text_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(snippet).monospace().small())
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            }
            PreviewContent::MediaDetails => {
                let summary = format_media_detail_summary(entry)
                    .unwrap_or_else(|| "Media file".to_string());
                ui.label(egui::RichText::new("Media Header Info").strong());
                ui.label(summary);
                ui.label(
                    egui::RichText::new(
                        "Zero-lag header probe (video frames are never decoded during browse).",
                    )
                    .small()
                    .color(text_muted),
                );
            }
            PreviewContent::GenericFile => {
                ui.label(
                    egui::RichText::new("No inline preview for this file type.")
                        .color(text_muted),
                );
            }
        });
    });
}
