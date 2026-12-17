# SnapDesk · agent rules

macOS 上仿 Windows 的自定义分屏工具：Rune 原生界面（主窗口 + 每屏一个透明叠加层），Rust + 少量 macOS 原生 FFI。中文注释、中文提交信息。

## 命令

```sh
cargo check --all-targets
cargo test                                   # 纯逻辑 + 存储 + 叠加层无窗口渲染测试
cargo run --bin snapdesk                    # 打开真实窗口（需要本机有图形桌面）
./scripts/run-macos.command [--release]      # 同上，带参数直通（--snap/--scene 等）
./scripts/install.command                    # 构建 release 并用 ../rune/scripts/mac-app 装到 ~/Applications/SnapDesk.app
cargo run --bin snapdesk -- --snap snapshots/main-default.png --scene default --settle --scale 2
cargo run --bin overlay-preview -- --snap snapshots/overlay-quad.png --scene quad --settle --scale 2
```

改完 UI 至少重新渲染 `default` / `focus` / `denied`（必要时 `custom`）和叠加层的 `quad` / `select` / `warning` 快照检查，再对照 `snapshots/` 里的旧图。快照是无窗口运行，不需要授予辅助功能权限。

**测试或运行时如果已有 `snapdesk` 占着旧二进制，先结束旧进程，不要改名、不要另开 target 目录。** 无窗口测试程序（`--snap`）和真实窗口只要不同时跑通常不冲突。

## 硬规则

- **`../rune` 只读，不改上游**：不提交、不开分支、不 patch、不 vendor。缺 API 或怀疑框架 bug，先 `git -C ../rune pull --ff-only` 复测，再在 App 侧用公开 API 解决；要不要提 issue 先问用户。
- **`unsafe` 只能出现在 `src/native/macos.rs`**（以及它的 stub 之外的平台桥接），必须逐条写 SAFETY 注释并保留 `#![allow(unsafe_code)]` 只在该文件。UI、模型、引擎、存储禁止 unsafe。
- **无窗口快照必须可复现**：`headless` 时 `State::new` 不读用户配置、`Engine` 不创建叠加层、原生提示框不弹。不要在 view 里读环境、时间、随机数或真实鼠标。
- **不把用户配置写进快照/测试**：测试用 `SNAPDESK_CONFIG_DIR` 或 temp dir；真实配置路径只有 `~/Library/Application Support/SnapDesk/config.json`。
- **文件 I/O 不进帧循环**：保存配置只在事件处理（点击、拖拽 Up、输入变化）里做；`poll` 只读内存和权限状态，空转时返回 false 不重绘。不要为了省事在 view 或 Engine::poll_overlay 里读写文件。
- **一个区域至少 MIN_ZONE，一套策略至少一个区域**；区域不能移出 [0,1] 工作区；`Layout` 的坐标是工作区归一化值，不允许把屏幕物理像素写进模型。
- **坐标约定不能混**：
  - `DisplayInfo::frame` = CGDisplayBounds 的点坐标（全局左上原点）；
  - `DisplayInfo::work` = 叠加层本地坐标的工作区（点，已除 scale）；
  - 叠加层视图用本地点；引擎的 `zone_target` 把两者合成为全局左上原点目标 frame；
  - NSEvent.mouseLocation 是左下原点，`native::pointer_top_left` 已经按主屏高度翻好，其它地方不要自己再翻一次。
