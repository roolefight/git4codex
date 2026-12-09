use super::*;

#[derive(Clone, Debug)]
pub struct FileRevision {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub path: String,
}

pub fn file_history(root: &Path, file: &str) -> Result<Vec<FileRevision>> {
    checked_path(root, file)?;
    let text = run(
        root,
        &[
            "log",
            "--follow",
            "-100",
            "--date=short",
            "--format=%x1e%H%x00%an%x00%ad%x00%s%x00",
            "--name-status",
            "-z",
            "--",
            file,
        ],
    )?;
    let mut path = file.to_owned();
    let mut revisions = Vec::new();
    for record in text
        .split('\u{1e}')
        .filter(|record| !record.trim().is_empty())
    {
        let fields: Vec<_> = record.splitn(5, '\0').collect();
        if fields.len() != 5 {
            return Err(tr("文件历史格式无效。").into());
        }
        oid(fields[0])?;
        revisions.push(FileRevision {
            hash: fields[0].into(),
            author: fields[1].into(),
            date: fields[2].into(),
            subject: fields[3].into(),
            path: path.clone(),
        });
        let entries: Vec<_> = fields[4]
            .trim_start_matches(['\0', '\n'])
            .split('\0')
            .collect();
        let mut index = 0;
        while index + 1 < entries.len() {
            let status = entries[index].trim_start_matches('\n');
            if status.starts_with(['R', 'C']) {
                if index + 2 >= entries.len() {
                    return Err(tr("重命名历史格式无效。").into());
                }
                if entries[index + 2] == path {
                    path = entries[index + 1].into();
                }
                index += 3;
            } else {
                index += 2;
            }
        }
    }
    Ok(revisions)
}

#[derive(Clone, Debug)]
pub struct Annotation {
    pub hash: String,
    pub author: String,
    pub subject: String,
    pub line: usize,
    pub original_line: usize,
    pub path: String,
    pub text: String,
}

pub fn annotate(root: &Path, file: &str) -> Result<Vec<Annotation>> {
    checked_path(root, file)?;
    let text = run(root, &["blame", "--line-porcelain", "--", file])?;
    let mut lines = text.lines();
    let mut annotations = Vec::new();
    while let Some(header) = lines.next() {
        let columns: Vec<_> = header.split_whitespace().collect();
        if columns.len() < 3 {
            return Err(tr("Blame 头格式无效。").into());
        }
        oid(columns[0])?;
        let mut entry = Annotation {
            hash: columns[0].into(),
            author: String::new(),
            subject: String::new(),
            line: columns[2].parse().map_err(|_| tr("Blame 行号无效。"))?,
            original_line: columns[1].parse().map_err(|_| tr("Blame 原始行号无效。"))?,
            path: file.into(),
            text: String::new(),
        };
        for line in lines.by_ref() {
            if let Some(text) = line.strip_prefix('\t') {
                entry.text = text.into();
                break;
            }
            if let Some(author) = line.strip_prefix("author ") {
                entry.author = author.into();
            }
            if let Some(subject) = line.strip_prefix("summary ") {
                entry.subject = subject.into();
            }
            if let Some(path) = line.strip_prefix("filename ") {
                entry.path = path.into();
            }
        }
        annotations.push(entry);
        if annotations.len() > 20_000 {
            return Err(tr("Blame 超过 20,000 行，请按较小文件查看。").into());
        }
    }
    Ok(annotations)
}

#[derive(Clone, Debug)]
pub struct ConflictVersions {
    pub file: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub parts: Vec<conflict::Part>,
}

pub fn conflict_versions(root: &Path, file: &str) -> Result<ConflictVersions> {
    checked_path(root, file)?;
    let entries = run(root, &["ls-files", "--unmerged", "-z", "--", file])?;
    let mut versions = [None, None, None];
    for entry in entries.split('\0').filter(|entry| !entry.is_empty()) {
        let (meta, _) = entry.split_once('\t').ok_or(tr("冲突索引格式无效。"))?;
        let fields: Vec<_> = meta.split_whitespace().collect();
        if fields.len() != 3 {
            return Err(tr("冲突索引格式无效。").into());
        }
        let stage: usize = fields[2].parse().map_err(|_| tr("冲突阶段无效。"))?;
        if !(1..=3).contains(&stage) {
            return Err(tr("冲突阶段无效。").into());
        }
        oid(fields[1])?;
        let bytes = output(root, &["cat-file", "blob", fields[1]])?;
        if !bytes.0 {
            return Err(String::from_utf8_lossy(&bytes.1).into());
        }
        if bytes.1.len() > 2 * 1024 * 1024 || bytes.1.contains(&0) {
            return Err(tr("该冲突含二进制或超过 2 MiB 的文件，可按整个版本选择。").into());
        }
        versions[stage - 1] =
            Some(String::from_utf8(bytes.1).map_err(|_| tr("冲突文件不是 UTF-8 文本。"))?);
    }
    if versions.iter().all(Option::is_none) {
        return Err(tr("该文件没有未解决的冲突。").into());
    }
    let [base, ours, theirs] = versions;
    Ok(ConflictVersions {
        file: file.into(),
        base,
        ours,
        theirs,
        parts: conflict::working_text(root, file)
            .and_then(|text| conflict::parse(&text))
            .unwrap_or_default(),
    })
}
