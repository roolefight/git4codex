# 独立桌面应用迁移验收

目标：以 Rust 实现独立 Windows Git 客户端，低内存，布局和操作习惯参照 IDEA；包含 GitHub / GitLab PR 与评审，不包含通用代码编辑器，不依赖 IntelliJ、Codex、JVM、Node 或浏览器运行时。

当前为 GITFROMIDEA 0.9.4 开发预览。已实现不等于已达到 IDEA 的完整功能与体验；以下记录实际能力和仍需补齐的内容。

## 已实现能力

| 范围 | 应用行为 | 验证与限制 |
| --- | --- | --- |
| 原生窗口 | 左侧 Commit、中央 Diff、底部 Git / Log，分栏调整、收起、放大 | 已检查 1360×900 原生帧缓冲；需继续检查不同 DPI、主题及键盘操作 |
| 项目与 Worktree | 项目切换、独立草稿；新建或复用分支、打开、锁定、移动、修复、清理登记、移除 | 直接调用 Git 识别根目录；不递归扫描磁盘，不移除含忽略文件的工作树 |
| Commit | 文件、目录、Ctrl/Shift 多选暂存，按行或块暂存/取消暂存，提交、Amend、Commit and Push、Intent to Add | 真实仓库测试；尚无 IDEA 非暂存模式的 Changelists |
| Diff | 双栏独立横向滚动、同步纵向滚动，统一视图、行号、高亮、差异导航、复制 | 2 MiB / 20,000 行 / 单行 2,000 字符上限；TS/TSX 独立语法、后台高亮、字符级变化；TS/TSX 已用文字类型标记与 JS 区分（不是 JetBrains 原始 TS 图标），比较算法并非 IntelliJ 原算法 |
| Log | 提交拓扑、100 条分页、文本/作者/日期/路径筛选、分支过滤、提交文件列表 | 隐藏的祖先不伪造连线；更多多选历史操作待补 |
| 文件历史与 Blame | 任意文件历史、跟踪重命名、按提交查看 Diff，逐行作者和原始提交 | 中文空格路径、重命名和只读性测试通过 |
| 分支与版本 | 创建、从提交建分支、Detached HEAD、跟踪、重命名、安全删除、Tag、Remotes、Clone / Init、Unshallow | 收藏、批量清理、远端标签推送 UI 待补 |
| 合并与恢复 | Merge、Rebase、Cherry-pick、Revert、三种 Reset、继续/中止/跳过 | 检查目标及变基中间提交、Revert 恢复文件，防止覆盖忽略文件；保留 Git 原生恢复状态 |
| 冲突 | 独立 Merge Conflicts 分组；Yours / Result / Theirs 逐块选择、本地/传入/同时保留、完整结果预览，接受整个版本或删除 | 文本按块合并保留上下文和 CRLF，保存前检查外部修改、原子替换并暂存；禁止尚有冲突标记的文本被标记已解决 |
| 交互式 Rebase | 重排、Pick / Reword / Squash / Fixup / Drop，原生 sequencer | EXE 与 Git 编辑器协议已验证；仅线性历史，最多 500 个提交 |
| 更新与推送 | FF / Merge / Rebase 更新，Push 审阅目标/提交/文件/Diff，拒绝后更新入口，显式 Force with Lease | 禁用隐式强推、mirror、follow-tags；检查源、URL、租约；审阅暂显示前 100 条 |
| Stash / Shelf / Patch | 保存、选中文件 Stash、Apply / Pop、Unstash as Branch、Drop / Clear、预览；独立 Shelf、恢复并保留备份；补丁导入导出 | Shelf 保留索引和工作文件；未跟踪文件需先暂存再 Shelve |
| Submodule | 同步 URL、初始化及递归更新 | 通过系统 Git；完整子模块管理界面待补 |
| GitHub / GitLab | 账号、PR/MR 状态筛选/详情/Diff、创建/检出、评论、行内评审、批准/请求修改、讨论回复/解决、合并/关闭/重开、CI 与评审状态、本地草稿、批量评审 | Windows 凭据存储；写入须由应用用户确认；18 项模拟接口测试通过；GitLab 按服务版本选择明确编号的草稿发布方式，Request Changes 使用独立 GraphQL 接口，尚无真实账号验收 |

