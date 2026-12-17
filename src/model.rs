//! 分屏策略的数据模型：布局、区域、内置预设与所有纯几何编辑操作（不碰 UI 和平台）。

use serde::{Deserialize, Serialize};

use crate::i18n::{Key, Lang, tf, tr};

/// 一个区域允许的最小宽/高（占工作区比例）。
pub const MIN_ZONE: f32 = 0.05;
/// 拖动或缩放区域时的磁吸阈值（占工作区比例），约 8 pt / 700 pt。
pub const SNAP_TOL: f32 = 0.012;
/// 拆分区域时允许的最小边长（一半不能小于它）。
const MIN_SPLIT: f32 = 0.04;

/// 默认快捷键：同时按住 Control 和 Option（纯修饰键，不用再按字母键）。
pub const DEFAULT_HOTKEY: &str = "ctrl+alt";

pub fn default_hotkey() -> String { DEFAULT_HOTKEY.to_string() }
fn default_version() -> u32 { 1 }
fn default_enabled() -> bool { true }
fn default_launch_at_login() -> bool { true }
fn default_language() -> String { "zh-Hans".into() }

/// 屏幕上的一个吸附区域，坐标为工作区（不含菜单栏和 Dock）内的归一化比例：左上角原点。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Zone {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        let w = w.clamp(MIN_ZONE, 1.0);
        let h = h.clamp(MIN_ZONE, 1.0);
        let x = x.clamp(0.0, 1.0 - w);
        let y = y.clamp(0.0, 1.0 - h);
        Self { x: round4(x), y: round4(y), w: round4(w), h: round4(h) }
    }

    pub fn right(self) -> f32 { self.x + self.w }
    pub fn bottom(self) -> f32 { self.y + self.h }
    pub fn area(self) -> f32 { self.w * self.h }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// 区域在物理工作区矩形里的像素/点坐标 [x, y, w, h]。
    pub fn pixel_rect(self, work: [f32; 4]) -> [f32; 4] {
        [work[0] + self.x * work[2], work[1] + self.y * work[3], self.w * work[2], self.h * work[3]]
    }

    /// 舍弃小误差，保证写进 JSON 的数字干净。
    pub fn sanitize(mut self) -> Self {
        self.w = round4(self.w.clamp(MIN_ZONE, 1.0));
        self.h = round4(self.h.clamp(MIN_ZONE, 1.0));
        self.x = round4(self.x.clamp(0.0, 1.0 - self.w));
        self.y = round4(self.y.clamp(0.0, 1.0 - self.h));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 左右拆分（竖线分隔）。
    Vertical,
    /// 上下拆分（横线分隔）。
    Horizontal,
}

/// 一套分屏策略：名字加若干区域。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub zones: Vec<Zone>,
}

impl Layout {
    pub fn new(id: &str, name: &str, zones: Vec<Zone>) -> Self {
        Self { id: id.into(), name: name.into(), zones }
    }

    /// 把 zones[idx] 一分为二；返回新产生的第二个区域下标（紧跟原区域之后）。
    pub fn split_zone(&mut self, idx: usize, axis: Axis) -> Option<usize> {
        let z = *self.zones.get(idx)?;
        let (a, b) = match axis {
            Axis::Vertical if z.w / 2.0 >= MIN_SPLIT => {
                let half = round4(z.w / 2.0);
                (Zone { w: half, ..z }, Zone { x: round4(z.x + half), w: round4(z.w - half), ..z })
            }
            Axis::Horizontal if z.h / 2.0 >= MIN_SPLIT => {
                let half = round4(z.h / 2.0);
                (Zone { h: half, ..z }, Zone { y: round4(z.y + half), h: round4(z.h - half), ..z })
            }
            _ => return None,
        };
        self.zones[idx] = a.sanitize();
        self.zones.insert(idx + 1, b.sanitize());
        Some(idx + 1)
    }

