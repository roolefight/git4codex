use super::*;

// ManyIslandsDark.theme.json, Tree.rowHeight.
const HEIGHT: f32 = 24.0;
const GROUPS: [(usize, &str); 4] = [
    (3, "Merge Conflicts"),
    (0, "Staged"),
    (1, "Unstaged"),
    (2, "Unversioned Files"),
];

struct Row {
    group: usize,
    depth: usize,
    kind: Kind,
}

enum Kind {
    Header(&'static str, usize),
    Directory(String),
    File(usize, char),
}

#[derive(Default)]
pub(super) struct ChangesView {
    // The row index is independent of scroll position. Shift selection uses
    // the whole expanded order, even when the anchor has scrolled off screen.
    rows: Vec<Row>,
    collapsed: [BTreeSet<String>; 4],
    filter: String,
    cursor: Option<usize>,
    pub(super) reveal_selection: bool,
}

impl ChangesView {
    pub(super) fn invalidate(&mut self, project_changed: bool) {
        self.rows.clear();
        self.cursor = None;
        self.reveal_selection = false;
        if project_changed {
            self.collapsed = Default::default();
        }
    }

    fn rebuild(&mut self, trees: &[Tree; 4], picked: &mut [FileSelection; 4]) {
        self.rows.clear();
        let filter = self.filter.to_lowercase();
        for (group, label) in GROUPS {
            let visible = &mut picked[group].visible;
            visible.clear();
            let start = self.rows.len();
            self.rows.push(Row {
                group,
                depth: 0,
                kind: Kind::Header(label, 0),
            });
            let count = self.append(&trees[group], group, "", 1, &filter, visible);
            if group == 3 && count == 0 {
                self.rows.truncate(start);
            } else {
                self.rows[start].kind = Kind::Header(label, count);
            }
        }
    }

