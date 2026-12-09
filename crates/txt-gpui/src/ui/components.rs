use gpui::{Div, ElementId, SharedString, Stateful, div, prelude::*, px};

use crate::ui::theme::Theme;

/// 返回 `Stateful<Div>`（因为带 `id`，才挂得住 hover/click 状态）。
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(12.))
        .rounded_md()
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border)
        .text_color(theme.text)
        .hover(move |style| style.bg(theme.accent).text_color(theme.on_accent))
        .child(label.into())
}
