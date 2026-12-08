use super::*;

#[derive(Clone, Debug)]
pub enum Advanced {
    CheckoutRevision(String),
    BranchFromCommit {
        branch: String,
        target: String,
    },
    IntentToAdd(String),
    Unshallow(String),
    StashFiles(Vec<String>),
    StashBranch {
        reference: String,
        hash: String,
        branch: String,
    },
    StashClear,
    Shelve(String),
    Unshelve {
        reference: String,
        hash: String,
    },
    DeleteShelf {
        reference: String,
        hash: String,
    },
    ExportPatch {
        path: PathBuf,
        staged: bool,
    },
    WorktreePrune,
    WorktreeRepair(PathBuf),
    WorktreeMove {
        from: PathBuf,
        to: PathBuf,
    },
    CheckoutReview {
        remote: String,
        reference: String,
        head: String,
        branch: String,
    },
    InteractiveRebase(rebase::RebasePlan),
    Amend(String),
    PullRebase,
    PullMerge,
    Skip,
    ForcePush {
        preview: PushPreview,
        expected: String,
    },
    Merge(String),
    Rebase(String),
    CherryPick(String),
    Revert(String),
    Reset {
        target: String,
        mode: ResetMode,
    },
    Continue,
    Abort,
    Resolve {
        file: String,
        side: String,
    },
    ResolveChunks {
        file: String,
        choices: Vec<conflict::Choice>,
    },
    RenameBranch {
        old: String,
        new: String,
    },
    DeleteBranch(String),
    TrackBranch {
        remote: String,
        local: String,
    },
    Tag {
        name: String,
        target: String,
        message: String,
    },
    DeleteTag(String),
    RemoteAdd {
        name: String,
        url: String,
    },
    RemoteEdit {
        name: String,
        url: String,
    },
    RemoteRemove(String),
    Restore(String),
    Hunk {
        file: String,
        index: usize,
        unstage: bool,
    },
    StashPop {
        reference: String,
        hash: String,
    },
    ApplyPatch(PathBuf),
    WorktreeLock {
        path: PathBuf,
        lock: bool,
    },
    SubmoduleUpdate,
    SubmoduleSync,
}
#[derive(Clone, Debug)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

