use super::*;
use tempfile::TempDir;

fn repository() -> TempDir {
    let directory = tempfile::tempdir().unwrap();
    run(directory.path(), &["init", "-b", "main"]).unwrap();
    run(directory.path(), &["config", "core.autocrlf", "false"]).unwrap();
    run(directory.path(), &["config", "user.name", "Desktop Test"]).unwrap();
    run(
        directory.path(),
        &["config", "user.email", "test@example.invalid"],
    )
    .unwrap();
    directory
}
fn perform(root: &Path, operation: Advanced) -> Result<()> {
    mutate(root, &snapshot(root)?.version, &Action::Advanced(operation))
}

#[test]
fn snapshot_reads_branch_metadata_and_preserves_change_kinds() {
    let repo = repository();
    let root = repo.path();
    let initial = snapshot(root).unwrap();
    assert_eq!(initial.branch, "main");
    assert!(initial.head.is_empty());
    assert!(initial.upstream.is_empty());
    for name in ["原有 文件.txt", "staged.txt", "working.txt", "deleted.txt"] {
        fs::write(root.join(name), "original\n").unwrap();
    }
    run(root, &["add", "."]).unwrap();
    run(root, &["commit", "-m", "fixture"]).unwrap();
    run(root, &["config", "branch.main.remote", "."]).unwrap();
    run(root, &["config", "branch.main.merge", "refs/heads/main"]).unwrap();
    fs::rename(root.join("原有 文件.txt"), root.join("[新] 文件.txt")).unwrap();
    fs::write(root.join("staged.txt"), "staged\n").unwrap();
    run(root, &["add", "-A"]).unwrap();
    fs::write(root.join("working.txt"), "working\n").unwrap();
    fs::remove_file(root.join("deleted.txt")).unwrap();
    fs::write(root.join("untracked 文件.txt"), "untracked\n").unwrap();
    let state = snapshot(root).unwrap();
    assert_eq!(state.upstream, "main");
    assert_eq!(state.head, run(root, &["rev-parse", "HEAD"]).unwrap().trim());
    let change = |name: &str| state.changes.iter().find(|change| change.path == name).unwrap();
    assert_eq!(change("[新] 文件.txt").old.as_deref(), Some("原有 文件.txt"));
    assert_eq!((change("[新] 文件.txt").index, change("[新] 文件.txt").work), ('R', ' '));
    assert_eq!((change("staged.txt").index, change("staged.txt").work), ('M', ' '));
    assert_eq!((change("working.txt").index, change("working.txt").work), (' ', 'M'));
    assert_eq!((change("deleted.txt").index, change("deleted.txt").work), (' ', 'D'));
    assert_eq!((change("untracked 文件.txt").index, change("untracked 文件.txt").work), ('?', '?'));
    assert_eq!(snapshot(root).unwrap().version, state.version);
    run(root, &["checkout", "--detach"]).unwrap();
    let detached = snapshot(root).unwrap();
    assert_eq!(detached.branch, "(detached HEAD)");
    assert_eq!(detached.head, state.head);
    assert!(detached.upstream.is_empty());
}

#[test]
fn untracked_preview_is_rechecked_when_the_file_becomes_tracked() {
    let repo = repository();
    let root = repo.path();
    let file = "新建 [file].rs";
    fs::write(root.join(file), "base\n").unwrap();
    let checked = || verify_untracked(root, file, &|| false).unwrap();
    assert_eq!(checked(), untracked_preview(root, file).unwrap());
    run(root, &["add", "--", file]).unwrap();
    assert_eq!(checked(), "");
    fs::write(root.join(file), "modified\n").unwrap();
    let patch = checked();
    assert!(patch.contains("-base\n+modified"));
    assert!(verify_untracked(root, "../outside.rs", &|| false).is_err());
}

#[test]
fn log_details_follow_the_first_parent_and_accept_empty_commits() {
    let repo = repository();
    let root = repo.path();
    let details = || {
        let head = run(root, &["rev-parse", "HEAD"]).unwrap();
        commit_details(root, head.trim()).unwrap()
    };
    commit(root, "base.txt", "base\n");
    assert_eq!(details().files, [("base.txt".to_owned(), 'A')]);
    run(root, &["commit", "--allow-empty", "-m", "empty"]).unwrap();
    assert!(details().files.is_empty());
    run(root, &["switch", "-c", "topic"]).unwrap();
    commit(root, "topic.txt", "topic\n");
    run(root, &["switch", "main"]).unwrap();
    commit(root, "main.txt", "main\n");
    run(root, &["merge", "--no-edit", "topic"]).unwrap();
    assert_eq!(details().files, [("topic.txt".to_owned(), 'A')]);
}

