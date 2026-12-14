//! "Get Additional Programs" — a tiny, offline-friendly catalogue page.
//!
//! No networking, no telemetry: it only shows descriptions and opens links in the
//! user's default browser through `ModuleCommand::OpenUrl`.

use egui::{RichText, ScrollArea, Ui};
use octoking_core::{IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_separator, classic_status_bar,
    classic_status_pane,
};

pub const ARTICLE_URL: &str = "https://www.dwbeck.com/blog/pasteking.html";
pub const WEBSITE_URL: &str = "https://www.dwbeck.com";
pub const COFFEE_URL: &str = "https://www.paypal.me/dwbeck";

#[derive(Debug, Clone, Copy)]
pub struct LinkItem {
    pub label: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Program {
    pub name: &'static str,
    pub tagline: &'static str,
    pub about: &'static [&'static str],
    pub highlights: &'static [&'static str],
    pub install: &'static [&'static str],
    pub tip: &'static str,
    pub buttons: &'static [LinkItem],
}

pub const PROGRAMS: &[Program] = &[
    Program {
        name: "PasteKing",
        tagline: "Your one-click desktop helper (Windows)",
        about: &[
            "PasteKing keeps your frequently used text, website links, folders, and shortcuts one click away. \
             It is a free, open-source Windows productivity tool designed to eliminate repetitive typing: \
             form details, AI prompts, email templates, favourite websites, local folders, and quick commands \
             all live in one tidy window.",
        ],
        highlights: &[
            "One-click copy buttons: click any item and it is on your clipboard, ready to paste anywhere.",
            "Easy built-in editor: use the pencil icon to add, rename, reorder, or remove buttons.",
            "Folders and groups: keep personal items, work templates, and prompts neatly sorted.",
            "Launch websites and folders straight from PasteKing.",
            "Pin-on-top mode, plus Light and Dark themes.",
            "100% free and offline: no adverts, no sign-ins, no tracking.",
        ],
        install: &[
            "PasteKing_Setup_v1.0.0.exe (recommended): a normal Windows installer with a Start Menu / Desktop icon.",
            "PasteKing_Portable_v1.0.0.zip: no installation; unzip to a folder or USB stick and run PasteKing.exe.",
        ],
        tip: "First-time Windows tip: because this is free independent software, Windows may show \
              \"Windows protected your PC\". Click More info, then Run anyway.",
        buttons: &[
            LinkItem { label: "Download (GitHub)", url: "https://github.com/WARTORIOUS/PasteKing/releases/latest" },
            LinkItem { label: "Download (SourceForge)", url: "https://sourceforge.net/projects/pasteking/" },
            LinkItem { label: "Source Code", url: "https://github.com/WARTORIOUS/PasteKing/" },
            LinkItem { label: "Video Tutorial", url: "https://www.dwbeck.com/blog/pasteking.html#video-guide" },
        ],
    },
    Program {
        name: "SpeakKing",
        tagline: "Free offline text-to-speech reader (Windows, Mac & Linux)",
        about: &[
            "SpeakKing is a free, completely offline text-to-speech reader and audio exporter. Inspired by classic \
             reading programs like Speakonia, it reads e-books, web articles, long emails, PDFs, and study notes \
             aloud in natural human-sounding voices, right on your own computer.",
            "A modern neural voice engine (Kokoro-82M) lives inside the app, so there are no accounts, no internet \
             needed, no monthly bills, and nothing you read is uploaded anywhere.",
        ],
        highlights: &[
            "54 natural offline voices (British, American, European and Asian) plus a Voice Blender.",
            "Auto-Copy: highlight and copy text anywhere and SpeakKing starts reading it (easy to switch off).",
            "Big Play, Pause and Stop buttons, live highlighting, and Speed, Pitch and Volume sliders.",
            "Save Audio: turn long articles or book chapters into MP3 or WAV files.",
            "Custom pronunciation dictionary (Lexicon) for names and abbreviations.",
            "Light and Dark modes with Pin on Top.",
        ],
        install: &[
            "Windows 10 & 11: SpeakKing_Setup_v1.0.0.exe (about 437 MB because all 54 voices are included).",
            "Windows portable: SpeakKing_Portable_v1.0.0.zip, right-click, Extract All, then open SpeakKing.exe.",
            "Mac & Linux: SpeakKing_Mac_Linux_v1.0.0.zip. On a Mac run SpeakKing_Mac.command; on Linux run \
             install_and_run_linux.sh (the first launch sets up and downloads voices once; after that it is offline).",
        ],
        tip: "If Windows asks whether to run an unrecognised app, click More info, then Run anyway. \
              Antivirus may take a few extra seconds on first launch.",
        buttons: &[
            LinkItem { label: "Download (GitHub)", url: "https://github.com/WARTORIOUS/SpeakKing/releases/latest" },
            LinkItem { label: "Download (SourceForge)", url: "https://sourceforge.net/projects/speakking/" },
            LinkItem { label: "Source Code", url: "https://github.com/WARTORIOUS/SpeakKing" },
        ],
    },
];

