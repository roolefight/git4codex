use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Yours,
    Theirs,
    Both,
}

#[derive(Clone, Debug)]
pub enum Part {
    Text(String),
    Conflict {
        yours: String,
        base: Option<String>,
        theirs: String,
    },
}

pub fn parse(text: &str) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let size = line.bytes().take_while(|byte| *byte == b'<').count();
        if size < 7 || !line[size..].starts_with([' ', '\r', '\n']) {
            plain.push_str(line);
            continue;
        }
        if !plain.is_empty() {
            parts.push(Part::Text(std::mem::take(&mut plain)));
        }
        let separator = "=".repeat(size);
        let ancestor = "|".repeat(size);
        let ending = ">".repeat(size);
        let opening = "<".repeat(size);
        let mut ours = String::new();
        let mut base = None;
        let mut theirs = String::new();
        let mut stage = 0;
        let mut closed = false;
        for line in lines.by_ref() {
            let marker = line.trim_end_matches(['\r', '\n']);
            if marker == separator && stage < 2 {
                stage = 2;
            } else if marker.starts_with(&ancestor) && stage == 0 {
                stage = 1;
                base = Some(String::new());
            } else if marker.starts_with(&ending) && stage == 2 {
                closed = true;
                break;
            } else if marker.starts_with(&opening)
                || marker == separator
                || marker.starts_with(&ending)
            {
                return Err(tr("冲突标记嵌套或不完整，请在外部处理此文件。").into());
            } else if stage == 0 {
                ours.push_str(line);
            } else if stage == 1 {
                base.as_mut().unwrap().push_str(line);
            } else {
                theirs.push_str(line);
            }
        }
        if !closed {
            return Err(tr("冲突标记不完整，请在外部处理此文件。").into());
        }
        parts.push(Part::Conflict {
            yours: ours,
            base,
            theirs,
        });
    }
    if !plain.is_empty() {
        parts.push(Part::Text(plain));
    }
    Ok(parts)
}

pub fn render(parts: &[Part], choices: &[Choice]) -> Result<String> {
    let count = parts
        .iter()
        .filter(|part| matches!(part, Part::Conflict { .. }))
        .count();
    if count == 0 || choices.len() != count {
        return Err(tr("请为每个冲突块选择处理方式。").into());
    }
    let mut result = String::new();
    let mut decisions = choices.iter();
    for part in parts {
        match part {
            Part::Text(text) => result.push_str(text),
            Part::Conflict { yours, theirs, .. } => match decisions.next().unwrap() {
                Choice::Yours => result.push_str(yours),
                Choice::Theirs => result.push_str(theirs),
                Choice::Both => {
                    result.push_str(yours);
                    result.push_str(theirs);
                }
            },
        }
    }
    Ok(result)
}

pub fn working_text(root: &Path, file: &str) -> Result<String> {
    checked_path(root, file)?;
    let path = root.join(file);
    let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(tr("按块解决冲突只支持普通文本文件。").into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|error| error.to_string())?
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 || bytes.contains(&0) {
        return Err(tr("文件不是可预览的小型文本，请按整个版本处理。").into());
    }
    String::from_utf8(bytes).map_err(|_| tr("冲突文件不是 UTF-8 文本。").into())
}

pub(super) fn resolve(root: &Path, state: &Snapshot, file: &str, choices: &[Choice]) -> Result<()> {
    if !state
        .changes
        .iter()
        .any(|change| change.path == file && change.conflict())
    {
        return Err(tr("该文件没有未解决冲突。").into());
    }
    let source = working_text(root, file)?;
    let content = render(&parse(&source)?, choices)?;
    let path = root.join(file);
    let permissions = fs::metadata(&path)
        .map_err(|error| error.to_string())?
        .permissions();
    if permissions.readonly() {
        return Err(tr("冲突文件为只读，尚未修改。").into());
    }
    let mut temporary = tempfile::NamedTempFile::new_in(path.parent().ok_or(tr("文件路径无效。"))?)
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(content.as_bytes())
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .set_permissions(permissions)
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    if working_text(root, file)? != source {
        return Err(tr("文件已被外部修改，请重新查看冲突。").into());
    }
    temporary
        .persist(&path)
        .map_err(|error| error.to_string())?;
    run(root, &["add", "--", file]).map_err(|error| {
        tf(
            "已保存合并结果，但暂存未完成；文件保留在工作区。{error}",
            &[("error", format!("{}", error))],
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_choices_preserve_context_crlf_and_diff3_base() {
        let text = "开始\r\n<<<<<<< ours\r\n本地\r\n||||||| base\r\n原文\r\n=======\r\n传入\r\n>>>>>>> theirs\r\n已手工解决的内容\r\n<<<<<<< ours\r\nA\r\n=======\r\nB\r\n>>>>>>> theirs\r\n末尾";
        let parts = parse(text).unwrap();
        assert_eq!(
            render(&parts, &[Choice::Both, Choice::Theirs]).unwrap(),
            "开始\r\n本地\r\n传入\r\n已手工解决的内容\r\nB\r\n末尾"
        );
        assert!(render(&parts, &[Choice::Yours]).is_err());
        assert!(parse("<<<<<<< ours\ntext\n=======\nother").is_err());
        assert!(parse("<<<<<<< ours\n<<<<<<< nested\n=======\n>>>>>>> end\n").is_err());
    }
}