#[test]
fn log_details_preserve_message_statuses_and_working_files() {
    let repo = repository();
    let root = repo.path();
    commit(root, "原有 文件.txt", "original\n");
    commit(root, "remove.txt", "remove\n");
    fs::write(root.join("原有 文件.txt"), "changed\n").unwrap();
    fs::write(root.join("new.rs"), "fn added() {}\n").unwrap();
    fs::remove_file(root.join("remove.txt")).unwrap();
    run(root, &["add", "-A"]).unwrap();
    run(
        root,
        &[
            "commit",
            "-m",
            "Update files\n\nKeep the full commit message.\n第二段说明。",
        ],
    )
    .unwrap();
    let hash = run(root, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    fs::write(root.join("new.rs"), "working tree stays intact\n").unwrap();
    let before = snapshot(root).unwrap().version;
    let details = commit_details(root, &hash).unwrap();
    assert_eq!(details.author, "Desktop Test");
    assert_eq!(details.email, "test@example.invalid");
    assert!(
        details
            .message
            .contains("\n\nKeep the full commit message.\n第二段说明。")
    );
    assert!(details.files.contains(&("new.rs".into(), 'A')));
    assert!(details.files.contains(&("remove.txt".into(), 'D')));
    assert!(details.files.contains(&("原有 文件.txt".into(), 'M')));
    assert_eq!(snapshot(root).unwrap().version, before);
    assert_eq!(
        fs::read_to_string(root.join("new.rs")).unwrap(),
        "working tree stays intact\n"
    );
    assert!(commit_details(root, "--all").is_err());
}

#[test]
fn replay_and_revert_protect_files_absent_from_final_commit() {
    let repo = repository();
    let root = repo.path();
    commit(root, ".gitignore", "keep.txt\n");
    let base = run(root, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    fs::write(root.join("keep.txt"), "temporary tracked data\n").unwrap();
    run(root, &["add", "-f", "--", "keep.txt"]).unwrap();
    run(root, &["commit", "-m", "Add transient file"]).unwrap();
    run(root, &["rm", "--", "keep.txt"]).unwrap();
    run(root, &["commit", "-m", "Remove transient file"]).unwrap();
    let removed = run(root, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    run(root, &["checkout", "-b", "target", &base]).unwrap();
    commit(root, "other.txt", "target update\n");
    run(root, &["checkout", "main"]).unwrap();
    fs::write(root.join("keep.txt"), "precious ignored data\n").unwrap();
    for operation in [Advanced::Rebase("target".into()), Advanced::Revert(removed)] {
        assert!(perform(root, operation).unwrap_err().contains("被忽略"));
        assert_eq!(
            fs::read_to_string(root.join("keep.txt")).unwrap(),
            "precious ignored data\n"
        );
        assert!(!snapshot(root).unwrap().operation);
    }
}

#[test]
fn conflict_chunks_preserve_external_edits_and_stage_only_the_resolved_file() {
    let repo = repository();
    let root = repo.path();
    commit(root, "冲突 文件.txt", "before\nbase\nafter\n");
    commit(root, "unrelated.txt", "keep\n");
    run(root, &["checkout", "-b", "feature"]).unwrap();
    commit(root, "冲突 文件.txt", "before\nremote\nafter\n");
    run(root, &["checkout", "main"]).unwrap();
    commit(root, "冲突 文件.txt", "before\nlocal\nafter\n");
    assert!(perform(root, Advanced::Merge("feature".into())).is_err());
    let conflicted = snapshot(root).unwrap();
    let file = conflicted
        .changes
        .iter()
        .find(|change| change.conflict())
        .unwrap();
    assert!(!file.staged() && !file.unstaged());
    assert!(
        mutate(
            root,
            &conflicted.version,
            &Action::Stage {
                files: vec![file.path.clone()],
                unstage: false
            }
        )
        .unwrap_err()
        .contains("冲突标记")
    );
    fs::write(root.join("unrelated.txt"), "preserve uncommitted\n").unwrap();
    let stale = snapshot(root).unwrap();
    let content = fs::read_to_string(root.join("冲突 文件.txt"))
        .unwrap()
        .replace("before\n", "manually edited before\n");
    fs::write(root.join("冲突 文件.txt"), &content).unwrap();
    let action = Action::Advanced(Advanced::ResolveChunks {
        file: "冲突 文件.txt".into(),
        choices: vec![conflict::Choice::Both],
    });
    assert!(
        mutate(root, &stale.version, &action)
            .unwrap_err()
            .contains("修改")
    );
    assert_eq!(
        fs::read_to_string(root.join("冲突 文件.txt")).unwrap(),
        content
    );
    mutate(root, &snapshot(root).unwrap().version, &action).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("冲突 文件.txt")).unwrap(),
        "manually edited before\nlocal\nremote\nafter\n"
    );
    assert!(run(root, &["ls-files", "--unmerged"]).unwrap().is_empty());
    assert_eq!(
        run(root, &["diff", "--cached", "--name-only"])
            .unwrap()
            .trim(),
        "冲突 文件.txt"
    );
    assert_eq!(
        fs::read_to_string(root.join("unrelated.txt")).unwrap(),
        "preserve uncommitted\n"
    );
    perform(root, Advanced::Continue).unwrap();
    assert!(!snapshot(root).unwrap().operation);
}

#[test]
fn selected_stash_branch_and_clear_preserve_unselected_work() {
    let repo = repository();
    let root = repo.path();
    commit(root, "first.txt", "base\n");
    commit(root, "second.txt", "base\n");
    fs::write(root.join("first.txt"), "selected\n").unwrap();
    fs::write(root.join("second.txt"), "keep working\n").unwrap();
    perform(root, Advanced::StashFiles(vec!["first.txt".into()])).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("first.txt")).unwrap(),
        "base\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("second.txt")).unwrap(),
        "keep working\n"
    );
    run(root, &["restore", "--", "second.txt"]).unwrap();
    let state = snapshot(root).unwrap();
    let (reference, hash, _) = state.stashes[0].clone();
    perform(
        root,
        Advanced::StashBranch {
            reference,
            hash,
            branch: "restored".into(),
        },
    )
    .unwrap();
    assert_eq!(snapshot(root).unwrap().branch, "restored");
    assert!(snapshot(root).unwrap().stashes.is_empty());
    assert_eq!(
        fs::read_to_string(root.join("first.txt")).unwrap(),
        "selected\n"
    );
    run(root, &["stash", "push", "-m", "one"]).unwrap();
    fs::write(root.join("second.txt"), "two\n").unwrap();
    run(root, &["stash", "push", "-m", "two"]).unwrap();
    perform(root, Advanced::StashClear).unwrap();
    assert!(snapshot(root).unwrap().stashes.is_empty());
    assert!(snapshot(root).unwrap().changes.is_empty());
}

