# SnapDesk

macOS 上的 Windows 风格自定义分屏工具，用 Rust + Rune 编写。

## 功能

- 拖动窗口时按住 `⌃⌥`，出现分屏区域，拖入后松开即可吸附
- 不拖窗口时：鼠标悬停在窗口上按 `⌃⌥`，移到目标区域松开即可吸附
- 内置 6 套策略；新建策略可在全屏蒙版上单击分割、按住 Shift 切换横竖线、框选合并
- 菜单栏图标切换策略、开关分屏、开机自启（macOS 13+）

## 安装

```sh
./scripts/install.command
```

安装到 `~/Applications/SnapDesk.app`，首次使用需在「系统设置 → 隐私与安全性 → 辅助功能」中授权。

## 开发

```sh
cargo test
cargo check --all-targets
```

## 许可

[MIT](LICENSE)
