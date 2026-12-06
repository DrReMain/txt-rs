use gpui::{Div, SharedString, Stateful, div, prelude::*, px};

use crate::theme::{self, tokens};

// 工具条与胶囊里共用的小按钮：只给样式和 id，点击行为交给调用方挂。
// id 同时用作命中测试锚点，所以取 &'static str
pub fn tool_button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    let theme = theme::shell();
    let label: SharedString = label.into();

    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_none()
        .cursor_pointer()
        .px(px(tokens::S6))
        .py(px(tokens::S3))
        .rounded(px(tokens::R_PILL))
        .text_sm()
        .text_color(theme.text_muted)
        .hover(move |style| style.bg(theme.surface_raised).text_color(theme.text))
        .child(label)
}
