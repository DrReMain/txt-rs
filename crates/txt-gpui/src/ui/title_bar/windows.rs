//! Windows：自绘标题栏 + 系统接管窗口行为。
//!
//! 关键在 `WindowControlArea` —— 它让 WM_NCHITTEST 回答 HTCAPTION / HTMINBUTTON 等，
//! 拖动、双击最大化、Win11 贴靠布局全部由系统完成，不需要自己模拟。
//!
//! 按钮用系统图标字体（zed 同款做法），而不是 4 个 svg：
//! 字形天然跟 DPI 缩放，颜色靠 `text_color` 继承，不用再给每个 svg 单独着色、
//! 也不用 `group_hover` 反向监听父级。

use gpui::{AnyElement, Context, Rgba, Window, WindowControlArea, div, img, prelude::*, px, rgb};

use crate::assets::logo;

use crate::ui::theme::ThemeState;

const BTN_W: f32 = 46.;
const BTN_GLYPH_SIZE: f32 = 10.;

pub fn render(
    _bar: &mut super::TitleBar,
    window: &mut Window,
    cx: &mut Context<super::TitleBar>,
) -> AnyElement {
    let theme = ThemeState::current(cx);

    div()
        .id("titlebar")
        .h(px(super::HEIGHT_WINDOWS))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .pl(px(16.))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .window_control_area(WindowControlArea::Drag)
        .child(brand())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h_full()
                .w(px(BTN_W * 3.))
                .child(caption_button(
                    "win-min",
                    "\u{e921}",
                    WindowControlArea::Min,
                    window.is_minimizable(),
                    theme,
                ))
                .child(caption_button(
                    "win-max",
                    // 窗口尺寸变化本身会触发重绘，直接问平台状态就够
                    if window.is_maximized() {
                        "\u{e923}"
                    } else {
                        "\u{e922}"
                    },
                    WindowControlArea::Max,
                    window.is_resizable(),
                    theme,
                ))
                .child(caption_button(
                    "win-close",
                    "\u{e8bb}",
                    WindowControlArea::Close,
                    true,
                    theme,
                )),
        )
        .into_any_element()
}

fn brand() -> AnyElement {
    div()
        .flex()
        .items_center()
        .child(img(logo::MARK_64).h(px(26.)))
        .into_any_element()
}

fn caption_button(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    enabled: bool,
    theme: crate::ui::theme::Theme,
) -> AnyElement {
    let hover_bg: Rgba = if matches!(area, WindowControlArea::Close) {
        rgb(0xe8112a)
    } else {
        theme.surface_elevated
    };
    let hover_fg: Rgba = if matches!(area, WindowControlArea::Close) {
        rgb(0xffffff)
    } else {
        theme.text
    };

    div()
        .id(id)
        .occlude()
        .flex_none()
        .w(px(BTN_W))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(BTN_GLYPH_SIZE))
        .text_color(if enabled {
            theme.text_muted
        } else {
            theme.border
        })
        .when(enabled, move |this| {
            this.hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                .active(move |style| style.bg(hover_bg).text_color(hover_fg))
                .window_control_area(area)
        })
        .child(glyph)
        .into_any_element()
}
