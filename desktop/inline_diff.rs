use std::ops::Range;

pub fn align_lines(left: &[&str], right: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
    if left.is_empty() || right.is_empty() || left.len() * right.len() > 4096 {
        return (0..left.len().max(right.len()))
            .map(|index| {
                (
                    (index < left.len()).then_some(index),
                    (index < right.len()).then_some(index),
                )
            })
            .collect();
    }
    fn words<'a>(text: &&'a str) -> std::collections::BTreeSet<&'a str> {
        text.split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|part| !part.is_empty())
            .collect::<std::collections::BTreeSet<_>>()
    }
    let a: Vec<_> = left.iter().map(words).collect();
    let b: Vec<_> = right.iter().map(words).collect();
    let stride = right.len() + 1;
    let mut costs = vec![0usize; (left.len() + 1) * stride];
    let mut steps = vec![0u8; costs.len()];
    for i in (0..=left.len()).rev() {
        for j in (0..=right.len()).rev() {
            if i == left.len() {
                costs[i * stride + j] = (right.len() - j) * 600;
                steps[i * stride + j] = 2;
                continue;
            }
            if j == right.len() {
                costs[i * stride + j] = (left.len() - i) * 600;
                steps[i * stride + j] = 1;
                continue;
            }
            let similarity = if left[i] == right[j] {
                1000
            } else {
                let count = a[i].len() + b[j].len();
                if count == 0 {
                    0
                } else {
                    2000 * a[i].intersection(&b[j]).count() / count
                }
            };
            let candidates = [
                (costs[(i + 1) * stride + j + 1] + 1000 - similarity, 0),
                (costs[(i + 1) * stride + j] + 600, 1),
                (costs[i * stride + j + 1] + 600, 2),
            ];
            let (cost, step) = *candidates.iter().min_by_key(|(cost, _)| *cost).unwrap();
            costs[i * stride + j] = cost;
            steps[i * stride + j] = step;
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < left.len() || j < right.len() {
        match steps[i * stride + j] {
            0 => {
                pairs.push((Some(i), Some(j)));
                i += 1;
                j += 1;
            }
            1 => {
                pairs.push((Some(i), None));
                i += 1;
            }
            _ => {
                pairs.push((None, Some(j)));
                j += 1;
            }
        }
    }
    pairs
}

// Find unchanged characters inside a modified line. Large replacements use the
// exact common prefix/suffix, bounding both memory and comparison work.
pub fn changed_ranges(left: &str, right: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let a: Vec<_> = left.char_indices().collect();
    let b: Vec<_> = right.char_indices().collect();
    let prefix = a.iter().zip(&b).take_while(|(a, b)| a.1 == b.1).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(a, b)| a.1 == b.1)
        .count();
    let a_end = a.len() - suffix;
    let b_end = b.len() - suffix;
    let mut a_changed = vec![false; a.len()];
    let mut b_changed = vec![false; b.len()];
    a_changed[prefix..a_end].fill(true);
    b_changed[prefix..b_end].fill(true);
    let (n, m) = (a_end - prefix, b_end - prefix);
    if n * m <= 65_536 && n > 0 && m > 0 {
        let mut lengths = vec![0u16; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                lengths[i * (m + 1) + j] = if a[prefix + i].1 == b[prefix + j].1 {
                    1 + lengths[(i + 1) * (m + 1) + j + 1]
                } else {
                    lengths[(i + 1) * (m + 1) + j].max(lengths[i * (m + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if a[prefix + i].1 == b[prefix + j].1 {
                a_changed[prefix + i] = false;
                b_changed[prefix + j] = false;
                i += 1;
                j += 1;
            } else if lengths[(i + 1) * (m + 1) + j] >= lengths[i * (m + 1) + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    fn ranges(chars: &[(usize, char)], changed: &[bool], length: usize) -> Vec<Range<usize>> {
        let mut ranges = Vec::new();
        let mut start = None;
        for index in 0..=chars.len() {
            let offset = chars.get(index).map_or(length, |entry| entry.0);
            if changed.get(index) == Some(&true) {
                if start.is_none() {
                    start = Some(offset);
                }
            } else if let Some(start) = start.take() {
                ranges.push(start..offset);
            }
        }
        ranges
    }
    (
        ranges(&a, &a_changed, left.len()),
        ranges(&b, &b_changed, right.len()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inserted_comment_does_not_displace_matching_code() {
        assert_eq!(
            align_lines(
                &["return project.directory;"],
                &[
                    "// Keep selected worktree separate.",
                    "return { path: project.directory, id: project.id };"
                ]
            ),
            vec![(None, Some(0)), (Some(0), Some(1))]
        );
        assert_eq!(
            align_lines(&["a", "b"], &[]),
            vec![(Some(0), None), (Some(1), None)]
        );
    }
    #[test]
    fn highlights_separate_edits_without_splitting_unicode() {
        let left = "名称 = old + value + 10;";
        let right = "名称 = new + value + 20;";
        let (a, b) = changed_ranges(left, right);
        assert_eq!(
            a.iter().map(|r| &left[r.clone()]).collect::<Vec<_>>(),
            ["old", "1"]
        );
        assert_eq!(
            b.iter().map(|r| &right[r.clone()]).collect::<Vec<_>>(),
            ["new", "2"]
        );
        assert_eq!(changed_ranges("甲", "甲乙"), (vec![], vec![3..6]));
        assert_eq!(changed_ranges("same", "same"), (vec![], vec![]));
        let large = "甲".repeat(2000);
        assert_eq!(
            changed_ranges(&large, &"乙".repeat(2000)),
            (vec![0..6000], vec![0..6000])
        );
    }
}