    fn append(
        &mut self,
        tree: &Tree,
        group: usize,
        prefix: &str,
        depth: usize,
        filter: &str,
        visible: &mut Vec<String>,
    ) -> usize {
        let start = self.rows.len();
        let first_file = visible.len();
        let mut count = 0;
        for (name, children) in &tree.directories {
            let path = format!("{prefix}{name}/");
            let folder = self.rows.len();
            self.rows.push(Row {
                group,
                depth,
                kind: Kind::Directory(path.clone()),
            });
            let matches = self.append(children, group, &path, depth + 1, filter, visible);
            if matches == 0 {
                self.rows.truncate(folder);
            }
            count += matches;
        }
        for (path, status) in &tree.files {
            if !filter.is_empty() && !path.to_lowercase().contains(filter) {
                continue;
            }
            self.rows.push(Row {
                group,
                depth,
                kind: Kind::File(visible.len(), *status),
            });
            visible.push(path.clone());
            count += 1;
        }
        if self.collapsed[group].contains(prefix) {
            self.rows.truncate(start);
            visible.truncate(first_file);
        }
        count
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        trees: &[Tree; 4],
        picked: &mut [FileSelection; 4],
        filter: &str,
        selected: Option<(&str, bool)>,
        actions_enabled: bool,
    ) -> Option<(bool, TreeAction)> {
        let filtered = self.filter != filter;
        let rebuild = self.rows.is_empty() || filtered;
        if rebuild {
            self.filter = filter.to_owned();
            self.rebuild(trees, picked);
        }
        // Reveal once on a selection change, never on subsequent repaints.
        let reveal = std::mem::take(&mut self.reveal_selection);
        if rebuild || reveal {
            self.cursor = selected.and_then(|(path, staged)| {
                let matches = |row: &Row| {
                    matches!(row.kind, Kind::File(index, _) if staged == (row.group == 0)
                    && picked[row.group].visible[index] == path)
                };
                self.cursor
                    .filter(|&index| self.rows.get(index).is_some_and(matches))
                    .or_else(|| self.rows.iter().position(matches))
            });
        }
        let viewport = ui.available_rect_before_wrap();
        ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let focus = ui.interact(
            viewport,
            ui.id().with("changes-focus"),
            egui::Sense::focusable_noninteractive(),
        );
        let mut activate = None;
        if ui.is_enabled() && focus.has_focus() && !egui::Popup::is_any_open(ui.ctx()) {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    focus.id,
                    egui::EventFilter {
                        vertical_arrows: true,
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                )
            });
            activate = self.keyboard(ui);
        }
        let scroll_to =
            activate
                .map(|(index, _)| index)
                .or(if reveal { self.cursor } else { None });
        let mut request = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.visuals_mut().selection.bg_fill = crate::appearance::selection_color(focus.has_focus());
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("changes")
            .min_scrolled_height(0.0)
            .max_height(ui.available_height().max(1.0))
            .auto_shrink([false, false]);
        if filtered {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, HEIGHT, self.rows.len(), |ui, range| {
            if let Some(target) = scroll_to {
                let offset = (target as f32 - range.start as f32) * HEIGHT;
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min + egui::vec2(0.0, offset),
                    egui::vec2(ui.available_width(), HEIGHT),
                );
                ui.scroll_to_rect_animation(rect, None, egui::style::ScrollAnimation::none());
            }
            for index in range {
                let row = &self.rows[index];
                let group = row.group;
                let staged = group == 0;
                let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), HEIGHT));
                let mut action = None;
                let response = match &row.kind {
                    Kind::File(..) => file_row(
                        ui,
                        rect,
                        row,
                        selected,
                        actions_enabled,
                        &picked[group],
                        &mut action,
                    ),
                    _ => {
                        let path = match &row.kind {
                            Kind::Directory(path) => path.as_str(),
                            _ => "",
                        };
                        let has_action = group != 3 && !matches!(row.kind, Kind::Header(_, 0));
                        let mut hit = rect;
                        if has_action {
                            hit.max.x -= HEIGHT;
                        }
                        let response = folder_row(
                            ui,
                            hit,
                            row,
                            path,
                            !self.collapsed[group].contains(path),
                            self.cursor == Some(index) && focus.has_focus(),
                        );
                        let stage = || {
                            let filter = self.filter.to_lowercase();
                            let files = trees[group]
                                .paths()
                                .into_iter()
                                .filter(|file| {
                                    file.starts_with(path)
                                        && (filter.is_empty()
                                            || file.to_lowercase().contains(&filter))
                                })
                                .collect();
                            TreeAction::Stage(files)
                        };
                        if has_action
                            && stage_button(ui, rect, response.id, ' ', staged, actions_enabled)
                        {
                            action = Some(stage());
                        }
                        if !path.is_empty() {
                            response.context_menu(|ui| {
                                if !actions_enabled {
                                    ui.disable();
                                }
                                if ui
                                    .button(tr(if staged {
                                        "Unstage Directory"
                                    } else {
                                        "Stage Directory"
                                    }))
                                    .clicked()
                                {
                                    action = Some(stage());
                                    ui.close();
                                }
                                if ui.button(tr("在文件资源管理器中显示")).clicked() {
                                    action =
                                        Some(TreeAction::Reveal(path.trim_end_matches('/').into()));
                                    ui.close();
                                }
                            });
                        }
                        response
                    }
                };
                if let Some(action) = action {
                    request = Some((staged, action));
                } else if response.clicked() {
                    focus.request_focus();
                    let open = double_clicked_item(&response, response.id);
                    let input = if matches!(row.kind, Kind::File(..)) {
                        if open { Input::Open } else { Input::Click }
                    } else {
                        // A single click on the disclosure arrow, or a double
                        // click on the label, expands a folder.
                        let arrow = response.interact_pointer_pos().is_some_and(|pos| {
                            pos.x < response.rect.left() + indent(response.rect, row.depth) + 20.0
                        });
                        if arrow || open {
                            Input::Click
                        } else {
                            Input::Navigate
                        }
                    };
                    activate = Some((index, input));
                }
            }
        });
        if let Some((index, input)) = activate {
            self.cursor = Some(index);
            let row = &self.rows[index];
            let group = row.group;
            if let Kind::File(file, _) = row.kind {
                let path = picked[group].visible[file].clone();
                let modifiers = ui.input(|i| i.modifiers);
                if !modifiers.ctrl && !modifiers.shift {
                    for selection in picked.iter_mut() {
                        selection.paths.clear();
                        selection.anchor = None;
                    }
                }
                picked[group].click(&path, modifiers.ctrl, modifiers.shift);
                if picked[group].paths.contains(&path) {
                    let action = if matches!(input, Input::Open) {
                        TreeAction::Focus(path)
                    } else {
                        TreeAction::Select(path)
                    };
                    request = Some((group == 0, action));
                } else if let Some(remaining) = picked[group].paths.first() {
                    request = Some((group == 0, TreeAction::Select(remaining.clone())));
                }
            } else if !matches!(input, Input::Navigate) {
                let path = match &row.kind {
                    Kind::Directory(path) => path.clone(),
                    _ => String::new(),
                };
                let collapsed = &mut self.collapsed[group];
                if !collapsed.remove(&path) {
                    collapsed.insert(path);
                }
                self.rebuild(trees, picked);
            }
            ui.ctx().request_repaint();
        }
        request
    }

    fn keyboard(&self, ui: &egui::Ui) -> Option<(usize, Input)> {
        let last = self.rows.len().checked_sub(1)?;
        let index = self.cursor.unwrap_or(0).min(last);
        let key = ui.input_mut(|input| {
            let modifiers = input.modifiers;
            if modifiers.ctrl || modifiers.alt || modifiers.mac_cmd {
                return None;
            }
            use egui::Key::*;
            [ArrowDown, ArrowUp, ArrowRight, ArrowLeft, Home, End, Enter]
                .into_iter()
                .find(|key| input.consume_key(modifiers, *key))
        })?;
        use egui::Key::*;
        let row = &self.rows[index];
        let folder = match &row.kind {
            Kind::Header(..) => Some(""),
            Kind::Directory(path) => Some(path.as_str()),
            _ => None,
        };
        let target = match key {
            Enter => return Some((index, Input::Open)),
            Home => 0,
            End => last,
            ArrowDown => self.cursor.map_or(0, |_| (index + 1).min(last)),
            ArrowUp => index.saturating_sub(1),
            ArrowLeft | ArrowRight
                if folder.is_some_and(|path| {
                    self.collapsed[row.group].contains(path) == (key == ArrowRight)
                }) =>
            {
                return Some((index, Input::Click));
            }
            ArrowLeft => self.rows[..index]
                .iter()
                .rposition(|parent| parent.depth < row.depth)?,
            ArrowRight
                if self
                    .rows
                    .get(index + 1)
                    .is_some_and(|r| r.depth > row.depth) =>
            {
                index + 1
            }
            _ => return None,
        };
        Some((target, Input::Navigate))
    }
}

