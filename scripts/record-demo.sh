#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
output=${1:-"$root/screenshots"}
mkdir -p "$output"
output=$(cd "$output" && pwd)
provider=$(realpath "${STATUSLINE_BINARY:-"$root/target/release/codex-statusline"}")
codex=$(command -v codex)
node=$(command -v node)
xvfb=${XVFB:-Xvfb}
xterm=${XTERM:-xterm}
font=${STATUSLINE_FONT:-'DejaVuSansM Nerd Font Mono'}
temp=$(mktemp -d)
display_pid=
terminal_pid=
cleanup() {
    if [[ -n "$terminal_pid" ]]; then kill "$terminal_pid" 2>/dev/null || true; fi
    if [[ -n "$display_pid" ]]; then kill "$display_pid" 2>/dev/null || true; fi
    rm -rf "$temp"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
"$xvfb" -screen 0 1200x600x24 -nolisten tcp -displayfd 3 3>"$temp/display" >"$temp/xvfb.log" 2>&1 &
display_pid=$!
for ((attempt=0; attempt<50; attempt++)); do
    [[ ! -s "$temp/display" ]] || break
    sleep .1
done
[[ -s "$temp/display" ]] || { cat "$temp/xvfb.log" >&2; exit 1; }
export DISPLAY=":$(cat "$temp/display")"
# Give Codex a Git branch and an isolated configuration without credentials.
mkdir -p "$temp/demo/.git"
printf '%s\n' 'ref: refs/heads/main' > "$temp/demo/.git/HEAD"

open_terminal() {
    local name=$1 theme=$2 layout=$3 style=$4 mode=$5 fields=$6
    local home="$temp/$name"
    mkdir -p "$home/.codex" "$home/.local/share/fonts"
    if [[ -n "${STATUSLINE_FONT_FILE:-}" ]]; then
        cp "$STATUSLINE_FONT_FILE" "$home/.local/share/fonts/"
    fi
    local command="$provider" args
    args=$(printf '["--config","%s/config.json"]' "$home")
    if [[ "$mode" != idle ]]; then
        command="$node"
        args=$(printf '["%s/scripts/demo-fixture.js","%s","%s/config.json","%s/demo","%s"]' "$root" "$provider" "$home" "$temp" "$mode")
    fi
    cat >"$home/.codex/config.toml" <<TOML
model = "gpt-6.1-sol"
model_provider = "local_fixture"
check_for_update_on_startup = false
[model_providers.local_fixture]
name = "Local fixture"
base_url = "http://127.0.0.1:9/v1"
[analytics]
enabled = false
[projects."$temp/demo"]
trust_level = "trusted"
[mcp_servers.codex-statusline]
command = "$command"
args = $args
[tui]
status_line_provider = { server = "codex-statusline", tool = "statusline" }
screen_reader_detection_done = true
[tui.model_availability_nux]
"gpt-6.1-sol" = 4
[features]
tui_extensions_statusline = true
TOML
    printf '{"theme":"%s","layout":"%s","powerline_style":"%s","fields":%s,"gap":2}\n' "$theme" "$layout" "$style" "$fields" >"$home/config.json"
    (
        cd "$temp/demo"
        exec env -i DISPLAY="$DISPLAY" PATH="$PATH" LANG=C.UTF-8 COLORTERM=truecolor HOME="$home" CODEX_HOME="$home/.codex" \
            "$xterm" -name statusline-demo -tn xterm-256color -u8 -fa "$font" -fs 12 \
            -bg '#111827' -fg '#e5e7eb' -cr '#93c5fd' -b 14 -geometry 83x13+0+0 \
            -title "$name" -e "$codex" --no-daemon --no-alt-screen
    ) >"$home/terminal.log" 2>&1 &
    terminal_pid=$!
    window=
    for ((attempt=0; attempt<50; attempt++)); do
        window=$(xwininfo -root -tree | awk -v name="\"$name\"" 'index($0,name) {print $1; exit}')
        [[ -z "$window" ]] || return 0
        sleep .1
    done
    cat "$home/terminal.log" >&2
    return 1
}

close_terminal() {
    kill "$terminal_pid" 2>/dev/null || true
    wait "$terminal_pid" 2>/dev/null || true
    terminal_pid=
}

fields='["model","git_branch","context_remaining","tps"]'
motion_fields='["model","git_branch","context_remaining","tps","average_tps","agent_state"]'
open_terminal codex-statusline-live-idle twilight powerline slant idle "$fields"
sleep 3
import -window "$window" -strip -gravity South -crop 0x244+0+0 +repage "$output/codex-statusline-live-idle.png"
close_terminal

for view in twilight-slant classic-slant twilight-rounded twilight-angled twilight-flat strip row column plain; do
    theme=twilight layout=powerline style=slant selection=$fields
    case "$view" in
        classic-slant) theme=classic ;;
        twilight-rounded|twilight-angled|twilight-flat) style=${view#*-} ;;
        strip|row|column|plain) layout=$view ;;
    esac
    open_terminal "codex-statusline-$view" "$theme" "$layout" "$style" gallery "$selection"
    sleep 2.5
    import -window "$window" -strip -gravity South -crop 0x76+0+0 +repage "$output/codex-statusline-$view.png"
    close_terminal
done

open_terminal codex-statusline-motion twilight powerline slant replay "$motion_fields"
mkdir "$temp/frames"
sleep .8
for ((frame=0; frame<18; frame++)); do
    number=$(printf '%02d' "$frame")
    import -window "$window" -strip -gravity South -crop 0x114+0+0 +repage "PNG24:$temp/frames/$number.png"
    sleep .45
done
close_terminal
ffmpeg -hide_banner -loglevel error -y -framerate 2 -i "$temp/frames/%02d.png" \
    -filter_complex_threads 1 \
    -filter_complex 'split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=none' \
    -loop 0 "$output/codex-statusline-motion.gif"
chmod 644 "$output"/codex-statusline-*.png "$output/codex-statusline-motion.gif"
