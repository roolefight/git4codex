use super::*;

pub(super) fn lines(
    file: &str,
    rows: &[DiffRow],
    syntaxes: &SyntaxSet,
    theme: &Theme,
) -> Vec<(egui::text::LayoutJob, egui::text::LayoutJob)> {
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
        changes: &[std::ops::Range<usize>],
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        if let Some((number, text)) = text {
            job.append(
                &format!("{number:>5}  "),
                0.0,
                egui::TextFormat {
                    font_id: FontId::monospace(14.0),
                    color: MUTED,
                    ..Default::default()
                },
            );
            let source = format!("{text}\n");
            if let Ok(tokens) = parser.highlight_line(&source, syntax) {
                let mut offset = 0;
                for (style, token) in tokens {
                    let token = token.trim_end_matches('\n');
                    let end = offset + token.len();
                    let boundaries: BTreeSet<_> = [offset, end]
                        .into_iter()
                        .chain(
                            changes
                                .iter()
                                .flat_map(|range| [range.start, range.end])
                                .filter(|boundary| *boundary > offset && *boundary < end),
                        )
                        .collect();
                    let boundaries: Vec<_> = boundaries.into_iter().collect();
                    for pair in boundaries.windows(2) {
                        job.append(
                            &token[pair[0] - offset..pair[1] - offset],
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::monospace(14.0),
                                color: Color32::from_rgb(
                                    style.foreground.r,
                                    style.foreground.g,
                                    style.foreground.b,
                                ),
                                background: if changes.iter().any(|range| range.contains(&pair[0]))
                                {
                                    MODIFIED
                                } else {
                                    Color32::TRANSPARENT
                                },
                                ..Default::default()
                            },
                        );
                    }
                    offset = end;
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
    rows.iter()
        .map(|r| {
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
                return Default::default();
            }
            if r.kind == '@' {
                left = HighlightLines::new(syntax, theme);
                right = HighlightLines::new(syntax, theme);
                return Default::default();
            }
            let changes = if r.kind == 'M' {
                crate::inline_diff::changed_ranges(
                    &r.left.as_ref().unwrap().1,
                    &r.right.as_ref().unwrap().1,
                )
            } else {
                (Vec::new(), Vec::new())
            };
            (
                line(r.left.as_ref(), &mut left, syntaxes, &changes.0),
                line(r.right.as_ref(), &mut right, syntaxes, &changes.1),
            )
        })
        .collect()
}
