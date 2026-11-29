# codex-statusline

一个独立的 Rust stdio MCP Server，通过 Codex CLI 的 **Custom status line** 扩展渲染终端页脚。默认页脚示例：

```text
 GPT Test ▶ main ▶ Ctx █████░░░ 58% left ▶ 27.5 tok/s ▶
```

Provider 通过 stdio 接收 Codex 快照，读取自己的可选显示配置，统计保存在进程内存。分支从快照所指工作目录的本地 Git HEAD 获取，支持普通仓库、worktree 和子模块。脱离 HEAD 或非 Git 目录时会隐藏分支。安装程序只操作 Codex 的 `config.toml` 和安装目录。项目没有网络客户端、认证令牌访问、会话日志读取或遥测。

## 安装

需要 Rust 1.89+ 和支持实验功能 **Custom status line** 的 Codex CLI。可用 `codex features list` 查找 `tui_extensions_statusline`。在启动 Codex app-server 的机器上安装。分离部署时，终端所在机器与 app-server 所在机器可能不同，MCP 命令及其绝对路径以 app-server 为准。

Linux / macOS：

```sh
./scripts/install.sh --activate
```

Windows PowerShell：

```powershell
.\scripts\install.ps1 --activate
```

脚本构建锁定依赖的 Release 版本，将程序安装到 `${CODEX_HOME:-~/.codex}/codex-statusline/`（Windows 默认是 `%USERPROFILE%\.codex\codex-statusline\`），再新增全局 `mcp_servers.codex-statusline`。省略 `--activate` 可只注册。已有其他 MCP Server、TOML 注释、显式关闭的功能开关和已有的其他页脚选择都会被保留。如果同名 Server 已经指向另一个命令，安装会停止。重复安装可更新同一路径的二进制。Windows 下如旧进程占用 EXE，请先退出 Codex 再升级。

安装后重启 Codex。若只注册了 Server，或安装保留了现有选择，在 `/experimental` 启用 **Custom status line** 后重启，在新对话中打开 `/statusline` → **Choose a status line provider** → **Codex Statusline**。如果轮询异常，按 F2 查看 Codex 报告，并重新选择 Provider 以启动轮询。需要单次试用时，可以在 Codex 启动参数中传入下面两个覆盖项：

```sh
codex --enable tui_extensions_statusline \
  -c 'tui.status_line_provider={server="codex-statusline",tool="statusline"}'
```

卸载时，先通过 `/statusline` 选回内置项，再用 `codex mcp remove codex-statusline` 移除注册。安装目录含独立显示配置，需要保留时先备份后再删除目录。

## 自定义显示

将 [config.example.json](config.example.json) 复制为已安装二进制旁的 `config.json`，编辑后重启 Codex 以重启 Provider。手动注册或启动时也可以传 `--config <路径>`。

| 键 | 设置 |
| --- | --- |
| `fields` | 数组决定显示字段和顺序。重复项只显示第一次，未知字段跳过，空数组清空页脚 |
| `layout` | `powerline` 为默认单行，`strip` 为分段色带，`row` 为经典横排，`column` 为竖排，`plain` 为纯文本 |
| `powerline_glyphs` | 安装 Powerline 或 Nerd Font 并设置为终端字体后，可设为 `true` 使用无缝箭头。默认使用通用三角符号 |
| `gap` | 色带段间、横排列间或竖排行间的间隔，限制在 0–8，纯文本至少 1 个空格 |
| `wrap` | 控制横排或分段色带是否换行 |
| `colors` | 逐字段覆盖前景色，可用 Codex 主题色、基础命名颜色或 `#RRGGBB`，`null` 使用布局的基础文字颜色 |
| `use_colors` | `false` 关闭全部着色 |
| `show_missing` | `true` 显示 `—`，`false` 隐藏缺失值 |

Powerline 默认显示 `model`、`git_branch`、`context_remaining` 和 `tps`。还可在 `fields` 中加入 `provider`、`reasoning`、`average_tps`、`output_tokens`、`five_hour_limit`、`weekly_limit` 和 `agent_state`。省略 `fields` 时，其他布局使用完整指标列表。页脚可用宽度和高度由 Codex TUI 决定，空间不足时可能显示省略号。