#[derive(Clone, Copy)]
enum Input {
    Click,
    Open,
    Navigate,
}

fn row_background(ui: &egui::Ui, rect: egui::Rect, selected: bool, hovered: bool) {
    if selected || hovered {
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
}

fn indent(rect: egui::Rect, depth: usize) -> f32 {
    (depth as f32 * 16.0).min((rect.width() - 96.0).max(0.0))
}

fn row_content(ui: &mut egui::Ui, mut rect: egui::Rect, depth: usize) -> egui::Ui {
    rect.min.x += indent(rect, depth);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing.x = 4.0;
    child
}

fn folder_row(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    row: &Row,
    path: &str,
    expanded: bool,
    focused: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("change-folder", row.group, path)),
        egui::Sense::click(),
    );
    row_background(ui, rect, focused, response.hovered());
    let mut content = row_content(ui, rect, row.depth);
    let angle = if expanded {
        0.0
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    content.add(
        egui::Image::new(egui::include_image!(
            "assets/jetbrains/log_chevronDown_dark.svg"
        ))
        .rotate(angle, egui::vec2(0.5, 0.5))
        .fit_to_exact_size(egui::vec2(16.0, 16.0)),
    );
    if let Kind::Header(label, count) = row.kind {
        content.strong(tr(label));
        content.label(RichText::new(count.to_string()).color(MUTED));
    } else {
        content.add(
            egui::Image::new(egui::include_image!("assets/jetbrains/folder_dark.svg"))
                .fit_to_exact_size(egui::vec2(16.0, 16.0)),
        );
        let name = path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(path);
        content.add(egui::Label::new(name).truncate());
    }
    response
}

