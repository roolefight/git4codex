// Git command semantics are ported by behavior from git4idea; see docs/desktop.md.
use crate::i18n::{tf, tr};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, String>;
#[path = "conflict.rs"]
pub mod conflict;
#[path = "operations.rs"]
mod operations;
pub use operations::{Advanced, ResetMode, advanced, compare, setup};
#[path = "diff_preview.rs"]
pub mod diff_preview;
#[path = "file_history.rs"]
mod file_history;
#[path = "partial.rs"]
pub mod partial;
#[path = "rebase.rs"]
pub mod rebase;
pub use file_history::{
    Annotation, ConflictVersions, FileRevision, annotate, conflict_versions, file_history,
};
const OUTPUT_LIMIT: u64 = 8 * 1024 * 1024;

fn output(root: &Path, args: &[&str]) -> Result<(bool, Vec<u8>)> {
    output_with_input(root, args, None)
}

fn output_with_input(root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<(bool, Vec<u8>)> {
    output_cancellable(root, args, input, &|| false)
}

// Git for Windows explicitly supports launching mingw64/bin/git.exe by
// absolute path (https://gitforwindows.org/git-wrapper.html). Only use the
// standard installation when its cmd launcher is the first Git on PATH.
// Keep custom launchers, portable installs and all writes on their usual path.
#[cfg(windows)]
fn windows_diff_git() -> Option<PathBuf> {
    let installation = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Git");
    if !installation.is_absolute() {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    let first = std::env::split_paths(&path)
        .map(|dir| dir.join("git.exe"))
        .find(|file| file.is_file())?;
    let wrapper = installation.join("cmd").join("git.exe");
    if !first.as_os_str().eq_ignore_ascii_case(wrapper.as_os_str()) {
        return None;
    }
    let binary = installation.join("mingw64").join("bin").join("git.exe");
    binary.is_file().then_some(binary)
}

fn output_cancellable(
    root: &Path,
    args: &[&str],
    input: Option<&[u8]>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(bool, Vec<u8>)> {
    if cancelled() {
        return Err("Diff request superseded".into());
    }
    let diff_read = input.is_none()
        && matches!(args.first().copied(), Some("diff" | "show" | "ls-files"));
    let program = Path::new("git");
    #[cfg(windows)]
    let program = if diff_read {
        static DIFF_GIT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        DIFF_GIT
            .get_or_init(windows_diff_git)
            .as_deref()
            .unwrap_or(program)
    } else {
        program
    };
    let mut command = Command::new(program);
    command
        .current_dir(root)
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "-c",
            "core.quotepath=false",
            "-c",
            "color.ui=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Do not inherit repository-selection variables from a parent terminal.
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_SEQUENCE_EDITOR",
        "GIT_EDITOR",
    ] {
        command.env_remove(key);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .spawn()
        .map_err(|e| tf("无法启动系统 Git：{e}", &[("e", format!("{}", e))]))?;
    fn reader(stream: impl Read + Send + 'static) -> mpsc::Receiver<Result<Vec<u8>>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stream
                .take(OUTPUT_LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())
                .and_then(|_| {
                    if bytes.len() as u64 > OUTPUT_LIMIT {
                        Err(tr("结果超过 8 MiB，请缩小查看范围。").into())
                    } else {
                        Ok(bytes)
                    }
                });
            let _ = tx.send(result);
        });
        rx
    }
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let input_result = input.map(|bytes| {
        let mut stdin = child.stdin.take().expect("piped Git stdin");
        let bytes = bytes.to_vec();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(stdin.write_all(&bytes).map_err(|e| e.to_string()));
        });
        rx
    });
    let started = Instant::now();
    let status = loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Diff request superseded".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
        if started.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(tr("Git 操作超时；可能已完成部分操作，请刷新检查。").into());
        }
        // Keep superseded preview reads interruptible without busy waiting.
        let poll_ms = if diff_read { 5 } else { 20 };
        thread::sleep(Duration::from_millis(poll_ms));
    };
    let out = stdout
        .recv_timeout(Duration::from_secs(2))
        .map_err(|e| e.to_string())??;
    let err = stderr
        .recv_timeout(Duration::from_secs(2))
        .map_err(|e| e.to_string())??;
    if status.success() {
        if let Some(result) = input_result {
            result
                .recv_timeout(Duration::from_secs(2))
                .map_err(|e| e.to_string())??;
        }
    }
    let result = if status.success() {
        out
    } else {
        [err, out].concat()
    };
    Ok((status.success(), result))
}