色带背景需要支持 256 色或真彩色的终端。单行分段与斜箭头参考了 [ccstatusline Powerline](https://github.com/sirmalloc/ccstatusline/blob/main/screenshots/powerline-flex.png)。

上下文余量优先使用 Codex 提供的使用百分比，缺少时尝试从上下文窗口大小和当前使用 Token 计算。5 小时和每周额度显示 **剩余百分比**，优先匹配 Codex 额度桶里 300 和 10,080 分钟的窗口。缺失窗口时长时才按 primary 对应 5 小时、secondary 对应每周回退。Agent 状态遵循快照的 `starting`、`ready`、`working`、`waiting`、`thinking`。将来出现的新字符串仍可显示。

## 吞吐量

- **tok/s**（经典横排显示为 **TPS**）是相邻两个有效活动快照的累计输出 Token 增量除以两次采样的单调时钟间隔。Codex 通常以约一秒为周期读取页脚。若当前采样周期还没有更新 Token 计数，显示 0。后端集中上报时数字可能跳变。
- **Avg**（经典横排显示为 **Avg TPS**）使用当前观察段累计的有效输出增量除以有效区间的时间总和。以 `working` 或 `thinking` 开始的区间计入平均值，包含转入 `ready` 或 `waiting` 时可能带来的最后一次计数更新。后续等待和空闲时间不计入。下一轮进入活动状态时重新起算。
- **Out** 直接显示 Codex 报告的线程累计输出。历史用量只作为恢复后的基线。缺失或无效计数、计数回退、超过 6 秒未采样、Provider 进程重启都会重新建立基线。缺失 Thread ID 时仍渲染其快照字段，吞吐量留空。
- 每个进程按快照的 Thread ID 隔离最多 256 个线程，使用最旧采样驱逐。Herdr 每个 pane 仍运行现有的 Codex TUI，同一进程内切换线程也按照 Thread ID 分流。独立进程分别采样，重新连接后从新基线开始。

## 协议与测试

MCP 使用按行分隔的 UTF-8 JSON-RPC 2.0，参考版本为 `2025-06-18`。Server 通过 `tools/list` 的 `_meta["openai/ui"].entrypoints` 广告一个 Statusline，读取 `params._meta["com.openai/codex-statusline-state"]`，在 `resources/read` 返回单个 `application/json` 文本资源。它也提供 starter 中的 `initialize`、`ping`、`tools/call`、`resources/list` 和 `resources/templates/list`。缺失、未知和类型变化的快照字段按字段处理。UiTree 支持行、列、主题 Text、字符串和空值输出，限制字段数和叶子文本长度以符合 Codex 页脚预算。日志只走 stderr。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

单元测试通过可控的单调时间验证吞吐量。协议测试启动真实 stdio 二进制，覆盖发现、资源读取、错误响应和跨线程快照。安装测试在临时 Codex 配置目录运行。仓库包含 Linux、Windows、macOS 测试矩阵。

协议按 OpenAI Codex 的官方 Skill 与模板实现。布局使用本机 Codex 版本和较新的参考版本都支持的 UiTree 节点。 [create-statusline Skill](https://github.com/openai/codex/blob/8cae463a69aced7705440acaaa9c9cba2d36e056/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md) · [Python starter](https://github.com/openai/codex/blob/8cae463a69aced7705440acaaa9c9cba2d36e056/codex-rs/skills/src/assets/samples/create-statusline/assets/statusline.py) · [本机版 UiTree 类型](https://github.com/openai/codex/blob/rust-v0.172.0-alpha.2/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts) · [较新版快照及 UiTree 类型](https://github.com/openai/codex/blob/8cae463a69aced7705440acaaa9c9cba2d36e056/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts) · [Herdr](https://github.com/herdrdev/herdr)

## 许可证

本项目采用 [MIT 许可证](LICENSE)。
