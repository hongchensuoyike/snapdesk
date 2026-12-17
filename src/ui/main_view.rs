//! 主窗口视图：窄侧栏（策略列表 + 一行权限状态）+ 右侧大标题、只读预览与开关。

use rune::{Cx, El, col, el, row};

use crate::state::State;
use crate::ui::editor::editor_card;
use crate::ui::header::header;
use crate::ui::sidebar::sidebar;
use crate::ui::theme::Palette;

pub fn main_view(s: &State, _cx: &mut Cx<State>) -> El {
    let p = Palette::window();
    let main = col().key("main").grow(1.0).h_full().min_w(0.0).px(42.0).pt(40.0).pb(24.0)
        .child(header(s, &p))
        .child(el().h(28.0))
        .child(editor_card(s, &p))
        .child(el().grow(1.0));
    row().key("app").w_full().h_full().fill(p.bg).child(sidebar(s, &p)).child(main)
}
