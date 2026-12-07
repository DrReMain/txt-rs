use gpui::{
    Context, EventEmitter, MouseButton, MouseDownEvent, Pixels, Window, div, prelude::*, px, rems,
};
use txt_core::{BookId, Chapter};

use crate::assets::FONT_FAMILY;
use crate::theme::paper::{self, PaperKind};
use crate::ui::grain::paper_grain;

// 正文两侧的热区宽度。中间那句"点一下出工具条"留给剩下的全部
const EDGE_ZONE: Pixels = px(72.);

// 正文栏宽：纸再宽，一行字数也该收在这个范围里
const COLUMN_W: Pixels = px(660.);

// 阅读页只报告"点在哪一区"，翻页、开胶囊都是 Root 的事
// 三个热区的事件，带上 Zone 后缀是为了在 Root 的 match 里一眼看出不是"左键/右键"
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub enum ReadingEvent {
    LeftZone,
    CenterZone,
    RightZone,
}

// L09 之前先用流式文本顶着：把整章正文按段铺出来、可滚动。
// 排版（行/页）与 Locator 在 L08–L09 接手，这里不提前做半个。
pub struct ReadingView {
    book: Option<BookId>,
    chapter: u32,
    paragraphs: Vec<String>,
    // 纸是阅读页自己的样式，不是应用主题
    paper: PaperKind,
}

impl EventEmitter<ReadingEvent> for ReadingView {}

impl ReadingView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            book: None,
            chapter: 0,
            paragraphs: Vec::new(),
            paper: paper::default_kind(),
        }
    }

    // 父级传参的唯一入口：正文由 Root 从数据层取好再交进来，view 自己不做查找
    pub fn open(
        &mut self,
        book: BookId,
        chapter: Chapter,
        paragraphs: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.book.as_ref() == Some(&book) && self.chapter == chapter.number {
            return;
        }
        self.book = Some(book);
        self.chapter = chapter.number;
        self.paragraphs = paragraphs;
        cx.notify();
    }

    // 换纸只换底色与墨色，不计入路由：翻到别的章也该保持同一张纸
    pub fn set_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.paper == kind {
            return;
        }
        self.paper = kind;
        cx.notify();
    }

    // 只给测试读：界面用不到，但"换纸真的生效""正文真的换了"只能这么断言
    #[cfg(test)]
    pub fn paper(&self) -> PaperKind {
        self.paper
    }

    #[cfg(test)]
    pub fn chapter(&self) -> u32 {
        self.chapter
    }

    #[cfg(test)]
    pub fn paragraph_count(&self) -> usize {
        self.paragraphs.len()
    }

    #[cfg(test)]
    pub fn book(&self) -> Option<BookId> {
        self.book.clone()
    }
}

impl Render for ReadingView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = paper::get(self.paper);

        let content = if self.paragraphs.is_empty() {
            // 正常流程走不到这里：空章只可能来自坏数据
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(sheet.ink_muted)
                .child("这一章没有内容")
                .into_any_element()
        } else {
            div()
                .w_full()
                .max_w(COLUMN_W)
                .mx_auto()
                .px(px(32.))
                .py(px(40.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .debug_selector(|| "reading-column".into())
                .children(self.paragraphs.iter().map(|paragraph| {
                    div()
                        .w_full()
                        .text_size(px(17.))
                        .line_height(rems(1.9))
                        .text_color(sheet.ink)
                        .child(paragraph.clone())
                }))
                .into_any_element()
        };

        // 中间热区就是正文区本身：点击挂在滚动容器上，滚轮才不会被整屏覆盖层吃掉
        let body = div()
            .id("reading-body")
            .debug_selector(|| "zone-center".into())
            .flex_1()
            .w_full()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(content)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_this, _ev: &MouseDownEvent, _window, cx| {
                    cx.emit(ReadingEvent::CenterZone);
                }),
            );

        // 两侧热区盖在正文之上，只占边缘宽度
        let edge = |id: &'static str, event: ReadingEvent, left: bool| {
            let el = div()
                .id(id)
                .debug_selector(move || id.to_string())
                .absolute()
                .top_0()
                .h_full()
                .w(EDGE_ZONE);
            let el = if left { el.left_0() } else { el.right_0() };
            // 用 mouse_down 而不是 click：点完立刻响应，up 的落点已经是另一个元素了
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_this, _ev: &MouseDownEvent, _window, cx| cx.emit(event)),
            )
        };

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .debug_selector(|| "reading-page".into())
            .bg(sheet.bg)
            .text_color(sheet.ink)
            .font_family(FONT_FAMILY)
            // 纸纹画在纸色之上、正文之下：先给纸，再往上写字
            .child(paper_grain(self.paper))
            .child(body)
            .child(edge("zone-left", ReadingEvent::LeftZone, true))
            .child(edge("zone-right", ReadingEvent::RightZone, false))
    }
}
