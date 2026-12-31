#!/bin/sh
set -eu
project=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
test_tmp=$(mktemp -d)
trap 'rm -rf -- "$test_tmp"' EXIT
mkdir "$test_tmp/bin" "$test_tmp/stage"
export MOCK_ROOT=$test_tmp CODEX_HOME="$test_tmp/Codex home"
export PATH="$test_tmp/bin:$PATH"
export MOCK_FAILURE="" MOCK_OS=Linux MOCK_ARCH=x86_64
export MOCK_TRANSLATED=0
export MOCK_TAG=v0.1.0 MOCK_ASSET=codex-statusline-linux-x86_64.tar.gz

cat > "$test_tmp/bin/uname" <<'SH'
#!/bin/sh
case "$1" in -s) echo "$MOCK_OS";; -m) echo "$MOCK_ARCH";; *) exit 1;; esac
SH
cat > "$test_tmp/bin/sysctl" <<'SH'
#!/bin/sh
printf '%s\n' "$MOCK_TRANSLATED"
SH
cat > "$test_tmp/bin/curl" <<'SH'
#!/bin/sh
set -eu
output=
url=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output) output=$2; shift ;;
        https://github.com/*) url=$1 ;;
    esac
    shift
done
printf '%s\n' "$url" >> "$MOCK_ROOT/requests"
repo=https://github.com/Fzz748/codex-statusline/releases
case "$url" in
    "$repo/latest") printf '%s/tag/%s' "$repo" "$MOCK_TAG" ;;
    "$repo/download/$MOCK_TAG/$MOCK_ASSET")
        [ "$MOCK_FAILURE" != download ] || exit 22
        cp "$MOCK_ROOT/release.tar.gz" "$output" ;;
    "$repo/download/$MOCK_TAG/$MOCK_ASSET.sha256")
        cp "$MOCK_ROOT/release.sha256" "$output" ;;
    *) exit 33 ;;
esac
SH
cat > "$test_tmp/stage/codex-statusline" <<'SH'
#!/bin/sh
set -eu
case "$1" in
    --version) printf 'codex-statusline %s\n' "${MOCK_TAG#v}" ;;
    --install)
        dir=$CODEX_HOME/codex-statusline
        mkdir -p "$dir"
        cp "$0" "$dir/codex-statusline"
        printf '%s\n' "$*" >> "$MOCK_ROOT/installs" ;;
    --setup-icons)
        printf '%s\n' "$*" >> "$MOCK_ROOT/icons" ;;
    --uninstall)
        dir=$CODEX_HOME/codex-statusline
        rm -f -- "$dir/codex-statusline"
        if [ "${2:-}" = --purge ]; then rm -f -- "$dir/config.json"; fi ;;
    *) exit 21 ;;
esac
SH
chmod +x "$test_tmp/bin/"* "$test_tmp/stage/codex-statusline"

pack() {
    tar -czf "$test_tmp/release.tar.gz" -C "$test_tmp/stage" codex-statusline
    hash_archive
}
hash_archive() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$test_tmp/release.tar.gz"
    else
        shasum -a 256 "$test_tmp/release.tar.gz"
    fi > "$test_tmp/release.sha256"
}
run() { sh "$project/scripts/install-release.sh" "$@"; }
pack
run --activate
grep -Fx 'https://github.com/Fzz748/codex-statusline/releases/latest' "$test_tmp/requests"
grep -Fx -- '--install --activate' "$test_tmp/installs"
run --activate --cursor --skip-font --vscode
grep -Fx -- '--install --activate --skip-font --vscode --cursor' "$test_tmp/installs"
run --icons-only --vscode --cursor
grep -Fx -- '--setup-icons --vscode --cursor' "$test_tmp/icons"
if run --icons-only --activate; then exit 1; fi
if run --uninstall --cursor; then exit 1; fi
settings=$CODEX_HOME/codex-statusline/config.json
echo 'user settings' > "$settings"

for platform in 'Linux aarch64 linux-arm64' 'Darwin x86_64 macos-x86_64' 'Darwin arm64 macos-arm64'; do
    set -- $platform
    export MOCK_OS=$1 MOCK_ARCH=$2 MOCK_ASSET=codex-statusline-$3.tar.gz MOCK_TAG=v1.2.3
    : > "$test_tmp/requests"
    run --version 1.2.3
    grep -Fx "https://github.com/Fzz748/codex-statusline/releases/download/v1.2.3/$MOCK_ASSET" "$test_tmp/requests"
    [ "$(wc -l < "$test_tmp/requests")" -eq 2 ]
    grep -Fx 'user settings' "$settings"
done
export MOCK_ARCH=x86_64 MOCK_TRANSLATED=1
run --version 1.2.3
export MOCK_TRANSLATED=0 MOCK_ARCH=arm64

installed=$CODEX_HOME/codex-statusline/codex-statusline
cp "$installed" "$test_tmp/preexisting"
before=$(wc -l < "$test_tmp/installs")
export MOCK_FAILURE=download
if run --version v1.2.3; then exit 1; fi
export MOCK_FAILURE=""
printf '%064d\n' 0 > "$test_tmp/release.sha256"
if run --version v1.2.3; then exit 1; fi
echo 'broken archive' > "$test_tmp/release.tar.gz"
hash_archive
if run --version v1.2.3; then exit 1; fi
[ "$(wc -l < "$test_tmp/installs")" -eq "$before" ]
cmp "$installed" "$test_tmp/preexisting"

export MOCK_TAG=v2.0.0-rc.1
if run; then exit 1; fi
invalid_tag=$(printf '1.2.3\n4.5.6')
if run --version "$invalid_tag"; then exit 1; fi
run --uninstall
[ ! -f "$installed" ] && [ -f "$settings" ]
run --uninstall --purge
run --uninstall --purge
[ ! -e "$settings" ]
printf '%s\n' 'Shell release installer tests passed.'
