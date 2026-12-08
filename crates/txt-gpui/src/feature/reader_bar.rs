use gpui::{
    App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*, px,
    relative,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::button::tool_button;
use crate::ui::motion::{self, Phase, Slide};
use crate::ui::overlay::OverlayView;
use crate::ui::panel;

const EDGE_INSET: f32 = 14.;
// 下面那颗进度胶囊占窗口宽度的九成：够稳，又不至于看起来像一条横幅
const PROGRESS_PILL_RATIO: f32 = 0.9;

pub enum ReaderBarEvent {
    Back,
    Directory,
    Paper,
    FontSize,
    Search,
}

// 阅读页的两颗胶囊。
// 上：返回 / 目录 / 纸张 / 字号 / 搜索；下：当前章标题 + 整本进度。
// 进度不由胶囊自己算，Root 从阅读页取来再推给它
pub struct ReaderBar {
    title: String,
    percent: f32,
    focus: FocusHandle,
    closing: bool,
}

impl EventEmitter<ReaderBarEvent> for ReaderBar {}
impl EventEmitter<DismissEvent> for ReaderBar {}

impl Focusable for ReaderBar {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ReaderBar {
    pub fn new(title: String, percent: f32, cx: &mut Context<Self>) -> Self {
        Self {
            title,
            percent,
            focus: cx.focus_handle(),
            closing: false,
        }
    }

    // gpui 没有数据绑定：翻页/改字号之后由 Root 显式推一次
    pub fn set_progress(&mut self, title: String, percent: f32, cx: &mut Context<Self>) {
        if self.title == title && (self.percent - percent).abs() < 1e-6 {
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
}

impl OverlayView for ReaderBar {
    const OPEN_MS: u64 = 200;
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
        let phase = if self.closing {
            Phase::Closing
        } else {
            Phase::Opening
        };
        let anim = motion::animation::<Self>(phase);
        let interactive = !self.closing;

        // 上面那颗：一条工具条。按钮排成一行，窄窗口也不会换行
        let top = panel::floating_panel("reader-bar", &self.focus, cx)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::S2))
            .px(px(tokens::S3))
            .py(px(tokens::S2))
            .font_family(FONT_FAMILY)
            .child(tool_button("reader-back", "返回").on_click(cx.listener(
                |_this, _ev, _w, cx| {
                    cx.emit(ReaderBarEvent::Back);
                },
            )))
            .child(
                tool_button("reader-directory", "目录").on_click(cx.listener(
                    |_this, _ev, _w, cx| {
                        cx.emit(ReaderBarEvent::Directory);
                    },
                )),
            )
            .child(tool_button("reader-paper", "纸张").on_click(cx.listener(
                |_this, _ev, _w, cx| {
                    cx.emit(ReaderBarEvent::Paper);
                },
            )))
            .child(tool_button("reader-font", "字号").on_click(cx.listener(
                |_this, _ev, _w, cx| {
                    cx.emit(ReaderBarEvent::FontSize);
                },
            )))
            .child(tool_button("reader-search", "搜索").on_click(cx.listener(
                |_this, _ev, _w, cx| {
                    cx.emit(ReaderBarEvent::Search);
                },
            )));

        // 下面那颗：标题在上、进度在下，占九成宽度
        let percent_text = format!("{:.0}%", (self.percent * 100.).round());
        let bottom = div()
            .id("reader-bar-progress")
            .debug_selector(|| "reader-bar-progress".into())
            .occlude()
            .w(relative(PROGRESS_PILL_RATIO))
            .flex()
            .flex_col()
            .gap(px(tokens::S3))
            .pt(px(tokens::S5))
            .pb(px(tokens::S5))
            .px(px(tokens::S7))
            .rounded(px(tokens::R_LG))
            .bg(theme.surface)
            .border(px(1.))
            .border_color(theme.border)
            .shadow(vec![panel::shadow()])
            .font_family(FONT_FAMILY)
            .child(
                div()
                    .w_full()
                    .text_sm()
                    .text_color(theme.text)
                    // 章标题可能很长：一行放不下就省略，别把胶囊撑歪
                    .truncate()
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(tokens::S4))
                    .child(
                        div()
                            .flex_1()
                            .h(px(3.))
                            .rounded(px(2.))
                            .bg(theme.text_muted.opacity(0.24))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(self.percent.clamp(0., 1.)))
                                    .rounded(px(2.))
                                    .bg(theme.accent),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(percent_text),
                    ),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(motion::fade(
                panel::scrim("reader-bar-clear", interactive, cx),
                "reader-bar-fade",
                anim.clone(),
                phase,
            ))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pt(px(EDGE_INSET))
                    .child(motion::fade_slide(
                        top,
                        "reader-bar-top",
                        anim.clone(),
                        phase,
                        Slide::Down,
                        tokens::S6,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(EDGE_INSET))
                    .child(motion::fade_slide(
                        bottom,
                        "reader-bar-bottom",
                        anim,
                        phase,
                        Slide::Up,
                        tokens::S6,
                    )),
            )
    }
}
