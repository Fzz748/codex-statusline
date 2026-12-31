#!/bin/sh
set -eu

usage() {
    printf '%s\n' 'Usage: sh install-release.sh [--version VERSION] [--activate | --icons-only] [--skip-font] [--vscode] [--cursor]' \
        '       sh install-release.sh --uninstall [--purge]'
}

die() {
    printf 'codex-statusline: %s\n' "$*" >&2
    exit 1
}

version=
activate=false
icons_only=false
skip_font=false
vscode=false
cursor=false
uninstall=false
purge=false
while [ "$#" -gt 0 ]; do
    case "$1" in
        --version)
            [ "$#" -ge 2 ] && [ -n "$2" ] || die '--version requires a value'
            version=$2
            shift ;;
        --activate) activate=true ;;
        --icons-only) icons_only=true ;;
        --skip-font) skip_font=true ;;
        --vscode) vscode=true ;;
        --cursor) cursor=true ;;
        --uninstall) uninstall=true ;;
        --purge) purge=true ;;
        --help|-h) usage; exit 0 ;;
        *) usage >&2; die "unknown argument: $1" ;;
    esac
    shift
done

if "$uninstall"; then
    [ -z "$version" ] && ! "$activate" && ! "$icons_only" && ! "$skip_font" && ! "$vscode" && ! "$cursor" || die '--uninstall accepts only --purge'
    home=${CODEX_HOME:-${HOME:?Set CODEX_HOME or HOME}/.codex}
    install_dir=$home/codex-statusline
    if [ -x "$install_dir/codex-statusline" ]; then
        if "$purge"; then
            exec "$install_dir/codex-statusline" --uninstall --purge
        else
            exec "$install_dir/codex-statusline" --uninstall
        fi
    fi
    if "$purge"; then
        rm -f -- "$install_dir/config.json"
        rmdir -- "$install_dir" 2>/dev/null || true
    fi
    printf '%s\n' 'codex-statusline is already uninstalled.'
    exit 0
fi
if "$icons_only" && "$activate"; then die '--icons-only cannot be used with --activate'; fi
! "$purge" || die '--purge requires --uninstall'

case "$(uname -s)" in
    Linux) os=linux ;;
    Darwin) os=macos ;;
    *) die 'unsupported OS for Shell installation; use PowerShell on Windows' ;;
esac
cpu=$(uname -m)
if [ "$os" = macos ] && [ "$cpu" = x86_64 ] &&
    [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
    cpu=arm64
fi
case "$cpu" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=arm64 ;;
    *) die 'unsupported CPU architecture' ;;
esac

releases=https://github.com/Fzz748/codex-statusline/releases
asset=codex-statusline-$os-$arch.tar.gz
download() {
    curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' "$@"
}
if [ -z "$version" ]; then
    latest=$(download --head --output /dev/null --write-out '%{url_effective}' "$releases/latest") ||
        die 'could not find a stable GitHub release'
    case "$latest" in
        "$releases/tag/"*) tag=${latest#"$releases/tag/"} ;;
        *) die 'no stable GitHub release is available' ;;
    esac
    printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(\+[0-9A-Za-z.-]+)?$' ||
        die 'GitHub did not return a stable version tag'
else
    tag=v${version#v}
fi
case "$tag" in *[!a-zA-Z0-9.+-]*) die 'invalid version tag' ;; esac
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$' ||
    die 'invalid version tag'

temp=$(mktemp -d "${TMPDIR:-/tmp}/codex-statusline.XXXXXXXX")
trap 'rm -rf -- "$temp"' EXIT
trap 'exit 1' HUP INT TERM
url=$releases/download/$tag
download --output "$temp/$asset" "$url/$asset" || die "could not download $asset for $tag"
download --output "$temp/$asset.sha256" "$url/$asset.sha256" ||
    die "could not download the SHA-256 checksum for $asset"
expected=$(awk 'NR == 1 {print tolower($1)}' "$temp/$asset.sha256")
printf '%s\n' "$expected" | grep -Eq '^[0-9a-f]{64}$' || die 'invalid SHA-256 checksum file'
if command -v sha256sum >/dev/null 2>&1; then
    digest=$(sha256sum "$temp/$asset")
elif command -v shasum >/dev/null 2>&1; then
    digest=$(shasum -a 256 "$temp/$asset")
else
    die 'sha256sum or shasum is required'
fi
[ "${digest%% *}" = "$expected" ] || die "SHA-256 mismatch for $asset"

tar -xzf "$temp/$asset" -C "$temp" codex-statusline || die "could not extract $asset"
binary=$temp/codex-statusline
[ -f "$binary" ] && [ ! -L "$binary" ] || die 'the archive has no regular codex-statusline executable'
chmod u+x "$binary"
version_output=$("$binary" --version) || die 'the downloaded executable did not start'
[ "$version_output" = "codex-statusline ${tag#v}" ] || die 'downloaded executable version does not match release tag'
set -- --install
if "$icons_only"; then set -- --setup-icons; fi
if "$activate"; then set -- "$@" --activate; fi
if "$skip_font"; then set -- "$@" --skip-font; fi
if "$vscode"; then set -- "$@" --vscode; fi
if "$cursor"; then set -- "$@" --cursor; fi
"$binary" "$@"