    /// 删除一个区域；至少保留一个区域。
    pub fn remove_zone(&mut self, idx: usize) -> bool {
        if self.zones.len() <= 1 || idx >= self.zones.len() { return false; }
        self.zones.remove(idx);
        true
    }

    /// 「添加区域」：把面积最大的区域沿较长边对半拆开；返回新区域下标。
    pub fn add_zone(&mut self) -> Option<usize> {
        let mut order: Vec<usize> = (0..self.zones.len()).collect();
        order.sort_by(|&a, &b| self.zones[b].area().total_cmp(&self.zones[a].area()));
        for idx in order {
            let z = self.zones[idx];
            // 归一化坐标里 w 和 h 不可直接比：按常见 16:10 屏幕的物理宽高比判断哪条边长。
            let axis = if z.w * 16.0 >= z.h * 10.0 { Axis::Vertical } else { Axis::Horizontal };
            if let Some(new_idx) = self.split_zone(idx, axis) { return Some(new_idx); }
        }
        None
    }

    pub fn guides_x(&self, skip: usize) -> Vec<f32> {
        let mut g = vec![0.0, 0.5, 1.0];
        for (i, z) in self.zones.iter().enumerate() {
            if i == skip { continue; }
            g.extend([z.x, z.right(), z.x + z.w / 2.0]);
        }
        g
    }

    pub fn guides_y(&self, skip: usize) -> Vec<f32> {
        let mut g = vec![0.0, 0.5, 1.0];
        for (i, z) in self.zones.iter().enumerate() {
            if i == skip { continue; }
            g.extend([z.y, z.bottom(), z.y + z.h / 2.0]);
        }
        g
    }

    /// 移动区域：限制在工作区内，并磁吸到边界/中线/其他区域边缘。
    pub fn move_zone(&mut self, idx: usize, nx: f32, ny: f32, snap: bool) -> Option<Zone> {
        let z = *self.zones.get(idx)?;
        let (mut x, mut y) = (nx.clamp(0.0, 1.0 - z.w), ny.clamp(0.0, 1.0 - z.h));
        if snap {
            let gx = self.guides_x(idx);
            let gy = self.guides_y(idx);
            x = snap_axis(x, z.w, &gx, SNAP_TOL).clamp(0.0, 1.0 - z.w);
            y = snap_axis(y, z.h, &gy, SNAP_TOL).clamp(0.0, 1.0 - z.h);
        }
        let nz = Zone { x: round4(x), y: round4(y), w: z.w, h: z.h }.sanitize();
        self.zones[idx] = nz;
        Some(nz)
    }

    /// 从右下角缩放区域（左上角不动），右/下边缘同样磁吸。
    pub fn resize_zone(&mut self, idx: usize, nw: f32, nh: f32, snap: bool) -> Option<Zone> {
        let z = *self.zones.get(idx)?;
        let mut right = z.x + nw.clamp(MIN_ZONE, 1.0 - z.x);
        let mut bottom = z.y + nh.clamp(MIN_ZONE, 1.0 - z.y);
        if snap {
            let gx = self.guides_x(idx);
            let gy = self.guides_y(idx);
            right = snap_edge(right, &gx, SNAP_TOL).clamp(z.x + MIN_ZONE, 1.0);
            bottom = snap_edge(bottom, &gy, SNAP_TOL).clamp(z.y + MIN_ZONE, 1.0);
        }
        let nz = Zone { x: z.x, y: z.y, w: round4(right - z.x), h: round4(bottom - z.y) }.sanitize();
        self.zones[idx] = nz;
        Some(nz)
    }

    /// 指针落在哪个区域：多个区域重叠时选面积最小的那个（最具体的）。
    pub fn hit_zone(&self, px: f32, py: f32) -> Option<usize> {
        self.zones.iter().enumerate()
            .filter(|(_, z)| z.contains(px, py))
            .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
            .map(|(i, _)| i)
    }
}

