//! 桌面全屏编辑器：像 PowerToys FancyZones 一样在透明蒙版上用分割线切区域。
//! 纯逻辑（不碰 UI 和平台）：
//! - 指针移动时在所在区域里显示一条跟随指针的分割线（默认竖线，按住 Shift 变横线）；
//! - 单击就在指针位置把该区域切开；
//! - 按住拖动是框选多个区域，松开后自动合并成一个矩形区域。

use crate::model::{Axis, Layout, Zone, MIN_ZONE};

/// 按下后移动超过这个距离（叠加层本地点）才算框选拖动，否则算单击分割。
pub const DRAG_THRESHOLD: f32 = 6.0;

/// 跟随指针的待分割预览线：axis 为 Vertical 时 pos 是归一化 x，Horizontal 时 pos 是归一化 y；
/// zone 是被切开的那个区域（给视图算线段起止范围）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitGuide {
    pub axis: Axis,
    pub zone: Zone,
    pub pos: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditDrag {
    /// 刚按下，还没超过拖动阈值；松开就是一次单击分割。
    Press { start: (f32, f32) },
    /// 正在拖出框选矩形；松开时把选中的多个区域自动合并。
    Marquee { start: (f32, f32) },
}

/// 桌面编辑器的会话草稿：在真正写回配置前，所有修改只发生在这里。
#[derive(Clone, Debug, PartialEq)]
pub struct EditState {
    pub display: usize,
    /// 叠加层左上角在全局左上原点坐标里的位置（点），用于把原生指针位置换算成叠加层本地点。
    pub origin: (f64, f64),
    /// 叠加层本地可用工作区 [x, y, w, h]（点）。
    pub work: [f32; 4],
    pub layout: Layout,
    /// 最近一次指针悬停时的 Shift 状态（true = 横线）。
    pub horizontal: bool,
    pub guide: Option<SplitGuide>,
    pub drag: Option<EditDrag>,
    /// 框选矩形（归一化坐标）；松开后清空。
    pub marquee: Option<Zone>,
    /// 当前框选矩形碰到的区域下标。
    pub marquee_zones: Vec<usize>,
}

impl EditState {
    /// source 的现有区域作为起点（新建策略的兜底区域就是铺满工作区的一个区域）。
    pub fn new(display: usize, origin: (f64, f64), work: [f32; 4], source: &Layout) -> Self {
        Self {
            display,
            origin,
            work,
            layout: Layout { id: source.id.clone(), name: source.name.clone(), zones: source.zones.clone() },
            horizontal: false,
            guide: None,
            drag: None,
            marquee: None,
            marquee_zones: Vec::new(),
        }
    }

    pub fn can_confirm(&self) -> bool { !self.layout.zones.is_empty() }

    fn normalize(work: [f32; 4], x: f32, y: f32) -> (f32, f32) {
        let w = work[2].max(1.0);
        let h = work[3].max(1.0);
        ((x - work[0]) / w, (y - work[1]) / h)
    }

    fn inside_work(px: f32, py: f32) -> bool {
        (0.0..=1.0).contains(&px) && (0.0..=1.0).contains(&py)
    }

    /// 指针在区域 z 里、沿 axis 在 pos 处切开是否两边都 >= MIN_ZONE。
    fn valid_split(z: Zone, axis: Axis, pos: f32) -> bool {
        match axis {
            Axis::Vertical => pos - z.x >= MIN_ZONE - 1e-6 && z.right() - pos >= MIN_ZONE - 1e-6,
            Axis::Horizontal => pos - z.y >= MIN_ZONE - 1e-6 && z.bottom() - pos >= MIN_ZONE - 1e-6,
        }
    }

