mod metrics;
mod scrollbar;

pub use metrics::{
    BOTTOM_PAD, CARD_H, CARD_W, COVER_H, GAP, HEADER_H, META_GAP, META_H, PAD_TOP, size_of,
};

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Context, ElementId, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollEvent, Window, div, prelude::*, px,
};
use txt_core::{BookEntry, BookId};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};

use self::metrics::{PAD_X, STRIP_GAP, STRIP_W, THUMB_W, TRACK_INSET, WHEEL_LINE};
use self::scrollbar::{Geometry, Scrollbar};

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

// 书库只负责"用户点了哪本书 / 点了导入"，不关心导航怎么走
pub enum ShelfEvent {
    Open(BookId),
    Import,
}

pub struct ShelfView {
    books: Vec<ShelfBook>,
    // 窗口顶部归别人（三端标题栏）占掉的高度：书库只知道自己脚下有多高
    chrome_h: f32,
    bar: Scrollbar,
    geo: Geometry,
    // 手势与几何回调要读"这一帧量出来的位置"，而 gpui 的事件不给元素自身 bounds，
    // 只能在渲染/布局时先存好
    track_top: Rc<Cell<f32>>,
    grid_h: Rc<Cell<f32>>,
    strip_h: Rc<Cell<f32>>,
}

impl EventEmitter<ShelfEvent> for ShelfView {}

impl ShelfView {
    pub fn new(books: Vec<ShelfBook>, chrome_h: f32, _cx: &mut Context<Self>) -> Self {
        // 第一帧还没 prepaint，先用常量估一个；之后每帧用实测的轨道顶端覆盖
        let track_top = chrome_h + HEADER_H + TRACK_INSET;

        Self {
            books,
            chrome_h,
            bar: Scrollbar::new(),
            geo: Geometry::compute(0., 0., 0.),
            track_top: Rc::new(Cell::new(track_top)),
            grid_h: Rc::new(Cell::new(0.)),
            strip_h: Rc::new(Cell::new(0.)),
        }
    }

    // 回书库时进度可能变了：只换数据，不动滚动位置
    pub fn set_books(&mut self, books: Vec<ShelfBook>, cx: &mut Context<Self>) {
        self.books = books;
        cx.notify();
    }

    #[cfg(test)]
    pub fn book_count(&self) -> usize {
        self.books.len()
    }

    #[cfg(test)]
    pub fn scroll(&self) -> f32 {
        self.bar.scroll()
    }

    #[cfg(test)]
    pub fn thumb(&self) -> (f32, f32) {
        (self.geo.thumb_h(), self.geo.max_scroll())
    }

    #[cfg(test)]
    pub fn dragging(&self) -> bool {
        self.bar.dragging()
    }

    // 起手：点滑块按原位置抓，点轨道空白处由 Scrollbar 先把滑块挪过去
    fn grab(&mut self, y: f32, cx: &mut Context<Self>) {
        let track_top = self.track_top.get();
        if self.bar.grab(y, track_top, &self.geo) {
            cx.notify();
        }
    }

    fn drag_to(&mut self, y: f32, cx: &mut Context<Self>) {
        let track_top = self.track_top.get();
        if self.bar.drag_to(y, track_top, &self.geo) {
            cx.notify();
        }
    }

    fn progress_label(&self, book: &ShelfBook) -> String {
        match book.percent {
            Some(percent) => format!("{:.0}%", (percent * 100.).round()),
            None => "未读".to_owned(),
        }
    }
}

