//! 窗口选项。三端的差异集中在这一个函数里，调用方（app / demos）都不用写 cfg。

use gpui::{App, Bounds, Pixels, Size, WindowBounds, WindowOptions, px, size};

pub const DEFAULT_W: f32 = 1280.;
pub const DEFAULT_H: f32 = 720.;
pub const MIN_W: f32 = 720.;
pub const MIN_H: f32 = 480.;

pub fn min_size() -> Size<Pixels> {
    size(px(MIN_W), px(MIN_H))
}

pub fn options(cx: &mut App, title: &str) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(DEFAULT_W), px(DEFAULT_H)), cx);

    // web 分支只需要前两个字段，`mut` 只在桌面端用得上；allow 是为了避免 wasm 编译刷警告
    #[allow(unused_mut)]
    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(min_size()),
        ..Default::default()
    };

    // web：窗口行为（拖动/最小化/关闭）全归浏览器，不设 titlebar 也不设底色，
    // 画布交给 index.html 的 CSS 决定。
    #[cfg(target_family = "wasm")]
    {
        let _ = title;
    }

    // 桌面：透明标题栏由我们自己画。
    #[cfg(not(target_family = "wasm"))]
    {
        options.titlebar = Some(gpui::TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..Default::default()
        });
    }

    // macOS：灯是系统画的，但位置要我们给；背景走 vibrancy。
    #[cfg(target_os = "macos")]
    {
        options.titlebar = Some(gpui::TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui::point(px(12.), px(12.))),
            ..Default::default()
        });
        options.window_background = gpui::WindowBackgroundAppearance::Blurred;
    }

    // Windows：Mica 只作用于窗口外壳，内容区必须自己给实色底。
    #[cfg(target_os = "windows")]
    {
        options.window_background = gpui::WindowBackgroundAppearance::MicaAltBackdrop;
    }

    options
}