- **找窗口优先 CGWindowList，AX 只负责操作**：叠加层可见时 AX 命中测试会先撞到我们自己的 NSPanel，所以 `snap_under_pointer` 用 CGWindowList（过滤 layer 0、排除本进程 PID、alpha/尺寸过滤）找 PID 和 bounds，再用该 PID 的 AXWindows 匹配最接近的窗口。不改回 AX 命中测试作为主路径。
- **吸附设置顺序是 尺寸→位置→尺寸**，必要时再 位置→尺寸 重试；目标 frame 以 AX 读回为准。全屏窗口先设 `AXFullScreen=false` 再等 320 ms。不要用 AppleScript/System Events 代替 AX。
- **叠加层不能抢焦点、不能接收点击**：`OverlaySpec` 必须保持 `input: OverlayInput::None`、`keys: KeyPolicy::None`、`placement: FullScreen`、`level: AboveStatus`、`exclude_from_capture: true`、`prewarm: true`，且 `show()` 前先 `update()` 写入正确快照，避免第一帧空白。
- **会话是显式状态机**：`Idle / Active(Mode::Drag | Select | Preview)`。Drag 在左键松开时吸附（忽略快捷键松开），目标窗口在松开瞬间用 `snap_under_pointer` 现场找；Select 在快捷键松开时吸附（若此时左键按下则转 Drag），目标窗口必须在 `Engine::begin` 里用 `native::target_at` 记下来（指针随后要移去选区域，松开时指针下的已不是目标窗口），用 `snap_target` 吸附；Preview 按时间轮播并在 `PREVIEW_DURATION` 后自动收尾。不要加散落的布尔量。
- **默认全局快捷键是纯修饰键 `ctrl+alt`（⌃⌥，不按字母键）**：`model::modifier_combo` 识别纯修饰键字符串，`main.rs` 用 `native::install_modifier_hold` 装 NSEvent 全局+本地 `FlagsChanged` 监听（只读、不拦截按键，无需辅助功能/输入监控权限），回调里调 `Engine::shortcut_pressed/shortcut_released`（Engine 持有 `set_config` 同步的配置快照）。**必须保留 Select 模式的防误触规则**：松开时指针还在按下时的同一区域（`hovered == initial_hovered`）就取消、不吸附，因为 ⌃⌥ 很容易被顺手按到。`config.json` 的 `hotkey` 如果带普通按键（如 `ctrl+alt+space`，`modifier_combo` 返回 None），仍走 Rune `global_shortcut_hold`（Carbon）。主窗口关闭后要能继续工作，所以 App 用 `keep_running`；headless 时不装监听、不注册真实行为。
- **文件尽量小**：单文件目标 ≤ 500 行（测试模块除外），按职责拆模块；改完跑 `cargo test` 和 `cargo check --all-targets`，不留警告。
- **回答用户要说清楚哪些验证过**：无窗口快照和 `cargo test` 能验证 UI/几何/存储；`native_probe` 和合成鼠标/键盘事件可以验证 AX 吸附、全局快捷键、Select/Drag 两种吸附模式；真正的“人拖动窗口 + 辅助功能授权”仍需用户在桌面确认，不能假装测过。
- **单实例只在非 headless 运行时启用**（`rune::single_instance("com.xduncle.snapdesk")`）；无窗口快照不要参与，否则正式版开着时无法生成快照。
- **显示器列表是启动快照**：热插拔不重建叠加层，README 已写明需要重启。

## 模块

- `src/model.rs` — Zone / Layout / Config / presets / split / move+resize snapping / hit_zone / hotkey_label + tests。
- `src/store.rs` — 配置路径、load/save（原子写）+ tests。
- `src/engine.rs` — Engine/DisplayInfo/Session 状态机、overlay poll、snap 编排、zone_target/hover_at/display_at + tests。不直接碰 Rune 视图。
- `src/overlay_view.rs` — OverlayView 快照 + Rune 叠加层视图 + 无窗口渲染 tests。
- `src/state.rs` — 主窗口 State、界面动作（select/rename/duplicate/delete/split/add/remove/move_drag/resize_drag/toggle/preview/request_permission）、on_hotkey、main_poll。
- `src/ui/` — 主窗口视图：theme / widgets / sidebar / header / editor / main_view；纯函数 `&State -> El`。
- `src/native/macos.rs` — macOS FFI：AXUIElement、CGWindowList、NSEvent、权限检查/提示/打开设置页。
- `src/main.rs` — `run_windows_with_args` 工厂：每块屏幕创建 `OverlaySpec` 并把 handle 注册进 Engine；主 App 用 `keep_running` + `global_shortcut_hold`。
- `src/bin/overlay_preview.rs` — 叠加层设计预览（假桌面 + scenes），不参与真实吸附。
- `src/bin/native_probe.rs` — 原生诊断/验证：按进程名列窗口，`--snap` 把第一个窗口吸附到固定测试矩形并读回 bounds。
