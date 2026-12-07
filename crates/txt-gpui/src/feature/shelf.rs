use gpui::{Context, ElementId, EventEmitter, Window, div, prelude::*, px};
use txt_core::{BookEntry, BookId, LibraryStore};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};

// 书库只负责"用户点了哪本书"，不关心导航怎么走
pub enum ShelfEvent {
    Open(BookId),
}

pub struct ShelfView {
    // 卡片上要画的账目，进页面时从数据源取一次
    books: Vec<BookEntry>,
}

impl EventEmitter<ShelfEvent> for ShelfView {}

impl ShelfView {
    pub fn new(store: &dyn LibraryStore, _cx: &mut Context<Self>) -> Self {
        Self {
            books: store.books(),
        }
    }

    #[cfg(test)]
    pub fn book_count(&self) -> usize {
        self.books.len()
    }
}

impl Render for ShelfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let muted = theme.text_muted;

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(tokens::S6))
            .font_family(FONT_FAMILY)
            .debug_selector(|| "shelf-page".into())
            .child(div().text_3xl().child("书库"))
            .child(div().flex().flex_row().gap(px(tokens::S5)).children(
                self.books.iter().enumerate().map(|(index, card)| {
                    let book = card.id.clone();
                    let chapters = format!("{} 章", card.chapters);
                    // 选择器用序号：书号是内容哈希，写进 selector 既长又读不出顺序
                    let ordinal = index + 1;

                    div()
                        .id(ElementId::Name(format!("book-{ordinal}").into()))
                        .debug_selector(move || format!("book-{ordinal}"))
                        .w(px(132.))
                        .h(px(176.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(tokens::S2))
                        .rounded(px(tokens::R_CARD))
                        .bg(theme.surface)
                        .text_sm()
                        .text_color(theme.text)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        // 只发事件，不碰路由
                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                            cx.emit(ShelfEvent::Open(book.clone()));
                        }))
                        .child(card.title.clone())
                        .child(div().text_xs().text_color(muted).child(chapters))
                }),
            ))
    }
}
