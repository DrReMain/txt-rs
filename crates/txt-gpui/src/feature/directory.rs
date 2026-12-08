use gpui::{
    Context, DismissEvent, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*, px,
};
use txt_core::TocEntry;

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::motion::{self, Phase, Slide};
use crate::ui::overlay::OverlayView;
use crate::ui::panel;

const PANEL_W: f32 = 280.;

pub enum DirectoryEvent {
    Jump(u32),
}

// 目录抽屉：右侧一整条，按章号顺序列出。只吃目录数据，碰不到正文
pub struct DirectoryView {
    current: u32,
    toc: Vec<TocEntry>,
    focus: FocusHandle,
    closing: bool,
}

impl EventEmitter<DirectoryEvent> for DirectoryView {}
impl EventEmitter<DismissEvent> for DirectoryView {}

impl Focusable for DirectoryView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DirectoryView {
    pub fn new(chapter: u32, toc: Vec<TocEntry>, cx: &mut Context<Self>) -> Self {
        Self {
            current: chapter,
            toc,
            focus: cx.focus_handle(),
            closing: false,
        }
    }

    pub fn entry_count(&self) -> usize {
        self.toc.len()
    }

    // 章标题缺省时回落成"第 N 章"，与阅读页保持同一套措辞
    fn label(entry: &TocEntry) -> String {
        entry
            .title
            .clone()
            .unwrap_or_else(|| format!("第 {} 章", entry.number))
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
        let phase = if self.closing {
            Phase::Closing
        } else {
            Phase::Opening
        };
        let anim = motion::animation::<Self>(phase);
        let current = self.current;

        let items: Vec<_> = self
            .toc
            .iter()
            .map(|entry| {
                let number = entry.number;
                let selected = number == current;

                div()
                    .id(gpui::ElementId::Name(format!("chapter-{number}").into()))
                    .debug_selector(move || format!("chapter-{number}"))
                    .flex_none()
                    .w_full()
                    .px(px(tokens::S5))
                    .py(px(tokens::S4))
                    .rounded(px(tokens::R_SM))
                    .cursor_pointer()
                    .text_sm()
                    .text_color(if selected {
                        theme.text
                    } else {
                        theme.text_muted
                    })
                    .when(selected, |el| el.bg(theme.surface_raised))
                    .hover(move |s| s.bg(theme.surface_raised).text_color(theme.text))
                    .text_ellipsis()
                    .child(Self::label(entry))
                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                        cx.emit(DirectoryEvent::Jump(number));
                    }))
            })
            .collect();

        let panel = panel::floating_panel("directory-panel", &self.focus, cx)
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(px(PANEL_W))
            .rounded(px(0.))
            .border_color(theme.border)
            .flex()
            .flex_col()
            .pt(px(tokens::S7))
            .font_family(FONT_FAMILY)
            .child(
                div()
                    .flex_none()
                    .px(px(tokens::S5))
                    .pb(px(tokens::S3))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("目录"),
            )
            .child(
                div()
                    .id("chapter-list")
                    .debug_selector(|| "chapter-list".into())
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(tokens::S2))
                    .pb(px(tokens::S7))
                    .flex()
                    .flex_col()
                    .gap(px(tokens::S1))
                    .children(items),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            // 抽屉只在右侧，左边这条透出下面的正文，但点击仍要能关闭
            .child(motion::fade(
                panel::scrim("directory-scrim", !self.closing, cx),
                "directory-scrim-fade",
                anim.clone(),
                phase,
            ))
            .child(motion::fade_slide(
                panel,
                "directory-slide",
                anim,
                phase,
                Slide::Up,
                tokens::S7,
            ))
    }
}
