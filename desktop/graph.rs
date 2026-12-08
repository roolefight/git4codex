use crate::git::Commit;
use eframe::egui::{self, Color32};

#[derive(Default)]
pub struct Row {
    pub column: usize,
    pub width: usize,
    // Each edge joins the incoming lane to the outgoing lane through this row.
    pub edges: Vec<(usize, usize, bool)>,
    pub incoming: bool,
}
pub fn layout(commits: &[Commit]) -> Vec<Row> {
    let mut lanes: Vec<String> = Vec::new();
    let visible: std::collections::HashSet<_> =
        commits.iter().map(|commit| commit.hash.as_str()).collect();
    commits
        .iter()
        .map(|commit| {
            let incoming = lanes.iter().any(|h| h == &commit.hash);
            let column = lanes
                .iter()
                .position(|h| h == &commit.hash)
                .unwrap_or_else(|| {
                    lanes.push(commit.hash.clone());
                    lanes.len() - 1
                });
            let previous = lanes.clone();
            lanes.remove(column);
            let parents: Vec<_> = commit
                .parents
                .split_whitespace()
                .filter(|parent| visible.contains(parent))
                .collect();
            for (offset, parent) in parents.iter().enumerate() {
                if !lanes.iter().any(|h| h == parent) {
                    lanes.insert((column + offset).min(lanes.len()), (*parent).into());
                }
            }
            let mut edges = Vec::new();
            for (from, hash) in previous.iter().enumerate().filter(|(i, _)| *i != column) {
                if let Some(to) = lanes.iter().position(|h| h == hash) {
                    edges.push((from, to, false));
                }
            }
            for parent in parents {
                if let Some(to) = lanes.iter().position(|h| h == parent) {
                    edges.push((column, to, true));
                }
            }
            Row {
                column,
                width: previous.len().max(lanes.len()),
                edges,
                incoming,
            }
        })
        .collect()
}
pub fn draw(ui: &mut egui::Ui, row: &Row, width: usize) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2((width.max(1) * 14 + 12) as f32, 22.0),
        egui::Sense::hover(),
    );
    let point = |lane: usize, y: f32| egui::pos2(rect.left() + 10.0 + lane as f32 * 14.0, y);
    let colors = [
        Color32::from_rgb(86, 168, 245),
        Color32::from_rgb(106, 171, 115),
        Color32::from_rgb(207, 142, 109),
        Color32::from_rgb(179, 133, 210),
        Color32::from_rgb(42, 172, 184),
    ];
    for &(from, to, branch) in &row.edges {
        let stroke = egui::Stroke::new(1.6, colors[from % colors.len()]);
        ui.painter().line_segment(
            [
                point(
                    from,
                    if branch {
                        rect.center().y
                    } else {
                        rect.top() - 2.0
                    },
                ),
                point(to, rect.bottom() + 2.0),
            ],
            stroke,
        );
    }
    let color = colors[row.column % colors.len()];
    if row.incoming {
        ui.painter().line_segment(
            [
                point(row.column, rect.top() - 2.0),
                point(row.column, rect.center().y),
            ],
            egui::Stroke::new(1.6, color),
        );
    }
    ui.painter()
        .circle_filled(point(row.column, rect.center().y), 3.6, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merge_splits_and_parent_lanes_converge() {
        let commits: Vec<_> = [
            ("merge", "left right"),
            ("left", "base"),
            ("right", "base"),
            ("base", ""),
        ]
        .into_iter()
        .map(|(hash, parents)| Commit {
            hash: hash.into(),
            parents: parents.into(),
            subject: String::new(),
            author: String::new(),
            date: String::new(),
            refs: String::new(),
        })
        .collect();
        let rows = layout(&commits);
        assert_eq!(rows[0].edges, vec![(0, 0, true), (0, 1, true)]);
        assert_eq!(rows[2].column, 1);
        assert!(rows[2].edges.contains(&(1, 0, true)));
        assert_eq!(rows[3].column, 0);
        assert!(rows[3].edges.is_empty());
    }
}
