use crate::app::{ContestApp, InputField, KeyAction, Score};
use crate::contest::normalize_exchange_input;
use crate::state::StatusColor;
use crate::ui::theme;
use egui::{Align, Layout, RichText, Vec2};

pub fn render_main_panel(ui: &mut egui::Ui, app: &mut ContestApp) {
    let font_size = app.settings.user.font_size;

    // Contest name, with the status on the right
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(app.contest.display_name())
                .heading()
                .color(theme::TEXT_STRONG),
        );
        if app.settings.user.show_status_line {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                render_status(ui, app);
            });
        }
    });

    ui.add_space(4.0);

    if let Some(notice) = app.settings_notice.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(notice).color(theme::WARN));
            if ui.button("Dismiss").clicked() {
                app.settings_notice = None;
            }
        });
        ui.add_space(4.0);
    }

    render_score_bar(ui, &app.score, app.settings.user.wpm, font_size);

    ui.add_space(6.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_input_fields(ui, app);
    });

    ui.add_space(6.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_last_qso(ui, app.last_qso_result.as_ref(), font_size);
    });

    ui.add_space(8.0);

    render_key_hints(ui, app);

    ui.add_space(8.0);

    // Bottom buttons
    ui.horizontal(|ui| {
        if ui.button("Reset Stats").clicked() {
            app.reset_score();
            app.session_stats.clear();
        }

        let noise_label = if app.noise_enabled {
            "Toggle Static (ON)"
        } else {
            "Toggle Static (OFF)"
        };
        if ui.button(noise_label).clicked() {
            app.toggle_noise();
        }

        if ui.button("Session Stats").clicked() {
            app.show_stats = !app.show_stats;
        }
    });
}

fn render_score_bar(ui: &mut egui::Ui, score: &Score, user_wpm: u8, font_size: f32) {
    ui.columns(4, |columns| {
        theme::stat_tile(
            &mut columns[0],
            "QSOs",
            &score.qso_count.to_string(),
            font_size,
        );
        theme::stat_tile(
            &mut columns[1],
            "Points",
            &score.total_points.to_string(),
            font_size,
        );
        theme::stat_tile(
            &mut columns[2],
            "Rate / hr",
            &score.hourly_rate().to_string(),
            font_size,
        );
        theme::stat_tile(&mut columns[3], "Run WPM", &user_wpm.to_string(), font_size);
    });
}

fn render_status(ui: &mut egui::Ui, app: &ContestApp) {
    let (status_text, status_color) = app.get_status();
    let color = match status_color {
        StatusColor::Gray => theme::TEXT_MUTED,
        StatusColor::Yellow => theme::WARN,
        StatusColor::LightBlue => theme::ACCENT,
        StatusColor::Green => theme::GOOD,
        StatusColor::Orange => theme::ATTENTION,
    };
    theme::pill(ui, status_text, color);
}

