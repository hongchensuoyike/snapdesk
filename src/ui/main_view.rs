//! 主窗口视图：左侧策略栏 + 右侧编辑器。

use rune::{Cx, El, col, el, row};

use crate::state::State;
use crate::ui::editor::{editor_card, status_row, toolbar};
use crate::ui::header::header;
use crate::ui::sidebar::sidebar;
use crate::ui::theme::Palette;

pub fn main_view(s: &State, _cx: &mut Cx<State>) -> El {
    let p = Palette::dark();
    let main = col().key("main").grow(1.0).h_full().min_w(0.0).padding(24.0).gap(14.0)
        .child(header(s, &p))
        .child(editor_card(s, &p))
        .child(toolbar(s, &p))
        .child(el().grow(1.0))
        .child(status_row(s, &p));
    row().key("app").w_full().h_full().fill(p.bg).child(sidebar(s, &p)).child(main)
}
