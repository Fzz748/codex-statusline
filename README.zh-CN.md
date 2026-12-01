# Codex Statusline

[English](README.md)

为 Codex CLI 添加可定制的 Powerline 底栏。默认 Twilight 斜切布局显示模型、Git 分支、上下文余量和实时输出速度。

![Codex CLI 空闲时的默认 Twilight 斜切底栏](screenshots/codex-statusline-live-idle.png)

*Codex CLI 0.172.0-alpha.2 通过 Rust Provider 渲染真实的空闲快照。首条回复前，上下文余量与输出速度尚无数据。*

- **原生 Codex MCP 集成。** 通过 stdio 使用官方 Custom status line 接口，无需修改 Codex CLI。[官方接口](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)
- **实时和平均 TPS。** 分别显示近期输出速度和按工作时长计算的平均吞吐量。可选 37 个字段，涵盖原生底栏指标和额度重置时间。
- **可定制布局与 Git worktree 支持。** 两种 Powerline 配色、四种分隔样式，以及四种其他布局。
- **本地运行、跨平台。** Provider 无网络请求、遥测、凭据访问或会话日志读取。Windows、macOS、Linux 的 x86_64 和 ARM64 均有预编译支持。

## 快速安装

请在 **Codex app-server 所在主机**安装，从 Herdr 或远程终端连接时也一样。需要 [Codex CLI 0.171.0 或更新版本](https://github.com/openai/codex/releases/tag/rust-v0.171.0)，并能访问 [GitHub Releases](https://github.com/Fzz748/codex-statusline/releases)。安装预编译版本无需 Rust、Cargo、Git 或管理员权限。

**macOS / Linux**

```sh
curl -fLo install-release.sh https://raw.githubusercontent.com/Fzz748/codex-statusline/main/scripts/install-release.sh
sh ./install-release.sh --activate
```

**Windows（PowerShell）**

```powershell
Invoke-WebRequest -UseBasicParsing -Uri 'https://raw.githubusercontent.com/Fzz748/codex-statusline/main/scripts/install-release.ps1' -OutFile .\install-release.ps1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Activate
```

Windows 的执行策略只作用于当前启动的子进程。两种安装器均默认选择最新稳定版本，校验安装包的 SHA-256，并在 `CODEX_HOME`（默认 `~/.codex`）中注册 Provider。省略 `--activate` 或 `-Activate` 可以只注册。激活时会保留明确关闭的实验开关和已有的 Provider 选择。安装结束后会打印可执行文件、Codex 全局配置和 Provider 配置的路径。

### 更新或回退

重新执行快速安装命令即可更新，已有 `config.json` 会保留。如果 Windows 提示程序正在被占用，请退出 Codex，结束仍在运行的 `codex-statusline.exe`，再重试。要安装指定版本，将下面的 `v0.1.0` 替换成已有的 Release 标签：

```sh
sh ./install-release.sh --version v0.1.0
```

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Version v0.1.0
```

### 卸载

在安装时使用的同一个 `CODEX_HOME` 下运行对应命令。卸载器移除项目自己的 MCP 注册和可执行文件，只有当前选中 Codex Statusline 时才切回原生底栏，默认保留显示配置。

```sh
sh ./install-release.sh --uninstall
# 同时删除显示配置
sh ./install-release.sh --uninstall --purge
```

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Uninstall
# 同时删除显示配置
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Uninstall -Purge
```

如果旧程序还没有卸载命令，先安装当前版本。如果曾手动删除可执行文件，用当前版本的另一份可执行文件运行 `--uninstall` 清除注册。

<details>
<summary>从源码安装</summary>

需要 Git 和稳定版 Rust（1.89 或更新版本，含 Cargo）。

```sh
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
cargo run --release --locked -- --install --activate
```

这些命令在 PowerShell 中也可运行。仓库还提供 [Shell 构建脚本](scripts/install.sh)和 [PowerShell 构建脚本](scripts/install.ps1)。

</details>

## 布局与动态指标

![Codex TUI 中 Agent 状态、实时与平均 TPS 和上下文余量动态变化](screenshots/codex-statusline-motion.gif)

*GIF 和样式图使用真实 Codex TUI 与 Rust 渲染器，指标来自测试快照的回放。数字用于演示工作时的显示效果，不代表实测推理速度。*

| Twilight 与 Classic | Powerline 变体 | 其他布局 |
| --- | --- | --- |
| [Twilight 斜切](screenshots/codex-statusline-twilight-slant.png) | [圆角](screenshots/codex-statusline-twilight-rounded.png) | [色带 Strip](screenshots/codex-statusline-strip.png) |
| [Classic 斜切](screenshots/codex-statusline-classic-slant.png) | [箭头](screenshots/codex-statusline-twilight-angled.png) | [横排 Row](screenshots/codex-statusline-row.png) |
| | [平接](screenshots/codex-statusline-twilight-flat.png) | [竖排 Column](screenshots/codex-statusline-column.png) · [纯文本 Plain](screenshots/codex-statusline-plain.png) |

Codex 的单行底栏可能截断 `column` 等多行布局。参阅[录制说明](screenshots/README.md)，可重录样式图，也可以自行录制使用真实推理数据的演示。

## 启用和验证

1. 重启 Codex，打开一个对话。Codex 报告的输出 token 计数有可计算的增量后，底栏会显示 `tok/s`。
2. 如果底栏没有出现，在 `/experimental` 启用 **Custom status line**，再重启 Codex。
3. 打开 `/statusline` → **Choose a status line provider** → **Codex Statusline**。

原生底栏和自定义底栏不能同时显示。想切回原生底栏，在同一菜单选 **Default status line**，不用卸载。无论选哪个底栏，原生的 `/status` 命令都能用。

## 配置显示

把 [`config.example.json`](config.example.json) 复制到**已安装的可执行文件旁边**，命名为 `config.json`。只改克隆仓库里的示例文件不会生效。

| 平台 | 默认配置文件 |
| --- | --- |
| Windows | `%USERPROFILE%\.codex\codex-statusline\config.json` |
| macOS / Linux | `~/.codex/codex-statusline/config.json` |

如果设置了 `CODEX_HOME`，则使用 app-server 所在机器上的 `$CODEX_HOME/codex-statusline/config.json`。修改后重启 Codex，让状态栏程序重新读取配置。

以下配置在默认底栏上加上 5 小时及每周额度的剩余百分比和倒计时。

```json
{
  "layout": "powerline",
  "fields": [
    "model", "git_branch", "context_remaining", "tps",
    "five_hour_limit", "five_hour_limit_reset_in",
    "weekly_limit", "weekly_limit_reset_in"
  ]
}
```

| 配置项 | 作用 |
| --- | --- |
| `fields` | 控制显示字段及顺序，见[可用字段](#可用字段)和[完整配置示例](config.full.example.json)。`[]` 表示空底栏。 |
| `layout` | `powerline`（默认）、`strip`、`row`、`column` 或 `plain`。 |
| `theme` | Powerline 配色：`twilight`（默认暖紫渐变）或 `classic`（经典 256 色）。 |
| `powerline_style` | `slant`（默认斜切）、`rounded`（圆角）、`angled`（箭头）或 `flat`（平接）。 |
| `powerline_glyphs` | 切换专用分隔字形。如果显示成方框，把**终端字体**改为兼容 Powerline 的字体或 Nerd Font。 |
| `use_colors`、`colors` | 开关彩色显示，或按字段覆盖颜色。支持主题色、基本颜色名、`#RRGGBB`，或用 `null` 沿用布局的基础颜色。 |
| `show_missing` | 为支持占位的缺失值显示横线。 |
| `gap`、`wrap` | 调整间距（0–8），以及横排或色带布局是否换行。Powerline 不使用 `gap`。 |

默认开启 `powerline_glyphs`。如果终端字体不支持这些字形，可设为 `false` 保留彩色分段，或设 `"use_colors": false` 改用圆点分隔。想用圆角，把 `powerline_style` 改成 `rounded`。手动注册时可传入 `--config <路径>`，指定一个已存在的配置文件。

## 可用字段

Twilight 斜切默认显示 `model`、`git_branch`、`context_remaining` 和 `tps`。按需把下列 snake_case 字段加入配置。完整示例使用可换行的横排。Powerline 会截短较长的路径、通知和会话标签，并在字段较多时压缩可选字段的排版，以满足 Codex 的 UiTree 节点限制。

| 分类 | 配置字段 |
| --- | --- |
| 模型和运行模式 | `model`、`model_with_reasoning`、`reasoning`、`provider`、`fast_mode`、`daybreak`、`raw_output` |
| 工作区和 Git | `current_dir`、`project_name`、`hostname`、`git_branch`、`branch_changes`、`workspace_headline` |
| 版本和权限 | `codex_version`、`profile`、`permissions`、`approval_mode` |
| 用量和额度 | `context_remaining`、`context_used`、`context_window_size`、`used_tokens`、`total_input_tokens`、`output_tokens`、`tps`、`average_tps`、`five_hour_limit`、`weekly_limit` |
| 额度重置 | `five_hour_limit_reset_at`、`five_hour_limit_reset_in`、`weekly_limit_reset_at`、`weekly_limit_reset_in` |
| 会话和计费 | `agent_state`、`thread_id`、`thread_name`、`thread_title`、`thread_credits`、`estimated_thread_cost` |

- `model_with_reasoning` 组合模型和已知的推理等级及服务档位，`fast_mode` 显示当前服务档位。`daybreak_blue` 和 `daybreak_red` 显示 **Daybreak on**，`standard` 显示 **Daybreak off**。快照提供生效的 access program，未暴露侧对话状态。access program 缺失时，Daybreak 的值视为未知。
- `used_tokens` 是累计输入扣除缓存读取量再加输出，扣减最低为零，结果为零时隐藏。`context_used` 衡量当前窗口的占用。快照报告的输入量、输出量、credits 或美元成本为零时照常显示。
- `thread_title` 优先显示会话名，无名字时回退到会话 ID。`run_state` 和 `total_output_tokens` 分别是 `agent_state` 和 `output_tokens` 的别名。
- `git_branch`、`project_name`、`branch_changes`、`raw_output`、`thread_name`、`workspace_headline` 和 `profile` 在缺失时隐藏。其他缺失值可按 `show_missing` 显示横线。credits 和美元成本各自判断是否可用。
- `current_dir` 显示快照报告的路径。`project_name` 取可访问的本地 Git checkout 根目录名，linked worktree 使用自己的根目录名。`hostname` 取 **app-server 所在主机**的 OS 主机名，远程连接时可能和 TUI 客户端原生底栏显示的主机名不同。
- `branch_changes` 仅在选中后后台刷新，用本地远程跟踪分支的符号 HEAD（或本地 `main`、`master`）确定默认分支，统计其 merge-base 到 `HEAD` 的已提交行数。结果按工作目录和提交对缓存。工作树、暂存区和未跟踪文件的改动不计入。查询仅使用已有的本地 Git 数据，没有可靠的本地基线时隐藏该字段。

### 额度重置字段

| 字段 | 显示示例 |
| --- | --- |
| `five_hour_limit_reset_at` | `5h Reset 15:30 UTC` |
| `five_hour_limit_reset_in` | `5h Reset 2h 15m` |
| `weekly_limit_reset_at` | `W Reset Dec 4 09:00 UTC` |
| `weekly_limit_reset_in` | `W Reset 3d 12h` |

额度字段优先匹配 Codex 快照里的 300 和 10080 分钟窗口。旧快照省略时长时，才回退到惯用的 primary 和 secondary 位置。绝对时间统一使用 UTC，远程 app-server 也一样。倒计时随 Codex 读取底栏更新，到点显示 `Due`。额度百分比仍取自最后一次快照。缺失或无效的时间戳按 `show_missing` 处理。

### 0.171.0 快照暂未提供的字段

`pull_request_number` 需要当前分支对应的开放 PR，`task_progress` 需要最新的 `update_plan` 清单计数。当前版本暂未支持这两项。[原生底栏渲染](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/tui/src/chatwidget/status_surfaces.rs) · [MCP 快照类型](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts)

## TPS 怎么算

Codex 的底栏快照提供累计输出 token，有时整批计数会在模型回复结束后才上报。底栏用每批输出增量除以上次计数增长后观察到的工作时长。回复如果短到落在两次轮询之间，就用轮询间隔估算。等候更新或回复结束后，底栏用 `tok/s last` 保留最近一次估算。`— tok/s` 表示尚无可用估算，例如第一次收到计数之前或恢复会话时。`average_tps` 使用本轮观察到的工作时长，排除已识别的工具等待。所有速率使用单调时钟，按会话单独记录。

## 排查

- **菜单没有 Codex Statusline：** 用 `codex features list` 检查是否有 `tui_extensions_statusline`。在 app-server 所在机器用 `codex mcp list` 确认是否注册，再重启 Codex、打开新对话。
- **底栏停止刷新：** 按 **F2** 查看错误，再重新选择 **Codex Statusline** 恢复轮询。

## 发布目标

与 `Cargo.toml` 版本一致的 `v*` 标签会启动六平台 [Release 工作流](.github/workflows/release.yml)。手动运行工作流会构建并上传 Actions 产物供检查。推送标签后，GitHub 会在全部检查通过时创建 Release。

| 平台 | 架构 | 安装包后缀 |
| --- | --- | --- |
| Windows | x86_64、ARM64 | `windows-{x86_64,arm64}.zip` |
| macOS 11+ | x86_64、ARM64 | `macos-{x86_64,arm64}.tar.gz` |
| Linux | x86_64、ARM64 | `linux-{x86_64,arm64}.tar.gz` |

安装包统一使用 `codex-statusline-` 前缀，并附同名 `.sha256` 校验文件。每个包内含可执行文件、MIT 许可证和两份配置示例。Linux 使用静态链接的 musl，无需特定版本的 glibc。

## 开发检查

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
sh tests/install-release.sh
```

Windows 上完成 Release 构建后，运行 `pwsh -NoProfile -File tests/install-release.ps1`。

采用 [MIT 许可证](LICENSE)。Powerline 布局参考了 [ccstatusline](https://github.com/sirmalloc/ccstatusline)。
