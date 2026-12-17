#!/usr/bin/env bash
# 把 SnapDesk（默认 fast profile，--release 用完整 LTO）装进 ~/Applications/SnapDesk.app（带图标，签名）。
# 安装后的 App 有固定路径和 bundle id（com.xduncle.snapdesk），辅助功能授权可以一直沿用。
# 用钥匙串里稳定的代码签名身份（Apple Development 等）而不是临时 ad-hoc 签名：
# ad-hoc 的 designated requirement 是 cdhash，重编译后会变，macOS 会认为换了 App 而让辅助功能授权失效。
# 可用环境变量 MAC_APP_SIGN 指定身份；找不到身份时回退 ad-hoc。
# 安装方式是先退出正在运行的旧版、删除整个旧 App，再装新版；不做原子交换，也不自动回滚。
#
#   ./scripts/install.command            快速构建（fast profile）并安装、启动
#   ./scripts/install.command --release  用完整 LTO 的 release 构建（更小，但更慢）
#   ./scripts/install.command --no-build 直接用已有构建产物安装（配合 --release 用 release）
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

build=1
release=0
for arg in "$@"; do
    case "$arg" in
        --no-build) build=0 ;;
        --release) release=1 ;;
        *) echo "未知参数：$arg" >&2; exit 1 ;;
    esac
done

if [ "$release" -eq 1 ]; then
    profile=release
else
    profile=fast
fi

[ "$(uname -s)" = Darwin ] || { echo "只支持 macOS" >&2; exit 1; }
[ -x ../rune/scripts/mac-app ] || { echo "找不到 ../rune/scripts/mac-app（需要同级的 Rune 仓库）" >&2; exit 1; }

if [ "$build" -eq 1 ]; then
    echo "==> cargo build --profile $profile --bin snapdesk"
    cargo build --profile "$profile" --bin snapdesk
fi

BIN="target/$profile/snapdesk"
if [ ! -x "$BIN" ]; then
    echo "错误：找不到 $BIN，请先去掉 --no-build 重新构建。" >&2
    exit 1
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

LIVE_APP="$HOME/Applications/SnapDesk.app"
LIVE_EXE="$LIVE_APP/Contents/MacOS/snapdesk"

# 正在运行的旧版进程（按安装路径精确匹配，别处的 debug 构建不算）。
running_old() {
    ps -axo pid=,command= | awk -v exe="$LIVE_EXE" '
        { rest = $0; sub(/^[[:space:]]*[0-9]+[[:space:]]+/, "", rest)
          if (rest == exe || index(rest, exe " ") == 1) print $1 }
    '
}

old_pids="$(running_old)"
if [ -n "$old_pids" ]; then
    echo "==> 退出正在运行的旧版 SnapDesk"
    for pid in $old_pids; do
        osascript -l JavaScript -e '
ObjC.import("AppKit");
function run(argv) {
  const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(Number(argv[0]));
  if (!app || app.isNil()) return "gone";
  return app.terminate ? "yes" : "no";
}' "$pid" >/dev/null 2>&1 || true
    done
    waited=0
    while [ -n "$(running_old)" ]; do
        if [ "$waited" -ge 10 ]; then
            echo "错误：旧版 SnapDesk 没有在 10 秒内退出，保留旧版并中止安装。" >&2
            exit 1
        fi
        sleep 1
        waited=$((waited + 1))
    done
fi

if [ -e "$LIVE_APP" ]; then
    echo "==> 先删除旧版 ${LIVE_APP}（不保留回滚）"
    rm -rf "$LIVE_APP"
fi

exec ../rune/scripts/mac-app \
    --name SnapDesk \
    --id com.xduncle.snapdesk \
    --exe snapdesk \
    --bin "$BIN" \
    --icon assets/icon.icns
