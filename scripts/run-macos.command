#!/usr/bin/env bash
# 在本机 macOS 打开 SnapDesk。
#
#   ./scripts/run-macos.command                  debug 构建并打开窗口（首次要编译整棵 Rune）
#   ./scripts/run-macos.command --release        release 构建，启动更快、体积更小
#   ./scripts/run-macos.command --snap snapshots/main.png --scene default --settle
#                                                除 --release 外的参数原样交给 snapdesk
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

release=0
pass=()
for arg in "$@"; do
    case "$arg" in
        --release|-r) release=1 ;;
        *) pass+=("$arg") ;;
    esac
done

say() { printf '\n\033[1;36m==> %s\033[0m\n' "$*"; }
die() { printf '\n\033[1;31m错误：%s\033[0m\n' "$*" >&2; exit 1; }

[ "$(uname -s)" = Darwin ] || die "run-macos.command 只能在 macOS 上运行。"
command -v cargo >/dev/null 2>&1 || die "没找到 cargo。先装 Rust：https://rustup.rs"

profile=debug
[ "$release" -eq 1 ] && profile=release

say "SnapDesk（${profile}）"
printf '    dir: %s\n' "$ROOT"

cmd=(run --bin snapdesk)
[ "$release" -eq 1 ] && cmd+=(--release)
[ "${#pass[@]}" -gt 0 ] && cmd+=(-- "${pass[@]}")

printf '    cmd: cargo %s\n\n' "${cmd[*]}"
exec cargo "${cmd[@]}"
