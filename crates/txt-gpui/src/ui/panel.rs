use gpui::{
    BoxShadow, Context, DismissEvent, Div, EventEmitter, FocusHandle, KeyDownEvent, MouseButton,
    Stateful, div, prelude::*, px, rgba,
};

use crate::theme::{self, tokens};

// 浮层面板的共同骨架：实底、圆角、淡描边、投影、Esc 关闭、登记焦点。
// 四个浮层的这五件事完全一样，只有内容和尺寸不同
pub fn floating_panel<T>(
    id: &'static str,
    focus: &FocusHandle,
    cx: &mut Context<T>,
) -> Stateful<Div>
where
    T: EventEmitter<DismissEvent> + 'static,
{
    panel_surface(div().id(id).debug_selector(move || id.to_string()))
        .track_focus(focus)
        .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, _window, cx| {
            if ev.keystroke.key == "escape" {
                cx.emit(DismissEvent);
            }
        }))
}

// 只负责外观。尺寸、内外边距、内容由调用方给
pub fn panel_surface(el: Stateful<Div>) -> Stateful<Div> {
    let theme = theme::shell();

    el.occlude()
        .rounded(px(tokens::R_LG))
        .bg(theme.surface)
        .border(px(1.))
        .border_color(theme.border)
        .shadow(vec![shadow()])
}

// 一个柔和但明确的投影。三处面板共用同一个，浮起来的高度才一致
pub fn shadow() -> BoxShadow {
    BoxShadow {
        color: rgba(0x000000e6).into(),
        offset: gpui::point(px(0.), px(8.)),
        blur_radius: px(28.),
        spread_radius: px(0.),
        inset: false,
    }
}

// 整屏遮罩：压暗下层，点一下关闭。
// `interactive` 为假时（正在退场）不 occlude，把点击让给下面的东西
pub fn scrim<T>(id: &'static str, interactive: bool, cx: &mut Context<T>) -> Stateful<Div>
where
    T: EventEmitter<DismissEvent> + 'static,
{
    let el = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .absolute()
        .top_0()
        .left_0()
        .size_full();

    if interactive {
        el.occlude().on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
        )
    } else {
        el
    }
}

// 遮罩的底色。单独给一个函数，是为了让"遮罩有多黑"只有一个数
pub fn scrim_color() -> gpui::Hsla {
    theme::shell().scrim
}