    /// 关闭/刷新跟随指针的分割线预览（由叠加层 poll 每 16 ms 用真实指针和 Shift 状态调用）。
    pub fn pointer_hover(&mut self, work: [f32; 4], x: f32, y: f32, shift: bool) -> bool {
        let horizontal_changed = self.horizontal != shift;
        self.horizontal = shift;
        let next = if self.drag.is_some() {
            None
        } else {
            let (px, py) = Self::normalize(work, x, y);
            if Self::inside_work(px, py) {
                let axis = if shift { Axis::Horizontal } else { Axis::Vertical };
                let pos = match axis { Axis::Vertical => px, Axis::Horizontal => py };
                self.layout.hit_zone(px, py).and_then(|idx| {
                    let zone = self.layout.zones[idx];
                    Self::valid_split(zone, axis, pos).then_some(SplitGuide { axis, zone, pos })
                })
            } else {
                None
            }
        };
        if self.guide == next { return horizontal_changed; }
        self.guide = next;
        true
    }

    pub fn pointer_down(&mut self, work: [f32; 4], x: f32, y: f32) -> bool {
        let (px, py) = Self::normalize(work, x, y);
        if !Self::inside_work(px, py) { return false; }
        self.guide = None;
        self.marquee = None;
        self.marquee_zones.clear();
        self.drag = Some(EditDrag::Press { start: (px, py) });
        true
    }

    pub fn pointer_move(&mut self, work: [f32; 4], x: f32, y: f32) -> bool {
        let (px, py) = Self::normalize(work, x, y);
        let Some(drag) = self.drag else { return false };
        match drag {
            EditDrag::Press { start } => {
                let dx = (px - start.0) * work[2].max(1.0);
                let dy = (py - start.1) * work[3].max(1.0);
                if dx.hypot(dy) < DRAG_THRESHOLD { return false; }
                self.guide = None;
                self.drag = Some(EditDrag::Marquee { start });
                self.update_marquee(start, (px, py));
                true
            }
            EditDrag::Marquee { start } => {
                self.update_marquee(start, (px, py));
                true
            }
        }
    }

    fn update_marquee(&mut self, start: (f32, f32), end: (f32, f32)) {
        let x0 = start.0.min(end.0).clamp(0.0, 1.0);
        let x1 = start.0.max(end.0).clamp(0.0, 1.0);
        let y0 = start.1.min(end.1).clamp(0.0, 1.0);
        let y1 = start.1.max(end.1).clamp(0.0, 1.0);
        let m = Zone { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
        self.marquee_zones = self.layout.zones.iter().enumerate()
            .filter(|(_, z)| {
                let ox = z.right().min(m.right()) - z.x.max(m.x);
                let oy = z.bottom().min(m.bottom()) - z.y.max(m.y);
                ox > 1e-5 && oy > 1e-5
            })
            .map(|(i, _)| i)
            .collect();
        self.marquee = Some(m);
    }

    /// 松开：单击 = 在指针位置按当前方向分割；框选 >=2 个区域 = 自动合并。
    pub fn pointer_up(&mut self, work: [f32; 4], x: f32, y: f32, cancelled: bool, shift: bool) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        let mut changed = true;
        if !cancelled {
            let (px, py) = Self::normalize(work, x, y);
            match drag {
                EditDrag::Press { .. } => {
                    if Self::inside_work(px, py) {
                        let axis = if shift { Axis::Horizontal } else { Axis::Vertical };
                        changed = self.split_at(px, py, axis);
                    } else {
                        changed = false;
                    }
                }
                EditDrag::Marquee { start } => {
                    self.update_marquee(start, (px, py));
                    changed = self.merge_selected();
                }
            }
        }
        self.drag = None;
        self.marquee = None;
        self.marquee_zones.clear();
        self.guide = None;
        changed
    }

    /// 在归一化坐标 (px, py) 处按 axis 把所在区域切开；太小切不了返回 false。
    pub fn split_at(&mut self, px: f32, py: f32, axis: Axis) -> bool {
        let Some(idx) = self.layout.hit_zone(px, py) else { return false };
        let z = self.layout.zones[idx];
        if !Self::valid_split(z, axis, if axis == Axis::Vertical { px } else { py }) { return false; }
        let (a, b) = match axis {
            Axis::Vertical => {
                let cut = round4(px);
                (Zone::new(z.x, z.y, cut - z.x, z.h), Zone::new(cut, z.y, z.right() - cut, z.h))
            }
            Axis::Horizontal => {
                let cut = round4(py);
                (Zone::new(z.x, z.y, z.w, cut - z.y), Zone::new(z.x, cut, z.w, z.bottom() - cut))
            }
        };
        self.layout.zones[idx] = a;
        self.layout.zones.insert(idx + 1, b);
        true
    }