fn file_row(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    row: &Row,
    selected: Option<(&str, bool)>,
    actions_enabled: bool,
    picked: &FileSelection,
    request: &mut Option<TreeAction>,
) -> egui::Response {
    let Kind::File(file, status) = row.kind else {
        unreachable!()
    };
    let group = row.group;
    let staged = group == 0;
    let path = picked.visible[file].as_str();
    let active = picked.paths.contains(path)
        || (picked.anchor.is_none() && selected == Some((path, staged)));
    let id = ui.id().with(("change-file", group, path));
    let hit = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - HEIGHT, rect.bottom()));
    let response = ui.interact(hit, id, egui::Sense::click());
    row_background(ui, rect, active, ui.rect_contains_pointer(rect));
    let mut content = row_content(ui, hit, row.depth);
    content.add_space(20.0);
    file_icon(&mut content, path);
    let name = path.rsplit('/').next().unwrap_or(path);
    let color = match status {
        '?' => Color32::from_rgb(232, 143, 137),
        'A' => Color32::from_rgb(115, 189, 121),
        'D' => Color32::from_rgb(111, 115, 122),
        'U' => Color32::from_rgb(222, 106, 102),
        _ => Color32::from_rgb(112, 174, 255),
    };
    content.add(egui::Label::new(RichText::new(name).color(color)).truncate());
    let response = response.on_hover_text(path);
    response.context_menu(|ui| {
        if ui.button(tr("Show Diff    Ctrl+D")).clicked() {
            *request = Some(TreeAction::Focus(path.to_owned()));
            ui.close();
        }
        if !actions_enabled {
            ui.disable();
        }
        if ui
            .button(if status == 'U' {
                tr("Mark Resolved…")
            } else if staged {
                tr("Unstage · 取消暂存")
            } else {
                tr("Stage · 暂存")
            })
            .clicked()
        {
            *request = Some(TreeAction::Stage(if picked.paths.contains(path) {
                picked.paths.iter().cloned().collect()
            } else {
                vec![path.to_owned()]
            }));
            ui.close();
        }
        if ui.button(tr("在文件资源管理器中显示")).clicked() {
            *request = Some(TreeAction::Reveal(path.to_owned()));
            ui.close();
        }
        if status == '?' && ui.button(tr("Add without Content")).clicked() {
            *request = Some(TreeAction::Advanced(Advanced::IntentToAdd(path.to_owned())));
            ui.close();
        }
        if ui.button(tr("Stash Selected Files…")).clicked() {
            *request = Some(TreeAction::Advanced(Advanced::StashFiles(
                if picked.paths.contains(path) {
                    picked.paths.iter().cloned().collect()
                } else {
                    vec![path.to_owned()]
                },
            )));
            ui.close();
        }
        if ui.button(tr("Show History")).clicked() {
            *request = Some(TreeAction::Inspect(path.to_owned(), "File History".into()));
            ui.close();
        }
        if ui.button(tr("Annotate / Blame")).clicked() {
            *request = Some(TreeAction::Inspect(path.to_owned(), "Annotate".into()));
            ui.close();
        }
        if ui.button(tr("Rollback…")).clicked() {
            *request = Some(TreeAction::Restore(path.to_owned()));
            ui.close();
        }
        if status == 'U' {
            if ui.button(tr("Resolve: Accept Ours…")).clicked() {
                *request = Some(TreeAction::Resolve(path.to_owned(), "ours".into()));
                ui.close();
            }
            if ui.button(tr("Resolve: Accept Theirs…")).clicked() {
                *request = Some(TreeAction::Resolve(path.to_owned(), "theirs".into()));
                ui.close();
            }
        }
    });
    if stage_button(ui, rect, id, status, staged, actions_enabled) {
        *request = Some(if status == 'U' {
            TreeAction::Inspect(path.into(), "Resolve Conflicts".into())
        } else {
            TreeAction::Stage(vec![path.into()])
        });
    }
    response
}

