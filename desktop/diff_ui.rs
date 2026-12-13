use super::*;

// Compute file-wide geometry once on the reader thread. Pointer motion and
// scrolling should only lay out the lines currently on screen.
#[derive(Default)]
pub(super) struct DisplayRows {
    lines: Vec<DiffRow>,
    width: f32,
    blocks: Vec<DiffBlock>,
    unified: Vec<(usize, bool)>,
    hunks: [Vec<usize>; 2],
    pub(super) bytes: usize,
}

impl std::ops::Deref for DisplayRows {
    type Target = [DiffRow];
    fn deref(&self) -> &Self::Target { &self.lines }
}

impl DisplayRows {
    pub(super) fn new(lines: Vec<DiffRow>) -> Self {
        let mut unified = Vec::with_capacity(lines.len());
        let mut hunks = [Vec::new(), Vec::new()];
        let mut width = 0.0_f32;
        let mut bytes = lines.capacity() * std::mem::size_of::<DiffRow>();
        for (index, row) in lines.iter().enumerate() {
            if row.kind == '@' {
                hunks[0].push(index);
                hunks[1].push(unified.len());
            }
            if row.kind == 'M' {
                unified.push((index, true));
            }
            unified.push((index, matches!(row.kind, '-' | '@' | 'F')));
            for (_, text) in [&row.left, &row.right].into_iter().flatten() {
                bytes += text.capacity();
                let length = if text.is_ascii() {
                    text.len() as f32 * 8.4
                } else {
                    text.chars().map(|c| if c.is_ascii() { 8.4 } else { 14.0 }).sum::<f32>()
                };
                width = width.max(86.0 + length);
            }
        }
        let blocks = change_blocks(&lines);
        bytes += blocks.capacity() * std::mem::size_of::<DiffBlock>()
            + unified.capacity() * std::mem::size_of::<(usize, bool)>()
            + (hunks[0].capacity() + hunks[1].capacity()) * std::mem::size_of::<usize>();
        Self { lines, width, blocks, unified, hunks, bytes }
    }
}

struct DiffBlock {
    rows: std::ops::Range<usize>,
    left: std::ops::Range<usize>,
    right: std::ops::Range<usize>,
    kind: char,
}

// One connector per continuous change, rather than one triangle per line.
fn change_blocks(rows: &[DiffRow]) -> Vec<DiffBlock> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < rows.len() {
        if !matches!(rows[index].kind, 'M' | '+' | '-') {
            index += 1;
            continue;
        }
        let start = index;
        while index < rows.len() && matches!(rows[index].kind, 'M' | '+' | '-') {
            index += 1;
        }
        let span = |left: bool| {
            let mut present = (start..index).filter(|i| {
                if left {
                    rows[*i].left.is_some()
                } else {
                    rows[*i].right.is_some()
                }
            });
            match present.next() {
                Some(first) => first..present.last().map_or(first + 1, |i| i + 1),
                None => start..start,
            }
        };
        let left = span(true);
        let right = span(false);
        let kind = if left.is_empty() {
            '+'
        } else if right.is_empty() {
            '-'
        } else {
            'M'
        };
        blocks.push(DiffBlock {
            rows: start..index,
            left,
            right,
            kind,
        });
    }
    blocks
}

