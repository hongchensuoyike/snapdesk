//! 桌面全屏编辑器：草稿布局、分割线与区域拖动等纯几何交互逻辑（不碰 UI 和平台）。

use crate::model::{Axis, Layout, Zone, MIN_ZONE, SNAP_TOL};

/// 拖边缘 / 分割线时的命中半径（叠加层本地点）。
pub const EDGE_TOL: f32 = 7.0;
/// 判断两条边是否在同一条分割线上的误差（归一化坐标）。
const EDGE_EPS: f32 = 0.002;
/// 刚拖出来就松手时，新区域的最小尺寸检查容差。
const MIN_CREATE: f32 = MIN_ZONE;

/// 正在进行的拖拽手势。
#[derive(Clone, Debug, PartialEq)]
pub enum EditDrag {
    /// 拖动整个区域：orig 是按下时的矩形，start 是按下时的归一化坐标。
    Move { zone: usize, orig: Zone, start: (f32, f32) },
    /// 拖动一条或多条边（共享边就是分割线，会同时改两侧区域）：orig_zones 是按下时的快照。
    Resize { orig_zones: Vec<Zone>, v_edge: Option<f32>, h_edge: Option<f32>, start: (f32, f32) },
    /// 在空白处拖出一个新区域。
    Create { start: (f32, f32) },
}

/// 桌面编辑器的会话草稿：在真正写回配置前，所有修改只发生在这里。
#[derive(Clone, Debug, PartialEq)]
pub struct EditState {
    pub display: usize,
    pub layout: Layout,
    pub selected: Option<usize>,
    pub drag: Option<EditDrag>,
    /// 正在拖出的新区域预览。
    pub preview: Option<Zone>,
}

impl EditState {
    /// blank=true 时从空白画布开始（新建策略），否则载入现有区域（编辑当前策略）。
    pub fn new(display: usize, source: &Layout, blank: bool) -> Self {
        let zones = if blank { Vec::new() } else { source.zones.clone() };
        let selected = if zones.is_empty() { None } else { Some(0) };
        Self {
            display,
            layout: Layout { id: source.id.clone(), name: source.name.clone(), zones },
            selected,
            drag: None,
            preview: None,
        }
    }

    pub fn split_selected(&mut self, axis: Axis) -> bool {
        let Some(idx) = self.selected else { return false };
        let Some(new_idx) = self.layout.split_zone(idx, axis) else { return false };
        self.selected = Some(new_idx);
        self.drag = None;
        self.preview = None;
        true
    }

