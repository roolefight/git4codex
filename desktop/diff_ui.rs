use super::*;

use std::ops::Range;

const ROW_HEIGHT: f32 = 24.0;
const MODIFIED_LINE: Color32 = Color32::from_rgb(40, 53, 65);

// Each editor has its own visual line numbers. Both maps refer back to the
// original patch rows for staging, reviews and syntax highlighting.
#[derive(Default)]
pub(super) struct DisplayRows {
    lines: Vec<DiffRow>,
    width: f32,
    gutter: f32,
    blocks: Vec<DiffBlock>,
    sides: [Vec<usize>; 2],
    unified: Vec<(usize, bool)>,
    pub(super) bytes: usize,
}

impl std::ops::Deref for DisplayRows {
    type Target = [DiffRow];
    fn deref(&self) -> &Self::Target {
        &self.lines
    }
}

struct DiffBlock {
    rows: Range<usize>,
    sides: [Range<usize>; 2],
    unified: Range<usize>,
    kind: char,
}

impl DiffBlock {
    fn color(&self) -> Color32 {
        match self.kind {
            '+' => ADDED,
            '-' => REMOVED,
            _ => MODIFIED_LINE,
        }
    }
}

impl DisplayRows {
    pub(super) fn new(lines: Vec<DiffRow>) -> Self {
        let mut unified = Vec::with_capacity(lines.len());
        let mut sides = [Vec::new(), Vec::new()];
        let mut blocks = Vec::new();
        let mut width = 0.0_f32;
        let mut max_line = 1;
        let mut bytes = lines.capacity() * std::mem::size_of::<DiffRow>();
        for row in &lines {
            for (number, text) in [&row.left, &row.right].into_iter().flatten() {
                bytes += text.capacity();
                max_line = max_line.max(*number);
                if *number == 0 {
                    continue;
                }
                let length = if text.is_ascii() {
                    text.len() as f32 * 8.4
                } else {
                    text.chars()
                        .map(|c| if c.is_ascii() { 8.4 } else { 14.0 })
                        .sum::<f32>()
                };
                width = width.max(length);
            }
        }
        let mut index = 0;
        while index < lines.len() {
            if !matches!(lines[index].kind, 'M' | '+' | '-') {
                sides[0].push(index);
                sides[1].push(index);
                unified.push((index, matches!(lines[index].kind, '@' | 'F')));
                index += 1;
                continue;
            }
            let start = index;
            let first = unified.len();
            let old = sides[0].len();
            let new = sides[1].len();
            while index < lines.len() && matches!(lines[index].kind, 'M' | '+' | '-') {
                if lines[index].left.is_some() {
                    sides[0].push(index);
                }
                if lines[index].right.is_some() {
                    sides[1].push(index);
                }
                index += 1;
            }
            let left = old..sides[0].len();
            let right = new..sides[1].len();
            unified.extend(sides[0][left.clone()].iter().map(|&i| (i, true)));
            unified.extend(sides[1][right.clone()].iter().map(|&i| (i, false)));
            let kind = if left.is_empty() {
                '+'
            } else if right.is_empty() {
                '-'
            } else {
                'M'
            };
            blocks.push(DiffBlock {
                rows: start..index,
                sides: [left, right],
                unified: first..unified.len(),
                kind,
            });
        }
        bytes += blocks.capacity() * std::mem::size_of::<DiffBlock>()
            + unified.capacity() * std::mem::size_of::<(usize, bool)>()
            + (sides[0].capacity() + sides[1].capacity()) * std::mem::size_of::<usize>();
        let gutter = 36.0 + 8.5 * (max_line.ilog10() + 1).max(2) as f32;
        Self {
            lines,
            width: width + gutter + 16.0,
            gutter,
            blocks,
            sides,
            unified,
            bytes,
        }
    }

    // BaseSyncScrollable maps unchanged regions exactly, and stops at the
    // shorter edge inside a replacement. Equal offsets need not mean equal lines.
    fn transfer(&self, side: usize, line: usize) -> usize {
        let i = self.blocks.partition_point(|b| b.sides[side].end < line);
        let Some(block) = self.blocks.get(i) else {
            return self.sides[1 - side]
                .len()
                .saturating_sub(self.sides[side].len().saturating_sub(line));
        };
        let from = &block.sides[side];
        let to = &block.sides[1 - side];
        if line <= from.start {
            return to.start - (from.start - line);
        }
        if line == from.end {
            return to.end;
        }
        (to.start + line - from.start).min(to.end)
    }

    fn sync_offset(&self, side: usize, y: f32, height: f32) -> f32 {
        let anchor = (height / 3.0).min(y);
        let line = ((y + anchor) / ROW_HEIGHT) as usize;
        let mapped = self.transfer(side, line);
        let correction = if mapped == self.transfer(side, line + 1) {
            0.0
        } else {
            (y + anchor) % ROW_HEIGHT
        };
        let max = (self.sides[1 - side].len() as f32 * ROW_HEIGHT - height).max(0.0);
        (mapped as f32 * ROW_HEIGHT + correction - anchor).clamp(0.0, max)
    }
}

