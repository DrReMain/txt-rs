use gpui::{
    App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::route::BookId;
use crate::theme::{self, tokens};

// 浮层只表达"用户想去哪一章"，导航仍然交给持有它的 Root
pub enum DirectoryEvent {
    Jump(usize),
}

pub struct DirectoryView {
    book: BookId,
    chapter: usize,
    chapters: Vec<usize>,
    focus: FocusHandle,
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
    pub fn new(book: BookId, chapter: usize, cx: &mut Context<Self>) -> Self {
        Self {
            book,
            chapter,
            // L09 之前章节目录用序号占位
            chapters: (0..12).collect(),
            focus: cx.focus_handle(),
        }
    }
}

impl Render for DirectoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let hover_fg = theme.text;

        div()
            // 铺满内容区，盖在正文之上
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .debug_selector(|| "directory-scrim".into())
            .bg(theme.scrim)
            // 遮罩用 mouse_down 而不是 click：拖拽结束落在遮罩上不该关
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(280.))
                    .h_full()
                    .debug_selector(|| "directory-panel".into())
                    .flex()
                    .flex_col()
                    .gap(px(tokens::S4))
                    .px(px(tokens::S6))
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
                    // 点面板内部不算点外部
                    .occlude()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, _window, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.emit(DismissEvent);
                        }
                    }))
                    .child(div().text_xl().child(format!("目录 · 书 {}", self.book.0)))
                    .child(div().flex().flex_col().gap(px(tokens::S1)).children(
                        self.chapters.iter().map(|chapter| {
                            let chapter = *chapter;
                            let is_current = chapter == self.chapter;
                            div()
                                .id(gpui::ElementId::Name(format!("chapter-{chapter}").into()))
                                .debug_selector(move || format!("chapter-{chapter}"))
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
                                    cx.emit(DirectoryEvent::Jump(chapter));
                                }))
                                .child(format!("第 {} 章", chapter + 1))
                        }),
                    )),
            )
            .font_family(FONT_FAMILY)
    }
}
