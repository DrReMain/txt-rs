use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, Window, div, prelude::*, px, relative,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::button::tool_button;
use crate::ui::overlay::OverlayView;

const OPEN_MS: u64 = 200;
// 两颗胶囊各自的进场 id：同一帧里两个元素共用 id 会互相干扰动画状态
const TOP_IN: &str = "reader-bar-top-in";
const TOP_OUT: &str = "reader-bar-top-out";
const BOTTOM_IN: &str = "reader-bar-bottom-in";
const BOTTOM_OUT: &str = "reader-bar-bottom-out";

// 胶囊距内容区上下边的高度。要小于阅读页的上下留白，
// 这样胶囊浮在留白里、不会盖住第一行或最后一行
const EDGE_INSET: f32 = 14.;
// 进度胶囊固定占窗口宽度的九成：宽度稳定，读者眼睛不用每次找它
const PROGRESS_PILL_RATIO: f32 = 0.9;

// 胶囊里能做的五件事。纸张与搜索本期只占位
pub enum ReaderBarEvent {
    Back,
    Directory,
    Paper,
    FontSize,
    Search,
}

// 阅读页的浮层：上面一颗放操作，下面一颗放"整本书读到哪了"。
// 默认都不出现，点正文中间热区才浮出来
pub struct ReaderBar {
    focus: FocusHandle,
    closing: bool,
    // 当前章标题与整本进度，由 Root 从阅读页取来喂进来
    title: String,
    percent: f32,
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
    pub fn new(title: String, percent: f32, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            closing: false,
            title,
            percent: percent.clamp(0., 1.),
        }
    }

    // 进度要跟着翻页实时变：Root 每翻一页就把新值推进来，胶囊自己不猜
    pub fn set_progress(&mut self, title: String, percent: f32, cx: &mut Context<Self>) {
        let percent = percent.clamp(0., 1.);
        if self.title == title && (self.percent - percent).abs() < 0.0005 {
            return;
        }
        self.title = title;
        self.percent = percent;
        cx.notify();
    }

    #[cfg(test)]
    pub fn percent(&self) -> f32 {
        self.percent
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

    // 下面那颗：当前章标题 + 进度条 + 百分比。宽度固定为窗口的九成
    fn progress_pill(&self, theme: &crate::theme::Theme) -> gpui::Stateful<gpui::Div> {
        let percent_text = format!("{:.0}%", self.percent * 100.);
        // 0% 时给一点点宽度，填充条不会缩没
        let filled = self.percent.max(0.001);

        div()
            .id("reader-bar-progress")
            .debug_selector(|| "reader-bar-progress".into())
            .occlude()
            .flex_none()
            .flex()
            // 上下结构：上一行是章标题，下一行是进度条 + 百分比
            .flex_col()
            .items_center()
            .gap(px(tokens::S3))
            .w(relative(PROGRESS_PILL_RATIO))
            .px(px(tokens::S7))
            .py(px(tokens::S5))
            .rounded(px(tokens::R_PILL))
            // 胶囊浮在纸上：用近乎不透明的深底压住正文，别让字透上来
            .bg(theme.bg)
            .border(px(1.))
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.text_muted)
            .child(
                // 章标题可能很长：单行截断，左右留出内边距再截
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(div().truncate().child(self.title.clone())),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::S3))
                    .child(
                        // 轨道自己画，填充按百分比取宽
                        div()
                            .flex_1()
                            .h(px(3.))
                            .rounded(px(2.))
                            .bg(theme.text_muted.opacity(0.35))
                            .child(
                                div()
                                    .w(relative(filled))
                                    .h_full()
                                    .rounded(px(2.))
                                    .bg(theme.text),
                            ),
                    )
                    .child(div().flex_none().text_color(theme.text).child(percent_text)),
            )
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
        let (top_id, bottom_id) = if reversed {
            (TOP_OUT, BOTTOM_OUT)
        } else {
            (TOP_IN, BOTTOM_IN)
        };
        let progress = move |delta: f32| if reversed { 1. - delta } else { delta };
        let top_progress = progress;
        let bottom_progress = progress;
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

        let top =
            div()
                .id("reader-bar")
                .debug_selector(|| "reader-bar".into())
                .occlude()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tokens::S2))
                .px(px(tokens::S3))
                .py(px(tokens::S2))
                .rounded(px(tokens::R_PILL))
                .bg(theme.bg)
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
                .child(
                    tool_button("reader-back", "返回").on_click(
                        cx.listener(|_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Back)),
                    ),
                )
                .child(tool_button("reader-directory", "目录").on_click(
                    cx.listener(|_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Directory)),
                ))
                .child(tool_button("reader-paper", "纸张").on_click(
                    cx.listener(|_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Paper)),
                ))
                .child(tool_button("reader-font", "字号").on_click(
                    cx.listener(|_this, _ev, _window, cx| cx.emit(ReaderBarEvent::FontSize)),
                ))
                .child(tool_button("reader-search", "搜索").on_click(
                    cx.listener(|_this, _ev, _window, cx| cx.emit(ReaderBarEvent::Search)),
                ));

        let bottom = self.progress_pill(theme);

        // 外层直接是 flex 的"上下贴边"容器：不给中间再套一层高度为 0 的 absolute，
        // 否则胶囊会从容器底边往下长，长到内容区外面去
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .py(px(EDGE_INSET))
            .font_family(FONT_FAMILY)
            .child(clear)
            .child(top.with_animation(top_id, anim.clone(), move |el, delta| {
                let t = top_progress(delta);
                // 从上方 12px 落下来，同时淡入
                el.opacity(t).mt(px(-12. * (1. - t)))
            }))
            .child(bottom.with_animation(bottom_id, anim, move |el, delta| {
                let t = bottom_progress(delta);
                // 从下方 12px 浮上来，同时淡入
                el.opacity(t).mb(px(-12. * (1. - t)))
            }))
    }
}
