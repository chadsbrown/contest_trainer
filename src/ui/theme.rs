//! The look of the app: fonts, colours, spacing and the few small custom
//! widgets (tiles, pills, keycaps) built on top of them.

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Response,
    RichText, Sense, Stroke, TextStyle, Ui, Vec2,
};
use std::sync::Arc;

// Surfaces, darkest first
pub const BACKGROUND: Color32 = Color32::from_rgb(0x13, 0x16, 0x1b);
pub const SURFACE: Color32 = Color32::from_rgb(0x1b, 0x1f, 0x27);
pub const INPUT: Color32 = Color32::from_rgb(0x0e, 0x10, 0x14);
pub const CONTROL: Color32 = Color32::from_rgb(0x27, 0x2c, 0x37);
pub const CONTROL_HOVER: Color32 = Color32::from_rgb(0x31, 0x38, 0x46);
pub const CONTROL_ACTIVE: Color32 = Color32::from_rgb(0x3b, 0x44, 0x55);
pub const BORDER: Color32 = Color32::from_rgb(0x2e, 0x34, 0x40);

// Text
pub const TEXT: Color32 = Color32::from_rgb(0xdd, 0xe1, 0xe8);
pub const TEXT_STRONG: Color32 = Color32::from_rgb(0xf4, 0xf6, 0xf9);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8a, 0x92, 0xa2);

// Meaning
pub const ACCENT: Color32 = Color32::from_rgb(0x5b, 0xb0, 0xe8);
pub const GOOD: Color32 = Color32::from_rgb(0x62, 0xc9, 0x8c);
pub const GOOD_SOFT: Color32 = Color32::from_rgb(0x9a, 0xd9, 0xb2);
pub const WARN: Color32 = Color32::from_rgb(0xe6, 0xb4, 0x50);
pub const ATTENTION: Color32 = Color32::from_rgb(0xef, 0x8f, 0x4f);
pub const BAD: Color32 = Color32::from_rgb(0xe8, 0x6c, 0x64);

const SEMIBOLD: &str = "semibold";

/// Family for headings and large numbers
pub fn semibold() -> FontFamily {
    FontFamily::Name(SEMIBOLD.into())
}

/// Install fonts and the dark theme. Call once at startup.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(apply_style);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        "inter",
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    );
    add(
        "inter-semibold",
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        "jetbrains-mono",
        include_bytes!("../../assets/fonts/JetBrainsMono-Medium-SlashedZero.ttf"),
    );

    // The built-in fonts stay behind ours as fallbacks for symbols
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "inter".to_owned());
    let mut semibold_fonts = proportional.clone();
    semibold_fonts.insert(0, "inter-semibold".to_owned());
    fonts.families.insert(semibold(), semibold_fonts);
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains-mono".to_owned());

    ctx.set_fonts(fonts);
}

fn apply_style(style: &mut egui::Style) {
    let radius = CornerRadius::same(6);

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(8.0, 6.0);
    spacing.button_padding = Vec2::new(10.0, 5.0);
    spacing.window_margin = Margin::same(12);
    spacing.menu_margin = Margin::same(6);
    spacing.interact_size.y = 24.0;

    let visuals = &mut style.visuals;
    visuals.dark_mode = true;
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.extreme_bg_color = INPUT;
    visuals.faint_bg_color = SURFACE;
    visuals.code_bg_color = SURFACE;
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = BAD;
    visuals.weak_text_color = Some(TEXT_MUTED);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    visuals.slider_trailing_fill = true;

    let widgets = &mut visuals.widgets;

    widgets.noninteractive.bg_fill = BACKGROUND;
    widgets.noninteractive.weak_bg_fill = BACKGROUND;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.noninteractive.corner_radius = radius;

    widgets.inactive.bg_fill = CONTROL;
    widgets.inactive.weak_bg_fill = CONTROL;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.inactive.corner_radius = radius;

    widgets.hovered.bg_fill = CONTROL_HOVER;
    widgets.hovered.weak_bg_fill = CONTROL_HOVER;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.6));
    widgets.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT_STRONG);
    widgets.hovered.corner_radius = radius;
    widgets.hovered.expansion = 0.0;

    widgets.active.bg_fill = CONTROL_ACTIVE;
    widgets.active.weak_bg_fill = CONTROL_ACTIVE;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    widgets.active.fg_stroke = Stroke::new(1.5_f32, TEXT_STRONG);
    widgets.active.corner_radius = radius;
    widgets.active.expansion = 0.0;

    widgets.open.bg_fill = CONTROL_HOVER;
    widgets.open.weak_bg_fill = CONTROL_HOVER;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_STRONG);
    widgets.open.corner_radius = radius;
}

