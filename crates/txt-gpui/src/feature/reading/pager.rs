use gpui::{Hsla, Pixels, SharedString, TextRun, Window, font, px};
use txt_core::layout::{self};
use txt_core::{BookId, Chapter, ChapterMetrics, Cross, TypeStyle, Window as RowWindow};

use crate::assets::FONT_FAMILY;
use crate::chrome;

use super::{FONT_SIZE_MAX, FONT_SIZE_MIN, LINE_HEIGHT, MEASURE_SCREENS, PAD_X, PAD_Y};

// 进章时窗口落在哪：正常从头，反向跨章要落在上一章的最后一屏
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

// 已经装进来的一章。排版只读它，不再回数据源要东西
struct Loaded {
    book: BookId,
    number: u32,
    // 目录里的那一行：没有标题的章回落成"第 N 章"
    title: String,
    total: u32,
    paras: Vec<Paragraph>,
    // 本章之前的正文累计字节与全书正文字节：进度按字节算
    before: u32,
    book_bytes: u32,
}

// 上一次排版的键。三者任一变化，行表作废
#[derive(Clone, Copy, PartialEq)]
struct LayoutKey {
    text_w: f32,
    rows: usize,
    line_px: f32,
}

// 排版引擎：只管"这一屏该显示哪些行"。
//
// 正文是一条大字节数组，阅读区是它的行对齐滑动窗口；窗口只存行号，
// 字节由行表查。这里没有 gpui 元素，只有数字与行表——窗口尺寸、字号、
// 进章位置都是输入，输出是一个 `RowWindow` 加上几何量
pub struct Pager {
    loaded: Option<Loaded>,
    // 行表（章内行首字节）与已量到第几段
    metrics: ChapterMetrics,
    measured: usize,
    window: RowWindow,
    // 排版参数：真值只有字号与行高倍数
    style: TypeStyle,
    key: Option<LayoutKey>,
    // 派生量：每次 layout 之后可读，渲染直接用
    text_w: f32,
    column_w: f32,
    rows: usize,
    line_px: f32,
    // 下一次排版要把窗口放在哪
    pending: Option<OpenAt>,
    // `pending == Top` 时要定位到的锚点字节（章内）
    anchor: u32,
    // 上一次排版用的窗口尺寸：缩放不经过状态变更，只能靠它判断"要不要重排"
    viewport: (f32, f32),
}

impl Default for Pager {
    fn default() -> Self {
        Self::new()
    }
}

impl Pager {
    pub fn new() -> Self {
        Self {
            loaded: None,
            metrics: ChapterMetrics::new(),
            measured: 0,
            window: RowWindow::new(0, 1),
            style: TypeStyle::new(super::FONT_SIZE_DEFAULT, LINE_HEIGHT),
            key: None,
            text_w: 0.,
            column_w: 0.,
            rows: 1,
            line_px: 0.,
            pending: Some(OpenAt::Top),
            anchor: 0,
            viewport: (0., 0.),
        }
    }

    // 换章的唯一入口。返回"状态是否变了"，让视图决定要不要重绘
    pub fn open(&mut self, opening: Opening) -> bool {
        let Opening {
            book,
            chapter,
            total,
            paras,
            before,
            book_bytes,
            at,
        } = opening;

        let same_chapter = self
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.book == book && loaded.number == chapter.number);

        if let Some(loaded) = self.loaded.as_mut() {
            // 同一章重进（例如只刷新总章数）不该把读到哪了冲掉
            loaded.total = total;
            loaded.before = before;
            loaded.book_bytes = book_bytes;
            if same_chapter && self.pending.is_none() {
                return false;
            }
        }

