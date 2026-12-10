use super::*;

fn item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(tr(label)).shortcut_text(shortcut),
    )
    .clicked()
}

impl Workbench {
    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("main-menu")
            .exact_height(34.0)
            .frame(egui::Frame::new().fill(BG).inner_margin(0))
            .show(ctx, |panel| {
                let bounds = panel.max_rect();
                egui::Area::new(egui::Id::new("window-title-bar"))
                    .order(egui::Order::Foreground)
                    .movable(false)
                    .fixed_pos(bounds.min)
                    .show(ctx, |ui| {
                        ui.set_width(bounds.width());
                        ui.set_height(34.0);
                        ui.painter().rect_filled(bounds, 0.0, BG);
                        let controls = egui::Rect::from_min_max(
                            egui::pos2(bounds.right() - 138.0, bounds.top()),
                            bounds.max,
                        );
                        let mut controls_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(controls)
                                .layout(egui::Layout::right_to_left(egui::Align::Center)),
                        );
                        crate::appearance::window_controls(&mut controls_ui);
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
                                bounds.min,
                                egui::pos2(controls.left(), bounds.bottom()),
                            )),
                            |ui| {
                                egui::MenuBar::new()
                                    .style(|style: &mut egui::Style| {
                                        crate::appearance::menu_style(style);
                                        style.spacing.button_padding = egui::vec2(10.0, 3.0);
                                    })
                                    .config(
                                        egui::containers::menu::MenuConfig::new()
                                            .style(crate::appearance::menu_style),
                                    )
                                    .ui(ui, |ui| {
                                        ui.add_space(8.0);
                                        let brand = ui
                                            .horizontal(|ui| {
                                                ui.add(
                                                    egui::Image::new(egui::include_image!(
                                                        "assets/app.svg"
                                                    ))
                                                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                                                );
                                                ui.label(RichText::new("GITFROMIDEA").size(12.0));
                                            })
                                            .response;
                                        let drag = ui.interact(
                                            brand.rect,
                                            brand.id.with("title-drag"),
                                            egui::Sense::click_and_drag(),
                                        );
                                        crate::appearance::drag_title_bar(&drag);
                                        ui.add_space(12.0);
                                        ui.add_enabled_ui(!self.modal_open(), |ui| {
                                            ui.menu_button(tr("File"), |ui| self.file_menu(ui));
                                            ui.menu_button(tr("View"), |ui| self.view_menu(ui));
                                            let git_menu = ui.menu_button("Git", |ui| {
                                                self.git_menu(ui);
                                                ui.min_rect()
                                            });
                                            self.smoke_menu(
                                                ctx,
                                                &git_menu.response,
                                                git_menu.inner,
                                            );
                                            ui.menu_button(tr("Help"), |ui| self.help_menu(ui));
                                        });
                                        let (_, drag) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 34.0),
                                            egui::Sense::click_and_drag(),
                                        );
                                        crate::appearance::drag_title_bar(&drag);
                                    });
                            },
                        );
                    });
            });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(250.0);
        if item(ui, "打开…", "Ctrl+O", !self.busy) {
            self.submit(Job::Pick, tr("请选择仓库目录"));
            ui.close();
        }
        ui.menu_button(tr("Recent Projects"), |ui| {
            ui.set_min_width(280.0);
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for path in self.preferences.projects.clone() {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        if ui
                            .add_enabled(!self.busy, egui::Button::new(name))
                            .on_hover_text(path.to_string_lossy())
                            .clicked()
                        {
                            self.submit(Job::Open(path), tr("正在切换项目…"));
                            ui.close();
                        }
                    }
                    if self.preferences.projects.is_empty() {
                        ui.add_enabled(false, egui::Label::new(tr("No Recent Projects")));
                    }
                });
        });
        ui.separator();
        for title in ["Clone", "Init"] {
            if item(ui, title, "", !self.busy) {
                self.form(title, "");
                ui.close();
            }
        }
        ui.separator();
        if item(ui, "Exit", "Alt+F4", true) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(250.0);
        for (label, shortcut, selected) in [
            ("Commit", "Alt+0", self.commit_visible && !self.focused_diff),
            ("Git Log", "Alt+9", self.log_visible && !self.focused_diff),
            ("Maximize Diff", "Ctrl+D", self.focused_diff),
        ] {
            if ui
                .add_enabled(
                    self.state.is_some(),
                    egui::Button::new(tr(label))
                        .selected(selected)
                        .shortcut_text(shortcut),
                )
                .clicked()
            {
                match label {
                    "Commit" => {
                        self.commit_visible = !selected;
                        self.focused_diff = false;
                    }
                    "Git Log" => {
                        self.log_visible = !selected;
                        self.focused_diff = false;
                    }
                    _ => self.focused_diff = !selected,
                }
                ui.close();
            }
        }
        ui.separator();
        if item(ui, "Refresh", "F5", self.state.is_some() && !self.busy) {
            self.refresh();
            ui.close();
        }
        ui.menu_button(tr("Language"), |ui| self.language_menu(ui));
    }

    fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(240.0);
        if item(ui, "Keyboard Shortcuts", "", true) {
            self.information = Some((
                "Keyboard Shortcuts".into(),
                tr("Keyboard Shortcuts List").into(),
            ));
            ui.close();
        }
        ui.separator();
        if item(ui, "About GITFROMIDEA", "", true) {
            self.information = Some((
                "About GITFROMIDEA".into(),
                format!(
                    "GITFROMIDEA {}\n\n{}\nMIT\nhttps://github.com/roolefight/git4codex",
                    env!("CARGO_PKG_VERSION"),
                    tr("Native Git desktop application")
                ),
            ));
            ui.close();
        }
    }

    pub(super) fn language_menu(&mut self, ui: &mut egui::Ui) {
        for (language, label) in [
            (Language::System, tr("Follow System")),
            (Language::Chinese, "简体中文"),
            (Language::English, "English"),
        ] {
            if ui
                .selectable_value(&mut self.preferences.language, language, label)
                .changed()
            {
                crate::i18n::set_language(language);
                if !self.busy && self.error.is_empty() {
                    self.message = "就绪".into();
                }
                self.save_preferences = true;
                ui.ctx().request_repaint();
                ui.close();
            }
        }
    }

    pub(super) fn git_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(250.0);
        ui.add_enabled_ui(self.state.is_some() && !self.busy, |ui| {
            if item(ui, "Commit", "Ctrl+K", true) {
                self.commit_visible = true;
                self.focused_diff = false;
                self.focused_tool = Some("commit");
                ui.close();
            }
            if item(ui, "Push", "Ctrl+Shift+K", true) {
                self.request_push();
                ui.close();
            }
            if item(ui, "Fetch", "", true) {
                self.remote = self
                    .state
                    .as_ref()
                    .and_then(|s| s.remotes.first())
                    .cloned()
                    .unwrap_or_default();
                self.dialog = Some("Fetch".into());
                ui.close();
            }
            ui.menu_button(tr("Pull"), |ui| {
                if item(ui, "Fast-forward Only…", "", true) {
                    self.confirmation =
                        Some((tr("从上游拉取并快进当前分支？").into(), Action::Pull));
                    ui.close();
                }
                self.operation_items(
                    ui,
                    &[
                        ("Update with Rebase…", Advanced::PullRebase),
                        ("Update with Merge…", Advanced::PullMerge),
                    ],
                );
            });
            ui.separator();
            ui.menu_button(tr("Branches"), |ui| {
                if item(ui, "Branches", "", true) {
                    self.show_git_tab(1);
                    ui.close();
                }
                if item(ui, "New Branch…", "", true) {
                    self.field.clear();
                    self.dialog = Some("New Branch".into());
                    ui.close();
                }
                ui.separator();
                self.form_items(
                    ui,
                    &["Merge", "Rebase", "Interactive Rebase", "Compare Revisions"],
                );
                ui.separator();
                self.form_items(ui, &["Create Tag", "Delete Tag"]);
            });
            ui.menu_button(tr("Changes"), |ui| {
                self.form_items(
                    ui,
                    &["Apply Patch", "Export Working Patch", "Export Staged Patch"],
                );
                ui.separator();
                self.form_items(ui, &["Shelve Changes"]);
                for (label, tab) in [("Stash", 2), ("Shelf", 5)] {
                    if item(ui, label, "", true) {
                        self.show_git_tab(tab);
                        ui.close();
                    }
                }
            });
            ui.menu_button(tr("History"), |ui| {
                for kind in ["File History", "Annotate"] {
                    if item(ui, &format!("{}…", tr(kind)), "", true) {
                        if let Some(root) = self.root() {
                            self.submit(
                                Job::FileView(root, kind.into(), None),
                                tr("请选择仓库中的文件…"),
                            );
                        }
                        ui.close();
                    }
                }
                ui.separator();
                self.inspect_items(ui, &["Tags", "Reflog"]);
                self.form_items(ui, &["Unshallow"]);
            });
            ui.menu_button(tr("Remotes"), |ui| {
                self.form_items(ui, &["Add Remote", "Edit Remote", "Remove Remote"]);
                ui.separator();
                self.inspect_items(ui, &["Remotes"]);
            });
            ui.menu_button(tr("Worktrees"), |ui| {
                if item(ui, "Worktrees", "", true) {
                    self.show_git_tab(3);
                    ui.close();
                }
                ui.separator();
                self.form_items(ui, &["Repair Worktree"]);
                self.operation_items(ui, &[("Prune Missing Worktrees…", Advanced::WorktreePrune)]);
            });
            ui.menu_button(tr("Submodules"), |ui| {
                self.operation_items(
                    ui,
                    &[
                        ("Update Submodules…", Advanced::SubmoduleUpdate),
                        ("Sync Submodules…", Advanced::SubmoduleSync),
                    ],
                );
            });
            if self.state.as_ref().is_some_and(|state| state.operation) {
                ui.separator();
                self.operation_items(
                    ui,
                    &[
                        ("Continue Operation", Advanced::Continue),
                        ("Skip Current Commit…", Advanced::Skip),
                        ("Abort Operation…", Advanced::Abort),
                    ],
                );
            }
        });
    }

    fn form_items(&mut self, ui: &mut egui::Ui, titles: &[&str]) {
        for title in titles {
            if item(ui, title, "", true) {
                self.form(title, "");
                ui.close();
            }
        }
    }

    fn inspect_items(&mut self, ui: &mut egui::Ui, titles: &[&str]) {
        for title in titles {
            if item(ui, title, "", true) {
                if let Some(root) = self.root() {
                    self.submit(Job::Inspect(root, (*title).into()), tr("正在读取…"));
                }
                ui.close();
            }
        }
    }

    fn operation_items(&mut self, ui: &mut egui::Ui, actions: &[(&str, Advanced)]) {
        for (label, operation) in actions {
            if item(ui, label, "", true) {
                self.confirmation = Some((
                    tf("执行 {label}？", &[("label", tr(label).into())]),
                    Action::Advanced(operation.clone()),
                ));
                ui.close();
            }
        }
    }

    fn show_git_tab(&mut self, tab: usize) {
        self.log_tab = tab;
        self.log_visible = true;
        self.focused_diff = false;
        self.focused_tool = Some("git");
        if let Some(root) = self.root() {
            match tab {
                3 => self.submit(Job::Trees(root), tr("正在更新 Worktrees…")),
                5 => self.submit(Job::Shelves(root), tr("正在读取 Shelf…")),
                _ => {}
            }
        }
    }
}