/// Scale every text style from the user's font size setting
pub fn apply_font_size(ctx: &egui::Context, size: f32) {
    ctx.style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(size * 0.8)),
            (TextStyle::Body, FontId::proportional(size)),
            (TextStyle::Button, FontId::proportional(size)),
            (TextStyle::Monospace, FontId::monospace(size)),
            (TextStyle::Heading, FontId::new(size * 1.35, semibold())),
        ]
        .into();
    });
}

/// Small upper-case caption, as used above tiles and fields
pub fn caption(text: &str, font_size: f32) -> RichText {
    RichText::new(text.to_uppercase())
        .size(font_size * 0.72)
        .color(TEXT_MUTED)
}

/// A rounded panel that groups related content
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
}

/// A card showing one number under a caption. Fills the available width.
pub fn stat_tile(ui: &mut Ui, label: &str, value: &str, font_size: f32) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(caption(label, font_size));
            ui.label(
                RichText::new(value)
                    .font(FontId::new(font_size * 1.6, semibold()))
                    .color(TEXT_STRONG),
            );
        });
}

/// A rounded badge: a dot and a short message in one colour
pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.horizontal(|ui| {
                let dot = |ui: &mut Ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, color);
                };
                let label = |ui: &mut Ui| {
                    ui.label(RichText::new(text).color(color));
                };
                // Keep the dot on the left whichever way the parent lays out
                if ui.layout().prefer_right_to_left() {
                    label(ui);
                    dot(ui);
                } else {
                    dot(ui);
                    label(ui);
                }
            });
        });
}

/// A key drawn as a keycap with what it does beside it. Both are clickable.
/// Meant for a wrapping row: `gap` is the space left after the pair.
pub fn keycap(ui: &mut Ui, key: &str, action: &str, font_size: f32, gap: f32) -> Response {
    let spacing = ui.spacing().item_spacing.x;
    let cap = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::new(6.0, 3.0);
            ui.add(
                egui::Button::new(
                    RichText::new(key)
                        .monospace()
                        .size(font_size * 0.82)
                        .color(TEXT_STRONG),
                )
                .corner_radius(CornerRadius::same(5))
                .min_size(Vec2::new(font_size * 1.7, 0.0)),
            )
        })
        .inner;
    let label = ui.add(
        egui::Label::new(RichText::new(action).color(TEXT_MUTED))
            .selectable(false)
            .sense(Sense::click()),
    );
    ui.add_space((gap - spacing).max(0.0));
    cap | label
}

/// A tick or a cross, drawn so it does not depend on any font
pub fn mark(ui: &mut Ui, ok: bool, font_size: f32) {
    let size = font_size * 0.85;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let r = rect.shrink(size * 0.12);
    let painter = ui.painter();
    if ok {
        let stroke = Stroke::new(2.0_f32, GOOD);
        let mid = egui::pos2(r.left() + r.width() * 0.38, r.bottom() - r.height() * 0.1);
        painter.line_segment(
            [egui::pos2(r.left(), r.top() + r.height() * 0.55), mid],
            stroke,
        );
        painter.line_segment(
            [mid, egui::pos2(r.right(), r.top() + r.height() * 0.1)],
            stroke,
        );
    } else {
        let stroke = Stroke::new(2.0_f32, BAD);
        painter.line_segment([r.left_top(), r.right_bottom()], stroke);
        painter.line_segment([r.right_top(), r.left_bottom()], stroke);
    }
}
