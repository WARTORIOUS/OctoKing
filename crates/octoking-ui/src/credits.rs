use egui::{Align, Layout, RichText, Ui};
use octoking_core::IconId;

use crate::icons::IconCache;
use crate::theme::{active_palette, ThemePreset};
use crate::widgets::{bevel_frame_sunken, classic_button, classic_separator, classic_toggle_button};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreditsAction {
    None,
    OpenUrl(String),
    SetTheme(ThemePreset),
    InstallShortcuts { desktop: bool },
    UninstallShortcuts,
}

pub fn render_credits(
    ui: &mut Ui,
    icons: &mut IconCache,
    active_theme: ThemePreset,
    desktop_shortcuts: &mut bool,
) -> CreditsAction {
    let mut action = CreditsAction::None;
    let palette = active_palette(ui.ctx());

    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(6.0);
        icons.show(ui, IconId::Octopus, 48.0);
        ui.add_space(6.0);

        ui.label(
            RichText::new("OctoKing — Classic '98 Software Suite")
                .strong()
                .size(16.0)
                .color(palette.text_primary),
        );
        ui.label(
            RichText::new("\"One Brain. Many Tentacles.\"")
                .italics()
                .size(13.0)
                .color(palette.text_muted),
        );

        ui.add_space(8.0);

        bevel_frame_sunken(ui, |ui| {
            ui.set_width((ui.available_width() - 8.0).max(180.0));
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("Created by David William Beck").strong());
                ui.label(RichText::new("Built with Google Antigravity").color(palette.text_muted));
                ui.add_space(4.0);
            });
        });

        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if ui.available_width() > 360.0 {
                let pad = (ui.available_width() - 348.0) * 0.5;
                ui.add_space(pad);
            }
            if classic_button(ui, "www.dwbeck.com").clicked() {
                action = CreditsAction::OpenUrl("https://www.dwbeck.com".to_string());
            }
            if classic_button(ui, "PasteKing & SpeakKing").clicked() {
                action = CreditsAction::OpenUrl(
                    "https://www.dwbeck.com/blog/pasteking.html".to_string(),
                );
            }
            if classic_button(ui, "Buy David a Coffee").clicked() {
                action = CreditsAction::OpenUrl("https://www.paypal.me/dwbeck".to_string());
            }
        });

        ui.add_space(8.0);
        classic_separator(ui);
        ui.add_space(6.0);

        ui.label(RichText::new("Desktop Theme").strong());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.available_width() > 300.0 {
                let pad = (ui.available_width() - 290.0) * 0.5;
                ui.add_space(pad);
            }
            for preset in ThemePreset::ALL {
                if classic_toggle_button(ui, preset.label(), *preset == active_theme).clicked() {
                    action = CreditsAction::SetTheme(*preset);
                }
            }
        });

        ui.add_space(8.0);
        classic_separator(ui);
        ui.add_space(6.0);

        ui.label(RichText::new("OS Application Shortcuts").strong());
        ui.add_space(4.0);
        ui.checkbox(desktop_shortcuts, "Also create Desktop shortcuts");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.available_width() > 300.0 {
                let pad = (ui.available_width() - 290.0) * 0.5;
                ui.add_space(pad);
            }
            if classic_button(ui, "Install Start Menu Shortcuts").clicked() {
                action = CreditsAction::InstallShortcuts {
                    desktop: *desktop_shortcuts,
                };
            }
            if classic_button(ui, "Remove Shortcuts").clicked() {
                action = CreditsAction::UninstallShortcuts;
            }
        });

        ui.add_space(10.0);
        classic_separator(ui);
        ui.add_space(6.0);

        ui.label(
            RichText::new(
                "100% Offline • Zero Telemetry • No Accounts • MIT License",
            )
            .small()
            .color(palette.text_muted),
        );
        ui.label(
            RichText::new("All tentacles run inside one single native executable.")
                .small()
                .color(palette.text_muted),
        );
        ui.add_space(4.0);
    });

    action
}
