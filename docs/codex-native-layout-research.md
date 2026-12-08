# Codex 原生三区域：其他接入途径研究

> 当前状态：用户实机反馈不可用，已撤回实现与测试安装，见 [撤回记录](native-test.md)。以下为历史研究，不代表可用功能。

研究日期：2026-11-17。范围：保留 Codex 桌面客户端，Commit 文件树进入原生左栏、Diff 进入主内容区、Git/Log 进入原生底部面板，左侧分别提供上、下入口。以下保留研究阶段证据；用户随后要求修改并安装，新增实现与实机验证边界见 [原生测试版](native-test.md)。

## 结论

普通 MCP 插件的公开接口不足以实现上述布局，但不能据此判断客户端层面无法实现。本机打包代码中已有左侧插槽、内容标签注册、底部面板控制器和内容区放大机制。**值得验证的路线是独立的、绑定客户端版本的原生宿主适配层，继续复用本项目的 Git 核心。**

后续已在当前构建的独立副本中完成适配层加载和窗口启动验证，并实现原生槽位调用。三个区域的登录后实机联动仍待验收；启动成功不等于布局通过。

## 社区路线及适用范围

| 路线 | 已核实内容 | 对本需求的意义与限制 |
| --- | --- | --- |
| 运行时扩展 SDK：Explodex | 源码通过本机 CDP 加载 SDK；具备挂载、卸载、插件生命周期；`lib/platform.mjs` 明确只接受 `darwin` | 可参考扩展生命周期。现成 SDK 不支持本机 Windows，其 DOM 挂载区也不等于原生工具窗口注册 |
| Windows 运行时加载：Codex-Dynamic-Skin | 启动脚本有 Store 包发现、Owl 参数转发处理、独立调试配置目录、回环 CDP 和恢复流程 | 是当前更相关的 Windows 加载参考。项目做的是主题，不证明能注册三个原生工具窗口；部分 Owl 版本存在启动参数被转成导航或没有调试端口的问题 |
| 本地副本补丁：codex-message-width | 安装器复制客户端、补丁前端资源，并调整副本中的 ASAR 完整性信息 | 可参考离线修改前端的路线；其依赖的 `index-*.js` 和 `appearance-settings-*.js` 在本机均不存在，不能直接安装使用 |
| 本地副本补丁：codex-native-selector | 项目曾修改原生模型选择组件；当前仓库已归档并标注不兼容当前版本 | 能说明原生组件曾可定向修改，也直接说明版本维护成本；不能当成当前可用方案 |
| 自建 app-server 客户端 | 官方开源服务端允许自建客户端 | 可以完全控制布局，但不满足本次保留 Codex 原生客户端的要求 |

一手资料：