#[test]
fn file_history_and_annotation_follow_renames_without_writing() {
    let repo = repository();
    let root = repo.path();
    commit(root, "旧名字 file.txt", "first\n");
    let original = run(root, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    run(root, &["mv", "--", "旧名字 file.txt", "new.txt"]).unwrap();
    run(root, &["commit", "-m", "rename"]).unwrap();
    commit(root, "new.txt", "first\nsecond\n");
    let before = snapshot(root).unwrap().version;
    let revisions = file_history(root, "new.txt").unwrap();
    assert_eq!(revisions.len(), 3);
    assert_eq!(revisions[0].path, "new.txt");
    assert_eq!(revisions[2].path, "旧名字 file.txt");
    assert_eq!(revisions[2].hash, original);
    let lines = annotate(root, "new.txt").unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].hash, original);
    assert_eq!(lines[0].path, "旧名字 file.txt");
    assert_eq!(lines[1].text, "second");
    assert_eq!(snapshot(root).unwrap().version, before);
}

#[test]
fn conflict_versions_include_base_and_can_accept_deletion() {
    let repo = repository();
    let root = repo.path();
    commit(root, "file.txt", "base\n");
    run(root, &["checkout", "-b", "topic"]).unwrap();
    commit(root, "file.txt", "topic\n");
    run(root, &["checkout", "main"]).unwrap();
    run(root, &["rm", "--", "file.txt"]).unwrap();
    run(root, &["commit", "-m", "delete"]).unwrap();
    assert!(perform(root, Advanced::Merge("topic".into())).is_err());
    let versions = conflict_versions(root, "file.txt").unwrap();
    assert_eq!(versions.base.as_deref(), Some("base\n"));
    assert!(versions.ours.is_none());
    assert_eq!(versions.theirs.as_deref(), Some("topic\n"));
    perform(
        root,
        Advanced::Resolve {
            file: "file.txt".into(),
            side: "ours".into(),
        },
    )
    .unwrap();
    assert!(!root.join("file.txt").exists());
    perform(root, Advanced::Continue).unwrap();
    assert!(!snapshot(root).unwrap().operation);
}

#[test]
fn pull_modes_use_configured_upstream_and_preserve_ignored_files() {
    let source = repository();
    commit(source.path(), "base.txt", "base\n");
    let container = tempfile::tempdir().unwrap();
    let destination = container.path().join("clone");
    setup(&destination, Some(source.path().to_str().unwrap())).unwrap();
    run(&destination, &["config", "core.autocrlf", "false"]).unwrap();
    run(&destination, &["reset", "--hard", "HEAD"]).unwrap();
    run(&destination, &["config", "user.name", "Test"]).unwrap();
    run(
        &destination,
        &["config", "user.email", "test@example.invalid"],
    )
    .unwrap();
    commit(source.path(), "upstream.txt", "upstream\n");
    mutate(
        &destination,
        &snapshot(&destination).unwrap().version,
        &Action::Pull,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(destination.join("upstream.txt")).unwrap(),
        "upstream\n"
    );
    commit(&destination, "local.txt", "local\n");
    commit(source.path(), "remote.txt", "remote\n");
    perform(&destination, Advanced::PullRebase).unwrap();
    assert_eq!(
        run(&destination, &["rev-parse", "HEAD^"]).unwrap(),
        run(source.path(), &["rev-parse", "HEAD"]).unwrap()
    );
    assert!(destination.join("remote.txt").is_file());
    commit(&destination, "merge-local.txt", "local\n");
    commit(source.path(), "merge-remote.txt", "remote\n");
    perform(&destination, Advanced::PullMerge).unwrap();
    assert_eq!(
        run(&destination, &["rev-list", "-1", "--parents", "HEAD"])
            .unwrap()
            .split_whitespace()
            .count(),
        3
    );
    run(
        &destination,
        &["config", "core.excludesfile", ".git/ignore-test"],
    )
    .unwrap();
    fs::write(destination.join(".git/ignore-test"), "keep.txt\n").unwrap();
    fs::write(destination.join("keep.txt"), "precious\n").unwrap();
    commit(source.path(), "keep.txt", "remote replacement\n");
    for action in [
        Action::Pull,
        Action::Advanced(Advanced::PullRebase),
        Action::Advanced(Advanced::PullMerge),
    ] {
        assert!(
            mutate(
                &destination,
                &snapshot(&destination).unwrap().version,
                &action
            )
            .unwrap_err()
            .contains("被忽略")
        );
        assert_eq!(
            fs::read_to_string(destination.join("keep.txt")).unwrap(),
            "precious\n"
        );
    }
}

