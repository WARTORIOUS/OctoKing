pub mod engine;

use std::f64::consts::{E, PI};

use egui::{Align, CornerRadius, FontId, Key, Layout, Modifiers, RichText, ScrollArea, Vec2};
use octoking_core::{IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_button_sized, classic_menu_bar,
    classic_separator, classic_toggle_button,
};

use crate::engine::{
    format_float, format_prog_bin_grouped, format_prog_value, parse_prog_entry, AngleUnit,
    BinaryOp, CalcEngine, CalcMode, ProgBase, UnaryOp, WordWidth,
};

pub struct CalcModule {
    engine: CalcEngine,
    show_history: bool,
    keyboard_active: bool,
}

impl Default for CalcModule {
    fn default() -> Self {
        Self::new()
    }
}

impl CalcModule {
    pub fn new() -> Self {
        Self {
            engine: CalcEngine::new(),
            show_history: false,
            keyboard_active: true,
        }
    }

    fn copy_display(&self, ctx: &mut ServiceContext) {
        let text = self.engine.display_text().to_string();
        if let Err(err) = ctx.clipboard_set_text(&text) {
            ctx.notify_warn(err);
        }
    }

    fn paste_value(&mut self, ctx: &mut ServiceContext) {
        let Some(raw) = ctx.clipboard_get_text() else {
            return;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.engine.mode == CalcMode::Programmer {
            match parse_prog_entry(trimmed, self.engine.prog_base, self.engine.word_width) {
                Ok(v) => {
                    self.engine.error = None;
                    self.engine.entry = format_prog_value(
                        v,
                        self.engine.prog_base,
                        self.engine.word_width,
                    );
                    self.engine.entering_new = false;
                }
                Err(e) => ctx.notify_warn(e),
            }
        } else {
            let cleaned = trimmed.replace(',', "");
            match cleaned.parse::<f64>() {
                Ok(v) if v.is_finite() => {
                    self.engine.error = None;
                    self.engine.entry = format_float(v);
                    self.engine.entering_new = false;
                }
                _ => ctx.notify_warn("Clipboard does not contain a valid number."),
            }
        }
    }

    fn handle_keyboard(&mut self, ui: &egui::Ui, ctx: &mut ServiceContext) {
        let outer_rect = ui.max_rect();
        if ui.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.keyboard_active = outer_rect.contains(pos);
            }
        }

        if !self.keyboard_active || ui.ctx().wants_keyboard_input() {
            return;
        }

        let mut copy_req = false;
        let mut paste_req = false;
        let events = ui.input(|i| i.events.clone());