fn snap_axis(value: f32, size: f32, guides: &[f32], tol: f32) -> f32 {
    let mut best = value;
    let mut best_d = tol;
    for &g in guides {
        let d = (value - g).abs();
        if d < best_d { best_d = d; best = g; }
        let d = (value + size - g).abs();
        if d < best_d { best_d = d; best = g - size; }
    }
    best
}

fn snap_edge(edge: f32, guides: &[f32], tol: f32) -> f32 {
    let mut best = edge;
    let mut best_d = tol;
    for &g in guides {
        let d = (edge - g).abs();
        if d < best_d { best_d = d; best = g; }
    }
    best
}

fn round4(v: f32) -> f32 { (v * 10000.0).round() / 10000.0 }
fn zone(x: f32, y: f32, w: f32, h: f32) -> Zone { Zone { x, y, w, h } }

/// 内置的六套分屏策略（首次启动或「恢复默认策略」时使用）。
pub fn preset_layouts() -> Vec<Layout> {
    vec![
        Layout::new("preset-halves", "左右对半", vec![zone(0.0, 0.0, 0.5, 1.0), zone(0.5, 0.0, 0.5, 1.0)]),
        Layout::new("preset-focus", "左大右小", vec![zone(0.0, 0.0, 0.6667, 1.0), zone(0.6667, 0.0, 0.3333, 1.0)]),
        Layout::new("preset-thirds", "三列并排", vec![zone(0.0, 0.0, 0.3333, 1.0), zone(0.3333, 0.0, 0.3334, 1.0), zone(0.6667, 0.0, 0.3333, 1.0)]),
        Layout::new("preset-quad", "四宫格", vec![zone(0.0, 0.0, 0.5, 0.5), zone(0.5, 0.0, 0.5, 0.5), zone(0.0, 0.5, 0.5, 0.5), zone(0.5, 0.5, 0.5, 0.5)]),
        Layout::new("preset-work", "主工作区", vec![zone(0.0, 0.0, 0.62, 1.0), zone(0.62, 0.0, 0.38, 0.5), zone(0.62, 0.5, 0.38, 0.5)]),
        Layout::new("preset-stack", "上下对半", vec![zone(0.0, 0.0, 1.0, 0.5), zone(0.0, 0.5, 1.0, 0.5)]),
    ]
}

/// 完整配置，持久化在 ~/Library/Application Support/SnapDesk/config.json。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_version")]
    pub version: u32,
    pub layouts: Vec<Layout>,
    /// 当前使用的策略 id。
    pub active: String,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// 是否开机自启（由系统栏菜单切换，启动时同步到 macOS 登录项）。
    #[serde(default = "default_launch_at_login")]
    pub launch_at_login: bool,
    /// 界面语言 id；"auto" 表示跟随 macOS 首选语言，默认简体中文。
    #[serde(default = "default_language")]
    pub language: String,
}

impl Default for Config {
    fn default() -> Self {
        let layouts = preset_layouts();
        let active = layouts[0].id.clone();
        Self {
            version: 1, layouts, active, hotkey: default_hotkey(), enabled: true,
            launch_at_login: true, language: default_language(),
        }
    }
}

impl Config {
    /// 当前配置解析出的界面语言。
    pub fn lang(&self) -> Lang { Lang::from_config(&self.language) }

    pub fn active_index(&self) -> usize {
        self.layouts.iter().position(|l| l.id == self.active).unwrap_or(0)
    }

    pub fn active_layout(&self) -> &Layout { &self.layouts[self.active_index()] }
    pub fn active_layout_mut(&mut self) -> &mut Layout {
        let i = self.active_index();
        &mut self.layouts[i]
    }