fn render_input_fields(ui: &mut egui::Ui, app: &mut ContestApp) {
    let exchange_fields = app.contest.exchange_fields();
    if app.exchange_inputs.len() != exchange_fields.len() {
        let defaults = app.exchange_default_values();
        let mut next = Vec::with_capacity(exchange_fields.len());
        for idx in 0..exchange_fields.len() {
            let value = app
                .exchange_inputs
                .get(idx)
                .cloned()
                .unwrap_or_else(|| defaults.get(idx).cloned().unwrap_or_default());
            next.push(value);
        }
        app.exchange_inputs = next;
    }

    // The entry fields are the focus of the window, so they are larger
    // than the rest of the text
    let font_size = app.settings.user.font_size;
    let entry_font = egui::FontId::monospace(entry_font_size(font_size));
    let field_height = entry_font.size + 14.0;
    let margin = egui::Margin::symmetric(8, 6);

    egui::Grid::new("input_fields_grid")
        .num_columns(exchange_fields.len() + 1)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(theme::caption("Call", font_size));
            for field in exchange_fields.iter() {
                ui.label(theme::caption(field.label, font_size));
            }
            ui.end_row();

            let mut call_edit = egui::TextEdit::singleline(&mut app.callsign_input)
                .font(entry_font.clone())
                .text_color(theme::TEXT_STRONG)
                .margin(margin)
                .vertical_align(Align::Center);
            if app.settings.user.show_main_hints {
                call_edit = call_edit.hint_text("Callsign");
            }
            let call_width = exchange_field_width(CALLSIGN_WIDTH_CHARS, font_size);
            let call_response = ui.add_sized(Vec2::new(call_width, field_height), call_edit);

            if call_response.changed() {
                app.callsign_input = app.callsign_input.to_uppercase();
            }

            if app.current_field == InputField::Callsign && !app.show_settings {
                call_response.request_focus();
            }
            if call_response.clicked() {
                app.current_field = InputField::Callsign;
            }

            for (idx, field) in exchange_fields.iter().enumerate() {
                let width_px = exchange_field_width(field.width_chars, font_size);
                let mut exchange_edit = egui::TextEdit::singleline(&mut app.exchange_inputs[idx])
                    .font(entry_font.clone())
                    .text_color(theme::TEXT_STRONG)
                    .margin(margin)
                    .vertical_align(Align::Center);
                if app.settings.user.show_main_hints {
                    exchange_edit = exchange_edit.hint_text(field.placeholder);
                }
                let response = ui.add_sized(Vec2::new(width_px, field_height), exchange_edit);
                if response.changed() {
                    let normalized =
                        normalize_exchange_input(&app.exchange_inputs[idx], field.kind);
                    app.exchange_inputs[idx] = normalized;
                }

                if app.current_field == InputField::Exchange(idx) && !app.show_settings {
                    response.request_focus();
                }
                if response.clicked() {
                    app.current_field = InputField::Exchange(idx);
                    app.last_exchange_field_index = idx;
                }
            }
            ui.end_row();
        });
}

/// Room in the callsign field, in characters
const CALLSIGN_WIDTH_CHARS: u8 = 11;

fn entry_font_size(font_size: f32) -> f32 {
    font_size * 1.4
}

/// Width of an entry field that holds `width_chars` monospace characters
fn exchange_field_width(width_chars: u8, font_size: f32) -> f32 {
    let char_width = entry_font_size(font_size) * 0.6;
    char_width * width_chars as f32 + 18.0
}

fn render_key_hints(ui: &mut egui::Ui, app: &mut ContestApp) {
    const KEYS: [(&str, &str, KeyAction); 8] = [
        ("F1", "CQ", KeyAction::Cq),
        ("F2", "Exchange", KeyAction::Exchange),
        ("F3", "TU", KeyAction::Tu),
        ("F5", "His Call", KeyAction::HisCall),
        ("F8", "?", KeyAction::Agn),
        ("F12", "Wipe", KeyAction::Wipe),
        ("Enter", "Submit", KeyAction::Submit),
        ("Esc", "Stop", KeyAction::Stop),
    ];

    let font_size = app.settings.user.font_size;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
        for (key, label, action) in KEYS {
            if theme::keycap(ui, key, label, font_size, 14.0).clicked() {
                app.perform(action);
            }
        }
    });
}

fn render_last_qso(ui: &mut egui::Ui, result: Option<&crate::app::QsoResult>, font_size: f32) {
    let Some(result) = result else {
        ui.horizontal(|ui| {
            ui.label(theme::caption("Last QSO", font_size));
            ui.label(RichText::new("Nothing logged yet").color(theme::TEXT_MUTED));
        });
        return;
    };

    ui.horizontal(|ui| {
        ui.label(theme::caption("Last QSO", font_size));
        ui.label(
            RichText::new(&result.callsign)
                .monospace()
                .color(theme::TEXT_STRONG),
        );
        ui.add_space(6.0);
        theme::mark(ui, result.callsign_correct, font_size);
        ui.label("Call");
        ui.add_space(6.0);
        theme::mark(ui, result.exchange_correct, font_size);
        ui.label("Exchange");

        if result.points > 0 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("+{} pts", result.points)).color(theme::GOOD));
            });
        }
    });

    // Show correct values if wrong
    if !result.callsign_correct || !result.exchange_correct {
        ui.horizontal(|ui| {
            ui.label(theme::caption("Expected", font_size));
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    result.expected_call, result.expected_exchange
                ))
                .monospace()
                .color(theme::WARN),
            );
        });
    }
}
