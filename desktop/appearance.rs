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

// IslandsTabPainter: 4 px horizontal inset, 28 px selected surface inside
// the 41 px tool-window header, 12 px arc (6 px radius), no underline.
// Colors are the tab-selected tokens from ManyIslandsDark.theme.json.
pub fn tool_tab(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    focused: bool,
    closable: bool,
) -> (egui::Response, bool) {
    let text = ui.painter().layout_no_wrap(
        label.into(),
        FontId::proportional(14.0),
        Color32::from_rgb(223, 225, 229),
    );
    let width =
        (text.size().x + 24.0 + if closable { 24.0 } else { 0.0 }).min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 41.0), egui::Sense::click());
    let surface = egui::Rect::from_min_size(
        rect.min + egui::vec2(4.0, 6.0),
        egui::vec2((rect.width() - 8.0).max(0.0), 28.0),
    );
    let (fill, border) = if selected && focused {
        (
            Color32::from_rgb(35, 53, 88),
            Color32::from_rgb(46, 77, 137),
        )
    } else if selected {
        (Color32::from_rgb(38, 40, 44), Color32::from_rgb(64, 67, 74))
    } else if response.hovered() {
        (Color32::from_white_alpha(26), Color32::TRANSPARENT)
    } else {
        (Color32::TRANSPARENT, Color32::TRANSPARENT)
    };
    ui.painter().rect(
        surface,
        6.0,
        fill,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let text_rect = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(
            rect.right() - if closable { 28.0 } else { 12.0 },
            rect.bottom(),
        ),
    );
    ui.painter()
        .with_clip_rect(text_rect.intersect(ui.clip_rect()))
        .galley(
            egui::pos2(rect.left() + 12.0, rect.center().y - text.size().y / 2.0),
            text,
            Color32::WHITE,
        );
    let closed = if closable {
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 18.0, rect.center().y),
            egui::vec2(20.0, 20.0),
        );
        let close = ui.interact(close_rect, response.id.with("close"), egui::Sense::click());
        if close.hovered() {
            ui.painter()
                .rect_filled(close_rect, 4.0, Color32::from_white_alpha(26));
        }
        egui::Image::new(egui::include_image!(
            "assets/jetbrains/log_closeSmall_dark.svg"
        ))
        .paint_at(
            ui,
            egui::Rect::from_center_size(close_rect.center(), egui::vec2(16.0, 16.0)),
        );
        close.on_hover_text(crate::i18n::tr("Close Tab")).clicked()
    } else {
        false
    };
    (response.on_hover_text(label), closed)
}

// ActionButtonLook: toolbar actions have no idle border or background.
// Keep this local to toolbars; dialog buttons retain the normal Button style.
pub fn toolbar(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style.spacing.interact_size.y = 28.0;
    style.spacing.button_padding = egui::vec2(7.0, 4.0);
    style.spacing.item_spacing = egui::vec2(4.0, 0.0);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.bg_stroke = Stroke::NONE;
    }
    style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(0x16);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_white_alpha(0x26);
    style.visuals.widgets.open.weak_bg_fill = Color32::from_white_alpha(0x26);
}

// JBUI.Toolbar: 30 px main-toolbar buttons, 20 px icons, 12 px background arc.
// Tool-window and Diff actions use the original 16 px assets in 28 px buttons.
pub fn toolbar_icon<'a>(image: egui::ImageSource<'a>, label: &str, main: bool) -> egui::Button<'a> {
    let icon_size = if main { 20.0 } else { 16.0 };
    let button_size = if main { 30.0 } else { 28.0 };
    egui::Button::image(
        egui::Image::new(image)
            .alt_text(label)
            .fit_to_exact_size(egui::vec2(icon_size, icon_size)),
    )
    .min_size(egui::vec2(button_size, button_size))
    .corner_radius(6)
}

pub fn toolbar_dropdown<'a>(
    label: &'a str,
    icon: Option<egui::ImageSource<'a>>,
) -> egui::Button<'a> {
    let button = if let Some(icon) = icon {
        egui::Button::image_and_text(
            egui::Image::new(icon).fit_to_exact_size(egui::vec2(16.0, 16.0)),
            label,
        )
    } else {
        egui::Button::new(label)
    };
    button
        .right_text(
            egui::Image::new(egui::include_image!(
                "assets/jetbrains/log_chevronDown_dark.svg"
            ))
            .fit_to_exact_size(egui::vec2(16.0, 16.0)),
        )
        .min_size(egui::vec2(0.0, 30.0))
        .corner_radius(6)
        .wrap_mode(egui::TextWrapMode::Truncate)
}

// JBUI.Toolbar: 40 px stripe button, 5 px icon padding, 20 px icon,
// 12 px background arc (6 px radius). Visibility and focus are distinct.
pub fn stripe_button(
    ui: &mut egui::Ui,
    image: egui::ImageSource<'_>,
    visible: bool,
    focused: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
    let fill = if focused {
        Color32::from_rgb(53, 116, 240)
    } else if visible || response.is_pointer_button_down_on() {
        Color32::from_white_alpha(0x26)
    } else if response.hovered() {
        Color32::from_white_alpha(0x16)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(5.0), 6.0, fill);
    egui::Image::new(image).paint_at(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0)),
    );
    response
}

// A tab's empty or overflowing contents must never resize its parent panel.
pub fn panel_body(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let rect = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    contents(&mut child);
    ui.allocate_rect(rect, egui::Sense::hover());
}

pub fn prepare_renderer(cc: &eframe::CreationContext<'_>) {
    cc.egui_ctx
        .send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
    // Startup verification uses the actual native visibility state, not merely
    // the color of a hidden OpenGL buffer.
    #[cfg(windows)]
    if std::env::args().any(|arg| arg == "--smoke") {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let RawWindowHandle::Win32(handle) = cc.window_handle().expect("Native window").as_raw()
        {
            let visible = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(handle.hwnd.get() as _)
            };
            assert_eq!(
                visible, 0,
                "Native window became visible before its first frame"
            );
        }
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_empty_and_overflowing_tabs_keeps_panel_height() {
        let ctx = egui::Context::default();
        for content_height in [0.0, 1600.0, 24.0, 0.0, 5000.0] {
            let mut measured = 0.0;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    let panel = egui::TopBottomPanel::bottom("git")
                        .default_height(230.0)
                        .height_range(150.0..=600.0)
                        .resizable(true)
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            ui.set_min_height(ui.available_height());
                            tool_tab(ui, "Log", true, true, false);
                            panel_body(ui, |ui| {
                                ui.allocate_space(egui::vec2(100.0, content_height));
                            });
                        });
                    measured = panel.response.rect.height();
                },
            );
            assert!(
                (measured - 230.0).abs() < 0.1,
                "Tab changed panel height to {measured}"
            );
        }
    }
}