pub fn run(root: &Path, args: &[&str]) -> Result<String> {
    let (success, bytes) = output(root, args)?;
    let text =
        String::from_utf8(bytes).map_err(|_| tr("路径或 Git 输出不是 UTF-8，未执行后续操作。"))?;
    if success {
        Ok(text)
    } else {
        Err(text.trim().to_owned())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Change {
    pub path: String,
    pub old: Option<String>,
    pub index: char,
    pub work: char,
}
impl Change {
    pub fn conflict(&self) -> bool {
        self.index == 'U'
            || self.work == 'U'
            || matches!((self.index, self.work), ('A', 'A') | ('D', 'D'))
    }
    pub fn staged(&self) -> bool {
        !self.conflict() && self.index != ' ' && self.index != '?'
    }
    pub fn unstaged(&self) -> bool {
        !self.conflict() && self.work != ' '
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub root: PathBuf,
    pub branch: String,
    pub head: String,
    pub upstream: String,
    pub version: String,
    pub references_version: String,
    pub changes: Vec<Change>,
    pub branches: Vec<String>,
    pub local_branches: Vec<String>,
    pub remotes: Vec<String>,
    pub stashes: Vec<(String, String, String)>,
    pub operation: bool,
}

pub fn open(directory: &Path) -> Result<Snapshot> {
    let root = run(directory, &["rev-parse", "--show-toplevel"])?;
    snapshot(Path::new(root.trim()))
}

pub fn open_with_previews(directory: &Path, previews: &diff_preview::Previews) -> Result<Snapshot> {
    let root = run(directory, &["rev-parse", "--show-toplevel"])?;
    // Prepare file previews while status, references and safety fingerprints
    // load, so the first visible file selection does not pay another Git launch.
    previews.warm_all(Path::new(root.trim()));
    snapshot(Path::new(root.trim()))
}

pub fn snapshot(root: &Path) -> Result<Snapshot> {
    // Porcelain v2 returns HEAD, branch and upstream with the changed files.
    // The remaining independent reads run in three bounded tasks; do not pay
    // ten serial Windows process launches before the Commit panel can appear.
    let (raw, refs, stash, remotes, paths) = thread::scope(|scope| -> Result<_> {
        let references = scope.spawn(|| run(root, &[
            "for-each-ref", "--format=%(refname)%09%(objectname)",
            "refs/heads", "refs/remotes",
        ]));
        let auxiliary = scope.spawn(|| -> Result<_> {
            Ok((run(root, &["stash", "list", "--format=%gd%x09%H%x09%gs"])?,
                run(root, &["remote"])?))
        });
        let paths = scope.spawn(|| run(root, &[
            "rev-parse", "--absolute-git-dir", "--git-path", "index",
        ]));
        let raw = run(root, &[
            "status", "--porcelain=v2", "--branch", "--no-ahead-behind", "-z",
            "--untracked-files=all", "--ignore-submodules=none",
        ])?;
        let refs = references.join().map_err(|_| "Git reference reader failed")??;
        let (stash, remotes) = auxiliary.join().map_err(|_| "Git metadata reader failed")??;
        let paths = paths.join().map_err(|_| "Git path reader failed")??;
        Ok((raw, refs, stash, remotes, paths))
    })?;
    let mut entries = raw.split('\0').filter(|s| !s.is_empty());
    let mut changes = Vec::new();
    let mut head = String::new();
    let mut branch = String::new();
    let mut upstream = String::new();
    while let Some(record) = entries.next() {
        if let Some(value) = record.strip_prefix("# branch.oid ") {
            head = if value == "(initial)" { String::new() } else { value.into() };
            continue;
        }
        if let Some(value) = record.strip_prefix("# branch.head ") {
            branch = if value == "(detached)" { "(detached HEAD)".into() } else { value.into() };
            continue;
        }
        if let Some(value) = record.strip_prefix("# branch.upstream ") {
            upstream = value.into();
            continue;
        }
        if record.starts_with("# ") { continue; }
        if let Some(path) = record.strip_prefix("? ") {
            changes.push(Change { path: path.into(), old: None, index: '?', work: '?' });
            continue;
        }
        let fields = match record.as_bytes().first() {
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            _ => return Err(tr("Git 状态格式不完整。").into()),
        };
        // splitn keeps spaces, tabs and newlines in the path verbatim. Renames
        // carry their original path as the next NUL-delimited record.
        let parts: Vec<_> = record.splitn(fields, ' ').collect();
        if parts.len() != fields || parts[1].len() != 2 || parts[fields - 1].is_empty() {
            return Err(tr("Git 状态格式不完整。").into());
        }
        let status = parts[1].replace('.', " ");
        let old = if record.starts_with("2 ") {
            Some(entries.next().ok_or(tr("Git 状态格式不完整。"))?.to_owned())
        } else { None };
        changes.push(Change {
            path: parts[fields - 1].to_owned(),
            old,
            index: status.as_bytes()[0] as char,
            work: status.as_bytes()[1] as char,
        });
    }
    if branch.is_empty() { return Err(tr("Git 状态格式不完整。").into()); }
    let mut paths = paths.lines();
    let git_dir = paths.next().ok_or(tr("Git 状态格式不完整。"))?;
    let index = paths.next().ok_or(tr("Git 状态格式不完整。"))?;
    let operation = [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
    ]
    .iter()
    .any(|p| Path::new(git_dir.trim()).join(p).exists());
    let mut hash = Sha256::new();
    for item in [&raw, &head, &branch, &refs, &stash] {
        hash.update(item.as_bytes());
        hash.update([0]);
    }
    // Hash the index and changed files as streams. Generating binary patches here
    // would allocate in proportion to repository changes and reject large binaries.
    let index = root.join(index.trim());
    if index.is_file() {
        hash_file(&index, &mut hash)?;
    }
    let canonical_root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    for change in &changes {
        hash.update(change.path.as_bytes());
        let file = checked_path_in(root, &canonical_root, &change.path)?;
        let metadata = match fs::symlink_metadata(&file) {
            Ok(value) => value,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                hash.update(b"missing");
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        if metadata.file_type().is_symlink() {
            hash.update(
                fs::read_link(&file)
                    .map_err(|e| e.to_string())?
                    .as_os_str()
                    .as_encoded_bytes(),
            );
            continue;
        }
        if metadata.is_file() {
            hash_file(&file, &mut hash)?;
        }
    }
    Ok(Snapshot {
        root: root.to_owned(),
        branch,
        head,
        upstream,
        operation,
        version: format!("{:x}", hash.finalize()),
        references_version: format!("{:x}", Sha256::digest(refs.as_bytes())),
        changes,
        branches: refs
            .lines()
            .filter_map(|s| {
                s.split_once('\t').and_then(|(name, _)| {
                    name.strip_prefix("refs/heads/")
                        .or_else(|| name.strip_prefix("refs/remotes/"))
                        .map(str::to_owned)
                })
            })
            .collect(),
        local_branches: refs
            .lines()
            .filter_map(|s| {
                s.split_once('\t')
                    .and_then(|(name, _)| name.strip_prefix("refs/heads/").map(str::to_owned))
            })
            .collect(),
        remotes: remotes.lines().map(str::to_owned).collect(),
        stashes: stash
            .lines()
            .filter_map(|s| {
                let parts: Vec<_> = s.splitn(3, '\t').collect();
                (parts.len() == 3).then(|| (parts[0].into(), parts[1].into(), parts[2].into()))
            })
            .collect(),
    })
}

fn hash_file(file: &Path, hash: &mut Sha256) -> Result<()> {
    let mut reader = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut buffer = [0u8; 65536];
    loop {
        let size = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
    }
    Ok(())
}

pub fn checked_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let canonical = fs::canonicalize(root).map_err(|e| e.to_string())?;
    checked_path_in(root, &canonical, relative)
}

fn checked_path_in(root: &Path, canonical: &Path, relative: &str) -> Result<PathBuf> {
    if relative.is_empty()
        || relative.contains(['\0', ':'])
        || relative.starts_with(['/', '\\'])
        || relative
            .split(['/', '\\'])
            .any(|c| c == "." || c.trim_end() == ".." || c.eq_ignore_ascii_case(".git"))
    {
        return Err(tr("路径必须位于当前仓库内。").into());
    }
    let target = root.join(relative);
    let mut parent = target.parent();
    while let Some(directory) = parent {
        if directory.exists() {
            if !fs::canonicalize(directory)
                .map_err(|e| e.to_string())?
                .starts_with(canonical)
            {
                return Err(tr("目录链接指向仓库外。").into());
            }
            break;
        }
        parent = directory.parent();
    }
    Ok(target)
}

pub fn reveal(root: &Path, relative: &str) -> Result<()> {
    let target = checked_path(root, relative)?;
    let mut existing = target.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or(tr("路径已不存在。"))?;
    }
    #[cfg(windows)]
    {
        let explorer =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or(tr("找不到 Windows 目录。"))?)
                .join("explorer.exe");
        let mut command = Command::new(explorer);
        if existing == target {
            command.arg("/select,");
        }
        command.arg(existing).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(tr("当前发行版仅支持 Windows 文件定位。").into())
    }
}

#[derive(Clone, Debug)]
pub struct Commit {
    pub hash: String,
    pub parents: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub refs: String,
}
pub fn history(root: &Path, reference: &str, skip: usize) -> Result<Vec<Commit>> {
    history_filtered(root, reference, skip, &HistoryFilter::default())
}
#[derive(Clone, Debug, Default)]
pub struct HistoryFilter {
    pub text: String,
    pub author: String,
    pub after: String,
    pub before: String,
    pub file: String,
}
pub fn history_filtered(
    root: &Path,
    reference: &str,
    skip: usize,
    filter: &HistoryFilter,
) -> Result<Vec<Commit>> {
    if reference.starts_with('-') && reference != "--all" {
        return Err(tr("日志引用无效。").into());
    }
    if !filter.file.is_empty() {
        checked_path(root, &filter.file)?;
    }
    let skip = format!("--skip={skip}");
    let mut args: Vec<String> = [
        "log",
        "--topo-order",
        "-100",
        &skip,
        "--date=short",
        "--format=%H%x00%P%x00%s%x00%an%x00%ad%x00%D",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if !filter.text.is_empty() {
        args.extend(["--fixed-strings".into(), format!("--grep={}", filter.text)]);
    }
    if !filter.author.is_empty() {
        args.push(format!("--author={}", filter.author));
    }
    if !filter.after.is_empty() {
        args.push(format!("--since={}", filter.after));
    }
    if !filter.before.is_empty() {
        args.push(format!("--until={}", filter.before));
    }
    args.extend([reference.into(), "--".into()]);
    if !filter.file.is_empty() {
        args.push(filter.file.clone());
    }
    let text = run(root, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\0').collect();
            (fields.len() == 6).then(|| Commit {
                hash: fields[0].into(),
                parents: fields[1].into(),
                subject: fields[2].into(),
                author: fields[3].into(),
                date: fields[4].into(),
                refs: fields[5].into(),
            })
        })
        .collect())
}

