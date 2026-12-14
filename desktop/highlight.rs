use super::*;

pub(super) fn lines(
    file: &str,
    rows: &[DiffRow],
    syntaxes: &SyntaxSet,
    theme: &Theme,
    cancelled: impl Fn() -> bool,
    mut publish: impl FnMut(Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>),
) {
    let extension = file.rsplit('.').next().unwrap_or("");
    let extension = if extension == "jsx" { "tsx" } else { extension };
    let mut syntax = syntaxes
        .find_syntax_by_extension(extension)
        .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
    let mut left = HighlightLines::new(syntax, theme);
    let mut right = HighlightLines::new(syntax, theme);
    fn line(
        text: Option<&(usize, String)>,
        parser: &mut HighlightLines<'_>,
        syntax: &SyntaxSet,
        changes: &[crate::inline_diff::Change],
        start: usize,
        single_color: Color32,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        if let Some((_, text)) = text {
            let source = format!("{text}\n");
            if let Ok(tokens) = parser.highlight_line(&source, syntax) {
                let mut offset = start;
                let mut next = changes.partition_point(|c| c.range.end <= start);
                for (style, token) in tokens {
                    let end = offset + token.trim_end_matches('\n').len();
                    while offset < end {
                        let (limit, background) = match changes.get(next) {
                            Some(c) if offset < c.range.start => {
                                (end.min(c.range.start), Color32::TRANSPARENT)
                            }
                            Some(c) => {
                                let limit = end.min(c.range.end);
                                if limit == c.range.end {
                                    next += 1;
                                }
                                (limit, if c.one_sided { single_color } else { MODIFIED })
                            }
                            None => (end, Color32::TRANSPARENT),
                        };
                        job.append(
                            &text[offset - start..limit - start],
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::monospace(14.0),
                                color: Color32::from_rgb(
                                    style.foreground.r,
                                    style.foreground.g,
                                    style.foreground.b,
                                ),
                                background,
                                ..Default::default()
                            },
                        );
                        offset = limit;
                    }
                }
            } else {
                job.append(
                    text,
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::monospace(14.0),
                        color: Color32::from_rgb(188, 190, 196),
                        ..Default::default()
                    },
                );
            }
        }
        job
    }
    let mut end = 0;
    let mut offsets = [0; 2];
    let mut changes = [Vec::new(), Vec::new()];
    let jobs = rows.iter().enumerate().map(|(index, r)| {
        if cancelled() {
            return None;
        }
        if r.kind == 'F' {
            let path = r
                .left
                .as_ref()
                .map(|(_, path)| path.trim_matches('"'))
                .unwrap_or(file);
            let extension = path.rsplit('.').next().unwrap_or("");
            syntax = syntaxes
                .find_syntax_by_extension(if extension == "jsx" { "tsx" } else { extension })
                .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
            left = HighlightLines::new(syntax, theme);
            right = HighlightLines::new(syntax, theme);
            return Some(Default::default());
        }
        if r.kind == '@' {
            left = HighlightLines::new(syntax, theme);
            right = HighlightLines::new(syntax, theme);
            return Some(Default::default());
        }
        if index >= end && matches!(r.kind, 'M' | '-' | '+') {
            end = index
                + rows[index..]
                    .iter()
                    .take_while(|row| matches!(row.kind, 'M' | '-' | '+'))
                    .count();
            offsets = [0; 2];
            changes = [Vec::new(), Vec::new()];
            let block = &rows[index..end];
            // Compare across line breaks, but never build a word matrix
            // for a whole generated file or a pure insertion/deletion.
            if block.len() <= 256 && block.iter().any(|row| row.kind == 'M') {
                let mut before = String::new();
                let mut after = String::new();
                for row in block {
                    if let Some((_, old)) = &row.left {
                        before.push_str(old);
                        before.push('\n');
                    }
                    if let Some((_, new)) = &row.right {
                        after.push_str(new);
                        after.push('\n');
                    }
                    if before.len() + after.len() > 32768 {
                        break;
                    }
                }
                if before.len() + after.len() <= 32768 {
                    changes = crate::inline_diff::changed_ranges(&before, &after);
                }
            }
        }
        let jobs = (
            line(
                r.left.as_ref(),
                &mut left,
                syntaxes,
                &changes[0],
                offsets[0],
                REMOVED,
            ),
            line(
                r.right.as_ref(),
                &mut right,
                syntaxes,
                &changes[1],
                offsets[1],
                ADDED,
            ),
        );
        offsets[0] += r.left.as_ref().map_or(0, |(_, s)| s.len() + 1);
        offsets[1] += r.right.as_ref().map_or(0, |(_, s)| s.len() + 1);
        Some(jobs)
    });
    let mut result = Vec::with_capacity(rows.len());
    for job in jobs {
        let Some(job) = job else { return };
        result.push(job);
        // Publish the first screen without restarting the stateful parser.
        if rows.len() > 128 && result.len() == 64 {
            publish(result.clone());
        }
    }
    publish(result);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_utf8_syntax_and_matches_text_across_removed_newlines() {
        let syntax: SyntaxSet = syntect::dumps::from_uncompressed_data(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/syntaxes.pack"
        )))
        .unwrap();
        let rows = diff_rows(
            "@@ -5,4 +5,3 @@\n-const response = request(id)\n-if (!value || value.id !== id\n-    || typeof value.name !== 'string') {\n+const body = readEntry(id)\n+if (value?.id !== id || typeof value.name !== 'string') {\n   throw Error('无效')\n",
        );
        let mut jobs = Vec::new();
        lines(
            "entry.ts",
            &rows,
            &syntax,
            &idea_theme(),
            || false,
            |colored| jobs = colored,
        );
        for (row, (a, b)) in rows.iter().zip(&jobs).skip(1) {
            for (original, job) in [(&row.left, a), (&row.right, b)] {
                assert_eq!(job.text, original.as_ref().map_or("", |(_, s)| s.as_str()));
                for section in &job.sections {
                    let text = &job.text[section.byte_range.clone()];
                    if text.contains("string") || text.contains("无效") || text == "name" {
                        assert_eq!(section.format.background, Color32::TRANSPARENT);
                    }
                }
            }
        }
        let new = &jobs[1].1;
        assert!(new.sections.iter().any(|section| {
            new.text[section.byte_range.clone()].contains("readEntry")
                && section.format.background == MODIFIED
        }));
    }
}
