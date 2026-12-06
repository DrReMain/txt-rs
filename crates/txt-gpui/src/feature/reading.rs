use gpui::{Context, Window, div, prelude::*, px};

use crate::assets::FONT_FAMILY;
use crate::route::BookId;
use crate::theme::{self, tokens};

pub struct ReadingView {
    book: Option<BookId>,
    chapter: usize,
}

impl ReadingView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            book: None,
            chapter: 0,
        }
    }

    // 父级传参的唯一入口。自己 notify：父级的 notify 不会重绘子 view
    pub fn open(&mut self, book: BookId, chapter: usize, cx: &mut Context<Self>) {
        if self.book == Some(book) && self.chapter == chapter {
            return;
        }
        self.book = Some(book);
        self.chapter = chapter;
        cx.notify();
    }

    pub fn book(&self) -> Option<BookId> {
        self.book
    }

    pub fn chapter(&self) -> usize {
        self.chapter
    }
}

impl Render for ReadingView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(tokens::S6))
            .font_family(FONT_FAMILY)
            .debug_selector(|| "reading-page".into())
            .child(match self.book() {
                Some(_) => div()
                    .text_3xl()
                    .child(format!("第 {} 章", self.chapter() + 1))
                    .into_any_element(),
                // 正常流程走不到这里：reading 只在 Route::Reading 下被渲染
                None => div()
                    .text_3xl()
                    .text_color(theme.text_muted)
                    .child("未选择书籍")
                    .into_any_element(),
            })
            .child(
                div()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child("L08 接入排版后，这里就是正文"),
            )
    }
}