#[derive(Clone, Debug)]
pub struct CommitDetails {
    pub message: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub files: Vec<(String, char)>,
}

#[cfg(test)]
pub fn commit_details(root: &Path, commit: &str) -> Result<CommitDetails> {
    commit_details_cancellable(root, commit, &|| false)
}

pub fn commit_details_cancellable(
    root: &Path,
    commit: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<CommitDetails> {
    oid(commit)?;
    // Use the same first parent as the historical Diff and keep filenames NUL
    // delimited. A single show avoids starting two Git processes per click.
    let (success, bytes) = output_cancellable(
        root,
        &[
            "show", "--no-ext-diff", "--no-textconv", "--no-renames", "--no-notes",
            "--no-show-signature",
            "--diff-merges=first-parent", "--format=%an%x00%ae%x00%aI%x00%B",
            "--name-status", "-z", commit, "--",
        ],
        None,
        cancelled,
    )?;
    let output = String::from_utf8(bytes)
        .map_err(|_| tr("路径或 Git 输出不是 UTF-8，未执行后续操作。"))?;
    if !success {
        return Err(output.trim().to_owned());
    }
    let mut fields = output.splitn(5, '\0');
    let author = fields.next().unwrap_or_default().to_owned();
    let email = fields.next().unwrap_or_default().to_owned();
    let date = fields.next().unwrap_or_default().to_owned();
    let message = fields.next().ok_or(tr("Git 状态格式不完整。"))?.trim_end().to_owned();
    let changes = fields.next().unwrap_or_default().trim_start_matches(['\r', '\n']);
    let mut names = changes.split_terminator('\0');
    let mut files = Vec::new();
    while let Some(status) = names.next() {
        let path = names.next().ok_or(tr("Git 状态格式不完整。"))?;
        let kind = status.chars().next().ok_or(tr("Git 状态格式不完整。"))?;
        files.push((path.to_owned(), kind));
    }
    Ok(CommitDetails { message, author, email, date, files })
}
pub fn commit_files(root: &Path, commit: &str) -> Result<Vec<String>> {
    oid(commit)?;
    Ok(run(
        root,
        &[
            "diff-tree",
            "-m",
            "--first-parent",
            "--root",
            "--no-commit-id",
            "--name-only",
            "-r",
            "-z",
            commit,
            "--",
        ],
    )?
    .split('\0')
    .filter(|s| !s.is_empty())
    .map(str::to_owned)
    .collect())
}
fn oid(value: &str) -> Result<()> {
    if (value.len() == 40 || value.len() == 64) && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(tr("提交标识无效。").into())
    }
}

