# SnapDesk · macOS 自定义分屏策略

用 Rust + [Rune](../rune) 写的 macOS 桌面分屏工具，交互仿 Windows 的 Snap 分屏：

- **拖动窗口时按住全局快捷键**（默认是同时按住 `⌃⌥`，Control + Option，**不用再按 S 或其他字母键**）：每块屏幕立即出现当前分屏策略的叠加层，显示所有吸附区域；
- **把窗口拖进高亮区域后松开鼠标**：窗口自动吸附到该区域（由系统「辅助功能」API 移动/缩放其他 App 的窗口）；
- **没在拖窗口时按住快捷键**：先把鼠标放在要吸附的窗口上，按住 `⌃⌥` 后叠加层保持显示；把鼠标移到**另一个**区域上再松开，刚才指针下的那个窗口就吸附过去（松开时指针还在按下时的同一个区域会当作误触取消，避免顺手按到 `⌃⌥` 时窗口被改动）；
- **自定义分屏策略**：内置 6 套（左右对半、左大右小、三列并排、四宫格、主工作区、上下对半），可新建/复制/删除策略；**新建或编辑策略时直接进入全屏透明蒙版**：默认显示跟随指针的竖分割线，按住 Shift 变横线，单击就在指针处切开；切错了按住拖动框选多个区域，松开自动合并。所有修改自动保存，叠加层永远显示当前选中的那一套。
- **顶部系统栏图标与菜单**：菜单栏常驻 SnapDesk 图标，单击（或右键）弹出原生菜单，直接勾选当前要用的分屏策略，还能开关分屏、编辑当前策略、打开主窗口和退出；主窗口里的修改会实时同步到菜单。
- **开机自启**：安装成 `SnapDesk.app` 后默认随登录启动（使用 macOS 13+ 的 `SMAppService`，可在系统栏菜单里随时开关）。

## 使用

1. **安装并打开**

   ```sh
   ./scripts/run-macos.command            # 直接 cargo run（开发用）
   ./scripts/install.command              # 快速构建（fast profile，增量 + ThinLTO），删除旧版后重装到 ~/Applications/SnapDesk.app
   ./scripts/install.command --release    # 完整 fat LTO 的 release 构建（体积最小，但慢）
   ```

   首次构建要编译整棵 Rune（几分钟）；之后增量很快。`install.command` 装出的 `SnapDesk.app` 路径和 bundle id 固定，辅助功能授权可以一直沿用。

2. **授权「辅助功能」**

   macOS 不允许普通 App 移动别的 App 的窗口，必须由用户在 **系统设置 → 隐私与安全性 → 辅助功能** 里打开 SnapDesk 的开关（App 左上角状态卡片的「去授权」会弹出系统提示并打开设置页；授权后回到 SnapDesk 点「重新检查」，一般 1 秒内会自动变成绿色已授权）。

   - 用 `SnapDesk.app` 运行时，列表里勾选 **SnapDesk**；
   - 用 `cargo run` / `run-macos.command` 运行时，权限属于启动它的终端（或 `snapdesk` 二进制），重新编译后系统可能要求重新勾选。日常使用建议 `install.command`。

3. **分屏**

   - 按住任意窗口的标题栏开始拖动 → 同时按住 `⌃⌥`（Control 和 Option，按住不放）→ 屏幕上出现当前策略的区域卡片 → 继续拖着窗口，指针进入哪个区域哪个区域就高亮 → **松开鼠标**，窗口吸附到该区域；拖到空白处或菜单栏/Dock 上松开会取消。
   - 或者不拖窗口：先把鼠标放在要吸附的窗口上 → 同时按住 `⌃⌥`（叠加层出现，同时记下指针下的窗口）→ 把鼠标移到另一个区域 → **松开 `⌃⌥`**，刚才那个窗口吸附过去。
   - 叠加层默认出现在指针所在的那块屏幕；多屏时每块屏幕都会显示区域，但提示条和高亮只跟随指针。

