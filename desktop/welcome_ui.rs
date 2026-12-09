use super::*;

impl Workbench {
    pub(super) fn welcome(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("recent-projects")
            .exact_width(290.0)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(20))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable();
                }
                ui.add_space(12.0);
                ui.strong(tr("项目"));
                ui.add_space(16.0);
                if self.preferences.projects.is_empty() {
                    ui.label(RichText::new(tr("打开的仓库会显示在这里")).color(MUTED));
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for path in self.preferences.projects.clone() {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        if ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(name).frame(false),
                            )
                            .clicked()
                        {
                            self.submit(Job::Open(path.clone()), tr("正在打开仓库…"));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(path.to_string_lossy()).small().color(MUTED),
                            )
                            .truncate(),
                        );
                        ui.add_space(12.0);
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(32))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable();
                }
                ui.add_space((ui.available_height() * 0.27).max(40.0));
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("GITFROMIDEA").size(30.0).strong());
                    ui.add_space(10.0);
                    ui.label(RichText::new(tr("打开仓库，查看改动与提交历史")).color(MUTED));
                    ui.add_space(30.0);
                    ui.add_enabled_ui(!self.busy, |ui| {
                        if ui
                            .add_sized(
                                [280.0, 36.0],
                                egui::Button::new(tr("打开本地仓库…"))
                                    .fill(Color32::from_rgb(53, 116, 240)),
                            )
                            .clicked()
                        {
                            self.submit(Job::Pick, tr("请选择仓库或 Worktree 目录"));
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized([280.0, 36.0], egui::Button::new(tr("从远端克隆…")))
                            .clicked()
                        {
                            self.form("Clone", "");
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized([280.0, 36.0], egui::Button::new(tr("创建 Git 仓库…")))
                            .clicked()
                        {
                            self.form("Init", "");
                        }
                    });
                    ui.add_space(24.0);
                    if self.busy {
                        ui.spinner();
                        ui.label(tr(&self.message));
                    } else {
                        ui.label(
                            RichText::new(tr("Ctrl+O  打开仓库或 Worktree"))
                                .small()
                                .color(MUTED),
                        );
                    }
                });
            });
    }
}
