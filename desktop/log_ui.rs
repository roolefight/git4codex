use super::*;

pub(super) struct State {
    pub details: Option<git::CommitDetails>,
    pub tree: Tree,
    pub loading: bool,
    recent: VecDeque<(String, git::CommitDetails)>,
    branch_trees: Option<[Tree; 2]>,
    branch_version: String,
    branch_filter: String,
    show_details: bool,
    group_files: bool,
    show_hash: bool,
    expand_files: Option<bool>,
    filter_pending: bool,
    text_changed: bool,
    filter_popup_open: bool,
    open_tabs: BTreeSet<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            details: None,
            tree: Tree::default(),
            loading: false,
            recent: VecDeque::new(),
            branch_trees: None,
            branch_version: String::new(),
            branch_filter: String::new(),
            show_details: true,
            group_files: true,
            show_hash: false,
            expand_files: None,
            filter_pending: false,
            text_changed: false,
            filter_popup_open: false,
            open_tabs: BTreeSet::from([0, 3]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pane {
    Branches,
    Commits,
    Changes,
    Details,
}

// MainFrame.java: the changes browser occupies 30% of the log area;
// commit details occupy the bottom 30% of that browser, separated by 1 px.
fn layout(
    ui: &mut egui::Ui,
    details: bool,
    mut content: impl FnMut(Pane, &mut egui::Ui),
) -> Vec<(Pane, egui::Rect)> {
    let mut regions = Vec::new();
    // During a Windows minimize/restore a frame can have less usable space
    // than the three resizable panes require. Do not persist clamped splitter
    // positions from that frame. The next normal frame reuses the old layout.
    let bounds = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    if bounds.width() < 120.0 + 240.0 + 120.0 || bounds.height() < 40.0 + 60.0 {
        return regions;
    }
    let width = ui.available_width();
    let branches = egui::SidePanel::left("log-refs")
        .default_width(250.0)
        .width_range(120.0..=width * 0.4)
        .resizable(true)
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            ui.set_min_size(ui.available_size());
            content(Pane::Branches, ui);
        });
    regions.push((Pane::Branches, branches.response.rect));
    let remaining_width = ui.available_width();
    egui::SidePanel::right("log-files")
        .default_width(remaining_width * 0.3)
        .width_range(120.0..=(remaining_width - 240.0).max(120.0))
        .resizable(true)
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            // PanelState must store the allocated bounds even with no selection.
            // Otherwise the visible divider and its resize hit area diverge.
            ui.set_min_size(ui.available_size());
            if details {
                let height = ui.available_height();
                let panel = egui::TopBottomPanel::bottom("log-details")
                    .default_height(height * 0.3)
                    .height_range(40.0..=(height - 60.0).max(40.0))
                    .resizable(true)
                    .frame(egui::Frame::NONE)
                    .show_inside(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        content(Pane::Details, ui);
                    });
                regions.push((Pane::Details, panel.response.rect));
            }
            let rect = ui.available_rect_before_wrap();
            content(Pane::Changes, ui);
            regions.push((Pane::Changes, rect));
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            regions.push((Pane::Commits, ui.available_rect_before_wrap()));
            content(Pane::Commits, ui);
        });
    regions
}

fn action(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, tooltip: &str) -> egui::Response {
    ui.add_sized(
        [28.0, 28.0],
        egui::Button::image(egui::Image::new(icon).fit_to_exact_size(egui::vec2(16.0, 16.0)))
            .frame(false),
    )
    .on_hover_text(tr(tooltip))
}

fn toolbar(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 2))
        .show(ui, |ui| {
            crate::appearance::toolbar(ui);
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
            ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
            ui.spacing_mut().interact_size.y = 28.0;
            ui.set_height(28.0);
            ui.horizontal(content);
        });
}

fn commit_table(ui: &mut egui::Ui, show_hash: bool) -> egui_extras::TableBuilder<'_> {
    // InvisibleResizableHeader only exposes column dividers while interacting.
    ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
    let mut table = egui_extras::TableBuilder::new(ui)
        .id_salt("idea-commit-history-table")
        .sense(egui::Sense::click())
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .auto_shrink([false, false])
        .column(egui_extras::Column::remainder().at_least(100.0).clip(true))
        .column(
            egui_extras::Column::initial(112.0)
                .range(60.0..=300.0)
                .clip(true),
        )
        .column(
            egui_extras::Column::initial(100.0)
                .range(60.0..=300.0)
                .clip(true),
        );
    if show_hash {
        table = table.column(
            egui_extras::Column::initial(80.0)
                .range(64.0..=160.0)
                .clip(true),
        );
    }
    table
}