#[test]
fn stash_and_interactive_rebase_refuse_ignored_overwrite() {
    let repo = repository();
    let root = repo.path();
    commit(root, ".gitignore", "keep.txt\n");
    let base = run(root, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    fs::write(root.join("keep.txt"), "tracked\n").unwrap();
    run(root, &["add", "-f", "--", "keep.txt"]).unwrap();
    run(root, &["stash", "push", "-m", "saved"]).unwrap();
    let state = snapshot(root).unwrap();
    let (reference, hash, _) = state.stashes[0].clone();
    fs::write(root.join("keep.txt"), "precious\n").unwrap();
    for action in [
        Action::StashApply(hash.clone()),
        Action::Advanced(Advanced::StashPop { reference, hash }),
    ] {
        assert!(
            mutate(root, &snapshot(root).unwrap().version, &action)
                .unwrap_err()
                .contains("被忽略")
        );
        assert_eq!(
            fs::read_to_string(root.join("keep.txt")).unwrap(),
            "precious\n"
        );
    }
    run(root, &["add", "-f", "--", "keep.txt"]).unwrap();
    run(root, &["commit", "-m", "add temporary file"]).unwrap();
    run(root, &["rm", "--", "keep.txt"]).unwrap();
    run(root, &["commit", "-m", "remove temporary file"]).unwrap();
    fs::write(root.join("keep.txt"), "must survive\n").unwrap();
    let plan = rebase::prepare(root, &base).unwrap();
    assert!(
        perform(root, Advanced::InteractiveRebase(plan))
            .unwrap_err()
            .contains("被忽略")
    );
    assert_eq!(
        fs::read_to_string(root.join("keep.txt")).unwrap(),
        "must survive\n"
    );
    assert!(!root.join(".git/rebase-merge").exists());
}
#[test]
fn merge_conflict_resolve_continue_and_rebase_abort() {
    let repo = repository();
    let root = repo.path();
    commit(root, "file.txt", "base\n");
    run(root, &["checkout", "-b", "topic"]).unwrap();
    commit(root, "file.txt", "topic\n");
    run(root, &["checkout", "main"]).unwrap();
    commit(root, "file.txt", "main\n");
    assert!(perform(root, Advanced::Merge("topic".into())).is_err());
    let state = snapshot(root).unwrap();
    assert!(state.operation);
    assert!(state.changes.iter().any(Change::conflict));
    perform(
        root,
        Advanced::Resolve {
            file: "file.txt".into(),
            side: "theirs".into(),
        },
    )
    .unwrap();
    perform(root, Advanced::Continue).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("file.txt")).unwrap(),
        "topic\n"
    );
    assert_eq!(
        run(root, &["rev-list", "--parents", "-1", "HEAD"])
            .unwrap()
            .split_whitespace()
            .count(),
        3
    );
    run(root, &["checkout", "topic"]).unwrap();
    commit(root, "file.txt", "topic again\n");
    run(root, &["checkout", "main"]).unwrap();
    commit(root, "file.txt", "main again\n");
    let before = run(root, &["rev-parse", "HEAD"]).unwrap();
    assert!(perform(root, Advanced::Rebase("topic".into())).is_err());
    assert!(snapshot(root).unwrap().operation);
    perform(root, Advanced::Abort).unwrap();
    assert_eq!(run(root, &["rev-parse", "HEAD"]).unwrap(), before);
    assert!(snapshot(root).unwrap().changes.is_empty());
}
#[test]
fn partial_lines_leave_other_hunks_out_of_the_index() {
    let repo = repository();
    let root = repo.path();
    let original = (0..90).map(|n| format!("line {n}\n")).collect::<String>();
    commit(root, "file.txt", &original);
    fs::write(
        root.join("file.txt"),
        original
            .replace("line 2\n", "first change\n")
            .replace("line 80\n", "second change\n"),
    )
    .unwrap();
    perform(
        root,
        Advanced::Lines {
            file: "file.txt".into(),
            lines: [(true, 3), (false, 3)].into(),
            unstage: false,
        },
    )
    .unwrap();
    let staged = run(root, &["diff", "--cached"]).unwrap();
    assert!(staged.contains("first change"));
    assert!(!staged.contains("second change"));
    perform(
        root,
        Advanced::Lines {
            file: "file.txt".into(),
            lines: [(true, 3), (false, 3)].into(),
            unstage: true,
        },
    )
    .unwrap();
    assert!(run(root, &["diff", "--cached"]).unwrap().is_empty());
    assert!(
        fs::read_to_string(root.join("file.txt"))
            .unwrap()
            .contains("second change")
    );
}

#[test]
fn partial_lines_commit_only_selected_replacements_and_preserve_working_files() {
    let repo = repository();
    let root = repo.path();
    commit(root, "中文 name.txt", "one\ntwo\nthree\nfour\n");
    let working = "ONE\ntwo\nTHREE\nfour\n";
    fs::write(root.join("中文 name.txt"), working).unwrap();
    perform(
        root,
        Advanced::Lines {
            file: "中文 name.txt".into(),
            lines: [(true, 1), (false, 1)].into(),
            unstage: false,
        },
    )
    .unwrap();
    assert_eq!(
        run(root, &["show", ":中文 name.txt"]).unwrap(),
        "ONE\ntwo\nthree\nfour\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("中文 name.txt")).unwrap(),
        working
    );
    let state = snapshot(root).unwrap();
    mutate(
        root,
        &state.version,
        &Action::Commit("Selected replacement".into()),
    )
    .unwrap();
    assert_eq!(
        run(root, &["show", "HEAD:中文 name.txt"]).unwrap(),
        "ONE\ntwo\nthree\nfour\n"
    );
    assert!(run(root, &["diff"]).unwrap().contains("+THREE"));
    assert!(run(root, &["diff", "--cached"]).unwrap().is_empty());
}

