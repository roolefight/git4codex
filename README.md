# GITFROMIDEA

以 IDEA 的 Git 工具窗口、暂存区、Diff、日志和操作流程为参照的独立 Windows 应用。Rust 原生界面，调用系统 Git；不依赖 Codex、IntelliJ、JVM、Node 或浏览器。

当前为 **0.9.6 开发预览版**。独立应用已可运行，功能仍在补齐和验收，**不宣称与 IDEA 全功能等同**。逐项状态见 [迁移验收](docs/desktop-parity.md)。

[Windows 版本与下载](https://github.com/roolefight/git4codex/releases) · [GitHub Packages](https://github.com/users/roolefight/packages?repo_name=git4codex)

原名 Git Workbench。0.9.0 起应用、程序文件、安装入口和分发包统一为 GITFROMIDEA；仓库地址及旧版本链接保留。已有项目、提交草稿和账号继续沿用。

## 使用

解压 Windows 发布包，运行 `gitfromidea.exe`。需要 Windows 10/11 x64 和可在 PATH 中调用的 Git。也可传入仓库或 Worktree 路径：

```powershell
.\gitfromidea.exe F:\projects\my-repository
```

也可在解压目录运行 `powershell -ExecutionPolicy Bypass -File .\install.ps1`，安装到当前用户目录并创建开始菜单快捷方式；加 `-DesktopShortcut` 可创建桌面快捷方式。不安装后台服务，不修改系统 PATH。

左侧 Commit 文件树、中央 Diff、底部 Git / Log 分别可调整大小、收起。顶部切换项目，项目提交草稿分别保存。文件和目录的右键菜单可定位到资源管理器。

单击文件行查看 Diff，双击同一文件或按 Enter 放大。点目录箭头或双击目录名展开、收起。文件树和提交日志支持方向键与 Home / End。鼠标移到文件或目录上时，可用行尾按钮暂存或取消暂存。

“文件、视图、Git、帮助”与应用名称、窗口控制按钮合并在最上方的标题栏中，空白区域可拖动或双击最大化。打开、克隆和创建仓库位于“文件”；Git 操作按分支、更改、历史、远端、工作树和子模块分组，快捷键显示在菜单右侧。

右下角“语言 / Language”可选择简体中文、English 或跟随系统，设置会保存。表单、菜单、提示和应用错误均提供中英文；文件路径、分支名、提交内容及 Git/托管服务原始输出保留原文。

局部提交：在 Diff 行号区勾选改动行，点击“暂存所选行”，核对左侧“已暂存”内容后提交。未勾选的改动保留在工作区；也可在已暂存的 Diff 中按行取消暂存。

- Commit：文件及目录暂存、多选、按行或块暂存、取消暂存、提交、Amend、Commit and Push。
- Diff：双栏、统一显示、行号、多语言后台高亮、字符级变化、差异导航、独立放大。
- Git：日志与拓扑、筛选、分支、Tag、Remotes、Clone / Init、Fetch、Pull、Merge、Rebase、Cherry-pick、Revert、Reset、Stash、Shelf、补丁和 Worktree。
- Push：明确审阅源、远端、目标和提交；普通推送不强制覆盖。Force Push 单独审阅远端提交，使用显式 `--force-with-lease`。
- 评审：GitHub PR / GitLab MR 列表、文件 Diff、创建、检出、评论、行内评审、本地草稿与批量提交、批准、请求修改、讨论回复及解决、合并、关闭和重开。

详见 [桌面使用与实现说明](docs/desktop.md)。平台功能仍需带权限的真实账号验收；自动测试仅使用本地模拟服务，不向真实仓库发布内容。

## 构建与测试

需要 Rust MSVC 工具链和 Windows C++ Build Tools；运行应用本身不需要这些构建工具。

```powershell
cargo test --locked
cargo build --release --locked
.\scripts\desktop-rebase-smoke.ps1
.\scripts\desktop-smoke.ps1
cargo fetch --locked
.\scripts\package-desktop.ps1
```

产物位于 `release/`。GitHub Releases 提供便携 ZIP 和 SHA-256；GitHub Packages 使用 NuGet 发布同一 Windows 原生程序及许可证，包本身不引入 .NET 运行时依赖。

旧 Codex 插件源码保存在 `legacy/codex-plugin/`，用于历史追溯，不参与原生应用构建。

## 许可与来源

项目代码采用 [MIT](LICENSE)。JetBrains 图标与配色依据保留 Apache-2.0 声明，见 [第三方声明](third_party/jetbrains/NOTICE)。JetBrains Mono 字体采用 [SIL OFL](third_party/jetbrains-mono/OFL.txt)。TypeScript 语法保留 [上游 Apache-2.0 声明](third_party/typescript/NOTICE)，Oniguruma 保留 [上游许可](third_party/oniguruma/LICENSE)。使用系统 Git 执行仓库操作，不嵌入 IntelliJ 的 Java 插件或运行时。该项目不隶属于 JetBrains。

eframe 0.33.3 使用附带的 [启动显示顺序补丁](vendor/eframe/PATCHES.md)，保留其 MIT / Apache-2.0 许可证；补丁来源与许可证同时包含在发布包中。
