use super::*;

impl Workbench {
    pub(super) fn file_history_windows(&mut self, ctx: &egui::Context) {
        let mut selected = None;
        if let Some((file, revisions)) = &self.file_history {
            let mut open = true;
            egui::Window::new(tf("History — {file}", &[("file", format!("{}", file))]))
                .id(egui::Id::new("file-history"))
                .open(&mut open)
                .default_size([820.0, 400.0])
                .show(ctx, |ui| {
                    ui.label(tr(
                        "最近 100 次修改，包含重命名前的历史。选择一行在中央 Diff 中查看该次改动。",
                    ));
                    egui::ScrollArea::both().show_rows(ui, 24.0, revisions.len(), |ui, range| {
                        for index in range {
                            let revision = &revisions[index];
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        self.selected
                                            .as_ref()
                                            .is_some_and(|s| s.2.as_ref() == Some(&revision.hash)),
                                        &revision.hash[..8],
                                    )
                                    .clicked()
                                {
                                    selected = Some((revision.path.clone(), revision.hash.clone()));
                                }
                                ui.label(&revision.date);
                                ui.label(&revision.author);
                                ui.label(&revision.subject).on_hover_text(&revision.path);
                            });
                        }
                    });
                });
            if !open {
                self.file_history = None;
            }
        }
        if let Some((file, annotations)) = &self.annotation {
            let mut open = true;
            egui::Window::new(tf("Annotate — {file}", &[("file", format!("{}", file))]))
                .id(egui::Id::new("annotate"))
                .open(&mut open)
                .default_size([1050.0, 550.0])
                .show(ctx, |ui| {
                    egui::ScrollArea::both().show_rows(ui, 22.0, annotations.len(), |ui, range| {
                        for index in range {
                            let line = &annotations[index];
                            ui.horizontal(|ui| {
                                let committed = line.hash.bytes().any(|b| b != b'0');
                                if ui
                                    .add_enabled(
                                        committed,
                                        egui::Button::new(&line.hash[..8]).frame(false),
                                    )
                                    .on_hover_text(format!(
                                        "{}\n{}:{}",
                                        line.subject, line.path, line.original_line
                                    ))
                                    .clicked()
                                {
                                    selected = Some((line.path.clone(), line.hash.clone()));
                                }
                                ui.add_sized(
                                    [120.0, 20.0],
                                    egui::Label::new(&line.author).truncate(),
                                );
                                let code = RichText::new(format!("{:>5}  {}", line.line, line.text)).monospace();
                                ui.add(egui::Label::new(code).selectable(true));
                            });
                        }
                    });
                });
            if !open {
                self.annotation = None;
            }
        }
        if let Some((file, hash)) = selected {
            self.select(file, false, Some(hash));
        }
    }

    pub(super) fn conflict_panel(&mut self, ui: &mut egui::Ui) {
        let Some(conflict) = &self.conflict else {
            return;
        };
        if !self.conflict_choices.is_empty() {
            use git::conflict::{Choice, Part};
            ui.label(tr("逐块选择合并内容，完成后统一应用。Rebase 时 Yours 是目标分支，Theirs 是正在重放的提交。"));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.conflict_chunk > 0, egui::Button::new(tr("↑ Previous")))
                    .clicked()
                {
                    self.conflict_chunk -= 1;
                }
                if ui
                    .add_enabled(
                        self.conflict_chunk + 1 < self.conflict_choices.len(),
                        egui::Button::new(tr("↓ Next")),
                    )
                    .clicked()
                {
                    self.conflict_chunk += 1;
                }
                ui.label(tf(
                    "冲突 {0} / {1} · 已选择 {2}",
                    &[
                        ("0", format!("{}", self.conflict_chunk + 1)),
                        ("1", format!("{}", self.conflict_choices.len())),
                        (
                            "2",
                            format!(
                                "{}",
                                self.conflict_choices
                                    .iter()
                                    .filter(|choice| choice.is_some())
                                    .count()
                            ),
                        ),
                    ],
                ));
            });
            let blocks: Vec<_> = conflict
                .parts
                .iter()
                .filter_map(|part| {
                    if let Part::Conflict {
                        yours,
                        base,
                        theirs,
                    } = part
                    {
                        Some((yours, base, theirs))
                    } else {
                        None
                    }
                })
                .collect();
            let (yours, base, theirs) = blocks[self.conflict_chunk];
            let choice = &mut self.conflict_choices[self.conflict_chunk];
            ui.horizontal(|ui| {
                ui.selectable_value(choice, Some(Choice::Yours), tr("Accept Yours"));
                ui.selectable_value(choice, Some(Choice::Both), tr("Accept Both · 本地在前"));
                ui.selectable_value(choice, Some(Choice::Theirs), tr("Accept Theirs"));
                if ui.button(tr("Reset Choice")).clicked() {
                    *choice = None;
                }
            });
            if let Some(base) = base {
                ui.collapsing(tr("Base · 共同祖先"), |ui| {
                    egui::ScrollArea::both()
                        .id_salt("conflict-base-block")
                        .max_height(120.0)
                        .show(ui, |ui| {
                            ui.monospace(base);
                        });
                });
            }
            let result = match choice {
                Some(Choice::Yours) => yours.clone(),
                Some(Choice::Theirs) => theirs.clone(),
                Some(Choice::Both) => format!("{yours}{theirs}"),
                None => tr("尚未选择此块的合并结果").into(),
            };
            ui.columns(3, |columns| {
                for (index, (label, text)) in
                    [("Yours", yours), ("Result", &result), ("Theirs", theirs)]
                        .iter()
                        .enumerate()
                {
                    columns[index].strong(tr(label));
                    egui::ScrollArea::both()
                        .id_salt(("conflict-block", index, self.conflict_chunk))
                        .max_height(220.0)
                        .show(&mut columns[index], |ui| {
                            ui.monospace(*text);
                        });
                }
            });
            let choices: Option<Vec<_>> = self.conflict_choices.iter().copied().collect();
            if let Some(choices) = choices {
                if let Ok(result) = git::conflict::render(&conflict.parts, &choices) {
                    ui.separator();
                    ui.collapsing(tr("Preview Result · 完整合并结果"), |ui| {
                        let lines: Vec<_> = result.lines().collect();
                        egui::ScrollArea::both()
                            .id_salt("conflict-result")
                            .max_height(240.0)
                            .show_rows(ui, 20.0, lines.len(), |ui, range| {
                                for index in range {
                                    ui.monospace(format!("{:>5}  {}", index + 1, lines[index]));
                                }
                            });
                    });
                    if ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(tr("Apply and Mark Resolved…")),
                        )
                        .clicked()
                    {
                        self.confirmation = Some((
                            tf(
                                "将预览的合并结果写入 {0} 并暂存为已解决？",
                                &[("0", format!("{}", conflict.file))],
                            ),
                            Action::Advanced(Advanced::ResolveChunks {
                                file: conflict.file.clone(),
                                choices,
                            }),
                        ));
                    }
                }
            }
            return;
        }
        ui.label(tr("对照 Yours / Base / Theirs。接受整个版本后标记为已解决；需要组合修改时，可在外部编辑器修改后暂存。Rebase 时 Yours 是目标分支，Theirs 是正在重放的提交。"));
        let mut accepted = None;
        ui.columns(3, |columns| {
            for (index, (label, content)) in [
                ("Yours", &conflict.ours),
                ("Base", &conflict.base),
                ("Theirs", &conflict.theirs),
            ]
            .iter()
            .enumerate()
            {
                let column = &mut columns[index];
                column.horizontal(|ui| {
                    ui.strong(tr(label));
                    if index != 1
                        && ui
                            .add_enabled(
                                !self.busy,
                                egui::Button::new(if content.is_some() {
                                    tr("Accept…")
                                } else {
                                    tr("Accept Deletion…")
                                }),
                            )
                            .clicked()
                    {
                        accepted = Some(if index == 0 { "ours" } else { "theirs" });
                    }
                });
                match content {
                    Some(text) => {
                        egui::ScrollArea::both()
                            .id_salt(("conflict-version", index))
                            .show_rows(column, 22.0, text.lines().count(), |ui, range| {
                                for (line, text) in
                                    text.lines().enumerate().skip(range.start).take(range.len())
                                {
                                    ui.monospace(format!("{:>5}  {text}", line + 1));
                                }
                            });
                    }
                    None => {
                        column.label(tr("该版本不存在此文件"));
                    }
                }
            }
        });
        if let Some(side) = accepted {
            self.confirmation = Some((
                tf(
                    "用 {side} 的整个版本解决 {0}？该版本不存在文件时，将接受删除。",
                    &[
                        ("side", format!("{}", side)),
                        ("0", format!("{}", conflict.file)),
                    ],
                ),
                Action::Advanced(Advanced::Resolve {
                    file: conflict.file.clone(),
                    side: side.into(),
                }),
            ));
        }
    }
}