    fn push_custom(&mut self, zones: Vec<Zone>, lang: Lang) -> usize {
        let mut n = self.layouts.len() + 1;
        loop {
            let id = format!("custom-{n}");
            if self.layouts.iter().all(|l| l.id != id) { break; }
            n += 1;
        }
        let base_name = tf(lang, Key::CustomLayout, &[&n.to_string()]);
        let mut name = base_name.clone();
        let mut k = 2;
        while self.layouts.iter().any(|l| l.name == name) {
            name = format!("{base_name} ({k})");
            k += 1;
        }
        self.layouts.push(Layout { id: format!("custom-{n}"), name, zones });
        let idx = self.layouts.len() - 1;
        self.active = self.layouts[idx].id.clone();
        idx
    }

    /// 新建一套空白策略（先放一个铺满工作区的兜底区域，编辑草稿从空白画布开始），并切为当前。
    /// 默认名称按当前界面语言生成。
    pub fn new_blank_layout(&mut self, lang: Lang) -> usize {
        self.push_custom(vec![zone(0.0, 0.0, 1.0, 1.0)], lang)
    }

    /// 删除当前策略；只剩一套时拒绝。返回是否删除，成功后当前策略切到相邻一套。
    pub fn remove_active(&mut self) -> bool {
        if self.layouts.len() <= 1 { return false; }
        let idx = self.active_index();
        self.layouts.remove(idx);
        let next = idx.min(self.layouts.len() - 1);
        self.active = self.layouts[next].id.clone();
        true
    }

    /// 恢复六套内置策略，保留启用开关、快捷键和开机自启偏好。
    pub fn reset_presets(&mut self) {
        let enabled = self.enabled;
        let hotkey = self.hotkey.clone();
        let launch_at_login = self.launch_at_login;
        let language = self.language.clone();
        *self = Config { enabled, hotkey, launch_at_login, language, ..Config::default() };
    }

    /// 修正手改 JSON 或旧数据里越界的字段，保证界面与吸附拿到的数据始终合法。
    pub fn normalize(&mut self) {
        if self.language.trim().is_empty() { self.language = default_language(); }
        let lang = self.lang();
        self.normalize_with_lang(lang);
    }

    /// 按指定界面语言规范化（空策略名按该语言补默认名）。
    pub fn normalize_with_lang(&mut self, lang: Lang) {
        if self.version == 0 { self.version = 1; }
        if self.layouts.is_empty() { self.layouts = preset_layouts(); }
        let mut seen = std::collections::HashSet::new();
        for (i, layout) in self.layouts.iter_mut().enumerate() {
            if layout.id.trim().is_empty() || !seen.insert(layout.id.clone()) {
                let mut n = i + 1;
                while seen.contains(&format!("layout-{n}")) { n += 1; }
                layout.id = format!("layout-{n}");
                seen.insert(layout.id.clone());
            }
            if layout.name.trim().is_empty() { layout.name = tr(lang, Key::UntitledLayout).into(); }
            if layout.zones.is_empty() { layout.zones.push(zone(0.0, 0.0, 1.0, 1.0)); }
            for z in &mut layout.zones { *z = z.sanitize(); }
        }
        if !self.layouts.iter().any(|l| l.id == self.active) {
            self.active = self.layouts[0].id.clone();
        }
        if self.hotkey.trim().is_empty() || is_legacy_default_hotkey(&self.hotkey) {
            self.hotkey = default_hotkey();
        }
    }
}

/// 内置预设的显示名：若用户没有改名，就按当前界面语言显示；改过名则保留用户的名字。
pub fn display_name(layout: &Layout, lang: Lang) -> String {
    let (key, zh) = match layout.id.as_str() {
        "preset-halves" => (Key::PresetHalves, "左右对半"),
        "preset-focus" => (Key::PresetFocus, "左大右小"),
        "preset-thirds" => (Key::PresetThirds, "三列并排"),
        "preset-quad" => (Key::PresetQuad, "四宫格"),
        "preset-work" => (Key::PresetWork, "主工作区"),
        "preset-stack" => (Key::PresetStack, "上下对半"),
        _ => return layout.name.clone(),
    };
    if layout.name == zh { tr(lang, key).into() } else { layout.name.clone() }
}

