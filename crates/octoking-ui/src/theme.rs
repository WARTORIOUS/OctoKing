use egui::{Color32, CornerRadius, FontId, Shadow, Stroke, TextStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    ClassicTeal,
    ClassicSlate,
    RetroDark,
}

impl ThemePreset {
    pub const ALL: &'static [ThemePreset] = &[
        ThemePreset::ClassicTeal,
        ThemePreset::ClassicSlate,
        ThemePreset::RetroDark,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::ClassicTeal => "classic-teal",
            Self::ClassicSlate => "classic-slate",
            Self::RetroDark => "retro-dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ClassicTeal => "Classic Teal",
            Self::ClassicSlate => "Classic Slate",
            Self::RetroDark => "Retro Dark",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "classic-slate" => Self::ClassicSlate,
            "retro-dark" => Self::RetroDark,
            _ => Self::ClassicTeal,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RetroPalette {
    pub preset: ThemePreset,
    pub desktop_bg: Color32,
    pub panel_bg: Color32,
    pub panel_bg_alt: Color32,
    pub surface_bg: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub title_active_start: Color32,
    pub title_active_end: Color32,
    pub title_active_text: Color32,
    pub title_inactive_start: Color32,
    pub title_inactive_end: Color32,
    pub title_inactive_text: Color32,
    pub bevel_light: Color32,
    pub bevel_highlight: Color32,
    pub bevel_shadow: Color32,
    pub bevel_dark: Color32,
    pub selection_bg: Color32,
    pub selection_text: Color32,
    pub pin_active_bg: Color32,
    pub pin_active_text: Color32,
    pub desktop_icon_text: Color32,
}

impl RetroPalette {
    pub fn classic_teal() -> Self {
        Self {
            preset: ThemePreset::ClassicTeal,
            desktop_bg: Color32::from_rgb(0x00, 0x80, 0x80),
            panel_bg: Color32::from_rgb(0xC0, 0xC0, 0xC0),
            panel_bg_alt: Color32::from_rgb(0xD4, 0xD0, 0xC8),
            surface_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            text_primary: Color32::from_rgb(0x00, 0x00, 0x00),
            text_muted: Color32::from_rgb(0x40, 0x40, 0x40),
            title_active_start: Color32::from_rgb(0x00, 0x00, 0x80),
            title_active_end: Color32::from_rgb(0x10, 0x84, 0xD0),
            title_active_text: Color32::WHITE,
            title_inactive_start: Color32::from_rgb(0x80, 0x80, 0x80),
            title_inactive_end: Color32::from_rgb(0xB5, 0xB5, 0xB5),
            title_inactive_text: Color32::from_rgb(0xD4, 0xD0, 0xC8),
            bevel_light: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            bevel_highlight: Color32::from_rgb(0xDF, 0xDF, 0xDF),
            bevel_shadow: Color32::from_rgb(0x80, 0x80, 0x80),
            bevel_dark: Color32::from_rgb(0x00, 0x00, 0x00),
            selection_bg: Color32::from_rgb(0x00, 0x00, 0x80),
            selection_text: Color32::WHITE,
            pin_active_bg: Color32::from_rgb(0x2E, 0x8B, 0x57),
            pin_active_text: Color32::WHITE,
            desktop_icon_text: Color32::WHITE,
        }
    }

    pub fn classic_slate() -> Self {
        Self {
            preset: ThemePreset::ClassicSlate,
            desktop_bg: Color32::from_rgb(0x3A, 0x6E, 0xA5),
            title_active_start: Color32::from_rgb(0x0A, 0x24, 0x6A),
            title_active_end: Color32::from_rgb(0xA6, 0xCA, 0xF0),
            selection_bg: Color32::from_rgb(0x0A, 0x24, 0x6A),
            ..Self::classic_teal()
        }
    }

