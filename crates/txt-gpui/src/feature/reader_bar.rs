use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::button::tool_button;
use crate::ui::overlay::OverlayView;

const OPEN_MS: u64 = 200;

// 胶囊里能做的四件事。纸张与搜索本期只占位
pub enum ReaderBarEvent {
    Back,
    Directory,
    Paper,
    Search,
}

// 阅读页的工具胶囊：默认不出现，点正文中间热区才浮出来
pub struct ReaderBar {
    focus: FocusHandle,
    closing: bool,
}

impl EventEmitter<ReaderBarEvent> for ReaderBar {}

// 请求关闭，落到 Root 手里决定怎么关
impl EventEmitter<DismissEvent> for ReaderBar {}

impl Focusable for ReaderBar {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ReaderBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            closing: false,
        }
    }

    fn animation(&self) -> (Animation, bool) {
        if self.closing {
            let anim =
                Animation::new(Duration::from_millis(Self::CLOSE_MS)).with_easing(gpui::quadratic);
            (anim, true)
        } else {
            let anim =
                Animation::new(Duration::from_millis(OPEN_MS)).with_easing(gpui::ease_in_out);
            (anim, false)
        }
    }
}

impl OverlayView for ReaderBar {
    const CLOSE_MS: u64 = 140;

    fn begin_close(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        cx.notify();
    }

    fn is_closing(&self) -> bool {
        self.closing
    }
}

impl Render for ReaderBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let (anim, reversed) = self.animation();
        let anim_id = if reversed {
            "reader-bar-out"
        } else {
            "reader-bar-in"
        };
        let progress = move |delta: f32| if reversed { 1. - delta } else { delta };
        let pill_progress = progress;
        let clear_progress = progress;
        let interactive = !self.closing;

        // 透明的整屏层：点空白处收起胶囊。不放底色，正文照常可见
        let mut clear = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .debug_selector(|| "reader-bar-clear".into());
        if interactive {
            // 关闭后再 occlude 会挡住下面正在使用的浮层（例如刚打开的目录），
            // 退场这一小段就让它彻底透明地让路
            clear = clear.occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
            );
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                clear.with_animation(anim_id, anim.clone(), move |el, delta| {
                    // 遮罩本身不可见，进度只是为了让退场动画有元素可驱动
                    el.opacity(clear_progress(delta))
                }),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(tokens::S9))
                    .child(
                        div()
                            .id("reader-bar")
                            .debug_selector(|| "reader-bar".into())
                            .occlude()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tokens::S2))
                            .px(px(tokens::S3))
                            .py(px(tokens::S2))
                            .rounded(px(tokens::R_PILL))
                            .bg(theme.surface_raised)
                            .border(px(1.))
                            .border_color(theme.border)
                            .shadow(vec![gpui::BoxShadow {
                                color: gpui::rgba(0x000000e6).into(),
                                offset: gpui::point(px(0.), px(8.)),
                                blur_radius: px(28.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            .track_focus(&self.focus)
                            .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, _window, cx| {
                                if ev.keystroke.key == "escape" {
                                    cx.emit(DismissEvent);
                                }
                            }))
                            .child(tool_button("reader-back", "返回").on_click(
                                cx.listener(|_this, _ev, _window, cx| {
                                    cx.emit(ReaderBarEvent::Back)
                                }),
                            ))
                            .child(
                                tool_button("reader-directory", "目录").on_click(cx.listener(
                                    |_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Directory),
                                )),
                            )
                            .child(tool_button("reader-paper", "纸张").on_click(cx.listener(
                                |_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Paper),
                            )))
                            .child(tool_button("reader-search", "搜索").on_click(cx.listener(
                                |_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Search),
                            )))
                            .with_animation(anim_id, anim, move |el, delta| {
                                let t = pill_progress(delta);
                                // 从下方 16px 浮上来，同时淡入
                                el.opacity(t).mb(px(-16. * (1. - t)))
                            }),
                    ),
            )
            .font_family(FONT_FAMILY)
    }
}