#[test]
fn partial_lines_handle_new_deleted_files_crlf_and_missing_final_newline() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base", "base\n");
    fs::write(root.join("new.txt"), "one\r\ntwo\r\nlast").unwrap();
    perform(
        root,
        Advanced::Lines {
            file: "new.txt".into(),
            lines: [(false, 1)].into(),
            unstage: false,
        },
    )
    .unwrap();
    assert_eq!(run(root, &["show", ":new.txt"]).unwrap(), "one\r\n");
    assert_eq!(
        fs::read(root.join("new.txt")).unwrap(),
        b"one\r\ntwo\r\nlast"
    );
    run(root, &["add", "new.txt"]).unwrap();
    perform(
        root,
        Advanced::Lines {
            file: "new.txt".into(),
            lines: [(false, 2)].into(),
            unstage: true,
        },
    )
    .unwrap();
    assert_eq!(run(root, &["show", ":new.txt"]).unwrap(), "one\r\nlast");
    perform(
        root,
        Advanced::Lines {
            file: "new.txt".into(),
            lines: [(false, 1), (false, 2)].into(),
            unstage: true,
        },
    )
    .unwrap();
    assert!(run(root, &["ls-files", "--error-unmatch", "new.txt"]).is_err());
    commit(root, "deleted.txt", "one\ntwo\nthree\n");
    fs::remove_file(root.join("deleted.txt")).unwrap();
    perform(
        root,
        Advanced::Lines {
            file: "deleted.txt".into(),
            lines: [(true, 2)].into(),
            unstage: false,
        },
    )
    .unwrap();
    assert_eq!(
        run(root, &["show", ":deleted.txt"]).unwrap(),
        "one\nthree\n"
    );
    assert!(!root.join("deleted.txt").exists());
    perform(
        root,
        Advanced::Lines {
            file: "deleted.txt".into(),
            lines: [(true, 1), (true, 2)].into(),
            unstage: false,
        },
    )
    .unwrap();
    assert!(run(root, &["ls-files", "--error-unmatch", "deleted.txt"]).is_err());
    perform(
        root,
        Advanced::Lines {
            file: "deleted.txt".into(),
            lines: [(true, 2)].into(),
            unstage: true,
        },
    )
    .unwrap();
    assert_eq!(run(root, &["show", ":deleted.txt"]).unwrap(), "two\n");
}

#[test]
fn partial_lines_reject_stale_choices_and_handle_offsets_across_hunks() {
    let repo = repository();
    let root = repo.path();
    let original = (1..=90)
        .map(|line| format!("line {line}\n"))
        .collect::<String>();
    commit(root, "file.txt", &original);
    let working = original
        .replace("line 2\n", "first\nextra\n")
        .replace("line 80\n", "last\n");
    fs::write(root.join("file.txt"), &working).unwrap();
    let selection = [(true, 2), (false, 2), (false, 3), (true, 80), (false, 81)].into();
    perform(
        root,
        Advanced::Lines {
            file: "file.txt".into(),
            lines: selection,
            unstage: false,
        },
    )
    .unwrap();
    assert_eq!(run(root, &["show", ":file.txt"]).unwrap(), working);
    perform(
        root,
        Advanced::Lines {
            file: "file.txt".into(),
            lines: [(true, 2), (false, 2), (false, 3)].into(),
            unstage: true,
        },
    )
    .unwrap();
    assert_eq!(
        run(root, &["show", ":file.txt"]).unwrap(),
        original.replace("line 80\n", "last\n")
    );
    let before = run(root, &["write-tree"]).unwrap();
    assert!(
        perform(
            root,
            Advanced::Lines {
                file: "file.txt".into(),
                lines: [(false, 500)].into(),
                unstage: false
            }
        )
        .is_err()
    );
    assert_eq!(run(root, &["write-tree"]).unwrap(), before);
    let stale = snapshot(root).unwrap();
    fs::write(root.join("file.txt"), "external change\n").unwrap();
    assert!(
        mutate(
            root,
            &stale.version,
            &Action::Advanced(Advanced::Lines {
                file: "file.txt".into(),
                lines: [(false, 2)].into(),
                unstage: false
            })
        )
        .is_err()
    );
    assert_eq!(run(root, &["write-tree"]).unwrap(), before);
}
#[test]
fn cherry_pick_revert_reset_and_branch_tag_lifecycle() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base", "base");
    run(root, &["checkout", "-b", "topic"]).unwrap();
    commit(root, "feature", "feature");
    let sha = run(root, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    run(root, &["checkout", "main"]).unwrap();
    perform(root, Advanced::CherryPick(sha)).unwrap();
    assert!(root.join("feature").exists());
    perform(
        root,
        Advanced::Tag {
            name: "v-test".into(),
            target: "HEAD".into(),
            message: "annotated".into(),
        },
    )
    .unwrap();
    assert_eq!(
        run(root, &["cat-file", "-t", "v-test"]).unwrap().trim(),
        "tag"
    );
    perform(root, Advanced::Revert("HEAD".into())).unwrap();
    assert!(!root.join("feature").exists());
    perform(
        root,
        Advanced::Reset {
            target: "HEAD~1".into(),
            mode: ResetMode::Soft,
        },
    )
    .unwrap();
    assert!(snapshot(root).unwrap().changes.iter().any(Change::staged));
    perform(
        root,
        Advanced::Reset {
            target: "HEAD".into(),
            mode: ResetMode::Mixed,
        },
    )
    .unwrap();
    assert!(!snapshot(root).unwrap().changes.iter().any(Change::staged));
    perform(
        root,
        Advanced::Reset {
            target: "HEAD".into(),
            mode: ResetMode::Hard,
        },
    )
    .unwrap();
    assert!(root.join("feature").exists());
    perform(
        root,
        Advanced::RenameBranch {
            old: "topic".into(),
            new: "renamed".into(),
        },
    )
    .unwrap();
    assert!(perform(root, Advanced::DeleteBranch("renamed".into())).is_err());
    perform(root, Advanced::Merge("renamed".into())).unwrap();
    perform(root, Advanced::DeleteBranch("renamed".into())).unwrap();
    perform(root, Advanced::DeleteTag("v-test".into())).unwrap();
}
#[test]
fn large_binary_changes_are_streamed_for_snapshot_validation() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base", "base");
    fs::write(root.join("binary.dat"), vec![42u8; 10 * 1024 * 1024]).unwrap();
    let before = snapshot(root).unwrap();
    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(root.join("binary.dat"))
        .unwrap();
    file.write_all(b"changed").unwrap();
    drop(file);
    assert_ne!(before.version, snapshot(root).unwrap().version);
    let state = snapshot(root).unwrap();
    mutate(
        root,
        &state.version,
        &Action::Stage {
            files: vec!["binary.dat".into()],
            unstage: false,
        },
    )
    .unwrap();
    assert!(snapshot(root).unwrap().changes.iter().any(Change::staged));
}