        ui.ctx().input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::C) {
                copy_req = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::V) {
                paste_req = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                self.engine.evaluate();
            }
            if i.consume_key(Modifiers::NONE, Key::Backspace) {
                self.engine.backspace();
            }
            if i.consume_key(Modifiers::NONE, Key::Delete) {
                self.engine.clear_entry();
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                self.engine.clear_all();
            }
        });

        if copy_req {
            self.copy_display(ctx);
        }
        if paste_req {
            self.paste_value(ctx);
        }

        for ev in events {
            if let egui::Event::Text(txt) = ev {
                for ch in txt.chars() {
                    match ch {
                        '0'..='9' => self.engine.input_digit(ch),
                        'a'..='f' | 'A'..='F' if self.engine.mode == CalcMode::Programmer => {
                            self.engine.input_digit(ch);
                        }
                        '.' => self.engine.input_decimal(),
                        '+' => self.engine.push_binary_op(BinaryOp::Add),
                        '-' => self.engine.push_binary_op(BinaryOp::Sub),
                        '*' => self.engine.push_binary_op(BinaryOp::Mul),
                        '/' => self.engine.push_binary_op(BinaryOp::Div),
                        '=' => self.engine.evaluate(),
                        '(' => self.engine.open_paren(),
                        ')' => self.engine.close_paren(),
                        '^' if self.engine.mode == CalcMode::Scientific => {
                            self.engine.push_binary_op(BinaryOp::Pow);
                        }
                        '^' if self.engine.mode == CalcMode::Programmer => {
                            self.engine.push_binary_op(BinaryOp::BitXor);
                        }
                        '&' if self.engine.mode == CalcMode::Programmer => {
                            self.engine.push_binary_op(BinaryOp::BitAnd);
                        }
                        '|' if self.engine.mode == CalcMode::Programmer => {
                            self.engine.push_binary_op(BinaryOp::BitOr);
                        }
                        '%' => {
                            if self.engine.mode == CalcMode::Programmer {
                                self.engine.push_binary_op(BinaryOp::Mod);
                            } else {
                                self.engine.apply_unary_op(UnaryOp::Percent);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("View", |ui| {
                for mode in [CalcMode::Standard, CalcMode::Scientific, CalcMode::Programmer] {
                    let selected = self.engine.mode == mode;
                    if ui.selectable_label(selected, mode.label()).clicked() {
                        self.engine.set_mode(mode);
                        ui.close_menu();
                    }
                }
                classic_separator(ui);
                if ui.checkbox(&mut self.show_history, "History Tape").clicked() {
                    ui.close_menu();
                }
                if self.engine.mode == CalcMode::Scientific {
                    classic_separator(ui);
                    if ui
                        .radio_value(&mut self.engine.angle, AngleUnit::Deg, "Degrees")
                        .clicked()
                    {
                        ui.close_menu();
                    }
                    if ui
                        .radio_value(&mut self.engine.angle, AngleUnit::Rad, "Radians")
                        .clicked()
                    {
                        ui.close_menu();
                    }
                }
                if self.engine.mode == CalcMode::Programmer {
                    classic_separator(ui);
                    for w in [
                        WordWidth::Qword,
                        WordWidth::Dword,
                        WordWidth::Word,
                        WordWidth::Byte,
                    ] {
                        if ui
                            .selectable_label(self.engine.word_width == w, w.label())
                            .clicked()
                        {
                            self.engine.set_word_width(w);
                            ui.close_menu();
                        }
                    }
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui.button("Copy   Ctrl+C").clicked() {
                    self.copy_display(ctx);
                    ui.close_menu();
                }
                if ui.button("Paste  Ctrl+V").clicked() {
                    self.paste_value(ctx);
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits & About OctoKing").clicked() {
                    ctx.push_command(ModuleCommand::ShowCredits);
                    ui.close_menu();
                }
            });
        });
    }

    fn render_mode_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (label, mode) in [
                ("Std", CalcMode::Standard),
                ("Sci", CalcMode::Scientific),
                ("Prog", CalcMode::Programmer),
            ] {
                if classic_toggle_button(ui, label, self.engine.mode == mode).clicked() {
                    self.engine.set_mode(mode);
                }
            }

            if self.engine.mode == CalcMode::Scientific {
                let deg_label = self.engine.angle.label();
                if classic_button(ui, deg_label)
                    .on_hover_text("Toggle Degrees / Radians")
                    .clicked()
                {
                    self.engine.angle = match self.engine.angle {
                        AngleUnit::Deg => AngleUnit::Rad,
                        AngleUnit::Rad => AngleUnit::Deg,
                    };
                }
            } else if self.engine.mode == CalcMode::Programmer {
                let w_label = self.engine.word_width.label();
                if classic_button(ui, w_label)
                    .on_hover_text("Cycle QWORD / DWORD / WORD / BYTE")
                    .clicked()
                {
                    self.engine.set_word_width(self.engine.word_width.next());
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if classic_toggle_button(ui, "Tape", self.show_history).clicked() {
                    self.show_history = !self.show_history;
                }
            });
        });
    }

    fn render_display(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if self.engine.has_memory() {
                    egui::Frame::new()
                        .fill(palette.selection_bg)
                        .inner_margin(egui::Margin::symmetric(4, 1))
                        .corner_radius(CornerRadius::ZERO)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("M")
                                    .small()
                                    .strong()
                                    .color(palette.selection_text),
                            );
                        });
                }

                if self.engine.mode == CalcMode::Scientific {
                    ui.label(
                        RichText::new(self.engine.angle.label())
                            .small()
                            .color(palette.text_muted),
                    );
                } else if self.engine.mode == CalcMode::Programmer {
                    ui.label(
                        RichText::new(format!(
                            "{} | {}",
                            self.engine.prog_base.label(),
                            self.engine.word_width.label()
                        ))
                        .small()
                        .color(palette.text_muted),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let preview = if self.engine.expression_preview.is_empty() {
                        " "
                    } else {
                        &self.engine.expression_preview
                    };
                    ui.label(
                        RichText::new(preview)
                            .monospace()
                            .size(11.5)
                            .color(palette.text_muted),
                    );
                });
            });

            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = self.engine.display_text();
                    let font_size = if text.len() > 24 {
                        14.0
                    } else if text.len() > 16 {
                        17.0
                    } else {
                        21.0
                    };
                    ui.label(
                        RichText::new(text)
                            .font(FontId::monospace(font_size))
                            .strong()
                            .color(if self.engine.error.is_some() {
                                egui::Color32::from_rgb(0xB0, 0x00, 0x20)
                            } else {
                                palette.text_primary
                            }),
                    );
                });
            });
        });

        if self.engine.mode == CalcMode::Programmer {
            ui.add_space(2.0);
            self.render_programmer_readouts(ui);
        }
    }

    fn render_programmer_readouts(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        let raw = self.engine.current_prog_value().unwrap_or(0);
        let width = self.engine.word_width;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            for (base, text) in [
                (ProgBase::Hex, format_prog_value(raw, ProgBase::Hex, width)),
                (ProgBase::Dec, format_prog_value(raw, ProgBase::Dec, width)),
                (ProgBase::Oct, format_prog_value(raw, ProgBase::Oct, width)),
                (ProgBase::Bin, format_prog_bin_grouped(raw, width)),
            ] {
                let active = self.engine.prog_base == base;
                let row_resp = ui
                    .horizontal(|ui| {
                        let badge_bg = if active {
                            palette.selection_bg
                        } else {
                            palette.panel_bg
                        };
                        let badge_fg = if active {
                            palette.selection_text
                        } else {
                            palette.text_primary
                        };
                        egui::Frame::new()
                            .fill(badge_bg)
                            .inner_margin(egui::Margin::symmetric(4, 1))
                            .show(ui, |ui| {
                                ui.set_min_width(30.0);
                                ui.label(
                                    RichText::new(base.label())
                                        .monospace()
                                        .size(11.0)
                                        .strong()
                                        .color(badge_fg),
                                );
                            });
                        ui.label(
                            RichText::new(text)
                                .monospace()
                                .size(11.5)
                                .color(palette.text_primary),
                        );
                    })
                    .response;
                if row_resp.interact(egui::Sense::click()).clicked() {
                    self.engine.set_prog_base(base);
                }
            }
        });
    }

    fn calc_btn(ui: &mut egui::Ui, label: &str, size: Vec2) -> bool {
        classic_button_sized(ui, label, size).clicked()
    }

    fn render_standard_pad(&mut self, ui: &mut egui::Ui) {
        let cols = 5usize;
        let gap = 4.0;
        let btn_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(40.0);
        let btn_h = 30.0;
        let sz = Vec2::new(btn_w, btn_h);

        ui.spacing_mut().item_spacing = Vec2::splat(gap);

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "MC", sz) {
                self.engine.memory_clear();
            }
            if Self::calc_btn(ui, "MR", sz) {
                self.engine.memory_recall();
            }
            if Self::calc_btn(ui, "MS", sz) {
                self.engine.memory_store();
            }
            if Self::calc_btn(ui, "M+", sz) {
                self.engine.memory_add();
            }
            if Self::calc_btn(ui, "M-", sz) {
                self.engine.memory_sub();
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "<-", sz) {
                self.engine.backspace();
            }
            if Self::calc_btn(ui, "CE", sz) {
                self.engine.clear_entry();
            }
            if Self::calc_btn(ui, "C", sz) {
                self.engine.clear_all();
            }
            if Self::calc_btn(ui, "+/-", sz) {
                self.engine.apply_unary_op(UnaryOp::Negate);
            }
            if Self::calc_btn(ui, "sqrt", sz) {
                self.engine.apply_unary_op(UnaryOp::Sqrt);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "7", sz) {
                self.engine.input_digit('7');
            }
            if Self::calc_btn(ui, "8", sz) {
                self.engine.input_digit('8');
            }
            if Self::calc_btn(ui, "9", sz) {
                self.engine.input_digit('9');
            }
            if Self::calc_btn(ui, "/", sz) {
                self.engine.push_binary_op(BinaryOp::Div);
            }
            if Self::calc_btn(ui, "%", sz) {
                self.engine.apply_unary_op(UnaryOp::Percent);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "4", sz) {
                self.engine.input_digit('4');
            }
            if Self::calc_btn(ui, "5", sz) {
                self.engine.input_digit('5');
            }
            if Self::calc_btn(ui, "6", sz) {
                self.engine.input_digit('6');
            }
            if Self::calc_btn(ui, "*", sz) {
                self.engine.push_binary_op(BinaryOp::Mul);
            }
            if Self::calc_btn(ui, "1/x", sz) {
                self.engine.apply_unary_op(UnaryOp::Reciprocal);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "1", sz) {
                self.engine.input_digit('1');
            }
            if Self::calc_btn(ui, "2", sz) {
                self.engine.input_digit('2');
            }
            if Self::calc_btn(ui, "3", sz) {
                self.engine.input_digit('3');
            }
            if Self::calc_btn(ui, "-", sz) {
                self.engine.push_binary_op(BinaryOp::Sub);
            }
            if Self::calc_btn(ui, "(", sz) {
                self.engine.open_paren();
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "0", sz) {
                self.engine.input_digit('0');
            }
            if Self::calc_btn(ui, ".", sz) {
                self.engine.input_decimal();
            }
            if Self::calc_btn(ui, ")", sz) {
                self.engine.close_paren();
            }
            if Self::calc_btn(ui, "+", sz) {
                self.engine.push_binary_op(BinaryOp::Add);
            }
            if Self::calc_btn(ui, "=", sz) {
                self.engine.evaluate();
            }
        });
    }

    fn render_scientific_pad(&mut self, ui: &mut egui::Ui) {
        let gap = 4.0;
        let sci_cols = 6usize;
        let sci_w =
            ((ui.available_width() - gap * (sci_cols as f32 - 1.0)) / sci_cols as f32).max(34.0);
        let sci_sz = Vec2::new(sci_w, 24.0);

        ui.spacing_mut().item_spacing = Vec2::splat(gap);

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "sin", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Sin);
            }
            if Self::calc_btn(ui, "cos", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Cos);
            }
            if Self::calc_btn(ui, "tan", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Tan);
            }
            if Self::calc_btn(ui, "x^2", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Square);
            }
            if Self::calc_btn(ui, "pi", sci_sz) {
                self.engine.input_constant(PI);
            }
            if Self::calc_btn(ui, "e", sci_sz) {
                self.engine.input_constant(E);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "asin", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Asin);
            }
            if Self::calc_btn(ui, "acos", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Acos);
            }
            if Self::calc_btn(ui, "atan", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Atan);
            }
            if Self::calc_btn(ui, "x^3", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Cube);
            }
            if Self::calc_btn(ui, "ln", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Ln);
            }
            if Self::calc_btn(ui, "log", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Log10);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "x^y", sci_sz) {
                self.engine.push_binary_op(BinaryOp::Pow);
            }
            if Self::calc_btn(ui, "10^x", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Pow10);
            }
            if Self::calc_btn(ui, "e^x", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Exp);
            }
            if Self::calc_btn(ui, "n!", sci_sz) {
                self.engine.apply_unary_op(UnaryOp::Factorial);
            }
            if Self::calc_btn(ui, "(", sci_sz) {
                self.engine.open_paren();
            }
            if Self::calc_btn(ui, ")", sci_sz) {
                self.engine.close_paren();
            }
        });

        ui.add_space(2.0);
        self.render_standard_pad(ui);
    }

    fn digit_allowed_in_prog(ch: char, base: ProgBase) -> bool {
        match base {
            ProgBase::Bin => matches!(ch, '0' | '1'),
            ProgBase::Oct => ('0'..='7').contains(&ch),
            ProgBase::Dec => ch.is_ascii_digit(),
            ProgBase::Hex => ch.is_ascii_hexdigit(),
        }
    }

    fn prog_digit_btn(&mut self, ui: &mut egui::Ui, ch: char, sz: Vec2) {
        let allowed = Self::digit_allowed_in_prog(ch, self.engine.prog_base);
        let mut s = [0u8; 4];
        let label = ch.encode_utf8(&mut s);
        let resp = ui.add_enabled_ui(allowed, |ui| classic_button_sized(ui, label, sz));
        if allowed && resp.inner.clicked() {
            self.engine.input_digit(ch);
        }
    }

    fn render_programmer_pad(&mut self, ui: &mut egui::Ui) {
        let cols = 6usize;
        let gap = 4.0;
        let btn_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(34.0);
        let sz = Vec2::new(btn_w, 25.0);

        ui.spacing_mut().item_spacing = Vec2::splat(gap);

        ui.horizontal(|ui| {
            self.prog_digit_btn(ui, 'A', sz);
            self.prog_digit_btn(ui, 'B', sz);
            if Self::calc_btn(ui, "<<", sz) {
                self.engine.push_binary_op(BinaryOp::Shl);
            }
            if Self::calc_btn(ui, ">>", sz) {
                self.engine.push_binary_op(BinaryOp::Shr);
            }
            if Self::calc_btn(ui, "AND", sz) {
                self.engine.push_binary_op(BinaryOp::BitAnd);
            }
            if Self::calc_btn(ui, "OR", sz) {
                self.engine.push_binary_op(BinaryOp::BitOr);
            }
        });

        ui.horizontal(|ui| {
            self.prog_digit_btn(ui, 'C', sz);
            self.prog_digit_btn(ui, 'D', sz);
            self.prog_digit_btn(ui, '7', sz);
            self.prog_digit_btn(ui, '8', sz);
            self.prog_digit_btn(ui, '9', sz);
            if Self::calc_btn(ui, "XOR", sz) {
                self.engine.push_binary_op(BinaryOp::BitXor);
            }
        });

        ui.horizontal(|ui| {
            self.prog_digit_btn(ui, 'E', sz);
            self.prog_digit_btn(ui, 'F', sz);
            self.prog_digit_btn(ui, '4', sz);
            self.prog_digit_btn(ui, '5', sz);
            self.prog_digit_btn(ui, '6', sz);
            if Self::calc_btn(ui, "NOT", sz) {
                self.engine.apply_unary_op(UnaryOp::BitNot);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "(", sz) {
                self.engine.open_paren();
            }
            if Self::calc_btn(ui, ")", sz) {
                self.engine.close_paren();
            }
            self.prog_digit_btn(ui, '1', sz);
            self.prog_digit_btn(ui, '2', sz);
            self.prog_digit_btn(ui, '3', sz);
            if Self::calc_btn(ui, "MOD", sz) {
                self.engine.push_binary_op(BinaryOp::Mod);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "<-", sz) {
                self.engine.backspace();
            }
            if Self::calc_btn(ui, "CE", sz) {
                self.engine.clear_entry();
            }
            self.prog_digit_btn(ui, '0', sz);
            if Self::calc_btn(ui, "+/-", sz) {
                self.engine.apply_unary_op(UnaryOp::Negate);
            }
            if Self::calc_btn(ui, "/", sz) {
                self.engine.push_binary_op(BinaryOp::Div);
            }
            if Self::calc_btn(ui, "*", sz) {
                self.engine.push_binary_op(BinaryOp::Mul);
            }
        });

        ui.horizontal(|ui| {
            if Self::calc_btn(ui, "C", sz) {
                self.engine.clear_all();
            }
            if Self::calc_btn(ui, "MC", sz) {
                self.engine.memory_clear();
            }
            if Self::calc_btn(ui, "MR", sz) {
                self.engine.memory_recall();
            }
            if Self::calc_btn(ui, "-", sz) {
                self.engine.push_binary_op(BinaryOp::Sub);
            }
            if Self::calc_btn(ui, "+", sz) {
                self.engine.push_binary_op(BinaryOp::Add);
            }
            if Self::calc_btn(ui, "=", sz) {
                self.engine.evaluate();
            }
        });
    }

    fn render_history_tape(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        let mut load_idx: Option<usize> = None;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("History Tape").small().strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if classic_button(ui, "Clear").clicked() {
                        self.engine.history.clear();
                    }
                });
            });
            classic_separator(ui);
            ScrollArea::vertical()
                .id_salt("calc_history_scroll")
                .max_height(130.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.engine.history.is_empty() {
                        ui.label(
                            RichText::new("No calculations yet.")
                                .small()
                                .color(palette.text_muted),
                        );
                    } else {
                        for (idx, item) in self.engine.history.iter().enumerate() {
                            let label = format!("{} = {}", item.expression, item.result);
                            if ui.selectable_label(false, RichText::new(label).monospace().size(11.5)).clicked() {
                                load_idx = Some(idx);
                            }
                        }
                    }
                });
        });

        if let Some(idx) = load_idx {
            self.engine.load_history_entry(idx);
        }
    }
}

