#!/bin/bash
# 从 assets/app-icon.svg 生成 assets/icon.icns（用系统自带的 qlmanage / sips / iconutil）。
set -euo pipefail
cd "$(dirname "$0")/.."
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
qlmanage -t -s 1024 -o "$TMP" assets/app-icon.svg >/dev/null 2>&1
SRC="$TMP/app-icon.svg.png"
[ -f "$SRC" ] || { echo "qlmanage 没有生成图标 PNG" >&2; exit 1; }
ICONSET="$TMP/AppIcon.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size "$SRC" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  dbl=$((size * 2))
  sips -z $dbl $dbl "$SRC" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o assets/icon.icns
echo "已生成 assets/icon.icns"