#[test]
fn force_with_explicit_lease_rejects_unreviewed_remote_commits() {
    let repo = repository();
    let root = repo.path();
    commit(root, "one", "one");
    let remote = tempfile::tempdir().unwrap();
    run(remote.path(), &["init", "--bare"]).unwrap();
    run(
        root,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    )
    .unwrap();
    run(root, &["push", "origin", "HEAD:refs/heads/main"]).unwrap();
    let original = run(root, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    commit(root, "two", "two");
    let preview = push_preview(root, "origin", "main").unwrap();
    run(root, &["push", "origin", "HEAD:refs/heads/main"]).unwrap();
    let remote_new = run(remote.path(), &["rev-parse", "refs/heads/main"]).unwrap();
    perform(root, Advanced::Amend("amended".into())).unwrap();
    assert!(
        perform(
            root,
            Advanced::ForcePush {
                preview: push_preview(root, "origin", "main").unwrap(),
                expected: original
            }
        )
        .is_err()
    );
    assert_eq!(
        run(remote.path(), &["rev-parse", "refs/heads/main"]).unwrap(),
        remote_new
    );
    assert!(
        perform(
            root,
            Advanced::ForcePush {
                preview,
                expected: remote_new.trim().into()
            }
        )
        .is_err()
    );
    perform(
        root,
        Advanced::ForcePush {
            preview: push_preview(root, "origin", "main").unwrap(),
            expected: remote_new.trim().into(),
        },
    )
    .unwrap();
    assert_eq!(
        run(remote.path(), &["rev-parse", "refs/heads/main"]).unwrap(),
        run(root, &["rev-parse", "HEAD"]).unwrap()
    );
}

#[test]
fn merge_rebase_and_hard_reset_do_not_overwrite_ignored_files() {
    let repo = repository();
    let root = repo.path();
    commit(root, ".gitignore", "config.env\n");
    run(root, &["checkout", "-b", "target"]).unwrap();
    fs::write(root.join("config.env"), "tracked configuration").unwrap();
    run(root, &["add", "-f", "config.env"]).unwrap();
    run(root, &["commit", "-m", "tracked config"]).unwrap();
    run(root, &["checkout", "main"]).unwrap();
    fs::write(root.join("config.env"), "local secret").unwrap();
    for operation in [
        Advanced::Merge("target".into()),
        Advanced::Rebase("target".into()),
        Advanced::Reset {
            target: "target".into(),
            mode: ResetMode::Hard,
        },
    ] {
        assert!(perform(root, operation).unwrap_err().contains("忽略"));
        assert_eq!(
            fs::read_to_string(root.join("config.env")).unwrap(),
            "local secret"
        );
    }
}

#[test]
fn shelves_restore_index_and_keep_a_persistent_backup() {
    let repo = repository();
    let root = repo.path();
    commit(root, "file", "base\n");
    fs::write(root.join("file"), "staged\n").unwrap();
    run(root, &["add", "file"]).unwrap();
    fs::write(root.join("file"), "working\n").unwrap();
    perform(root, Advanced::Shelve("review later".into())).unwrap();
    assert!(snapshot(root).unwrap().changes.is_empty());
    let shelf = run(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)",
            "refs/git-workbench/shelves",
        ],
    )
    .unwrap();
    let (reference, hash) = shelf.trim().split_once('\t').unwrap();
    perform(
        root,
        Advanced::Unshelve {
            reference: reference.into(),
            hash: hash.into(),
        },
    )
    .unwrap();
    assert_eq!(fs::read_to_string(root.join("file")).unwrap(), "working\n");
    assert_eq!(run(root, &["show", ":file"]).unwrap(), "staged\n");
    assert!(run(root, &["rev-parse", "--verify", reference]).is_ok());
}
fn commit(root: &Path, file: &str, content: &str) {
    fs::write(root.join(file), content).unwrap();
    run(root, &["add", "--", file]).unwrap();
    run(root, &["commit", "-m", "fixture"]).unwrap();
}
#[test]
fn staged_only_commit_unstage_unborn_and_literal_filenames() {
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("[a] 中文.txt"), "first\n").unwrap();
    fs::write(root.join("other.txt"), "keep\n").unwrap();
    let state = snapshot(root).unwrap();
    mutate(
        root,
        &state.version,
        &Action::Stage {
            files: vec!["[a] 中文.txt".into()],
            unstage: false,
        },
    )
    .unwrap();
    let state = snapshot(root).unwrap();
    mutate(
        root,
        &state.version,
        &Action::Stage {
            files: vec!["[a] 中文.txt".into()],
            unstage: true,
        },
    )
    .unwrap();
    assert!(root.join("[a] 中文.txt").exists());
    let state = snapshot(root).unwrap();
    mutate(
        root,
        &state.version,
        &Action::Stage {
            files: vec!["[a] 中文.txt".into()],
            unstage: false,
        },
    )
    .unwrap();
    let state = snapshot(root).unwrap();
    mutate(root, &state.version, &Action::Commit("initial".into())).unwrap();
    assert!(
        run(root, &["ls-tree", "--name-only", "HEAD"])
            .unwrap()
            .contains("[a] 中文.txt")
    );
    assert!(
        !run(root, &["ls-tree", "--name-only", "HEAD"])
            .unwrap()
            .contains("other.txt")
    );
}
#[test]
fn stale_content_and_path_traversal_are_rejected() {
    let repo = repository();
    let root = repo.path();
    commit(root, "a.txt", "original\n");
    fs::write(root.join("a.txt"), "change\n").unwrap();
    let state = snapshot(root).unwrap();
    fs::write(root.join("a.txt"), "newest\n").unwrap();
    assert!(
        mutate(
            root,
            &state.version,
            &Action::Stage {
                files: vec!["a.txt".into()],
                unstage: false
            }
        )
        .is_err()
    );
    for file in [
        "../outside",
        "C:/file",
        "a/../../b",
        ".git/config",
        "a/.. /file",
    ] {
        assert!(checked_path(root, file).is_err(), "{file}");
    }
    let state = snapshot(root).unwrap();
    assert!(
        mutate(
            root,
            &state.version,
            &Action::Stage {
                files: vec!["missing.txt".into()],
                unstage: false
            }
        )
        .is_err()
    );
}
#[test]
fn rename_diff_and_history_are_read_only() {
    let repo = repository();
    let root = repo.path();
    commit(root, "old.txt", "text\n");
    run(root, &["mv", "old.txt", "new.txt"]).unwrap();
    let state = snapshot(root).unwrap();
    assert_eq!(state.changes[0].old.as_deref(), Some("old.txt"));
    let patch = diff(root, "new.txt", true, None).unwrap();
    assert!(patch.contains("+text"));
    assert_eq!(snapshot(root).unwrap().version, state.version);
    assert_eq!(history(root, "HEAD", 0).unwrap().len(), 1);
    assert_eq!(commit_files(root, &state.head).unwrap(), vec!["old.txt"]);
    mutate(
        root,
        &state.version,
        &Action::Stage {
            files: vec!["new.txt".into()],
            unstage: true,
        },
    )
    .unwrap();
    assert!(root.join("new.txt").exists());
}
#[test]
fn push_has_explicit_target_and_never_forces_diverged_remote() {
    let repo = repository();
    let root = repo.path();
    commit(root, "a.txt", "one\n");
    let remote = tempfile::tempdir().unwrap();
    run(remote.path(), &["init", "--bare"]).unwrap();
    run(
        root,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    )
    .unwrap();
    run(root, &["config", "remote.origin.mirror", "true"]).unwrap();
    run(root, &["config", "push.default", "matching"]).unwrap();
    run(
        root,
        &["config", "remote.origin.push", "+refs/heads/*:refs/heads/*"],
    )
    .unwrap();
    run(root, &["branch", "private"]).unwrap();
    let preview = push_preview(root, "origin", "main").unwrap();
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::Push {
            preview,
            upstream: true,
        },
    )
    .unwrap();
    assert!(
        run(
            remote.path(),
            &["show-ref", "--verify", "refs/heads/private"]
        )
        .is_err()
    );
    assert_eq!(snapshot(root).unwrap().upstream, "origin/main");
    let second = repository();
    run(
        second.path(),
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    )
    .unwrap();
    run(second.path(), &["fetch", "origin"]).unwrap();
    run(second.path(), &["reset", "--hard", "origin/main"]).unwrap();
    commit(second.path(), "remote.txt", "remote\n");
    run(second.path(), &["push", "origin", "main"]).unwrap();
    let remote_head = run(remote.path(), &["rev-parse", "refs/heads/main"]).unwrap();
    commit(root, "local.txt", "local\n");
    let preview = push_preview(root, "origin", "main").unwrap();
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::Push {
                preview,
                upstream: false
            }
        )
        .is_err()
    );
    assert_eq!(
        run(remote.path(), &["rev-parse", "refs/heads/main"]).unwrap(),
        remote_head
    );
}
#[test]
fn reviewed_push_rejects_changed_destination() {
    let repo = repository();
    let root = repo.path();
    commit(root, "a.txt", "one\n");
    let remote = tempfile::tempdir().unwrap();
    run(remote.path(), &["init", "--bare"]).unwrap();
    run(
        root,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    )
    .unwrap();
    let preview = push_preview(root, "origin", "main").unwrap();
    run(
        root,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "https://example.invalid/replaced.git",
        ],
    )
    .unwrap();
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::Push {
                preview,
                upstream: false
            }
        )
        .unwrap_err()
        .contains("目标")
    );
}
#[test]
fn checkout_preserves_ignored_files_and_pull_rejects_dirty_state() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base.txt", "base\n");
    run(root, &["checkout", "-b", "other"]).unwrap();
    commit(root, "keep.txt", "tracked\n");
    run(root, &["checkout", "main"]).unwrap();
    fs::write(root.join(".gitignore"), "keep.txt\n").unwrap();
    commit(root, ".gitignore", "keep.txt\n");
    fs::write(root.join("keep.txt"), "precious\n").unwrap();
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::Branch {
                name: "other".into(),
                create: false
            }
        )
        .is_err()
    );
    assert_eq!(
        fs::read_to_string(root.join("keep.txt")).unwrap(),
        "precious\n"
    );
    fs::write(root.join("base.txt"), "dirty\n").unwrap();
    assert!(mutate(root, &snapshot(root).unwrap().version, &Action::Pull).is_err());
}
#[test]
fn worktree_directory_aliases_preserve_current_and_locked_trees() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base.txt", "base\n");
    let container = tempfile::tempdir().unwrap();
    let linked = container.path().join("linked space");
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::WorktreeAdd {
            path: linked.clone(),
            branch: "linked".into(),
            create: true,
        },
    )
    .unwrap();
    let alias = fs::canonicalize(&linked).unwrap();
    // On Windows canonicalize adds a verbatim prefix and expands short names,
    // while Git's registration uses a normal path with forward slashes.
    assert!(same_directory(&alias, &linked));
    assert!(!same_directory(&container.path().join("missing"), &linked));
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::WorktreeRemove(fs::canonicalize(root).unwrap()),
        )
        .unwrap_err()
        .contains("受保护")
    );
    perform(
        root,
        Advanced::WorktreeLock {
            path: alias.clone(),
            lock: true,
        },
    )
    .unwrap();
    assert!(worktrees(root).unwrap()[1].locked);
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::WorktreeRemove(alias.clone()),
        )
        .unwrap_err()
        .contains("受保护")
    );
    perform(
        root,
        Advanced::WorktreeLock {
            path: alias.clone(),
            lock: false,
        },
    )
    .unwrap();
    assert!(
        mutate(
            &linked,
            &snapshot(&linked).unwrap().version,
            &Action::WorktreeRemove(alias.clone()),
        )
        .unwrap_err()
        .contains("受保护")
    );
    let moved = container.path().join("moved space");
    assert!(
        perform(
            &linked,
            Advanced::WorktreeMove {
                from: alias.clone(),
                to: moved.clone()
            }
        )
        .unwrap_err()
        .contains("当前工作树")
    );
    perform(
        root,
        Advanced::WorktreeMove {
            from: alias,
            to: moved.clone(),
        },
    )
    .unwrap();
    assert!(!linked.exists());
    assert_eq!(
        fs::read_to_string(moved.join("base.txt")).unwrap(),
        "base\n"
    );
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::WorktreeRemove(fs::canonicalize(&moved).unwrap()),
    )
    .unwrap();
    assert!(!moved.exists());
    assert!(root.join("base.txt").exists());
    assert!(run(root, &["show-ref", "--verify", "refs/heads/linked"]).is_ok());
}

