use super::*;

impl Workbench {
    pub(super) fn diff_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(0.0))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable();
                }
                self.diff_content(ui, ctx);
            });
    }
    pub(super) fn diff_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            if self.focused_diff && ui.button(tr("← Back · Esc")).clicked() {
                self.focused_diff = false;
            }
            ui.allocate_ui_with_layout(
                egui::vec2((ui.available_width() - 280.0).max(30.0), 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width((ui.available_width()).max(30.0));
                    if let Some((file, _, revision)) = &self.selected {
                        file_icon(ui, file);
                        ui.add(egui::Label::new(RichText::new(file).strong()).truncate())
                            .on_hover_text(file);
                        if let Some(revision) = revision {
                            ui.label(revision.get(..8).unwrap_or(revision));
                        }
                    } else {
                        ui.label(tr("Diff"));
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(&mut self.unified, true, tr("Unified"));
                ui.selectable_value(&mut self.unified, false, tr("Side-by-side"));
                if ui.small_button(tr("Maximize")).clicked() {
                    self.focused_diff = !self.focused_diff;
                }
            });
        });
        ui.separator();
        if self.diff_loading || (self.busy && self.rows.is_empty()) {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.spinner();
                ui.label(tr(&self.message));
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
                    tr("在 Commit 文件树或 Git Log 中选择文件查看差异")
                } else {
                    &self.patch
                });
            });
            return;
        }
        let staged = self.selected.as_ref().is_some_and(|(_, s, _)| *s);
        let historical = self.selected.as_ref().is_some_and(|(_, _, c)| c.is_some());
        let mut stage_selection = false;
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
                .on_hover_text(tr("Previous Difference · Shift+F7"))
                .clicked()
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F7));
            let next = ui
                .button("↓")
                .on_hover_text(tr("Next Difference · F7"))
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
            ui.label(tf("{0} differences", &[("0", format!("{}", hunks.len()))]));
            if !historical {
                ui.separator();
                stage_selection = ui
                    .add_enabled(
                        !self.busy && !self.diff_selected.is_empty(),
                        egui::Button::new(tr(if staged {
                            "Unstage Selected Lines"
                        } else {
                            "Stage Selected Lines"
                        })),
                    )
                    .clicked();
                if !self.diff_selected.is_empty() {
                    ui.label(tf(
                        "Selected lines: {0}",
                        &[("0", self.diff_selected.len().to_string())],
                    ));
                    if ui.small_button(tr("Clear Selection")).clicked() {
                        self.diff_selected.clear();
                    }
                }
            }
        });
        if stage_selection {
            self.stage_diff_rows(self.diff_selected.clone(), staged);
            return;
        }
        let base_offset = self.diff_vertical;
        let mut action = None;
        let mut comment_line = None;
        if self.unified {
            let (offset, hunk, line) = self.diff_column(ui, None, base_offset, staged, historical);
            self.diff_vertical = offset;
            action = hunk;
            comment_line = line;
        } else {
            // DiffSplitter uses a dedicated draggable divider rather than a
            // generic layout gap. Keep both editor viewports at the same height.
            let area = ui.available_rect_before_wrap();
            let divider_width = 24.0; // registry.properties: diff.divider.width
            let content_width = (area.width() - divider_width).max(1.0);
            let split = area.left() + content_width * self.diff_split;
            let divider = egui::Rect::from_min_max(
                egui::pos2(split, area.top()),
                egui::pos2(split + divider_width, area.bottom()),
            );
            let drag = ui
                .interact(divider, ui.id().with("diff-splitter"), egui::Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if drag.dragged() {
                if let Some(pointer) = drag.interact_pointer_pos() {
                    self.diff_split = ((pointer.x - area.left() - divider_width / 2.0)
                        / content_width)
                        .clamp(0.2, 0.8);
                }
            }
            let mut rows_top = area.top();
            for left in [true, false] {
                let rect = if left {
                    egui::Rect::from_min_max(area.min, egui::pos2(split, area.bottom()))
                } else {
                    egui::Rect::from_min_max(egui::pos2(divider.right(), area.top()), area.max)
                };
                let mut column = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("diff-editor", left))
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                column.set_clip_rect(rect.intersect(ui.clip_rect()));
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(&mut column, |ui| {
                        ui.set_width((rect.width() - 16.0).max(1.0));
                        ui.label(tr(if left {
                            if staged || historical {
                                "HEAD / Previous revision"
                            } else {
                                "Index"
                            }
                        } else if staged {
                            "Index"
                        } else if historical {
                            "Selected revision"
                        } else {
                            "Working tree"
                        }));
                    });
                rows_top = column.cursor().top();
                let (offset, hunk, line) =
                    self.diff_column(&mut column, Some(left), base_offset, staged, historical);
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
            let painter = ui
                .painter()
                .with_clip_rect(divider.intersect(ui.clip_rect()));
            painter.rect_filled(divider, 0.0, Color32::from_rgb(37, 38, 42));
            // Aligned rows use the same trapezium endpoints as
            // DiffDividerDrawUtil.DividerPolygon; empty sides collapse to a line.
            for (index, row) in self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| matches!(row.kind, 'M' | '+' | '-'))
            {
                let top = rows_top + index as f32 * 24.0 - self.diff_vertical;
                let bottom = top + 23.0;
                if bottom < divider.top() || top > divider.bottom() {
                    continue;
                }
                let (a, b) = if row.left.is_some() {
                    (top, bottom)
                } else {
                    (top + 11.0, top + 12.0)
                };
                let (c, d) = if row.right.is_some() {
                    (top, bottom)
                } else {
                    (top + 11.0, top + 12.0)
                };
                let fill = match row.kind {
                    '+' => ADDED,
                    '-' => REMOVED,
                    _ => Color32::from_rgb(40, 53, 65),
                };
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(divider.left(), a),
                        egui::pos2(divider.right(), c),
                        egui::pos2(divider.right(), d),
                        egui::pos2(divider.left(), b),
                    ],
                    fill,
                    egui::Stroke::new(1.0, fill),
                ));
            }
            ui.allocate_rect(area, egui::Sense::hover());
        }
        if let Some(line) = comment_line {
            self.hosting.line = line;
            self.dialog = Some("Review Pull Request".into());
        }
        if let Some(index) = action {
            let start = self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.kind == '@')
                .nth(index)
                .map(|(index, _)| index + 1)
                .unwrap_or(self.rows.len());
            let selection = self
                .rows
                .iter()
                .enumerate()
                .skip(start)
                .take_while(|(_, row)| !matches!(row.kind, '@' | 'F'))
                .filter(|(_, row)| matches!(row.kind, 'M' | '+' | '-'))
                .map(|(index, _)| index)
                .collect();
            self.stage_diff_rows(selection, staged);
        }
    }
    fn stage_diff_rows(&mut self, selection: BTreeSet<usize>, unstage: bool) {
        let Some((file, _, None)) = self.selected.clone() else {
            return;
        };
        let lines = selection
            .iter()
            .filter_map(|index| self.rows.get(*index))
            .filter(|row| matches!(row.kind, 'M' | '+' | '-'))
            .flat_map(|row| {
                row.left
                    .as_ref()
                    .map(|(line, _)| (true, *line))
                    .into_iter()
                    .chain(row.right.as_ref().map(|(line, _)| (false, *line)))
            })
            .collect();
        self.mutate(Action::Advanced(Advanced::Lines {
            file,
            lines,
            unstage,
        }));
    }
    fn diff_column(
        &mut self,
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
                86.0 + s
                    .chars()
                    .map(|c| if c.is_ascii() { 8.4 } else { 14.0 })
                    .sum::<f32>()
            })
            .fold(viewport_width, f32::max);
        ui.spacing_mut().item_spacing.y = 0.0;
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
            .show_rows(ui, 24.0, count, |ui, range| {
                ui.set_min_width(width);
                for display in range {
                    let (index, left) = side
                        .map(|left| (display, left))
                        .unwrap_or_else(|| self.unified_indices[display]);
                    let row = &self.rows[index];
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
                    if row.kind == '@' || row.kind == 'F' {
                        if side != Some(false) {
                            ui.painter()
                                .with_clip_rect(rect.intersect(ui.clip_rect()))
                                .text(
                                    rect.left_top(),
                                    egui::Align2::LEFT_TOP,
                                    if row.kind == '@' {
                                        "···"
                                    } else {
                                        row.left.as_ref().map(|(_, s)| s.as_str()).unwrap_or("")
                                    },
                                    FontId::monospace(12.0),
                                    MUTED,
                                );
                            if row.kind == '@' && !historical {
                                let button = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + viewport_width - 34.0, rect.top()),
                                    egui::vec2(28.0, 24.0),
                                );
                                if ui
                                    .put(
                                        button,
                                        egui::Button::new(if staged { "←" } else { "→" })
                                            .frame(false),
                                    )
                                    .on_hover_text(tr(if staged {
                                        "Unstage Hunk"
                                    } else {
                                        "Stage Hunk"
                                    }))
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
                    let gutter = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.left() + 85.0, rect.bottom()),
                    );
                    ui.painter()
                        .rect_filled(gutter, 0.0, Color32::from_rgb(37, 38, 42));
                    ui.painter().vline(
                        gutter.right(),
                        rect.y_range(),
                        egui::Stroke::new(1.0, Color32::from_rgb(57, 59, 64)),
                    );
                    if !historical
                        && matches!(row.kind, 'M' | '+' | '-')
                        && (if left {
                            row.left.is_some()
                        } else {
                            row.right.is_some()
                        })
                    {
                        let mut checked = self.diff_selected.contains(&index);
                        let checkbox = egui::Rect::from_min_size(
                            rect.min + egui::vec2(4.0, 0.0),
                            egui::vec2(24.0, 24.0),
                        );
                        if ui
                            .put(checkbox, egui::Checkbox::without_text(&mut checked))
                            .on_hover_text(tr("Include or exclude this changed line"))
                            .changed()
                        {
                            if checked {
                                self.diff_selected.insert(index);
                            } else {
                                self.diff_selected.remove(&index);
                            }
                        }
                    }
                    let job = if left {
                        &self.highlighted[index].0
                    } else {
                        &self.highlighted[index].1
                    };
                    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                    ui.painter()
                        .with_clip_rect(rect.intersect(ui.clip_rect()))
                        .galley(
                            rect.left_top() + egui::vec2(32.0, 3.0),
                            galley,
                            Color32::WHITE,
                        );
                    response.context_menu(|ui| {
                        if !historical && matches!(row.kind, 'M' | '+' | '-') {
                            if ui.button(tr("Include Selected Line")).clicked() {
                                self.diff_selected.insert(index);
                                ui.close();
                            }
                            if ui.button(tr("Exclude Selected Line")).clicked() {
                                self.diff_selected.remove(&index);
                                ui.close();
                            }
                            ui.separator();
                        }
                        if !left
                            && self.selected.as_ref().is_some_and(|selected| {
                                selected
                                    .2
                                    .as_deref()
                                    .is_some_and(|revision| revision.starts_with("PR #"))
                            })
                        {
                            if let Some((number, _)) = &row.right {
                                if ui
                                    .button(tf(
                                        "Comment on line {number}…",
                                        &[("number", format!("{}", number))],
                                    ))
                                    .clicked()
                                {
                                    comment_line = Some(*number as u32);
                                    ui.close();
                                }
                            }
                        }
                        if ui.button(tr("Copy Line")).clicked() {
                            if let Some((_, text)) = if left { &row.left } else { &row.right } {
                                ui.ctx().copy_text(text.clone());
                            }
                            ui.close();
                        }
                        if ui.button(tr("Copy Visible Revision")).clicked() {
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
                        if ui.button(tr("Copy Patch")).clicked() {
                            ui.ctx().copy_text(self.patch.clone());
                            ui.close();
                        }
                    });
                }
            });
        (output.state.offset.y, hunk, comment_line)
    }
}