pub const MORE_LINKS: &[LinkItem] = &[
    LinkItem { label: "PasteKing & SpeakKing — Full Guide & Article", url: ARTICLE_URL },
    LinkItem { label: "David William Beck — Official Website (dwbeck.com)", url: WEBSITE_URL },
    LinkItem { label: "More Projects & Portfolio", url: "https://www.dwbeck.com/previous_projects.html" },
    LinkItem { label: "Blog & Articles", url: "https://www.dwbeck.com/blog/index.html" },
    LinkItem { label: "OctoKing Releases on GitHub", url: "https://github.com/WARTORIOUS/OctoKing/releases/latest" },
    LinkItem { label: "All Open-Source Projects on GitHub (@WARTORIOUS)", url: "https://github.com/WARTORIOUS" },
    LinkItem { label: "YouTube Channel (@wartorious)", url: "https://www.youtube.com/@wartorious" },
    LinkItem { label: "Buy David a Coffee (PayPal — optional, zero pressure)", url: COFFEE_URL },
];

pub struct ProgramsModule {
    status: String,
}

impl Default for ProgramsModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgramsModule {
    pub fn new() -> Self {
        Self {
            status: "Links open in your default web browser.".to_string(),
        }
    }

    fn open(&mut self, ctx: &mut ServiceContext, url: &str) {
        ctx.push_command(ModuleCommand::OpenUrl(url.to_string()));
        self.status = format!("Opening {url}");
    }

    fn render_program(&mut self, ui: &mut Ui, ctx: &mut ServiceContext, p: &Program) {
        ui.add_space(6.0);
        ui.label(RichText::new(p.name).heading().strong());
        ui.label(RichText::new(p.tagline).italics());
        ui.add_space(4.0);
        for para in p.about {
            ui.label(*para);
            ui.add_space(3.0);
        }
        ui.label(RichText::new("Highlights").strong());
        for h in p.highlights {
            ui.label(format!("  \u{2022} {h}"));
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Which download?").strong());
        for line in p.install {
            ui.label(format!("  \u{2022} {line}"));
        }
        ui.add_space(3.0);
        ui.label(RichText::new(p.tip).small());
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for b in p.buttons {
                if classic_button(ui, b.label).on_hover_text(b.url).clicked() {
                    self.open(ctx, b.url);
                }
            }
        });
        ui.add_space(6.0);
        classic_separator(ui);
    }
}

