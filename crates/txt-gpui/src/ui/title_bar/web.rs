//! Web：浏览器自带标签页和地址栏，窗口行为（拖动、最小化、关闭）全归浏览器。
//!
//! gpui_web 的 `start_window_move` 是空实现，也没有 `on_hit_test_window_control`
//! 的触发点，所以这里既不能拖也不需要拖 —— 高度给 0，让 Root 的 flex_col
//! 在三端保持同一个结构。

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

pub fn render(
    _bar: &mut super::TitleBar,
    _window: &mut Window,
    _cx: &mut Context<super::TitleBar>,
) -> AnyElement {
    div().h(px(0.)).w_full().into_any_element()
}
