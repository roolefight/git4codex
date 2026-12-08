# 版本与发布

从 0.8.0 起，当前项目交付独立 Windows x64 原生应用。旧 Codex 插件归档在 `legacy/codex-plugin/`，不参与构建。当前仍是开发预览，不宣称与 IDEA 全功能等同。

## 发布步骤

1. 更新 `Cargo.toml` 和 `Cargo.lock` 的版本，维护 `docs/desktop-parity.md` 和版本说明。
2. 运行 `cargo test --locked`、`cargo build --release --locked`、`scripts/desktop-rebase-smoke.ps1`、`scripts/desktop-smoke.ps1`。
3. 运行 `scripts/package-desktop.ps1`，检查 ZIP、NuGet 包、SHA-256 与许可证。程序必须新于源代码。
4. 验证便携运行及当前用户安装。创建并推送与 Cargo 版本一致的 `v版本号` 标签后，`Release native Windows app` 工作流再次测试、构建并发布预览版。
5. 核对 Actions、Release 下载与 Packages 版本。已发布版本不覆盖；修复需要递增版本。

工作流使用仓库 `GITHUB_TOKEN`，仅发布作业有 `contents:write`、`packages:write`。不在源码保存个人令牌。新建的 GitHub Package 可能默认私有，维护者需要在包设置中确认可见性。

## 分发格式

- [Releases](https://github.com/roolefight/git4codex/releases)：便携 ZIP、NuGet 包与 SHA-256。解压后直接运行 EXE，或运行 `install.ps1` 创建当前用户安装和开始菜单入口。
- [Packages](https://github.com/users/roolefight/packages?repo_name=git4codex)：`GitWorkbench.Desktop`，NuGet 源为 `https://nuget.pkg.github.com/roolefight/index.json`。原生程序位于包内 `tools/win-x64/`，不需要 .NET 运行时。

包中包括项目 MIT 许可证、JetBrains 图标和配色来源、语法定义与 Rust 依赖许可证。运行时依赖系统 Git，不包含开发依赖目录、令牌、日志或用户配置。

开发预览使用 GitHub prerelease 标记。实际发布状态以 Release 和 Packages 页面为准；本地打包成功不代表已经发布。