impl Render for ShelfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = theme::shell();
        let hover_bg = shell.surface_raised;
        let muted = shell.text_muted;
        let accent = shell.accent;

        let viewport = window.viewport_size();
        let window_w = f32::from(viewport.width);

        // 这一帧的几何先算完，再决定要不要滚动条。
        // 视口高度用上一帧实测的值：内容区真正能看见多高是布局的结果，
        // 用"窗口高 - 标题栏 - 顶栏 - 内边距"累加在改尺寸、换宿主时会差几个像素
        let estimated = (f32::from(viewport.height) - self.chrome_h - HEADER_H - PAD_TOP).max(0.);
        let viewport_h = match self.grid_h.get() {
            h if h > 0. => h,
            _ => estimated,
        };
        let columns = metrics::columns(window_w);
        let rows = metrics::rows(self.books.len(), columns);
        let content_h = metrics::content_height(rows);

        let strip_h = self.strip_h.get();
        self.geo = if strip_h > 0. {
            Geometry::compute(content_h, viewport_h, strip_h)
        } else {
            Geometry::estimate(content_h, viewport_h, estimated + PAD_TOP)
        };
        self.bar.sync(&self.geo);

        let header = div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(PAD_X))
            .debug_selector(|| "shelf-header".into())
            .child(div().text_2xl().text_color(shell.text).child("书库"))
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

        // 只画看得见的那几行：几百张卡片会让一帧的绘制调用暴涨，
        // 表现就是拖滚动条一顿一顿。书再多也只画一屏
        let visible = metrics::visible_rows(rows, self.bar.scroll(), viewport_h);
        let first_index = visible.range.start * columns;
        let take = (visible.range.end - visible.range.start) * columns;

        let cards = self
            .books
            .iter()
            .enumerate()
            .skip(first_index)
            .take(take)
            .map(|(index, book)| self.card(index, book, shell, cx));

        // 展示区：只在这里裁切，书单靠负 margin 上移
        let grid = div()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .debug_selector(|| "shelf-grid".into())
            .child(
                div()
                    // 上移的量 = 滚动位置 - 被跳过的行占掉的高度
                    .mt(px(visible.top - self.bar.scroll()))
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(GAP))
                    // 和 content_h 里那笔 BOTTOM_PAD 必须是同一个数，否则滚到底的位置算不准
                    .pb(px(BOTTOM_PAD))
                    .children(cards),
            );

        let track_h = self.geo.track_h();
        let thumb_h = self.geo.thumb_h();
        let thumb_top = self.geo.thumb_top(self.bar.scroll());
        // 装得下时滑块不可拖：看起来是一条静止的轨道，而不是一块卡住的滑块
        let idle = self.geo.fits();

        // 滚动条区常驻：哪怕只有一本书、根本不用滚，也画出来
        let strip = div()
            .w(px(STRIP_W))
            .h_full()
            .flex_none()
            .ml(px(STRIP_GAP))
            .relative()
            .debug_selector(|| "shelf-scrollbar".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    this.grab(f32::from(ev.position.y), cx);
                }),
            )
            .child(
                // 轨道
                div()
                    .absolute()
                    .left(px((STRIP_W - 2.) / 2.))
                    .top(px(TRACK_INSET))
                    .h(px(track_h))
                    .w(px(2.))
                    .rounded(px(1.))
                    .bg(muted.opacity(0.16)),
            )
            .child(
                div()
                    .id("shelf-thumb")
                    .debug_selector(|| "shelf-thumb".into())
                    .occlude()
                    .absolute()
                    .left(px((STRIP_W - THUMB_W) / 2.))
                    .top(px(TRACK_INSET + thumb_top))
                    .h(px(thumb_h))
                    .w(px(THUMB_W))
                    .rounded(px(THUMB_W / 2.))
                    .bg(muted.opacity(if idle { 0.28 } else { 0.55 }))
                    .when(!idle, |el| {
                        el.cursor_pointer().hover(move |s| s.bg(muted.opacity(0.8)))
                    })
                    // 滑块自己也要能接住按下：occlude 之后命中落在滑块上
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                            this.grab(f32::from(ev.position.y), cx);
                        }),
                    ),
            );

        let track_top = self.track_top.clone();
        let grid_h = self.grid_h.clone();
        let strip_h = self.strip_h.clone();
        let view = cx.entity().downgrade();

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            .debug_selector(|| "shelf-page".into())
            // 子元素 prepaint 之后才有真 bounds：第 1 个是顶栏，第 2 个是"书单 + 滚动条"那一行
            .on_children_prepainted(move |bounds, _window, _cx| {
                if let Some(body) = bounds.get(1) {
                    track_top.set(f32::from(body.top()) + TRACK_INSET);
                }
            })
            // 拖动中的跟随挂在整页上：指针拖出滑块、甚至拖出书单区都不会断手
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    this.drag_to(f32::from(ev.position.y), cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, _cx| {
                    this.bar.release();
                }),
            )
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .flex()
                    .flex_row()
                    .pt(px(PAD_TOP))
                    .px(px(PAD_X))
                    // 滚动条挂在整块内容区上：指针在卡片上也能滚
                    .on_children_prepainted(move |bounds, _window, cx| {
                        // 第 1 个是书单（裁切框），第 2 个是滚动条区。
                        // prepaint 在本帧 render 之后，所以量到的高度只能喂给下一帧：
                        // 值真的变了就催一帧，否则改窗口尺寸之后会一直用着旧高度
                        let mut changed = false;
                        if let Some(area) = bounds.first() {
                            let h = f32::from(area.size.height);
                            if (grid_h.get() - h).abs() > 0.5 {
                                grid_h.set(h);
                                changed = true;
                            }
                        }
                        if let Some(bar) = bounds.get(1) {
                            let h = f32::from(bar.size.height);
                            if (strip_h.get() - h).abs() > 0.5 {
                                strip_h.set(h);
                                changed = true;
                            }
                        }
                        if changed {
                            let view = view.clone();
                            view.update(cx, |_this, cx| cx.notify()).ok();
                        }
                    })
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                        let delta = ev.delta.pixel_delta(px(WHEEL_LINE));
                        if this.bar.wheel(f32::from(delta.y), &this.geo) {
                            cx.notify();
                        }
                    }))
                    .child(grid)
                    .child(strip),
            )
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
                    // 描边很淡，只用来把封面和背景分开；hover 换强调色，别只靠一点点亮度差
                    .border(px(1.))
                    .border_color(shell.border)
                    .hover(move |s| s.bg(hover_bg).border_color(accent_ring))
                    .child(
                        div()
                            .debug_selector(move || title_id.clone())
                            .w_full()
                            .text_lg()
                            .text_center()
                            .text_color(shell.text)
                            // 最多两行，第二行还没放下就在末尾出省略号
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(entry.title.clone()),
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
