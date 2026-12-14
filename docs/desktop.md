# 独立桌面应用

## 项目边界

`desktop/` 为当前 Rust 应用；Cargo 为默认构建入口。只包含 Git 客户端功能，不包含通用代码编辑器、编译器、调试器或 IDE 平台。`legacy/codex-plugin/` 是已归档的旧插件实现。

## 窗口与快捷键

Commit 位于左侧，Diff 位于中央，Git / Log 位于底部。拖动分隔线调整大小；Ctrl+D 放大 Diff，Esc 返回。Ctrl+O 打开仓库；F5 刷新；Alt+0 与 Alt+9 切换工具窗口；Ctrl+K 显示 Commit；Ctrl+Enter 提交；Ctrl+Shift+K 打开 Push。提交说明可编辑，代码区域只读。

项目以 Git 工作树根目录为单位，关联 Worktree 具有各自的索引和草稿。打开路径通过 `git rev-parse --show-toplevel` 解析，不递归扫描磁盘。状态由 Git 的 porcelain 输出提供。

单击文件名、图标或旁边的空白区域即可预览。双击同一文件或按 Enter 放大 Diff。点目录箭头或双击目录名切换展开状态。文件树和日志支持上下方向键、Home 和 End，文件树还可用左右方向键进出目录。Ctrl 和 Shift 多选按展开、筛选后的文件顺序计算。行尾按钮操作悬停的文件或目录，筛选后的目录只处理匹配文件。标题栏中的“暂存全部”和“取消全部暂存”仍作用于整个仓库。

并排比较时，左右两侧使用各自的行号。增删行由中间的色带连接，缺少内容的一侧只画定位线。滚动时按对应的变更区间定位。F7 和 Shift+F7 在相邻的改动之间移动，同一段 Git 补丁里的多个改动也可以分别定位。统一视图按删除、添加的顺序显示每个变更块。

Diff 先显示可用预览，同时单独向 Git 核对。核对期间可以勾选改动行，核对成功后才能执行按行或按块暂存。若内容变化或读取失败，程序会清除原来的勾选。日志和 Diff 分别读取最新选择，迟到的查询结果会被丢弃。切回最近浏览过的文件时会先复用内存中的预览，仍需经过同样的核对。