pub(super) fn revision(root: &Path, value: &str) -> Result<String> {
    if value.is_empty() || value.starts_with('-') || value.contains(['\0', '\n', '\r']) {
        return Err("版本引用无效。".into());
    }
    run(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{value}^{{commit}}"),
        ],
    )
    .map(|s| s.trim().into())
}
fn clean(state: &Snapshot) -> Result<()> {
    if state.changes.is_empty() {
        Ok(())
    } else {
        Err("工作区有改动，请先提交或 Stash，再执行此操作。".into())
    }
}
pub(super) fn protect_ignored(root: &Path, target: &str) -> Result<()> {
    let ignored = ignored_paths(root)?;
    if ignored.is_empty() {
        return Ok(());
    }
    let tracked = run(root, &["ls-tree", "-r", "--name-only", "-z", target, "--"])?;
    reject_ignored_collisions(&ignored, &tracked)
}
fn ignored_paths(root: &Path) -> Result<String> {
    run(
        root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "--no-empty-directory",
            "-z",
        ],
    )
}
fn reject_ignored_collisions(ignored: &str, tracked: &str) -> Result<()> {
    let normalize = |value: &str| {
        if cfg!(windows) {
            value.trim_end_matches('/').to_lowercase()
        } else {
            value.trim_end_matches('/').to_owned()
        }
    };
    let ignored: Vec<_> = ignored
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(normalize)
        .collect();
    for file in tracked.split('\0').filter(|s| !s.is_empty()) {
        let candidate = normalize(file);
        if ignored.iter().any(|p| {
            candidate == *p
                || candidate.starts_with(&format!("{p}/"))
                || p.starts_with(&format!("{candidate}/"))
        }) {
            return Err(format!(
                "目标版本会覆盖被忽略的文件或目录：{file}。请先移动或备份该文件。"
            ));
        }
    }
    Ok(())
}
pub(super) fn protect_stash(root: &Path, hash: &str) -> Result<()> {
    protect_ignored(root, hash)?;
    let parents = run(root, &["rev-list", "--parents", "-1", hash])?;
    for parent in parents.split_whitespace().skip(2) {
        protect_ignored(root, parent)?;
    }
    Ok(())
}
pub(super) fn pull(root: &Path, state: &Snapshot, mode: &str) -> Result<()> {
    clean(state)?;
    if state.upstream.is_empty() {
        return Err("请先配置上游分支。".into());
    }
    let source = run(
        root,
        &[
            "for-each-ref",
            "--format=%(upstream:remotename)%00%(upstream:remoteref)",
            &format!("refs/heads/{}", state.branch),
        ],
    )?;
    let (remote, reference) = source
        .trim_end()
        .split_once('\0')
        .ok_or("上游配置不完整。")?;
    if (remote != "." && !state.remotes.iter().any(|r| r == remote))
        || !reference.starts_with("refs/heads/")
    {
        return Err("上游必须是已配置远端的分支。".into());
    }
    run(
        root,
        &[
            "fetch",
            "--no-tags",
            "--no-prune",
            "--no-prune-tags",
            "--no-recurse-submodules",
            "--",
            remote,
            reference,
        ],
    )?;
    let target = revision(root, "FETCH_HEAD")?;
    let fresh = snapshot(root)?;
    if fresh.branch != state.branch || fresh.head != state.head || fresh.operation {
        return Err("拉取期间当前分支发生变化，请刷新后重试。".into());
    }
    clean(&fresh)?;
    if mode == "rebase" {
        return advanced(root, &fresh, &Advanced::Rebase(target));
    }
    if mode == "merge" {
        return advanced(root, &fresh, &Advanced::Merge(target));
    }
    protect_ignored(root, &target)?;
    run(
        root,
        &[
            "-c",
            "merge.autoStash=false",
            "merge",
            "--ff-only",
            "--no-autostash",
            "--no-overwrite-ignore",
            &target,
        ],
    )?;
    Ok(())
}
fn current_operation(root: &Path) -> Result<&'static str> {
    let directory = run(root, &["rev-parse", "--absolute-git-dir"])?;
    let path = Path::new(directory.trim());
    for (file, operation) in [
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase"),
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
    ] {
        if path.join(file).exists() {
            return Ok(operation);
        }
    }
    Err("没有可以继续或中止的 Git 操作。".into())
}
pub fn advanced(root: &Path, state: &Snapshot, operation: &Advanced) -> Result<()> {
    match operation {
        Advanced::CheckoutRevision(reference) => {
            let target = revision(root, reference)?;
            run(
                root,
                &[
                    "checkout",
                    "--detach",
                    "--no-overwrite-ignore",
                    "--no-recurse-submodules",
                    &target,
                ],
            )?;
        }
        Advanced::BranchFromCommit { branch, target } => {
            valid_branch(root, branch)?;
            let target = revision(root, target)?;
            run(
                root,
                &[
                    "checkout",
                    "--no-overwrite-ignore",
                    "--no-recurse-submodules",
                    "-b",
                    branch,
                    &target,
                ],
            )?;
        }
        Advanced::IntentToAdd(file) => {
            checked_path(root, file)?;
            run(root, &["add", "--intent-to-add", "--", file])?;
        }
        Advanced::Unshallow(remote) => {
            if !state.remotes.contains(remote) {
                return Err("请选择已配置远端。".into());
            }
            if run(root, &["rev-parse", "--is-shallow-repository"])?.trim() != "true" {
                return Err("该仓库已经包含完整历史。".into());
            }
            run(
                root,
                &[
                    "fetch",
                    "--unshallow",
                    "--no-recurse-submodules",
                    "--no-prune-tags",
                    "--",
                    remote,
                ],
            )?;
        }
        Advanced::StashFiles(files) => {
            if files.is_empty() {
                return Err("请先选择文件。".into());
            }
            let mut input = Vec::new();
            for file in files {
                checked_path(root, file)?;
                input.extend_from_slice(file.as_bytes());
                input.push(0);
                if let Some(old) = state
                    .changes
                    .iter()
                    .find(|change| &change.path == file)
                    .and_then(|change| change.old.as_ref())
                {
                    checked_path(root, old)?;
                    input.extend_from_slice(old.as_bytes());
                    input.push(0);
                }
            }
            let (success, error) = output_with_input(
                root,
                &[
                    "stash",
                    "push",
                    "--include-untracked",
                    "-m",
                    "Selected changes",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ],
                Some(&input),
            )?;
            if !success {
                return Err(String::from_utf8_lossy(&error).into());
            }
        }
        Advanced::StashBranch {
            reference,
            hash,
            branch,
        } => {
            clean(state)?;
            valid_branch(root, branch)?;
            if !state
                .stashes
                .iter()
                .any(|(r, h, _)| r == reference && h == hash)
            {
                return Err("Stash 已变化，请刷新。".into());
            }
            protect_stash(root, hash)?;
            protect_ignored(root, &format!("{hash}^1"))?;
            run(root, &["stash", "branch", branch, reference])?;
        }
        Advanced::StashClear => {
            let Some((_, head, _)) = state.stashes.first() else {
                return Err("没有 Stash。".into());
            };
            run(root, &["update-ref", "-d", "refs/stash", head])?;
        }
        Advanced::Shelve(message) => {
            if state.head.is_empty() {
                return Err("Shelve 需要仓库已有初始提交。".into());
            }
            let paths: Vec<_> = state
                .changes
                .iter()
                .filter(|c| c.index != '?')
                .flat_map(|c| std::iter::once(c.path.clone()).chain(c.old.clone()))
                .collect();
            if paths.is_empty() {
                return Err("没有已跟踪的修改可 Shelve；新文件请先暂存。".into());
            }
            let hash = run(root, &["stash", "create", message])?.trim().to_owned();
            oid(&hash)?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_millis();
            let reference = format!("refs/git-workbench/shelves/{stamp}");
            run(
                root,
                &["update-ref", &reference, &hash, &"0".repeat(hash.len())],
            )?;
            let input: Vec<_> = paths
                .iter()
                .flat_map(|p| p.as_bytes().iter().copied().chain(Some(0)))
                .collect();
            let (success, error) = output_with_input(
                root,
                &[
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ],
                Some(&input),
            )?;
            if !success {
                return Err(format!(
                    "Shelf 已保存，但工作文件恢复未完成：{}",
                    String::from_utf8_lossy(&error)
                ));
            }
        }
        Advanced::Unshelve { reference, hash } | Advanced::DeleteShelf { reference, hash } => {
            oid(hash)?;
            if !reference.starts_with("refs/git-workbench/shelves/")
                || run(
                    root,
                    &["rev-parse", "--verify", "--end-of-options", reference],
                )?
                .trim()
                    != hash
            {
                return Err("Shelf 已变化，请刷新。".into());
            }
            if matches!(operation, Advanced::Unshelve { .. }) {
                clean(state)?;
                protect_stash(root, hash)?;
                run(root, &["stash", "apply", "--index", hash])?;
            } else {
                run(root, &["update-ref", "-d", reference, hash])?;
            }
        }
        Advanced::ExportPatch { path, staged } => {
            if !path.is_absolute() || path.exists() {
                return Err("补丁目标必须为不存在的绝对文件路径。".into());
            }
            let mut args = vec!["diff", "--binary", "--no-ext-diff", "--no-textconv"];
            if *staged {
                args.push("--cached");
            }
            let (success, bytes) = output(root, &args)?;
            if !success {
                return Err(String::from_utf8_lossy(&bytes).into());
            }
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        Advanced::WorktreePrune => {
            run(root, &["worktree", "prune", "--verbose"])?;
        }
        Advanced::WorktreeRepair(path) => {
            if !path.is_absolute() || !path.is_dir() {
                return Err("请选择已有 Worktree 的绝对目录。".into());
            }
            run(
                root,
                &[
                    "worktree",
                    "repair",
                    "--",
                    path.to_str().ok_or("路径编码无效。")?,
                ],
            )?;
        }
        Advanced::WorktreeMove { from, to } => {
            if !to.is_absolute() || to.exists() || !to.parent().is_some_and(Path::is_dir) {
                return Err("目标必须为父目录存在的新绝对路径。".into());
            }
            let trees = worktrees(root)?;
            let tree = trees
                .iter()
                .skip(1)
                .find(|t| same_directory(&t.path, from) && !t.locked && !t.prunable)
                .ok_or("不能移动主工作树、已锁定或失效的工作树。")?;
            if same_directory(from, root)
                || fs::symlink_metadata(from)
                    .map_err(|e| e.to_string())?
                    .file_type()
                    .is_symlink()
            {
                return Err("不能移动主工作树、当前工作树、已锁定或失效的工作树。".into());
            }
            run(
                root,
                &[
                    "worktree",
                    "move",
                    "--",
                    tree.path.to_str().ok_or("路径编码无效。")?,
                    to.to_str().ok_or("路径编码无效。")?,
                ],
            )?;
        }
        Advanced::CheckoutReview {
            remote,
            reference,
            head,
            branch,
        } => {
            clean(state)?;
            if !state.remotes.contains(remote)
                || !(reference.starts_with("refs/pull/")
                    || reference.starts_with("refs/merge-requests/"))
                || !reference.ends_with("/head")
            {
                return Err("评审远端或引用无效。".into());
            }
            oid(head)?;
            valid_branch(root, branch)?;
            run(
                root,
                &[
                    "fetch",
                    "--no-tags",
                    "--no-recurse-submodules",
                    "--",
                    remote,
                    reference,
                ],
            )?;
            if run(root, &["rev-parse", "FETCH_HEAD"])?.trim() != head {
                return Err("远端评审提交与已审阅版本不同，请刷新评审后再 Checkout。".into());
            }
            run(
                root,
                &[
                    "checkout",
                    "--no-overwrite-ignore",
                    "--no-recurse-submodules",
                    "-b",
                    branch,
                    head,
                ],
            )?;
        }
        Advanced::InteractiveRebase(plan) => rebase::start(root, state, plan)?,
        Advanced::Amend(message) => {
            if state.head.is_empty() || message.trim().is_empty() {
                return Err("Amend 需要已有提交与提交说明。".into());
            }
            run(root, &["commit", "--amend", "-m", message])?;
        }
        Advanced::PullRebase | Advanced::PullMerge => {
            pull(
                root,
                state,
                if matches!(operation, Advanced::PullRebase) {
                    "rebase"
                } else {
                    "merge"
                },
            )?;
        }
        Advanced::Skip => {
            let operation = current_operation(root)?;
            if operation == "merge" {
                return Err("Merge 不支持 Skip。".into());
            }
            if operation == "rebase" {
                rebase::resume(root, "--skip")?;
            } else {
                run(root, &["-c", "core.editor=true", operation, "--skip"])?;
            }
        }
        Advanced::ForcePush { preview, expected } => {
            if !expected.is_empty() {
                oid(expected)?;
            }
            let fresh = push_preview(root, &preview.remote, &preview.target)?;
            if fresh.head != preview.head
                || fresh.branch != preview.branch
                || fresh.url != preview.url
            {
                return Err("推送源或目标已变化，请重新审阅。".into());
            }
            let mirror = format!("remote.{}.mirror=false", preview.remote);
            let lease = format!(
                "--force-with-lease=refs/heads/{}:{expected}",
                preview.target
            );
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
                    &lease,
                    "--no-follow-tags",
                    "--recurse-submodules=no",
                    "--",
                    &preview.remote,
                    &refspec,
                ],
            )?;
        }
        Advanced::Merge(reference)
        | Advanced::Rebase(reference)
        | Advanced::CherryPick(reference)
        | Advanced::Revert(reference) => {
            clean(state)?;
            let target = revision(root, reference)?;
            protect_ignored(root, &target)?;
            match operation {
                Advanced::Merge(_) => {
                    run(
                        root,
                        &[
                            "-c",
                            "merge.autoStash=false",
                            "merge",
                            "--no-edit",
                            "--no-autostash",
                            "--no-overwrite-ignore",
                            &target,
                        ],
                    )?;
                }
                Advanced::Rebase(_) => {
                    let ignored = ignored_paths(root)?;
                    if !ignored.is_empty() {
                        // A file can be added and deleted again in the replayed
                        // commits, so checking only the final trees is insufficient.
                        let changes = run(
                            root,
                            &[
                                "log",
                                "--format=",
                                "--raw",
                                "--no-abbrev",
                                "--no-renames",
                                "--diff-filter=A",
                                "-z",
                                &format!("{target}..HEAD"),
                                "--",
                            ],
                        )?;
                        let fields: Vec<_> = changes.split('\0').collect();
                        let paths = fields
                            .windows(2)
                            .filter(|pair| {
                                pair[0].trim_start_matches('\n').starts_with(':')
                                    && pair[0].ends_with(" A")
                            })
                            .map(|pair| format!("{}\0", pair[1]))
                            .collect::<String>();
                        reject_ignored_collisions(&ignored, &paths)?;
                    }
                    run(
                        root,
                        &[
                            "-c",
                            "rebase.autoStash=false",
                            "rebase",
                            "--no-autostash",
                            &target,
                        ],
                    )?;
                }
                Advanced::CherryPick(_) => {
                    run(root, &["cherry-pick", "--", &target])?;
                }
                _ => {
                    let parents = run(root, &["rev-list", "--parents", "-1", &target])?;
                    if let Some(parent) = parents.split_whitespace().nth(1) {
                        protect_ignored(root, parent)?;
                    }
                    run(root, &["revert", "--no-edit", "--", &target])?;
                }
            }
        }
        Advanced::Reset { target, mode } => {
            let target = revision(root, target)?;
            if matches!(mode, ResetMode::Hard) {
                protect_ignored(root, &target)?;
            }
            let flag = match mode {
                ResetMode::Soft => "--soft",
                ResetMode::Mixed => "--mixed",
                ResetMode::Hard => "--hard",
            };
            run(root, &["reset", flag, &target, "--"])?;
        }
        Advanced::Continue => {
            if state.changes.iter().any(Change::conflict) {
                return Err("仍有未解决冲突，请选择冲突版本并标记已解决。".into());
            }
            let operation = current_operation(root)?;
            if operation == "rebase" {
                rebase::resume(root, "--continue")?;
            } else {
                run(root, &["-c", "core.editor=true", operation, "--continue"])?;
            }
        }
        Advanced::Abort => {
            let operation = current_operation(root)?;
            if operation == "rebase" {
                rebase::resume(root, "--abort")?;
            } else {
                run(root, &[operation, "--abort"])?;
            }
        }
        Advanced::ResolveChunks { file, choices } => conflict::resolve(root, state, file, choices)?,
        Advanced::Resolve { file, side } => {
            checked_path(root, file)?;
            if !state
                .changes
                .iter()
                .any(|c| c.path == *file && c.conflict())
            {
                return Err("该文件没有未解决冲突。".into());
            }
            let flag = match side.as_str() {
                "ours" => "--ours",
                "theirs" => "--theirs",
                _ => return Err("请选择当前或传入版本。".into()),
            };
            let stage = if side == "ours" { "2" } else { "3" };
            let entries = run(root, &["ls-files", "--unmerged", "-z", "--", file])?;
            if !entries.split('\0').any(|entry| {
                entry
                    .split_once('\t')
                    .is_some_and(|(meta, _)| meta.split_whitespace().nth(2) == Some(stage))
            }) {
                run(root, &["rm", "-f", "--", file])?;
                return Ok(());
            }
            run(root, &["checkout", flag, "--", file])?;
            run(root, &["add", "--", file])?;
        }
        Advanced::RenameBranch { old, new } => {
            valid_branch(root, old)?;
            valid_branch(root, new)?;
            run(root, &["branch", "-m", old, new])?;
        }
        Advanced::DeleteBranch(name) => {
            valid_branch(root, name)?;
            run(root, &["branch", "-d", "--", name])?;
        }
        Advanced::TrackBranch { remote, local } => {
            valid_branch(root, local)?;
            run(
                root,
                &["show-ref", "--verify", &format!("refs/remotes/{remote}")],
            )?;
            run(
                root,
                &[
                    "checkout",
                    "--no-overwrite-ignore",
                    "--no-recurse-submodules",
                    "-b",
                    local,
                    "--track",
                    &format!("refs/remotes/{remote}"),
                ],
            )?;
        }
        Advanced::Tag {
            name,
            target,
            message,
        } => {
            run(root, &["check-ref-format", &format!("refs/tags/{name}")])?;
            let target = revision(root, target)?;
            if name.starts_with('-') {
                return Err("标签名称无效。".into());
            }
            if message.is_empty() {
                run(root, &["tag", "--", name, &target])?;
            } else {
                run(root, &["tag", "-a", "-m", message, "--", name, &target])?;
            }
        }
        Advanced::DeleteTag(name) => {
            run(
                root,
                &["show-ref", "--verify", &format!("refs/tags/{name}")],
            )?;
            run(root, &["tag", "-d", "--", name])?;
        }
        Advanced::RemoteAdd { name, url } | Advanced::RemoteEdit { name, url } => {
            if name.is_empty()
                || name.starts_with('-')
                || name.contains(['/', ':', '\0', '\n', ' '])
                || url.is_empty()
                || url.starts_with('-')
                || url.contains(['\0', '\n', '\r'])
            {
                return Err("远端名称或地址无效。".into());
            }
            let command = if matches!(operation, Advanced::RemoteAdd { .. }) {
                "add"
            } else {
                "set-url"
            };
            run(root, &["remote", command, "--", name, url])?;
        }
        Advanced::RemoteRemove(name) => {
            if !state.remotes.contains(name) {
                return Err("远端已不存在。".into());
            }
            run(root, &["remote", "remove", name])?;
        }
        Advanced::Restore(file) => {
            checked_path(root, file)?;
            let change = state
                .changes
                .iter()
                .find(|c| c.path == *file)
                .ok_or("文件已不在改动列表。")?;
            if change.index == '?' {
                return Err("未跟踪文件不执行不可恢复删除，请在资源管理器中处理。".into());
            }
            run(root, &["restore", "--worktree", "--", file])?;
        }
        Advanced::Hunk {
            file,
            index,
            unstage,
        } => {
            checked_path(root, file)?;
            let change = state
                .changes
                .iter()
                .find(|c| c.path == *file)
                .ok_or("文件已不在改动列表。")?;
            if change.old.is_some()
                || change.index == '?'
                || change.index == 'A'
                || change.index == 'D'
                || change.work == 'D'
            {
                return Err("此类改动请按整文件操作。".into());
            }
            let patch = diff(root, file, *unstage, None)?;
            let start = patch.find("@@ ").ok_or("没有文本差异块。")?;
            let chunks: Vec<_> = patch[start..].split_inclusive('\n').fold(
                Vec::<String>::new(),
                |mut chunks, line| {
                    if line.starts_with("@@ ") {
                        chunks.push(String::new());
                    }
                    if let Some(chunk) = chunks.last_mut() {
                        chunk.push_str(line);
                    }
                    chunks
                },
            );
            let chunk = chunks.get(*index).ok_or("差异块已不存在。")?;
            let selected = format!("{}{chunk}", &patch[..start]);
            let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
            if *unstage {
                args.push("--reverse");
            }
            args.push("-");
            let (success, bytes) = output_with_input(root, &args, Some(selected.as_bytes()))?;
            if !success {
                return Err(String::from_utf8_lossy(&bytes).into());
            }
        }
        Advanced::StashPop { reference, hash } => {
            clean(state)?;
            if !state
                .stashes
                .iter()
                .any(|(r, h, _)| r == reference && h == hash)
            {
                return Err("Stash 已变化。".into());
            }
            protect_stash(root, hash)?;
            run(root, &["stash", "pop", reference])?;
        }
        Advanced::ApplyPatch(path) => {
            if !path.is_absolute() || !path.is_file() {
                return Err("请选择已有的补丁文件。".into());
            }
            let patch = path.to_str().ok_or("路径编码无效。")?;
            run(root, &["apply", "--check", "--", patch])?;
            run(root, &["apply", "--", patch])?;
        }
        Advanced::WorktreeLock { path, lock } => {
            let trees = worktrees(root)?;
            let tree = trees
                .iter()
                .skip(1)
                .find(|t| &t.path == path || same_directory(&t.path, path))
                .ok_or("请选择登记的关联 Worktree。")?;
            run(
                root,
                &[
                    "worktree",
                    if *lock { "lock" } else { "unlock" },
                    "--",
                    tree.path.to_str().ok_or("路径编码无效。")?,
                ],
            )?;
        }
        Advanced::SubmoduleUpdate => {
            clean(state)?;
            run(root, &["submodule", "update", "--init", "--recursive"])?;
        }
        Advanced::SubmoduleSync => {
            run(root, &["submodule", "sync", "--recursive"])?;
        }
    }
    Ok(())
}

