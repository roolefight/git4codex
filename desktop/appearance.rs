use eframe::egui::{self, Color32, FontId, Stroke};

// IntelliJ New UI: expUI_dark.theme.json, Gray1/2/3/4/6 and Blue2/6.
pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    let mut visuals = egui::Visuals::dark();
    let panel = Color32::from_rgb(43, 45, 48);
    let border = Color32::from_rgb(57, 59, 64);
    visuals.panel_fill = panel;
    visuals.window_fill = panel;
    visuals.extreme_bg_color = Color32::from_rgb(30, 31, 34);
    visuals.faint_bg_color = Color32::from_rgb(38, 40, 43);
    visuals.override_text_color = Some(Color32::from_rgb(223, 225, 229));
    visuals.selection.bg_fill = Color32::from_rgb(46, 67, 110);
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(223, 225, 229));
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(78, 81, 87));
    visuals.window_corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(4);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(4);
        widget.expansion = 0.0;
        widget.fg_stroke = Stroke::new(1.0, Color32::from_rgb(223, 225, 229));
    }
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(57, 59, 64);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(57, 59, 64);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(78, 81, 87));
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(67, 69, 74);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(67, 69, 74);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(111, 115, 122));
    visuals.widgets.active.bg_fill = Color32::from_rgb(46, 67, 110);
    visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Color32::from_rgb(53, 116, 240));
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size = egui::vec2(32.0, 28.0);
    style.spacing.indent = 18.0;
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 10.0;
    for text_style in [egui::TextStyle::Body, egui::TextStyle::Button] {
        style
            .text_styles
            .insert(text_style, FontId::proportional(14.0));
    }
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::proportional(20.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, FontId::monospace(14.0));
    ctx.set_style(style);
}

// Tool-window header tabs: flat Gray2/Gray3 surface and Blue6 underline,
// matching ToolWindow.Header / HeaderTab in IntelliJ New UI.
pub fn tool_tab(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let text = ui.painter().layout_no_wrap(
        label.into(),
        FontId::proportional(14.0),
        Color32::from_rgb(223, 225, 229),
    );
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(text.size().x + 24.0, 36.0), egui::Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(57, 59, 64));
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.max),
            1.0,
            Color32::from_rgb(53, 116, 240),
        );
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - text.size().y / 2.0),
        text,
        Color32::WHITE,
    );
    response
}
