use txt_core::model::ChapterMeta;
use txt_core::pattern::SplitRules;
use txt_core::split::split;
use txt_doc::block::BlockKind;
use txt_doc::doc::Doc;
use txt_layout::measure::Measure;
use txt_layout::page::{ChapterLayout, layout_chapter};

/// 章首页的标题块比一行正文多占的高度。排版时先把这块地方扣掉，画的时候再补回来。
pub const TITLE_EXTRA: f32 = 78.0;
/// 段与段之间多留的空（设计稿是 .55em，18px 字号约 10px）。
pub const PARA_GAP: f32 = 10.0;

/// 一章的排版结果，外加每块的类型（标题要换字号，正文不用）。
///
/// 行的字节区间是**本章内**偏移（排版时只喂了本章的切片），所以画字前先取本章正文。
pub struct ChapterView {
    pub layout: ChapterLayout,
    pub kinds: Vec<BlockKind>,
    /// 本章开头是不是标题块（决定章首页要不要画大字标题）
    pub opener: bool,
}

impl ChapterView {
    pub fn lines(&self) -> usize {
        self.layout.lines.len()
    }

    pub fn pages(&self) -> usize {
        self.layout.pages.len()
    }

    /// 章内第 `line` 行是不是标题行。
    pub fn is_heading(&self, line: usize) -> bool {
        self.layout
            .block_of_line(line)
            .and_then(|block| self.kinds.get(block))
            .is_some_and(|kind| kind.is_heading())
    }

    /// 这一行前面要留多少段距。只有"块的首行"才有。
    pub fn gap_before(&self, line: usize) -> f32 {
        let starts_block = self
            .layout
            .blocks
            .iter()
            .any(|span| span.lines.start == line);
        if starts_block && line > 0 {
            PARA_GAP
        } else {
            0.0
        }
    }
}

struct Chapter {
    start: usize,
    end: usize,
    title: String,
}

struct Cached {
    chapter: usize,
    width: u32,
    height: u32,
    view: ChapterView,
}

/// 一本书的阅读状态：正文、章表、按章懒排版、当前页。
///
/// 一次只留一章的排版结果：翻页不重排，换章重排一次。整本排不动（20 MB 全量要几十毫秒到秒级），
/// 所以换章时的重排是这里唯一的成本。
pub struct Reader {
    title: String,
    text: String,
    chapters: Vec<Chapter>,
    measure: Box<dyn Measure>,
    font_size: f32,
    cached: Option<Cached>,
    chapter: usize,
    page: usize,
}