pub fn setup(directory: &Path, url: Option<&str>) -> Result<Snapshot> {
    if !directory.is_absolute() {
        return Err("请选择绝对目录。".into());
    }
    if let Some(url) = url {
        if directory.exists()
            || url.is_empty()
            || url.starts_with('-')
            || url.contains(['\0', '\n', '\r'])
        {
            return Err("Clone 需要新目录和有效地址。".into());
        }
        let parent = directory.parent().ok_or("目标目录无效。")?;
        run(
            parent,
            &[
                "clone",
                "--",
                url,
                directory.to_str().ok_or("路径编码无效。")?,
            ],
        )?;
    } else {
        if !directory.is_dir() {
            return Err("Init 需要一个已存在的目录。".into());
        }
        if run(directory, &["rev-parse", "--show-toplevel"]).is_ok() {
            return Err("该目录已位于 Git 仓库中。".into());
        }
        run(directory, &["init", "-b", "main"])?;
    }
    open(directory)
}

pub fn compare(root: &Path, base: &str, target: &str, file: Option<&str>) -> Result<String> {
    let base = revision(root, base)?;
    let target = revision(root, target)?;
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--unified=12",
        &base,
        &target,
        "--",
    ];
    if let Some(file) = file {
        checked_path(root, file)?;
        args.push(file);
    }
    run(root, &args)
}
