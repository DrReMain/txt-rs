use gpui::{
    Context, EventEmitter, MouseButton, MouseDownEvent, Pixels, SharedString, TextRun, Window, div,
    font, prelude::*, px, relative,
};
use txt_core::layout::{self, ChapterMetrics, Cross, Window as Win};
use txt_core::{BookId, Chapter};

use crate::assets::FONT_FAMILY;
use crate::chrome;
use crate::theme::paper::{self, PaperKind};
use crate::ui::grain::paper_grain;

// 左右热区各占正文宽度的三成，中间留四成给"点一下出工具条"。
// 用比例而不是定宽：窗口一宽，72px 的边缘区在屏幕上就只是细细一条，很难点到
const EDGE_ZONE_RATIO: f32 = 0.3;

const PAD_X: f32 = 40.;
// 上下留白要比胶囊高一点：胶囊浮在这段留白里，不压正文
const PAD_Y: f32 = 56.;

// 行高倍数、段距固定，字号可调。行高取整在 `TypeStyle::line_px` 里做
// 段距必须正好一行：几何上"第 n 行就落在 n × line_px"，行表才不会和画面错位
const LINE_HEIGHT: f32 = 1.9;

// 字号档位：14–28 整数。太小伤眼，太大一屏放不下几行
pub const FONT_SIZE_MIN: f32 = 14.;
pub const FONT_SIZE_MAX: f32 = 28.;
pub const FONT_SIZE_DEFAULT: f32 = 17.;

// 懒量：一次至少量三屏（一屏 + 两屏余量），翻到边界再续量
const MEASURE_SCREENS: usize = 3;

// 进章时窗口落在哪：正常从头，反向跨章要底对齐
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenAt {
    Top,
    Bottom,
}

// 一段正文与它在章内的起始字节。渲染与"字节 ↔ 段"互查都要它
#[derive(Clone, Debug)]
pub struct Paragraph {
    pub start: u32,
    pub text: String,
}

// 进章要带的一整包东西。字段多了以后按包传，别让 open 变成九个参数
pub struct Opening {
    pub book: BookId,
    pub chapter: Chapter,
    pub total: u32,
    pub paras: Vec<Paragraph>,
    pub before: u32,
    pub book_bytes: u32,
    pub at: OpenAt,
}

// 阅读页只报告"点在哪一区"，翻页、开胶囊都是 Root 的事
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub enum ReadingEvent {
    LeftZone,
    CenterZone,
    RightZone,
}

// 阅读区不滚动：正文是一份字节数组，这里是它的一个行对齐滑动窗口。
// 折行用真实 shaper 量（`shape_text` 的折行点换成字节），窗口起点永远落在行首
pub struct ReadingView {
    book: Option<BookId>,
    chapter: u32,
    // 目录里的那一行：没标题的章回落成"第 N 章"
    title: String,
    total: u32,
    paras: Vec<Paragraph>,
    // 行表（章内行首字节）与已量到第几段
    metrics: ChapterMetrics,
    measured: usize,
    window: Win,
    // 进度按字节算：本章之前的正文累计 / 全书正文字节
    before: u32,
    book_bytes: u32,
    // 排版参数（真值只有字号；其余是常量）
    font_size: f32,
    paper: PaperKind,
    // 上一次排版的键（文本宽、行数、行高）与派生量
    layout_key: Option<(f32, usize, f32)>,
    text_w: f32,
    column_w: f32,
    rows: usize,
    line_px: f32,
    // 下一次排版要把窗口放在哪
    pending: Option<OpenAt>,
    // `pending == Top` 时要定位到的锚点字节（章内）
    anchor: u32,
    // 上一次排版用的窗口尺寸。窗口缩放不经过任何状态变更，
    // 只能靠 bounds 观察者把行表作废，否则元素树不重画、正文宽度永远停在旧值
    viewport: (f32, f32),
}

impl EventEmitter<ReadingEvent> for ReadingView {}

