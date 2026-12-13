use super::*;

impl Workbench {
    pub(super) fn push_dialog(&mut self, ctx: &egui::Context, title: &str) {
        let mut open = true;
        egui::Window::new(tr(&title)).id(egui::Id::new(&title)).open(&mut open).collapsible(false).default_size([940.0, 560.0]).min_size([780.0, 440.0]).default_pos(ctx.content_rect().center() - egui::vec2(470.0, 280.0)).show(ctx, |ui| {
            if title == "Push Rejected" {
                ui.label(tr("远端分支包含本地没有的提交。先选择更新方式，解决冲突后重新审阅推送。"));
                let tracked = self.push_rejected.as_ref().is_some_and(|preview| self.state.as_ref().is_some_and(|state| state.branch == preview.branch && state.upstream == format!("{}/{}", preview.remote, preview.target)));
                if !tracked { ui.label(tr("推送目标不是当前上游，不能直接更新当前分支。请先 Fetch 并比较目标分支。")); }
                ui.add_enabled_ui(!self.busy && tracked, |ui| {
                    ui.horizontal(|ui| {
                        for (label, operation) in [("Merge and Review Push…", Advanced::PullMerge), ("Rebase and Review Push…", Advanced::PullRebase)] {
                            if ui.button(tr(label)).clicked() {
                                self.push_after_update = true;
                                self.mutate(Action::Advanced(operation));
                            }
                        }
                    });
                });
                if ui.button(tr("Return to Push")).clicked() { self.dialog = Some("Push Commits".into()); }
                return;
            }
            ui.set_min_size(egui::vec2(780.0, 440.0));
            ui.add_enabled_ui(!self.busy && self.confirmation.is_none(), |ui| {
                ui.columns(2, |columns| {
                    columns[0].label(tr("Remote"));
                    egui::ComboBox::from_id_salt("push-remote").width(columns[0].available_width()).selected_text(&self.remote).show_ui(&mut columns[0], |ui| {
                        if let Some(state) = &self.state {
                            for remote in &state.remotes {
                                if ui.selectable_value(&mut self.remote, remote.clone(), remote).changed() { self.preview = None; self.force_expected = None; }
                            }
                        }
                    });
                    if form_ui::field(&mut columns[1], "Target branch", "", &mut self.target).changed() { self.preview = None; self.force_expected = None; }
                });
                if ui.checkbox(&mut self.force_push, tr("Force Push with Lease")).changed() { self.preview = None; self.force_expected = None; }
                if ui.add_enabled(!self.remote.is_empty() && !self.target.trim().is_empty(), egui::Button::new(tr("Review Target and Commits"))).clicked() {
                    if let Some(root) = self.root() {
                        self.log_files.clear();
                        let job = if self.force_push { Job::ForcePreview(root, self.remote.clone(), self.target.clone()) } else { Job::Preview(root, self.remote.clone(), self.target.clone()) };
                        self.submit(job, tr("正在准备推送…"));
                    }
                }
            });
            let Some(preview) = self.preview.clone() else {
                ui.add_space(24.0);
                if self.busy { ui.spinner(); ui.label(tr("正在读取待推送提交…")); }
                else { ui.label(tr("选择远端与目标分支，然后审阅待推送提交。")); }
                return;
            };
            ui.separator();
            ui.strong(format!("{} → {}/{}", preview.branch, preview.remote, preview.target));
            ui.add(egui::Label::new(RichText::new(&preview.url).small().color(MUTED)).truncate()).on_hover_text(&preview.url);
            ui.label(RichText::new(tr("依据本地远端跟踪引用。最多显示 100 条提交；先 Fetch 可更新引用。")).small().color(MUTED));
            let list_height = (ui.available_height() - 124.0).clamp(120.0, 320.0);
            ui.columns(2, |columns| {
                columns[0].strong(tr("Commits"));
                egui::ScrollArea::vertical().id_salt("push-commits").min_scrolled_height(list_height).max_height(list_height).show(&mut columns[0], |ui| {
                    if preview.commits.is_empty() { ui.label(tr("没有待推送的提交。")); }
                    for commit in &preview.commits {
                        if ui.add_enabled(!self.busy, egui::Button::selectable(self.push_commit == commit.hash, format!("{}  {}", &commit.hash[..8], commit.subject))).clicked() {
                            if let Some(root) = self.root() { self.log_files.clear(); self.submit(Job::Files(root, commit.hash.clone()), tr("正在读取待推送提交的文件…")); }
                        }
                    }
                });
                columns[1].strong(tr("Changed Files"));
                let mut file = None;
                egui::ScrollArea::vertical().id_salt("push-files").min_scrolled_height(list_height).max_height(list_height).show(&mut columns[1], |ui| {
                    if self.log_files.is_empty() { ui.label(RichText::new(tr("选择提交以查看改动文件")).color(MUTED)); }
                    for path in &self.log_files {
                        ui.horizontal(|ui| {
                            file_icon(ui, path);
                            if ui.add_enabled(!self.busy, egui::Button::new(path).frame(false)).clicked() { file = Some(path.clone()); }
                        });
                    }
                });
                if let Some(file) = file { self.select(file, false, Some(self.push_commit.clone())); self.diff_window = true; }
            });
            ui.separator();
            ui.add_enabled_ui(!self.busy && self.confirmation.is_none(), |ui| {
                if self.force_push {
                    ui.colored_label(Color32::from_rgb(247,184,100), tr("将改写远端分支；远端提交与本次审阅不一致时会拒绝推送。"));
                    if let Some(expected) = self.force_expected.clone() {
                        ui.label(tf("Expected remote: {0}", &[("0", format!("{}", if expected.is_empty() { "(new branch)" } else { &expected }))]));
                        match form_ui::footer(ui, "Force Push…", !self.busy) {
                            form_ui::FormAction::Submit => self.confirmation = Some((tf("改写 {0}/{1} 至 {2}？", &[("0", format!("{}", preview.remote)), ("1", format!("{}", preview.target)), ("2", format!("{}", preview.head))]), Action::Advanced(Advanced::ForcePush { preview: preview.clone(), expected }))),
                            form_ui::FormAction::Cancel => self.dialog = None,
                            form_ui::FormAction::None => {}
                        }
                    }
                } else {
                    ui.checkbox(&mut self.upstream, tr("Set upstream after successful push"));
                    match form_ui::footer(ui, "Push", !self.busy) {
                        form_ui::FormAction::Submit => self.mutate(Action::Push { preview, upstream: self.upstream }),
                        form_ui::FormAction::Cancel => self.dialog = None,
                        form_ui::FormAction::None => {}
                    }
                }
            });
        });
        if !open {
            self.dialog = None;
        }
    }
}
