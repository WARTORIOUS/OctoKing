use egui::Color32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReaderTheme {
    #[default]
    ClassicPaper,
    WarmSepia,
    MidnightInk,
    Classic98,
}

impl ReaderTheme {
    pub const ALL: &'static [ReaderTheme] = &[
        ReaderTheme::ClassicPaper,
        ReaderTheme::WarmSepia,
        ReaderTheme::MidnightInk,
        ReaderTheme::Classic98,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ReaderTheme::ClassicPaper => "Classic Paper",
            ReaderTheme::WarmSepia => "Warm Sepia",
            ReaderTheme::MidnightInk => "Midnight Ink",
            ReaderTheme::Classic98 => "Classic '98",
        }
    }

    pub fn colors(self) -> ReaderPalette {
        match self {
            ReaderTheme::ClassicPaper => ReaderPalette {
                desk_bg: Color32::from_rgb(218, 214, 204),
                page_bg: Color32::from_rgb(252, 250, 244),
                page_border: Color32::from_rgb(176, 170, 156),
                text: Color32::from_rgb(32, 30, 28),
                bold_text: Color32::from_rgb(12, 10, 18),
                muted: Color32::from_rgb(104, 98, 90),
                heading: Color32::from_rgb(46, 26, 71),
                accent: Color32::from_rgb(82, 46, 138),
                link: Color32::from_rgb(18, 72, 168),
                quote_bg: Color32::from_rgb(244, 240, 232),
                quote_stripe: Color32::from_rgb(112, 72, 168),
                code_bg: Color32::from_rgb(238, 236, 230),
                code_border: Color32::from_rgb(198, 194, 184),
                code_text: Color32::from_rgb(42, 48, 62),
                divider: Color32::from_rgb(196, 188, 172),
                search_highlight_bg: Color32::from_rgb(255, 235, 148),
                search_current_bg: Color32::from_rgb(255, 196, 76),
                toc_active_bg: Color32::from_rgb(228, 218, 242),
            },
            ReaderTheme::WarmSepia => ReaderPalette {
                desk_bg: Color32::from_rgb(206, 188, 158),
                page_bg: Color32::from_rgb(245, 232, 206),
                page_border: Color32::from_rgb(168, 146, 114),
                text: Color32::from_rgb(56, 42, 28),
                bold_text: Color32::from_rgb(32, 20, 8),
                muted: Color32::from_rgb(118, 96, 70),
                heading: Color32::from_rgb(94, 44, 22),
                accent: Color32::from_rgb(156, 102, 24),
                link: Color32::from_rgb(138, 68, 16),
                quote_bg: Color32::from_rgb(235, 219, 188),
                quote_stripe: Color32::from_rgb(168, 112, 34),
                code_bg: Color32::from_rgb(228, 212, 182),
                code_border: Color32::from_rgb(184, 162, 128),
                code_text: Color32::from_rgb(58, 44, 30),
                divider: Color32::from_rgb(186, 164, 132),
                search_highlight_bg: Color32::from_rgb(248, 212, 110),
                search_current_bg: Color32::from_rgb(234, 164, 52),
                toc_active_bg: Color32::from_rgb(226, 204, 166),
            },
            ReaderTheme::MidnightInk => ReaderPalette {
                desk_bg: Color32::from_rgb(18, 19, 28),
                page_bg: Color32::from_rgb(28, 30, 44),
                page_border: Color32::from_rgb(66, 70, 96),
                text: Color32::from_rgb(224, 226, 236),
                bold_text: Color32::from_rgb(250, 248, 255),
                muted: Color32::from_rgb(148, 152, 178),
                heading: Color32::from_rgb(240, 206, 128),
                accent: Color32::from_rgb(182, 146, 242),
                link: Color32::from_rgb(122, 186, 252),
                quote_bg: Color32::from_rgb(38, 40, 58),
                quote_stripe: Color32::from_rgb(168, 126, 238),
                code_bg: Color32::from_rgb(20, 22, 34),
                code_border: Color32::from_rgb(64, 68, 94),
                code_text: Color32::from_rgb(198, 216, 238),
                divider: Color32::from_rgb(76, 80, 108),
                search_highlight_bg: Color32::from_rgb(104, 86, 28),
                search_current_bg: Color32::from_rgb(168, 122, 24),
                toc_active_bg: Color32::from_rgb(56, 48, 86),
            },
            ReaderTheme::Classic98 => ReaderPalette {
                desk_bg: Color32::from_rgb(128, 128, 128),
                page_bg: Color32::from_rgb(255, 255, 255),
                page_border: Color32::from_rgb(0, 0, 0),
                text: Color32::from_rgb(0, 0, 0),
                bold_text: Color32::from_rgb(0, 0, 80),
                muted: Color32::from_rgb(88, 88, 88),
                heading: Color32::from_rgb(0, 0, 128),
                accent: Color32::from_rgb(128, 0, 128),
                link: Color32::from_rgb(0, 0, 238),
                quote_bg: Color32::from_rgb(240, 240, 240),
                quote_stripe: Color32::from_rgb(0, 0, 128),
                code_bg: Color32::from_rgb(236, 236, 236),
                code_border: Color32::from_rgb(128, 128, 128),
                code_text: Color32::from_rgb(0, 0, 0),
                divider: Color32::from_rgb(128, 128, 128),
                search_highlight_bg: Color32::from_rgb(255, 255, 128),
                search_current_bg: Color32::from_rgb(255, 200, 0),
                toc_active_bg: Color32::from_rgb(0, 0, 128),
            },
        }
    }

    pub fn toc_active_text(self) -> Color32 {
        match self {
            ReaderTheme::Classic98 => Color32::WHITE,
            _ => self.colors().heading,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReaderPalette {
    pub desk_bg: Color32,
    pub page_bg: Color32,
    pub page_border: Color32,
    pub text: Color32,
    pub bold_text: Color32,
    pub muted: Color32,
    pub heading: Color32,
    pub accent: Color32,
    pub link: Color32,
    pub quote_bg: Color32,
    pub quote_stripe: Color32,
    pub code_bg: Color32,
    pub code_border: Color32,
    pub code_text: Color32,
    pub divider: Color32,
    pub search_highlight_bg: Color32,
    pub search_current_bg: Color32,
    pub toc_active_bg: Color32,
}