impl OctoModule for CalcModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "calculator",
            name: "OctoKing Calc",
            description: "Standard, scientific, and programmer calculator with history.",
            category: ModuleCategory::Accessories,
            icon: IconId::Calculator,
            default_size: [360.0, 440.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, _ctx: &mut ServiceContext) {
        self.keyboard_active = true;
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.handle_keyboard(ui, ctx);
        self.render_menu_bar(ui, ctx);

        egui::Frame::new()
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                self.render_mode_strip(ui);
                ui.add_space(4.0);
                self.render_display(ui);
                ui.add_space(6.0);

                match self.engine.mode {
                    CalcMode::Standard => self.render_standard_pad(ui),
                    CalcMode::Scientific => self.render_scientific_pad(ui),
                    CalcMode::Programmer => self.render_programmer_pad(ui),
                }

                if self.show_history {
                    ui.add_space(6.0);
                    self.render_history_tape(ui);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{evaluate_float_tokens, evaluate_prog_tokens, ExprToken, ProgToken};

    #[test]
    fn standard_arithmetic_and_repeat_equals() {
        let mut calc = CalcEngine::new();
        calc.input_digit('1');
        calc.input_digit('2');
        calc.push_binary_op(BinaryOp::Add);
        calc.input_digit('8');
        calc.evaluate();
        assert_eq!(calc.display_text(), "20");

        // Repeat '=' adds 8 again
        calc.evaluate();
        assert_eq!(calc.display_text(), "28");

        // Division by zero produces error
        calc.clear_all();
        calc.input_digit('5');
        calc.push_binary_op(BinaryOp::Div);
        calc.input_digit('0');
        calc.evaluate();
        assert!(calc.error.is_some());
    }

    #[test]
    fn operator_precedence_and_parentheses_work() {
        let mut calc = CalcEngine::new();
        // 2 + 3 * 4 = 14
        calc.input_digit('2');
        calc.push_binary_op(BinaryOp::Add);
        calc.input_digit('3');
        calc.push_binary_op(BinaryOp::Mul);
        calc.input_digit('4');
        calc.evaluate();
        assert_eq!(calc.display_text(), "14");

        // (2 + 3) * 4 = 20
        calc.clear_all();
        calc.open_paren();
        calc.input_digit('2');
        calc.push_binary_op(BinaryOp::Add);
        calc.input_digit('3');
        calc.close_paren();
        calc.push_binary_op(BinaryOp::Mul);
        calc.input_digit('4');
        calc.evaluate();
        assert_eq!(calc.display_text(), "20");

        // Right-associative power: 2 ^ 3 ^ 2 = 512
        let res = evaluate_float_tokens(&[
            ExprToken::Number(2.0),
            ExprToken::Op(BinaryOp::Pow),
            ExprToken::Number(3.0),
            ExprToken::Op(BinaryOp::Pow),
            ExprToken::Number(2.0),
        ])
        .unwrap();
        assert!((res - 512.0).abs() < 1e-12);
    }

    #[test]
    fn scientific_trig_log_and_factorial() {
        let mut calc = CalcEngine::new();
        calc.set_mode(CalcMode::Scientific);

        // Degrees mode: sin(30) = 0.5, asin(0.5) = 30
        calc.angle = AngleUnit::Deg;
        calc.input_digit('3');
        calc.input_digit('0');
        calc.apply_unary_op(UnaryOp::Sin);
        assert_eq!(calc.display_text(), "0.5");
        calc.apply_unary_op(UnaryOp::Asin);
        assert_eq!(calc.display_text(), "30");

        // tan(90 deg) -> domain error
        calc.clear_all();
        calc.input_digit('9');
        calc.input_digit('0');
        calc.apply_unary_op(UnaryOp::Tan);
        assert!(calc.error.is_some());

        // Radians mode: cos(0) = 1, ln(e) = 1, log10(1000) = 3
        calc.clear_all();
        calc.angle = AngleUnit::Rad;
        calc.input_constant(E);
        calc.apply_unary_op(UnaryOp::Ln);
        assert_eq!(calc.display_text(), "1");

        calc.clear_all();
        calc.input_digit('1');
        calc.input_digit('0');
        calc.input_digit('0');
        calc.input_digit('0');
        calc.apply_unary_op(UnaryOp::Log10);
        assert_eq!(calc.display_text(), "3");

        // Factorial: 5! = 120
        calc.clear_all();
        calc.input_digit('5');
        calc.apply_unary_op(UnaryOp::Factorial);
        assert_eq!(calc.display_text(), "120");
    }

    #[test]
    fn programmer_base_conversions_and_bitwise_ops() {
        let mut calc = CalcEngine::new();
        calc.set_mode(CalcMode::Programmer);
        calc.set_word_width(WordWidth::Byte);
        calc.set_prog_base(ProgBase::Hex);

        calc.input_digit('F');
        calc.input_digit('F');
        assert_eq!(calc.display_text(), "FF");

        calc.set_prog_base(ProgBase::Dec);
        assert_eq!(calc.display_text(), "-1");

        calc.set_prog_base(ProgBase::Oct);
        assert_eq!(calc.display_text(), "377");

        calc.set_prog_base(ProgBase::Bin);
        assert_eq!(calc.display_text(), "11111111");

        // Bitwise ops & precedence: 0x0F AND 0x3C OR 0x01 == (0x0F & 0x3C) | 0x01 == 0x0D
        let res = evaluate_prog_tokens(
            &[
                ProgToken::Number(0x0F),
                ProgToken::Op(BinaryOp::BitAnd),
                ProgToken::Number(0x3C),
                ProgToken::Op(BinaryOp::BitOr),
                ProgToken::Number(0x01),
            ],
            WordWidth::Byte,
        )
        .unwrap();
        assert_eq!(res, 0x0D);

        // Shifts & MOD
        calc.clear_all();
        calc.set_prog_base(ProgBase::Dec);
        calc.input_digit('5');
        calc.push_binary_op(BinaryOp::Shl);
        calc.input_digit('2');
        calc.evaluate();
        assert_eq!(calc.display_text(), "20");

        calc.push_binary_op(BinaryOp::Mod);
        calc.input_digit('6');
        calc.evaluate();
        assert_eq!(calc.display_text(), "2");

        // NOT 0 in Byte == 0xFF (-1)
        calc.clear_all();
        calc.set_prog_base(ProgBase::Hex);
        calc.apply_unary_op(UnaryOp::BitNot);
        assert_eq!(calc.display_text(), "FF");
    }

    #[test]
    fn memory_functions_work_correctly() {
        let mut calc = CalcEngine::new();
        assert!(!calc.has_memory());

        calc.input_digit('4');
        calc.input_digit('2');
        calc.memory_store();
        assert!(calc.has_memory());

        calc.clear_all();
        calc.input_digit('8');
        calc.memory_add();

        calc.clear_all();
        calc.input_digit('5');
        calc.memory_sub();

        calc.clear_all();
        calc.memory_recall();
        assert_eq!(calc.display_text(), "45");

        calc.memory_clear();
        assert!(!calc.has_memory());
    }
}