    pub fn retro_dark() -> Self {
        Self {
            preset: ThemePreset::RetroDark,
            desktop_bg: Color32::from_rgb(0x18, 0x28, 0x30),
            panel_bg: Color32::from_rgb(0x38, 0x3C, 0x42),
            panel_bg_alt: Color32::from_rgb(0x46, 0x4B, 0x53),
            surface_bg: Color32::from_rgb(0x1E, 0x22, 0x28),
            text_primary: Color32::from_rgb(0xEC, 0xEE, 0xF2),
            text_muted: Color32::from_rgb(0xB0, 0xB6, 0xC0),
            title_active_start: Color32::from_rgb(0x14, 0x38, 0x6E),
            title_active_end: Color32::from_rgb(0x28, 0x6C, 0xA8),
            title_active_text: Color32::WHITE,
            title_inactive_start: Color32::from_rgb(0x4A, 0x4E, 0x56),
            title_inactive_end: Color32::from_rgb(0x60, 0x64, 0x6E),
            title_inactive_text: Color32::from_rgb(0xC0, 0xC4, 0xCC),
            bevel_light: Color32::from_rgb(0x78, 0x7E, 0x88),
            bevel_highlight: Color32::from_rgb(0x5A, 0x60, 0x6A),
            bevel_shadow: Color32::from_rgb(0x20, 0x23, 0x28),
            bevel_dark: Color32::from_rgb(0x0C, 0x0E, 0x10),
            selection_bg: Color32::from_rgb(0x24, 0x5E, 0x9C),
            selection_text: Color32::WHITE,
            pin_active_bg: Color32::from_rgb(0x2E, 0x8B, 0x57),
            pin_active_text: Color32::WHITE,
            desktop_icon_text: Color32::WHITE,
        }
    }

    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::ClassicTeal => Self::classic_teal(),
            ThemePreset::ClassicSlate => Self::classic_slate(),
            ThemePreset::RetroDark => Self::retro_dark(),
        }
    }
}

const PALETTE_DATA_KEY: &str = "octoking_retro_palette";

pub fn store_palette(ctx: &egui::Context, palette: &RetroPalette) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new(PALETTE_DATA_KEY), palette.clone());
    });
}

pub fn active_palette(ctx: &egui::Context) -> RetroPalette {
    ctx.data(|d| {
        d.get_temp::<RetroPalette>(egui::Id::new(PALETTE_DATA_KEY))
            .unwrap_or_else(RetroPalette::classic_teal)
    })
}

pub fn apply_theme(ctx: &egui::Context, preset: ThemePreset) -> RetroPalette {
    let palette = RetroPalette::from_preset(preset);
    store_palette(ctx, &palette);

    let mut style = (*ctx.style()).clone();
    let is_dark = matches!(preset, ThemePreset::RetroDark);
    let mut visuals = if is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.override_text_color = Some(palette.text_primary);
    visuals.panel_fill = palette.panel_bg;
    visuals.window_fill = palette.panel_bg;
    visuals.extreme_bg_color = palette.surface_bg;
    visuals.faint_bg_color = palette.panel_bg_alt;
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.menu_corner_radius = CornerRadius::ZERO;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.bevel_dark);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;

    visuals.selection.bg_fill = palette.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.selection_text);

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::ZERO;
    }

    visuals.widgets.noninteractive.bg_fill = palette.panel_bg;
    visuals.widgets.noninteractive.weak_bg_fill = palette.panel_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.bevel_shadow);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);

    visuals.widgets.inactive.bg_fill = palette.panel_bg;
    visuals.widgets.inactive.weak_bg_fill = palette.panel_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.bevel_shadow);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);

    visuals.widgets.hovered.bg_fill = palette.panel_bg_alt;
    visuals.widgets.hovered.weak_bg_fill = palette.panel_bg_alt;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.bevel_dark);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);

    visuals.widgets.active.bg_fill = palette.panel_bg_alt;
    visuals.widgets.active.weak_bg_fill = palette.panel_bg_alt;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette.bevel_dark);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.window_margin = egui::Margin::same(4);
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(15.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));

    ctx.set_style(style);
    palette
}
