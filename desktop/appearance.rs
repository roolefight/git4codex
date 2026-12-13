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
    // Tree rows, table cells and toolbar captions belong to their parent
    // controls. A selectable Label would claim both clicks and drag gestures.
    style.interaction.selectable_labels = false;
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

// ManyIslandsDark selection-bg-active / selection-bg-inactive.
pub fn selection_color(focused: bool) -> Color32 {
    if focused {
        Color32::from_rgb(42, 67, 113)
    } else {
        Color32::from_rgb(51, 53, 59)
    }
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

// Compact desktop menus: consistent row height, text inset and shortcut column.
// MenuBar and its nested popups share this style rather than dialog buttons.
pub fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.interact_size.y = 26.0;
    style.spacing.button_padding = egui::vec2(10.0, 3.0);
    style.spacing.item_spacing = egui::vec2(4.0, 2.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(67, 69, 74);
    style.visuals.widgets.open.weak_bg_fill = Color32::from_rgb(67, 69, 74);
}

pub fn drag_title_bar(response: &egui::Response) {
    if response.double_clicked() {
        let maximized = response.ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        response.ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        response.ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

// The menu shares the client title bar. Keep system window actions outside
// disabled Git controls, so loading and dialogs never trap the window.
pub fn window_controls(ui: &mut egui::Ui) {
    let maximized = ui.ctx().input(|input| input.viewport().maximized.unwrap_or(false));
    toolbar(ui);
    ui.spacing_mut().item_spacing.x = 0.0;
    for (label, icon, command) in [
        ("Close Window", egui::include_image!("assets/jetbrains/log_closeSmall_dark.svg"), egui::ViewportCommand::Close),
        (if maximized { "Restore Window" } else { "Maximize Window" },
            if maximized { egui::include_image!("assets/jetbrains/restore_dark.svg") }
            else { egui::include_image!("assets/jetbrains/maximize_dark.svg") },
            egui::ViewportCommand::Maximized(!maximized)),
        ("Minimize Window", egui::include_image!("assets/jetbrains/hide_dark.svg"), egui::ViewportCommand::Minimized(true)),
    ] {
        ui.scope(|ui| {
            if label == "Close Window" {
                ui.visuals_mut().widgets.hovered.weak_bg_fill = Color32::from_rgb(196, 43, 28);
            }
            let response = ui.add_sized([46.0, 34.0], egui::Button::image(
                egui::Image::new(icon).alt_text(crate::i18n::tr(label))
                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
            ).corner_radius(0)).on_hover_text(crate::i18n::tr(label));
            if response.clicked() { ui.ctx().send_viewport_cmd(command); }
        });
    }
}

pub fn resize_window(ctx: &egui::Context) {
    if ctx.input(|input| input.viewport().maximized.unwrap_or(false)
        || input.viewport().fullscreen.unwrap_or(false)) { return; }
    let rect = ctx.content_rect();
    let edge = 5.0;
    let corner = 10.0;
    use egui::{CursorIcon, ResizeDirection};
    for (direction, cursor, min, max) in [
        (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe, rect.min, rect.min + egui::vec2(corner, corner)),
        (ResizeDirection::North, CursorIcon::ResizeVertical, rect.min + egui::vec2(corner, 0.0), rect.right_top() + egui::vec2(-corner, edge)),
        (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw, rect.right_top() - egui::vec2(corner, 0.0), rect.right_top() + egui::vec2(0.0, corner)),
        (ResizeDirection::East, CursorIcon::ResizeHorizontal, rect.right_top() + egui::vec2(-edge, corner), rect.max - egui::vec2(0.0, corner)),
        (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe, rect.max - egui::vec2(corner, corner), rect.max),
        (ResizeDirection::South, CursorIcon::ResizeVertical, rect.left_bottom() + egui::vec2(corner, -edge), rect.max - egui::vec2(corner, 0.0)),
        (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw, rect.left_bottom() - egui::vec2(0.0, corner), rect.left_bottom() + egui::vec2(corner, 0.0)),
        (ResizeDirection::West, CursorIcon::ResizeHorizontal, rect.min + egui::vec2(0.0, corner), rect.left_bottom() + egui::vec2(edge, -corner)),
    ] {
        let area = egui::Area::new(egui::Id::new(("window-resize", direction as u8)))
            .order(egui::Order::Foreground).movable(false).constrain(false)
            .fixed_pos(min).show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(max - min, egui::Sense::click_and_drag());
                if response.is_pointer_button_down_on()
                    && ctx.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary))
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
                response.on_hover_cursor(cursor);
            });
        ctx.move_to_top(area.response.layer_id);
    }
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
            let window = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
            let mut rect = windows_sys::Win32::Foundation::RECT::default();
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window, &mut rect); }
            let hit = |x: i32, y: i32| unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                    window, windows_sys::Win32::UI::WindowsAndMessaging::WM_NCHITTEST, 0,
                    ((x as u16 as u32) | ((y as u16 as u32) << 16)) as isize,
                )
            };
            assert_eq!(hit(rect.left + 30, rect.top + 17), 1, "Client title bar must receive menu clicks");
            let style = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW(
                window, windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
            ) };
            assert_ne!(style as u32 & windows_sys::Win32::UI::WindowsAndMessaging::WS_SIZEBOX, 0,
                "Client resize handles require a resizable native window");
        }
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_edges_start_resizing_in_all_eight_directions() {
        use egui::ResizeDirection::*;
        for (x, y, direction) in [
            (1.0, 1.0, NorthWest), (200.0, 1.0, North), (399.0, 1.0, NorthEast),
            (399.0, 100.0, East), (399.0, 199.0, SouthEast), (200.0, 199.0, South),
            (1.0, 199.0, SouthWest), (1.0, 100.0, West),
        ] {
            let ctx = egui::Context::default();
            let mut commands = Vec::new();
            for press in [false, false, true] {
                let position = egui::pos2(x, y);
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0))),
                    ..Default::default()
                };
                input.events.push(egui::Event::PointerMoved(position));
                if press {
                    input.events.push(egui::Event::PointerButton { pos: position,
                        button: egui::PointerButton::Primary, pressed: true,
                        modifiers: egui::Modifiers::NONE });
                }
                let output = ctx.run(input, resize_window);
                commands.extend(output.viewport_output[&egui::ViewportId::ROOT].commands.clone());
            }
            assert!(commands.contains(&egui::ViewportCommand::BeginResize(direction)),
                "Window edge did not start {direction:?}: {commands:?}");
        }
    }

    #[test]
    fn title_controls_emit_native_window_commands() {
        for (x, maximized, expected) in [
            (115.0, false, egui::ViewportCommand::Close),
            (69.0, false, egui::ViewportCommand::Maximized(true)),
            (69.0, true, egui::ViewportCommand::Maximized(false)),
            (23.0, false, egui::ViewportCommand::Minimized(true)),
        ] {
            let ctx = egui::Context::default();
            let mut commands = Vec::new();
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 100.0))),
                    ..Default::default()
                };
                input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().maximized = Some(maximized);
                if let Some(pressed) = pressed {
                    let position = egui::pos2(x, 17.0);
                    input.events.push(egui::Event::PointerMoved(position));
                    input.events.push(egui::Event::PointerButton {
                        pos: position, button: egui::PointerButton::Primary, pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                        let mut buttons = ui.new_child(egui::UiBuilder::new()
                            .max_rect(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(138.0, 34.0)))
                            .layout(egui::Layout::right_to_left(egui::Align::Center)));
                        window_controls(&mut buttons);
                    });
                });
                commands.extend(output.viewport_output[&egui::ViewportId::ROOT].commands.clone());
            }
            assert!(commands.contains(&expected), "Window control did not send {expected:?}: {commands:?}");
        }
    }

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
