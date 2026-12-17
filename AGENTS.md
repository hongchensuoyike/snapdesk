# SnapDesk · agent rules

macOS 上仿 PowerToys FancyZones 的自定义分屏工具：Rune 原生界面（主窗口 + 每屏一个透明叠加层），Rust + 少量 macOS 原生 FFI。中文注释、中文提交信息。

## 命令

```sh
cargo check --all-targets
cargo test                                   # 纯逻辑 + 存储 + 叠加层无窗口渲染测试
cargo run --bin snapdesk                    # 打开真实窗口（需要本机有图形桌面）
./scripts/run-macos.command [--release]      # 同上，带参数直通（--snap/--scene 等）
./scripts/install.command                    # 构建 release 并用 ../rune/scripts/mac-app 装到 ~/Applications/SnapDesk.app
cargo run --bin snapdesk -- --snap snapshots/main-default.png --scene default --settle --scale 2
cargo run --bin overlay-preview -- --snap snapshots/overlay-quad.png --scene quad --settle --scale 2
cargo run --bin editor-preview -- --snap snapshots/editor-layout.png --scene layout --settle --scale 2
```

改完 UI 至少重新渲染 `default` / `focus` / `denied`（必要时 `custom`）、吸附叠加层的 `quad` / `select` / `warning` 和桌面编辑器的 `layout` / `draw` / `merge` 快照检查，再对照 `snapshots/` 里的旧图。快照是无窗口运行，不需要授予辅助功能权限。

**测试或运行时如果已有 `snapdesk` 占着旧二进制，先结束旧进程，不要改名、不要另开 target 目录。** 无窗口测试程序（`--snap`）和真实窗口只要不同时跑通常不冲突。

## 硬规则

- **`../rune` 只读，不改上游**：不提交、不开分支、不 patch、不 vendor。缺 API 或怀疑框架 bug，先 `git -C ../rune pull --ff-only` 复测，再在 App 侧用公开 API 解决；要不要提 issue 先问用户。
- **`unsafe` 只能出现在 `src/native/macos.rs`**（以及它的 stub 之外的平台桥接），必须逐条写 SAFETY 注释并保留 `#![allow(unsafe_code)]` 只在该文件。UI、模型、引擎、存储禁止 unsafe。
- **无窗口快照必须可复现**：`headless` 时 `State::new` 不读用户配置、`Engine` 不创建叠加层、原生提示框不弹。不要在 view 里读环境、时间、随机数或真实鼠标。
- **不把用户配置写进快照/测试**：测试用 `SNAPDESK_CONFIG_DIR` 或 temp dir；真实配置路径只有 `~/Library/Application Support/SnapDesk/config.json`。
- **文件 I/O 不进帧循环**：保存配置只在事件处理（点击、拖拽 Up、输入变化、桌面编辑器确认）里做；`poll` 只读内存和权限状态，空转时返回 false 不重绘。不要为了省事在 view 或 Engine::poll_overlay 里读写文件。
- **配置只有一个所有者 `store::ConfigStore`**：State / Engine / 系统栏 / 桌面编辑器共享同一个 `Arc<ConfigStore>`，修改统一走 `ConfigStore::update`（持久化模式下**先原子写盘成功再提交内存**，失败时内存、seq 都不变）；不要在各处再保存配置副本或用 `set_config` 互相同步。`ConfigStore::seq()` 每变化一次递增，主窗口 `main_poll` 靠它同步视图；`subscribe` 用于系统栏菜单刷新。无窗口/测试/预览用 `ConfigStore::in_memory`，真实运行用 `ConfigStore::at_path(loaded, config_path())`。
- **一个区域至少 MIN_ZONE，一套策略至少一个区域**；区域不能移出 [0,1] 工作区；`Layout` 的坐标是工作区归一化值，不允许把屏幕物理像素写进模型。
- **坐标约定不能混**：
  - `DisplayInfo::frame` = CGDisplayBounds 的点坐标（全局左上原点）；
  - `DisplayInfo::work` = 叠加层本地坐标的工作区（点，已除 scale）；
  - 叠加层视图用本地点；引擎的 `zone_target` 把两者合成为全局左上原点目标 frame；
  - NSEvent.mouseLocation 是左下原点，`native::pointer_top_left` 已经按主屏高度翻好，其它地方不要自己再翻一次。
