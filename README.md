# Codex Statusline

[简体中文](README.zh-CN.md)

A Powerline-style footer for Codex CLI that shows the active model, Git branch, remaining context, and estimated output speed in tokens per second. It uses Codex’s experimental [Custom status line interface](https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md), so there is no need to fork Codex.

![Codex CLI footer showing the model, Git branch, context remaining, and tok/s in the Twilight slant style](screenshots/codex-statusline-twilight-slant.png)

*Twilight with the default slanted separators. The screenshot uses test data.*

## Install from source

You need Git, Rust 1.89 or later with Cargo, and [Codex CLI 0.171.0 or later](https://github.com/openai/codex/releases/tag/rust-v0.171.0). Check with `git --version`, `rustc --version`, and `codex --version`.

Install on the machine running the **Codex app-server**. If your terminal or Herdr connects to a remote app-server, run the installer on that host, not on the machine displaying the terminal.

**Windows (PowerShell)**

```powershell
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
.\scripts\install.ps1 --activate
```

If PowerShell blocks script execution, run the equivalent command in the cloned repository without changing your execution policy:

```powershell
cargo run --release --locked -- --install --activate
```

**macOS and Linux**

```sh
git clone https://github.com/Fzz748/codex-statusline.git
cd codex-statusline
./scripts/install.sh --activate
```

The installer builds the provider, copies it into your Codex home, and registers it as a local stdio MCP server. `--activate` also enables and selects it when there is no conflicting choice. It leaves an explicitly disabled feature or a different selected provider alone. Omit `--activate` to register it without selecting it.

## Enable and verify

1. Restart Codex and open a new chat. If the footer is already visible, send a prompt to see `tok/s` while Codex generates output.
2. If it does not appear, open `/experimental`, enable **Custom status line**, and restart Codex.
3. Open `/statusline` → **Choose a status line provider** → **Codex Statusline**.

Only one footer provider is displayed at a time. To switch back without uninstalling, select **Default status line** in the same menu. The built-in `/status` command remains available regardless of which footer you use.

## Configure the display

Copy [`config.example.json`](config.example.json) to **`config.json` next to the installed executable**. Editing the file in the cloned repository does not change the installed provider.

| Platform | Default configuration file |
| --- | --- |
| Windows | `%USERPROFILE%\.codex\codex-statusline\config.json` |
| macOS / Linux | `~/.codex/codex-statusline/config.json` |

If `CODEX_HOME` is set, use `$CODEX_HOME/codex-statusline/config.json` on the app-server host instead. The custom home directory must already exist before installation. Restart Codex after editing the file so the provider reloads it.

For example, to keep the default Powerline layout and add both quota indicators:

```json
{
  "layout": "powerline",
  "fields": ["model", "git_branch", "context_remaining", "tps", "five_hour_limit", "weekly_limit"]
}
```

| Key | What it changes |
| --- | --- |
| `fields` | Display order. Also accepts `reasoning`, `provider`, `average_tps`, `output_tokens`, and `agent_state`. Use `[]` for an empty footer. |
| `layout` | `powerline` (default), `strip`, `row`, `column`, or `plain`. |
| `theme` | Powerline palette: `twilight` (default warm purple gradient) or `classic` (256-color palette). |
| `powerline_style` | `slant` (default), `rounded`, `angled` (arrows), or `flat` (no separator glyphs). |
| `powerline_glyphs` | Toggle special separator glyphs. Use a Powerline-compatible or Nerd Font in **your terminal** if they appear as boxes. |
| `use_colors`, `colors` | Toggle colors or override colors per field. Use a named theme/basic color, a `#RRGGBB` value, or `null` to use the layout’s base color. |
| `show_missing` | Show a dash for unavailable fields instead of hiding them. |
| `gap`, `wrap` | Adjust spacing (0–8) and wrapping in row or strip layouts. Powerline ignores `gap`. |

Powerline glyphs are enabled by default. If your terminal font does not support them, set `"powerline_glyphs": false` to keep the color segments without separators. Set `"use_colors": false` for a plain, dot-separated footer. For a rounded look, set `"powerline_style": "rounded"`. If you register the provider yourself, you can pass `--config <path>` to select an existing configuration file.

## How TPS is measured

The provider divides the change in cumulative output tokens by the elapsed time between successive Codex snapshots. It is an estimate, not the model server’s decode rate. Batched updates can make the number jump or briefly show zero. The provider runs locally over stdio; it does not read session logs or credentials, send telemetry, or make network requests.

## Troubleshooting and uninstall

- **No provider in the menu:** Run `codex features list` and look for `tui_extensions_statusline`. Verify the MCP registration with `codex mcp list` on the app-server host, then restart Codex and open a new chat.
- **Footer stopped updating:** Press **F2** to inspect the error and reselect **Codex Statusline** to restart polling.
- **Updating on Windows:** Exit Codex first if the installed executable is in use, then rerun the installer from the updated checkout.
- **Uninstall:** Select **Default status line**, then run `codex mcp remove codex-statusline`. Back up `config.json` before deleting the installation directory if you want to keep your layout.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

[MIT license](LICENSE). The Powerline layout is inspired by [ccstatusline](https://github.com/sirmalloc/ccstatusline).