        self.loaded = Some(Loaded {
            book,
            number: chapter.number,
            title: chapter
                .title
                .clone()
                .unwrap_or_else(|| format!("第 {} 章", chapter.number)),
            total,
            paras,
            before,
            book_bytes,
        });
        self.invalidate(at, 0);
        true
    }

    // 改字号：只记新值 + 让行表作废。保位在下次排版时按"顶部行首字节"重找
    pub fn set_font_size(&mut self, size: f32) -> bool {
        let size = size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX).round();
        if (size - self.style.font_size).abs() < f32::EPSILON {
            return false;
        }
        self.style.font_size = size;
        // 锚点取当前窗口顶部那一行的行首字节，不取中心：
        // 这样已读内容一定还在上方，未读内容不会被字号放大挤出去
        let anchor = self.top_byte();
        self.invalidate(OpenAt::Top, anchor);
        true
    }

    // 窗口尺寸变了。返回是否真的变了：没变就不必插一帧
    pub fn sync_viewport(&mut self, width: f32, height: f32) -> bool {
        if (width - self.viewport.0).abs() < 0.5 && (height - self.viewport.1).abs() < 0.5 {
            return false;
        }
        if self.pending.is_none() {
            self.anchor = self.top_byte();
            self.pending = Some(OpenAt::Top);
        }
        self.key = None;
        true
    }

    // 行表作废，等下一次 layout 按 `at` 定位
    fn invalidate(&mut self, at: OpenAt, anchor: u32) {
        self.metrics = ChapterMetrics::new();
        self.measured = 0;
        self.key = None;
        self.pending = Some(at);
        self.anchor = anchor;
    }

    // 排版 + 定位。窗口尺寸或字号变了才重来，否则只在贴近已量末尾时补量
    pub fn layout(&mut self, window: &mut Window, ink: Hsla) {
        let viewport = window.viewport_size();
        let window_w = f32::from(viewport.width);
        let window_h = f32::from(viewport.height);
        self.viewport = (window_w, window_h);

        // 正文占满宽度，只留内边距
        let column_w = (window_w - 2. * PAD_X).max(1.);
        let text_w = (column_w - 2. * PAD_X).max(1.);
        let body_h = window_h - chrome::TITLEBAR_H - 2. * PAD_Y;
        if body_h <= 0. {
            return;
        }

        self.line_px = self.style.line_px();
        self.rows = layout::rows_per_page(body_h, self.line_px);
        self.text_w = text_w;
        self.column_w = column_w;

        let key = LayoutKey {
            text_w,
            rows: self.rows,
            line_px: self.line_px,
        };
        if self.key == Some(key) && self.pending.is_none() {
            self.ensure_measured(window, ink, self.window.row_start + self.rows);
            return;
        }
        // 排版参数变了却没收到"要重排"的指令（例如窗口刚被拉大），
        // 也要自己按顶部行首字节保位，否则行表会停在旧的宽度上
        if self.key != Some(key) {
            if self.pending.is_none() {
                self.anchor = self.top_byte();
                self.pending = Some(OpenAt::Top);
            }
            self.metrics = ChapterMetrics::new();
            self.measured = 0;
        }
        self.key = Some(key);

        match self.pending.take() {
            Some(OpenAt::Bottom) => {
                // 反向跨章要知道这一章到底有多少行，只能量完，
                // 然后落到"顺读时的那一屏"——这样 A → B → A 画面完全一致
                self.metrics = ChapterMetrics::new();
                self.measured = 0;
                self.ensure_measured(window, ink, usize::MAX);
                self.window = layout::last_screen(&self.metrics, self.rows);
            }
            Some(OpenAt::Top) => {
                let anchor = std::mem::take(&mut self.anchor);
                self.metrics = ChapterMetrics::new();
                self.measured = 0;
                self.ensure_measured(window, ink, self.rows * MEASURE_SCREENS);
                self.window = layout::window_at(&self.metrics, anchor, self.rows);
            }
            None => {}
        }
    }

    // 章内翻页。越界只报 Cross，换章是上层的事
    pub fn turn(&mut self, forward: bool, window: &mut Window, ink: Hsla) -> Cross {
        if forward {
            // 先把下一页量出来，否则会把"还没量"当成"没有内容"
            self.ensure_measured(window, ink, self.window.row_start + self.rows + 1);
        }
        let (next, cross) = layout::turn(self.window, forward, self.metrics.row_count());
        if cross == Cross::Stay && next != self.window {
            self.window = next;
        }
        cross
    }

    // 量行：按段落顺序往下量，直到够 `target_rows` 行（`usize::MAX` = 量到底）
    fn ensure_measured(&mut self, window: &mut Window, ink: Hsla, target_rows: usize) {
        if self.metrics.is_complete() {
            return;
        }
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };

        let font = font(FONT_FAMILY);
        let size = px(self.style.font_size);
        let width = px(self.text_w);

        while self.measured < loaded.paras.len() && self.metrics.row_count() < target_rows {
            let para = &loaded.paras[self.measured];
            let starts = visual_line_starts(window, &para.text, size, width, font.clone(), ink);
            let rows: Vec<u32> = starts.into_iter().map(|start| para.start + start).collect();
            self.metrics.push_rows(&rows);
            // 段末的那一行留白也算一行：行表按"行号 × 行高"推位置，
            // 少记这一行，画面就会比模型往上跑，最后一行被切掉半截
            self.metrics.push_gap(para.start + para.text.len() as u32);
            self.measured += 1;
        }
        if self.measured >= loaded.paras.len() {
            self.metrics.seal();
        }
    }

    // 整本书的进度：下半颗胶囊要用，UI 不自己算
    pub fn progress(&self) -> (String, f32) {
        let percent = layout::percent(self.before(), self.top_byte(), self.book_bytes());
        (self.title().to_owned(), percent)
    }

    pub fn top_byte(&self) -> u32 {
        self.metrics.row_start(self.window.row_start).unwrap_or(0)
    }

    pub fn title(&self) -> &str {
        self.loaded
            .as_ref()
            .map_or("", |loaded| loaded.title.as_str())
    }

    pub fn chapter(&self) -> u32 {
        self.loaded.as_ref().map_or(0, |loaded| loaded.number)
    }

    pub fn book(&self) -> Option<BookId> {
        self.loaded.as_ref().map(|loaded| loaded.book.clone())
    }

    pub fn chapter_total(&self) -> u32 {
        self.loaded.as_ref().map_or(0, |loaded| loaded.total)
    }

    pub fn before(&self) -> u32 {
        self.loaded.as_ref().map_or(0, |loaded| loaded.before)
    }

    pub fn book_bytes(&self) -> u64 {
        self.loaded
            .as_ref()
            .map_or(0, |loaded| u64::from(loaded.book_bytes))
    }

    pub fn is_empty(&self) -> bool {
        self.loaded
            .as_ref()
            .is_none_or(|loaded| loaded.paras.is_empty())
    }

    pub fn paras(&self) -> &[Paragraph] {
        self.loaded
            .as_ref()
            .map_or(&[][..], |loaded| loaded.paras.as_slice())
    }

    pub fn measured(&self) -> usize {
        self.measured
    }

    pub fn window(&self) -> RowWindow {
        self.window
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn line_px(&self) -> f32 {
        self.line_px
    }

    pub fn column_w(&self) -> f32 {
        self.column_w
    }

    pub fn font_size(&self) -> f32 {
        self.style.font_size
    }

    pub fn page_height(&self) -> f32 {
        PAD_Y + self.rows as f32 * self.line_px
    }

    pub fn row_offset(&self) -> f32 {
        self.window.row_start as f32 * self.line_px
    }

    pub fn row_count(&self) -> usize {
        self.metrics.row_count()
    }

    pub fn row_bytes(&self) -> &[u32] {
        self.metrics.row_starts()
    }

    pub fn paragraph_start(&self, index: usize) -> u32 {
        self.loaded
            .as_ref()
            .and_then(|loaded| loaded.paras.get(index))
            .map_or(0, |para| para.start)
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
    color: Hsla,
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
        // 量不出来就当一行：宁可少画，也不要画出错位的行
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