- [Explodex 源码](https://github.com/dan-dr/explodex/tree/ab0aeab4299bf1dc8da94ebd9abe77a0f8c771ac)、[Windows 研究](https://github.com/dan-dr/explodex/blob/ab0aeab4299bf1dc8da94ebd9abe77a0f8c771ac/docs/windows-feasibility.md)、[SDK 局限](https://github.com/dan-dr/explodex/blob/ab0aeab4299bf1dc8da94ebd9abe77a0f8c771ac/docs/sdk-fragility.md)。已下载审查，没有运行其安装器或注入器。
- [Windows 加载脚本](https://github.com/CCDawn/Codex-Dynamic-Skin/blob/main/windows/scripts/start-dream-skin.ps1)、[Owl 运行说明](https://github.com/CCDawn/Codex-Dynamic-Skin/blob/main/windows/references/runtime-notes.md)。已阅读源码，没有运行。其当前版本支持声明不等于本机版本验证。
- [副本补丁源码](https://github.com/jchtang/codex-message-width/blob/0edf7835ea190825848157e310943ad7cb355d2b/scripts/install-message-width.js)。已下载审查，没有运行。
- [已归档的原生选择器项目](https://github.com/Mirochill/codex-native-selector)。
- [官方 app-server 用法](https://developers.openai.com/blog/codex-as-a-platform)、[官方维护者关于桌面端开源范围的说明](https://github.com/openai/codex/discussions/16538)。

## 本机原生接入位置

Store 包版本 `26.1111.2228.0`，ASAR 内 package 版本 `26.1111.21308`，运行时元数据为 `owl`。以下是对安装包副本内容的静态阅读；混淆模块标识只对本次构建有效，不是公开 API。

| 区域/机制 | 代码位置与观察 | 下一步需要证明的行为 |
| --- | --- | --- |
| 原生左栏 | `200114.81334159bb.js` 的 `SGc2` 模块接收 `leftPanelSlot`；内容由 `children` 提供，另有 `collapsible`、`minimumWidth`、`fixedWidth$`、`resizeIndicator` | 将 Commit 树接入宿主 React/状态生命周期，切换聊天或项目后仍正确恢复；目前没找到公开第三方注册接口 |
| 标签类型注册 | `907538.0572f09d40.js` 的 `EpL9` 模块维护类型映射，记录 `Component`、`dropDestinations`、`durableRoute` | 注册 Git 视图类型并实现可恢复的项目、仓库、worktree 标识 |
| 底部 Git/Log | 同一资源的 `ZU27` 创建 right/bottom 两个控制器；`XXJV` 提供面板选择、显示、关闭和焦点逻辑 | Log 真正进入 bottom 控制器；类型必须允许 bottom，且遵守宿主可用性条件 |
| 主区域 Diff | `ZU27` 有 `allowFullWidth`、`onEnterFullWidth`、full/split 布局切换；`QcW8` 保存相关状态 | Diff 占用主内容区域，同时左栏和底部仍可见；退出后恢复聊天和原布局 |
| 布局恢复 | `pdXN` 的检查点包含左右内容选择、bottom、right、`chatTabVisible`、`rightPanelFullWidth` | 切换会话、关闭/重开文件后不串仓库；不是仅把 DOM 移到另一个容器 |
| 入口与固定 | `cuMn` 支持把已有内容标签固定到侧栏，并返回原始会话标签 | 固定只是导航。左上 Commit、左下 Git 的独立工具窗口入口仍需要适配，不能把 pin 宣称为完成 |

`EpL9` 出现的 `left` 拖放目的地不代表已经存在第三方左侧工具窗口 API；`XXJV` 枚举的会话面板控制器仍是 right/bottom。左栏需要检查其单独的 shell 插槽。

### 已排除的简单开关

- `openai/files/open` 本机使用严格 `{path}` 参数，没有目标停靠区。
- `ELECTRON_RENDERER_URL` 仅在 `loadAppRenderer` 的 `!app.isPackaged` 分支使用。给当前正式包设置该变量不能据此认为可以替换前端。
- 第一方插件 bridge 是单独传入的宿主能力，不是普通插件可自行声明取得的通用布局接口。
- ASAR 的文件哈希存在只证明包内有完整性元数据，不能推断 Owl 运行时具体执行何种校验，也不能套用普通 Electron 的修改步骤。

## 建议验证顺序

1. **先验证加载。** 优先研究当前 Owl 构建正常支持的运行时扩展加载方式，使用独立实验环境。确认不会影响正在工作的聊天、不会把启动参数转成导航。加载失败时停止，不通过修改权限、关闭校验或冒充第一方来继续。
2. **再验证原生槽位。** 最小样例只注册左侧 Commit、主区域 Diff、底部 Git/Log 的只读内容，接入宿主的显示、尺寸、焦点、关闭和恢复逻辑。普通 DOM 插入成功不算验收。
3. **最后接 Git 核心。** 复用已有 Git 服务，以会话、项目、仓库和 worktree 的独立标识绑定三个视图；先验收切换和只读 Diff，再接暂存、提交、推送。加载器不获取执行任意 Git 命令的捷径。
4. 客户端更新后重新核对版本和资源指纹。不匹配就不加载适配层，保留普通插件及原生界面。

本地副本补丁作为后备路线，只有确认当前 Owl 的启动、完整性和恢复机制后才值得做。不能把需要修改宿主的适配层包装成普通 MCP 插件已经支持的能力。

## 本次验证记录

- 只读解析本机 ASAR，并逐个校验 package、原生布局、MCP host、启动模块共 5 个资源的 SHA-256 与包内元数据一致。
- 9 项源码特征检查通过，包括左侧插槽、右/底面板、标签注册、放大生命周期、布局检查点、严格文件打开参数、正式包加载分支，以及两个旧补丁目标资源缺失。
- 本地复核脚本：`.runtime/references/native-layout/probe.mjs`，使用 Node 传入已安装 `resources/app.asar` 路径运行。脚本只读文件，不执行被检查代码、不连接运行中客户端。研究提取物留在忽略目录，不随插件发布。
- 此次没有运行 UI 注入、客户端启动或三区域联动测试。**源码特征检查通过不等于运行时兼容通过。**

资源指纹：

```text
907538.0572f09d40.js  eba5577e16a50a8106a64a05025fa23d0a589d8b4f775a6fe065ba7d916e6b1c
200114.81334159bb.js  92205ecf696adf8814a6ba6353c655afbcd8df7bb3193575bcb9d95d9bd5ae20
834146.f1757fd437.js  a2fda111bc1675b83cf08b13ca28f49b0781a1b84e1604169f79907f3b749a4c
early-bootstrap-331-29198f5b57adf59a.js  36450d9e7dea1346ba07a11f66f2683126deef87ba710c58c5cc229bf1f536f4
```