- **找窗口优先 CGWindowList，AX 只负责操作**：叠加层可见时 AX 命中测试会先撞到我们自己的 NSPanel，所以 `snap_under_pointer` 用 CGWindowList（过滤 layer 0、排除本进程 PID、alpha/尺寸过滤）找 PID 和 bounds，再用该 PID 的 AXWindows 匹配最接近的窗口。不改回 AX 命中测试作为主路径。
- **吸附设置顺序是 尺寸→位置→尺寸**，必要时再 位置→尺寸 重试；目标 frame 以 AX 读回为准。全屏窗口先设 `AXFullScreen=false` 再等 320 ms。不要用 AppleScript/System Events 代替 AX。
- **吸附叠加层不能抢焦点、不能接收点击**：吸附用的 `OverlaySpec` 必须保持 `input: OverlayInput::None`、`keys: KeyPolicy::None`、`placement: FullScreen`、`level: AboveStatus`、`exclude_from_capture: true`、`prewarm: true`，且 `show()` 前先 `update()` 写入正确快照，避免第一帧空白；`Engine::present` 在 `show()` 后还要通过 `OverlayHandle::window_number()` 调 `native::force_click_through` 强制 `ignoresMouseEvents=true` 兜底，确保低透明预览态也不挡下面窗口的鼠标。
- **桌面全屏编辑器是另一块独立的交互式 `OverlaySpec`**（`snapdesk-editor`，`input: OverlayInput::All`、`keys: KeyPolicy::OnDemand`、`placement: FullScreen`、`level: AboveStatus`、`exclude_from_capture: true`、`prewarm: true`，只有进入编辑模式才显示，show 前先 update 再 request_keys）。不要把吸附叠加层改成可交互。交互必须仿 PowerToys FancyZones：指针所在区域里默认显示跟随指针的竖分割线，**按住 Shift 变横线**（poll 每 16 ms 用 `native::pointer_top_left` + `native::shift_down` 更新），**单击就在指针位置切开**；切错了不用右键，**按住拖动框选多个区域，松开自动合并**成包围矩形。
- **会话是显式状态机**：吸附会话是 `Idle / Active(Mode::Drag | Armed)`；桌面编辑器是与之互斥的独立 `EditState`（`edit.rs`，Engine 持有 `Option<EditState>`），确认保存只在事件处理/确认回调里通过 `ConfigStore::update` 写配置并回传 `EditOutcome`（失败时不提交，只带错误），主窗口 poll 只按 `ConfigStore::seq()` 同步视图并显示结果提示。Drag 在左键松开时吸附（忽略快捷键松开），目标窗口在松开瞬间用 `snap_under_pointer` 现场找。没在拖窗口时按下快捷键先什么都不显示（`BeginOutcome::NotDragging`），松开快捷键后进入 Armed 待拖拽态：低透明、点击穿透显示区域约 3 秒；左键按下时记录指针下的窗口，只有轮询发现同一进程窗口 frame 真的移动了才转 Drag，松开即吸附；普通单击/选文本/拖滚动条不触发吸附，也没拖动时单击会重置超时。不要再加叠加层预览模式（预览按钮/菜单项已删除）。不要加散落的布尔量。
- **默认全局快捷键是纯修饰键 `ctrl+alt`（⌃⌥，不按字母键）**：`model::modifier_combo` 识别纯修饰键字符串，`main.rs` 用 `native::install_modifier_hold` 装 NSEvent 全局+本地 `FlagsChanged` 监听（只读、不拦截按键，无需辅助功能/输入监控权限），回调里调 `Engine::shortcut_pressed/shortcut_released`（Engine 从共享 `ConfigStore` 读最新配置快照）。**不要恢复“先按快捷键再选区域”的 Select 模式**；没拖窗口时按下快捷键不显示界面，松开后才进入 Armed 低透明预览，保证拖窗口时修饰键已经松开、不会变成 Control-click。`config.json` 的 `hotkey` 如果带普通按键（如 `ctrl+alt+space`，`modifier_combo` 返回 None），仍走 Rune `global_shortcut_hold`（Carbon）。主窗口关闭后要能继续工作，所以 App 用 `keep_running`；headless 时不装监听、不注册真实行为。
- **系统栏与后台线程**：`menubar::TrayController` 拥有托盘图标和开机自启状态，订阅 `ConfigStore` 刷新菜单；配置变更回调和 `MenuOpened` 都发生在主线程。后台线程（启动同步、切换登录项）只写 `AtomicU8` 登录项状态，**不要**在后台线程调用 `Tray::set_menu` 等 AppKit 接口；菜单在下次主线程刷新或展开前更新。
- **文件尽量小**：单文件目标 ≤ 500 行（测试模块除外），按职责拆模块；改完跑 `cargo test` 和 `cargo check --all-targets`，不留警告。
- **每次改完代码后，提交到本地仓库**：完成一次改动后把本次相关文件 `git add` 并 `git commit`（中文提交信息），不要把改动留在工作区。
- **回答用户要说清楚哪些验证过**：无窗口快照和 `cargo test` 能验证 UI/几何/存储；`native_probe` 和合成鼠标/键盘事件可以验证 AX 吸附、全局快捷键、Select/Drag 两种吸附模式；真正的“人拖动窗口 + 辅助功能授权”仍需用户在桌面确认，不能假装测过。
- **单实例只在非 headless 运行时启用**（`rune::single_instance("com.xduncle.snapdesk")`）；无窗口快照不要参与，否则正式版开着时无法生成快照。
- **显示器列表是启动快照**：热插拔不重建叠加层，README 已写明需要重启。

