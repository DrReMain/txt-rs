// Web：浏览器自带标签页和地址栏，窗口行为（拖动、最小化、关闭）全归浏览器。
// gpui_web 的 start_window_move 是空实现、on_hit_test_window_control 也没有触发点，
// 所以这里既不能拖也不需要拖——标题栏这一层直接不占高度。

use gpui::{App, Window, WindowBounds, WindowOptions, div, prelude::*, px};

use super::{centered_bounds, min_size};

pub fn window_options(cx: &mut App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(centered_bounds(cx))),
        window_min_size: Some(min_size()),
        // 不设 titlebar，也不设 window_background：画布由浏览器决定
        ..Default::default()
    }
}

pub fn titlebar(_window: &Window) -> impl IntoElement {
    // 占 0 高度，让 Root 的 flex_col 结构在三个平台保持一致
    div().h(px(0.)).w_full()
}