    /// 把框选到的多个区域合并成它们的包围矩形（至少 2 个才合并）。
    fn merge_selected(&mut self) -> bool {
        let mut idxs = self.marquee_zones.clone();
        idxs.sort_unstable();
        idxs.dedup();
        if idxs.len() < 2 { return false; }
        let mut min_x = 1.0_f32;
        let mut min_y = 1.0_f32;
        let mut max_r = 0.0_f32;
        let mut max_b = 0.0_f32;
        for &i in &idxs {
            let z = self.layout.zones[i];
            min_x = min_x.min(z.x);
            min_y = min_y.min(z.y);
            max_r = max_r.max(z.right());
            max_b = max_b.max(z.bottom());
        }
        let merged = Zone::new(min_x, min_y, max_r - min_x, max_b - min_y);
        let at = idxs[0];
        for &i in idxs.iter().rev() { self.layout.zones.remove(i); }
        self.layout.zones.insert(at.min(self.layout.zones.len()), merged);
        true
    }
}

fn round4(v: f32) -> f32 { (v * 10000.0).round() / 10000.0 }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    fn work() -> [f32; 4] { [0.0, 25.0, 1000.0, 800.0] }

    fn local(nx: f32, ny: f32) -> (f32, f32) {
        let w = work();
        (w[0] + nx * w[2], w[1] + ny * w[3])
    }

    fn full() -> Layout { Layout::new("t", "单区", vec![Zone::new(0.0, 0.0, 1.0, 1.0)]) }

    #[test]
    fn click_splits_zone_vertically_at_pointer_and_shift_splits_horizontally() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &full());
        let (x, y) = local(0.3, 0.5);
        st.pointer_down(work(), x, y);
        st.pointer_up(work(), x, y, false, false);
        assert_eq!(st.layout.zones.len(), 2);
        assert_eq!(st.layout.zones[0], Zone::new(0.0, 0.0, 0.3, 1.0));
        assert_eq!(st.layout.zones[1], Zone::new(0.3, 0.0, 0.7, 1.0));
        // 在右边区域里按住 Shift 单击 -> 横向切在 y=0.25
        let (x, y) = local(0.8, 0.25);
        st.pointer_down(work(), x, y);
        st.pointer_up(work(), x, y, false, true);
        assert_eq!(st.layout.zones.len(), 3);
        assert_eq!(st.layout.zones[1], Zone::new(0.3, 0.0, 0.7, 0.25));
        assert_eq!(st.layout.zones[2], Zone::new(0.3, 0.25, 0.7, 0.75));
    }

    #[test]
    fn guide_follows_pointer_and_shift_until_click_or_edge() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &full());
        let (x, y) = local(0.4, 0.3);
        assert!(st.pointer_hover(work(), x, y, false));
        let g = st.guide.expect("vertical guide");
        assert_eq!(g.axis, Axis::Vertical);
        assert!((g.pos - 0.4).abs() < 1e-4 && g.zone == st.layout.zones[0]);
        assert!(st.pointer_hover(work(), x, y, true));
        let g = st.guide.expect("horizontal guide after shift");
        assert_eq!(g.axis, Axis::Horizontal);
        assert!((g.pos - 0.3).abs() < 1e-4);
        // 太贴近边缘切不成：不显示线
        let (ex, ey) = local(0.01, 0.5);
        assert!(st.pointer_hover(work(), ex, ey, false));
        assert!(st.guide.is_none());
        // 指针移出工作区也不显示
        st.pointer_hover(work(), -50.0, 100.0, false);
        assert!(st.guide.is_none());
    }

    #[test]
    fn click_too_close_to_edge_does_not_split() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &full());
        let (x, y) = local(0.01, 0.5);
        assert!(!st.split_at(0.01, 0.5, Axis::Vertical));
        assert_eq!(st.layout.zones.len(), 1);
        st.pointer_down(work(), x, y);
        st.pointer_up(work(), x, y, false, false);
        assert_eq!(st.layout.zones.len(), 1);
    }

    #[test]
    fn drag_marquee_over_two_zones_auto_merges_into_bounding_box() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &preset_layouts()[3]); // 四宫格
        // 从左上区域拖过中线到右上区域
        let (sx, sy) = local(0.1, 0.1);
        let (mx, my) = local(0.75, 0.35);
        let (ex, ey) = local(0.9, 0.4);
        st.pointer_down(work(), sx, sy);
        st.pointer_move(work(), mx, my);
        assert_eq!(st.marquee_zones, vec![0, 1]);
        assert!(st.marquee.is_some());
        st.pointer_up(work(), ex, ey, false, false);
        assert_eq!(st.layout.zones.len(), 3);
        // 合并成上半屏，剩余下半屏两个区域
        let merged = st.layout.zones[0];
        assert_eq!(merged, Zone::new(0.0, 0.0, 1.0, 0.5));
        assert_eq!(st.layout.zones[1], Zone::new(0.0, 0.5, 0.5, 0.5));
        assert_eq!(st.layout.zones[2], Zone::new(0.5, 0.5, 0.5, 0.5));
        assert!(st.marquee.is_none() && st.marquee_zones.is_empty());
    }

    #[test]
    fn drag_inside_single_zone_does_not_merge() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &preset_layouts()[3]);
        let (sx, sy) = local(0.1, 0.1);
        let (ex, ey) = local(0.3, 0.3);
        st.pointer_down(work(), sx, sy);
        st.pointer_move(work(), ex, ey);
        assert_eq!(st.marquee_zones, vec![0]);
        st.pointer_up(work(), ex, ey, false, false);
        assert_eq!(st.layout.zones.len(), 4);
    }

    #[test]
    fn tiny_pointer_jitter_still_counts_as_click_split() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &full());
        let (x, y) = local(0.5, 0.5);
        st.pointer_down(work(), x, y);
        st.pointer_move(work(), x + 2.0, y + 1.0); // < 6pt
        assert!(matches!(st.drag, Some(EditDrag::Press { .. })));
        st.pointer_up(work(), x + 2.0, y + 1.0, false, false);
        assert_eq!(st.layout.zones.len(), 2);
    }

    #[test]
    fn cancelled_marquee_does_not_merge_or_split() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &preset_layouts()[3]);
        let (sx, sy) = local(0.1, 0.1);
        let (ex, ey) = local(0.8, 0.9);
        st.pointer_down(work(), sx, sy);
        st.pointer_move(work(), ex, ey);
        assert_eq!(st.marquee_zones, vec![0, 1, 2, 3]);
        st.pointer_up(work(), ex, ey, true, false);
        assert_eq!(st.layout.zones.len(), 4);
        assert!(st.marquee.is_none());
    }

    #[test]
    fn l_shaped_marquee_merges_to_bounding_rect() {
        let mut st = EditState::new(0, (0.0, 0.0), work(), &preset_layouts()[3]);
        // 从左上拖到右下只框住 0 和 1？测一个三格 L 形：选 0、1、2 的包围盒
        let (sx, sy) = local(0.05, 0.05);
        let (ex, ey) = local(0.4, 0.95);
        st.pointer_down(work(), sx, sy);
        st.pointer_move(work(), ex, ey);
        assert_eq!(st.marquee_zones, vec![0, 2]);
        st.pointer_up(work(), ex, ey, false, false);
        let merged = st.layout.zones[0];
        assert_eq!(merged, Zone::new(0.0, 0.0, 0.5, 1.0));
        assert_eq!(st.layout.zones.len(), 3);
    }
}
