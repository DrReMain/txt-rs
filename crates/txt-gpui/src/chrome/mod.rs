// 外壳与内容的分工，三端一致，改任何一端都不能破坏它：
//   外壳（标题栏 / 侧栏 / 设置）  —— 可以透出系统材质，颜色随桌面浮动
//   内容（书库网格 / 阅读区）    —— 必须铺 theme.bg 实色，否则对比度不可控
//
//   端点      外壳材质                          标题栏            拖动方式
//   Windows   MicaAltBackdrop                  自绘 40px         WindowControlArea::Drag（系统接管）
//   macOS     Blurred(vibrancy)                自绘 38px         start_window_move()（AppKit）
//   Web       无（canvas 由页面决定）          0 高度            浏览器负责
//
// 颜色一律来自 crate::theme，三端都不写 hex。

use gpui::{App, Bounds, Pixels, Size, div, img, prelude::*, px, size};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{TITLEBAR_H, titlebar, window_options};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{TITLEBAR_H, titlebar, window_options};

#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
pub use web::{TITLEBAR_H, titlebar, window_options};

#[cfg(target_os = "macos")]
pub(crate) fn install_app_menu(cx: &mut App) {
    // macOS 要在这里注册应用菜单，否则左上角没有应用名、Cmd+Q 无效；
    // 其他平台是空实现
    macos::install_app_menu(cx);
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn install_app_menu(_cx: &mut App) {}

const WINDOW_W: f32 = 1280.;
const WINDOW_H: f32 = 720.;
const MIN_W: f32 = 720.;
const MIN_H: f32 = 480.;

#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) fn brand() -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .child(img("logo/txt-logo-64.png").h(px(26.)))
}

pub(crate) fn centered_bounds(cx: &mut App) -> Bounds<Pixels> {
    Bounds::centered(None, size(px(WINDOW_W), px(WINDOW_H)), cx)
}

pub(crate) fn min_size() -> Size<Pixels> {
    size(px(MIN_W), px(MIN_H))
}