impl ReadingView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            book: None,
            chapter: 0,
            title: String::new(),
            total: 0,
            paras: Vec::new(),
            metrics: ChapterMetrics::new(),
            measured: 0,
            window: Win {
                row_start: 0,
                row_count: 1,
            },
            before: 0,
            book_bytes: 0,
            font_size: FONT_SIZE_DEFAULT,
            paper: paper::default_kind(),
            layout_key: None,
            text_w: 0.,
            column_w: 0.,
            rows: 1,
            line_px: 0.,
            pending: Some(OpenAt::Top),
            anchor: 0,
            viewport: (0., 0.),
        }
    }

    // 窗口缩放不是"状态变更"：gpui 只会重排元素树、不会重跑 render，
    // 于是写死在元素上的正文宽度与裁切高度会一直停在旧值。
    // 订阅 bounds 变化，把行表作废、以当前顶部行首字节为锚重排一次
    pub fn watch_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_bounds(window, |this, window, cx| {
            this.on_bounds_changed(window, cx)
        })
        .detach();
    }

    fn on_bounds_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = window.viewport_size();
        let now = (f32::from(size.width), f32::from(size.height));
        if (now.0 - self.viewport.0).abs() < 0.5 && (now.1 - self.viewport.1).abs() < 0.5 {
            return;
        }
        // 缩放和改字号是同一件事：排版参数变了，锚点必须是"读者正看着的那一行"
        let anchor = self.metrics.top_byte(self.window);
        self.viewport = now;
        self.metrics = ChapterMetrics::new();
        self.measured = 0;
        self.anchor = anchor;
        self.layout_key = None;
        self.pending = Some(OpenAt::Top);
        cx.notify();
    }

    // 父级传参的唯一入口：正文由 Root 从数据层取好再交进来，view 自己不做查找
    pub fn open(&mut self, opening: Opening, cx: &mut Context<Self>) {
        let Opening {
            book,
            chapter,
            total,
            paras,
            before,
            book_bytes,
            at,
        } = opening;
        let same_chapter = self.book.as_ref() == Some(&book) && self.chapter == chapter.number;
        self.total = total;
        self.before = before;
        self.book_bytes = book_bytes;
        if same_chapter && self.pending.is_none() {
            // 同一章重进（例如只更新总章数）不该把读到哪了冲掉
            return;
        }
        self.title = chapter
            .title
            .clone()
            .unwrap_or_else(|| format!("第 {} 章", chapter.number));
        self.book = Some(book);
        self.chapter = chapter.number;
        self.paras = paras;
        self.reset_layout(at);
        cx.notify();
    }

    // 换章/重进：行表作废，窗口等下一次排版时按 OpenAt 定位
    fn reset_layout(&mut self, at: OpenAt) {
        self.metrics = ChapterMetrics::new();
        self.measured = 0;
        self.window = Win {
            row_start: 0,
            row_count: 1,
        };
        self.layout_key = None;
        self.pending = Some(at);
    }

    // 换纸只换底色与墨色，不计入路由：翻到别的章也该保持同一张纸
    pub fn set_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.paper == kind {
            return;
        }
        self.paper = kind;
        cx.notify();
    }

    #[cfg(test)]
    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    // 改字号：只记新值 + 让行表作废。真正的保位在下次排版时按"顶部行首字节"重找
    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX).round();
        if (size - self.font_size).abs() < f32::EPSILON {
            return;
        }
        self.font_size = size;
        let anchor = self.metrics.top_byte(self.window);
        self.metrics = ChapterMetrics::new();
        self.measured = 0;
        // 字号变化时锚点是"当前窗口顶部那一行的行首字节"，不是中心——
        // 这样用户已读过的内容一定还在上方，未读内容不会被挤掉
        self.anchor = anchor;
        self.layout_key = None;
        self.pending = Some(OpenAt::Top);
        cx.notify();
    }

    // 整本书的进度：胶囊下面那颗要用，UI 不自己算
    pub fn progress(&self) -> (String, f32) {
        let percent = layout::percent(
            self.before,
            self.metrics.top_byte(self.window),
            self.book_bytes,
        );
        (self.title.clone(), percent)
    }

    // 章内翻页。越界返回 Cross，换章是 Root 的事
    pub fn turn_page(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Cross {
        if forward {
            // 先把下一页量出来，否则会把"还没量"当成"没有内容"
            self.ensure_measured(window, self.window.row_start + self.rows + 1);
        }
        let (next, cross) = layout::turn(self.window, forward, self.metrics.len());
        if cross == Cross::Stay && next != self.window {
            self.window = next;
            cx.notify();
        }
        cross
    }

    // 排版 + 定位。窗口尺寸或字号变了才重来
    fn ensure_layout(&mut self, window: &mut Window) {
        let viewport_size = window.viewport_size();
        let window_w = f32::from(viewport_size.width);
        // 正文占满宽度，只留内边距：不为不同窗口尺寸做栏宽适配
        let column_w = (window_w - 2. * PAD_X).max(1.);
        let text_w = (column_w - 2. * PAD_X).max(1.);
        let body_h = f32::from(viewport_size.height) - chrome::TITLEBAR_H - 2. * PAD_Y;
        if body_h <= 0. {
            return;
        }
        let line_px = (self.font_size * LINE_HEIGHT).round();
        let rows = layout::rows_per_page(body_h, line_px);
        self.viewport = (window_w, f32::from(viewport_size.height));
        self.text_w = text_w;
        self.column_w = column_w;
        self.rows = rows;
        self.line_px = line_px;

        let key = (text_w, rows, line_px);
        if self.layout_key == Some(key) && self.pending.is_none() {
            // 尺寸没变：只在窗口贴近已量末尾时补量
            self.ensure_measured(window, self.window.row_start + self.rows);
            return;
        }
        self.layout_key = Some(key);

        match self.pending.take() {
            Some(OpenAt::Bottom) => {
                // 反向跨章要知道这一章到底有多少行，只能量完，
                // 然后落到"顺读时的那一屏"——这样 A → B → A 画面完全一致
                self.metrics = ChapterMetrics::new();
                self.measured = 0;
                self.ensure_measured(window, usize::MAX);
                self.window = layout::last_screen(&self.metrics, rows);
            }
            Some(OpenAt::Top) => {
                // 锚点（改字号）或第 0 字节（进章）
                let anchor = std::mem::take(&mut self.anchor);
                self.metrics = ChapterMetrics::new();
                self.measured = 0;
                self.ensure_measured(window, rows * MEASURE_SCREENS);
                self.window = layout::window_at(&self.metrics, anchor, rows);
            }
            None => {}
        }
    }

    // 量行：按段落顺序往下量，直到够 `target_rows` 行（`usize::MAX` = 量到底）
    fn ensure_measured(&mut self, window: &mut Window, target_rows: usize) {
        if self.metrics.complete() {
            return;
        }
        let font = font(FONT_FAMILY);
        let size = px(self.font_size);
        let width = px(self.text_w);
        let ink = paper::get(self.paper).ink;

        while self.measured < self.paras.len() && self.metrics.len() < target_rows {
            let para = &self.paras[self.measured];
            let starts = visual_line_starts(window, &para.text, size, width, font.clone(), ink);
            for start in starts {
                self.metrics.push(para.start + start);
            }
            // 段末的那一行留白也算一行。行表按"行号 × 行高"推位置，
            // 少记这一行，画面就会比模型往上跑，最后一行被切掉半截
            self.metrics.push(para.start + para.text.len() as u32);
            self.measured += 1;
        }
        if self.measured >= self.paras.len() {
            self.metrics.mark_complete();
        }
    }

    #[cfg(test)]
    pub fn window(&self) -> Win {
        self.window
    }

    #[cfg(test)]
    pub fn top_byte(&self) -> u32 {
        self.metrics.top_byte(self.window)
    }

    #[cfg(test)]
    pub fn row_count(&self) -> usize {
        self.metrics.len()
    }

    #[cfg(test)]
    pub fn row_bytes(&self) -> &[u32] {
        self.metrics.rows()
    }

    #[cfg(test)]
    pub fn paragraph_start(&self, index: usize) -> u32 {
        self.paras[index].start
    }

    // 一屏的裁切高度：上内边距 + 整行，不含底部留白
    #[cfg(test)]
    pub fn page_height(&self) -> f32 {
        PAD_Y + self.rows as f32 * self.line_px
    }

    #[cfg(test)]
    pub fn line_px_for_probe(&self) -> f32 {
        self.line_px
    }

    #[cfg(test)]
    pub fn progress_percent(&self) -> f32 {
        self.progress().1
    }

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
        self.paras.len()
    }

    #[cfg(test)]
    pub fn book(&self) -> Option<BookId> {
        self.book.clone()
    }
}