## 0.9.0 界面与局部提交

- 语言提供简体中文、English 和跟随系统，使用集中资源与占位符校验；保留用户输入和 Git 原始输出。
- 表单统一标签、输入宽度、主操作和取消按钮；首次窗口尺寸、窄窗口、账号和推送窗口使用原生截图检查。
- Diff 行号区勾选改动行后可暂存或取消暂存，再通过暂存区提交。真实仓库测试覆盖新建/删除、CRLF、无末尾换行、跨差异块、仅提交所选内容和外部修改保护。重命名与二进制文件继续按整文件操作。
- Diff 使用 JetBrains Mono、24 px 可拖动分隔条、改动连接区域；底部标签使用平面标题和下划线，长分支名称截断而非换行。其渲染器与字词匹配算法仍是独立 Rust 实现，不是 IntelliJ 原版组件。

## 0.9.1 布局与 Diff 修正

- 工具栏按 ActionButtonLook 使用透明常态、悬停和按下背景；表单按钮继续使用 Button 样式。侧栏按 SquareStripeButton 区分“已打开”和“焦点所在”，使用 40 px 点击区域、20 px 原版暗色图标。
- 工具窗口标题使用 JBUI 的 41 px 高度、12/16 px 标签边距与 3 px 下划线；标签内容只在已分配区域内滚动，不把内容高度保存为面板高度。
- 连续改动使用同一背景及 DiffDrawUtil 的曲线连接。选择控件不参与行高计算；行号固定在边栏，常驻改动块复选框，行级操作在悬停或右键时提供。
- 首次显示前将 OpenGL 前、后台缓冲区清为不透明深色，避免 eframe 0.33 在第一次交换缓冲区前显示未初始化画面；仍使用原生 Glow 渲染器。
- 本机原生检查通过：首次前台缓冲区为深色、连续切换六个标签保持 230 px 面板高度、Diff 选择控件不改变 24 px 行高。SQL 多行改动和局部选中视图已检查；另有 9 项 UI、布局和语言专项通过。
- [0.9.1 发布构建](https://github.com/roolefight/git4codex/actions/runs/48224681630)的全部 56 项测试及原生变基验收通过。[发布核验](https://github.com/roolefight/git4codex/actions/runs/48225644580)检查了下载文件、校验值、公开 Packages 版本与仓库关联；本机安装已对齐 [0.9.1 Release](https://github.com/roolefight/git4codex/releases/tag/v0.9.1)。

## 0.9.2 文件切换与启动修正

- Diff 独立读取，输入队列只保留最新请求。取消只作用于只读 Git Diff 与高亮，不取消提交、暂存、推送等写操作。普通任务返回的比较/冲突结果同样检查选择代次。
- 文本先显示，高亮随后更新；最近三个 Diff 共享行数据，缓存按估算内存限制在 8 MiB 内。缓存只用于立即预览，每次重新读取 Git，在核对完成前禁用行级暂存，失败时清除旧预览。
- Commit 说明区域可拖动调整，去掉重复标题与表单边框，修订选项放在说明上方，提交操作固定在底部。底部标签保留 JBUI 标题栏尺寸与下划线，补齐焦点状态。
- 0.9.1 的 OpenGL 颜色检查没有覆盖 Windows 的提前显示。0.9.2 延后启动最大化，并通过本地 eframe 补丁将首次显示移至成功交换缓冲区之后；原生验收检查创建时窗口隐藏及首次呈现的图像。
- 本机临时仓库原生测量：连续切换 12 次，首次三个文件的文本就绪为 119–250 ms；后九次立即恢复缓存，Git 重新核对为 113–779 ms。选择处理本身为 0.01–5.78 ms，并非屏幕呈现延迟。测试中包含后台刷新和立即改选；私有内存约 96 MiB、工作集约 145 MiB。实际项目与设备耗时会不同。
- 普通窗口及恢复已保存最大化窗口的首帧检查通过；这不等同于所有显卡、驱动及屏幕组合已验证。原生截图由应用自身采集，不接管浏览器或其他窗口。
- 本机全部 58 项测试及原生 Git 变基编辑器验收通过，涵盖外部文件修改后重新读取、已暂存与工作区区分、过期请求取消和原有 Git 写入保护。
- 六个底部标签的原生切换复验通过，面板高度保持 230 px。与整套 Git 测试并行时一次截图未在测试时限内生成，该轮不计为通过；单独复验已生成截图并完成高度检查。
- [0.9.2 发布构建](https://github.com/roolefight/git4codex/actions/runs/48494397056)再次通过测试、构建和原生变基验收。[独立发布核验](https://github.com/roolefight/git4codex/actions/runs/48495685945)检查了四个下载文件、SHA-256 及公开 Packages 0.9.2 的仓库关联；本机安装的 EXE 已与 [0.9.2 Release](https://github.com/roolefight/git4codex/releases/tag/v0.9.2) 一致。

## 0.9.3 Git Log 与工具窗口标签

0.9.3 Git Log 对照 [MainFrame.java](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/platform/vcs-log/impl/src/com/intellij/vcs/log/ui/frame/MainFrame.java)、同目录的 VcsLogChangesBrowser，以及 VcsLogGraphTable、GraphCommitCellRenderer、CommitDetailsPanel、OnePixelSplitter：四区结构、70/30 默认比例、1 px 分隔线、26 px 提交行高、隐藏表头和右侧引用位置。空面板保留分配尺寸，拖动不再依赖已选中提交；图标原件和出处见 third_party/jetbrains。

标签绘制对照用户提供的 Islands 界面和 [IslandsTabPainter.kt](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/platform/platform-impl/src/com/intellij/openapi/application/impl/islands/IslandsTabPainter.kt)：41 px 标题栏中使用 28 px 圆角选中框，左右绘制内缩 4 px、圆角半径 6 px；深色选中颜色来自 ManyIslandsDark.theme.json。Log 显示筛选分支，关闭、添加及下拉列表操作使用原始图标，既有分支、Stash、PR 和 Shelf 仍可通过“+”打开。此轮没有实现 IDEA 的独立 Console 页面，也不代表整套界面已完全一致。

- 本机完整 63 项测试通过；最后的布局调整又通过 4 项拖拽专项测试，覆盖未选中提交时的左右分栏、详情区高度、表格列宽，以及选择前后尺寸保持。新增真实 Git 仓库用例确认完整提交说明和文件状态读取不会修改索引与工作文件。
- 原生验收检查了 1360×900 的四区日志、1080×720 的未选中提交状态，以及六个标签切换后仍保持 230 px 的面板高度；窄窗验收同时检查首尾截图尺寸，避免将途中最大化误算为通过。Git 变基编辑器协议验收通过。小测试仓库的四区日志与 Diff 同时打开时，稳定采样工作集约 155 MiB、私有内存约 98 MiB。
- [0.9.3 发布构建](https://github.com/roolefight/git4codex/actions/runs/48508703638)及[独立发布核验](https://github.com/roolefight/git4codex/actions/runs/48509883007)通过。核验包括四个下载文件及 SHA-256、公开的 GITFROMIDEA.Desktop 0.9.3 和仓库关联；本机安装已与 [Release](https://github.com/roolefight/git4codex/releases/tag/v0.9.3) 中的程序一致，EXE SHA-256 为 `9fbc0713a89bb3e0802fd3089d9217e363be4b988f8a91c299ec932ecf6be4ea`。

## 发布与资源占用

- Cargo 为当前入口；旧插件源码归档到 `legacy/codex-plugin/`，不参与构建。
- 0.9.0 本机全部 54 项测试通过，包含局部提交与取消暂存、语言资源和旧配置兼容性；[GitHub 干净 Windows 环境](https://github.com/roolefight/git4codex/actions/runs/48217168394)的测试、发布构建和原生变基编辑器验收同样通过。测试涵盖临时 Git 仓库、托管接口、语法、行内 Diff、冲突块和文件选择。
- EXE 静态链接 C 运行库，依赖检查只包含 Windows 系统 DLL。仍需 PATH 中有系统 Git。
- 0.9.0 完整窗口小仓库采样：工作集约 148 MiB、私有内存约 95 MiB；上一版 3,000 个额外改动文件约 163 / 111 MiB。关闭过程中的内存下降不计入测量。此结果不是所有仓库和设备的保证值。
- 换用静态链接的 Oniguruma 后，相同 TS Diff 从约 224 / 172 MiB 降到上述水平；语法测试从约 4 秒降到 0.08 秒。空闲按事件重绘，测试模式每秒触发一次采样重绘。
- 曾有一次测试读入旧窗口尺寸，仅生成 64×64 截图，该次数据作废。现在测试使用独立配置并核对截图尺寸。
- Releases 采用便携 ZIP；Packages 采用包含相同原生程序的 NuGet 包，附许可证和 SHA-256。
- 发布工作流已切换 Rust。0.8.0 在 GitHub Windows 环境因 Worktree 路径写法差异未通过测试，因此没有发布下载包。0.8.1 修复目录身份比较，并验证主目录、当前目录、锁定目录和忽略文件保护；已推送标签不重写。发布状态以 GitHub Actions 和 Releases 为准。
- [0.9.0 开发预览](https://github.com/roolefight/git4codex/releases/tag/v0.9.0)已发布。[GITFROMIDEA.Desktop](https://github.com/users/roolefight/packages/nuget/package/GITFROMIDEA.Desktop) 0.9.0 为公开包，已关联 `roolefight/git4codex`；[独立发布核验](https://github.com/roolefight/git4codex/actions/runs/48218255688)验证了四个下载文件、SHA-256、版本和仓库关联。本机安装已对齐线上 EXE。旧版 `GitWorkbench.Desktop` 0.8.1 继续保留。

## 0.9.4 文件切换与顶部工具栏

- 对照 CacheDiffRequestProcessor 的异步加载、立即显示缓存及取消旧请求：增加仓库批量预览，高亮使用独立线程。批量原始预览最多 8 MiB，最近完整 Diff 最多 10 份且合计最多 8 MiB。预览不能直接用于写操作，仍由逐文件 Git 结果解除行操作限制。
- 批量路径由 Git 的 NUL 分隔 raw 记录识别，不从引号或空格切割路径。中文、空格、二进制、删除文件和暂存／工作区分离已与逐文件 Git 输出对照。
- 顶部参考 MainToolbar、ProjectToolbarWidgetAction、ToolbarComboWidgetUiSizes 和 JBUI.Toolbar：原始 SVG、项目／分支下拉、30 px 按钮和 20 px 主工具栏图标；Commit／Diff 使用 16 px 图标。Diff 空白及加载状态保留导航栏。
- 同一实际仓库 24 个文件，后台内容可用中位耗时约 400 ms → 0.34 ms（批量预览已就绪）；此数据不包含原生窗口绘制，Git 校验仍在后台执行。可通过发布说明中的只读基准命令复测。
- 仓库打开时即开始准备预览，显示不再排在旧 Git 进程启动之后。最终原生窗口 12 次切换（含首次查看）：中位 31 ms，最大 87 ms，应用进程峰值工作集 159 MiB。64 项回归、后续 8 项 Diff 定向回归、1080×720 窄窗口及原生 Git 编辑器检查通过。

## 0.9.6 文件树及日志交互

- 对照 [GitStageTree.kt](https://github.com/JetBrains/intellij-community/blob/f897bfcc921dab4d21563c9874e81ef2cddf6069/plugins/git4idea/src/git4idea/index/ui/GitStageTree.kt) 的悬停操作和双击展开逻辑。按 ManyIslandsDark 的 24 px 树行高、选中与失焦配色绘制可见行。搜索结果、目录折叠和跨屏多选使用同一份可见文件顺序。
- 对照 [VcsLogGraphTable.java](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/platform/vcs-log/impl/src/com/intellij/vcs/log/ui/table/VcsLogGraphTable.java) 的行选中与焦点处理。原生实现保留提交详情文本复制，普通行文字由整行接收点击。未移植 Swing 表格编辑器或图节点跳转。
- `scripts/desktop-smoke.ps1 -View FileSwitch -ExtraFiles 3000` 在临时仓库中执行 12 次连续切换，覆盖状态刷新、首次预览、缓存及旧请求失效。分别记录内容首次出现在应用渲染帧中的时间和单文件 Git 核对时间。程序内计时未包含鼠标硬件或显示器延迟。

## 0.9.7 并排比较与切换

- 对照 [SimpleDiffChangeUi](https://github.com/JetBrains/intellij-community/blob/master/platform/diff-impl/src/com/intellij/diff/tools/simple/SimpleDiffChangeUi.java)、[BaseSyncScrollable](https://github.com/JetBrains/intellij-community/blob/master/platform/diff-impl/src/com/intellij/diff/tools/util/BaseSyncScrollable.java) 和 [SyncScrollSupport](https://github.com/JetBrains/intellij-community/blob/master/platform/diff-impl/src/com/intellij/diff/tools/util/SyncScrollSupport.java)。两侧按原文件排版，变更块单独记录左右范围，滚动以视口上三分之一附近的对应行为基准。空侧标出增删位置。暂存和评审仍按原始行号处理。
- 按 [ByWordRt](https://github.com/JetBrains/intellij-community/blob/master/platform/util/diff/src/com/intellij/diff/comparison/ByWordRt.kt) 的比较顺序先找词，再处理分隔符。独立 Rust 实现保留 UTF-8 边界。超过 256 个补丁行或两侧合计超过 32 KiB 的连续改写保留整块底色。去掉共同首尾后，词对超过 65,536 个时省略内部匹配。
- 在原生窗口执行 `scripts/desktop-smoke.ps1 -View DiffUneven` 可检查连续插入、五行改两行和行内高亮。`FileSwitch` 中的 `cached_text` 表示选中时内容已可用，包括刚从预热结果解析的小补丁。常用文件预览缓存最多十项，按 8 MiB 预算淘汰，仓库切换时清空。

## 完整目标尚需完成

1. 非暂存模式 Changelists、普通三版本 Diff、忽略规则管理、部分回滚。
2. 保留合并拓扑的交互式变基、更多批量历史和分支操作、完全对应的合并视图键盘交互。
3. 服务端评审草稿管理、评审人/标签/负责人管理，以及真实权限和服务版本差异验收。
4. 浅色主题、完整文件类型图标、与 IntelliJ 字词比较算法的差异、更多窗口状态持久化。
5. 大历史仓库、长时间运行、真实网络中断和账号验收，以及完成上述功能后的正式版本发布。

## 对照来源

Git4Idea 动作固定版本为 `4fcaef298f3f1336317d2e9cb8e99e3788ac58aa`：[backend](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/backend/resources/intellij.vcs.git.backend.xml)、[shared](https://github.com/JetBrains/intellij-community/blob/4fcaef298f3f1336317d2e9cb8e99e3788ac58aa/plugins/git4idea/shared/resources/intellij.vcs.git.shared.xml)。122 个动作已列入 [逐项对照表](git4idea-actions.md)，分别标注已接入、部分覆盖和待补齐。

推送对照 `GitPushOperation.java`：先审阅、执行推送、拒绝后的 Merge / Rebase 更新，以及 force-with-lease 的预期远端提交。树、图标、配色及 checkout/stash/worktree 的出处和版本见 `third_party/jetbrains/NOTICE` 与 `docs/git-safety-review.md`。

测试采用临时仓库、回环 HTTP 服务和应用自身渲染截图，不操控浏览器或其他登录会话，不向真实仓库发布评论或评审。