impl Workbench {
    pub(super) fn log_header(&mut self, ui: &mut egui::Ui) {
        let names = [
            "Log",
            "Branches",
            "Stash",
            "Worktrees",
            "Pull Requests",
            "Shelf",
        ];
        let branch = if self.log_ref == "HEAD" {
            self.state
                .as_ref()
                .map(|state| state.branch.as_str())
                .unwrap_or("HEAD")
        } else {
            self.log_ref.as_str()
        };
        let labels: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if index == 0 && branch != "--all" && !branch.is_empty() {
                    format!("{}: {branch}", tr(name))
                } else {
                    tr(name).to_owned()
                }
            })
            .collect();
        self.log_view.open_tabs.insert(self.log_tab);
        let mut activate = None;
        ui.horizontal(|ui| {
            crate::appearance::toolbar(ui);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.set_height(41.0);
            ui.add_space(12.0);
            ui.strong("Git");
            ui.add_space(16.0);
            let tabs_width = (ui.available_width() - 64.0).max(0.0);
            ui.allocate_ui_with_layout(
                egui::vec2(tabs_width, 41.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(tabs_width);
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    let widths: Vec<_> = labels
                        .iter()
                        .enumerate()
                        .map(|(index, label)| {
                            (ui.painter()
                                .layout_no_wrap(
                                    label.clone(),
                                    FontId::proportional(14.0),
                                    Color32::WHITE,
                                )
                                .size()
                                .x
                                + 24.0
                                + if index == 0 { 0.0 } else { 24.0 })
                            .min(240.0)
                        })
                        .collect();
                    let mut visible: Vec<_> = self.log_view.open_tabs.iter().copied().collect();
                    let budget = (tabs_width - 64.0).max(0.0);
                    while visible.iter().map(|index| widths[*index]).sum::<f32>() > budget
                        && visible.len() > 1
                    {
                        let remove = visible
                            .iter()
                            .rposition(|index| *index != self.log_tab)
                            .unwrap();
                        visible.remove(remove);
                    }
                    for index in visible {
                        let width = widths[index].min((ui.available_width() - 64.0).max(0.0));
                        let (response, closed) = ui
                            .allocate_ui_with_layout(
                                egui::vec2(width, 41.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    crate::appearance::tool_tab(
                                        ui,
                                        &labels[index],
                                        self.log_tab == index,
                                        self.focused_tool == Some("git"),
                                        index != 0,
                                    )
                                },
                            )
                            .inner;
                        if closed {
                            self.log_view.open_tabs.remove(&index);
                            if self.log_tab == index {
                                activate = Some(0);
                            }
                        } else if response.clicked() {
                            activate = Some(index);
                        }
                    }
                    ui.menu_image_button(
                        egui::Image::new(egui::include_image!("assets/jetbrains/log_add_dark.svg"))
                            .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                        |ui| {
                            for (index, name) in names.iter().enumerate() {
                                if ui.button(tr(name)).clicked() {
                                    activate = Some(index);
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text(tr("Open Tab"));
                    ui.menu_image_button(
                        egui::Image::new(egui::include_image!(
                            "assets/jetbrains/log_chevronDown_dark.svg"
                        ))
                        .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                        |ui| {
                            for index in &self.log_view.open_tabs {
                                if ui
                                    .selectable_label(self.log_tab == *index, &labels[*index])
                                    .clicked()
                                {
                                    activate = Some(*index);
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text(tr("Show Tabs"));
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new("−")
                            .frame(false)
                            .min_size(egui::vec2(28.0, 28.0)),
                    )
                    .on_hover_text(tr("Hide Tool Window"))
                    .clicked()
                {
                    self.log_visible = false;
                }
                ui.menu_image_button(
                    egui::Image::new(egui::include_image!(
                        "assets/jetbrains/log_moreVertical_dark.svg"
                    ))
                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                    |ui| {
                        ui.checkbox(&mut self.log_view.show_details, tr("Show Details"));
                        if ui.button(tr("Close Other Tabs")).clicked() {
                            self.log_view
                                .open_tabs
                                .retain(|index| *index == 0 || *index == self.log_tab);
                            ui.close();
                        }
                    },
                )
                .response
                .on_hover_text(tr("View Options"));
            });
        });
        if let Some(index) = activate {
            self.log_view.open_tabs.insert(index);
            self.focused_tool = Some("git");
            if index != self.log_tab {
                self.show_git_tab(index);
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn log_content(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let regions = layout(ui, self.log_view.show_details, |pane, ui| match pane {
            Pane::Branches => self.log_branches(ui),
            Pane::Commits => self.log_commits(ui),
            Pane::Changes => self.log_changes(ui),
            Pane::Details => self.log_details(ui),
        });
        if self.log_view.filter_pending && !self.log_view.filter_popup_open && !self.busy {
            if let Some(root) = self.root() {
                self.log_view.filter_pending = false;
                self.log_view.text_changed = false;
                self.submit(
                    Job::History(root, self.log_ref.clone(), 0, self.log_filter.clone()),
                    tr("正在筛选日志…"),
                );
            }
        }
        if std::env::args().any(|arg| arg == "--smoke") {
            for (_, rect) in &regions {
                assert!(
                    ui.clip_rect().expand(1.0).contains_rect(*rect),
                    "Log pane {rect:?} escaped {:?} in {:?}", ui.clip_rect(), ui.ctx().content_rect()
                );
            }
            for (index, (_, first)) in regions.iter().enumerate() {
                for (_, second) in regions.iter().skip(index + 1) {
                    assert!(
                        !first.shrink(1.0).intersects(second.shrink(1.0)),
                        "Log panes overlap"
                    );
                }
            }
        }
    }

    fn log_branches(&mut self, ui: &mut egui::Ui) {
        egui::SidePanel::left("log-branch-actions")
            .exact_width(40.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 2)))
            .show_inside(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.add_enabled_ui(!self.busy, |ui| {
                    if action(
                        ui,
                        egui::include_image!("assets/jetbrains/log_add_dark.svg"),
                        "+ New Branch",
                    )
                    .clicked()
                    {
                        self.field.clear();
                        self.dialog = Some("New Branch".into());
                    }
                    if action(
                        ui,
                        egui::include_image!("assets/jetbrains/log_refresh_dark.svg"),
                        "Fetch",
                    )
                    .clicked()
                    {
                        if let Some(remote) = self
                            .state
                            .as_ref()
                            .and_then(|state| state.remotes.first())
                            .cloned()
                        {
                            self.mutate(Action::Fetch(remote));
                        }
                    }
                });
            });
        toolbar(ui, |ui| {
            ui.add(
                egui::Image::new(egui::include_image!("assets/jetbrains/log_search_dark.svg"))
                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
            );
            if ui.add(
                egui::TextEdit::singleline(&mut self.log_view.branch_filter)
                    .hint_text(tr("Branch or tag"))
                    .desired_width(ui.available_width()),
            ).changed() {
                self.log_view.branch_trees = None;
            }
        });
        let Some(state) = &self.state else { return };
        if self.log_view.branch_version != state.references_version {
            self.log_view.branch_trees = None;
            self.log_view.branch_version.clone_from(&state.references_version);
        }
        let trees = self.log_view.branch_trees.take().unwrap_or_else(|| {
            let mut trees: [Tree; 2] = Default::default();
            let filter = self.log_view.branch_filter.to_lowercase();
            let local: BTreeSet<_> = state.local_branches.iter().collect();
            for name in &state.branches {
                if !filter.is_empty() && !name.to_lowercase().contains(&filter) { continue; }
                let remote = !local.contains(name);
                trees[usize::from(remote)].insert(name, name, if remote { 'R' } else { 'L' });
            }
            trees
        });
        egui::ScrollArea::vertical()
            .id_salt("log-branches-tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if ui
                    .selectable_label(self.log_ref == "HEAD", tr("HEAD (Current Branch)"))
                    .clicked()
                {
                    self.log_ref = "HEAD".into();
                    self.log_view.filter_pending = true;
                }
                for (name, tree) in [("Local", &trees[0]), ("Remote", &trees[1])] {
                    egui::CollapsingHeader::new(tr(name))
                        .id_salt(("log-branches", name))
                        .default_open(true)
                        .show(ui, |ui| {
                            self.log_tree(ui, tree, name, true, None);
                        });
                }
            });
        self.log_view.branch_trees = Some(trees);
    }

    fn log_filters(&mut self, ui: &mut egui::Ui) {
        let previous = (
            self.log_filter.author.clone(),
            self.log_filter.after.clone(),
            self.log_filter.before.clone(),
            self.log_filter.file.clone(),
        );
        self.log_view.filter_popup_open = false;
        toolbar(ui, |ui| {
            let input = ui.add(
                egui::TextEdit::singleline(&mut self.log_filter.text)
                    .hint_text(tr("Text"))
                    .desired_width((ui.available_width() * 0.32).clamp(90.0, 200.0)),
            );
            self.log_view.text_changed |= input.changed();
            if (input.lost_focus() && self.log_view.text_changed)
                || (input.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
            {
                self.log_view.filter_pending = true;
            }
            if ui.available_width() < 320.0 {
                self.log_view.filter_popup_open |= ui
                    .menu_button("›", |ui| self.log_filter_menus(ui))
                    .inner
                    .is_some();
            } else {
                self.log_filter_menus(ui);
            }
            if action(
                ui,
                egui::include_image!("assets/jetbrains/log_refresh_dark.svg"),
                "Refresh",
            )
            .clicked()
            {
                self.log_view.filter_pending = true;
            }
            ui.menu_image_button(
                egui::Image::new(egui::include_image!("assets/jetbrains/log_show_dark.svg"))
                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                |ui| {
                    ui.checkbox(&mut self.log_view.show_hash, tr("Show Commit Hash"));
                    ui.checkbox(&mut self.log_view.show_details, tr("Show Details"));
                    if ui.button(tr("Clear Filters")).clicked() {
                        self.log_filter = git::HistoryFilter::default();
                        self.log_ref = "--all".into();
                        self.log_view.filter_pending = true;
                        ui.close();
                    }
                },
            )
            .response
            .on_hover_text(tr("Presentation Settings"));
        });
        self.log_view.filter_pending |= previous
            != (
                self.log_filter.author.clone(),
                self.log_filter.after.clone(),
                self.log_filter.before.clone(),
                self.log_filter.file.clone(),
            );
    }

    fn log_filter_menus(&mut self, ui: &mut egui::Ui) {
        self.log_view.filter_popup_open |= ui
            .menu_button(tr("Branch"), |ui| {
                if ui
                    .selectable_label(self.log_ref == "--all", tr("All branches"))
                    .clicked()
                {
                    self.log_ref = "--all".into();
                    self.log_view.filter_pending = true;
                    ui.close();
                }
                if ui
                    .selectable_label(self.log_ref == "HEAD", tr("HEAD (Current Branch)"))
                    .clicked()
                {
                    self.log_ref = "HEAD".into();
                    self.log_view.filter_pending = true;
                    ui.close();
                }
                if let Some(state) = &self.state {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for branch in &state.branches {
                                if ui
                                    .selectable_label(self.log_ref == *branch, branch)
                                    .clicked()
                                {
                                    self.log_ref = branch.clone();
                                    self.log_view.filter_pending = true;
                                    ui.close();
                                }
                            }
                        });
                }
            })
            .inner
            .is_some();
        self.log_view.filter_popup_open |= ui
            .menu_button(tr("User"), |ui| {
                ui.set_min_width(240.0);
                form_ui::field(ui, "Author", "", &mut self.log_filter.author);
            })
            .inner
            .is_some();
        self.log_view.filter_popup_open |= ui
            .menu_button(tr("Date"), |ui| {
                ui.set_min_width(240.0);
                form_ui::field(
                    ui,
                    "After · YYYY-MM-DD",
                    "YYYY-MM-DD",
                    &mut self.log_filter.after,
                );
                form_ui::field(
                    ui,
                    "Before · YYYY-MM-DD",
                    "YYYY-MM-DD",
                    &mut self.log_filter.before,
                );
            })
            .inner
            .is_some();
        self.log_view.filter_popup_open |= ui
            .menu_button(tr("Path"), |ui| {
                ui.set_min_width(300.0);
                form_ui::field(ui, "Path", "", &mut self.log_filter.file);
            })
            .inner
            .is_some();
    }

    fn log_commits(&mut self, ui: &mut egui::Ui) {
        self.log_filters(ui);
        let focus = ui.interact(
            ui.available_rect_before_wrap(),
            ui.id().with("commit-table-focus"),
            egui::Sense::focusable_noninteractive(),
        );
        let mut target = None;
        if ui.is_enabled() && focus.has_focus() && !egui::Popup::is_any_open(ui.ctx()) && !self.log.is_empty() {
            ui.memory_mut(|memory| memory.set_focus_lock_filter(focus.id, egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            }));
            target = ui.input_mut(|input| {
                use egui::Key::*;
                let key = [ArrowUp, ArrowDown, Home, End].into_iter()
                    .find(|key| input.consume_key(egui::Modifiers::NONE, *key))?;
                let current = self.log.iter().position(|commit| commit.hash == self.log_commit);
                let last = self.log.len() - 1;
                Some(match key {
                    Home => 0,
                    End => last,
                    ArrowUp => current.unwrap_or(0).saturating_sub(1),
                    _ => current.map_or(0, |index| (index + 1).min(last)),
                })
            });
        }
        let mut chosen = target.map(|index| self.log[index].hash.clone());
        ui.visuals_mut().selection.bg_fill = crate::appearance::selection_color(focus.has_focus());
        let mut table = commit_table(ui, self.log_view.show_hash);
        if let Some(index) = target {
            table = table.scroll_to_row(index, None).animate_scrolling(false);
        }
        // VcsLogGraphTable uses InvisibleResizableHeader; the graph belongs to
        // the commit cell, not a separate column padded to the widest graph.
        table.body(|body| {
            body.rows(
                26.0,
                self.log.len() + usize::from(self.log.len() >= 100),
                |mut row| {
                    let index = row.index();
                    if index == self.log.len() {
                        row.col(|ui| {
                            if ui
                                .add_enabled(
                                    !self.busy,
                                    egui::Button::new(tr("加载更多提交")).frame(false),
                                )
                                .clicked()
                            {
                                if let Some(root) = self.root() {
                                    self.submit(
                                        Job::History(
                                            root,
                                            self.log_ref.clone(),
                                            self.log.len(),
                                            self.log_filter.clone(),
                                        ),
                                        tr("正在读取更多日志…"),
                                    );
                                }
                            }
                        });
                        return;
                    }
                    let commit = self.log[index].clone();
                    row.set_selected(self.log_commit == commit.hash);
                    row.col(|ui| {
                        if let Some(graph) = self.graph.get(index) {
                            crate::graph::draw(ui, graph, graph.width);
                        }
                        let reference_width = if commit.refs.is_empty() {
                            0.0
                        } else {
                            (ui.available_width() * 0.35).min(160.0)
                        };
                        let message_width = (ui.available_width() - reference_width).max(0.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(message_width, 26.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(message_width);
                                ui.add(egui::Label::new(&commit.subject).truncate())
                                    .on_hover_text(&commit.subject);
                            },
                        );
                        if reference_width > 0.0 {
                            let color = if commit.refs.contains("HEAD") {
                                Color32::from_rgb(242, 194, 78)
                            } else if commit.refs.contains('/') {
                                Color32::from_rgb(179, 133, 210)
                            } else {
                                Color32::from_rgb(115, 189, 121)
                            };
                            ui.add(
                                egui::Image::new(egui::include_image!(
                                    "assets/jetbrains/log_tag_dark.svg"
                                ))
                                .fit_to_exact_size(egui::vec2(16.0, 16.0))
                                .tint(color),
                            );
                            ui.add(
                                egui::Label::new(RichText::new(&commit.refs).small().color(MUTED))
                                    .truncate(),
                            )
                            .on_hover_text(&commit.refs);
                        }
                    });
                    row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&commit.date).color(MUTED)).truncate(),
                        )
                        .on_hover_text(&commit.date);
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(&commit.author).truncate())
                            .on_hover_text(&commit.author);
                    });
                    if self.log_view.show_hash {
                        row.col(|ui| {
                            ui.label(
                                RichText::new(commit.hash.get(..8).unwrap_or(&commit.hash))
                                    .monospace()
                                    .color(MUTED),
                            )
                            .on_hover_text(&commit.hash);
                        });
                    }
                    let response = row.response();
                    if response.clicked() {
                        focus.request_focus();
                        chosen = Some(commit.hash.clone());
                    }
                    response.context_menu(|ui| self.commit_menu(ui, &commit.hash));
                },
            );
        });
        if let Some(commit) = chosen {
            self.select_log_commit(commit);
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn select_log_commit(&mut self, commit: String) {
        if self.log_commit == commit && (self.log_view.loading || self.log_view.details.is_some()) {
            return;
        }
        let Some(root) = self.root() else { return };
        if let Some(previous) = self.log_view.details.take() {
            // Keep a few small immutable commit descriptions, scoped to this project.
            if previous.files.len() <= 512 && previous.message.len()
                + previous.files.iter().map(|(path, _)| path.len()).sum::<usize>() <= 128 * 1024
            {
                if self.log_view.recent.len() >= 6 { self.log_view.recent.pop_front(); }
                self.log_view.recent.push_back((self.log_commit.clone(), previous));
            }
        }
        self.log_commit = commit.clone();
        self.log_view.tree = Tree::default();
        if let Some(index) = self.log_view.recent.iter().position(|(hash, _)| *hash == commit) {
            self.log_loader.cancel();
            let (_, details) = self.log_view.recent.remove(index).unwrap();
            self.show_details(details);
        } else {
            self.log_view.loading = true;
            self.log_loader.request(root, commit);
        }
    }

    fn show_details(&mut self, details: git::CommitDetails) {
        self.log_view.loading = false;
        for (path, status) in &details.files {
            self.log_view.tree.insert(path, path, *status);
        }
        self.log_view.details = Some(details);
    }

    pub(super) fn receive_log_commit(&mut self) {
        match self.log_loader.take() {
            Some(Ok(details)) => self.show_details(details),
            Some(Err(error)) => {
                self.log_view.loading = false;
                self.error = error;
            }
            None => {}
        }
    }

    fn log_changes(&mut self, ui: &mut egui::Ui) {
        let selected = self
            .selected
            .as_ref()
            .filter(|(_, _, commit)| commit.as_ref() == Some(&self.log_commit))
            .map(|selection| selection.0.clone());
        toolbar(ui, |ui| {
            ui.add_enabled_ui(selected.is_some(), |ui| {
                if action(
                    ui,
                    egui::include_image!("assets/jetbrains/log_diff_dark.svg"),
                    "Show Diff    Ctrl+D",
                )
                .clicked()
                {
                    self.focused_diff = true;
                }
                if action(
                    ui,
                    egui::include_image!("assets/jetbrains/log_history_dark.svg"),
                    "File History",
                )
                .clicked()
                {
                    if let Some(root) = self.root() {
                        self.submit(
                            Job::FileView(root, "File History".into(), selected.clone()),
                            tr("正在读取文件历史…"),
                        );
                    }
                }
            });
            ui.menu_image_button(
                egui::Image::new(egui::include_image!("assets/jetbrains/log_show_dark.svg"))
                    .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                |ui| {
                    ui.checkbox(&mut self.log_view.group_files, tr("Group by Directory"));
                    ui.checkbox(&mut self.log_view.show_details, tr("Show Details"));
                },
            )
            .response
            .on_hover_text(tr("View Options"));
            if self.log_view.group_files {
                if action(
                    ui,
                    egui::include_image!("assets/jetbrains/log_expandAll_dark.svg"),
                    "Expand All",
                )
                .clicked()
                {
                    self.log_view.expand_files = Some(true);
                }
                if action(
                    ui,
                    egui::include_image!("assets/jetbrains/log_collapseAll_dark.svg"),
                    "Collapse All",
                )
                .clicked()
                {
                    self.log_view.expand_files = Some(false);
                }
            }
        });
        if self.log_commit.is_empty() || self.log_view.loading {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(tr(if self.log_view.loading {
                        "正在读取提交文件…"
                    } else {
                        "Select a commit to view changes"
                    }))
                    .color(MUTED),
                );
            });
            return;
        }
        let tree = if self.log_view.group_files {
            std::mem::take(&mut self.log_view.tree)
        } else {
            Tree {
                directories: BTreeMap::new(),
                files: self
                    .log_view
                    .details
                    .as_mut()
                    .map(|details| std::mem::take(&mut details.files))
                    .unwrap_or_default(),
            }
        };
        let expanded = self.log_view.expand_files.take();
        egui::ScrollArea::vertical()
            .id_salt("log-changes-tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let repository = self
                    .state
                    .as_ref()
                    .and_then(|state| state.root.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut root = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    ui.make_persistent_id("log-files-root"),
                    true,
                );
                if let Some(expanded) = expanded {
                    root.set_open(expanded);
                }
                root.show_header(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add(
                        egui::Image::new(egui::include_image!("assets/jetbrains/folder_dark.svg"))
                            .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                    );
                    ui.add(egui::Label::new(&repository).truncate())
                        .on_hover_text(&repository);
                })
                .body(|ui| self.log_tree(ui, &tree, "log-files", false, expanded));
            });
        if self.log_view.group_files {
            self.log_view.tree = tree;
        } else if let Some(details) = &mut self.log_view.details {
            details.files = tree.files;
        }
    }

    fn log_tree(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        prefix: &str,
        branches: bool,
        expanded: Option<bool>,
    ) {
        for (name, children) in &tree.directories {
            let mut label = name.clone();
            let mut children = children;
            while children.files.is_empty() && children.directories.len() == 1 {
                let (part, next) = children.directories.iter().next().unwrap();
                label.push('/');
                label.push_str(part);
                children = next;
            }
            let id = ui.make_persistent_id((prefix, &label));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                true,
            );
            if let Some(expanded) = expanded {
                state.set_open(expanded);
            }
            state
                .show_header(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add(
                        egui::Image::new(egui::include_image!("assets/jetbrains/folder_dark.svg"))
                            .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                    );
                    ui.add(egui::Label::new(&label).truncate())
                        .on_hover_text(&label);
                })
                .body(|ui| {
                    self.log_tree(
                        ui,
                        children,
                        &format!("{prefix}/{label}"),
                        branches,
                        expanded,
                    )
                });
        }
        for (path, status) in &tree.files {
            let selected = if branches {
                self.log_ref == *path
            } else {
                self.selected.as_ref().is_some_and(|(file, _, commit)| {
                    file == path && commit.as_ref() == Some(&self.log_commit)
                })
            };
            let label = if !branches && !self.log_view.group_files {
                path.as_str()
            } else {
                path.rsplit('/').next().unwrap_or(path)
            };
            let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), 26.0));
            if !ui.is_rect_visible(rect) { continue; }
            let response = ui.interact(rect, ui.id().with((prefix, path)), egui::Sense::click());
            if selected || response.hovered() {
                ui.painter().rect_filled(
                    rect.shrink2(egui::vec2(2.0, 1.0)),
                    4.0,
                    if selected {
                        ui.visuals().selection.bg_fill
                    } else {
                        Color32::from_white_alpha(16)
                    },
                );
            }
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(18.0);
                    if branches {
                        ui.add(
                            egui::Image::new(egui::include_image!(
                                "assets/jetbrains/tool_vcs_dark.svg"
                            ))
                            .fit_to_exact_size(egui::vec2(16.0, 16.0)),
                        );
                    } else {
                        file_icon(ui, path);
                    }
                    let color = match status {
                        'A' => Color32::from_rgb(115, 189, 121),
                        'D' => MUTED,
                        'M' => Color32::from_rgb(104, 168, 242),
                        _ => Color32::from_rgb(223, 225, 229),
                    };
                    ui.add(egui::Label::new(RichText::new(label).color(color)).truncate());
                },
            );
            let response = response.on_hover_text(path);
            if response.clicked() {
                if branches {
                    self.log_ref = path.clone();
                    self.log_view.filter_pending = true;
                } else {
                    self.select(path.clone(), false, Some(self.log_commit.clone()));
                }
            }
            if !branches && double_clicked_item(&response, response.id) {
                self.focused_diff = true;
            }
            response.context_menu(|ui| {
                if branches {
                    self.branch_menu(ui, path, *status == 'L');
                } else if ui.button(tr("Show in Explorer")).clicked() {
                    if let Some(root) = self.root() {
                        self.submit(Job::Reveal(root, path.clone()), tr("正在打开资源管理器…"));
                    }
                    ui.close();
                }
            });
        }
    }

    fn log_details(&self, ui: &mut egui::Ui) {
        let Some(details) = &self.log_view.details else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("log-commit-details")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // CommitDetailsPanel.kt: 14 px side/external inset, 10 px internal spacing.
                egui::Frame::new().inner_margin(14).show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 10.0);
                    ui.add(egui::Label::new(RichText::new(&details.message).monospace()).selectable(true));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .link(self.log_commit.get(..8).unwrap_or(&self.log_commit))
                            .on_hover_text(tr("Copy Revision Number"))
                            .clicked()
                        {
                            ui.ctx().copy_text(self.log_commit.clone());
                        }
                        ui.label(&details.author);
                        if ui.link(format!("<{}>", details.email)).clicked() {
                            ui.ctx().copy_text(details.email.clone());
                        }
                    });
                    ui.label(RichText::new(&details.date).color(MUTED));
                    if let Some(commit) = self
                        .log
                        .iter()
                        .find(|commit| commit.hash == self.log_commit)
                    {
                        if !commit.refs.is_empty() {
                            for reference in commit.refs.split(", ") {
                                ui.label(reference);
                            }
                        }
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn clicking_commit_text_selects_the_row_and_only_inputs_use_text_cursor() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        let render = |events: Vec<egui::Event>| {
            let mut position = egui::Pos2::ZERO;
            let mut field = egui::Pos2::ZERO;
            let mut clicked = false;
            let output = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO, egui::vec2(1000.0, 320.0),
                )),
                events,
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    field = ui.text_edit_singleline(&mut String::new()).rect.center();
                    commit_table(ui, false).body(|body| {
                        body.rows(26.0, 1, |mut row| {
                            row.col(|ui| {
                                position = ui.label("Update README").rect.center();
                            });
                            row.col(|ui| { ui.label("2026-12-10"); });
                            row.col(|ui| { ui.label("Author"); });
                            clicked = row.response().clicked();
                        });
                    });
                });
            });
            (position, field, output.platform_output.cursor_icon, clicked)
        };
        let (label, input, _, _) = render(vec![]);
        let moved = egui::Event::PointerMoved;
        assert_eq!(render(vec![moved(input)]).2, egui::CursorIcon::Text);
        assert_eq!(render(vec![moved(label)]).2, egui::CursorIcon::Default);
        render(vec![pointer_button(label, true)]);
        assert!(render(vec![pointer_button(label, false)]).3);
    }

    #[test]
    fn headerless_commit_columns_resize_without_selecting_a_row() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        let render = |events: Vec<egui::Event>| {
            let mut columns = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 440.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            commit_table(ui, false).body(|body| {
                                body.rows(26.0, 4, |mut row| {
                                    row.set_selected(false);
                                    for text in ["Commit message", "2026-12-10", "Author"] {
                                        row.col(|ui| {
                                            if columns.len() < 3 {
                                                columns.push(ui.max_rect());
                                            }
                                            ui.label(text);
                                        });
                                    }
                                });
                            });
                        });
                },
            );
            columns
        };
        let initial = render(Vec::new());
        let from = egui::pos2(initial[0].right() + 4.0, initial[0].center().y);
        let to = from - egui::vec2(70.0, 0.0);
        render(vec![egui::Event::PointerMoved(from)]);
        render(vec![pointer_button(from, true)]);
        render(vec![egui::Event::PointerMoved(to)]);
        render(Vec::new());
        let resized = render(vec![pointer_button(to, false)]);
        assert!(
            resized[0].width() < initial[0].width() - 40.0,
            "Unselected commit column did not resize: {initial:?} -> {resized:?}"
        );
    }

    #[test]
    fn branch_and_details_dividers_resize_with_empty_contents() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        for pane in [Pane::Branches, Pane::Details] {
            let initial = frame(&ctx, Vec::new(), false, true);
            let rect = initial.iter().find(|part| part.0 == pane).unwrap().1;
            let (from, to) = if pane == Pane::Branches {
                let from = egui::pos2(rect.right(), rect.center().y);
                (from, from + egui::vec2(70.0, 0.0))
            } else {
                let from = egui::pos2(rect.center().x, rect.top());
                (from, from - egui::vec2(0.0, 60.0))
            };
            frame(&ctx, vec![egui::Event::PointerMoved(from)], false, true);
            frame(&ctx, vec![pointer_button(from, true)], false, true);
            frame(&ctx, vec![egui::Event::PointerMoved(to)], false, true);
            frame(&ctx, Vec::new(), false, true);
            let after = frame(&ctx, vec![pointer_button(to, false)], false, true);
            let resized = after.iter().find(|part| part.0 == pane).unwrap().1;
            assert!(
                if pane == Pane::Branches {
                    resized.width() > rect.width() + 40.0
                } else {
                    resized.height() > rect.height() + 40.0
                },
                "Empty {pane:?} did not resize: {rect:?} -> {resized:?}"
            );
        }
    }

    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        selected: bool,
        details: bool,
    ) -> Vec<(Pane, egui::Rect)> {
        let mut regions = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 440.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        regions = layout(ui, details, |pane, ui| {
                            if pane == Pane::Details && selected {
                                ui.label("Commit message");
                            }
                            if pane == Pane::Changes {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    if selected {
                                        let _ = ui.selectable_label(false, "src/changed.rs");
                                    }
                                });
                            }
                        });
                    });
            },
        );
        regions
    }

    #[test]
    fn transient_small_frame_preserves_the_log_splitters() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        let before = frame(&ctx, Vec::new(), true, true);
        assert_eq!(before.len(), 4);
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(160.0, 224.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let regions = layout(ui, true, |_, _| panic!("No room for log panes"));
                    assert!(regions.is_empty());
                });
            },
        );
        let restored = frame(&ctx, Vec::new(), true, true);
        assert_eq!(before, restored);
    }

    #[test]
    fn log_pane_width_does_not_depend_on_commit_selection() {
        for details in [false, true] {
            let ctx = egui::Context::default();
            crate::appearance::install(&ctx);
            let initial = frame(&ctx, Vec::new(), false, details);
            let empty = frame(&ctx, Vec::new(), false, details);
            let selected = frame(&ctx, Vec::new(), true, details);
            for (pane, rect) in initial {
                let empty_rect = empty.iter().find(|item| item.0 == pane).unwrap().1;
                let selected_rect = selected.iter().find(|item| item.0 == pane).unwrap().1;
                assert_eq!(
                    rect, empty_rect,
                    "{pane:?} shrank without a selected commit"
                );
                assert_eq!(
                    empty_rect, selected_rect,
                    "{pane:?} moved after selecting a commit"
                );
            }
        }
    }

    #[test]
    fn dividers_drag_without_a_commit_and_keep_width_after_selection() {
        for details in [false, true] {
            let ctx = egui::Context::default();
            crate::appearance::install(&ctx);
            let before = frame(&ctx, Vec::new(), false, details);
            let initial = before
                .iter()
                .find(|part| part.0 == Pane::Changes)
                .unwrap()
                .1;
            let from = egui::pos2(initial.left(), initial.center().y);
            let to = from - egui::vec2(80.0, 0.0);
            frame(&ctx, vec![egui::Event::PointerMoved(from)], false, details);
            frame(
                &ctx,
                vec![egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                false,
                details,
            );
            frame(&ctx, vec![egui::Event::PointerMoved(to)], false, details);
            frame(&ctx, Vec::new(), false, details);
            let after = frame(
                &ctx,
                vec![egui::Event::PointerButton {
                    pos: to,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                false,
                details,
            );
            let resized = after.iter().find(|part| part.0 == Pane::Changes).unwrap().1;
            assert!(
                resized.width() > initial.width() + 60.0,
                "Empty changes pane did not resize: {initial:?} -> {resized:?}"
            );
            let selected = frame(&ctx, Vec::new(), true, details);
            assert_eq!(
                resized,
                selected
                    .iter()
                    .find(|part| part.0 == Pane::Changes)
                    .unwrap()
                    .1
            );
        }
    }
}