struct ColumnOutput {
    viewport: egui::Rect,
    origin: f32,
    scroll: f32,
    hunk: Option<usize>,
    comment: Option<u32>,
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
                    ui.add(egui::Spinner::new().size(14.0))
                        .on_hover_text(tr("正在更新文件差异…"));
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
        let blocks = &rows.blocks;
        self.difference = self.difference.min(blocks.len().saturating_sub(1));
        ui.horizontal(|ui| {
            crate::appearance::toolbar(ui);
            ui.set_height(32.0);
            ui.add_space(8.0);
            let previous = ui
                .add_enabled(
                    !blocks.is_empty(),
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
                    !blocks.is_empty(),
                    crate::appearance::toolbar_icon(
                        egui::include_image!("assets/jetbrains/down_dark.svg"),
                        tr("Next Difference · F7"),
                        false,
                    ),
                )
                .on_hover_text(tr("Next Difference · F7"))
                .clicked()
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F7));
            if !blocks.is_empty() && (previous || next) {
                self.difference = if previous {
                    self.difference.saturating_sub(1)
                } else {
                    (self.difference + 1).min(blocks.len() - 1)
                };
                let block = &blocks[self.difference];
                let target = |line: usize| line.saturating_sub(3) as f32 * ROW_HEIGHT;
                self.diff_vertical = [
                    target(block.sides[0].start),
                    target(block.sides[1].start),
                    target(block.unified.start),
                ];
            }
            ui.label(tf("{0} differences", &[("0", format!("{}", blocks.len()))]));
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
        let mut action = None;
        let mut comment_line = None;
        if self.unified {
            let output =
                self.diff_column(ui, None, self.diff_vertical[2], staged, historical, blocks);
            self.diff_vertical[2] = output.scroll;
            action = output.hunk;
            comment_line = output.comment;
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
            let mut origins = [0.0; 2];
            let mut viewports = [area; 2];
            let mut scrolls = [0.0; 2];
            for (side, left) in [true, false].into_iter().enumerate() {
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
                let output = self.diff_column(
                    &mut column,
                    Some(left),
                    self.diff_vertical[side],
                    staged,
                    historical,
                    blocks,
                );
                origins[side] = output.origin;
                viewports[side] = output.viewport;
                scrolls[side] = output.scroll;
                action = action.or(output.hunk);
                comment_line = comment_line.or(output.comment);
            }
            // Only the editor that received the scroll drives the other one.
            // A clamp after resizing a short document must not pull its peer back.
            for side in 0..2 {
                let moved = (scrolls[side] - self.diff_vertical[side]).abs() > 0.1;
                if moved && ui.rect_contains_pointer(viewports[side]) && !drag.dragged() {
                    scrolls[1 - side] =
                        rows.sync_offset(side, scrolls[side], viewports[side].height());
                    ctx.request_repaint();
                    break;
                }
            }
            self.diff_vertical[..2].copy_from_slice(&scrolls);
            let mut clip = divider.intersect(ui.clip_rect());
            clip.min.y = clip.top().max(viewports[0].top());
            ui.painter().rect_filled(divider, 0.0, PANEL);
            let painter = ui.painter().with_clip_rect(clip);
            let position = |side: usize, line: usize| origins[side] + line as f32 * ROW_HEIGHT;
            let first_visible = blocks.partition_point(|block| {
                (0..2).all(|side| position(side, block.sides[side].end) < clip.top())
            });
            for block in &blocks[first_visible..] {
                let [left, right] = &block.sides;
                let (a, b) = (position(0, left.start), position(0, left.end));
                let (c, d) = (position(1, right.start), position(1, right.end));
                if a.min(c) > clip.bottom() {
                    break;
                }
                let fill = block.color();
                for side in 0..2 {
                    let range = &block.sides[side];
                    if range.is_empty() {
                        let viewport = viewports[side];
                        ui.painter()
                            .with_clip_rect(viewport.intersect(ui.clip_rect()))
                            .hline(
                                viewport.x_range(),
                                position(side, range.start),
                                egui::Stroke::new(2.0, fill),
                            );
                    }
                }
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
    ) -> ColumnOutput {
        let viewport_width = ui.available_width();
        let width = self.rows.width.max(viewport_width);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
        let side_rows = side.map(|left| &self.rows.sides[usize::from(!left)]);
        let count = side_rows.map_or(self.rows.unified.len(), Vec::len);
        let mut hunk = None;
        let mut comment_line = None;
        let smoke = std::env::args().any(|arg| arg == "--smoke");
        let output = egui::ScrollArea::both()
            .id_salt(("diff-column", side, &self.selected))
            .auto_shrink([false, false])
            .vertical_scroll_offset(vertical)
            .show_rows(ui, ROW_HEIGHT, count, |ui, range| {
                ui.set_min_width(width);
                let origin = ui.cursor().top();
                let first = range.start;
                for display in range {
                    let (index, left) = match (side, side_rows) {
                        (Some(left), Some(indices)) => (indices[display], left),
                        _ => self.rows.unified[display],
                    };
                    let row = &self.rows[index];
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::click());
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
                    let block = blocks
                        .get(blocks.partition_point(|b| b.rows.end <= index))
                        .filter(|b| b.rows.contains(&index));
                    let line = if left { &row.left } else { &row.right };
                    let job = self
                        .highlighted
                        .jobs
                        .get(index)
                        .map(|jobs| if left { &jobs.0 } else { &jobs.1 });
                    let single = if left { REMOVED } else { ADDED };
                    let color = match (block, side) {
                        (Some(_), None) => single,
                        (Some(block), _)
                            if block.kind == 'M'
                                && job.is_some_and(|job| {
                                    !job.sections.is_empty()
                                        && job
                                            .sections
                                            .iter()
                                            .all(|s| s.format.background == single)
                                }) =>
                        {
                            single
                        }
                        (Some(block), _) => block.color(),
                        _ => BG,
                    };
                    ui.painter().rect_filled(rect, 0.0, color);
                    let gutter = egui::Rect::from_min_max(
                        egui::pos2(ui.clip_rect().left(), rect.top()),
                        egui::pos2(ui.clip_rect().left() + self.rows.gutter, rect.bottom()),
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
                            let block_control = match side {
                                None => display == block.unified.start,
                                Some(false) => display == block.sides[1].start,
                                Some(true) => {
                                    block.sides[1].is_empty() && display == block.sides[0].start
                                }
                            };
                            let hit = egui::Rect::from_min_size(gutter.min, egui::vec2(24.0, 24.0));
                            let hovered = ui.rect_contains_pointer(gutter);
                            let selected = self.diff_selected.contains(&index);
                            let selected_count = if block_control || selected {
                                self.diff_selected.range(block.rows.clone()).count()
                            } else {
                                0
                            };
                            let primary_side = side.is_none() || !left || block.sides[1].is_empty();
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
                    let galley = if let Some(job) = job {
                        ui.fonts_mut(|fonts| fonts.layout_job(job.clone()))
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
                            rect.left_top() + egui::vec2(self.rows.gutter + 8.0, 3.0),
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
                            ui.ctx().copy_text(self.patch.as_ref().clone());
                            ui.close();
                        }
                    });
                }
                origin - first as f32 * ROW_HEIGHT
            });
        ColumnOutput {
            viewport: output.inner_rect,
            origin: output.inner,
            scroll: output.state.offset.y,
            hunk,
            comment: comment_line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_changes_form_single_connectors_and_preserve_empty_sides() {
        let rows = diff_rows("@@ -1,2 +1,5 @@\n unchanged\n+first\n+second\n+third\n tail\n");
        let view = DisplayRows::new(rows);
        assert_eq!(view.blocks.len(), 1);
        assert_eq!(view.blocks[0].kind, '+');
        assert_eq!(view.blocks[0].sides, [2..2, 2..5]);
        assert_eq!(view.sides[0], [0, 1, 5]);
        assert_eq!(view.transfer(0, 2), 2);
        assert_eq!(view.transfer(1, 4), 2);
        assert_eq!(view.transfer(1, 5), 2);
        let rows = diff_rows("@@ -1,5 +1,2 @@\n unchanged\n-first\n-second\n-third\n tail\n");
        let view = DisplayRows::new(rows);
        assert_eq!(view.blocks[0].sides, [2..5, 2..2]);
        assert_eq!(view.sides[1], [0, 1, 5]);
    }

    #[test]
    fn uneven_replacement_keeps_both_editors_dense_and_maps_to_patch_rows() {
        let view = DisplayRows::new(diff_rows(
            "@@ -1,7 +1,4 @@\n start\n-one\n-two\n-three\n-four\n-five\n+two changed\n+five changed\n end\n",
        ));
        assert_eq!(view.blocks[0].sides, [2..7, 2..4]);
        assert_eq!(view.sides[0].len(), 8);
        assert_eq!(view.sides[1].len(), 5);
        assert_eq!(
            view.sides[1][1..]
                .iter()
                .map(|&i| view[i].right.as_ref().unwrap().0)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert_eq!(view.sides[0][3], view.sides[1][2]);
        assert_eq!(view.sides[0][6], view.sides[1][3]);
        assert_eq!(view.transfer(1, 4), 7);
        assert_eq!(view.transfer(0, 6), 4);
        assert_eq!(view.transfer(0, 7), 4);
        assert_eq!(
            view.unified[2..9].iter().map(|p| p.1).collect::<Vec<_>>(),
            [true, true, true, true, true, false, false]
        );
    }

    #[test]
    fn scrolling_in_either_direction_maps_context_after_multiple_changes() {
        let tail = " tail\n".repeat(100);
        let view = DisplayRows::new(diff_rows(&format!(
            "@@ -1,104 +1,106 @@\n a\n+b\n+c\n+d\n e\n-f\n g\n{tail}",
        )));
        assert_eq!(view.sync_offset(1, 0.0, 240.0), 0.0);
        assert_eq!(view.sync_offset(0, 500.0, 240.0), 548.0);
        assert_eq!(view.sync_offset(1, 548.0, 240.0), 500.0);
        assert_eq!(view.sync_offset(1, 0.0, 4000.0), 0.0);
    }
}
