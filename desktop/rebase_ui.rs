use super::*;

impl Workbench {
    pub(super) fn rebase_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut apply = false;
        egui::Window::new("Interactive Rebase").open(&mut open).default_width(820.0).show(ctx, |ui| {
            let Some(plan) = &mut self.rebase_plan else { return; };
            ui.label(format!("Base: {} · HEAD: {}", &plan.base[..8], &plan.head[..8]));
            ui.label("从上到下重放。Reword 修改说明，Squash/Fixup 合入前一个保留的提交，Drop 丢弃该提交。");
            let mut swap = None;
            let count = plan.entries.len();
            egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
                for (index, entry) in plan.entries.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() { swap = Some((index, index - 1)); }
                            if ui.add_enabled(index + 1 < count, egui::Button::new("↓")).clicked() { swap = Some((index, index + 1)); }
                            egui::ComboBox::from_id_salt("rebase-action").width(85.0).selected_text(&entry.action).show_ui(ui, |ui| {
                                for value in ["pick","reword","squash","fixup","drop"] { ui.selectable_value(&mut entry.action, value.into(), value); }
                            });
                            ui.monospace(&entry.hash[..8]);
                            ui.label(entry.message.lines().next().unwrap_or(""));
                        });
                        if entry.action == "reword" { ui.add(egui::TextEdit::multiline(&mut entry.message).desired_width(f32::INFINITY).desired_rows(3)); }
                    });
                }
            });
            if let Some((a,b)) = swap { plan.entries.swap(a,b); }
            ui.separator();
            ui.label("这会改写所选提交的历史。遇到冲突会暂停，可在 Git 菜单继续、跳过或中止。");
            apply = ui.add_enabled(!self.busy, egui::Button::new("Start Rebase…")).clicked();
        });
        if apply {
            if let Some(plan) = self.rebase_plan.clone() {
                self.confirmation = Some((
                    format!("确认重放并改写 {} 个提交？", plan.entries.len()),
                    Action::Advanced(Advanced::InteractiveRebase(plan)),
                ));
                self.dialog = None;
            }
        }
        if !open {
            self.dialog = None;
        }
    }
}
