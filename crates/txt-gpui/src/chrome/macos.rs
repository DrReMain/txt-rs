// macOS：灯是系统画的，我们只负责"让出一块地方 + 让那条地方能拖"。
// 注意 WindowControlArea 在 macOS 是空实现（gpui_macos/src/window.rs 的
// on_hit_test_window_control 什么都不做），所以这里必须用 start_window_move()。
// 反过来说，start_window_move() 在 macOS 是有实现的（AppKit 的 window drag），
// 它只在 Windows 上是空函数。

use gpui::{
    App, MouseButton, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, div, point, prelude::*, px,
};

use super::{brand, centered_bounds, min_size};

pub const TITLEBAR_H: f32 = 38.;

const TRAFFIC_LIGHT_INSET: f32 = 12. + 12. * 3. + 20. * 2. + 8.;

pub fn window_options(cx: &mut App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(centered_bounds(cx))),
        titlebar: Some(TitlebarOptions {
            title: Some("txt".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(12.))),
        }),
        window_min_size: Some(min_size()),
        // macOS 没有 Mica，对应的是 vibrancy（毛玻璃）
        window_background: WindowBackgroundAppearance::Blurred,
        ..Default::default()
    }
}

pub fn titlebar(_window: &Window) -> impl IntoElement {
    div()
        .id("titlebar")
        .h(px(TITLEBAR_H))
        .w_full()
        .flex()
        .items_center()
        // 左边这块不许放东西，留给红黄绿三个灯
        .pl(px(TRAFFIC_LIGHT_INSET))
        .pr(px(16.))
        .on_mouse_down(MouseButton::Left, |_ev, window, _cx| {
            // 双击最大化交给 AppKit 自己处理；如果实机上无效，
            // 再在这里按 ev.click_count == 2 调 window.zoom_window()
            window.start_window_move();
        })
        .child(brand())
}
