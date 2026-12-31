# Codex Statusline

[简体中文](README.zh-CN.md)

A Powerline footer for Codex CLI. By default it displays your supported native status-line fields in their configured order and adds output speed (TPS) at the end, using the Twilight slant style.

![An idle Codex CLI session with a four-field Twilight slant footer](screenshots/codex-statusline-live-idle.png)

*This Codex CLI 0.172.0-alpha.2 capture uses a real idle snapshot and an explicit selection of model, Git branch, remaining context, and TPS.*

## Features

- **Native Codex MCP integration.** Uses the official Custom status line interface over stdio and runs with an unmodified Codex CLI. [Official interface](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)
- **Live and average TPS.** See the recent output rate and the activity-weighted average separately. Choose from 38 fields, including native footer metrics, cache hit rate, and quota reset times.
- **Customizable layouts and Git worktree support.** Two Powerline themes, three separator styles, and five other layouts, including the two-line Cometix preset.
- **Local and cross-platform.** The running footer makes no network requests, sends no telemetry and reads no credentials or session logs. Prebuilt packages cover Windows, macOS, and Linux on x86_64 and ARM64.

## Quick install

Install on the **Codex app-server host**, including when connecting from Herdr or a remote terminal. You need [Codex CLI 0.171.0 or later](https://github.com/openai/codex/releases/tag/rust-v0.171.0) and access to [GitHub Releases](https://github.com/Fzz748/codex-statusline/releases). Prebuilt installation requires no Rust, Cargo, Git, or administrator privileges.

**macOS and Linux**

```sh
curl -fLo install-release.sh https://raw.githubusercontent.com/Fzz748/codex-statusline/main/scripts/install-release.sh
sh ./install-release.sh --activate
```

**Windows (PowerShell)**

```powershell
Invoke-WebRequest -UseBasicParsing -Uri 'https://raw.githubusercontent.com/Fzz748/codex-statusline/main/scripts/install-release.ps1' -OutFile .\install-release.ps1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Activate
```

The Windows execution policy applies only to the child process. Both installers select the latest stable release by default, verify the archive’s SHA-256, and register the provider in `CODEX_HOME` (default `~/.codex`). To register it without selecting it, omit `--activate` or `-Activate`. Activation respects an explicitly disabled feature and any existing provider choice. The printed paths identify the executable, global Codex configuration, and provider settings.

### Terminal icon setup

Starting with v0.1.7, the installer uses the system `curl` to download [Symbols Nerd Font Mono 3.5.1](https://github.com/ryanoasis/nerd-fonts/releases/tag/v3.5.1), verifies its SHA-256 and installs it for the current user. Windows also registers the font in the user registry. **Only selected apps get a settings change.** The installer appends the icon font after the current fonts, preserving the primary font, size and weight.

Add any combination of these options to the install command above. For an existing installation, download the latest script and use the commands below to set up icons without reinstalling the provider.

| Application | PowerShell | macOS / Linux |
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

- VS Code and Cursor change only `terminal.integrated.fontFamily` in the default user settings. If unset, the installer starts with the current `editor.fontFamily` or platform default. Workspace settings and named profiles may override user settings.
- Launch Windows Terminal at least once. Setup updates existing settings in the standard stable, preview and unpackaged locations. Profiles with their own font keep it. Other profiles continue to inherit the default.
- Setup saves the first original file as `settings.json.codex-statusline.bak` beside it. Rerunning setup avoids duplicate entries. **Quit and reopen the selected apps** to load the font. To undo, remove `Symbols Nerd Font Mono` from the font lists or restore the backup if you have made no later changes. Uninstalling the provider leaves the font and app settings in place.
- For remote sessions, pass `-SkipFont` or `--skip-font` on the app-server host and run icon setup on the computer displaying the terminal. You can also skip font installation if you already have the font. If the download fails, rerun icon setup when `raw.githubusercontent.com` is reachable.

## First run

1. Restart Codex in a repository and ask it to summarize the current diff without editing files. Your usual footer fields should still be there. After Codex reports output tokens, look for `tok/s`; when the reply ends, `tok/s last` retains the most recent estimate.
2. If it does not appear, open `/experimental`, enable **Custom status line**, and restart Codex.
3. Open `/statusline` → **Choose a status line provider** → **Codex Statusline**.

Only one footer provider is displayed at a time. To switch back without uninstalling, select **Default status line** in the same menu. The built-in `/status` command remains available regardless of which footer you use.

## Configure the display

The MCP server answers discovery requests while its display configuration loads. On a slow disk the first footer can be empty. Codex picks up the configured fields on a later refresh.

Cometix uses its own preset when `fields` is omitted. For other layouts, if the provider's `config.json` is absent or omits `fields`, the provider reads `[tui].status_line` once at startup from `config.toml` in the app-server host’s Codex home. It keeps supported fields in order and places `tps` at the end exactly once. Repeated native fields are shown unless they would push the footer over Codex’s rendering limits. Restart Codex to pick up edits to the native list. To customize the style while inheriting that list, copy the [base example](config.example.json) to **`config.json` next to the installed executable**.

The provider uses `CODEX_HOME` when set. If the stdio MCP environment omits it, the installed executable finds the Codex home from its location under `<Codex home>/codex-statusline/`. A standalone binary run from another directory falls back to `~/.codex` (`%USERPROFILE%\.codex` on Windows).

| Field selection | Footer |
| --- | --- |
| Native `status_line` is unset | Model with reasoning, current directory, and thread name (when available) are the Codex 0.171.0 defaults. TPS follows them. |
| Native `status_line = ["git-branch", "context-remaining"]` | Git branch, remaining context, TPS. |
| Native `status_line = []` | TPS only. |
| Explicit `fields` array in the provider JSON | Uses the specified fields. Include `"tps"` to see TPS or use `[]` for an empty footer. |

The provider skips unsupported native items such as `pull-request-number` and `task-progress` and reports their names on standard error at startup. [Codex 0.171.0 configuration schema](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/core/config.schema.json#L5837)

| Platform | Default configuration file |
| --- | --- |
| Windows | `%USERPROFILE%\.codex\codex-statusline\config.json` |
| macOS / Linux | `~/.codex/codex-statusline/config.json` |

If `CODEX_HOME` is set, use `$CODEX_HOME/codex-statusline/config.json` on the app-server host instead. Restart Codex after editing the file so the provider reloads it.

To keep the four-field footer shown in the screenshot, set `"fields": ["model", "git_branch", "context_remaining", "tps"]` in the provider JSON. The following example also shows the cache hit rate, quota percentages, and reset countdowns.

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

| Key | What it changes |
| --- | --- |
| `fields` | Optional override for the complete list and its display order. [Available fields](#available-fields) · [Full example](config.full.example.json) |
| `layout` | `powerline` (default), `cometix`, `strip`, `row`, `column`, or `plain`. |
| `cometix_compact` | Shorten labels and omit extra window sizes, token counts and reset times in Cometix (default `false`). |
| `theme` | Powerline palette. Choose `twilight` (default) or `classic`. |
| `powerline_style` | `slant` (default), `angled` (arrows), or `flat` (no separator glyphs). Older `rounded` settings fall back to `slant`. |
| `powerline_glyphs` | Toggle special separator glyphs. Use a Powerline-compatible or Nerd Font in **your terminal** if they appear as boxes. |
| `use_colors`, `colors` | Toggle colors or override colors per field. Use a named theme/basic color, a `#RRGGBB` value, or `null` to use the layout’s base color. |
| `show_missing` | Show a dash for unavailable values where a placeholder applies. |
| `gap`, `wrap` | Adjust spacing (0–8) and wrapping in row or strip layouts. Powerline ignores `gap`. |

Twilight uses its warm gradient when the app-server environment indicates truecolor or 256-color support. With basic or unknown color support, Powerline uses named ANSI background colors. Detection is automatic in PowerShell too. Set `NO_COLOR=1` or `"use_colors": false` to disable colors.

For an existing installation, rerun the updated installer on the app-server host and restart Codex. The installer configures the MCP server to receive terminal hints such as `TERM` and `COLORTERM`, without setting `FORCE_COLOR` or editing your shell profile. With a remote app-server or a filtered environment, those hints can differ from the display terminal’s capabilities, and the footer may use basic colors.

Powerline glyphs are enabled by default. If your terminal font does not support them, set `"powerline_glyphs": false` to keep the color segments without separators. Set `"use_colors": false` for a plain, dot-separated footer. If you register the provider yourself, you can pass `--config <path>` to select an existing configuration file.

## Layouts and live metrics

![Four Codex Statusline styles compared: slant, angled, flat, and row](screenshots/codex-statusline-style-comparison.png)

*The first three rows use `layout: "powerline"` with `powerline_style` set to `slant`, `angled`, or `flat`. The fourth uses `layout: "row"`. The numbers are illustrative.*

To keep your terminal background and color only the text, use a row layout. This example still inherits your native field selection.

```json
{ "layout": "row", "use_colors": true }
```

![Codex TUI demo cycling through Agent states, live and average TPS, and context remaining](screenshots/codex-statusline-motion.gif)

*The GIF and gallery use a real Codex TUI and Rust renderer with replayed sample metrics. The values illustrate the display during a run and do not measure model inference.*

| Twilight and Classic | Powerline variants | Other layouts |
| --- | --- | --- |
| [Twilight slant](screenshots/codex-statusline-twilight-slant.png) | [Angled](screenshots/codex-statusline-twilight-angled.png) | [Strip](screenshots/codex-statusline-strip.png) |
| [Classic slant](screenshots/codex-statusline-classic-slant.png) | [Flat](screenshots/codex-statusline-twilight-flat.png) | [Row](screenshots/codex-statusline-row.png) |
| | | [Column](screenshots/codex-statusline-column.png) · [Plain](screenshots/codex-statusline-plain.png) |

Codex’s single-line footer can clip multi-line layouts such as `column`. See the [recording instructions](screenshots/README.md) to reproduce the gallery and record a real inference session.

### Cometix

![Cometix running in Codex with sample usage and reset times](screenshots/codex-statusline-cometix.png)

Set `"layout": "cometix"` in the provider's `config.json` and restart Codex. Omit `fields` for the [two-line preset](config.cometix.example.json). The first line shows the model, context window, effort, project or directory, Git branch, context occupancy and cache hit rate. The second shows output speed and both usage limits. An explicit `fields` list keeps TPS, average TPS, limits and resets on the second line and other fields on the first.

Cometix shows **percent used** for the 5-hour and weekly limits. Other layouts show percent remaining. The upper half of each bar tracks usage, the lower half tracks elapsed time, and `Z` marks a UTC reset time. For example, 13% used after 87% of the window gives `⇣74%`, 74 percentage points below pace. Red `⇡` means usage is ahead of time. Without a current reset deadline, the bar shows only usage and omits the difference.

Cometix uses the same Nerd Font icons in standard, compact and monochrome modes. Use [terminal icon setup](#terminal-icon-setup) to keep your current font. The screenshot uses the optional [Maple Mono Normal NF CN Medium](https://github.com/subframe7536/maple-font/releases/download/v8.0/MapleMonoNormal-NF-CN.zip). The clock marks the 5-hour window and the calendar marks the weekly window. For [80 columns](screenshots/codex-statusline-cometix-compact.png), try `"cometix_compact": true`. If a shortcut hint clips the second line, run Codex in fullscreen without `--no-alt-screen`. The terminal controls the font and background.

## Available fields

Use the snake_case names below for an explicit provider `fields` list. The full example uses a wrapping row. Powerline abbreviates long paths, headlines, and thread labels and compacts optional segments in large selections to fit Codex’s UiTree budget.

| Group | Configuration names |
| --- | --- |
| Model and mode | `model`, `model_with_reasoning`, `reasoning`, `provider`, `fast_mode`, `daybreak`, `raw_output` |
| Workspace and Git | `current_dir`, `project_name`, `hostname`, `git_branch`, `branch_changes`, `workspace_headline` |
| Version and access | `codex_version`, `profile`, `permissions`, `approval_mode` |
| Usage and quotas | `context_remaining`, `context_used`, `context_window_size`, `used_tokens`, `total_input_tokens`, `output_tokens`, `cache_hit_rate`, `tps`, `average_tps`, `five_hour_limit`, `weekly_limit` |
| Quota resets | `five_hour_limit_reset_at`, `five_hour_limit_reset_in`, `weekly_limit_reset_at`, `weekly_limit_reset_in` |
| Thread and billing | `agent_state`, `thread_id`, `thread_name`, `thread_title`, `thread_credits`, `estimated_thread_cost` |

- `model_with_reasoning` combines the model with available reasoning and service tier labels, and `fast_mode` shows the current tier. `daybreak_blue` and `daybreak_red` display **Daybreak on**, while `standard` displays **Daybreak off**. The snapshot reports the effective access program and exposes no separate side-conversation flag. An absent program leaves the value unknown.
- `used_tokens` is cumulative non-cached input plus output. It subtracts cache-read input from total input, saturates that subtraction at zero, and hides a zero total. `context_used` measures occupancy in the current window. Reported zero input, output, credits, or USD cost remain visible.
- `cache_hit_rate` shows the share of this thread’s cumulative input tokens served from cache. It divides `cache_read_input_tokens` by `total_input_tokens` and displays the result as a percentage. For example, 8,000 cache-read tokens out of 10,000 input tokens display as `Cache 80%`. Cache writes and output tokens do not count as cache hits. A reported zero cache count with positive input yields 0%. If either count is missing or total input is zero, `show_missing` controls whether the field shows a dash or is hidden.
- `thread_title` uses the reported name when available and falls back to the thread ID. `run_state` and `total_output_tokens` are aliases for `agent_state` and `output_tokens`.
- `git_branch`, `project_name`, `branch_changes`, `raw_output`, `thread_name`, `workspace_headline`, and `profile` hide when unavailable. Other missing values can use `show_missing`. Missing credits and USD cost are independent.
- `git_branch` and `project_name` are looked up in the background on the app-server host. They appear on a subsequent footer refresh when the result is ready. `project_name` uses the local checkout’s root directory name, including for a linked worktree.
- `current_dir` displays the path reported in the snapshot. `hostname` is the **app-server host’s** OS hostname. A remote TUI can display a different hostname in its built-in footer.
- `branch_changes` refreshes in the background only when selected. It counts committed line changes from the default branch’s merge base to `HEAD`, using a local symbolic remote HEAD or, as a fallback, a local `main` or `master` ref. Results are cached per workspace and commit pair. Worktree edits, staged edits, and untracked files are outside this count. The lookup uses existing local Git data and hides the field when there is no usable local base.

### Quota reset fields

| Field | Example |
| --- | --- |
| `five_hour_limit_reset_at` | `5h Reset 15:30 UTC` |
| `five_hour_limit_reset_in` | `5h Reset 2h 15m` |
| `weekly_limit_reset_at` | `W Reset Dec 4 09:00 UTC` |
| `weekly_limit_reset_in` | `W Reset 3d 12h` |

Quota fields use the 300- and 10080-minute windows in the Codex snapshot. For snapshots that omit window durations, the provider falls back to the conventional primary and secondary slots. Absolute times are always UTC, including on remote app-server hosts. The countdown refreshes when Codex reads the footer and displays `Due` once the timestamp passes. The quota percentage still comes from the last snapshot. Missing or invalid timestamps follow `show_missing`.

### Unavailable in the 0.171.0 snapshot

`pull_request_number` requires the open PR associated with the current branch. `task_progress` requires the latest `update_plan` counts. Both fields are currently unsupported. [Native footer values](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/tui/src/chatwidget/status_surfaces.rs) · [MCP snapshot types](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts)

## How TPS is measured

Codex reports cumulative output tokens in its status-line snapshot. It may report a batch only after a model response ends. The footer divides each increase by the observed active time since the last reported increase. When a reply fits between polls, the poll interval is the only available timing. `tok/s last` keeps the latest estimate visible during gaps and after the reply. `— tok/s` means there is no estimate yet, which can happen before the first token count or when resuming a thread. `average_tps` uses measured active time for the turn and excludes observed tool-waiting intervals. All rates use a monotonic clock and are tracked by thread.

## Troubleshooting

- **No provider in the menu:** Run `codex features list` and look for `tui_extensions_statusline`. Verify the MCP registration with `codex mcp list` on the app-server host, then restart Codex and open a new chat.
- If **Status line timed out · /statusline** appears during a session, use Codex CLI 0.175.0 or later for [automatic retries](https://github.com/openai/codex/blob/rust-v0.175.0/codex-rs/tui/src/chatwidget/statusline_reader.rs#L338-L381). Codex retries a read up to twice, waiting for the previous request to finish before each retry. The installer sets `tool_timeout_sec = 5` for this MCP server so a stalled request can finish in time for a retry. It preserves an explicit timeout.
- **Existing installations.** In the app-server host’s global `config.toml`, add or update `tool_timeout_sec = 5` in the existing `[mcp_servers.codex-statusline]` section, then restart Codex. If Codex exhausts its retries, open `/statusline` → **Choose a status line provider** and reselect **Codex Statusline** to restart it in the current session.

## Update, roll back, or uninstall

### Update or roll back

Rerun either quick-install command to update. Your `config.json` is preserved. If Windows reports that the executable is in use, close Codex and stop any remaining `codex-statusline.exe` process, then retry. To select an existing release tag, replace `v0.1.0` in these examples:

```sh
sh ./install-release.sh --version v0.1.0
```

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Version v0.1.0
```

### Uninstall

Run the matching command using the same `CODEX_HOME` you installed into. The installer removes its own MCP registration and executable. It switches to the built-in footer only if Codex Statusline is selected. It preserves provider settings by default.

```sh
sh ./install-release.sh --uninstall
# Delete provider settings as well
sh ./install-release.sh --uninstall --purge
```

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Uninstall
# Delete provider settings as well
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install-release.ps1 -Uninstall -Purge
```

If you installed an older binary without an uninstall command, install the current version first. If you removed the executable by hand, run a separate copy of the current executable with `--uninstall` to remove its registration.

<details>
<summary>Install from source</summary>

Use Git and stable Rust with Cargo (1.89 or later).

```sh
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
cargo run --release --locked -- --install --activate
```

The command works in PowerShell too. The repository also includes [a Shell build helper](scripts/install.sh) and [a PowerShell build helper](scripts/install.ps1).

</details>

## Release targets

A `v*` tag matching `Cargo.toml` runs the six-target [Release workflow](.github/workflows/release.yml). A manual workflow run builds and uploads CI artifacts for review. A tag push publishes a GitHub Release after all checks pass.

| Platform | Architectures | Asset suffix |
| --- | --- | --- |
| Windows | x86_64, ARM64 | `windows-{x86_64,arm64}.zip` |
| macOS 11+ | x86_64, ARM64 | `macos-{x86_64,arm64}.tar.gz` |
| Linux | x86_64, ARM64 | `linux-{x86_64,arm64}.tar.gz` |

Assets use the `codex-statusline-` prefix and have sibling `.sha256` files. Each package contains the executable, MIT license, and both configuration examples. Linux builds link musl statically to avoid a glibc version requirement.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
sh tests/install-release.sh
```

On Windows, run `pwsh -NoProfile -File tests/install-release.ps1` after the release build.

## Related work

- [Codex Custom status line](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md): the official interface this provider uses.
- [CCometixLine](https://github.com/Haleclipse/CCometixLine) inspired the Cometix colors and dual progress bars.
- [ccstatusline](https://github.com/sirmalloc/ccstatusline): inspiration for the Powerline layout.

## 社区

本开源项目已链接并认可 [LINUX DO 社区](https://linux.do/)。

## License

[MIT](LICENSE).
