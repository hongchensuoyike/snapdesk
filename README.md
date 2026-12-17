# SnapDesk

参照 Microsoft PowerToys 的 FancyZones 做的 macOS 自定义分屏工具，用 Rust + Rune 编写。FancyZones 是 Windows 上需单独安装的 PowerToys 组件，并非 Windows 原生功能；本工具的交互（拖动时显示区域、自定义布局编辑、跨区域吸附等）与它基本一致。

![SnapDesk 界面](assets/screenshot.png)

## 功能

- 拖动窗口时按住 `⌃⌥`，出现分屏区域，拖入后松开即可吸附
- 也可以先点按一下 `⌃⌥` 松开：区域会以低透明度显示且鼠标完全可穿透，随后直接拖动任意窗口到区域上，松开鼠标即可吸附（约 3 秒不操作会自动收起）
- 内置 6 套策略；新建策略可在全屏蒙版上单击分割、按住 Shift 切换横竖线、框选合并
- 菜单栏图标切换策略、开关分屏、开机自启（macOS 13+）

首次使用需在「系统设置 → 隐私与安全性 → 辅助功能」中授权。

## 语言

支持 20 种界面语言：简体中文、繁體中文、English、日本語、한국어、Español、Français、Deutsch、Português (Brasil)、Italiano、Nederlands、Polski、Русский、Українська、العربية、हिन्दी、ไทย、Tiếng Việt、Bahasa Indonesia、Türkçe。

## 许可

[MIT](LICENSE)