/// 旧版默认快捷键 ctrl+alt+s（含 control/option 别名与任意顺序）迁移到新的纯修饰键默认值。
/// 用户要求去掉 S 键；旧配置里残留的旧默认值如果不迁移，界面会继续显示 ⌃⌥S 并走 Carbon 快捷键。
fn is_legacy_default_hotkey(hotkey: &str) -> bool {
    let parts: Vec<String> = hotkey.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
    if parts.len() != 3 { return false; }
    let has_ctrl = parts.iter().any(|p| p == "ctrl" || p == "control");
    let has_alt = parts.iter().any(|p| p == "alt" || p == "option" || p == "opt");
    let has_s = parts.iter().any(|p| p == "s");
    has_ctrl && has_alt && has_s
}

/// 纯修饰键组合，例如同时按住 Control+Option。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModifierCombo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
}

impl ModifierCombo {
    /// 当前修饰键状态是否**恰好**等于这个组合（多按或少按一个修饰键都不算）。
    pub fn matches(&self, ctrl: bool, alt: bool, shift: bool, cmd: bool) -> bool {
        self.ctrl == ctrl && self.alt == alt && self.shift == shift && self.cmd == cmd
    }

    pub fn any(&self) -> bool { self.ctrl || self.alt || self.shift || self.cmd }
}

/// 解析「只由修饰键组成」的快捷键（如 ctrl+alt、option+cmd、ctrl+alt+shift）。
/// 带普通按键的（ctrl+alt+s）或无法识别的返回 None，那种情况仍走 Rune 的 Carbon 全局快捷键。
pub fn modifier_combo(accel: &str) -> Option<ModifierCombo> {
    let mut combo = ModifierCombo { ctrl: false, alt: false, shift: false, cmd: false };
    for part in accel.split('+') {
        let part = part.trim().to_ascii_lowercase();
        match part.as_str() {
            "ctrl" | "control" => { if combo.ctrl { return None; } combo.ctrl = true; }
            "alt" | "option" | "opt" => { if combo.alt { return None; } combo.alt = true; }
            "shift" => { if combo.shift { return None; } combo.shift = true; }
            "super" | "cmd" | "command" | "logo" | "meta" | "win" | "mod" => { if combo.cmd { return None; } combo.cmd = true; }
            _ => return None,
        }
    }
    combo.any().then_some(combo)
}

