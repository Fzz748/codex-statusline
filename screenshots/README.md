# Recording Codex Statusline

[中文说明](#录制说明)

The recording script explicitly selects `model`, `git_branch`, `context_remaining`, and `tps` so the screenshots are reproducible across different native footer configurations. The idle capture uses a real Codex snapshot and the Rust provider directly. The gallery and GIF replay sample counters and Agent states in the official MCP snapshot envelope, through the Rust provider and a real Codex TUI. The GIF also displays `average_tps` and `agent_state`. The replay does not perform inference. Some versions of Codex clip the column layout to one line.

To regenerate the images on Linux, install Codex CLI 0.171.0 or later, Node.js 18+, Xvfb, xterm, xwininfo, ImageMagick, FFmpeg, and a Nerd Font. In the repository root, run:

```sh
cargo build --release --locked
STATUSLINE_FONT='DejaVuSansM Nerd Font Mono' bash scripts/record-demo.sh
# For a font kept outside your system font directories
STATUSLINE_FONT_FILE=/path/to/DejaVuSansMNerdFontMono-Regular.ttf bash scripts/record-demo.sh
```

The optional first argument sets the output directory. `STATUSLINE_BINARY`, `XVFB`, and `XTERM` can point to alternate executable paths. The script uses temporary homes, a disposable workspace with a `main` branch marker, a loopback model endpoint, and an isolated X display. It inherits no authentication environment.

## Cometix captures

The two Cometix images use Codex CLI 0.180.0 in fullscreen, xterm.js with Maple Mono Normal NF CN Medium and background `#35353C`. The regular view is 102 columns wide. The 80-column capture sets `"cometix_compact": true`. Both use the Rust provider with sample counters and deadlines from the `cometix` mode in [demo-fixture.js](../scripts/demo-fixture.js).

To replay these counters, use a disposable Codex home and the local model settings in [record-demo.sh](../scripts/record-demo.sh). In that temporary configuration, start the provider through Node with the following arguments, replacing the paths with absolute paths. Open Codex in a fullscreen terminal and allow three seconds for the Git and speed fields to refresh.

```toml
[mcp_servers.codex-statusline]
command = "node"
args = [
  "/path/to/codex-statusline/scripts/demo-fixture.js",
  "/path/to/codex-statusline/target/release/codex-statusline",
  "/path/to/codex-statusline/config.cometix.example.json",
  "/path/to/codex-statusline",
  "cometix"
]
env_vars = ["TERM", "COLORTERM"]
```

## Record real inference

Use an authorized Codex session in a disposable public workspace and configure `model`, `git_branch`, `context_remaining`, `tps`, `average_tps`, and `agent_state`. Verify account details, tokens, and private paths are outside the capture area. Start recording, submit a benign prompt such as “Explain how a bicycle changes gears in eight short paragraphs,” then stop the recording when the footer returns to ready.

On Linux/X11, use `xwininfo` to get the capture rectangle. Replace the dimensions and coordinates below with the footer’s actual bounds. The command records for 12 seconds and uses a 128-color palette to keep the GIF small.

```sh
ffmpeg -f x11grab -framerate 8 -video_size 860x120 -i "$DISPLAY+40,450" -t 12 \
  -filter_complex_threads 1 \
  -filter_complex 'split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=none' \
  -loop 0 codex-statusline-live.gif
```

On Windows, macOS, or Wayland, use your desktop recorder or OBS to capture the same rectangle as a video. Replace the X11 input above with `-i recording.mp4` and retain the palette filter. Review the first and last frames and the transition between them before committing an asset.

## 录制说明

录制脚本显式选用 `model`、`git_branch`、`context_remaining` 和 `tps`，使用不同原生底栏配置也能复现。空闲截图由 Codex 的真实快照和 Rust Provider 直接生成。样式截图和 GIF 在真实的 Codex TUI 中经过 Rust Provider 渲染，速度与 Agent 状态来自按官方 MCP 格式回放的测试快照。GIF 还显示 `average_tps` 和 `agent_state`。部分 Codex 版本的底栏会把 Column 布局截成一行。

在 Linux 上安装 Codex CLI 0.171.0 或更新版本、Node.js 18+、Xvfb、xterm、xwininfo、ImageMagick、FFmpeg 和 Nerd Font，再从仓库根目录运行上面的构建和录制命令。可用第一个参数改输出目录，用 `STATUSLINE_BINARY`、`XVFB`、`XTERM` 指定程序位置。脚本使用临时 Codex 配置、空工作区、回环模型端点和独立 X 显示，不继承认证环境。

两张 Cometix 截图使用全屏 Codex CLI 0.180.0、xterm.js、Maple Mono Normal NF CN Medium 和 `#35353C` 终端背景。标准版为 102 列，80 列紧凑版开启 `"cometix_compact": true`。复现时沿用录制脚本的临时主目录和本地模型设置，按上方 TOML 示例替换临时配置中的 MCP 服务，使用项目绝对路径。以全屏模式启动 Codex，等待 Git 和速度指标刷新即可。

要录真实推理，请在有授权的 Codex 会话中使用公开测试工作区，开启 `model`、`git_branch`、`context_remaining`、`tps`、`average_tps` 和 `agent_state`。用 `xwininfo` 确定底栏坐标，替换上面 FFmpeg 命令的尺寸与位置，开始录制后发送普通提示词，例如“用八个简短段落介绍自行车如何换挡”。在 Agent 回到就绪后结束录制。Windows、macOS 或 Wayland 可以先用系统录屏或 OBS，再用 `-i recording.mp4` 转成 GIF。提交前检查整个录制范围内没有账号、令牌或私有路径。
