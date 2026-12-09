#[allow(dead_code)]
mod macos;
#[allow(dead_code)]
mod web;
#[allow(dead_code)]
mod windows;

#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use self::web as platform;
#[cfg(target_os = "windows")]
use self::windows as platform;

use gpui::{AnyElement, Context, Pixels, Render, Window, div, prelude::*, px};

pub const HEIGHT_WINDOWS: f32 = 40.;
pub const HEIGHT_MACOS: f32 = 38.;

pub struct TitleBar {
    /// macOS 专用：按下后先置位，真正 `start_window_move()` 推迟到第一次移动
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) should_move: bool,
}

impl TitleBar {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self { should_move: false }
    }

    /// 三端统一的标题栏高度出口。web 是 0 —— 浏览器自己有标签页。
    pub fn height(_window: &Window) -> Pixels {
        if cfg!(target_family = "wasm") {
            px(0.)
        } else if cfg!(target_os = "macos") {
            px(HEIGHT_MACOS)
        } else {
            px(HEIGHT_WINDOWS)
        }
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let element: AnyElement = platform::render(self, window, cx);
        div().w_full().child(element)
    }
}