4. **在桌面上直接分割策略**（全屏透明蒙版编辑器）

   - 先在桌面上把要分屏的 App 窗口大概摆好位置，回到 SnapDesk 点右上角「**全屏编辑**」；或者在左侧点「**新建策略**」：会新建一套从整块工作区开始的「自定义策略 N」并直接进入桌面编辑。策略名称可直接在右上角输入框改。
   - 此时整个桌面会盖上一层半透明蒙版（下面的 App 窗口仍清楚可见），鼠标移到哪个区域，区域内就会显示一条跟随指针的**分割线**：默认是**竖线**，**按住 Shift 变成横线**。
   - **单击**就在指针位置把当前区域切开；继续移动、单击可以切出任意网格。
   - 切错了不用右键（触控板没有右键合并的顺手姿势）：在蒙版上**按住鼠标拖动框选**多个区域，框到的区域会高亮，**松开后自动合并成一个矩形区域**。
   - 底部工具条「完成并保存」（或 Enter）把结果写回配置；「取消」（或 Esc）放弃本次编辑。编辑期间不响应分屏快捷键；保存后主窗口预览和吸附立即使用新区域。
   - 主窗口只负责策略管理和只读预览：左侧点击切换策略，「新建策略」进入全屏蒙版分割，「删除当前」管理策略（在「全屏编辑」左侧），名称可在右上角输入框改；中间的「策略预览」只是只读展示，不能在界面里拖拽或缩放区域。
   - 右上角「启用分屏」开关可以临时暂停全局快捷键。
   - 屏幕顶部菜单栏里的 SnapDesk 图标（22pt 模板图标）单击弹出菜单：上半部分列出所有策略（当前策略带勾），点一下就切换并立即生效；下面还有「启用分屏」「编辑当前策略…」「打开 SnapDesk 窗口」「开机自启」「退出 SnapDesk」。
   - 所有修改立即原子写入 `~/Library/Application Support/SnapDesk/config.json`。设置环境变量 `SNAPDESK_CONFIG_DIR` 可换目录；删掉该文件重启即可回到内置预设。快捷键可在 JSON 里改 `hotkey`（默认 `ctrl+alt` 是纯修饰键组合，不用按字母键；也可以写带普通按键的组合如 `ctrl+alt+space`，那种会走 Rune 的 Carbon 快捷键），重启生效。

## 当前限制 / 说明

- 只支持 macOS（macOS 13+）。Windows/Linux 只有空实现方便编译检查。
- 必须授予「辅助功能」权限；不授权也能显示叠加层，但无法移动窗口，叠加层顶部会显示黄色权限提示。
- 吸附叠加层是一块非激活、点击穿透、置顶且不进入录屏/截图的 `NSPanel`（Rune `OverlaySpec`），所以系统截图或录屏里看不到它。桌面全屏编辑器是另一块独立的交互式 Overlay（只在编辑时出现，同样置顶且不进入录屏/截图）：编辑期间它会接收当前屏幕的鼠标和键盘，不能同时操作下面的 App，完成或取消后恢复；多屏时只编辑指针所在的那块屏幕。
- 桌面编辑器里分割线离区域边缘太近（不足 `MIN_ZONE` = 5%）时不会显示，也无法切出小于 5% 宽/高的区域。
- 某些 App 的窗口有最小尺寸/宽高比限制（或拒绝被移动）：吸附后会读取真实 frame，若和目标差超过 3 pt，状态行会显示实际尺寸；完全失败会显示原因。
- 全屏（独立 Space）里的窗口会先退出全屏再吸附；动画期间可能一次设不到位，重试两轮后仍以实际 frame 为准。
- 还没做快捷键录制界面；应用以菜单栏 accessory 模式运行，底部 Dock 不显示图标，关闭主窗口后顶部状态栏图标继续工作（`keep_running`），点系统栏菜单里的「打开 SnapDesk 窗口」重新打开，从菜单「退出 SnapDesk」退出。
- 因为是 accessory 应用，没有 Dock 图标和系统默认的 App 菜单；主窗口打开时仍可正常输入和编辑。
- 开机自启依赖 `SMAppService`（macOS 13+）且必须是以 `.app` 包运行（`./scripts/install.command` 安装到 `~/Applications/SnapDesk.app`）；直接 `cargo run` 的非打包二进制在系统栏菜单里会显示「安装 .app 后可用」。如果在「系统设置 → 通用 → 登录项」里关闭了 SnapDesk，系统栏菜单会提示需要批准，重新打开即可。
- 显示器热插拔后叠加层不会自动增删，换显示器后重启一下 SnapDesk 即可；同一时间只跑一个实例（非打包运行用 `single_instance` 保证）。
- 区域允许重叠（命中时选面积最小的区域），但预设都互不重叠。
- 默认快捷键是纯修饰键 ⌃⌥：用 NSEvent 的全局 + 本地 FlagsChanged 监听（只读修饰键状态、不拦截按键，不需要输入监控权限），按住期间多按或少按一个修饰键（如再加 Shift）都算松开。在 `config.json` 里把 `hotkey` 改成带普通按键的组合（例如 `"ctrl+alt+space"`）会改用 Rune 的 Carbon 全局快捷键（独占注册，冲突时会在 stderr 打印错误）；纯修饰键写法支持 `ctrl`/`alt`/`shift`/`cmd` 的任意非空组合。
- 按住 ⌃⌥ 期间如果顺手按了别的组合键，叠加层会短暂出现；没把鼠标移到另一个区域就松开不会改动任何窗口。