impl OctoModule for ProgramsModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "programs",
            name: "Get Additional Programs",
            description: "Free offline tools by David William Beck: PasteKing and SpeakKing, with links.",
            category: ModuleCategory::Internet,
            icon: IconId::Programs,
            default_size: [720.0, 640.0],
            supported_extensions: &[],
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        let status_reserve = 32.0;
        let scroll_h = (ui.available_height() - status_reserve).max(120.0);

        bevel_frame_sunken(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("octoking_programs_scroll")
                .max_height(scroll_h - 8.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new("Get Additional Programs").heading().strong());
                            ui.label(
                                RichText::new("PasteKing & SpeakKing: Two Free, Offline Tools for Your Computer")
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                "Two free, privacy-friendly desktop programs built to make everyday computer tasks \
                                 simpler, with no subscriptions, no accounts, and no internet tracking. PasteKing \
                                 saves time on repetitive typing and shortcuts; SpeakKing reads books, articles, \
                                 and copied text out loud, completely offline.",
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if classic_button(ui, "Read Full Article")
                                    .on_hover_text(ARTICLE_URL)
                                    .clicked()
                                {
                                    self.open(ctx, ARTICLE_URL);
                                }
                                if classic_button(ui, "dwbeck.com")
                                    .on_hover_text(WEBSITE_URL)
                                    .clicked()
                                {
                                    self.open(ctx, WEBSITE_URL);
                                }
                                if classic_button(ui, "All GitHub Projects")
                                    .on_hover_text("https://github.com/WARTORIOUS")
                                    .clicked()
                                {
                                    self.open(ctx, "https://github.com/WARTORIOUS");
                                }
                                if classic_button(ui, "Buy David a Coffee")
                                    .on_hover_text(COFFEE_URL)
                                    .clicked()
                                {
                                    self.open(ctx, COFFEE_URL);
                                }
                                if classic_button(ui, "Copy Article Link")
                                    .on_hover_text("Copy article URL to clipboard")
                                    .clicked()
                                {
                                    match ctx.clipboard_set_text(ARTICLE_URL) {
                                        Ok(()) => {
                                            self.status = "Copied article link to clipboard.".to_string();
                                        }
                                        Err(e) => {
                                            self.status = format!("Clipboard error: {e}");
                                        }
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            classic_separator(ui);

                            for p in PROGRAMS {
                                self.render_program(ui, ctx, p);
                            }

                            ui.add_space(6.0);
                            ui.label(RichText::new("Free, private & open source").heading().strong());
                            ui.label(
                                "Both programs are completely free to use, share, and inspect. No subscriptions. \
                                 No telemetry. No cloud accounts. They are published openly under the MIT License \
                                 on GitHub and mirrored on SourceForge.",
                            );
                            ui.add_space(8.0);
                            ui.label(RichText::new("More Links & Projects by David William Beck").heading().strong());
                            for l in MORE_LINKS {
                                if ui.link(l.label).on_hover_text(l.url).clicked() {
                                    self.open(ctx, l.url);
                                }
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("OctoKing never downloads anything by itself: these buttons only open your web browser.")
                                    .small()
                                    .color(palette.text_muted),
                            );
                            ui.add_space(6.0);
                        });
                });
        });

        classic_status_bar(ui, |ui| {
            let w = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &self.status, w);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_urls() -> Vec<&'static str> {
        let mut v: Vec<&'static str> = vec![ARTICLE_URL, WEBSITE_URL, COFFEE_URL];
        for p in PROGRAMS {
            v.extend(p.buttons.iter().map(|b| b.url));
        }
        v.extend(MORE_LINKS.iter().map(|l| l.url));
        v
    }

    #[test]
    fn catalogue_lists_pasteking_and_speakking_with_links() {
        let names: Vec<_> = PROGRAMS.iter().map(|p| p.name).collect();
        assert_eq!(names, ["PasteKing", "SpeakKing"]);
        for p in PROGRAMS {
            assert!(p.buttons.len() >= 3, "{} needs download + source links", p.name);
            assert!(!p.highlights.is_empty() && !p.about.is_empty());
        }
        assert!(MORE_LINKS.iter().any(|l| l.url == WEBSITE_URL));
        assert!(MORE_LINKS.iter().any(|l| l.url == ARTICLE_URL));
    }

    #[test]
    fn every_url_is_https_and_never_a_mailto() {
        for url in all_urls() {
            assert!(url.starts_with("https://"), "bad url: {url}");
            assert!(!url.contains('@') || url.contains("youtube.com/@"), "email-like url: {url}");
        }
    }

    #[test]
    fn page_text_contains_no_personal_email_addresses() {
        let mut text = String::new();
        for p in PROGRAMS {
            text.push_str(p.name);
            text.push_str(p.tagline);
            text.extend(p.about.iter().copied());
            text.extend(p.highlights.iter().copied());
            text.extend(p.install.iter().copied());
            text.push_str(p.tip);
        }
        assert!(!text.contains("mailto:"));
        assert!(!text.contains("@yahoo") && !text.contains("@dwbeck"));
    }
}
