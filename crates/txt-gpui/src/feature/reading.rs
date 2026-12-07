use gpui::{
    Context, EventEmitter, MouseButton, MouseDownEvent, Pixels, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::route::BookId;
use crate::theme::paper::{self, PaperKind};
use crate::ui::grain::paper_grain;

// 正文两侧的热区宽度。中间那句"点一下出工具条"留给剩下的全部
const EDGE_ZONE: Pixels = px(72.);

// 阅读页只报告"点在哪一区"，翻页、开胶囊都是 Root 的事
// 三个热区的事件，带上 Zone 后缀是为了在 Root 的 match 里一眼看出不是"左键/右键"
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub enum ReadingEvent {
    LeftZone,
    CenterZone,
    RightZone,
}

pub struct ReadingView {
    book: Option<BookId>,
    chapter: usize,
    // 纸是阅读页自己的样式，不是应用主题
    paper: PaperKind,
}

impl EventEmitter<ReadingEvent> for ReadingView {}

impl ReadingView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            book: None,
            chapter: 0,
            paper: paper::default_kind(),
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

    // 换纸只换底色与墨色，不计入路由：翻到别的章也该保持同一张纸
    pub fn set_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.paper == kind {
            return;
        }
        self.paper = kind;
        cx.notify();
    }

    // 只给测试读：界面用不到，但"换纸真的生效"只能这么断言
    #[cfg(test)]
    pub fn paper(&self) -> PaperKind {
        self.paper
    }

    pub fn book(&self) -> Option<BookId> {
        self.book
    }

    pub fn chapter(&self) -> usize {
        self.chapter
    }
}

impl Render for ReadingView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = paper::get(self.paper);

        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(crate::theme::tokens::S6))
            .child(match self.book() {
                Some(_) => div()
                    .text_3xl()
                    .text_color(sheet.ink)
                    .child(format!("第 {} 章", self.chapter() + 1))
                    .into_any_element(),
                // 正常流程走不到这里：reading 只在 Route::Reading 下被渲染
                None => div()
                    .text_3xl()
                    .text_color(sheet.ink_muted)
                    .child("未选择书籍")
                    .into_any_element(),
            })
            .child(
                div()
                    .text_sm()
                    .text_color(sheet.ink_muted)
                    .child("L08 接入排版后，这里就是正文"),
            );

        // 热区浮在正文之上，不占正文宽度
        let zone = |id: &'static str, width: Option<Pixels>, event: ReadingEvent| {
            let el = div().id(id).debug_selector(move || id.to_string()).h_full();
            let el = match width {
                Some(width) => el.w(width),
                // 中间热区吃掉两侧以外的全部空间
                None => el.flex_1(),
            };
            // 用 mouse_down 而不是 click：点完立刻弹出浮层，up 的落点已经是另一个元素了
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_this, _ev: &MouseDownEvent, _window, cx| cx.emit(event)),
            )
        };

        div()
            .relative()
            .size_full()
            .debug_selector(|| "reading-page".into())
            .bg(sheet.bg)
            .text_color(sheet.ink)
            .font_family(FONT_FAMILY)
            // 纸纹画在纸色之上、正文之下：先给纸，再往上写字
            .child(paper_grain(self.paper))
            .child(body)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .flex_row()
                    // 左中右：两侧定宽，中间吃掉剩余
                    .child(zone("zone-left", Some(EDGE_ZONE), ReadingEvent::LeftZone))
                    .child(zone("zone-center", None, ReadingEvent::CenterZone))
                    .child(zone("zone-right", Some(EDGE_ZONE), ReadingEvent::RightZone)),
            )
    }
}