## 模块

- `src/model.rs` — Zone / Layout / Config / presets / hit_zone / display_name / 快捷键解析 + tests（桌面编辑器的分割/合并逻辑在 `edit.rs`）。
- `src/store.rs` — 配置路径、load/save（原子写）+ 共享配置所有者 `ConfigStore`（先落盘后提交、seq、变更订阅）+ tests。
- `src/edit.rs` — 桌面编辑器的草稿 `EditState`：跟随指针的分割线预览、单击分割、框选合并纯逻辑 + tests。
- `src/edit_overlay.rs` — 桌面编辑器的交互式叠加层视图（半透明蒙版、分割线、框选高亮、工具条）+ 无窗口渲染/交互 tests。
- `src/engine.rs` — Engine/DisplayInfo/Session 状态机、overlay poll、snap 编排、zone_target/hover_at/display_at + tests；使用共享 `ConfigStore`，不直接碰托盘/登录项。
- `src/engine_edit.rs` — 引擎的桌面编辑会话（`EditorHub`：叠加层句柄 / 草稿 / EditOutcome）：显示/隐藏交互式叠加层、16ms 指针/Shift 轮询、确认保存（写 `ConfigStore`）与结果回传 + tests。
- `src/overlay_view.rs` — OverlayView 快照 + Rune 吸附叠加层视图 + 无窗口渲染 tests。
- `src/state.rs` — 主窗口 State、策略管理与全屏编辑入口（select/rename/duplicate/new_blank_layout/delete/edit_on_desktop/new_layout_on_desktop/toggle/request_permission）、on_hotkey、main_poll。主窗口不再提供画布编辑也不重复画区域预览：`ui/header.rs` 与 `ui/workbench.rs` 只显示当前策略标题/摘要和全屏编辑入口，区域调整只在桌面全屏蒙版编辑器里做。系统栏 / 桌面编辑器等外部修改通过 `ConfigStore::seq()` 在 main_poll 里同步回 State。
- `src/menubar.rs` — 顶部系统栏（NSStatusBar）模板图标与菜单、策略菜单项、`LoginState` 与开机自启（SMAppService）启动同步与开关、`TrayController`（订阅 `ConfigStore`）+ tests；headless 不安装。
- `src/i18n/` — 20 种界面语言文案表与 `Lang`/`tr`/`tf` 辅助 + 文案完整性 tests。
- `src/ui/` — 主窗口视图：theme / widgets / sidebar / header / workbench / main_view；纯函数 `&State -> El`。右侧只放当前策略标题/摘要、全屏编辑入口与两步吸附说明，不再重复画区域预览。
- `src/native/macos.rs` — macOS FFI：AXUIElement、CGWindowList、NSEvent（鼠标位置/左键/Shift/修饰键快捷键）、权限检查/提示/打开设置页。
- `src/native/rules.rs` — 平台桥接里的纯规则（无 unsafe、跨平台单测）：frame 误差与重试阈值、AX 窗口匹配打分、CGWindowList 过滤、修饰键状态转换、AX 错误文案；公共数据类型 SnapOk / TargetWindow / SnapResult 在 `native/mod.rs`，macOS 与 stub 共用。
- `src/main.rs` — 入口：无窗口判断用 Rune 公开的 `rune::is_headless()`（不要在 App 里自己维护 CLI 参数表）；加载一次配置并创建共享 `ConfigStore` 与 `Engine`；每块屏幕创建吸附 `OverlaySpec` 和交互式编辑 `OverlaySpec` 并把 handle 注册进 Engine；主 App 用 `keep_running` + 全局快捷键监听 + 系统栏。
- `src/bin/overlay_preview.rs` — 吸附叠加层设计预览（假桌面 + scenes），不参与真实吸附。
- `src/bin/editor_preview.rs` — 桌面编辑器设计预览（假桌面 + 分割线/框选场景）。
- `src/bin/native_probe.rs` — 原生诊断/验证：按进程名列窗口，`--snap` 把第一个窗口吸附到固定测试矩形并读回 bounds。
