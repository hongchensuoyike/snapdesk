//! 主窗口视图：窄侧栏（策略列表 + 一行权限状态）+ 右侧当前策略工作台。

use rune::{Cx, El, col, el, row};

use crate::state::State;
use crate::ui::header::header;
use crate::ui::sidebar::sidebar;
use crate::ui::theme::Palette;
use crate::ui::workbench::{edit_cta, snap_guide};

pub fn main_view(s: &State, _cx: &mut Cx<State>) -> El {
    let p = Palette::window();
    let main = col().key("main").grow(1.0).h_full().min_w(0.0).px(40.0).pt(44.0).pb(24.0)
        .child(header(s, &p))
        .child(el().h(18.0))
        .child(edit_cta(s, &p))
        .child(el().h(16.0))
        .child(snap_guide(s, &p))
        .child(el().grow(1.0));
    row().key("app").w_full().h_full().fill(p.bg).child(sidebar(s, &p)).child(main)
}