## 代码结构

```
src/
  model.rs          区域/布局/配置数据、6 套预设、拆分、磁吸移动/缩放、命中测试（纯逻辑 + 测试）
  store.rs          ~/Library/Application Support/SnapDesk/config.json 读写（原子写 + 测试）
  edit.rs           桌面全屏编辑器纯逻辑：分割线预览、单击分割、框选合并（+ 测试）
  edit_overlay.rs   桌面编辑器 Rune 交互式叠加层（蒙版、分割线、框选、工具条；+ 无窗口交互/渲染测试）
  engine.rs         吸附会话状态机 Idle → Active(Drag|Select) → Idle；吸附叠加层快照与编排
  engine_edit.rs    引擎的桌面编辑会话：打开/关闭、16ms 指针与 Shift 轮询、确认保存与结果回传
  overlay_view.rs   吸附叠加层 Rune 视图（区域卡片、高亮、提示条、权限警告；+ 无窗口渲染测试）
  state.rs          主窗口 State、策略管理与全屏编辑入口、快捷键回调、主窗口 poll
  menubar.rs        顶部系统栏图标/菜单（策略勾选、开关、编辑、退出）、开机自启（SMAppService）同步（+ 测试）
  main.rs           App 装配：主窗口 + 每屏吸附 Overlay + 每屏交互式编辑 Overlay + 系统栏图标 + 单实例
  native/macos.rs   唯一放 unsafe 的地方：AXUIElement 移动/缩放窗口、CGWindowList 找指针下窗口、NSEvent 读鼠标/Shift
  native/stub.rs    非 macOS 空实现
  ui/               Rune 主界面（theme / widgets / sidebar / header / editor / main_view）
  ui/tests.rs       主界面无窗口交互测试（策略切换/新建/复制/删除、开关、只读预览不可编辑。）
  bin/overlay_preview.rs   吸附叠加层设计预览工具（假桌面 + --snap 快照）
  bin/editor_preview.rs    桌面编辑器设计预览工具（假桌面 + 分割线/框选场景）
  bin/native_probe.rs      原生诊断工具（列窗口、验证 AX 吸附；不会动别的 App 的窗口）
scripts/            run-macos.command / install.command / make-icon.command
assets/             app-icon.svg / icon.icns
snapshots/          无窗口快照（UI 验收用）
```

### 一次吸附的流程

1. `global_shortcut_hold` 收到 Pressed → `Engine::begin` 读全局鼠标位置与左键状态，生成会话快照并 `show()` 所有叠加层。
   - 鼠标左键已经按着 → **Drag** 模式（正在拖窗口）；
   - 左键没按 → **Select** 模式，这时用 `native::target_at` 记下**按下快捷键瞬间**指针下的窗口（随后指针要移到区域上，窗口已不在指针下）。
2. 叠加层 `poll` 每 16 ms 通过 `NSEvent` 读指针位置 / 左键状态：更新指针所在屏幕与高亮区域；只有快照变化才重绘。
3. 拖动模式下左键松开（或选择模式下快捷键松开）→ 会话回到 Idle、隐藏叠加层 → 执行吸附：
   - Drag：目标是松开瞬间指针下的窗口（被拖动的窗口就在指针下），用 `native::snap_under_pointer`；
   - Select：目标是开始时记下的窗口，用 `native::snap_target`；
   - 两者都走同一段原生逻辑：
     - `CGWindowListCopyWindowInfo` 按屏幕坐标找指针下最上层、layer 0、非本进程的窗口（只读 PID/owner/bounds，不需要录屏权限）；
     - 用该 PID 建 `AXUIElement`，在 `AXWindows` 里找 bounds 最接近的窗口（取不到就退回 `AXFocusedWindow`）；
     - 按 尺寸→位置→尺寸 设置 `AXSize`/`AXPosition`，读回实际 frame，必要时重试一轮；全屏窗口先清 `AXFullScreen`。
