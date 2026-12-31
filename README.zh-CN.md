# Codex Statusline

[English](README.md)

为 Codex CLI 添加 Powerline 底栏。默认沿用你在原生底栏里选定的受支持字段和顺序，末尾加上输出速度（TPS），以 Twilight 斜切样式显示。

![Codex CLI 空闲时使用自选四项的 Twilight 斜切底栏](screenshots/codex-statusline-live-idle.png)

*截图来自 Codex CLI 0.172.0-alpha.2 的真实空闲快照。录制时手动选择了模型、Git 分支、上下文余量和 TPS 四项。*

## 功能

- **原生 Codex MCP 集成。** 通过 stdio 使用官方 Custom status line 接口，无需修改 Codex CLI。[官方接口](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)
- **实时和平均 TPS。** 分别显示近期输出速度和按工作时长计算的平均吞吐量。可选 38 个字段，涵盖原生底栏指标、缓存命中率和额度重置时间。
- **可定制布局与 Git worktree 支持。** 两种 Powerline 配色、三种分隔样式，以及包括 Cometix 双行预设在内的五种其他布局。
- **本地运行、跨平台。** Provider 显示底栏时无网络请求、遥测、凭据访问或会话日志读取。Windows、macOS、Linux 的 x86_64 和 ARM64 均有预编译支持。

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

### 一键配置终端图标