    /// 编辑器里允许删到空（用户可以先清空再重画）；最终保存时再检查至少一个区域。
    pub fn remove_selected(&mut self) -> bool {
        let Some(idx) = self.selected else { return false };
        if idx >= self.layout.zones.len() { return false; }
        self.layout.zones.remove(idx);
        self.selected = if self.layout.zones.is_empty() { None } else { Some(idx.min(self.layout.zones.len() - 1)) };
        self.drag = None;
        self.preview = None;
        true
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

    fn find_edges(&self, work: [f32; 4], px: f32, py: f32) -> (Option<f32>, Option<f32>) {
        let tx = EDGE_TOL / work[2].max(1.0);
        let ty = EDGE_TOL / work[3].max(1.0);
        let mut v: Option<(f32, f32)> = None;
        let mut h: Option<(f32, f32)> = None;
        for z in &self.layout.zones {
            for e in [z.x, z.right()] {
                if py >= z.y - ty && py <= z.bottom() + ty {
                    let d = (px - e).abs() * work[2];
                    if d <= EDGE_TOL && v.map_or(true, |(best, _)| d < best) { v = Some((d, e)); }
                }
            }
            for e in [z.y, z.bottom()] {
                if px >= z.x - tx && px <= z.right() + tx {
                    let d = (py - e).abs() * work[3];
                    if d <= EDGE_TOL && h.map_or(true, |(best, _)| d < best) { h = Some((d, e)); }
                }
            }
        }
        (v.map(|(_, e)| e), h.map(|(_, e)| e))
    }

    fn select_near(&mut self, px: f32, py: f32, work: [f32; 4]) {
        if let Some(idx) = self.layout.hit_zone(px, py) {
            self.selected = Some(idx);
            return;
        }
        let tx = EDGE_TOL / work[2].max(1.0);
        let ty = EDGE_TOL / work[3].max(1.0);
        if let Some(idx) = self.layout.zones.iter().position(|z| {
            px >= z.x - tx && px <= z.right() + tx && py >= z.y - ty && py <= z.bottom() + ty
        }) {
            self.selected = Some(idx);
        }
    }

    pub fn pointer_down(&mut self, work: [f32; 4], x: f32, y: f32) -> bool {
        let (px, py) = Self::normalize(work, x, y);
        if !Self::inside_work(px, py) { return false; }
        self.preview = None;
        let (v_edge, h_edge) = self.find_edges(work, px, py);
        if v_edge.is_some() || h_edge.is_some() {
            self.select_near(px, py, work);
            self.drag = Some(EditDrag::Resize {
                orig_zones: self.layout.zones.clone(),
                v_edge,
                h_edge,
                start: (px, py),
            });
            return true;
        }
        if let Some(idx) = self.layout.hit_zone(px, py) {
            let orig = self.layout.zones[idx];
            self.selected = Some(idx);
            self.drag = Some(EditDrag::Move { zone: idx, orig, start: (px, py) });
            return true;
        }
        self.selected = None;
        self.drag = Some(EditDrag::Create { start: (px, py) });
        true
    }

    pub fn pointer_move(&mut self, work: [f32; 4], x: f32, y: f32) -> bool {
        let (px, py) = Self::normalize(work, x, y);
        let Some(drag) = self.drag.clone() else { return false };
        match drag {
            EditDrag::Move { zone, orig, start } => {
                let nx = orig.x + (px - start.0);
                let ny = orig.y + (py - start.1);
                self.layout.move_zone(zone, nx, ny, true);
            }
            EditDrag::Resize { orig_zones, v_edge, h_edge, start } => {
                self.layout.zones = orig_zones.clone();
                let dx = px - start.0;
                let dy = py - start.1;
                if let Some(edge) = v_edge {
                    move_edge(&mut self.layout.zones, &orig_zones, Axis::Vertical, edge, edge + dx);
                }
                if let Some(edge) = h_edge {
                    move_edge(&mut self.layout.zones, &orig_zones, Axis::Horizontal, edge, edge + dy);
                }
            }
            EditDrag::Create { start } => {
                self.preview = drag_preview(start, (px, py));
            }
        }
        true
    }

    pub fn pointer_up(&mut self, work: [f32; 4], x: f32, y: f32, cancelled: bool) -> bool {
        if self.drag.is_none() { return false; }
        if !cancelled {
            self.pointer_move(work, x, y);
        } else {
            self.preview = None;
        }
        let Some(drag) = self.drag.take() else { return false };
        match drag {
            EditDrag::Move { zone, orig, .. } if cancelled => {
                if let Some(z) = self.layout.zones.get_mut(zone) { *z = orig; }
            }
            EditDrag::Resize { orig_zones, .. } if cancelled => {
                self.layout.zones = orig_zones;
            }
            EditDrag::Create { start } if !cancelled => {
                let (px, py) = Self::normalize(work, x, y);
                if let Some(z) = raw_rect(start, (px, py)) {
                    self.layout.zones.push(z);
                    self.selected = Some(self.layout.zones.len() - 1);
                }
            }
            _ => {}
        }
        self.preview = None;
        true
    }
}

fn drag_preview(start: (f32, f32), end: (f32, f32)) -> Option<Zone> {
    let (x0, x1) = (start.0.min(end.0).clamp(0.0, 1.0), start.0.max(end.0).clamp(0.0, 1.0));
    let (y0, y1) = (start.1.min(end.1).clamp(0.0, 1.0), start.1.max(end.1).clamp(0.0, 1.0));
    let w = (x1 - x0).max(MIN_ZONE).min(1.0 - x0);
    let h = (y1 - y0).max(MIN_ZONE).min(1.0 - y0);
    Some(Zone::new(x0, y0, w, h))
}

fn raw_rect(start: (f32, f32), end: (f32, f32)) -> Option<Zone> {
    let (x0, x1) = (start.0.min(end.0).clamp(0.0, 1.0), start.0.max(end.0).clamp(0.0, 1.0));
    let (y0, y1) = (start.1.min(end.1).clamp(0.0, 1.0), start.1.max(end.1).clamp(0.0, 1.0));
    if x1 - x0 < MIN_CREATE || y1 - y0 < MIN_CREATE { return None; }
    Some(Zone::new(x0, y0, x1 - x0, y1 - y0))
}

/// 移动一整条边（或共享分割线）：把所有贴在这条边上的区域一起改尺寸，并限制最小尺寸。
fn move_edge(zones: &mut [Zone], orig: &[Zone], axis: Axis, edge: f32, target: f32) -> bool {
    let mut min_e = 0.0_f32;
    let mut max_e = 1.0_f32;
    let mut any = false;
    let span = |z: &Zone| match axis {
        Axis::Vertical => (z.x, z.right()),
        Axis::Horizontal => (z.y, z.bottom()),
    };
    for z in orig {
        let (a, b) = span(z);
        if (b - edge).abs() <= EDGE_EPS { any = true; min_e = min_e.max(a + MIN_ZONE); }
        if (a - edge).abs() <= EDGE_EPS { any = true; max_e = max_e.min(b - MIN_ZONE); }
    }
    if !any { return false; }
    // 磁吸到工作区边缘、中线和其他仍固定的边。
    let mut guides = vec![0.0, 0.5, 1.0];
    for z in orig {
        let (a, b) = span(z);
        if (a - edge).abs() > EDGE_EPS { guides.push(a); }
        if (b - edge).abs() > EDGE_EPS { guides.push(b); }
    }
    let mut e = target;
    let mut best = SNAP_TOL;
    for g in guides {
        let d = (e - g).abs();
        if d < best { best = d; e = g; }
    }
    let e = e.clamp(min_e, max_e);
    for z in zones.iter_mut() {
        let (a, b) = span(z);
        let near_b = (b - edge).abs() <= EDGE_EPS;
        let near_a = (a - edge).abs() <= EDGE_EPS;
        match axis {
            Axis::Vertical if near_b && !near_a => *z = Zone::new(z.x, z.y, e - z.x, z.h),
            Axis::Vertical if near_a && !near_b => *z = Zone::new(e, z.y, b - e, z.h),
            Axis::Horizontal if near_b && !near_a => *z = Zone::new(z.x, z.y, z.w, e - z.y),
            Axis::Horizontal if near_a && !near_b => *z = Zone::new(z.x, e, z.w, b - e),
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::preset_layouts;

    fn work() -> [f32; 4] { [0.0, 25.0, 1000.0, 800.0] }

    fn point(z: Zone, nx: f32, ny: f32) -> (f32, f32) {
        let w = work();
        (w[0] + (z.x + z.w * nx) * w[2], w[1] + (z.y + z.h * ny) * w[3])
    }

    #[test]
    fn blank_builder_can_draw_zone_and_confirm_requires_one() {
        let mut st = EditState::new(0, &preset_layouts()[0], true);
        assert!(st.layout.zones.is_empty());
        assert!(!st.can_confirm());
        let (x0, y0) = (100.0, 125.0);
        let (x1, y1) = (500.0, 525.0);
        st.pointer_down(work(), x0, y0);
        st.pointer_move(work(), x1, y1);
        assert!(st.preview.is_some());
        st.pointer_up(work(), x1, y1, false);
        assert_eq!(st.layout.zones.len(), 1);
        assert!(st.can_confirm());
        let z = st.layout.zones[0];
        assert!((z.x - 0.1).abs() < 1e-3 && (z.y - 0.125).abs() < 1e-3, "{z:?}");
        assert!((z.w - 0.4).abs() < 1e-3 && (z.h - 0.5).abs() < 1e-3, "{z:?}");
        assert_eq!(st.selected, Some(0));
    }

    #[test]
    fn tiny_empty_drag_does_not_create_zone() {
        let mut st = EditState::new(0, &preset_layouts()[0], true);
        st.pointer_down(work(), 100.0, 100.0);
        st.pointer_up(work(), 104.0, 104.0, false);
        assert!(st.layout.zones.is_empty());
        assert!(st.preview.is_none());
    }

    #[test]
    fn dragging_shared_split_line_resizes_both_halves() {
        let mut st = EditState::new(0, &preset_layouts()[0], false);
        // 左右对半：中线在 x=0.5（叠加层本地 x=500, y=25+400=425）
        st.pointer_down(work(), 501.0, 425.0);
        st.pointer_move(work(), 601.0, 425.0);
        st.pointer_up(work(), 601.0, 425.0, false);
        let [a, b] = [st.layout.zones[0], st.layout.zones[1]];
        assert!((a.w - 0.6).abs() < 0.005, "left grows: {a:?}");
        assert!((b.x - 0.6).abs() < 0.005 && (b.w - 0.4).abs() < 0.005, "right follows: {b:?}");
        assert!((b.right() - 1.0).abs() < 0.003, "right outer edge fixed: {b:?}");
    }

    #[test]
    fn shared_split_line_stops_at_min_zone() {
        let mut st = EditState::new(0, &preset_layouts()[0], false);
        st.pointer_down(work(), 500.0, 425.0);
        st.pointer_move(work(), -2000.0, 425.0);
        let a = st.layout.zones[0];
        assert!((a.w - MIN_ZONE).abs() < 0.003, "clamped at MIN_ZONE: {a:?}");
        st.pointer_up(work(), -2000.0, 425.0, false);
    }

    #[test]
    fn dragging_zone_body_moves_it_with_snap_and_escape_restores() {
        let mut layout = preset_layouts()[0].clone();
        layout.zones = vec![Zone::new(0.0, 0.0, 0.4, 1.0)];
        let mut st = EditState::new(0, &layout, false);
        let (sx, sy) = point(st.layout.zones[0], 0.5, 0.5);
        st.pointer_down(work(), sx, sy);
        st.pointer_move(work(), sx + 190.0, sy); // +0.19 → 0.19，接近 0.2
        let moved = st.layout.zones[0];
        assert!(moved.x > 0.15, "moved right: {moved:?}");
        assert!((moved.w - 0.4).abs() < 1e-3);
        let before_cancel = st.layout.zones.clone();
        st.pointer_up(work(), sx + 190.0, sy, true);
        let zone = st.layout.zones[0];
        assert_eq!(zone, Zone::new(0.0, 0.0, 0.4, 1.0));
        assert_eq!(before_cancel.len(), 1);
    }

    #[test]
    fn split_and_remove_operate_on_selected_draft_zone() {
        let mut st = EditState::new(0, &preset_layouts()[0], false);
        st.selected = Some(1);
        assert!(st.split_selected(Axis::Horizontal));
        assert_eq!(st.layout.zones.len(), 3);
        assert_eq!(st.selected, Some(2));
        let z = st.layout.zones[2];
        assert!((z.x - 0.5).abs() < 1e-4 && (z.y - 0.5).abs() < 1e-4 && (z.w - 0.5).abs() < 1e-4 && (z.h - 0.5).abs() < 1e-4, "{z:?}");
        assert!(st.remove_selected());
        assert!(st.remove_selected());
        assert!(st.remove_selected());
        assert!(st.layout.zones.is_empty());
        assert_eq!(st.selected, None);
        assert!(!st.remove_selected());
    }

    #[test]
    fn corner_drag_resizes_zone_width_and_height_together() {
        let mut layout = preset_layouts()[0].clone();
        layout.zones = vec![Zone::new(0.0, 0.0, 0.5, 0.5)];
        let mut st = EditState::new(0, &layout, false);
        // 右下角 (500, 425)
        st.pointer_down(work(), 500.0, 425.0);
        st.pointer_move(work(), 600.0, 505.0);
        st.pointer_up(work(), 600.0, 505.0, false);
        let z = st.layout.zones[0];
        assert!((z.w - 0.6).abs() < 0.01 && (z.h - 0.6).abs() < 0.01, "{z:?}");
    }
}
