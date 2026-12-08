# Git4Idea 动作逐项对照

依据社区版固定提交 `4fcaef298f3f1336317d2e9cb8e99e3788ac58aa` 的 backend/shared/frontend 动作定义生成，共 122 项。此表记录入口覆盖，不表示底层算法、所有边界或交互已经与 IDEA 等同。

原生实现入口：`desktop/ui.rs`、`desktop/actions_ui.rs`、`desktop/git.rs`、`desktop/operations.rs`、`desktop/rebase.rs`。PR/MR 属于另一个能力范围，见 `desktop-parity.md`。

| IDEA 动作 | 状态 | 说明 |
| --- | --- | --- |
| `Git.Init` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Log` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.BrowseRepoAtRevision` | 部分覆盖 | 可查看提交文件及 Diff；没有完整历史目录浏览器 |
| `Git.CheckoutRevision` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CreateNewBranch` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CreateNewTag` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.PushUpToCommit` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Reset.In.Log` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Revert.In.Log` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Uncommit` | 部分覆盖 | 通过 Soft Reset 保留改动；无独立 Uncommit 动作 |
| `Git.Reword.Commit` | 部分覆盖 | 可通过交互式变基 Reword；不是选中提交的独立入口 |
| `Git.Squash.Commits` | 部分覆盖 | 可通过交互式变基 Squash；不支持任意多选 |
| `Git.Drop.Commits` | 部分覆盖 | 可通过交互式变基 Drop；不支持任意多选 |
| `Git.Show.WorkingTrees` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CreateNewWorkingTree` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Drop.Selected.Changes` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.InMemory.Extract.Selected.Changes` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.New.Branch.In.Log` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Log.Branches.Change.Branch.Filter` | 部分覆盖 | 单个分支筛选，未覆盖 IDEA 全部分支过滤组合 |
| `Git.Log.Branches.Navigate.Log.To.Selected.Branch` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Log.Hide.Branches` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Log.Branches.Change.Branch.Filter.On.Selection` | 部分覆盖 | 点击分支筛选；未提供可切换的跟随行为 |
| `Git.Log.Branches.Navigate.Log.To.Branch.On.Selection` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Fixup.To.Commit` | 部分覆盖 | 可通过交互式变基 Fixup；无目标提交快捷入口 |
| `Git.Squash.Into.Commit` | 部分覆盖 | 可通过交互式变基 Squash；无目标提交快捷入口 |
| `Git.Interactive.Rebase` | 部分覆盖 | 线性历史，最多 500 个提交；不保留 merge 拓扑 |
| `Git.Commit.And.Push.Executor` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Add` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CompareWithBranch` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Cleanup.Branches` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Rebase.Abort` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Rebase.Continue` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Rebase.Skip` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Merge.Commit` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Merge.Abort` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Unstash` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Pull` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Fetch` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Unshallow` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Merge` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Rebase` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.ResolveConflicts` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.RevertResolved` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Branches` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Tag` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Reset` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Configure.Remotes` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Clone` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Revert.Abort` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CherryPick.Continue` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.CherryPick.Abort` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `git.update.force.pushed.branch` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.FindMergedLocalBranches` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.PrefillRecentPushTargets` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Ref.Compare.With` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Ref.Diff.With.Local` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Rename.Local.Branch` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Tag.Push` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.ShowBranches` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Toolbar.ShowMoreActions` | 部分覆盖 | 原生 Git 菜单已提供主要动作；条目和分组仍未全部对应 |
| `Git.Log.Show.Command` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.AddCommitToRemoteBranch` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.PushSelectedCommits` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.CreateNewBranch.FromCommit` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Log.HighlightCherryPickedCommits` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.OpenExcludeFile` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `git4idea.commands.TestGitHttpLoginDialogAction` | 宿主相关 / 待对应 | IDEA 内部测试动作，不属于面向用户的 Git 能力 |
| `CopyPathFromRepositoryRootProvider` | 宿主相关 / 待对应 | IDEA 复制路径扩展；原生文件菜单尚未对应 |
| `Git.Show.Stage` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Commit.Stage` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Enable` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Disable` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Add` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Add.No.Content` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Reset` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Revert` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.AcceptTheirs` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.AcceptYours` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Merge` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.ThreeSideDiff` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.ToggleIgnored` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.ToggleCommitAll` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Add.All` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Add.Tracked` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Show.Staged` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Show.Local` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Compare.Local.Staged` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Compare.Staged.Local` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stage.Compare.Staged.Head` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Compare.Three.Versions` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stage.Stash.Files` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.ChangesView.Merge` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.ChangesView.AcceptTheirs` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.ChangesView.AcceptYours` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Silently` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `Git.Stash.Pop` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Apply` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.UnstashAs` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Drop` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Clear` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Show.Stash` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Refresh` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.Stash.Toggle.Split.Preview` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `main.toolbar.git.MergeRebase` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `gpg.agent.configuration` | 宿主相关 / 待对应 | 保留系统 Git/GPG 配置；不修改操作系统代理服务 |
| `Git.Branches.Popup.Fetch` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.Remove` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.Open` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.Refresh` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.Prune` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.ToggleLock` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |
| `Git.WorkingTrees.OpenReview` | 部分覆盖 | PR/MR 可检出到新分支；没有 Worktree 内专门的评审入口 |
| `git.branches.show.tags` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `git.branches.popup.filter.by.action` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `git.branches.popup.filter.by.repository` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `git.branches.group.by.directory` | 部分覆盖 | 按目录分组；当前没有关闭分组的设置 |
| `git.branches.group.by.repository` | 部分覆盖 | 项目切换；不同时显示多仓库联合分支树 |
| `git.branches.show.recent` | 待补齐 | 当前没有完整对应入口，不计为已完成 |
| `git.branches.popup.resize` | 部分覆盖 | 面板可调整尺寸；没有独立 IDEA 分支弹窗 |
| `Git.Checkout.Update` | 部分覆盖 | 检出与更新分别执行；没有组合 Checkout and Update 动作 |
| `main.toolbar.git.Branches` | 已接入 | 对应原生菜单、文件树或 Git 工具窗口；边界以迁移验收为准 |

来源：
- [backend](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/backend/resources/intellij.vcs.git.backend.xml)
- [shared](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/shared/resources/intellij.vcs.git.shared.xml)
- [frontend](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/frontend/resources/intellij.vcs.git.frontend.xml)
