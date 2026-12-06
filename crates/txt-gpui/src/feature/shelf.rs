use gpui::{Context, ElementId, EventEmitter, Window, div, prelude::*, px};

use crate::assets::FONT_FAMILY;
use crate::route::BookId;
use crate::theme::{self, tokens};

// 占位书库。L07 换成真正的列表，L10 换成从存储层读
struct BookCard {
    id: BookId,
    title: &'static str,
}

// 书库只负责"用户点了哪本书"，不关心导航怎么走
pub enum ShelfEvent {
    Open(BookId),
}

pub struct ShelfView {
    books: Vec<BookCard>,
}

impl EventEmitter<ShelfEvent> for ShelfView {}

impl ShelfView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            // 公版书目，仅作占位：不放任何真实 txt 的标题或正文
            books: vec![
                BookCard {
                    id: BookId(1),
                    title: "红楼梦",
                },
                BookCard {
                    id: BookId(2),
                    title: "西游记",
                },
                BookCard {
                    id: BookId(3),
                    title: "堂吉诃德",
                },
            ],
        }
    }
}

impl Render for ShelfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let hover_fg = theme.text;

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
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(tokens::S5))
                    .children(self.books.iter().map(|card| {
                        let book = card.id;
                        div()
                            .id(ElementId::Name(format!("book-{}", book.0).into()))
                            .debug_selector(move || format!("book-{}", book.0))
                            .w(px(132.))
                            .h(px(176.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(tokens::R_CARD))
                            .bg(theme.surface)
                            .text_sm()
                            .text_color(theme.text_muted)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                            // 只发事件，不碰路由
                            .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                cx.emit(ShelfEvent::Open(book));
                            }))
                            .child(card.title)
                    })),
            )
    }
}
