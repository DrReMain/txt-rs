mod metrics;

pub use metrics::{
    BOTTOM_PAD, CARD_H, CARD_W, COVER_H, GAP, HEADER_H, META_GAP, META_H, PAD_TOP, TITLE_H,
    TITLE_LINE, TITLE_LINES, size_of,
};

use gpui::{Context, ElementId, EventEmitter, ScrollHandle, Window, div, prelude::*, px};
use txt_core::{BookEntry, BookId};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};

use self::metrics::PAD_X;

// 书库里一本书：账目 + 可选的阅读进度（进度来自会话层，没有就是"未读"）
#[derive(Clone, Debug)]
pub struct ShelfBook {
    pub entry: BookEntry,
    pub percent: Option<f32>,
}

impl ShelfBook {
    pub fn new(entry: BookEntry, percent: Option<f32>) -> Self {
        Self { entry, percent }
    }
}

// 书库顶部那条一次性回执：导入成功/失败都从这里冒出来一句话。
// 它不弹窗、不占位，只挂在顶栏中间，下一次导入就被替换掉
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Error(String),
}

impl Notice {
    pub fn info(text: impl Into<String>) -> Self {
        Self::Info(text.into())
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::Error(text.into())
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Info(text) | Self::Error(text) => text,
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

// 书库只负责"用户点了哪本书 / 点了导入"，不关心导航怎么走
pub enum ShelfEvent {
    Open(BookId),
    Import,
}

// 滚动交给 gpui 自己的滚动容器：`overflow_y_scroll` + `track_scroll`。
// 它把偏移量在 prepaint 时平移到子树上（`window.with_element_offset`），
// 不重建元素树，所以滚轮是"改数字"，不是"重排整页"。
// 自己画滚动条 + 自己算滑块位置，每动一像素就要 notify 一次整树重排，那才是卡顿的来源
pub struct ShelfView {
    books: Vec<ShelfBook>,
    scroll: ScrollHandle,
    notice: Option<Notice>,
}

impl EventEmitter<ShelfEvent> for ShelfView {}

impl ShelfView {
    pub fn new(books: Vec<ShelfBook>, _cx: &mut Context<Self>) -> Self {
        Self {
            books,
            scroll: ScrollHandle::new(),
            notice: None,
        }
    }

    // 回书库时进度可能变了：只换数据，滚动位置不动
    pub fn set_books(&mut self, books: Vec<ShelfBook>, cx: &mut Context<Self>) {
        self.books = books;
        cx.notify();
    }

    // 导入回执：只说一句话，不改变布局（顶栏中间那一格）
    pub fn set_notice(&mut self, notice: Notice, cx: &mut Context<Self>) {
        self.notice = Some(notice);
        cx.notify();
    }

    pub fn clear_notice(&mut self, cx: &mut Context<Self>) {
        if self.notice.is_none() {
            return;
        }
        self.notice = None;
        cx.notify();
    }

    #[cfg(test)]
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    #[cfg(test)]
    pub fn book_count(&self) -> usize {
        self.books.len()
    }

    #[cfg(test)]
    pub fn scroll(&self) -> f32 {
        // 偏移是"子树上移了多少"，记为负数；对外的语义是"已经滚下去多少"
        -f32::from(self.scroll.offset().y)
    }

    #[cfg(test)]
    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    fn progress_label(&self, book: &ShelfBook) -> String {
        match book.percent {
            Some(percent) => format!("{:.0}%", (percent * 100.).round()),
            None => "未读".to_owned(),
        }
    }
}

impl Render for ShelfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = theme::shell();
        let hover_bg = shell.surface_raised;
        let muted = shell.text_muted;
        let accent = shell.accent;

        let header = div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(PAD_X))
            .debug_selector(|| "shelf-header".into())
            .child(
                div()
                    .flex_none()
                    .text_2xl()
                    .text_color(shell.text)
                    .child("书库"),
            )
            // 中间那格只放回执：没有回执时它是空的，顶栏高度不变
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(tokens::S6))
                    .flex()
                    .justify_end()
                    .text_sm()
                    .text_ellipsis()
                    .debug_selector(|| "shelf-notice".into())
                    .when_some(self.notice.clone(), |el, notice| {
                        let color = if notice.is_error() {
                            shell.danger
                        } else {
                            shell.text_muted
                        };
                        el.text_color(color).child(notice.text().to_owned())
                    }),
            )
            .child(
                div()
                    .id("shelf-import")
                    .debug_selector(|| "shelf-import".into())
                    .h(px(34.))
                    .px(px(tokens::S6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(tokens::S2))
                    .rounded(px(tokens::R_PILL))
                    .bg(hover_bg)
                    .text_sm()
                    .text_color(shell.text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(accent.opacity(0.14)))
                    .on_click(cx.listener(|_this, _ev, _window, cx| cx.emit(ShelfEvent::Import)))
                    .child(div().text_lg().text_color(muted).child("＋"))
                    .child("导入"),
            );

        // 空态：连滚动条区都不出现，整块只放一句占位
        if self.books.is_empty() {
            let empty = div()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tokens::S3))
                .debug_selector(|| "shelf-empty".into())
                .child(div().text_xl().text_color(muted).child("暂无"))
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("点右上角导入一本 txt"),
                );

            return div()
                .size_full()
                .flex()
                .flex_col()
                .font_family(FONT_FAMILY)
                .debug_selector(|| "shelf-page".into())
                .child(header)
                .child(empty);
        }

        // 展示区就是滚动容器本身：内容一次性铺满，滚动只改偏移，不重建
        let cards = self
            .books
            .iter()
            .enumerate()
            .map(|(index, book)| self.card(index, book, shell, cx));

        let grid = div()
            // 滚动容器必须是 stateful 的（gpui 要按 id 记住滚动状态）
            .id("shelf-grid")
            .flex_1()
            .min_h(px(0.))
            .w_full()
            // 原生纵向滚动：滚轮与触控板都走这里，偏移在 prepaint 时平移子树
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .debug_selector(|| "shelf-grid".into())
            .child(
                div()
                    .w_full()
                    .px(px(PAD_X))
                    .pt(px(PAD_TOP))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(GAP))
                    // 滚到底时最后一行下面留出这段；滚到顶部时内容照旧被窗口底边裁掉
                    .pb(px(BOTTOM_PAD))
                    .children(cards),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            .debug_selector(|| "shelf-page".into())
            .child(header)
            .child(grid)
    }
}

