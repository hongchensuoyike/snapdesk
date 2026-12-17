#!/usr/bin/env bash
# 把 release 版 SnapDesk 装进 ~/Applications/SnapDesk.app（带图标，ad-hoc 签名）。
# 安装后的 App 有固定路径和 bundle id（com.xduncle.snapdesk），辅助功能授权可以一直沿用，
# 不会像 cargo run 那样每次重编译都换了授权对象。
#
#   ./scripts/install.command            构建 release 并安装、启动
#   ./scripts/install.command --no-build 直接用已有的 target/release/snapdesk 安装
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

build=1
for arg in "$@"; do
    case "$arg" in
        --no-build) build=0 ;;
        *) echo "未知参数：$arg" >&2; exit 1 ;;
    esac
done

[ "$(uname -s)" = Darwin ] || { echo "只支持 macOS" >&2; exit 1; }
[ -x ../rune/scripts/mac-app ] || { echo "找不到 ../rune/scripts/mac-app（需要同级的 Rune 仓库）" >&2; exit 1; }

if [ "$build" -eq 1 ]; then
    echo "==> cargo build --release --bin snapdesk"
    cargo build --release --bin snapdesk
fi

echo "==> 安装到 ~/Applications/SnapDesk.app"
exec ../rune/scripts/mac-app \
    --name SnapDesk \
    --id com.xduncle.snapdesk \
    --exe snapdesk \
    --bin target/release/snapdesk \
    --icon assets/icon.icns