// GitStageTree attaches an operation to the hovered node, independent of the
// current selection. Reserve its hit area so a click cannot also open the row.
fn stage_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    status: char,
    staged: bool,
    actions_enabled: bool,
) -> bool {
    let button = egui::Rect::from_min_max(egui::pos2(rect.right() - HEIGHT, rect.top()), rect.max);
    let action = ui.interact(
        button,
        id.with("stage"),
        if actions_enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if ui.rect_contains_pointer(rect) {
        if action.hovered() && actions_enabled {
            ui.painter()
                .rect_filled(button.shrink(2.0), 4.0, Color32::from_white_alpha(26));
        }
        let icon = if status == 'U' {
            "↔"
        } else if staged {
            "−"
        } else {
            "+"
        };
        ui.painter().text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            FontId::proportional(16.0),
            if actions_enabled {
                ui.visuals().text_color()
            } else {
                MUTED
            },
        );
    }
    action
        .on_hover_text(tr(if status == 'U' {
            "解决冲突"
        } else if staged {
            "取消暂存"
        } else {
            "暂存"
        }))
        .clicked()
        && actions_enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_selects_name_and_keyboard_moves_across_a_virtual_tree() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut trees = [
            Tree::default(),
            Tree::default(),
            Tree::default(),
            Tree::default(),
        ];
        for index in 0..3000 {
            let path = format!("src/component-{index:04}.ts");
            trees[1].insert(&path, &path, 'M');
        }
        let mut view = ChangesView::default();
        let mut picked = Default::default();
        let mut render = |events: Vec<egui::Event>| {
            let mut action = None;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(350.0, 210.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            action = view.show(ui, &trees, &mut picked, "", None, true);
                        });
                },
            );
            (
                output.platform_output.cursor_icon,
                action,
                output.shapes.len(),
            )
        };
        let position = egui::pos2(116.0, 3.5 * HEIGHT);
        let event = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![]);
        let (cursor, _, shapes) = render(vec![egui::Event::PointerMoved(position)]);
        assert_eq!(cursor, egui::CursorIcon::Default);
        assert!(shapes < 300, "Off-screen files must not be painted");
        render(vec![event(position, true)]);
        assert!(
            matches!(render(vec![event(position, false)]).1, Some((false, TreeAction::Select(file))) if file == "src/component-0000.ts")
        );
        let next = position + egui::vec2(0.0, HEIGHT);
        render(vec![egui::Event::PointerMoved(next), event(next, true)]);
        assert!(
            matches!(render(vec![event(next, false)]).1, Some((false, TreeAction::Select(file))) if file == "src/component-0001.ts")
        );
        render(vec![]);
        assert!(
            matches!(render(vec![key(egui::Key::ArrowDown)]).1, Some((false, TreeAction::Select(file))) if file == "src/component-0002.ts")
        );
        render(vec![key(egui::Key::End)]);
        assert!(
            matches!(render(vec![key(egui::Key::ArrowUp)]).1, Some((false, TreeAction::Select(file))) if file == "src/component-2999.ts")
        );
    }

    #[test]
    fn selected_file_is_fully_revealed_once_in_a_short_panel() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut trees: [Tree; 4] = Default::default();
        trees[1].insert("src/a.rs", "src/a.rs", 'M');
        let mut view = ChangesView {
            reveal_selection: true,
            ..Default::default()
        };
        let mut picked = Default::default();
        let mut render = || {
            let mut scroll_id = egui::Id::NULL;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(340.0, 3.5 * HEIGHT),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            scroll_id = ui.make_persistent_id(egui::Id::new("changes"));
                            view.show(ui, &trees, &mut picked, "", Some(("src/a.rs", false)), true);
                        });
                },
            );
            (
                scroll_id,
                egui::scroll_area::State::load(&ctx, scroll_id).unwrap(),
            )
        };
        render();
        let (id, mut state) = render();
        assert!(state.offset.y >= HEIGHT * 0.5);
        state.offset.y = 0.0;
        state.store(&ctx, id);
        assert_eq!(render().1.offset.y, 0.0);
    }

    #[test]
    fn folder_label_arrow_and_filtered_stage_button_have_separate_targets() {
        let ctx = egui::Context::default();
        crate::appearance::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut trees: [Tree; 4] = Default::default();
        for path in ["a/first.rs", "a/second.txt", "another.rs"] {
            trees[1].insert(path, path, 'M');
        }
        let mut picked = Default::default();
        let mut view = ChangesView::default();
        let mut render = |events| {
            let mut action = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(350.0, 250.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            action = view.show(ui, &trees, &mut picked, ".rs", None, true);
                        });
                },
            );
            (action, view.collapsed[1].contains("a/"))
        };
        render(vec![]);
        let mut click = |x| {
            let pos = egui::pos2(x, HEIGHT * 2.5);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            render(vec![egui::Event::PointerMoved(pos), button(true)]);
            render(vec![button(false)])
        };
        assert!(matches!(click(62.0), (None, false)));
        assert!(matches!(click(62.0), (None, true)));
        assert!(matches!(click(24.0), (None, false)));
        assert!(
            matches!(click(338.0), (Some((false, TreeAction::Stage(paths))), false) if paths == ["a/first.rs"])
        );
    }

    #[test]
    fn filtering_and_folding_keep_shift_ranges_and_staging_sides_independent() {
        let mut trees: [Tree; 4] = Default::default();
        for file in ["a/one.rs", "b/two.rs", "b/three.md", "four.rs"] {
            trees[1].insert(file, file, 'M');
        }
        trees[0].insert("a/one.rs", "a/one.rs", 'A');
        let mut picked = Default::default();
        let mut view = ChangesView::default();
        view.collapsed[1].insert("a/".into());
        view.filter = ".RS".into();
        view.rebuild(&trees, &mut picked);
        assert_eq!(picked[0].visible, ["a/one.rs"]);
        assert_eq!(picked[1].visible, ["b/two.rs", "four.rs"]);
        picked[1].click("b/two.rs", false, false);
        picked[1].click("four.rs", false, true);
        assert_eq!(picked[1].paths.len(), 2);
        assert!(!picked[1].paths.contains("b/three.md"));
    }
}
