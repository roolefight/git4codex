use super::*;

impl Workbench {
    pub(super) fn push_dialog(&mut self, ctx: &egui::Context, title: &str) {
        let mut open = true;
        egui::Window::new(title).open(&mut open).collapsible(false).default_width(900.0).show(ctx, |ui| {
            if title == "Push Rejected" {
                ui.label("远端分支包含本地没有的提交。先选择更新方式，解决冲突后重新审阅推送。");
                let tracked = self.push_rejected.as_ref().is_some_and(|preview| self.state.as_ref().is_some_and(|state| state.branch == preview.branch && state.upstream == format!("{}/{}", preview.remote, preview.target)));
                if !tracked { ui.label("推送目标不是当前上游，不能直接更新当前分支。请先 Fetch 并比较目标分支。"); }
                ui.add_enabled_ui(!self.busy && tracked, |ui| {
                    ui.horizontal(|ui| {
                        for (label, operation) in [("Merge and Review Push…", Advanced::PullMerge), ("Rebase and Review Push…", Advanced::PullRebase)] {
                            if ui.button(label).clicked() {
                                self.push_after_update = true;
                                self.mutate(Action::Advanced(operation));
                            }
                        }
                    });
                });
                if ui.button("Return to Push").clicked() { self.dialog = Some("Push Commits".into()); }
                return;
            }
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_label("Remote").selected_text(&self.remote).show_ui(ui, |ui| {
                        if let Some(state) = &self.state {
                            for remote in &state.remotes {
                                if ui.selectable_value(&mut self.remote, remote.clone(), remote).changed() { self.preview = None; self.force_expected = None; }
                            }
                        }
                    });
                    ui.label("Target branch");
                    if ui.text_edit_singleline(&mut self.target).changed() { self.preview = None; self.force_expected = None; }
                });
                if ui.checkbox(&mut self.force_push, "Force Push with Lease").changed() { self.preview = None; self.force_expected = None; }
                if ui.button("Review Target and Commits").clicked() {
                    if let Some(root) = self.root() {
                        self.log_files.clear();
                        let job = if self.force_push { Job::ForcePreview(root, self.remote.clone(), self.target.clone()) } else { Job::Preview(root, self.remote.clone(), self.target.clone()) };
                        self.submit(job, "正在准备推送…");
                    }
                }
            });
            let Some(preview) = self.preview.clone() else { return; };
            ui.separator();
            ui.strong(format!("{} → {}/{}", preview.branch, preview.remote, preview.target));
            ui.label(&preview.url);
            ui.label(RichText::new("依据本地远端跟踪引用。最多显示 100 条提交；先 Fetch 可更新引用。").small().color(MUTED));
            ui.columns(2, |columns| {
                columns[0].strong("Commits");
                egui::ScrollArea::vertical().id_salt("push-commits").max_height(260.0).show(&mut columns[0], |ui| {
                    for commit in &preview.commits {
                        if ui.add_enabled(!self.busy, egui::Button::selectable(self.log_commit == commit.hash, format!("{}  {}", &commit.hash[..8], commit.subject))).clicked() {
                            if let Some(root) = self.root() { self.log_files.clear(); self.submit(Job::Files(root, commit.hash.clone()), "正在读取待推送提交的文件…"); }
                        }
                    }
                });
                columns[1].strong("Changed Files");
                let mut file = None;
                egui::ScrollArea::vertical().id_salt("push-files").max_height(260.0).show(&mut columns[1], |ui| {
                    for path in &self.log_files {
                        ui.horizontal(|ui| {
                            file_icon(ui, path);
                            if ui.add_enabled(!self.busy, egui::Button::new(path).frame(false)).clicked() { file = Some(path.clone()); }
                        });
                    }
                });
                if let Some(file) = file { self.select(file, false, Some(self.log_commit.clone())); self.diff_window = true; }
            });
            ui.separator();
            ui.add_enabled_ui(!self.busy, |ui| {
                if self.force_push {
                    ui.colored_label(Color32::from_rgb(247,184,100), "将改写远端分支；远端提交与本次审阅不一致时会拒绝推送。");
                    if let Some(expected) = self.force_expected.clone() {
                        ui.label(format!("Expected remote: {}", if expected.is_empty() { "(new branch)" } else { &expected }));
                        if ui.button("Force Push…").clicked() { self.confirmation = Some((format!("改写 {}/{} 至 {}？", preview.remote, preview.target, preview.head), Action::Advanced(Advanced::ForcePush { preview: preview.clone(), expected }))); }
                    }
                } else {
                    ui.checkbox(&mut self.upstream, "Set upstream after successful push");
                    if ui.button("Push").clicked() { self.mutate(Action::Push { preview, upstream: self.upstream }); }
                }
            });
        });
        if !open {
            self.dialog = None;
        }
    }
}
