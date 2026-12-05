// Windows：自绘标题栏 + 系统接管窗口行为。
// 关键在 WindowControlArea —— 它让 WM_NCHITTEST 回答 HTCAPTION / HTMINBUTTON 等，
// 拖动、双击最大化、Win11 贴靠布局都由系统完成，不需要自己模拟。

use gpui::{
    AnyElement, App, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowControlArea, WindowOptions, div, prelude::*, px, svg,
};

use crate::theme::{self, Theme};

use super::{brand, centered_bounds, min_size};

pub const TITLEBAR_H: f32 = 40.;
const BTN_W: f32 = 46.;
const ICON: f32 = 11.;

pub fn window_options(cx: &mut App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(centered_bounds(cx))),
        titlebar: Some(TitlebarOptions {
            title: Some("txt".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(min_size()),
        window_background: WindowBackgroundAppearance::MicaAltBackdrop,
        ..Default::default()
    }
}

pub fn titlebar(window: &Window) -> AnyElement {
    let theme = theme::shell();

    div()
        .id("titlebar")
        .debug_selector(|| "titlebar".into())
        .h(px(TITLEBAR_H))
        .w_full()
        .flex()
        .items_center()
        .pl(px(16.))
        .child(div().flex().flex_none().items_center().child(brand()))
        .child(
            div()
                .id("titlebar-drag")
                .debug_selector(|| "titlebar-drag".into())
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h_full()
                .w(px(BTN_W * 3.))
                .child(caption_button(
                    "win-min",
                    "icons/minus.svg",
                    WindowControlArea::Min,
                    false,
                    theme,
                ))
                .child(caption_button(
                    "win-max",
                    // 窗口尺寸变化本身就会触发重绘，所以直接问平台状态就够
                    if window.is_maximized() {
                        "icons/restore.svg"
                    } else {
                        "icons/square.svg"
                    },
                    WindowControlArea::Max,
                    false,
                    theme,
                ))
                .child(caption_button(
                    "win-close",
                    "icons/x.svg",
                    WindowControlArea::Close,
                    true,
                    theme,
                )),
        )
        .into_any_element()
}

fn caption_button(
    id: &'static str,
    icon: &'static str,
    area: WindowControlArea,
    danger: bool,
    theme: &Theme,
) -> impl IntoElement {
    let fg = theme.text_muted;
    let (hover_bg, active_bg, hover_fg) = if danger {
        (theme.danger, theme.danger_pressed, theme.text_on_accent)
    } else {
        (theme.surface, theme.surface_raised, theme.text)
    };

    div()
        .group(id)
        .id(id)
        .debug_selector(move || id.into())
        .occlude()
        .flex_none()
        .w(px(BTN_W))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(fg)
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .active(move |s| s.bg(active_bg).text_color(hover_fg))
        .window_control_area(area)
        // svg 的着色不走样式继承，必须在自己身上给 text_color；
        // hover 变白靠 group_hover 反向监听父级
        .child(
            svg()
                .path(icon)
                .size(px(ICON))
                .text_color(fg)
                .group_hover(id, move |s| s.text_color(hover_fg)),
        )
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, VisualTestContext, div, px, size};

    use super::*;

    struct TitlebarOnly;

    impl Render for TitlebarOnly {
        fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(titlebar(window))
        }
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() <= 1.0,
            "expected {expected}, got {actual}"
        );
    }

    // 标题栏里三个按钮的位置与尺寸是设计稿定死的外壳参数：
    // 46 宽、40 高、从右边缘起依次 close / max / min。
    #[gpui::test]
    fn caption_buttons_are_pinned_to_the_right_edge(cx: &mut TestAppContext) {
        const W: f32 = 1280.;
        let handle = cx.open_window(size(px(W), px(720.)), |_window, _cx| TitlebarOnly);
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        let titlebar = cx.debug_bounds("titlebar").expect("titlebar not drawn");
        assert_close(titlebar.size.height.into(), TITLEBAR_H);

        let close = cx.debug_bounds("win-close").expect("close button missing");
        let max = cx.debug_bounds("win-max").expect("max button missing");
        let min = cx.debug_bounds("win-min").expect("min button missing");

        for (name, bounds) in [("min", min), ("max", max), ("close", close)] {
            assert_close(bounds.size.width.into(), BTN_W);
            assert_close(bounds.size.height.into(), TITLEBAR_H);
            assert_close(bounds.origin.y.into(), 0.);
            assert!(f32::from(bounds.size.width) > 0., "{name} collapsed");
        }

        // 从右往左排：close 贴右边缘
        assert_close(
            (close.origin.x + close.size.width).into(),
            f32::from(titlebar.origin.x) + W,
        );
        assert!(min.origin.x < max.origin.x && max.origin.x < close.origin.x);
    }

    // 可拖区必须存在且够宽，否则窗口只能靠系统其他区域拖
    #[gpui::test]
    fn drag_area_spans_the_gap_between_brand_and_buttons(cx: &mut TestAppContext) {
        let handle = cx.open_window(size(px(1280.), px(720.)), |_window, _cx| TitlebarOnly);
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        let drag = cx.debug_bounds("titlebar-drag").expect("drag area missing");
        let min = cx.debug_bounds("win-min").expect("min button missing");

        assert!(f32::from(drag.size.width) > 1000., "可拖区太窄");
        assert_close(drag.size.height.into(), TITLEBAR_H);
        assert_close(
            (drag.origin.x + drag.size.width).into(),
            f32::from(min.origin.x),
        );
    }
}
