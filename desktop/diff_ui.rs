use super::*;

impl Workbench {
    pub(super) fn diff_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(8.0))
            .show(ctx, |ui| self.diff_content(ui, ctx));
    }
    pub(super) fn diff_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if self.focused_diff && ui.button("← Back · Esc").clicked() {
                self.focused_diff = false;
            }
            if let Some((file, _, revision)) = &self.selected {
                file_icon(ui, file);
                ui.strong(file);
                if let Some(revision) = revision {
                    ui.label(revision.get(..8).unwrap_or(revision));
                }
            } else {
                ui.label("Diff");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(&mut self.unified, true, "Unified");
                ui.selectable_value(&mut self.unified, false, "Side-by-side");
                if ui.small_button("Maximize").clicked() {
                    self.focused_diff = !self.focused_diff;
                }
            });
        });
        ui.separator();
        if self.diff_loading {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.spinner();
                ui.label("正在准备代码高亮…");
            });
            return;
        }
        if self.conflict.is_some() {
            self.conflict_panel(ui);
            return;
        }
        if self.rows.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(if self.patch.is_empty() {
                    "在 Commit 文件树或 Git Log 中选择文件查看差异"
                } else {
                    &self.patch
                });
            });
            return;
        }
        let staged = self.selected.as_ref().is_some_and(|(_, s, _)| *s);
        let historical = self.selected.as_ref().is_some_and(|(_, _, c)| c.is_some());
        let hunks: Vec<_> = if self.unified {
            self.unified_indices
                .iter()
                .enumerate()
                .filter_map(|(display, (i, _))| (self.rows[*i].kind == '@').then_some(display))
                .collect()
        } else {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| (r.kind == '@').then_some(i))
                .collect()
        };
        ui.horizontal(|ui| {
            let previous = ui
                .button("↑")
                .on_hover_text("Previous Difference · Shift+F7")
                .clicked()
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F7));
            let next = ui
                .button("↓")
                .on_hover_text("Next Difference · F7")
                .clicked()
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F7));
            if !hunks.is_empty() && (previous || next) {
                self.difference = if previous {
                    self.difference.saturating_sub(1)
                } else {
                    (self.difference + 1).min(hunks.len() - 1)
                };
                self.diff_vertical = hunks[self.difference] as f32 * 24.0;
            }
            ui.label(format!("{} differences", hunks.len()));
        });
        let base_offset = self.diff_vertical;
        let mut action = None;
        let mut comment_line = None;
        if self.unified {
            let (offset, hunk, line) = self.diff_column(ui, None, base_offset, staged, historical);
            self.diff_vertical = offset;
            action = hunk;
            comment_line = line;
        } else {
            ui.columns(2, |columns| {
                columns[0].label(if staged || historical {
                    "HEAD / Previous revision"
                } else {
                    "Index"
                });
                columns[1].label(if staged {
                    "Index"
                } else if historical {
                    "Selected revision"
                } else {
                    "Working tree"
                });
                for (side, column) in columns.iter_mut().enumerate() {
                    let (offset, hunk, line) =
                        self.diff_column(column, Some(side == 0), base_offset, staged, historical);
                    if (offset - base_offset).abs() > 0.1 {
                        self.diff_vertical = offset;
                    }
                    if hunk.is_some() {
                        action = hunk;
                    }
                    if line.is_some() {
                        comment_line = line;
                    }
                }
            });
        }
        if let Some(line) = comment_line {
            self.hosting.line = line;
            self.dialog = Some("Review Pull Request".into());
        }
        if let Some(index) = action {
            if let Some((file, _, _)) = &self.selected {
                self.mutate(Action::Advanced(Advanced::Hunk {
                    file: file.clone(),
                    index,
                    unstage: staged,
                }));
            }
        }
    }
    fn diff_column(
        &self,
        ui: &mut egui::Ui,
        side: Option<bool>,
        vertical: f32,
        staged: bool,
        historical: bool,
    ) -> (f32, Option<usize>, Option<u32>) {
        let viewport_width = ui.available_width();
        let width = self
            .rows
            .iter()
            .flat_map(|r| [&r.left, &r.right])
            .flatten()
            .map(|(_, s)| {
                58.0 + s
                    .chars()
                    .map(|c| if c.is_ascii() { 7.9 } else { 14.0 })
                    .sum::<f32>()
            })
            .fold(viewport_width, f32::max);
        let count = if side.is_none() {
            self.unified_indices.len()
        } else {
            self.rows.len()
        };
        let mut hunk = None;
        let mut comment_line = None;
        let output = egui::ScrollArea::both()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .id_salt(("diff-column", side, &self.selected))
            .auto_shrink([false, false])
            .vertical_scroll_offset(vertical)
            .show_rows(ui, 20.0, count, |ui, range| {
                ui.set_min_width(width);
                for display in range {
                    let (index, left) = side
                        .map(|left| (display, left))
                        .unwrap_or_else(|| self.unified_indices[display]);
                    let row = &self.rows[index];
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click());
                    if row.kind == '@' || row.kind == 'F' {
                        if side != Some(false) {
                            ui.painter()
                                .with_clip_rect(rect.intersect(ui.clip_rect()))
                                .text(
                                    rect.left_top(),
                                    egui::Align2::LEFT_TOP,
                                    row.left.as_ref().map(|(_, s)| s.as_str()).unwrap_or(""),
                                    FontId::monospace(12.0),
                                    MUTED,
                                );
                            if row.kind == '@' && !historical {
                                let button = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + viewport_width - 112.0, rect.top()),
                                    egui::vec2(104.0, 20.0),
                                );
                                if ui
                                    .put(
                                        button,
                                        egui::Button::new(if staged {
                                            "Unstage Hunk"
                                        } else {
                                            "Stage Hunk"
                                        }),
                                    )
                                    .clicked()
                                    && !self.busy
                                {
                                    hunk = Some(
                                        self.rows[..index].iter().filter(|r| r.kind == '@').count(),
                                    );
                                }
                            }
                        }
                        continue;
                    }
                    let color = match (row.kind, side, left) {
                        // TextDiffTypeFactory mixes the block color 60% toward
                        // the editor background when inner differences exist.
                        ('M', Some(_), _) => Color32::from_rgb(40, 53, 65),
                        ('M', None, true) | ('-', _, true) => REMOVED,
                        ('M', None, false) | ('+', _, false) => ADDED,
                        _ => BG,
                    };
                    ui.painter().rect_filled(rect, 0.0, color);
                    let job = if left {
                        &self.highlighted[index].0
                    } else {
                        &self.highlighted[index].1
                    };
                    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                    ui.painter()
                        .with_clip_rect(rect.intersect(ui.clip_rect()))
                        .galley(rect.left_top(), galley, Color32::WHITE);
                    response.context_menu(|ui| {
                        if !left
                            && self.selected.as_ref().is_some_and(|selected| {
                                selected
                                    .2
                                    .as_deref()
                                    .is_some_and(|revision| revision.starts_with("PR #"))
                            })
                        {
                            if let Some((number, _)) = &row.right {
                                if ui.button(format!("Comment on line {number}…")).clicked() {
                                    comment_line = Some(*number as u32);
                                    ui.close();
                                }
                            }
                        }
                        if ui.button("Copy Line").clicked() {
                            if let Some((_, text)) = if left { &row.left } else { &row.right } {
                                ui.ctx().copy_text(text.clone());
                            }
                            ui.close();
                        }
                        if ui.button("Copy Visible Revision").clicked() {
                            ui.ctx().copy_text(
                                self.rows
                                    .iter()
                                    .filter(|r| !matches!(r.kind, '@' | 'F'))
                                    .filter_map(|r| {
                                        if left {
                                            r.left.as_ref()
                                        } else {
                                            r.right.as_ref()
                                        }
                                    })
                                    .map(|(_, text)| text.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            );
                            ui.close();
                        }
                        if ui.button("Copy Patch").clicked() {
                            ui.ctx().copy_text(self.patch.clone());
                            ui.close();
                        }
                    });
                }
            });
        (output.state.offset.y, hunk, comment_line)
    }
}
