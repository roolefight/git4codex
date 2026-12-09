use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RebaseEntry {
    pub hash: String,
    pub action: String,
    pub message: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RebasePlan {
    pub base: String,
    pub head: String,
    pub entries: Vec<RebaseEntry>,
}
pub fn prepare(root: &Path, base: &str) -> Result<RebasePlan> {
    let base = operations::revision(root, base)?;
    let head = run(root, &["rev-parse", "HEAD"])?.trim().to_string();
    run(root, &["merge-base", "--is-ancestor", &base, &head])?;
    let range = format!("{base}..{head}");
    let hashes = run(
        root,
        &["rev-list", "--reverse", "--topo-order", "--parents", &range],
    )?;
    let mut entries = Vec::new();
    for line in hashes.lines() {
        let values: Vec<_> = line.split_whitespace().collect();
        if values.len() != 2 {
            return Err(
                tr("该范围包含合并提交。请先选择一段线性历史，避免展开并改变合并语义。").into(),
            );
        }
        let hash = values[0].to_owned();
        let message = run(root, &["log", "-1", "--format=%B", &hash])?
            .trim_end()
            .into();
        entries.push(RebaseEntry {
            hash,
            action: "pick".into(),
            message,
        });
        if entries.len() > 500 {
            return Err(tr("请将交互式变基范围缩小到 500 个提交以内。").into());
        }
    }
    if entries.is_empty() {
        return Err(tr("所选基点之后没有提交。").into());
    }
    Ok(RebasePlan {
        base,
        head,
        entries,
    })
}
fn quote(path: &Path) -> Result<String> {
    let path = path
        .to_str()
        .ok_or(tr("路径编码无效。"))?
        .replace('\\', "/");
    Ok(format!("'{}'", path.replace('\'', "'\\''")))
}
fn editor_command(plan: &Path, sequence: bool) -> Result<String> {
    Ok(format!(
        "{} {} {}",
        quote(&std::env::current_exe().map_err(|e| e.to_string())?)?,
        if sequence {
            "--rebase-sequence"
        } else {
            "--rebase-message"
        },
        quote(plan)?
    ))
}
fn plan_path(root: &Path) -> Result<PathBuf> {
    Ok(
        PathBuf::from(run(root, &["rev-parse", "--absolute-git-dir"])?.trim())
            .join("git-workbench-rebase.json"),
    )
}
pub fn start(root: &Path, state: &Snapshot, plan: &RebasePlan) -> Result<()> {
    if state.operation || !state.changes.is_empty() {
        return Err(tr("交互式变基需要干净工作区。").into());
    }
    if state.head != plan.head {
        return Err(tr("HEAD 已变化，请重新准备变基。").into());
    }
    let current = prepare(root, &plan.base)?;
    let mut expected: Vec<_> = current.entries.iter().map(|e| &e.hash).collect();
    expected.sort();
    let mut actual: Vec<_> = plan.entries.iter().map(|e| &e.hash).collect();
    actual.sort();
    if expected != actual {
        return Err(tr("提交范围已变化或出现重复。删除提交请选择 Drop。").into());
    }
    let mut retained = false;
    for entry in &plan.entries {
        if !["pick", "reword", "squash", "fixup", "drop"].contains(&entry.action.as_str()) {
            return Err(tr("变基动作无效。").into());
        }
        if matches!(entry.action.as_str(), "squash" | "fixup") && !retained {
            return Err(tr("Squash/Fixup 前必须有保留的提交。").into());
        }
        if entry.action == "reword" && entry.message.trim().is_empty() {
            return Err(tr("Reword 的提交说明不能为空。").into());
        }
        if entry.action != "drop" {
            retained = true;
        }
    }
    let path = plan_path(root)?;
    operations::protect_ignored(root, &plan.base)?;
    for entry in plan.entries.iter().filter(|entry| entry.action != "drop") {
        operations::protect_ignored(root, &entry.hash)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| {
            tf(
                "无法保存变基计划，请先结束已有变基：{e}",
                &[("e", format!("{}", e))],
            )
        })?;
    file.write_all(&serde_json::to_vec(plan).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    drop(file);
    let sequence = format!("sequence.editor={}", editor_command(&path, true)?);
    let editor = format!("core.editor={}", editor_command(&path, false)?);
    let result = run(
        root,
        &[
            "-c",
            &sequence,
            "-c",
            &editor,
            "-c",
            "rebase.autoStash=false",
            "rebase",
            "--interactive",
            "--no-autostash",
            "--no-update-refs",
            &plan.base,
        ],
    );
    if !path.parent().unwrap().join("rebase-merge").exists() {
        let _ = fs::remove_file(&path);
    }
    result.map(|_| ())
}
pub fn resume(root: &Path, action: &str) -> Result<()> {
    let path = plan_path(root)?;
    let editor = if path.is_file() {
        format!("core.editor={}", editor_command(&path, false)?)
    } else {
        "core.editor=true".into()
    };
    let result = run(root, &["-c", &editor, "rebase", action]);
    if !path.parent().unwrap().join("rebase-merge").exists() {
        let _ = fs::remove_file(&path);
    }
    result.map(|_| ())
}
// Invoked only by Git's sequence/message editor. No shell command comes from a commit message.
pub fn editor(plan_file: &Path, target: &Path, sequence: bool) -> Result<()> {
    let plan_file = fs::canonicalize(plan_file).map_err(|e| e.to_string())?;
    let target = fs::canonicalize(target).map_err(|e| e.to_string())?;
    let git_dir = plan_file.parent().ok_or(tr("计划路径无效。"))?;
    let expected = if sequence {
        git_dir.join("rebase-merge/git-rebase-todo")
    } else {
        git_dir.join("COMMIT_EDITMSG")
    };
    if target != expected {
        return Err(tr("Git 编辑目标与变基计划不匹配。").into());
    }
    let plan: RebasePlan =
        serde_json::from_slice(&fs::read(&plan_file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if sequence {
        let mut todo = String::new();
        for entry in &plan.entries {
            oid(&entry.hash)?;
            if !["pick", "reword", "squash", "fixup", "drop"].contains(&entry.action.as_str()) {
                return Err(tr("变基动作无效。").into());
            }
            todo.push_str(&format!("{} {}\n", entry.action, entry.hash));
        }
        fs::write(target, todo).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let done = fs::read_to_string(git_dir.join("rebase-merge/done")).map_err(|e| e.to_string())?;
    let last = done
        .lines()
        .filter(|l| !l.starts_with('#'))
        .next_back()
        .unwrap_or("");
    if let Some(hash) = last.split_whitespace().nth(1) {
        if let Some(entry) = plan
            .entries
            .iter()
            .find(|e| e.hash.starts_with(hash) && e.action == "reword")
        {
            fs::write(target, format!("{}\n", entry.message)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