当 PATH 中排在首位的 Git 是 `%ProgramFiles%\Git\cmd\git.exe`，且同一安装中存在 `mingw64\bin\git.exe`，无标准输入的 `diff`、`show`、`ls-files` 查询会按 [Git for Windows 启动器说明](https://gitforwindows.org/git-wrapper.html) 使用主程序的绝对路径。程序不会修改系统 PATH。其他安装方式及写操作保留原有 Git 调用方式。

“文件、视图、Git、帮助”与应用名称、最小化、最大化和关闭按钮位于同一条窗口标题栏；空白处可拖动，双击可最大化或还原。项目、分支和同步按钮放在下一行。Git 下拉菜单按操作类别分组，避免单列菜单超出窗口。中英文使用相同的菜单层级。

## Git 操作

写操作先核对当前 HEAD、引用、索引和改动文件内容是否仍与界面所审阅的状态一致。路径按字面量处理；不把文件名、分支名或提交说明拼入 Shell。批量暂存通过 NUL 分隔的标准输入传递路径。Git hooks 与现有签名设置继续由系统 Git 执行。

普通 Push 指定源提交和目标分支，禁用隐式 mirror、force 与 follow-tags。Force Push 的审阅另行读取远端目标提交，执行时使用显式租约。远端变动、源提交或推送地址变化都会拒绝旧操作。

Merge / Rebase 等遇到冲突后保留 Git 原生状态，可逐块接受 Ours / Theirs / Both、预览完整结果、暂存解决结果、继续或中止。交互式变基使用 Git 自己的 sequencer；应用只提供提交顺序和消息编辑协议。当前交互式表格支持线性历史的 Pick / Reword / Squash / Fixup / Drop，不支持保留合并拓扑的交互式编辑。

Shelf 保存为本仓库 `refs/git-workbench/shelves/` 中的独立备份，区别于 Stash 列表。Unshelve 恢复工作区及暂存区并保留备份。未跟踪文件需先暂存才能 Shelve。补丁导出目标为新文件，防止覆盖已有文件。

## GitHub / GitLab

在 Pull Requests → Accounts 配置服务 API 地址、仓库路径及令牌。GitHub 默认 `https://api.github.com`；GitLab 默认 `https://gitlab.com/api/v4`，支持自建实例地址。令牌通过 Windows Credential Manager 保存，不写入仓库或应用偏好文件。

所有远程写操作在应用中明确确认后执行。评审与合并前重新读取源提交和目标分支；代码变化后必须重新审阅。GitLab 的 Request Changes 使用独立 GraphQL mutation，不发布其他待审草稿；服务端拒绝时明确报告。批量代码评审在 GitLab 19.7+ 使用指定 ID 的批量发布，旧版逐条发布指定 ID。网络结果不明确时保留本地草稿并锁定重试，要求先核对服务端，避免重复评论。

托管服务的账号权限、保护规则、CI 与合并策略以服务端结果为准。应用不会绕过分支保护。当前检出 PR/MR 要求选择已配置的目标仓库远端，新建 `review/<number>` 分支。

## 性能和验证

单进程原生窗口，后台线程执行 Git、API 请求和语法高亮，空闲时按事件重绘。日志每批 100 条；Git / HTTP 单次响应有大小上限；状态校验流式读取文件，不为大二进制文件生成并常驻完整 patch。

仓库状态、HEAD、当前分支和上游通过一次 porcelain v2 查询取得；引用、Stash、远端和 Git 内部路径由三个短期后台任务读取。索引、改动内容及目录链接仍完整校验，写操作不使用过期的启动缓存。`scripts/desktop-startup-benchmark.ps1 -Repository <目录>` 可测量原生窗口显示、仓库就绪和初始日志完成时间；省略目录可测欢迎窗口，使用隔离偏好且不修改被测仓库。

应用只保留上次项目的一份状态视图，改动文件、分支和 Stash 各不超过 2,000 条。重启时先恢复该项目的文件树，后台重新读取仓库；核对期间显示加载提示，禁用 Git 写操作。核对失败会丢弃旧视图并显示错误。缓存不包含文件正文、Diff、令牌或额外后台服务。首次打开或超过缓存上限的仓库仍需等待系统 Git。启动测量脚本返回的 `SavedState` 可通过 `-RestoreState <文件>` 重测恢复过程。

开发预览版完整窗口小仓库实测：工作集约 147 MiB，私有内存约 95 MiB；3,000 个额外改动文件约 163 / 111 MiB。该数值包含原生图形栈、字体和已打开的 Diff，不能代表所有仓库或设备。正式发布前需继续完成大历史仓库、真实账号与长期使用测试。

`cargo test` 使用临时仓库及回环 HTTP 服务；`desktop-rebase-smoke.ps1` 验证原生 EXE 与真实 Git 的变基编辑器协议；`desktop-smoke.ps1` 由应用自己的渲染器输出截图并采样内存，不接管浏览器或其他程序。

## 对照来源

- [Git4Idea backend 动作定义](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/backend/resources/intellij.vcs.git.backend.xml)
- [Git4Idea shared 动作定义](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/shared/resources/intellij.vcs.git.shared.xml)
- [GitHub 评审 REST API](https://docs.github.com/en/rest/pulls/reviews)
- [GitHub 评审讨论 GraphQL](https://docs.github.com/en/graphql/reference/pulls)
- [GitLab Merge Requests](https://docs.gitlab.com/api/merge_requests/)
- [GitLab Draft Notes](https://docs.gitlab.com/api/draft_notes/)
- [GitLab Discussions](https://docs.gitlab.com/api/discussions/)