pub fn diff(root: &Path, file: &str, staged: bool, commit: Option<&str>) -> Result<String> {
    diff_cancellable(root, file, staged, commit, &|| false)
}

pub fn diff_cancellable(
    root: &Path,
    file: &str,
    staged: bool,
    commit: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<String> {
    // Only read-only diff requests use cancellation. Git writes still finish
    // under the existing serialized worker and snapshot validation.
    let run = |root: &Path, args: &[&str]| {
        let (success, bytes) = output_cancellable(root, args, None, cancelled)?;
        let text = String::from_utf8(bytes)
            .map_err(|_| tr("路径或 Git 输出不是 UTF-8，未执行后续操作。"))?;
        if success {
            Ok(text)
        } else {
            Err(text.trim().to_owned())
        }
    };
    let target = checked_path(root, file)?;
    if let Some(commit) = commit {
        oid(commit)?;
        return run(
            root,
            &[
                "show",
                "--diff-merges=first-parent",
                "--format=",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--unified=12",
                commit,
                "--",
                file,
            ],
        );
    }
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--unified=12",
    ];
    if staged {
        args.push("--cached");
    }
    args.extend(["--", file]);
    let patch = run(root, &args)?;
    if !patch.is_empty() || staged || !target.is_file() {
        return Ok(patch);
    }
    if run(root, &["ls-files", "--error-unmatch", "--", file]).is_ok() {
        return Ok(String::new());
    }
    untracked_preview(root, file)
}

