use gpui::{App, Bounds, Pixels, Size, div, img, prelude::*, px, size};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{titlebar, window_options};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{titlebar, window_options};

#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
pub use web::{titlebar, window_options};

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