impl ShelfView {
    // 一张书卡：封面（书名最多两行居中）+ 账目行
    fn card(
        &self,
        index: usize,
        book: &ShelfBook,
        shell: &theme::Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let entry = &book.entry;
        let id = entry.id.clone();
        // 选择器用序号：书号是内容哈希，写进 selector 既长又读不出顺序
        let ordinal = index + 1;
        let meta = format!("{} 章 · {}", entry.chapters, size_of(entry.bytes));
        let progress = self.progress_label(book);
        let title_id = format!("book-{ordinal}-title");
        let cover_id = format!("book-{ordinal}-cover");
        let hover_bg = shell.surface_raised;
        let accent_ring = shell.accent_ring;
        let muted = shell.text_muted;

        div()
            .id(ElementId::Name(format!("book-{ordinal}").into()))
            .debug_selector(move || format!("book-{ordinal}"))
            .w(px(CARD_W))
            .h(px(CARD_H))
            .flex_none()
            .flex()
            .flex_col()
            .cursor_pointer()
            .on_click(cx.listener(move |_this, _ev, _window, cx| {
                cx.emit(ShelfEvent::Open(id.clone()));
            }))
            .child(
                div()
                    .debug_selector(move || cover_id.clone())
                    .w_full()
                    .h(px(COVER_H))
                    .p(px(tokens::S5))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .rounded(px(tokens::R_CARD))
                    .bg(shell.surface)
                    .border(px(1.))
                    .border_color(shell.border)
                    .hover(move |s| s.bg(hover_bg).border_color(accent_ring))
                    // 书名带：固定两行高、垂直居中。超出这一带的部分由 `overflow_hidden` 裁掉，
                    // 不把"折了几行"这件事交给文本引擎
                    .child(
                        div()
                            .debug_selector(move || title_id.clone())
                            .w_full()
                            .h(px(TITLE_H))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .text_lg()
                                    .text_center()
                                    .text_color(shell.text)
                                    .line_height(px(TITLE_LINE))
                                    .line_clamp(TITLE_LINES as usize)
                                    .text_ellipsis()
                                    .child(entry.title.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(META_GAP))
                    .h(px(META_H))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .min_w(px(0.))
                            .text_xs()
                            .text_color(muted)
                            .text_ellipsis()
                            .child(meta),
                    )
                    .child(
                        div()
                            .flex_none()
                            .ml(px(tokens::S2))
                            .text_xs()
                            .text_color(muted.opacity(0.7))
                            .child(progress),
                    ),
            )
    }
}