impl Reader {
    pub fn new(
        title: impl Into<String>,
        text: String,
        measure: Box<dyn Measure>,
        font_size: f32,
    ) -> Self {
        let rules = SplitRules::default();
        let meta = split(&text, &rules);
        let chapters = chapters_of(&text, &meta.chapters);

        Self {
            title: title.into(),
            text,
            chapters,
            measure,
            font_size,
            cached: None,
            chapter: 0,
            page: 0,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    pub fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    pub fn chapter(&self) -> usize {
        self.chapter
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn chapter_title(&self) -> &str {        self.chapters
            .get(self.chapter)
            .map(|chapter| chapter.title.as_str())
            .unwrap_or("")
    }

    /// 本章标题行的原文（含"第N章"前缀）。章名单独一段，标题行是完整一行，顶栏用这个。
    pub fn chapter_heading(&self) -> &str {
        let Some(chapter) = self.chapters.get(self.chapter) else {
            return "";
        };
        let text = &self.text[chapter.start..chapter.end];
        let head = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
        head.trim()
    }

    /// 当前章的正文切片，行偏移相对它。
    pub fn chapter_text(&self) -> &str {
        self.chapters
            .get(self.chapter)
            .map(|chapter| &self.text[chapter.start..chapter.end])
            .unwrap_or("")
    }

    /// 取当前章的排版，必要时重排一次。
    pub fn view(&mut self, width: f32, height: f32) -> &ChapterView {
        let width_px = quantize(width);
        let height_px = quantize(height);
        let hit = self
            .cached
            .as_ref()
            .is_some_and(|cached| {
                cached.chapter == self.chapter
                    && cached.width == width_px
                    && cached.height == height_px
            });

        if !hit {
            // 尺寸变了：先记住当前页首行的字节偏移，重排后按它找回同一段文字
            let anchor = self.anchor();

            let slice = {
                let chapter = &self.chapters[self.chapter];
                self.text[chapter.start..chapter.end].to_owned()
            };
            let doc = Doc::new(&slice, &SplitRules::default());
            let blocks = 0..doc.len();
            let opener = doc.block(0).is_some_and(|block| block.kind.is_heading());
            // 章首页要给大字标题腾地方：排版时先扣掉，画的时候再补
            let body_height = if opener {
                (height_px as f32 - TITLE_EXTRA).max(48.0)
            } else {
                height_px as f32
            };
            let mut layout = layout_chapter(
                &doc,
                blocks.clone(),
                self.measure.as_mut(),
                width_px as f32,
                body_height,
            );
            let kinds = blocks
                .filter_map(|index| doc.block(index).map(|block| block.kind))
                .collect();

            // 排版层按等行高分页，段距留不出来；这里按"段首多 10px"重新分一遍页
            repaginate(&mut layout, body_height);

            self.cached = Some(Cached {
                chapter: self.chapter,
                width: width_px,
                height: height_px,
                view: ChapterView {
                    layout,
                    kinds,
                    opener,
                },
            });

            // 重排后回位：锚点落在哪一页就停在哪一页（章换了就不做，页面是上层指定的）
            if let Some(anchor) = anchor
                && let Some(cached) = self.cached.as_ref()
            {
                self.page = cached.view.layout.page_of_offset(anchor).unwrap_or(0);
            }
            let pages = self.cached.as_ref().map(|c| c.view.pages()).unwrap_or(0);
            if pages > 0 {
                self.page = self.page.min(pages - 1);
            }
        }

        &self
            .cached
            .as_ref()
            .expect("上面刚保证有过一次排版")
            .view
    }

    /// 当前页首行的字节偏移（章内）。重排前后的"回位锚点"就是它。
    fn anchor(&self) -> Option<u32> {
        let cached = self.cached.as_ref()?;
        if cached.chapter != self.chapter {
            return None;
        }
        let page = cached.view.layout.pages.get(self.page)?;
        cached.view.layout.offset_of_line(page.lines.start)
    }

    /// 对外版的锚点：先确保排过版，再取当前页首行偏移。
    pub fn page_start_offset(&mut self, width: f32, height: f32) -> Option<u32> {
        let page_index = self.page;
        let view = self.view(width, height);
        let page = view.layout.pages.get(page_index)?;
        view.layout.offset_of_line(page.lines.start)
    }

    pub fn pages(&mut self, width: f32, height: f32) -> usize {
        self.view(width, height).pages()
    }

    /// 每章的标题行原文，目录侧栏用这个列表。空章也要给一项，否则序号会错位。
    pub fn chapter_titles(&self) -> Vec<String> {
        self.chapters
            .iter()
            .map(|chapter| chapter.title.clone())
            .collect()
    }

    /// 章首标题行拆成"序号 + 章名"两段。序号靠"标题行去掉章名"得到，
    /// 不再靠空格猜：`第1章长夜1` 这种没空格的写法也能拆对。
    pub fn chapter_head_parts(&self) -> (String, String) {
        let heading = self.chapter_heading();
        let title = self.chapter_title();

        if heading.is_empty() {
            return (String::new(), String::new());
        }
        if title.is_empty() || heading == title {
            return (String::new(), heading.to_owned());
        }
        if let Some(rest) = heading.strip_suffix(title) {
            let label = rest.trim();
            // 序号不会太长；剩下的部分过宽说明匹配错了，宁可整行当章名
            if !label.is_empty() && label.chars().count() <= 12 {
                return (label.to_owned(), title.to_owned());
            }
        }

        (String::new(), heading.to_owned())
    }

    /// 跳到某一章的首页。索引越界什么都不做（不抛、不夹到最后一章）。
    pub fn jump(&mut self, index: usize) {
        if index >= self.chapters.len() {
            return;
        }
        if index != self.chapter {
            self.chapter = index;
            self.cached = None;
        }
        self.page = 0;
    }

    /// 跳到某章内的字节偏移（用来恢复上次读到哪）。偏移落在章外就退回该章首页。
    pub fn seek(&mut self, chapter: usize, offset: u32, width: f32, height: f32) {
        if chapter >= self.chapters.len() {
            return;
        }
        self.chapter = chapter;
        self.cached = None;
        self.page = 0;

        let page = {
            let view = self.view(width, height);
            view.layout.page_of_offset(offset).unwrap_or(0)
        };
        let pages = self.pages(width, height);
        self.page = page.min(pages.saturating_sub(1));
    }

    /// 换字号：度量器跟着换，缓存作废。调用方负责在换之前记锚点、换之后 `seek` 回位。
    pub fn set_font_size(&mut self, font_size: f32, measure: Box<dyn Measure>) {
        self.font_size = font_size;
        self.measure = measure;
        self.cached = None;
    }

    /// 往后翻一页，翻到章尾就进下一章。到头了返回 false。
    pub fn next(&mut self, width: f32, height: f32) -> bool {
        let pages = self.pages(width, height);
        if self.page + 1 < pages {
            self.page += 1;
            return true;
        }

        let (chapter, page) = (self.chapter, self.page);
        for candidate in chapter + 1..self.chapters.len() {
            self.chapter = candidate;
            self.page = 0;
            if self.pages(width, height) > 0 {
                return true;
            }
        }

        // 没翻动：把游标还原，别停在空章上
        self.chapter = chapter;
        self.page = page;
        false
    }

    /// 往前翻一页，翻到章首就回上一章最后一页。到头了返回 false。
    pub fn prev(&mut self, width: f32, height: f32) -> bool {
        if self.page > 0 {
            self.page -= 1;
            return true;
        }

        let start_chapter = self.chapter;
        for candidate in (0..start_chapter).rev() {
            self.chapter = candidate;
            let pages = self.pages(width, height);
            if pages > 0 {
                self.page = pages - 1;
                return true;
            }
        }

        self.chapter = start_chapter;
        self.page = 0;
        false
    }

    /// 章内进度：当前页首行在章内的相对位置（0..1）。
    pub fn chapter_progress(&mut self, width: f32, height: f32) -> f32 {
        let total = self.chapter_text().len();
        let Some(offset) = self.page_start_offset(width, height) else {
            return 0.0;
        };
        fraction(offset as u64, total as u64)
    }

    /// 全书进度：本章起点 + 当前页首行偏移，除以全书字节数（0..1）。
    pub fn book_progress(&mut self, width: f32, height: f32) -> f32 {
        let base = self.chapters[self.chapter].start;
        let Some(offset) = self.page_start_offset(width, height) else {
            return 0.0;
        };
        fraction((base + offset as usize) as u64, self.text.len() as u64)
    }
}

fn chapters_of(text: &str, meta: &[ChapterMeta]) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = meta
        .iter()
        .map(|chapter| Chapter {
            start: chapter.start as usize,
            end: chapter.start as usize + chapter.len as usize,
            title: chapter.title.to_string(),
        })
        .collect();

    if chapters.is_empty() {
        chapters.push(Chapter {
            start: 0,
            end: text.len(),
            title: "正文".to_owned(),
        });
    }

    chapters
}

/// 按"段首多 10px"重排页：排版层只认等行高，段距得在这一层补上。
///
/// 约束：页与页必须无缝拼住所有行（行不能被吞掉），且每页实际高度不超过可用高度。
fn repaginate(layout: &mut ChapterLayout, height: f32) {
    if layout.lines.is_empty() {
        return;
    }

    let line_height = layout.line_height;
    let mut block_starts = vec![false; layout.lines.len()];
    for span in &layout.blocks {
        if let Some(flag) = block_starts.get_mut(span.lines.start) {
            *flag = true;
        }
    }

    let mut pages = Vec::new();
    let mut start = 0usize;
    let mut top = 0.0f32;
    let mut used = 0.0f32;

    for (index, starts) in block_starts.iter().enumerate() {
        let gap = if index > 0 && *starts {
            PARA_GAP
        } else {
            0.0
        };

        if index > start && used + gap + line_height > height + 0.5 {
            pages.push(txt_layout::Page {
                lines: start..index,
                top,
                height: used,
            });
            top += used;
            start = index;
            used = 0.0;
        }

        used += gap + line_height;
    }

    pages.push(txt_layout::Page {
        lines: start..layout.lines.len(),
        top,
        height: used,
    });

    layout.pages = pages;
}

fn quantize(value: f32) -> u32 {
    if value.is_finite() && value > 0.0 {
        value.round().min(u32::MAX as f32) as u32
    } else {
        0
    }
}

fn fraction(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    (part as f64 / whole as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    use txt_layout::fake::FakeMeasure;

    /// 每字 10px、行高 20px。宽 100 就是每行 10 个字，行数好数。
    fn reader() -> Reader {
        let text = "\
第一章 起点
正文一。
正文二。
第二章 转折
正文三。
正文四。
正文五。";
        Reader::new("测试书", text.to_owned(), Box::new(FakeMeasure::new(10.0, 20.0)), 10.0)
    }

    #[test]
    fn chapters_come_from_the_splitter() {
        let reader = reader();
        assert_eq!(reader.chapter_count(), 2);
        assert!(
            reader.chapter_title().contains("起点"),
            "章标题应当取自标题行，实际是 {:?}",
            reader.chapter_title()
        );
    }

    /// 40 行正文，足够把页数差拉开。
    fn long_reader() -> Reader {
        let mut text = String::from("第一章 起点\n");
        for index in 0..40 {
            text.push_str(&format!("第{index}行。\n"));
        }
        Reader::new(
            "长书",
            text,
            Box::new(FakeMeasure::new(10.0, 20.0)),
            10.0,
        )
    }

    #[test]
    fn page_height_decides_page_count() {
        let mut reader = long_reader();
        let tall = reader.pages(100.0, 400.0);
        let short = reader.pages(100.0, 120.0);
        assert!(tall < short, "页面越高页数越少：{tall} vs {short}");
        assert!(tall >= 1 && short >= 1);
    }

    #[test]
    fn pages_tile_every_line_even_with_paragraph_gaps() {
        let mut reader = long_reader();
        let height = 200.0;
        let _ = reader.view(100.0, height);
        let view = reader.cached.as_ref().map(|cached| &cached.view).unwrap();
        let total = view.layout.lines.len();

        let mut expected = 0usize;
        for page in &view.layout.pages {
            assert_eq!(page.lines.start, expected, "页与页之间不能漏行");
            expected = page.lines.end;
            assert!(
                page.height <= height + 0.5 || page.lines.len() == 1,
                "一页要么装得下，要么只含一行：{} > {height}",
                page.height
            );
        }
        assert_eq!(expected, total, "所有行都要被分到页里");
    }

    #[test]
    fn repaginate_accounts_for_paragraph_gaps() {
        use txt_layout::line::LineBox;
        use txt_layout::page::BlockSpan;

        let mut layout = ChapterLayout {
            lines: (0..4).map(|i| LineBox::new(i * 5..i * 5 + 5, 40.0)).collect(),
            blocks: vec![
                BlockSpan { block: 0, lines: 0..1 },
                BlockSpan { block: 1, lines: 1..2 },
                BlockSpan { block: 2, lines: 2..4 },
            ],
            pages: Vec::new(),
            line_height: 20.0,
        };

        repaginate(&mut layout, 50.0);

        assert_eq!(layout.pages.len(), 2, "段距把第二页提前切了");
        assert_eq!(layout.pages[0].lines, 0..2);
        assert_eq!(layout.pages[1].lines, 2..4);
        assert!(
            (layout.pages[0].height - 50.0).abs() < 0.01,
            "第一页含一处段距，正好 20+10+20"
        );
    }

    #[test]
    fn resizing_keeps_the_same_text_on_screen() {
        let mut reader = long_reader();
        reader.pages(100.0, 200.0);
        reader.next(100.0, 200.0);
        reader.next(100.0, 200.0);
        let anchor = reader.page_start_offset(100.0, 200.0).expect("首页有行");

        // 换成窄列：行更短、页更碎，但锚点那段必须还在当前页上
        let start = reader.page_start_offset(50.0, 200.0).expect("重排后仍有行");
        assert!(start <= anchor, "回位后页首不该跑到锚点之后：{start} > {anchor}");

        let page_index = reader.page();
        let view = reader.view(50.0, 200.0);
        let page = view.layout.pages.get(page_index).expect("页索引在范围内").clone();
        let line = view.layout.line_at(anchor).expect("锚点仍在行表里");
        assert!(
            page.lines.contains(&line),
            "锚点那行 {line} 不在当前页 {:?}",
            page.lines
        );
    }

    #[test]
    fn resizing_does_not_jump_to_the_first_page() {
        let mut reader = long_reader();
        reader.pages(100.0, 200.0);
        for _ in 0..3 {
            reader.next(100.0, 200.0);
        }
        assert!(reader.page() > 0);

        reader.view(60.0, 200.0);
        assert!(reader.page() > 0, "缩放后不该被打回章首");
    }

    #[test]
    fn shrinking_height_clamps_the_page_index() {
        let mut reader = long_reader();
        reader.pages(100.0, 400.0);
        while reader.next(100.0, 400.0) {}

        // 页面变高：页数变少，旧页号可能越界，必须夹住
        let pages = reader.pages(100.0, 900.0);
        assert!(reader.page() < pages.max(1));
    }

    #[test]
    fn jump_lands_on_the_first_page_of_the_target_chapter() {
        let mut reader = reader();
        reader.next(100.0, 200.0);
        assert_eq!(reader.chapter(), 1, "第一章只有一页，翻页会进第二章");

        reader.jump(0);
        assert_eq!(reader.chapter(), 0);
        assert_eq!(reader.page(), 0);
        assert!(reader.view(100.0, 200.0).opener, "跳回来还应该是章首页");
    }

    #[test]
    fn jump_out_of_range_changes_nothing() {
        let mut reader = reader();
        reader.jump(7);
        assert_eq!(reader.chapter(), 0, "越界不许被夹到最后一章");
        assert_eq!(reader.page(), 0);
    }

    #[test]
    fn chapter_titles_list_every_chapter() {
        let reader = reader();
        let titles = reader.chapter_titles();
        assert_eq!(titles.len(), reader.chapter_count());
        assert_eq!(titles[0], "起点", "章表只存章名，序号由目录自己排");
    }

    #[test]
    fn chapter_head_parts_split_by_the_chapter_table() {
        let reader = reader();
        assert_eq!(
            reader.chapter_head_parts(),
            ("第一章".to_owned(), "起点".to_owned())
        );

        // 没空格的写法也要拆对：把标题行减去章名，剩下的就是序号
        let tight = Reader::new(
            "测试书",
            "第3章长夜1\n正文一。\n正文二。".to_owned(),
            Box::new(FakeMeasure::new(10.0, 20.0)),
            10.0,
        );
        assert_eq!(
            tight.chapter_head_parts(),
            ("第3章".to_owned(), "长夜1".to_owned())
        );

        // 章表里没有章名（整行就是标题）时，不硬拆，整行当章名
        let bare = Reader::new(
            "测试书",
            "序章\n正文一。".to_owned(),
            Box::new(FakeMeasure::new(10.0, 20.0)),
            10.0,
        );
        let (label, name) = bare.chapter_head_parts();
        assert!(label.is_empty(), "拆不出序号就别拆，实际 {label:?}");
        assert!(!name.is_empty());
    }

    #[test]
    fn seek_lands_on_the_page_holding_the_offset() {
        let mut reader = reader();
        let offset = {
            let view = reader.view(100.0, 200.0);
            view.layout.pages[0]
                .lines
                .end
                .checked_sub(1)
                .and_then(|line| view.layout.lines.get(line))
                .map(|line| line.start())
                .expect("首页有行")
        };

        reader.seek(0, offset, 100.0, 200.0);

        let page_index = reader.page();
        let view = reader.view(100.0, 200.0);
        let page = &view.layout.pages[page_index];
        let line = view.layout.line_at(offset).expect("偏移仍在行表里");
        assert!(page.lines.contains(&line), "seek 应该落在含该偏移的页上");
    }

    #[test]
    fn seek_to_a_missing_chapter_is_ignored() {
        let mut reader = reader();
        reader.seek(99, 10, 100.0, 200.0);
        assert_eq!(reader.chapter(), 0);
        assert_eq!(reader.page(), 0);
    }

    #[test]
    fn font_size_change_keeps_the_cached_chapter_but_repaginates() {
        let mut reader = reader();
        let before = reader.view(100.0, 200.0).layout.line_height;

        reader.set_font_size(21.0, Box::new(FakeMeasure::new(12.0, 26.0)));
        let after = reader.view(100.0, 200.0).layout.line_height;

        assert_eq!(reader.font_size(), 21.0);
        assert_ne!(before, after, "换字号必须按新的度量重排：{before} → {after}");
        assert_eq!(after, 26.0);
    }

    #[test]
    fn chapter_opener_reserves_room_for_the_title() {
        let mut reader = reader();
        assert!(reader.view(100.0, 200.0).opener, "第一章开头是标题块");
        assert!(
            !reader.view(100.0, 200.0).layout.lines.is_empty(),
            "扣掉标题额外高度后仍要有正文行"
        );
    }

    #[test]
    fn next_crosses_into_the_next_chapter() {
        let mut reader = reader();
        assert_eq!((reader.chapter(), reader.page()), (0, 0));

        assert!(reader.next(100.0, 140.0));
        assert_eq!((reader.chapter(), reader.page()), (0, 1));

        assert!(reader.next(100.0, 140.0));
        assert_eq!((reader.chapter(), reader.page()), (1, 0), "章尾应当进下一章首屏");
    }

    #[test]
    fn prev_walks_back_to_the_last_page_of_the_previous_chapter() {
        let mut reader = reader();
        reader.next(100.0, 140.0);
        reader.next(100.0, 140.0);

        assert!(reader.prev(100.0, 140.0));
        assert_eq!((reader.chapter(), reader.page()), (0, 1));

        assert!(reader.prev(100.0, 140.0));
        assert_eq!((reader.chapter(), reader.page()), (0, 0));

        assert!(!reader.prev(100.0, 140.0), "全书首屏不该翻动");
        assert_eq!((reader.chapter(), reader.page()), (0, 0));
    }

    #[test]
    fn next_stops_at_the_end_of_the_book() {
        let mut reader = reader();
        let mut steps = 0;
        while reader.next(100.0, 20.0) {
            steps += 1;
            assert!(steps < 100, "翻页应当有界");
        }

        let last = reader.pages(100.0, 20.0) - 1;
        assert_eq!(
            (reader.chapter(), reader.page()),
            (1, last),
            "翻到头应当停在最后一页"
        );
    }

    #[test]
    fn progress_grows_from_start_to_end() {
        let mut reader = reader();
        let start = reader.book_progress(100.0, 20.0);
        assert_eq!(start, 0.0);

        while reader.next(100.0, 20.0) {}
        let end = reader.book_progress(100.0, 20.0);
        assert!(end > 0.6 && end < 1.0, "末页进度应当接近 1，实际 {end}");
    }

    #[test]
    fn chapter_progress_restarts_in_each_chapter() {
        let mut reader = reader();
        assert_eq!(reader.chapter_progress(100.0, 20.0), 0.0);

        reader.next(100.0, 20.0);
        assert!(reader.chapter_progress(100.0, 20.0) > 0.0);

        while reader.chapter() == 0 && reader.next(100.0, 20.0) {}
        assert_eq!(reader.chapter_progress(100.0, 20.0), 0.0, "换章后章内进度归零");
    }

    #[test]
    fn view_survives_without_panic_on_tiny_height() {
        let mut reader = reader();
        assert!(reader.pages(100.0, 5.0) >= 1, "高度再小也得有一页，不能是 0");
    }
}
