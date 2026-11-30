# Codex Statusline

[English](README.md)

为 Codex CLI 底栏添加 Powerline 样式，默认显示当前模型、Git 分支、上下文余量和估算的输出速度（`tok/s`）。通过 Codex 的实验性 [Custom status line 接口](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md) 渲染，不需要 fork Codex。

![Codex CLI 底栏：Twilight 斜切样式，显示模型、Git 分支、上下文余量和 tok/s](screenshots/codex-statusline-twilight-slant.png)

*Twilight 默认斜切样式。截图使用测试数据。*

## 从源码安装

需要 Git、Rust 1.89 或更新版本（含 Cargo），以及 [Codex CLI 0.171.0 或更新版本](https://github.com/openai/codex/releases/tag/rust-v0.171.0)。可以用 `git --version`、`rustc --version` 和 `codex --version` 确认。

在**运行 Codex app-server 的机器**上安装。如果终端或 Herdr 连接的是远端 app-server，请在远端执行，而不是在显示终端的电脑上执行。

**Windows（PowerShell）**

```powershell
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
.\scripts\install.ps1 --activate
```

如果 PowerShell 拦截脚本，在仓库目录直接运行等价命令，不用修改执行策略：

```powershell
cargo run --release --locked -- --install --activate
```

**macOS / Linux**

```sh
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
./scripts/install.sh --activate
```

安装器编译程序，将它复制到 Codex 配置目录，并注册为本地 stdio MCP 服务。`--activate` 会在没有配置冲突时启用并选中它；如果你明确关闭了实验开关，或已经选了其他底栏，安装器会保留你的设置。省略 `--activate` 只注册，不选中。

## 启用和验证

1. 重启 Codex，打开一个新对话。如果底栏已经出现，发一条消息，生成时观察 `tok/s`。
2. 如果底栏没有出现，在 `/experimental` 启用 **Custom status line**，再重启 Codex。
3. 打开 `/statusline` → **Choose a status line provider** → **Codex Statusline**。

原生底栏和自定义底栏不能同时显示。想切回原生底栏，在同一菜单选 **Default status line**，不用卸载。无论选哪个底栏，原生的 `/status` 命令都能用。

## 配置显示

把 [`config.example.json`](config.example.json) 复制到**已安装的可执行文件旁边**，命名为 `config.json`。只改克隆仓库里的示例文件不会生效。

| 平台 | 默认配置文件 |
| --- | --- |
| Windows | `%USERPROFILE%\.codex\codex-statusline\config.json` |
| macOS / Linux | `~/.codex/codex-statusline/config.json` |

如果设置了 `CODEX_HOME`，则使用 app-server 所在机器上的 `$CODEX_HOME/codex-statusline/config.json`。自定义的 Codex 配置目录需在安装前创建。修改后重启 Codex，让状态栏程序重新读取配置。

例如，保留默认 Powerline 布局，再加上 5 小时和每周额度：

```json
{
  "layout": "powerline",
  "fields": ["model", "git_branch", "context_remaining", "tps", "five_hour_limit", "weekly_limit"]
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
| 会话和计费 | `agent_state`、`thread_id`、`thread_name`、`thread_title`、`thread_credits`、`estimated_thread_cost` |

- `model_with_reasoning` 组合模型和已知的推理等级及服务档位，`fast_mode` 显示当前服务档位。`daybreak_blue` 和 `daybreak_red` 显示 **Daybreak on**，`standard` 显示 **Daybreak off**。快照提供生效的 access program，未暴露侧对话状态。access program 缺失时，Daybreak 的值视为未知。
- `used_tokens` 是累计输入扣除缓存读取量再加输出，扣减最低为零，结果为零时隐藏。`context_used` 衡量当前窗口的占用。快照报告的输入量、输出量、credits 或美元成本为零时照常显示。
- `thread_title` 优先显示会话名，无名字时回退到会话 ID。`run_state` 和 `total_output_tokens` 分别是 `agent_state` 和 `output_tokens` 的别名。
- `git_branch`、`project_name`、`branch_changes`、`raw_output`、`thread_name`、`workspace_headline` 和 `profile` 在缺失时隐藏。其他缺失值可按 `show_missing` 显示横线。credits 和美元成本各自判断是否可用。
- `current_dir` 显示快照报告的路径。`project_name` 取可访问的本地 Git checkout 根目录名，linked worktree 使用自己的根目录名。`hostname` 取 **app-server 所在主机**的 OS 主机名，远程连接时可能和 TUI 客户端原生底栏显示的主机名不同。
- `branch_changes` 仅在选中后后台刷新，用本地远程跟踪分支的符号 HEAD（或本地 `main`、`master`）确定默认分支，统计其 merge-base 到 `HEAD` 的已提交行数。结果按工作目录和提交对缓存。工作树、暂存区和未跟踪文件的改动不计入。查询仅使用已有的本地 Git 数据，没有可靠的本地基线时隐藏该字段。

### 0.171.0 快照暂未提供的字段

`pull_request_number` 需要当前分支对应的开放 PR，`task_progress` 需要最新的 `update_plan` 清单计数。当前版本暂未支持这两项。[原生底栏渲染](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/tui/src/chatwidget/status_surfaces.rs) · [MCP 快照类型](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts)

## TPS 怎么算

用相邻两次 Codex 快照的累计输出 token 差值除以时间间隔。它是估算值，不是服务端的原始解码速度；集中上报时数字会跳动，也可能短暂显示为 0。状态栏程序通过 stdio 在本地运行，不读取会话日志或凭据，没有遥测，也不主动联网。

## 排查和卸载

- **菜单没有 Codex Statusline：** 用 `codex features list` 检查是否有 `tui_extensions_statusline`。在 app-server 所在机器用 `codex mcp list` 确认是否注册，再重启 Codex、打开新对话。
- **底栏停止刷新：** 按 **F2** 查看错误，再重新选择 **Codex Statusline** 恢复轮询。
- **Windows 更新：** 如果旧程序还在占用可执行文件，先退出 Codex，再从更新后的仓库重新运行安装器。
- **卸载：** 选回 **Default status line**，执行 `codex mcp remove codex-statusline`。想保留显示配置的话，先备份 `config.json` 再删除安装目录。

## 开发检查

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

采用 [MIT 许可证](LICENSE)。Powerline 布局参考了 [ccstatusline](https://github.com/sirmalloc/ccstatusline)。
