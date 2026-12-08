use gpui::{
    Context, EventEmitter, MouseButton, MouseDownEvent, Window, div, prelude::*, px, relative,
};
use txt_core::Cross;
use txt_core::Window as RowWindow;

use crate::assets::FONT_FAMILY;
use crate::theme::paper::{self, PaperKind};
use crate::ui::grain::paper_grain;

use super::{EDGE_ZONE_RATIO, Opening, PAD_X, PAD_Y, Pager, ReadingEvent};

// 阅读页只是一个"壳"：排版全部由 `Pager` 负责，这里只把它算出来的几何
// 摊成元素树，并把点击落在三个热区上
pub struct ReadingView {
    pager: Pager,
    // 纸张属于阅读页的局部样式，不是应用级主题
    paper: PaperKind,
}

impl EventEmitter<ReadingEvent> for ReadingView {}

impl ReadingView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            pager: Pager::new(),
            paper: paper::default_kind(),
        }
    }

    // 窗口缩放不触发 render 状态变更：gpui 只会重排元素树。
    // 订阅 bounds 变化，把行表作废并以顶部行首字节为锚重排一次
    pub fn watch_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_bounds(window, |this, window, cx| {
            let size = window.viewport_size();
            if this
                .pager
                .sync_viewport(f32::from(size.width), f32::from(size.height))
            {
                cx.notify();
            }
        })
        .detach();
    }

    // 父级传参的唯一入口：正文由 Root 从数据层取好再交进来，view 自己不做查找
    pub fn open(&mut self, opening: Opening, cx: &mut Context<Self>) {
        if self.pager.open(opening) {
            cx.notify();
        }
    }

    // 换纸只换底色与墨色，不计入路由：翻到别的章也该保持同一张纸
    pub fn set_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.paper == kind {
            return;
        }
        self.paper = kind;
        cx.notify();
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        if self.pager.set_font_size(size) {
            cx.notify();
        }
    }

    // 章内翻页。越界返回 Cross，换章是 Root 的事
    pub fn turn_page(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Cross {
        let ink = paper::get(self.paper).ink;
        let cross = self.pager.turn(forward, window, ink);
        if cross == Cross::Stay {
            cx.notify();
        }
        cross
    }

    // 整本书的进度：胶囊下面那颗要用，UI 不自己算
    pub fn progress(&self) -> (String, f32) {
        self.pager.progress()
    }

    pub fn book(&self) -> Option<txt_core::BookId> {
        self.pager.book()
    }

    pub fn chapter(&self) -> u32 {
        self.pager.chapter()
    }

    pub fn paper(&self) -> PaperKind {
        self.paper
    }

    pub fn font_size(&self) -> f32 {
        self.pager.font_size()
    }

    pub fn window(&self) -> RowWindow {
        self.pager.window()
    }

    pub fn top_byte(&self) -> u32 {
        self.pager.top_byte()
    }

    pub fn row_count(&self) -> usize {
        self.pager.row_count()
    }

    pub fn row_bytes(&self) -> &[u32] {
        self.pager.row_bytes()
    }

    pub fn paragraph_start(&self, index: usize) -> u32 {
        self.pager.paragraph_start(index)
    }

    pub fn paragraph_count(&self) -> usize {
        self.pager.paras().len()
    }

    pub fn page_height(&self) -> f32 {
        self.pager.page_height()
    }

    pub fn line_px(&self) -> f32 {
        self.pager.line_px()
    }

    pub fn progress_percent(&self) -> f32 {
        self.pager.progress().1
    }
}

impl Render for ReadingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = paper::get(self.paper);
        self.pager.layout(window, sheet.ink);

        let row_offset = self.pager.row_offset();
        // 裁切框只框住"整行"：上留白留在框外面，否则窗口顶部那一行的上一行
        // 会从留白里探进来半行，看着就像翻页后重复了一行
        let clip_h = self.pager.rows() as f32 * self.pager.line_px();

        let content = if self.pager.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(sheet.ink_muted)
                .child("这一章没有内容")
                .into_any_element()
        } else {
            let shown = self.pager.measured().min(self.pager.paras().len());
            let column_w = self.pager.column_w();
            let font_size = self.pager.font_size();
            let line_px = self.pager.line_px();

            div()
                .w_full()
                .h(px(clip_h))
                .mt(px(PAD_Y))
                .flex_none()
                .flex()
                .flex_col()
                .overflow_hidden()
                .debug_selector(|| "reading-clip".into())
                .child(
                    div()
                        .w(px(column_w))
                        .mx_auto()
                        .flex_none()
                        // 负偏移把整章往上推：第 row_start 行正好落在裁切框顶端
                        .mt(px(-row_offset))
                        .px(px(PAD_X))
                        .flex()
                        .flex_col()
                        .debug_selector(|| "reading-column".into())
                        .children(self.pager.paras()[..shown].iter().enumerate().map(
                            |(index, para)| {
                                div()
                                    .w_full()
                                    .flex_none()
                                    .debug_selector(move || format!("para-{index}"))
                                    .text_size(px(font_size))
                                    .line_height(px(line_px))
                                    // 段末留白用 padding 而不是容器 gap：gap 不进行表，
                                    // 而 padding 正好等于一行，几何与行表一一对应
                                    .pb(px(line_px))
                                    .text_color(sheet.ink)
                                    .child(para.text.clone())
                            },
                        )),
                )
                .into_any_element()
        };

        // 中间热区就是正文区本身。这里不滚动：可见范围由行表 + 裁解决定
        let body = div()
            .id("reading-body")
            .debug_selector(|| "zone-center".into())
            .flex_1()
            .w_full()
            .min_h(px(0.))
            .overflow_hidden()
            .child(content)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev: &MouseDownEvent, _window, cx| {
                    cx.emit(ReadingEvent::CenterZone);
                }),
            );

        // 两侧热区盖在正文之上，只占边缘宽度。
        // occlude 不能省：gpui 会把同一次 mouse_down 发给层级链上的所有元素，
        // 不截断的话点左热区会同时触发中间热区（顺手把胶囊叫出来）
        let edge = |id: &'static str, event: ReadingEvent, left: bool| {
            let el = div()
                .id(id)
                .debug_selector(move || id.to_string())
                .occlude()
                .absolute()
                .top_0()
                .h_full()
                .w(relative(EDGE_ZONE_RATIO));
            let el = if left { el.left_0() } else { el.right_0() };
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
