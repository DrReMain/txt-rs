//! hello：最小 demo。一个 `Render` + 一行文字，用来确认窗口、字体、刷新都正常。

use gpui::{Context, Render, Window, div, prelude::*};

use txt_gpui::assets::FONT_FAMILY;
use txt_gpui::ui::ThemeState;

pub struct Hello;

impl Hello {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for Hello {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ThemeState::current(cx);

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface)
            .text_color(theme.text)
            .font_family(FONT_FAMILY)
            .text_2xl()
            .child("Hello, World!")
    }
}
