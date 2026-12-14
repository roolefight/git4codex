use std::ops::Range;

pub fn align_lines(left: &[&str], right: &[&str]) -> Vec<(Option<usize>, Option<usize>)> {
    if (left.len() <= 1 && right.len() <= 1)
        || left.is_empty()
        || right.is_empty()
        || left.len() * right.len() > 4096
    {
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

#[derive(Debug, PartialEq)]
pub struct Change {
    pub range: Range<usize>,
    pub one_sided: bool,
}

// Compare whole identifiers first, then trim equal delimiters between anchors.
// Offsets are UTF-8 bytes, so the same ranges work for multi-line syntax tokens.
fn words(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        let single = matches!(c, '\u{3400}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}' | '\u{20000}'..='\u{323af}');
        if !single && (c.is_alphanumeric() || c == '_') {
            start.get_or_insert(i);
            continue;
        }
        if let Some(first) = start.take() {
            words.push(first..i);
        }
        if single {
            words.push(i..i + c.len_utf8());
        }
    }
    if let Some(first) = start {
        words.push(first..text.len());
    }
    words
}

pub fn changed_ranges(left: &str, right: &str) -> [Vec<Change>; 2] {
    let mut changes = [Vec::new(), Vec::new()];
    if left == right {
        return changes;
    }
    let a = words(left);
    let b = words(right);
    let mut previous = [0, 0];
    let mut gap = |old: Range<usize>, new: Range<usize>| {
        let mut x = previous[0]..old.start;
        let mut y = previous[1]..new.start;
        previous = [old.end, new.end];
        let same_delimiter = |(c, d): &(char, char)| c == d && !c.is_alphanumeric() && *c != '_';
        for (c, _) in left[x.clone()]
            .chars()
            .rev()
            .zip(right[y.clone()].chars().rev())
            .take_while(same_delimiter)
        {
            x.end -= c.len_utf8();
            y.end -= c.len_utf8();
        }
        for (c, _) in left[x.clone()]
            .chars()
            .zip(right[y.clone()].chars())
            .take_while(same_delimiter)
        {
            x.start += c.len_utf8();
            y.start += c.len_utf8();
        }
        // When only names change, preserve the operators between them.
        let old = &left[x.clone()];
        let new = &right[y.clone()];
        let delimiter = |c: char| !c.is_alphanumeric() && c != '_';
        if old.contains(delimiter) && new.contains(delimiter) {
            let a = words(old);
            let b = words(new);
            let separators_match = a.len() == b.len()
                && a.len() > 1
                && a.first().unwrap().start == 0
                && b.first().unwrap().start == 0
                && a.last().unwrap().end == old.len()
                && b.last().unwrap().end == new.len()
                && a.windows(2)
                    .zip(b.windows(2))
                    .all(|(p, q)| old[p[0].end..p[1].start] == new[q[0].end..q[1].start]);
            if separators_match {
                for (side, spans, base) in [(0, a, x.start), (1, b, y.start)] {
                    changes[side].extend(spans.into_iter().map(|range| Change {
                        range: base + range.start..base + range.end,
                        one_sided: false,
                    }));
                }
                return;
            }
        }
        let one_sided = x.is_empty() || y.is_empty();
        for (side, range) in [x, y].into_iter().enumerate() {
            if !range.is_empty() {
                changes[side].push(Change { range, one_sided });
            }
        }
    };

    // Preserve long common tails when several source lines became one.
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| left[(*x).clone()] == right[(*y).clone()])
        .count();
    let (n, m) = (a.len() - suffix, b.len() - suffix);
    // For small edits, allow the matcher to skip an identical keyword on
    // an earlier deleted line. Trimming it first would split "const body".
    let prefix = if n * m > 65_536 {
        a[..n]
            .iter()
            .zip(&b[..m])
            .take_while(|(x, y)| left[(*x).clone()] == right[(*y).clone()])
            .count()
    } else {
        0
    };
    for i in 0..prefix {
        gap(a[i].clone(), b[i].clone());
    }
    let (n, m) = (n - prefix, m - prefix);
    if n > 0 && m > 0 && n * m <= 65_536 {
        let stride = m + 1;
        let mut scores = vec![0u16; (n + 1) * stride];
        for i in (0..n).rev() {
            let word = &left[a[prefix + i].clone()];
            for j in (0..m).rev() {
                let k = i * stride + j;
                scores[k] = if word == &right[b[prefix + j].clone()] {
                    1 + scores[k + stride + 1]
                } else {
                    scores[k + stride].max(scores[k + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            let k = i * stride + j;
            // Prefer the later occurrence of repeated keywords before an
            // unchanged suffix, e.g. two consecutive "const" declarations.
            if scores[k] == scores[k + stride] {
                i += 1;
            } else if scores[k] == scores[k + 1] {
                j += 1;
            } else {
                gap(a[prefix + i].clone(), b[prefix + j].clone());
                i += 1;
                j += 1;
            }
        }
    }
    for i in (1..=suffix).rev() {
        gap(a[a.len() - i].clone(), b[b.len() - i].clone());
    }
    gap(left.len()..left.len(), right.len()..right.len());
    changes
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
    fn fragments<'a>(left: &'a str, right: &'a str) -> [Vec<&'a str>; 2] {
        let [a, b] = changed_ranges(left, right);
        [
            a.into_iter().map(|r| &left[r.range]).collect(),
            b.into_iter().map(|r| &right[r.range]).collect(),
        ]
    }

    #[test]
    fn highlights_separate_words_without_splitting_identifiers_or_unicode() {
        let left = "名称 = old + value + 10;";
        let right = "名称 = new + value + 20;";
        assert_eq!(
            fragments(left, right),
            [vec!["old", "10"], vec!["new", "20"]]
        );
        assert_eq!(fragments("甲", "甲乙"), [vec![], vec!["乙"]]);
        assert_eq!(fragments("same", "same"), [Vec::<&str>::new(), vec![]]);
        let large = "甲".repeat(2000);
        assert_eq!(
            changed_ranges(&large, &"乙".repeat(2000))[0][0].range,
            0..6000
        );
        assert_eq!(
            fragments("const response = request(id)", "const body = readEntry(id)"),
            [vec!["response", "request"], vec!["body", "readEntry"]]
        );
    }

    #[test]
    fn retains_multiline_guard_and_distinguishes_deletions_from_replacements() {
        let old = "if (!entry || typeof entry !== 'object' || entry.id !== id\n    || typeof entry.name !== 'string') {";
        let new = "if (entry?.id !== id || typeof entry.name !== 'string') {";
        let [a, b] = fragments(old, new);
        assert!(
            a.iter()
                .all(|part| !part.contains("name") && !part.contains("string"))
        );
        assert_eq!(b, ["?"]);
        let [a, b] = changed_ranges("return entry.name", "return entry?.name");
        assert!(a.is_empty());
        assert!(b[0].one_sided);
        assert_eq!(fragments("a && b", "a || b"), [vec!["&&"], vec!["||"]]);
        let left = "  const answer = query()\n  if (!answer) return\n  const body = parse(answer)";
        let right = "  const body = read()";
        let [a, _] = fragments(left, right);
        assert_eq!(a[0], "  const answer = query()\n  if (!answer) return\n");
    }
}