/// 把快捷键字符串（如 ctrl+alt 或 ctrl+alt+s）排成 macOS 风格的键帽文字（如 ⌃⌥ 或 ⌃⌥S）。
pub fn hotkey_label(accel: &str) -> String {
    let mut out = String::new();
    for part in accel.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => out.push('⌃'),
            "alt" | "option" | "opt" => out.push('⌥'),
            "shift" => out.push('⇧'),
            "super" | "cmd" | "command" | "logo" | "meta" | "win" => out.push('⌘'),
            "mod" => out.push('⌘'),
            "space" | "spacebar" => out.push_str("Space"),
            other => out.push_str(&other.to_uppercase()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_cover_the_work_area_without_overlap() {
        for layout in preset_layouts() {
            let area: f32 = layout.zones.iter().map(|z| z.area()).sum();
            assert!((area - 1.0).abs() < 0.001, "{} covers {area}", layout.name);
            for (i, a) in layout.zones.iter().enumerate() {
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.right() <= 1.0001 && a.bottom() <= 1.0001, "{} out of bounds", layout.name);
                for b in layout.zones.iter().skip(i + 1) {
                    let ox = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0);
                    let oy = (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
                    assert!(ox * oy < 0.0001, "{} overlaps", layout.name);
                }
            }
        }
    }

    #[test]
    fn split_vertical_and_horizontal_make_exact_halves() {
        let mut l = Layout::new("t", "t", vec![zone(0.0, 0.0, 1.0, 1.0)]);
        assert_eq!(l.split_zone(0, Axis::Vertical), Some(1));
        assert_eq!(l.zones.len(), 2);
        assert_eq!(l.zones[0], zone(0.0, 0.0, 0.5, 1.0));
        assert_eq!(l.zones[1], zone(0.5, 0.0, 0.5, 1.0));
        assert_eq!(l.split_zone(0, Axis::Horizontal), Some(1));
        assert_eq!(l.zones[1], zone(0.0, 0.5, 0.5, 0.5));
        assert_eq!(l.zones[2], zone(0.5, 0.0, 0.5, 1.0));
        let mut tiny = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.07, 1.0)]);
        assert_eq!(tiny.split_zone(0, Axis::Vertical), None);
        assert_eq!(tiny.zones.len(), 1);
    }

    #[test]
    fn add_zone_splits_the_largest_zone_along_its_long_side() {
        let mut l = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.25, 1.0), zone(0.25, 0.0, 0.75, 1.0)]);
        let new = l.add_zone().unwrap();
        assert_eq!(new, 2);
        assert_eq!(l.zones[1], zone(0.25, 0.0, 0.375, 1.0));
        assert_eq!(l.zones[2], zone(0.625, 0.0, 0.375, 1.0));
        let mut tall = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.3, 1.0)]);
        assert_eq!(tall.add_zone(), Some(1));
        assert_eq!(tall.zones[0], zone(0.0, 0.0, 0.3, 0.5));
        assert_eq!(tall.zones[1], zone(0.0, 0.5, 0.3, 0.5));
    }

    #[test]
    fn remove_keeps_at_least_one_zone() {
        let mut l = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.5, 1.0), zone(0.5, 0.0, 0.5, 1.0)]);
        assert!(l.remove_zone(0));
        assert_eq!(l.zones, vec![zone(0.5, 0.0, 0.5, 1.0)]);
        assert!(!l.remove_zone(0));
        assert_eq!(l.zones.len(), 1);
    }

    #[test]
    fn move_clamps_to_work_area_and_snaps_to_guides() {
        let mut l = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.4, 1.0)]);
        let moved = l.move_zone(0, 0.592, 0.0, true).unwrap();
        assert!((moved.x - 0.6).abs() < 0.0001, "x snapped to right edge: {moved:?}");
        let clamped = l.move_zone(0, 0.95, 0.0, false).unwrap();
        assert!((clamped.x - 0.6).abs() < 0.0001);
        let left = l.move_zone(0, 0.008, 0.0, true).unwrap();
        assert_eq!(left.x, 0.0);
    }

    #[test]
    fn move_snaps_to_another_zones_edge() {
        let mut l = Layout::new("t", "t", vec![zone(0.0, 0.0, 0.3, 1.0), zone(0.5, 0.0, 0.2, 1.0)]);
        let moved = l.move_zone(1, 0.307, 0.0, true).unwrap();
        assert!((moved.x - 0.3).abs() < 0.0001, "snapped to neighbour edge: {moved:?}");
    }

    #[test]
    fn resize_respects_min_size_and_clamps_inside_work_area() {
        let mut l = Layout::new("t", "t", vec![zone(0.6, 0.0, 0.4, 1.0)]);
        let small = l.resize_zone(0, 0.01, 0.01, false).unwrap();
        assert_eq!(small.w, MIN_ZONE);
        assert!((small.right() - 0.65).abs() < 0.0001);
        let big = l.resize_zone(0, 0.9, 0.9, false).unwrap();
        assert!((big.right() - 1.0).abs() < 0.0001, "clamped to right edge");
        let snapped = l.resize_zone(0, 0.392, 0.5, true).unwrap();
        assert!((snapped.right() - 1.0).abs() < 0.0001, "right edge snaps: {snapped:?}");
    }

    #[test]
    fn hit_zone_picks_the_smallest_covering_zone() {
        let l = Layout::new("t", "t", vec![zone(0.0, 0.0, 1.0, 1.0), zone(0.0, 0.0, 0.5, 0.5)]);
        assert_eq!(l.hit_zone(0.25, 0.25), Some(1));
        assert_eq!(l.hit_zone(0.75, 0.75), Some(0));
        assert_eq!(l.hit_zone(1.1, 0.2), None);
    }

    #[test]
    fn new_blank_remove_and_normalize_keep_config_valid() {
        let mut c = Config::default();
        let first_name = c.active_layout().name.clone();
        let idx = c.new_blank_layout(Lang::ZhHans);
        assert_eq!(idx, c.layouts.len() - 1);
        assert_ne!(c.active_layout().name, first_name);
        assert!(c.remove_active());
        // 删除最后一套后切到相邻的上一套。
        assert_eq!(c.active_layout().name, "上下对半");
        c.active = "missing".into();
        c.layouts[0].zones[0] = Zone { x: -2.0, y: 3.0, w: 9.0, h: 0.001 };
        c.layouts[1].name = "  ".into();
        c.normalize();
        assert_eq!(c.active, c.layouts[0].id);
        assert!(c.layouts[0].zones[0].x >= 0.0 && c.layouts[0].zones[0].right() <= 1.0001);
        assert_eq!(c.layouts[1].name, "未命名策略");
        while c.layouts.len() > 1 { assert!(c.remove_active()); }
        assert!(!c.remove_active());
    }

    #[test]
    fn hotkey_labels_are_mac_style() {
        assert_eq!(hotkey_label("ctrl+alt"), "⌃⌥");
        assert_eq!(hotkey_label("ctrl+alt+s"), "⌃⌥S");
        assert_eq!(hotkey_label("alt+super+space"), "⌥⌘Space");
        assert_eq!(hotkey_label("mod+shift+f"), "⌘⇧F");
    }

    #[test]
    fn modifier_only_hotkeys_are_parsed_and_chords_are_left_to_rune() {
        assert_eq!(DEFAULT_HOTKEY, "ctrl+alt");
        let combo = modifier_combo("ctrl+alt").unwrap();
        assert!(combo.matches(true, true, false, false));
        assert!(!combo.matches(true, true, true, false));
        assert!(!combo.matches(true, false, false, false));
        assert!(modifier_combo("option+command").unwrap().matches(false, true, false, true));
        assert!(modifier_combo("control+opt+shift").unwrap().matches(true, true, true, false));
        assert_eq!(modifier_combo("ctrl+alt+s"), None);
        assert_eq!(modifier_combo("ctrl+alt+space"), None);
        assert_eq!(modifier_combo("ctrl+ctrl"), None);
        assert_eq!(modifier_combo(""), None);
        assert_eq!(modifier_combo("mod"), Some(ModifierCombo { ctrl: false, alt: false, shift: false, cmd: true }));
        assert_eq!(Config::default().hotkey, "ctrl+alt");
    }

    #[test]
    fn legacy_default_hotkey_with_s_migrates_to_ctrl_alt() {
        let mut c = Config::default();
        c.hotkey = "ctrl+alt+s".into();
        c.normalize();
        assert_eq!(c.hotkey, "ctrl+alt");
        c.hotkey = "Control+Option+S".into();
        c.normalize();
        assert_eq!(c.hotkey, "ctrl+alt");
        // 用户自己配的其它带按键组合保持不变
        c.hotkey = "ctrl+alt+space".into();
        c.normalize();
        assert_eq!(c.hotkey, "ctrl+alt+space");
        c.hotkey = "ctrl+alt+shift+s".into();
        c.normalize();
        assert_eq!(c.hotkey, "ctrl+alt+shift+s");
        // 老配置文件里的旧默认值经 normalize 迁移为纯修饰键
        let mut old: Config = serde_json::from_str(r#"{"layouts":[],"active":"x","hotkey":"ctrl+alt+s"}"#).unwrap();
        old.normalize();
        assert_eq!(old.hotkey, "ctrl+alt");
        assert!(modifier_combo(&old.hotkey).unwrap().matches(true, true, false, false));
    }
}