#[test]
fn stash_apply_retains_entry_and_worktree_removal_preserves_ignored_files() {
    let repo = repository();
    let root = repo.path();
    commit(root, "base.txt", "base\n");
    fs::write(root.join("base.txt"), "changed\n").unwrap();
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::StashSave("test".into()),
    )
    .unwrap();
    let state = snapshot(root).unwrap();
    let hash = state.stashes[0].1.clone();
    mutate(root, &state.version, &Action::StashApply(hash)).unwrap();
    assert_eq!(snapshot(root).unwrap().stashes.len(), 1);
    let container = tempfile::tempdir().unwrap();
    let other = container.path().join("linked");
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::WorktreeAdd {
            path: other.clone(),
            branch: "linked".into(),
            create: true,
        },
    )
    .unwrap();
    assert_eq!(worktrees(root).unwrap().len(), 2);
    fs::write(other.join(".gitignore"), "keep\n").unwrap();
    commit(&other, ".gitignore", "keep\n");
    fs::write(other.join("keep"), "precious").unwrap();
    assert!(
        mutate(
            root,
            &snapshot(root).unwrap().version,
            &Action::WorktreeRemove(other.clone())
        )
        .is_err()
    );
    assert!(other.join("keep").exists());
    fs::remove_file(other.join("keep")).unwrap();
    mutate(
        root,
        &snapshot(root).unwrap().version,
        &Action::WorktreeRemove(other.clone()),
    )
    .unwrap();
    assert!(!other.exists());
    assert!(run(root, &["show-ref", "--verify", "refs/heads/linked"]).is_ok());
}
