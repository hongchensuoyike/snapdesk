#!/usr/bin/env bash
# 把 release 版 SnapDesk 装进 ~/Applications/SnapDesk.app（带图标，签名）。
# 安装后的 App 有固定路径和 bundle id（com.xduncle.snapdesk），辅助功能授权可以一直沿用。
# 用钥匙串里稳定的代码签名身份（Apple Development 等）而不是临时 ad-hoc 签名：
# ad-hoc 的 designated requirement 是 cdhash，重编译后会变，macOS 会认为换了 App 而让辅助功能授权失效。
# 可用环境变量 MAC_APP_SIGN 指定身份；找不到身份时回退 ad-hoc。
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

sign_identity="${MAC_APP_SIGN:-}"
if [ -z "$sign_identity" ]; then
    sign_identity="$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/^[[:space:]]*[0-9][0-9]*) [0-9A-F]* "\(.*\)"$/\1/p' | head -1)"
fi

echo "==> 安装到 ~/Applications/SnapDesk.app"
if [ -n "$sign_identity" ]; then
    echo "==> 使用稳定代码签名身份：$sign_identity"
    export MAC_APP_SIGN="$sign_identity"
else
    echo "警告：钥匙串里没有可用的代码签名身份，回退 ad-hoc 签名；以后重新编译后可能需要重新授权辅助功能。" >&2
fi

exec ../rune/scripts/mac-app \
    --name SnapDesk \
    --id com.xduncle.snapdesk \
    --exe snapdesk \
    --bin target/release/snapdesk \
    --icon assets/icon.icns