v0.1.7 起，安装器默认用系统的 `curl` 下载 [Symbols Nerd Font Mono 3.5.1](https://github.com/ryanoasis/nerd-fonts/releases/tag/v3.5.1)，校验 SHA-256 后安装到当前用户的字体目录。Windows 会同时注册用户字体。**只配置你选中的应用**，将图标字体追加到原有字体列表，保留主字体、字号和字重。

在上面的安装命令末尾加上需要的选项，可同时选择多个应用。已经安装的用户可以下载最新脚本，直接运行下方的图标配置命令，无需重装插件。

| 应用 | PowerShell | macOS / Linux |
| --- | --- | --- |
| VS Code | `-VSCode` | `--vscode` |
| Cursor | `-Cursor` | `--cursor` |
| Windows Terminal 1.21+ | `-WindowsTerminal` | — |

```powershell
pwsh -NoProfile -File .\install-release.ps1 -IconsOnly -VSCode -Cursor -WindowsTerminal
```

```sh
sh ./install-release.sh --icons-only --vscode --cursor
```

- VS Code 和 Cursor 只修改默认用户配置中的 `terminal.integrated.fontFamily`。如果未指定终端字体，会沿用当前的 `editor.fontFamily` 或平台默认值。工作区和具名配置文件中的设置优先级可能更高。
- Windows Terminal 需先启动一次。安装器更新正式版、预览版和非商店版常规路径下已有的 `settings.json`，保留各配置文件单独指定的字体，其他配置文件继续继承默认字体。
- 首次改写已有设置时会在旁边保存 `settings.json.codex-statusline.bak`，重复运行不会重复添加字体。**完全退出并重开所选应用**，让它们加载字体。要撤销，请从字体列表中移除 `Symbols Nerd Font Mono`，或在确认没有后续修改时恢复备份。卸载插件会保留字体和应用配置。
- 远程使用时，在 app-server 主机上加 `-SkipFont` 或 `--skip-font` 跳过字体安装，在显示终端的电脑上运行图标配置命令。已装字体也可用此选项仅更新设置。若下载失败，在能访问 `raw.githubusercontent.com` 后重新运行图标配置命令。

## 首次使用

1. 在仓库里重启 Codex，请它总结当前改动但不要修改文件。底栏会保留你原来选的字段。有输出计数后可看到 `tok/s`；回复结束后，`tok/s last` 会保留最近一次估算值。
2. 如果底栏没有出现，在 `/experimental` 启用 **Custom status line**，再重启 Codex。
3. 打开 `/statusline` → **Choose a status line provider** → **Codex Statusline**。

原生底栏和自定义底栏不能同时显示。想切回原生底栏，在同一菜单选 **Default status line**，不用卸载。无论选哪个底栏，原生的 `/status` 命令都能用。

## 配置显示

插件在后台加载显示配置，期间可以响应 Codex 的发现请求。磁盘较慢时，第一次读取的底栏可能为空，配置就绪后会在后续刷新时显示。

Cometix 布局在省略 `fields` 时使用双行预设。其他布局下，如果没有插件的 `config.json`，或其中省略了 `fields`，插件会在启动时从 app-server 主机的 Codex 主目录读取一次 `config.toml` 中的 `[tui].status_line`。它按原顺序显示受支持的字段，在末尾加上一次 `tps`。重复字段会按原顺序显示，超出 Codex 渲染上限时会合并重复项。修改原生字段后，重启 Codex 即可生效。要调整样式并继续跟随原生字段，可以把[基础配置示例](config.example.json)复制到**已安装的可执行文件旁边**，命名为 `config.json`。

插件优先使用 `CODEX_HOME` 指定的主目录。如果 stdio MCP 进程没有收到这个环境变量，安装器放在 `<Codex 主目录>/codex-statusline/` 下的可执行文件会通过安装位置找到主目录。从其他位置手动运行的独立程序回退到 `~/.codex`（Windows 为 `%USERPROFILE%\.codex`）。

| 字段配置 | 底栏显示 |
| --- | --- |
| 省略原生 `status_line` | 模型及推理强度、当前目录、会话名（有名称时显示）是 Codex 0.171.0 的默认三项，末尾再加 TPS。 |
| 原生 `status_line = ["git-branch", "context-remaining"]` | Git 分支、上下文余量、TPS。 |
| 原生 `status_line = []` | 只显示 TPS。 |
| 在插件 JSON 中显式设置 `fields` 数组 | 按数组显示。加入 `"tps"` 可显示 TPS，设为 `[]` 则底栏留空。 |

插件会跳过 `pull-request-number`、`task-progress` 等暂不支持的原生字段，并在启动时将字段名提示输出到标准错误流。[Codex 0.171.0 配置定义](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/core/config.schema.json#L5837)

| 平台 | 默认配置文件 |
| --- | --- |
| Windows | `%USERPROFILE%\.codex\codex-statusline\config.json` |
| macOS / Linux | `~/.codex/codex-statusline/config.json` |

如果设置了 `CODEX_HOME`，则使用 app-server 所在机器上的 `$CODEX_HOME/codex-statusline/config.json`。修改后重启 Codex，让状态栏程序重新读取配置。

要保留截图中的四项，在插件 JSON 中设置 `"fields": ["model", "git_branch", "context_remaining", "tps"]` 即可。下面的示例另外显示了缓存命中率、5 小时及每周额度的剩余百分比和重置倒计时。

```json
{
  "layout": "powerline",
  "fields": [
    "model", "git_branch", "context_remaining", "tps", "cache_hit_rate",
    "five_hour_limit", "five_hour_limit_reset_in",
    "weekly_limit", "weekly_limit_reset_in"
  ]
}
```

| 配置项 | 作用 |
| --- | --- |
| `fields` | 可选，显式指定完整字段列表及显示顺序。[可用字段](#可用字段) · [完整配置示例](config.full.example.json) |
| `layout` | `powerline`（默认）、`cometix`、`strip`、`row`、`column` 或 `plain`。 |
| `cometix_compact` | 默认关闭。设为 `true` 可缩短标签，省略附带的窗口容量、上下文 token 数和重置时间。 |
| `theme` | Powerline 配色可选 `twilight`（默认）或 `classic`。 |
| `powerline_style` | `slant`（默认斜切）、`angled`（箭头）或 `flat`（平接）。旧配置里的 `rounded` 会回退到 `slant`。 |
| `powerline_glyphs` | 切换专用分隔字形。如果显示成方框，把**终端字体**改为兼容 Powerline 的字体或 Nerd Font。 |
| `use_colors`、`colors` | 开关彩色显示，或按字段覆盖颜色。支持主题色、基本颜色名、`#RRGGBB`，或用 `null` 沿用布局的基础颜色。 |
| `show_missing` | 为支持占位的缺失值显示横线。 |
| `gap`、`wrap` | 调整间距（0–8），以及横排或色带布局是否换行。Powerline 不使用 `gap`。 |

如果 app-server 的环境信息表明终端支持真彩色或 256 色，Twilight 就会使用暖紫渐变。如果只支持基础色或无法确定颜色能力，Powerline 会使用具名 ANSI 背景色。PowerShell 下也会自动识别。设置 `NO_COLOR=1` 或 `"use_colors": false` 可以关闭颜色。

已有安装可在 app-server 主机上重新运行新版安装器，然后重启 Codex。安装器会配置 MCP 服务，使其能接收 `TERM`、`COLORTERM` 等终端环境变量，无需手动设置 `FORCE_COLOR` 或编辑 PowerShell 配置文件。远程连接或环境变量被过滤时，app-server 收到的信息可能与显示终端的实际能力不同，此时底栏可能使用基础色。

默认开启 `powerline_glyphs`。如果终端字体不支持这些字形，可设为 `false` 保留彩色分段，或设 `"use_colors": false` 改用圆点分隔。手动注册时可传入 `--config <路径>`，指定一个已存在的配置文件。

## 布局与动态指标

![Codex Statusline 的四种样式对照：斜切、箭头、平接和文字横排](screenshots/codex-statusline-style-comparison.png)

*前三种使用 `layout: "powerline"`，并将 `powerline_style` 分别设为 `slant`、`angled` 或 `flat`；最后一种使用 `layout: "row"`。图中数值仅用于示例。*

如果想保留终端背景、只给文字上色，在插件配置里用下面的横排示例。它仍会沿用原生字段。

```json
{ "layout": "row", "use_colors": true }
```

![Codex TUI 中 Agent 状态、实时与平均 TPS 和上下文余量动态变化](screenshots/codex-statusline-motion.gif)

*GIF 和样式图使用真实 Codex TUI 与 Rust 渲染器，指标来自测试快照的回放。数字用于演示工作时的显示效果，不代表实测推理速度。*

| Twilight 与 Classic | Powerline 变体 | 其他布局 |
| --- | --- | --- |
| [Twilight 斜切](screenshots/codex-statusline-twilight-slant.png) | [箭头](screenshots/codex-statusline-twilight-angled.png) | [色带 Strip](screenshots/codex-statusline-strip.png) |
| [Classic 斜切](screenshots/codex-statusline-classic-slant.png) | [平接](screenshots/codex-statusline-twilight-flat.png) | [横排 Row](screenshots/codex-statusline-row.png) |
| | | [竖排 Column](screenshots/codex-statusline-column.png) · [纯文本 Plain](screenshots/codex-statusline-plain.png) |

Codex 的单行底栏可能截断 `column` 等多行布局。参阅[录制说明](screenshots/README.md)，可重录样式图，也可以自行录制使用真实推理数据的演示。

### Cometix 双行布局

![Codex 中运行的 Cometix 布局，额度和速度来自测试快照](screenshots/codex-statusline-cometix.png)

在插件的 `config.json` 中设置 `"layout": "cometix"` 并重启 Codex。省略 `fields` 即可使用[双行预设](config.cometix.example.json)。首行显示模型、上下文容量、推理强度、项目或目录、Git 分支、上下文占用和缓存命中率。第二行显示输出速度和两组额度。手动指定 `fields` 时，TPS、平均 TPS、额度与重置时间排在第二行，其他字段排在首行，各行保留配置顺序。

Cometix 的 5 小时和每周额度显示**已用百分比**，其他布局显示剩余百分比。进度条上半格显示已用额度，下半格显示周期已过时间，重置时间末尾的 `Z` 表示 UTC。图中 5 小时额度已用 13%，时间已过 87%，绿色 `⇣74%` 表示用量进度比时间进度低 74 个百分点。红色 `⇡` 表示用量进度更快。缺少有效的当前周期重置时间时，只绘制用量，隐藏进度差。

Cometix 的标准、紧凑和单色模式都使用同一组 Nerd Font 图标。[一键配置终端图标](#一键配置终端图标)可保留原字体。截图使用的 [Maple Mono Normal NF CN Medium](https://github.com/subframe7536/maple-font/releases/download/v8.0/MapleMonoNormal-NF-CN.zip) 可按需安装。时钟图标标记 5 小时额度，日历图标标记每周额度。[80 列窗口](screenshots/codex-statusline-cometix-compact.png)可开启 `"cometix_compact": true`。如果快捷键提示占用了第二行，移除 `--no-alt-screen`，使用 Codex 全屏模式。字体和底色由终端设置决定。

## 可用字段

在插件配置中显式设置 `fields` 时，使用下列 snake_case 字段名。完整示例使用可换行的横排。Powerline 会截短较长的路径、通知和会话标签，并在字段较多时压缩可选字段的排版，以满足 Codex 的 UiTree 节点限制。

| 分类 | 配置字段 |
| --- | --- |
| 模型和运行模式 | `model`、`model_with_reasoning`、`reasoning`、`provider`、`fast_mode`、`daybreak`、`raw_output` |
| 工作区和 Git | `current_dir`、`project_name`、`hostname`、`git_branch`、`branch_changes`、`workspace_headline` |
| 版本和权限 | `codex_version`、`profile`、`permissions`、`approval_mode` |
| 用量和额度 | `context_remaining`、`context_used`、`context_window_size`、`used_tokens`、`total_input_tokens`、`output_tokens`、`cache_hit_rate`、`tps`、`average_tps`、`five_hour_limit`、`weekly_limit` |
| 额度重置 | `five_hour_limit_reset_at`、`five_hour_limit_reset_in`、`weekly_limit_reset_at`、`weekly_limit_reset_in` |
| 会话和计费 | `agent_state`、`thread_id`、`thread_name`、`thread_title`、`thread_credits`、`estimated_thread_cost` |

- `model_with_reasoning` 组合模型和已知的推理等级及服务档位，`fast_mode` 显示当前服务档位。`daybreak_blue` 和 `daybreak_red` 显示 **Daybreak on**，`standard` 显示 **Daybreak off**。快照提供生效的 access program，未暴露侧对话状态。access program 缺失时，Daybreak 的值视为未知。
- `used_tokens` 是累计输入扣除缓存读取量再加输出，扣减最低为零，结果为零时隐藏。`context_used` 衡量当前窗口的占用。快照报告的输入量、输出量、credits 或美元成本为零时照常显示。
- `cache_hit_rate` 显示当前会话的累计输入 token 中从缓存读取的比例，用 `cache_read_input_tokens` 除以 `total_input_tokens` 后转成百分比。例如，累计输入 10,000 个 token，其中 8,000 个从缓存读取，就显示 `Cache 80%`。缓存写入量和输出量不计入命中数。输入总数大于零且缓存读取量为零时显示 0%。任一计数缺失或输入总数为零时，由 `show_missing` 决定显示横线或隐藏字段。
- `thread_title` 优先显示会话名，无名字时回退到会话 ID。`run_state` 和 `total_output_tokens` 分别是 `agent_state` 和 `output_tokens` 的别名。
- `git_branch`、`project_name`、`branch_changes`、`raw_output`、`thread_name`、`workspace_headline` 和 `profile` 在缺失时隐藏。其他缺失值可按 `show_missing` 显示横线。credits 和美元成本各自判断是否可用。
- `git_branch` 和 `project_name` 在 app-server 主机上后台查询，结果就绪后随底栏后续刷新显示。`project_name` 取本地 Git checkout 的根目录名，linked worktree 使用自己的根目录名。
- `current_dir` 显示快照报告的路径。`hostname` 取 **app-server 所在主机**的 OS 主机名，远程连接时可能和 TUI 客户端原生底栏显示的主机名不同。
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
- **Status line timed out · /statusline** 在会话中反复出现时，先用 `codex --version` 确认版本。Codex CLI 从 0.175.0 起支持[自动重试](https://github.com/openai/codex/blob/rust-v0.175.0/codex-rs/tui/src/chatwidget/statusline_reader.rs#L338-L381)。每次读取最多重试两次，前提是上一次请求已结束。安装器默认给本插件设置 `tool_timeout_sec = 5`，让 Codex 能及时结束等待并重试。已有的自定义超时值会保留。
- **已安装的用户**可以在 app-server 所在机器的全局 `config.toml` 中找到已有的 `[mcp_servers.codex-statusline]`，在该段添加或修改 `tool_timeout_sec = 5`，然后重启 Codex。如果重试耗尽，底栏停止刷新，可打开 `/statusline` → **Choose a status line provider**，重新选择 **Codex Statusline** 恢复轮询。

## 更新、回退与卸载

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

## 相关项目

- [Codex Custom status line](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)：本插件使用的官方接口。
- [CCometixLine](https://github.com/Haleclipse/CCometixLine) 提供了 Cometix 配色和双层进度条的设计参考。
- [ccstatusline](https://github.com/sirmalloc/ccstatusline)：Powerline 样式的灵感来源。

## 许可证

[MIT](LICENSE)。
