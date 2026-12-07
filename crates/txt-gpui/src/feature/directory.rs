use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::overlay::OverlayView;

// 抽屉宽度。退场动画的位移也用它，改一处即可
const PANEL_W: f32 = 280.;
const OPEN_MS: u64 = 260;

// 浮层只表达"用户想去哪一章"，导航仍然交给持有它的 Root
pub enum DirectoryEvent {
    Jump(u32),
}

pub struct DirectoryView {
    chapter: u32,
    // 目录从数据层拿，浮层自己不编造章节
    toc: Vec<(u32, Option<String>)>,
    focus: FocusHandle,
    closing: bool,
}

impl EventEmitter<DirectoryEvent> for DirectoryView {}

// 请求关闭，不是命令：实际关不关由 Root 决定
impl EventEmitter<DismissEvent> for DirectoryView {}

impl Focusable for DirectoryView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DirectoryView {
    pub fn new(chapter: u32, toc: Vec<(u32, Option<String>)>, cx: &mut Context<Self>) -> Self {
        Self {
            chapter,
            toc,
            focus: cx.focus_handle(),
            closing: false,
        }
    }

    #[cfg(test)]
    pub fn entry_count(&self) -> usize {
        self.toc.len()
    }

    // 进场与退场共用一套插值：进场 0→1，退场 1→0
    fn animation(&self) -> (Animation, bool) {
        if self.closing {
            let anim =
                Animation::new(Duration::from_millis(Self::CLOSE_MS)).with_easing(gpui::quadratic);
            (anim, true)
        } else {
            // ease_in_out 让中段才走过大半，滑入的过程看得见
            let anim =
                Animation::new(Duration::from_millis(OPEN_MS)).with_easing(gpui::ease_in_out);
            (anim, false)
        }
    }
}

impl OverlayView for DirectoryView {
    const CLOSE_MS: u64 = 170;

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

impl Render for DirectoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let hover_fg = theme.text;

        let (anim, reversed) = self.animation();
        // 同一个 id 管一次动画的生命周期，进场退场要各用一个，否则进度会接上上一段
        let anim_id = if reversed {
            "directory-out"
        } else {
            "directory-in"
        };
        let progress = move |delta: f32| if reversed { 1. - delta } else { delta };
        let panel_progress = progress;
        let scrim_progress = progress;
        let scrim_color = theme.scrim;

        // 关闭动画期间不再响应点击，否则会在退场过程中反复触发关闭
        let interactive = !self.closing;

        let mut scrim = div()
            // 铺满内容区，盖在正文之上
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .debug_selector(|| "directory-scrim".into());
        if interactive {
            // 遮罩用 mouse_down 而不是 click：拖拽结束落在遮罩上不该关
            scrim = scrim.on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
            );
        }

        div()
            // 整层贴着 content 铺满，内部两块各自绝对定位
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                scrim.with_animation(anim_id, anim.clone(), move |el, delta| {
                    let t = scrim_progress(delta);
                    el.bg(scrim_color.opacity(t))
                }),
            )
            .child(
                div()
                    .absolute()
                    // left 由动画从 -PANEL_W 推到 0
                    .top_0()
                    .w(px(PANEL_W))
                    .h_full()
                    .debug_selector(|| "directory-panel".into())
                    .flex()
                    .flex_col()
                    .px(px(tokens::S4))
                    .py(px(tokens::S6))
                    .bg(theme.surface)
                    // 暗色下只靠 1px 描边分不清面板和正文，阴影让它真的浮起来
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::rgba(0x000000cc).into(),
                        offset: gpui::point(px(0.), px(0.)),
                        blur_radius: px(32.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .border_r(px(1.))
                    .border_color(theme.border)
                    // 点面板内部不算点外部；退场途中让路，别挡住下面刚打开的东西
                    .when(interactive, |el| el.occlude())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, _window, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.emit(DismissEvent);
                        }
                    }))
                    // 章节多到装不下时在这里滚，面板本身不动
                    .child(
                        div()
                            .id("chapter-list")
                            .debug_selector(|| "chapter-list".into())
                            .flex()
                            .flex_col()
                            .flex_1()
                            // flex 子项默认 min-height:auto，不压到 0 就滚不起来
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .children(self.toc.iter().map(|(number, title)| {
                                let number = *number;
                                let is_current = number == self.chapter;
                                // 没有标题的章（前言、分章失败）回落成章号，保证每条都可读
                                let label =
                                    title.clone().unwrap_or_else(|| format!("第 {number} 章"));
                                div()
                                    .id(gpui::ElementId::Name(format!("chapter-{number}").into()))
                                    .debug_selector(move || format!("chapter-{number}"))
                                    .w_full()
                                    .min_w(px(0.))
                                    .cursor_pointer()
                                    .px(px(tokens::S5))
                                    .py(px(tokens::S3))
                                    .rounded(px(tokens::R_SM))
                                    .text_sm()
                                    .when(is_current, |el| el.bg(theme.surface_raised))
                                    .text_color(if is_current {
                                        theme.text
                                    } else {
                                        theme.text_muted
                                    })
                                    .when(!is_current, |el| {
                                        el.hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                                    })
                                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                        cx.emit(DirectoryEvent::Jump(number));
                                    }))
                                    // 标题超长时省略，别把面板撑宽
                                    .child(div().truncate().child(label))
                            })),
                    )
                    .with_animation(anim_id, anim, move |el, delta| {
                        let t = panel_progress(delta);
                        el.left(px(-PANEL_W + PANEL_W * t))
                    }),
            )
            .font_family(FONT_FAMILY)
    }
}