// 一段文本在这个宽度下折成的每条视觉行的**段内起始字节**。
// `shape_text` 返回的是"以 \n 为界的行"，每条里面再按 `wrap_boundaries` 折成若干视觉行；
// 折行点给的是"断在哪一行的第几个字形"，字形里带原始字节下标，于是能还原成行首字节
fn visual_line_starts(
    window: &mut Window,
    text: &str,
    size: Pixels,
    width: Pixels,
    font: gpui::Font,
    color: gpui::Hsla,
) -> Vec<u32> {
    if text.is_empty() {
        return Vec::new();
    }
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let Ok(lines) = window.text_system().shape_text(
        SharedString::from(text.to_owned()),
        size,
        &[run],
        Some(width),
        None,
    ) else {
        // 量不出来就当一行，宁可少画也不要画出错位的行
        return vec![0];
    };

    let mut starts = vec![0u32];
    let mut line_base = 0u32;
    for line in &lines {
        let runs = line.runs();
        for boundary in line.wrap_boundaries() {
            // 折行点是"上一个字形"，下一行的起点是它后面那个字形的字节下标
            let after_same_run = runs[boundary.run_ix]
                .glyphs
                .get(boundary.glyph_ix + 1)
                .map(|glyph| glyph.index);
            let after_next_run = runs
                .get(boundary.run_ix + 1)
                .and_then(|run| run.glyphs.first())
                .map(|glyph| glyph.index);
            let next = after_same_run.or(after_next_run).unwrap_or(line.len());
            starts.push(line_base + next as u32);
        }
        line_base += line.len() as u32;
    }
    starts
}

impl Render for ReadingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_layout(window);
        let sheet = paper::get(self.paper);

        let row_offset = self.window.row_start as f32 * self.line_px;
        // 裁切框只框住"整行"：上留白留在框外面，否则窗口顶部那一行的上一行
        // 会从留白里探进来半行，看着就像翻页后重复了一行
        let clip_h = self.rows as f32 * self.line_px;

        let content = if self.paras.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(sheet.ink_muted)
                .child("这一章没有内容")
                .into_any_element()
        } else {
            let shown = self.measured.min(self.paras.len());
            let column_w = self.column_w;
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
                        .children(self.paras[..shown].iter().enumerate().map(|(index, para)| {
                            div()
                                .w_full()
                                .flex_none()
                                .debug_selector(move || format!("para-{index}"))
                                .text_size(px(self.font_size))
                                .line_height(px(self.line_px))
                                // 段末留白用 padding 而不是容器 gap：gap 不进行表，
                                // 而 padding 正好等于一行，几何与行表一一对应
                                .pb(px(self.line_px))
                                .text_color(sheet.ink)
                                .child(para.text.clone())
                        })),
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
                cx.listener(move |_this, _ev: &MouseDownEvent, _window, cx| {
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
