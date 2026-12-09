use super::*;

pub(super) fn field(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut String,
) -> egui::Response {
    field_with_password(ui, label, hint, value, false)
}

pub(super) fn field_with_password(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
) -> egui::Response {
    ui.label(tr(label));
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(tr(hint))
            .password(password)
            .margin(egui::vec2(9.0, 8.0))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(6.0);
    response
}

pub(super) fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(tr(label))
        .fill(Color32::from_rgb(53, 116, 240))
        .min_size(egui::vec2(96.0, 32.0))
}

#[derive(PartialEq)]
pub(super) enum FormAction {
    None,
    Submit,
    Cancel,
}

pub(super) fn footer(ui: &mut egui::Ui, label: &str, enabled: bool) -> FormAction {
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(6.0);
    let mut action = FormAction::None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add_enabled(enabled, primary(label)).clicked() {
            action = FormAction::Submit;
        }
        if ui
            .add_sized([88.0, 32.0], egui::Button::new(tr("Cancel")))
            .clicked()
        {
            action = FormAction::Cancel;
        }
    });
    action
}