4. 结果写入 `Engine::result`，主窗口 700 ms 轮询一次同步到状态行。

## 开发与自检

```sh
cargo check --all-targets
cargo test                                       # 47 个测试：模型/存储/几何/编辑器逻辑/叠加层渲染交互 + 主界面只读预览与策略管理
cargo run --bin snapdesk -- --list-scenes
cargo run --bin snapdesk -- --snap snapshots/main-default.png --scene default --settle --scale 2
for scene in focus custom denied disabled snapped failed; do
  cargo run --bin snapdesk -- --snap "snapshots/main-$scene.png" --scene "$scene" --settle --scale 2
done
cargo run --bin snapdesk -- --snap snapshots/main-small.png --scene default --settle --scale 2 --size 1100x760
cargo run --bin overlay-preview -- --list-scenes
for scene in halves quad work select warning; do
  cargo run --bin overlay-preview -- --snap "snapshots/overlay-$scene.png" --scene "$scene" --settle --scale 2
done
cargo run --bin editor-preview -- --list-scenes
for scene in layout draw merge horizontal; do
  cargo run --bin editor-preview -- --snap "snapshots/editor-$scene.png" --scene "$scene" --settle --scale 2
done
./scripts/make-icon.command                      # 从 SVG 重新生成 icns
```

无窗口运行（带 `--snap`/`--tree` 等参数）不创建真实叠加层、不读写用户配置，使用内置预设，保证快照可复现。

### 原生部分怎么验证

原生功能需要本机已给终端 / 二进制授予「辅助功能」权限。`native_probe` 只列出窗口或吸附指定进程名的窗口，不会碰其它 App：

```sh
cargo build --bin overlay-preview --bin native_probe
./target/debug/overlay-preview &                     # 开一个 960×600 测试窗口
./target/debug/native_probe overlay-preview          # 打印权限、鼠标位置、该进程窗口
./target/debug/native_probe overlay-preview --snap   # 把窗口吸附到 [40,80,720,520] 并读回真实 bounds
```

本机已经用合成鼠标/键盘事件走通过完整链路：

- **Select 模式**：主窗口关掉（`keep_running` 仍在跑）→ 测试窗口在 `[40,80,720,520]`，指针在窗口内（左半区）→ 合成按住 `⌃⌥` → 出现 layer 26、全屏 1710×1107 的叠加层窗口 → 指针移到右半区 → 松开 `⌃⌥` → 测试窗口变成 `[855,34,855,991]`（正好是工作区右半边），叠加层消失。
- **Select 防误触**：同样在窗口内按住 `⌃⌥` 后原地松开（指针仍在按下时的区域）→ 测试窗口保持 `[40,80,720,520]` 不变，叠加层消失。
- **Drag 模式**：把测试窗口吸附到 `[40,80,720,520]` 后合成按住标题栏拖到 `[789,461,720,520]` → 按住鼠标期间合成按住 `⌃⌥` → 出现叠加层（主窗口仍在）→ 指针在右半区松开鼠标 → 测试窗口变成 `[855,34,855,991]`（工作区右半边），叠加层消失。
- **桌面编辑器**：用无窗口 Rune 交互测试验证了蒙版上的单击分割、框选松开自动合并、工具条按钮和渲染（`cargo test edit_overlay edit`）；分割线跟随真实指针与 Shift 切换、真实桌面上的多点操作还需要在图形桌面里实际点一遍确认。

## 规则

- `../rune` 是上游框架，**只读**，不在里面改代码或留脏文件。
- 所有 `unsafe` 只允许出现在 `src/native/macos.rs`（系统 API 桥接），并写清 SAFETY 注释；业务逻辑和 UI 保持安全 Rust。
- 见 `AGENTS.md`。
