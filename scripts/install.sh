#!/bin/sh
set -eu

project=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project"
if [ "${1:-}" = --icons-only ]; then
    shift
    exec cargo run --release --locked -- --setup-icons "$@"
fi
exec cargo run --release --locked -- --install "$@"
