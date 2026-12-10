use super::*;

impl Workbench {
    pub(super) fn shelf_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(tr("Shelve Changes…")).clicked() {
                self.form("Shelve Changes", "WIP");
            }
            if ui.button(tr("Refresh")).clicked() {
                if let Some(root) = self.root() {
                    self.submit(Job::Shelves(root), tr("正在读取 Shelf…"));
                }
            }
        });
        let shelves = self.shelves.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (reference, hash, description) in shelves {
                ui.horizontal(|ui| {
                    ui.label(&description);
                    if ui.button(tr("View Changes")).clicked() {
                        if let Some(root) = self.root() {
                            self.submit(
                                Job::Compare(root, format!("{hash}^1"), hash.clone()),
                                tr("正在读取 Shelf 差异…"),
                            );
                        }
                    }
                    if ui.button(tr("Unshelve…")).clicked() {
                        self.confirmation = Some((
                            tf(
                                "恢复 {description}？保留 Shelf 备份。",
                                &[("description", format!("{}", description))],
                            ),
                            Action::Advanced(Advanced::Unshelve {
                                reference: reference.clone(),
                                hash: hash.clone(),
                            }),
                        ));
                    }
                    if ui.button(tr("Delete…")).clicked() {
                        self.confirmation = Some((
                            tf(
                                "删除 Shelf：{description}？",
                                &[("description", format!("{}", description))],
                            ),
                            Action::Advanced(Advanced::DeleteShelf { reference, hash }),
                        ));
                    }
                });
            }
        });
    }
    pub(super) fn form(&mut self, title: &str, value: &str) {
        self.field = value.into();
        self.path_field.clear();
        self.form_option = 0;
        self.dialog = Some(format!("Git: {title}"));
    }
    pub(super) fn git_menu(&mut self, ui: &mut egui::Ui) {
        egui::containers::menu::MenuButton::from_button(crate::appearance::toolbar_icon(
            egui::include_image!("assets/jetbrains/menu_dark.svg"),
            "Git",
            true,
        ))
        .ui(ui, |ui| {
            for title in ["Clone", "Init"] {
                if ui.button(tr(title)).clicked() {
                    self.form(title, "");
                    ui.close();
                }
            }
            ui.separator();
            ui.add_enabled_ui(self.state.is_some(), |ui| {
                for kind in ["File History", "Annotate"] {
                    if ui.button(format!("{}…", tr(kind))).clicked() {
                        if let Some(root) = self.root() {
                            self.submit(
                                Job::FileView(root, kind.into(), None),
                                tr("请选择仓库中的文件…"),
                            );
                        }
                        ui.close();
                    }
                }
                for title in [
                    "Merge",
                    "Rebase",
                    "Interactive Rebase",
                    "Compare Revisions",
                    "Create Tag",
                    "Delete Tag",
                    "Add Remote",
                    "Edit Remote",
                    "Remove Remote",
                    "Apply Patch",
                    "Export Working Patch",
                    "Export Staged Patch",
                    "Shelve Changes",
                    "Repair Worktree",
                    "Unshallow",
                ] {
                    if ui.button(tr(title)).clicked() {
                        self.form(title, "");
                        ui.close();
                    }
                }
                ui.separator();
                for kind in ["Tags", "Remotes", "Reflog"] {
                    if ui.button(tr(kind)).clicked() {
                        if let Some(root) = self.root() {
                            self.submit(Job::Inspect(root, kind.into()), tr("正在读取…"));
                        }
                        ui.close();
                    }
                }
                ui.separator();
                for (label, operation) in [
                    ("Update with Rebase…", Advanced::PullRebase),
                    ("Update with Merge…", Advanced::PullMerge),
                    ("Continue Operation", Advanced::Continue),
                    ("Skip Current Commit…", Advanced::Skip),
                    ("Abort Operation…", Advanced::Abort),
                    ("Update Submodules…", Advanced::SubmoduleUpdate),
                    ("Sync Submodules…", Advanced::SubmoduleSync),
                    ("Prune Missing Worktrees…", Advanced::WorktreePrune),
                ] {
                    if ui.button(tr(label)).clicked() {
                        self.confirmation = Some((
                            tf("执行 {label}？", &[("label", format!("{}", tr(label)))]),
                            Action::Advanced(operation),
                        ));
                        ui.close();
                    }
                }
            });
        })
        .0
        .on_hover_text("Git");
    }
    pub(super) fn branch_menu(&mut self, ui: &mut egui::Ui, branch: &str, local: bool) {
        for (label, operation) in [
            ("Merge into Current", Advanced::Merge(branch.into())),
            (
                "Rebase Current onto Selected",
                Advanced::Rebase(branch.into()),
            ),
        ] {
            if ui.button(tr(label)).clicked() {
                self.confirmation = Some((
                    tf(
                        "{label}: {branch}？",
                        &[
                            ("label", format!("{}", tr(label))),
                            ("branch", format!("{}", branch)),
                        ],
                    ),
                    Action::Advanced(operation),
                ));
                ui.close();
            }
        }
        if local {
            if ui.button(tr("Rename…")).clicked() {
                self.form("Rename Branch", branch);
                ui.close();
            }
            if ui.button(tr("Delete…")).clicked() {
                self.confirmation = Some((
                    tf(
                        "删除本地分支 {branch}？未合并分支会被拒绝。",
                        &[("branch", format!("{}", branch))],
                    ),
                    Action::Advanced(Advanced::DeleteBranch(branch.into())),
                ));
                ui.close();
            }
        } else if ui.button(tr("Checkout as New Local Branch…")).clicked() {
            self.form("Track Branch", branch);
            ui.close();
        }
    }
    pub(super) fn commit_menu(&mut self, ui: &mut egui::Ui, commit: &str) {
        if ui.button(tr("New Branch from Here…")).clicked() {
            self.form("Branch from Commit", "");
            self.path_field = commit.into();
            ui.close();
        }
        if ui.button(tr("Checkout Revision…")).clicked() {
            self.confirmation = Some((
                tf(
                    "以 Detached HEAD 查看 {commit}？如需继续提交，请先创建分支。",
                    &[("commit", format!("{}", commit))],
                ),
                Action::Advanced(Advanced::CheckoutRevision(commit.into())),
            ));
            ui.close();
        }
        if ui
            .button(tr("Interactively Rebase Commits after This…"))
            .clicked()
        {
            if let Some(root) = self.root() {
                self.submit(
                    Job::RebasePlan(root, commit.into()),
                    tr("正在准备变基列表…"),
                );
            }
            ui.close();
        }
        for (label, operation) in [
            ("Cherry-pick", Advanced::CherryPick(commit.into())),
            ("Revert Commit", Advanced::Revert(commit.into())),
        ] {
            if ui.button(tr(label)).clicked() {
                self.confirmation = Some((
                    tf(
                        "{label}: {commit}？",
                        &[
                            ("label", format!("{}", tr(label))),
                            ("commit", format!("{}", commit)),
                        ],
                    ),
                    Action::Advanced(operation),
                ));
                ui.close();
            }
        }
        if ui.button(tr("Reset Current Branch to Here…")).clicked() {
            self.form("Reset", commit);
            ui.close();
        }
        if ui.button(tr("New Tag…")).clicked() {
            self.form("Create Tag", "");
            self.path_field = commit.into();
            ui.close();
        }
        if ui.button(tr("Compare with HEAD")).clicked() {
            if let Some(root) = self.root() {
                self.submit(
                    Job::Compare(root, commit.into(), "HEAD".into()),
                    tr("正在比较版本…"),
                );
            }
            ui.close();
        }
        if ui.button(tr("Copy Revision Number")).clicked() {
            ui.ctx().copy_text(commit.into());
            ui.close();
        }
    }
    pub(super) fn operation_dialog(&mut self, ctx: &egui::Context, title: &str) {
        let mut open = true;
        let operation = title.trim_start_matches("Git: ");
        egui::Window::new(tr(operation))
            .id(egui::Id::new(title))
            .open(&mut open)
            .collapsible(false)
            .default_width(600.0)
            .min_size([520.0, 230.0])
            .default_pos(ctx.content_rect().center() - egui::vec2(300.0, 170.0))
            .show(ctx, |ui| {
                if self.busy || self.confirmation.is_some() {
                    ui.disable();
                }
                if let Some(root) = self.root() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(root.display().to_string())
                                .small()
                                .color(MUTED),
                        )
                        .truncate(),
                    )
                    .on_hover_text(root.display().to_string());
                    ui.add_space(12.0);
                }
                let (first, second) = match operation {
                    "Clone" => ("Repository URL", Some(tr("新目录的绝对路径"))),
                    "Init" => (tr("已有目录的绝对路径"), None),
                    "Add Remote" | "Edit Remote" => ("Remote name", Some("URL")),
                    "Rename Branch" => (tr("原分支"), Some(tr("新分支名称"))),
                    "Track Branch" => (
                        tr("远端分支，例如 origin/feature"),
                        Some(tr("新本地分支名称")),
                    ),
                    "Create Tag" => ("Tag name", Some(tr("Commit / branch（默认 HEAD）"))),
                    "Delete Tag" => ("Tag name", None),
                    "Remove Remote" => ("Remote name", None),
                    "Apply Patch" => (tr("补丁文件绝对路径"), None),
                    "Export Working Patch" | "Export Staged Patch" => {
                        (tr("新补丁文件的绝对路径"), None)
                    }
                    "Shelve Changes" => ("Shelf description", None),
                    "Repair Worktree" => (tr("Worktree 绝对路径"), None),
                    "Move Worktree" => (tr("原 Worktree 目录"), Some(tr("新目录的绝对路径"))),
                    "Branch from Commit" => ("New branch name", Some("Commit")),
                    "Unshallow" => ("Remote name", None),
                    "Stash as Branch" => ("New branch name", Some("Stash reference")),
                    "Compare Revisions" => ("Base revision", Some("Target revision")),
                    _ => ("Commit / branch", None),
                };
                form_ui::field(ui, first, "", &mut self.field);
                if let Some(second) = second {
                    form_ui::field(ui, second, "", &mut self.path_field);
                }
                if operation == "Reset" {
                    ui.radio_value(&mut self.form_option, 0, tr("Soft — 保留暂存区和工作文件"));
                    ui.radio_value(
                        &mut self.form_option,
                        1,
                        tr("Mixed — 取消暂存，保留工作文件"),
                    );
                    ui.radio_value(&mut self.form_option, 2, tr("Hard — 丢弃暂存及工作区修改"));
                }
                let valid = !self.field.trim().is_empty()
                    && (second.is_none()
                        || operation == "Create Tag"
                        || !self.path_field.trim().is_empty());
                if !valid {
                    ui.label(
                        RichText::new(tr("请填写必填项后继续。"))
                            .small()
                            .color(MUTED),
                    );
                }
                let button = match operation {
                    "Clone" => "Clone",
                    "Init" => "Create Repository",
                    "Compare Revisions" => "Compare",
                    _ => "Continue…",
                };
                let action = form_ui::footer(ui, button, valid && !self.busy);
                if action == form_ui::FormAction::Cancel {
                    self.dialog = None;
                }
                if action != form_ui::FormAction::Submit {
                    return;
                }
                if operation == "Clone" || operation == "Init" {
                    let (directory, url) = if operation == "Clone" {
                        (PathBuf::from(&self.path_field), Some(self.field.clone()))
                    } else {
                        (PathBuf::from(&self.field), None)
                    };
                    self.submit(Job::Setup(directory, url), tr("正在准备仓库…"));
                    self.dialog = None;
                    return;
                }
                if operation == "Compare Revisions" {
                    if let Some(root) = self.root() {
                        self.submit(
                            Job::Compare(root, self.field.clone(), self.path_field.clone()),
                            tr("正在比较版本…"),
                        );
                    }
                    self.dialog = None;
                    return;
                }
                if operation == "Interactive Rebase" {
                    if let Some(root) = self.root() {
                        self.submit(
                            Job::RebasePlan(root, self.field.clone()),
                            tr("正在准备变基列表…"),
                        );
                    }
                    self.dialog = None;
                    return;
                }
                let action = match operation {
                    "Branch from Commit" => Advanced::BranchFromCommit {
                        branch: self.field.clone(),
                        target: self.path_field.clone(),
                    },
                    "Unshallow" => Advanced::Unshallow(self.field.clone()),
                    "Stash as Branch" => {
                        let Some((reference, hash, _)) = self.state.as_ref().and_then(|s| {
                            s.stashes
                                .iter()
                                .find(|(reference, _, _)| reference == &self.path_field)
                        }) else {
                            self.error = tr("请选择已有 Stash。").into();
                            return;
                        };
                        Advanced::StashBranch {
                            reference: reference.clone(),
                            hash: hash.clone(),
                            branch: self.field.clone(),
                        }
                    }
                    "Merge" => Advanced::Merge(self.field.clone()),
                    "Rebase" => Advanced::Rebase(self.field.clone()),
                    "Reset" => Advanced::Reset {
                        target: self.field.clone(),
                        mode: match self.form_option {
                            1 => ResetMode::Mixed,
                            2 => ResetMode::Hard,
                            _ => ResetMode::Soft,
                        },
                    },
                    "Rename Branch" => Advanced::RenameBranch {
                        old: self.field.clone(),
                        new: self.path_field.clone(),
                    },
                    "Track Branch" => Advanced::TrackBranch {
                        remote: self.field.clone(),
                        local: self.path_field.clone(),
                    },
                    "Create Tag" => Advanced::Tag {
                        name: self.field.clone(),
                        target: if self.path_field.is_empty() {
                            "HEAD".into()
                        } else {
                            self.path_field.clone()
                        },
                        message: String::new(),
                    },
                    "Delete Tag" => Advanced::DeleteTag(self.field.clone()),
                    "Add Remote" => Advanced::RemoteAdd {
                        name: self.field.clone(),
                        url: self.path_field.clone(),
                    },
                    "Edit Remote" => Advanced::RemoteEdit {
                        name: self.field.clone(),
                        url: self.path_field.clone(),
                    },
                    "Remove Remote" => Advanced::RemoteRemove(self.field.clone()),
                    "Apply Patch" => Advanced::ApplyPatch(PathBuf::from(&self.field)),
                    "Export Working Patch" | "Export Staged Patch" => Advanced::ExportPatch {
                        path: PathBuf::from(&self.field),
                        staged: operation == "Export Staged Patch",
                    },
                    "Shelve Changes" => Advanced::Shelve(self.field.clone()),
                    "Repair Worktree" => Advanced::WorktreeRepair(PathBuf::from(&self.field)),
                    "Move Worktree" => Advanced::WorktreeMove {
                        from: PathBuf::from(&self.field),
                        to: PathBuf::from(&self.path_field),
                    },
                    _ => return,
                };
                let warning = if operation == "Reset" && self.form_option == 2 {
                    tr("将不可恢复地丢弃当前暂存和工作文件修改。")
                } else {
                    tr("请确认当前仓库与目标。")
                };
                self.confirmation = Some((
                    format!("{}: {}\n{warning}", tr(operation), self.field),
                    Action::Advanced(action),
                ));
                self.dialog = None;
            });
        if !open {
            self.dialog = None;
        }
    }
}