impl Workbench {
    pub(super) fn diff_panel(&mut self, ctx: &egui::Context) {
        let panel = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(0.0))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable();
                }
                self.diff_content(ui, ctx);
            });
        if ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| panel.response.rect.contains(p))
        }) {
            self.focused_tool = None;
        }
    }
    pub(super) fn diff_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let wait = Duration::from_millis(150).saturating_sub(self.diff_requested.elapsed());
        if self.diff_loading && !wait.is_zero() {
            ctx.request_repaint_after(wait);
        }
        ui.horizontal(|ui| {
            crate::appearance::toolbar(ui);
            ui.set_height(41.0);
            ui.add_space(10.0);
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
                ui.add_space(8.0);
                let icon = if self.focused_diff {
                    egui::include_image!("assets/jetbrains/restore_dark.svg")
                } else {
                    egui::include_image!("assets/jetbrains/maximize_dark.svg")
                };
                if ui
                    .add_sized(
                        [28.0, 28.0],
                        egui::Button::image(
                            egui::Image::new(icon).fit_to_exact_size(egui::vec2(16.0, 16.0)),
                        ),
                    )
                    .on_hover_text(tr(if self.focused_diff {
                        "← Back · Esc"
                    } else {
                        "Maximize"
                    }))
                    .clicked()
                {
                    self.focused_diff = !self.focused_diff;
                }
                egui::containers::menu::MenuButton::from_button(
                    crate::appearance::toolbar_dropdown(
                        tr(if self.unified {
                            "Unified"
                        } else {
                            "Side-by-side"
                        }),
                        None,
                    ),
                )
                .ui(ui, |ui| {
                    ui.selectable_value(&mut self.unified, false, tr("Side-by-side"));
                    ui.selectable_value(&mut self.unified, true, tr("Unified"));
                });
                if self.diff_loading && !self.rows.is_empty() && wait.is_zero() {
                    ui.add(egui::Spinner::new().size(14.0)).on_hover_text(tr("正在更新文件差异…"));
                }
            });
        });
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top() - ui.spacing().item_spacing.y,
            egui::Stroke::new(1.0, Color32::from_rgb(57, 59, 64)),
        );
        let staged = self.selected.as_ref().is_some_and(|(_, s, _)| *s);
        let historical = self.selected.as_ref().is_some_and(|(_, _, c)| c.is_some());
        let mut stage_selection = false;
        let rows = self.rows.clone();
        let hunks = &rows.hunks[usize::from(self.unified)];
        self.difference = self.difference.min(hunks.len().saturating_sub(1));
        ui.horizontal(|ui| {
            crate::appearance::toolbar(ui);
            ui.set_height(32.0);
            ui.add_space(8.0);
            let previous = ui
                .add_enabled(
                    !hunks.is_empty(),
                    crate::appearance::toolbar_icon(
                        egui::include_image!("assets/jetbrains/up_dark.svg"),
                        tr("Previous Difference · Shift+F7"),
                        false,
                    ),
                )
                .on_hover_text(tr("Previous Difference · Shift+F7"))
                .clicked()
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F7));
            let next = ui
                .add_enabled(
                    !hunks.is_empty(),
                    crate::appearance::toolbar_icon(
                        egui::include_image!("assets/jetbrains/down_dark.svg"),
                        tr("Next Difference · F7"),
                        false,
                    ),
                )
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
                        !self.busy && !self.diff_loading && !self.diff_selected.is_empty(),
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
        if self.conflict.is_some() {
            self.conflict_panel(ui);
            return;
        }
        if (self.diff_loading || self.busy) && self.rows.is_empty() {
            if self.diff_loading && !wait.is_zero() {
                return;
            }
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.spinner();
                ui.label(tr(if self.diff_loading {
                    "正在读取差异…"
                } else {
                    &self.message
                }));
            });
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
        if stage_selection {
            self.stage_diff_rows(self.diff_selected.clone(), staged);
            return;
        }
        let base_offset = self.diff_vertical;
        let blocks = &rows.blocks;
        let mut action = None;
        let mut comment_line = None;
        if self.unified {
            let (offset, hunk, line) =
                self.diff_column(ui, None, base_offset, staged, historical, blocks);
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
                let (offset, hunk, line) = self.diff_column(
                    &mut column,
                    Some(left),
                    base_offset,
                    staged,
                    historical,
                    blocks,
                );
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
            let first_visible = blocks.partition_point(|block| {
                rows_top + block.rows.end as f32 * 24.0 - self.diff_vertical < divider.top()
            });
            for block in &blocks[first_visible..] {
                let position = |line: usize| rows_top + line as f32 * 24.0 - self.diff_vertical;
                if position(block.rows.start) > divider.bottom() { break; }
                let (a, b) = (position(block.left.start), position(block.left.end));
                let (c, d) = (position(block.right.start), position(block.right.end));
                let fill = match block.kind {
                    '+' => ADDED,
                    '-' => REMOVED,
                    _ => Color32::from_rgb(40, 53, 65),
                };
                // DiffDrawUtil.makeCurve uses cubic curves with horizontal
                // tangents. Render a strip, including zero-height empty sides.
                let mut mesh = egui::Mesh::default();
                for step in 0..=16 {
                    let t = step as f32 / 16.0;
                    let smooth = t * t * (3.0 - 2.0 * t);
                    let x = divider.left()
                        + divider.width() * (0.9 * t + 0.3 * t * t - 0.2 * t * t * t);
                    mesh.colored_vertex(egui::pos2(x, a + (c - a) * smooth), fill);
                    mesh.colored_vertex(egui::pos2(x, b + (d - b) * smooth), fill);
                    if step > 0 {
                        let i = step * 2;
                        mesh.add_triangle(i - 2, i - 1, i);
                        mesh.add_triangle(i - 1, i + 1, i);
                    }
                }
                painter.add(mesh);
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
        if self.diff_loading {
            return;
        }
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
        blocks: &[DiffBlock],
    ) -> (f32, Option<usize>, Option<u32>) {
        let viewport_width = ui.available_width();
        let width = self.rows.width.max(viewport_width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let count = if side.is_none() {
            self.rows.unified.len()
        } else {
            self.rows.len()
        };
        let mut hunk = None;
        let mut comment_line = None;
        let smoke = std::env::args().any(|arg| arg == "--smoke");
        let output = egui::ScrollArea::both()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .id_salt(("diff-column", side, &self.selected))
            .auto_shrink([false, false])
            .vertical_scroll_offset(vertical)
            .show_rows(ui, 24.0, count, |ui, range| {
                ui.set_min_width(width);
                let origin = ui.cursor().top();
                let first = range.start;
                for display in range {
                    let (index, left) = side
                        .map(|left| (display, left))
                        .unwrap_or_else(|| self.rows.unified[display]);
                    let row = &self.rows[index];
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
                    if smoke {
                        assert!(
                            (rect.top() - origin - (display - first) as f32 * 24.0).abs() < 0.5,
                            "Diff controls changed the fixed row height"
                        );
                    }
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
                                let mut control =
                                    ui.new_child(egui::UiBuilder::new().max_rect(button));
                                control.spacing_mut().interact_size.y = 20.0;
                                control.spacing_mut().button_padding.y = 2.0;
                                if self.diff_loading || self.busy {
                                    control.disable();
                                }
                                if control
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
                                    && !self.diff_loading
                                {
                                    hunk = Some(
                                        self.rows[..index].iter().filter(|r| r.kind == '@').count(),
                                    );
                                }
                            }
                        }
                        continue;
                    }
                    let block = blocks.get(blocks.partition_point(|b| b.rows.end <= index))
                        .filter(|b| b.rows.contains(&index));
                    let line = if left { &row.left } else { &row.right };
                    let color = match (block.map(|b| b.kind), side, left, line.is_some()) {
                        (Some('M'), Some(_), _, true) => Color32::from_rgb(40, 53, 65),
                        (Some('M'), None, true, true) | (Some('-'), _, true, true) => REMOVED,
                        (Some('M'), None, false, true) | (Some('+'), _, false, true) => ADDED,
                        _ => BG,
                    };
                    ui.painter().rect_filled(rect, 0.0, color);
                    let gutter = egui::Rect::from_min_max(
                        egui::pos2(ui.clip_rect().left(), rect.top()),
                        egui::pos2(ui.clip_rect().left() + 76.0, rect.bottom()),
                    );
                    ui.painter().rect_filled(gutter, 0.0, BG);
                    if let Some((number, _)) = line {
                        ui.painter().text(
                            egui::pos2(gutter.right() - 9.0, rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            number.to_string(),
                            FontId::monospace(14.0),
                            Color32::from_rgb(111, 115, 122),
                        );
                    }
                    // Preview choices are local. Writes stay disabled until
                    // verification, and a different patch clears the choices.
                    if !historical && line.is_some() {
                        if let Some(block) = block {
                            let block_control = index == block.rows.start
                                && (side.is_none() || !left || block.right.is_empty());
                            let hit = egui::Rect::from_min_size(gutter.min, egui::vec2(24.0, 24.0));
                            let hovered = ui.rect_contains_pointer(gutter);
                            let selected = self.diff_selected.contains(&index);
                            let selected_count = if block_control || selected {
                                self.diff_selected.range(block.rows.clone()).count()
                            } else { 0 };
                            let primary_side = side.is_none() || !left || block.right.is_empty();
                            if block_control
                                || hovered
                                || (primary_side && selected && selected_count < block.rows.len())
                            {
                                let mut checked = if block_control {
                                    selected_count == block.rows.len()
                                } else {
                                    selected
                                };
                                // Isolate the widget from row layout: a normal 28 px
                                // checkbox otherwise expands the 24 px diff row.
                                let mut control = ui.new_child(
                                    egui::UiBuilder::new()
                                        .id_salt(("line-choice", index))
                                        .max_rect(hit),
                                );
                                control.spacing_mut().interact_size.y = 20.0;
                                let response = control
                                    .put(
                                        hit,
                                        egui::Checkbox::without_text(&mut checked).indeterminate(
                                            block_control
                                                && selected_count > 0
                                                && selected_count < block.rows.len(),
                                        ),
                                    )
                                    .on_hover_text(tr(if block_control {
                                        "Include or exclude this change"
                                    } else {
                                        "Include or exclude this changed line"
                                    }));
                                if response.changed() {
                                    let indices = if block_control {
                                        block.rows.clone()
                                    } else {
                                        index..index + 1
                                    };
                                    for i in indices {
                                        if checked {
                                            self.diff_selected.insert(i);
                                        } else {
                                            self.diff_selected.remove(&i);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // Show text as soon as Git returns; syntax coloring must not
                    // delay selection or block the next file request.
                    let galley = if let Some(jobs) = self.highlighted.get(index) {
                        ui.fonts_mut(|fonts| {
                            fonts.layout_job(if left { jobs.0.clone() } else { jobs.1.clone() })
                        })
                    } else {
                        let text = if left { &row.left } else { &row.right };
                        ui.painter().layout_no_wrap(
                            text.as_ref()
                                .map_or(String::new(), |(_, text)| text.clone()),
                            FontId::monospace(14.0),
                            Color32::from_rgb(188, 190, 196),
                        )
                    };
                    ui.painter()
                        .with_clip_rect(
                            egui::Rect::from_min_max(
                                egui::pos2(gutter.right(), rect.top()),
                                rect.max,
                            )
                            .intersect(ui.clip_rect()),
                        )
                        .galley(
                            rect.left_top() + egui::vec2(84.0, 3.0),
                            galley,
                            Color32::WHITE,
                        );
                    response.context_menu(|ui| {
                        if !historical && !self.diff_loading && matches!(row.kind, 'M' | '+' | '-')
                        {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_changes_form_single_connectors_and_preserve_empty_sides() {
        let rows = diff_rows("@@ -1,2 +1,5 @@\n unchanged\n+first\n+second\n+third\n tail\n");
        let blocks = change_blocks(&rows);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, '+');
        assert!(blocks[0].left.is_empty());
        assert_eq!(blocks[0].right.len(), 3);
        assert_eq!(blocks[0].rows.len(), 3);
        let rows = diff_rows("@@ -1,5 +1,2 @@\n unchanged\n-first\n-second\n-third\n tail\n");
        let blocks = change_blocks(&rows);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].right.is_empty());
        assert_eq!(blocks[0].left.len(), 3);
    }
}
