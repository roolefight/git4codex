use super::*;
use std::collections::BTreeSet;

/// A changed line in the reviewed patch: true = old/deleted, false = new/added.
pub type Line = (bool, usize);

pub fn apply(
    root: &Path,
    state: &Snapshot,
    file: &str,
    lines: &BTreeSet<Line>,
    unstage: bool,
) -> Result<()> {
    let path = checked_path(root, file)?;
    let change = state
        .changes
        .iter()
        .find(|change| change.path == file)
        .ok_or(tr("文件已不在改动列表。"))?;
    if lines.is_empty() || change.conflict() || change.old.is_some() {
        return Err(tr("Select changed lines in a regular text file.").into());
    }
    if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(tr("Select changed lines in a regular text file.").into());
    }
    let patch = if change.index == '?' {
        // --no-index returns 1 when files differ. Its patch preserves CRLF and
        // the no-newline marker, unlike synthesizing a diff from str::lines().
        let (_, bytes) = output(
            root,
            &[
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--unified=12",
                "--",
                "/dev/null",
                file,
            ],
        )?;
        String::from_utf8(bytes).map_err(|_| tr("Select changed lines in a regular text file."))?
    } else {
        diff(root, file, unstage, None)?
    };
    let (body, all_selected) = selected_patch(&patch, lines, unstage)?;
    let missing_base = if unstage {
        change.index == 'D'
    } else {
        change.index == '?'
    };
    let remove_file = all_selected
        && if unstage {
            change.index == 'A'
        } else {
            change.work == 'D'
        };
    let mode = if missing_base && !unstage {
        "100644".to_owned()
    } else {
        let record = if missing_base {
            run(root, &["ls-tree", "HEAD", "--", file])?
        } else {
            run(root, &["ls-files", "--stage", "--", file])?
        };
        record.split_whitespace().next().unwrap_or("").to_owned()
    };
    if !matches!(mode.as_str(), "100644" | "100755") {
        return Err(tr("Select changed lines in a regular text file.").into());
    }
    // Quote names with Git's C-style escapes; user paths never become options.
    let old = serde_json::to_string(&format!("a/{file}")).map_err(|e| e.to_string())?;
    let new = serde_json::to_string(&format!("b/{file}")).map_err(|e| e.to_string())?;
    let metadata = if missing_base {
        format!("new file mode {mode}\n")
    } else if remove_file {
        format!("deleted file mode {mode}\n")
    } else {
        String::new()
    };
    let selected = format!(
        "diff --git {old} {new}\n{metadata}--- {}\n+++ {}\n{body}",
        if missing_base { "/dev/null" } else { &old },
        if remove_file { "/dev/null" } else { &new }
    );
    for check in [true, false] {
        let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
        if check {
            args.push("--check");
        }
        args.push("-");
        let (success, output) = output_with_input(root, &args, Some(selected.as_bytes()))?;
        if !success {
            return Err(String::from_utf8_lossy(&output).into_owned());
        }
    }
    Ok(())
}

fn selected_patch(
    patch: &str,
    selection: &BTreeSet<Line>,
    reverse: bool,
) -> Result<(String, bool)> {
    let error = || tr("The selected lines no longer match the diff. Reload the file.").to_owned();
    let mut output = String::new();
    let mut found = BTreeSet::new();
    let mut all = BTreeSet::new();
    let mut delta = 0isize;
    let mut input = patch.split_inclusive('\n').peekable();
    while let Some(header) = input.next() {
        if !header.starts_with("@@ ") {
            continue;
        }
        let fields: Vec<_> = header.split_whitespace().collect();
        let coordinates = |field: Option<&&str>| -> Result<(usize, usize)> {
            let field = field.and_then(|value| value.get(1..)).ok_or_else(error)?;
            let (line, count) = field.split_once(',').unwrap_or((field, "1"));
            Ok((
                line.parse().map_err(|_| error())?,
                count.parse().map_err(|_| error())?,
            ))
        };
        let (mut old, old_count) = coordinates(fields.get(1))?;
        let (mut new, new_count) = coordinates(fields.get(2))?;
        let start = if reverse { new } else { old };
        let expected = if reverse { new_count } else { old_count };
        let mut body = String::new();
        let (mut before, mut after) = (0, 0);
        let mut included = false;
        let mut emitted = false;
        while input
            .peek()
            .is_some_and(|line| !line.starts_with("@@ ") && !line.starts_with("diff --git "))
        {
            let line = input.next().unwrap();
            let prefix = line.as_bytes().first().copied().ok_or_else(error)?;
            if prefix == b'\\' {
                if emitted {
                    body.push_str(line);
                }
                continue;
            }
            let key = match prefix {
                b'-' => Some((true, old)),
                b'+' => Some((false, new)),
                b' ' => None,
                _ => return Err(error()),
            };
            if let Some(key) = key {
                all.insert(key);
            }
            let selected = key.is_some_and(|key| selection.contains(&key));
            if selected {
                found.insert(key.unwrap());
                included = true;
            }
            let emit = match (prefix, selected, reverse) {
                (b' ', _, _) => Some(' '),
                (b'-', true, false) | (b'+', true, true) => Some('-'),
                (b'+', true, false) | (b'-', true, true) => Some('+'),
                (b'-', false, false) | (b'+', false, true) => Some(' '),
                _ => None,
            };
            emitted = emit.is_some();
            if let Some(prefix) = emit {
                before += usize::from(prefix != '+');
                after += usize::from(prefix != '-');
                body.push(prefix);
                body.push_str(&line[1..]);
            }
            old += usize::from(prefix != b'+');
            new += usize::from(prefix != b'-');
        }
        if before != expected {
            return Err(error());
        }
        if included {
            let destination = start as isize
                + delta
                + if before == 0 {
                    1
                } else if after == 0 {
                    -1
                } else {
                    0
                };
            if destination < 0 {
                return Err(error());
            }
            output.push_str(&format!(
                "@@ -{start},{before} +{destination},{after} @@\n{body}"
            ));
            delta += after as isize - before as isize;
        }
    }
    if found != *selection || found.is_empty() {
        return Err(error());
    }
    Ok((output, found == all))
}
