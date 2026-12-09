//! macOS：红黄绿三个灯是系统画的，我们只负责「让出一块地方 + 让那条地方能拖」。
//!
//! 两个坑（都是 zed 踩过的）：
//! 1. `WindowControlArea` 在 macOS 是空实现，必须用 `start_window_move()`；
//! 2. **不能**在 `on_mouse_down` 里直接调 `start_window_move()` —— 那会让双击
//!    最大化失效。正确顺序是：down 置标志 → move 时才真正开始拖 → 双击走
//!    `window.titlebar_double_click()`。

use gpui::{AnyElement, Context, MouseButton, Window, div, img, prelude::*, px};

use crate::assets::logo;

use crate::ui::theme::ThemeState;

/// 红黄绿三个灯占的宽度：左边距 12 + (12*3 个灯) + 间距 20*2 + 尾巴 8
const TRAFFIC_LIGHT_INSET: f32 = 12. + 12. * 3. + 20. * 2. + 8.;

pub fn render(
    _bar: &mut super::TitleBar,
    _window: &mut Window,
    cx: &mut Context<super::TitleBar>,
) -> AnyElement {
    let theme = ThemeState::current(cx);

    div()
        .id("titlebar")
        .h(px(super::HEIGHT_MACOS))
        .w_full()
        .flex()
        .items_center()
        // 左边这块不许放东西，留给三个灯
        .pl(px(TRAFFIC_LIGHT_INSET))
        .pr(px(16.))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|bar, _event, _window, _cx| {
                bar.should_move = true;
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|bar, _event, _window, _cx| {
                bar.should_move = false;
            }),
        )
        .on_mouse_move(cx.listener(|bar, _event, window, _cx| {
            if bar.should_move {
                bar.should_move = false;
                window.start_window_move();
            }
        }))
        .on_click(cx.listener(|_bar, event: &gpui::ClickEvent, window, _cx| {
            if event.click_count() == 2 {
                window.titlebar_double_click();
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .child(img(logo::MARK_64).h(px(24.))),
        )
        .into_any_element()
}
