use gpui::{Context, Entity, FocusHandle, Render, Window, div, prelude::*, px};

use crate::actions::{DecreaseFontSize, IncreaseFontSize, NextChapter, PrevChapter, ToggleTheme};
use crate::reader::ReaderView;
use crate::ui::{ThemeState, TitleBar};

pub struct Root {
    focus_handle: FocusHandle,
    title_bar: Entity<TitleBar>,
    reader: Entity<ReaderView>,
}

impl Root {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            title_bar: cx.new(TitleBar::new),
            reader: cx.new(ReaderView::new),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ThemeState::current(cx);
        let reader = self.reader.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.surface)
            .text_color(theme.text)
            .font_family(crate::assets::FONT_FAMILY)
            .track_focus(&self.focus_handle)
            .key_context("reader")
            .on_action(cx.listener(|this, _action: &NextChapter, _window, cx| {
                this.reader.update(cx, |reader, cx| reader.next_chapter(cx));
            }))
            .on_action(cx.listener(|this, _action: &PrevChapter, _window, cx| {
                this.reader.update(cx, |reader, cx| reader.prev_chapter(cx));
            }))
            .on_action(
                cx.listener(|this, _action: &IncreaseFontSize, _window, cx| {
                    this.reader
                        .update(cx, |reader, cx| reader.increase_font_size(cx));
                }),
            )
            .on_action(
                cx.listener(|this, _action: &DecreaseFontSize, _window, cx| {
                    this.reader
                        .update(cx, |reader, cx| reader.decrease_font_size(cx));
                }),
            )
            .on_action(cx.listener(|this, _action: &ToggleTheme, _window, cx| {
                ThemeState::toggle(cx);
                // 主题是全局状态，不会自动让所有视图重绘：显式通知自己和子视图
                this.reader.update(cx, |_reader, cx| cx.notify());
                cx.notify();
            }))
            .child(self.title_bar.clone())
            .child(div().flex_1().min_h(px(0.)).w_full().child(reader))
    }
}