pub fn verify_untracked(root: &Path, file: &str, cancelled: &dyn Fn() -> bool) -> Result<String> {
    checked_path(root, file)?;
    // A file may have been staged or edited externally since the snapshot.
    // Only skip the empty diff process if Git confirms this exact path.
    let (success, bytes) = output_cancellable(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z", "--", file],
        None,
        cancelled,
    )?;
    if success && bytes.strip_suffix(&[0]) == Some(file.as_bytes()) {
        return untracked_preview(root, file);
    }
    diff_cancellable(root, file, false, None, cancelled)
}

// Called only on background readers. A direct preview of a known untracked
// file is read-only until the individual Git query confirms its status.
pub fn untracked_preview(root: &Path, file: &str) -> Result<String> {
    let target = checked_path(root, file)?;
    let metadata = fs::symlink_metadata(&target).map_err(|e| e.to_string())?;
    if metadata.file_type().is_symlink() {
        return Ok(tr("符号链接；请按整文件暂存。").into());
    }
    if !metadata.is_file() || metadata.len() > 2 * 1024 * 1024 {
        return Ok(tr("文件超过 2 MiB；已禁用文本预览，可按整文件暂存。").into());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(target).and_then(|file| file.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Ok(tr("文件超过 2 MiB；已禁用文本预览，可按整文件暂存。").into());
    }
    if bytes.contains(&0) {
        return Ok(tr("Binary file — 二进制文件").into());
    }
    let text = String::from_utf8(bytes).map_err(|_| tr("非 UTF-8 文本，请使用外部编辑器查看。"))?;
    Ok(format!(
        "@@ -0,0 +1,{} @@\n{}",
        text.lines().count(),
        text.lines().map(|s| format!("+{s}\n")).collect::<String>()
    ))
}

#[derive(Clone, Debug)]
pub struct PushPreview {
    pub branch: String,
    pub head: String,
    pub remote: String,
    pub target: String,
    pub url: String,
    pub commits: Vec<Commit>,
}
fn valid_branch(root: &Path, branch: &str) -> Result<()> {
    if branch.starts_with('-') || branch.contains("@{") {
        return Err(tr("分支名称无效。").into());
    }
    run(root, &["check-ref-format", &format!("refs/heads/{branch}")]).map(|_| ())
}
pub fn push_preview(root: &Path, remote: &str, target: &str) -> Result<PushPreview> {
    valid_branch(root, target)?;
    if !run(root, &["remote"])?.lines().any(|r| r == remote) {
        return Err(tr("请选择已配置的远端。").into());
    }
    let urls = run(root, &["remote", "get-url", "--push", "--all", remote])?;
    if urls.lines().count() != 1 {
        return Err(tr("远端有多个推送地址，请先整理配置。").into());
    }
    let branch = run(root, &["symbolic-ref", "--short", "HEAD"])?
        .trim()
        .to_owned();
    let head = run(root, &["rev-parse", "HEAD"])?.trim().to_owned();
    let tracking = format!("refs/remotes/{remote}/{target}");
    let reference = if run(root, &["rev-parse", "--verify", &tracking]).is_ok() {
        format!("{tracking}..{head}")
    } else {
        head.clone()
    };
    Ok(PushPreview {
        branch,
        head,
        remote: remote.into(),
        target: target.into(),
        url: urls.trim().into(),
        commits: history(root, &reference, 0)?,
    })
}

#[derive(Clone, Debug)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    pub locked: bool,
    pub prunable: bool,
    pub detached: bool,
}
fn same_directory(left: &Path, right: &Path) -> bool {
    // Git and Windows may report the same directory using short names or an
    // extended-length prefix. Failed resolution must never match a deletion.
    fs::canonicalize(left)
        .ok()
        .zip(fs::canonicalize(right).ok())
        .is_some_and(|(left, right)| left == right)
}
pub fn worktrees(root: &Path) -> Result<Vec<Worktree>> {
    let text = run(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut result: Vec<Worktree> = Vec::new();
    for line in text.split('\0') {
        if let Some(path) = line.strip_prefix("worktree ") {
            result.push(Worktree {
                path: PathBuf::from(path),
                branch: String::new(),
                locked: false,
                prunable: false,
                detached: false,
            });
        } else if let Some(item) = result.last_mut() {
            if let Some(branch) = line.strip_prefix("branch refs/heads/") {
                item.branch = branch.into();
            }
            if line.starts_with("locked") {
                item.locked = true;
            }
            if line.starts_with("prunable") {
                item.prunable = true;
            }
            if line == "detached" || line == "bare" {
                item.detached = true;
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Debug)]
pub enum Action {
    Advanced(Advanced),
    Stage {
        files: Vec<String>,
        unstage: bool,
    },
    Commit(String),
    Branch {
        name: String,
        create: bool,
    },
    Fetch(String),
    Pull,
    Push {
        preview: PushPreview,
        upstream: bool,
    },
    StashSave(String),
    StashApply(String),
    StashDrop {
        reference: String,
        hash: String,
    },
    WorktreeAdd {
        path: PathBuf,
        branch: String,
        create: bool,
    },
    WorktreeRemove(PathBuf),
}

pub fn mutate(root: &Path, version: &str, action: &Action) -> Result<()> {
    let state = snapshot(root)?;
    if state.version != version {
        return Err(tr("仓库已被其他操作修改，请刷新并重新确认。").into());
    }
    let recovery = matches!(
        action,
        Action::Stage { .. }
            | Action::Advanced(
                Advanced::Continue
                    | Advanced::Abort
                    | Advanced::Skip
                    | Advanced::Resolve { .. }
                    | Advanced::ResolveChunks { .. }
            )
    );
    if (state.operation || state.changes.iter().any(Change::conflict)) && !recovery {
        return Err(
            tr("仓库存在冲突或未完成的 Git 操作，请先解决冲突，再继续或中止当前操作。").into(),
        );
    }
    match action {
        Action::Advanced(operation) => advanced(root, &state, operation)?,
        Action::Stage { files, unstage } => {
            if files.is_empty() {
                return Err(tr("未选择文件。").into());
            }
            let mut paths = Vec::new();
            for file in files {
                checked_path(root, file)?;
                let change = state
                    .changes
                    .iter()
                    .find(|c| &c.path == file)
                    .ok_or(tr("文件已不在改动列表中。"))?;
                if !unstage && change.conflict() {
                    if let Ok(text) = conflict::working_text(root, file) {
                        if conflict::parse(&text).map_or(true, |parts| {
                            parts
                                .iter()
                                .any(|part| matches!(part, conflict::Part::Conflict { .. }))
                        }) {
                            return Err(tf(
                                "{file} 仍有冲突标记，请先解决冲突再标记已解决。",
                                &[("file", format!("{}", file))],
                            ));
                        }
                    }
                }
                paths.push(file.as_str());
                if let Some(old) = &change.old {
                    checked_path(root, old)?;
                    paths.push(old);
                }
            }
            let mut args = if *unstage {
                if state.head.is_empty() {
                    vec!["rm", "--cached", "--ignore-unmatch"]
                } else {
                    vec!["reset", "-q", "HEAD"]
                }
            } else {
                vec!["add", "-A"]
            };
            args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
            let input: Vec<u8> = paths
                .iter()
                .flat_map(|p| p.as_bytes().iter().copied().chain(Some(0)))
                .collect();
            let (success, error) = output_with_input(root, &args, Some(&input))?;
            if !success {
                return Err(String::from_utf8_lossy(&error).into());
            }
        }
        Action::Commit(message) => {
            if message.trim().is_empty() || !state.changes.iter().any(Change::staged) {
                return Err(tr("请暂存改动并填写提交说明。").into());
            }
            run(root, &["commit", "-m", message])?;
        }
        Action::Branch { name, create } => {
            valid_branch(root, name)?;
            if *create {
                run(
                    root,
                    &[
                        "checkout",
                        "--no-overwrite-ignore",
                        "--no-recurse-submodules",
                        "-b",
                        name,
                    ],
                )?;
            } else {
                run(
                    root,
                    &["show-ref", "--verify", &format!("refs/heads/{name}")],
                )?;
                run(
                    root,
                    &[
                        "checkout",
                        "--no-guess",
                        "--no-overwrite-ignore",
                        "--no-recurse-submodules",
                        name,
                        "--",
                    ],
                )?;
            }
        }
        Action::Fetch(remote) => {
            if !state.remotes.contains(remote) {
                return Err(tr("远端不存在。").into());
            }
            run(
                root,
                &[
                    "fetch",
                    "--no-recurse-submodules",
                    "--no-prune-tags",
                    "--",
                    remote,
                ],
            )?;
        }
        Action::Pull => {
            operations::pull(root, &state, "ff-only")?;
        }
        Action::Push { preview, upstream } => {
            let fresh = push_preview(root, &preview.remote, &preview.target)?;
            if fresh.head != preview.head
                || fresh.branch != preview.branch
                || fresh.url != preview.url
            {
                return Err(tr("推送源或目标已变化，请重新审阅。").into());
            }
            let mirror = format!("remote.{}.mirror=false", preview.remote);
            let refspec = format!("{}:refs/heads/{}", preview.head, preview.target);
            run(
                root,
                &[
                    "-c",
                    &mirror,
                    "-c",
                    "push.followTags=false",
                    "push",
                    "--porcelain",
                    "--no-force",
                    "--no-follow-tags",
                    "--recurse-submodules=no",
                    "--",
                    &preview.remote,
                    &refspec,
                ],
            )?;
            if *upstream {
                run(
                    root,
                    &[
                        "config",
                        &format!("branch.{}.remote", preview.branch),
                        &preview.remote,
                    ],
                )
                .map_err(|e| {
                    tf(
                        "推送已成功，但上游设置失败：{e}",
                        &[("e", format!("{}", e))],
                    )
                })?;
                run(
                    root,
                    &[
                        "config",
                        &format!("branch.{}.merge", preview.branch),
                        &format!("refs/heads/{}", preview.target),
                    ],
                )
                .map_err(|e| {
                    tf(
                        "推送已成功，但上游设置未完成：{e}",
                        &[("e", format!("{}", e))],
                    )
                })?;
            }
        }
        Action::StashSave(message) => {
            run(
                root,
                &["stash", "push", "--include-untracked", "-m", message],
            )?;
        }
        Action::StashApply(hash) => {
            oid(hash)?;
            if !state.changes.is_empty() {
                return Err(tr("请先提交或保存当前改动。").into());
            }
            operations::protect_stash(root, hash)?;
            run(root, &["stash", "apply", hash])?;
        }
        Action::StashDrop { reference, hash } => {
            if !state
                .stashes
                .iter()
                .any(|(r, h, _)| r == reference && h == hash)
            {
                return Err(tr("Stash 已变化。").into());
            }
            run(root, &["stash", "drop", reference])?;
        }
        Action::WorktreeAdd {
            path,
            branch,
            create,
        } => {
            valid_branch(root, branch)?;
            if !path.is_absolute() || path.exists() || !path.parent().is_some_and(Path::is_dir) {
                return Err(tr("请选择已有父目录下的新绝对路径。").into());
            }
            let destination = path.to_str().ok_or(tr("路径编码无效。"))?;
            if *create {
                run(
                    root,
                    &["worktree", "add", "-b", branch, "--", destination, "HEAD"],
                )?;
            } else {
                run(
                    root,
                    &["show-ref", "--verify", &format!("refs/heads/{branch}")],
                )?;
                run(root, &["worktree", "add", "--", destination, branch])?;
            }
        }
        Action::WorktreeRemove(path) => {
            let trees = worktrees(root)?;
            let index = trees
                .iter()
                .position(|t| same_directory(&t.path, path))
                .ok_or(tr("Worktree 已不在登记列表。"))?;
            let item = &trees[index];
            if index == 0
                || same_directory(path, root)
                || item.locked
                || item.prunable
                || item.detached
            {
                return Err(tr("不能移除主目录、当前目录或受保护的 Worktree。").into());
            }
            if fs::symlink_metadata(path)
                .map_err(|e| e.to_string())?
                .file_type()
                .is_symlink()
            {
                return Err(tr("不能移除目录链接。").into());
            }
            let other = snapshot(path)?;
            if other.operation
                || !other.changes.is_empty()
                || !run(
                    path,
                    &[
                        "ls-files",
                        "--others",
                        "--ignored",
                        "--exclude-standard",
                        "-z",
                    ],
                )?
                .is_empty()
            {
                return Err(tr("Worktree 中仍有改动、忽略文件或未完成操作。").into());
            }
            run(
                root,
                &[
                    "worktree",
                    "remove",
                    "--",
                    item.path.to_str().ok_or(tr("路径编码无效。"))?,
                ],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
