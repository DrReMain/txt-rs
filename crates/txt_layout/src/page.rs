use core::ops::Range;

use txt_doc::doc::Doc;

use crate::line::LineBox;
use crate::measure::Measure;

/// 一个块在章内占的行区间。
#[derive(Debug, Clone, PartialEq)]
pub struct BlockSpan {
    pub block: usize,
    pub lines: Range<usize>,
}

/// 一页：章内行区间 + 它在章内的垂直起点与高度。
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub lines: Range<usize>,
    pub top: f32,
    pub height: f32,
}

/// 一章的排版结果。行与页都只覆盖这一章，不跨章。
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterLayout {
    pub lines: Vec<LineBox>,
    pub blocks: Vec<BlockSpan>,
    pub pages: Vec<Page>,
    pub line_height: f32,
}

impl ChapterLayout {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// 章内行的垂直起点（相对本章首行顶端）。
    pub fn top_of_line(&self, index: usize) -> Option<f32> {
        let page = self.pages.iter().find(|page| page.lines.contains(&index))?;
        Some(page.top + (index - page.lines.start) as f32 * self.line_height)
    }

    /// 某个章内行属于第几页。
    pub fn page_of_line(&self, index: usize) -> Option<usize> {
        self.pages
            .iter()
            .position(|page| page.lines.contains(&index))
    }

    /// 章内总高（含最后一行）。
    pub fn total_height(&self) -> f32 {
        self.lines.len() as f32 * self.line_height
    }

    /// 全书字节偏移落在第几行。半开区间语义：行终点属于下一行；章末尾之后返回 `None`。
    pub fn line_at(&self, offset: u32) -> Option<usize> {
        if offset >= self.lines.last()?.end() {
            return None;
        }

        let index = self.lines.partition_point(|line| line.end() <= offset);
        let line = self.lines.get(index)?;
        debug_assert!(
            line.contains(offset),
            "行表出现缝隙：偏移 {offset} 不在任何行内"
        );
        Some(index)
    }

    /// 第几行的起始字节偏移。
    pub fn offset_of_line(&self, index: usize) -> Option<u32> {
        Some(self.lines.get(index)?.start())
    }

    /// 偏移对应的垂直位置，供"记位置 → 重排后回位"用。
    pub fn y_of_offset(&self, offset: u32) -> Option<f32> {
        self.top_of_line(self.line_at(offset)?)
    }

    /// 章内某个垂直位置落在第几行。
    pub fn line_at_y(&self, y: f32) -> Option<usize> {
        if y < 0.0 || y >= self.total_height() {
            return None;
        }

        let page = self.pages.iter().find(|page| y < page.top + page.height)?;
        let step = ((y - page.top) / self.line_height) as usize;
        Some((page.lines.start + step).min(page.lines.end - 1))
    }

    /// 偏移落在第几页。
    pub fn page_of_offset(&self, offset: u32) -> Option<usize> {
        self.page_of_line(self.line_at(offset)?)
    }

    /// 第 `line` 行属于哪个块。
    pub fn block_of_line(&self, line: usize) -> Option<usize> {
        self.blocks
            .iter()
            .find(|span| span.lines.contains(&line))
            .map(|span| span.block)
    }

    /// 第 `block` 个块占哪几行。
    pub fn lines_of_block(&self, block: usize) -> Option<Range<usize>> {
        self.blocks
            .iter()
            .find(|span| span.block == block)
            .map(|span| span.lines.clone())
    }
}

/// 把 `doc` 的第 `blocks` 个块区间（一章）排成行并堆成页。
///
/// 行区间是**全书绝对字节偏移**（块起点 + 段内偏移），这样上层不用再算基址。
pub fn layout_chapter(
    doc: &Doc<'_>,
    blocks: Range<usize>,
    measure: &mut dyn Measure,
    width: f32,
    height: f32,
) -> ChapterLayout {
    let line_height = measure.line_height();
    let mut lines: Vec<LineBox> = Vec::new();
    let mut spans: Vec<BlockSpan> = Vec::new();

    for index in blocks {
        let Some(block) = doc.block(index) else {
            break;
        };
        let Some(text) = doc.slice(index) else {
            break;
        };

        let base = block.start();
        let first = lines.len();

        for line in measure.wrap(text, width) {
            lines.push(LineBox::new(
                base + line.start()..base + line.end(),
                line.width,
            ));
        }

        spans.push(BlockSpan {
            block: index,
            lines: first..lines.len(),
        });

        debug_assert_eq!(
            lines.last().map(LineBox::end),
            Some(block.end()),
            "块的最后一行必须结束在块的终点"
        );
    }

    let pages = paginate(&lines, line_height, height);

    debug_assert!(
        pages
            .iter()
            .all(|page| page.height <= height + 0.5 || page.lines.len() == 1),
        "一页要么装得下，要么只含一行（超高的单行必须独占一页）"
    );

    ChapterLayout {
        lines,
        blocks: spans,
        pages,
        line_height,
    }
}

fn paginate(lines: &[LineBox], line_height: f32, height: f32) -> Vec<Page> {
    if lines.is_empty() {
        return Vec::new();
    }

    let mut pages: Vec<Page> = Vec::new();
    let mut page_start = 0usize;
    let mut page_top = 0.0f32;
    let mut used = 0.0f32;

    for index in 0..lines.len() {
        if used + line_height > height && index > page_start {
            pages.push(Page {
                lines: page_start..index,
                top: page_top,
                height: used,
            });
            page_top += used;
            page_start = index;
            used = 0.0;
        }
        used += line_height;
    }

    pages.push(Page {
        lines: page_start..lines.len(),
        top: page_top,
        height: used,
    });

    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use txt_core::pattern::SplitRules;
    use txt_doc::block::BlockKind;

    use crate::fake::FakeMeasure;

    /// 每字 10px、行高 20px、宽度足够宽（每段一行）。
    fn measure() -> FakeMeasure {
        FakeMeasure::new(10.0, 20.0)
    }

    fn doc(text: &str) -> Doc<'_> {
        Doc::new(text, &SplitRules::default())
    }

    fn layout<'a>(doc: &'a Doc<'a>, count: usize, height: f32) -> ChapterLayout {
        let mut m = measure();
        layout_chapter(doc, 0..count, &mut m, 1000.0, height)
    }

    #[test]
    fn empty_chapter_has_no_pages() {
        let doc = doc("");
        let layout = layout(&doc, 0, 60.0);

        assert!(layout.is_empty());
        assert!(layout.pages.is_empty());
    }

    #[test]
    fn one_paragraph_is_one_line_and_one_page() {
        let doc = doc("正文。");
        let layout = layout(&doc, 1, 60.0);

        assert_eq!(layout.lines.len(), 1);
        assert_eq!(layout.pages.len(), 1);
        assert_eq!(layout.pages[0].lines, 0..1);
        assert_eq!(layout.pages[0].height, 20.0);
    }

    #[test]
    fn pages_break_at_line_boundaries_without_overflow() {
        let doc = doc("一\n二\n三\n四\n五\n六\n七");
        let layout = layout(&doc, 7, 60.0);

        assert_eq!(layout.lines.len(), 7);
        assert_eq!(layout.pages.len(), 3);
        assert_eq!(layout.pages[0].lines, 0..3);
        assert_eq!(layout.pages[1].lines, 3..6);
        assert_eq!(layout.pages[2].lines, 6..7);
        for page in &layout.pages {
            assert!(page.height <= 60.0, "页高不能超过视口");
        }
    }

    #[test]
    fn pages_tile_the_whole_chapter() {
        let doc = doc("一\n二\n三\n四\n五");
        let layout = layout(&doc, 5, 40.0);

        let mut expected = 0usize;
        for page in &layout.pages {
            assert_eq!(page.lines.start, expected);
            expected = page.lines.end;
        }
        assert_eq!(expected, layout.lines.len());
    }

    #[test]
    fn page_tops_accumulate() {
        let doc = doc("一\n二\n三\n四");
        let layout = layout(&doc, 4, 40.0);

        assert_eq!(layout.pages[0].top, 0.0);
        assert_eq!(layout.pages[1].top, 40.0);
        assert_eq!(layout.top_of_line(2), Some(40.0));
        assert_eq!(layout.top_of_line(3), Some(60.0));
    }

    #[test]
    fn a_line_taller_than_the_page_still_gets_its_own_page() {
        let mut m = FakeMeasure::new(10.0, 200.0);
        let doc = doc("一\n二");
        let layout = layout_chapter(&doc, 0..2, &mut m, 1000.0, 50.0);

        assert_eq!(layout.pages.len(), 2, "超高的行各占一页，不能产生空页");
        assert_eq!(layout.pages[0].lines, 0..1);
        assert_eq!(layout.pages[1].lines, 1..2);
    }

    #[test]
    fn line_ranges_are_absolute_book_offsets() {
        let text = "第1章 甲\n正文一。";
        let doc = doc(text);
        let layout = layout(&doc, 2, 60.0);

        assert_eq!(layout.blocks.len(), 2);
        assert_eq!(layout.lines[0].range, 0..12, "标题行含行尾");
        assert_eq!(layout.lines[1].range, 12..24, "正文行接着标题之后");
    }

    #[test]
    fn blank_block_occupies_one_line() {
        let doc = doc("一\n\n二");
        let layout = layout(&doc, 3, 60.0);

        assert_eq!(layout.lines.len(), 3, "空行块也要占一行");
        assert_eq!(layout.blocks[1].lines, 1..2);

        let blank = &layout.lines[1];
        assert_eq!(blank.width, 0.0, "空行没有可见宽度");
        let slice = &doc.text()[blank.start() as usize..blank.end() as usize];
        assert_eq!(slice, "\n", "空行块只覆盖换行符");
    }

    #[test]
    fn each_block_lines_end_at_its_own_end() {
        let text = "第1章 甲\n\n正文。";
        let doc = doc(text);
        let layout = layout(&doc, 3, 60.0);

        for span in &layout.blocks {
            let block = doc.block(span.block).unwrap();
            let last = &layout.lines[span.lines.end - 1];
            assert_eq!(last.end(), block.end(), "块末行必须收到块终点");
        }
        assert_eq!(layout.blocks[0].lines.start, 0);
        assert_eq!(layout.blocks.last().unwrap().lines.end, layout.lines.len());
    }

    #[test]
    fn page_of_line_matches_pages() {
        let doc = doc("一\n二\n三\n四\n五");
        let layout = layout(&doc, 5, 40.0);

        assert_eq!(layout.page_of_line(0), Some(0));
        assert_eq!(layout.page_of_line(2), Some(1));
        assert_eq!(layout.page_of_line(4), Some(2));
        assert_eq!(layout.page_of_line(5), None);
    }

    #[test]
    fn total_height_covers_all_lines() {
        let doc = doc("一\n二\n三");
        let layout = layout(&doc, 3, 100.0);

        assert_eq!(layout.total_height(), 60.0);
        assert_eq!(layout.line_height, 20.0);
    }

    #[test]
    fn heading_blocks_are_laid_out_like_any_other() {
        let doc = doc("第1章 甲\n正文。");
        let layout = layout(&doc, 2, 60.0);

        assert_eq!(doc.block(0).unwrap().kind, BlockKind::Heading);
        assert_eq!(layout.blocks[0].lines, 0..1);
        assert_eq!(layout.blocks[1].lines, 1..2);
    }

    #[test]
    fn line_at_takes_a_line_and_its_last_byte() {
        let doc = doc("第1章 甲\n正文一。");
        let layout = layout(&doc, 2, 60.0);

        assert_eq!(layout.line_at(0), Some(0));
        assert_eq!(layout.line_at(11), Some(0), "行内最后一个字节");
        assert_eq!(layout.line_at(12), Some(1), "行终点属于下一行");
        assert_eq!(layout.line_at(23), Some(1));
    }

    #[test]
    fn line_at_rejects_offsets_past_the_chapter() {
        let doc = doc("第1章 甲\n正文一。");
        let layout = layout(&doc, 2, 60.0);
        let end = layout.lines.last().unwrap().end();

        assert_eq!(layout.line_at(end), None);
        assert_eq!(layout.line_at(end + 1), None);
        assert_eq!(layout.line_at(u32::MAX), None);
    }

    #[test]
    fn line_at_on_empty_chapter_is_none() {
        let doc = doc("");
        let layout = layout(&doc, 0, 60.0);

        assert_eq!(layout.line_at(0), None);
        assert_eq!(layout.offset_of_line(0), None);
    }

    #[test]
    fn every_non_empty_line_round_trips_through_its_start() {
        let doc = doc("第1章 甲\n正文一。\n\n正文二。");
        let layout = layout(&doc, 4, 60.0);

        for (index, line) in layout.lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let offset = layout.offset_of_line(index).unwrap();
            assert_eq!(
                layout.line_at(offset),
                Some(index),
                "行 {index} 的首字节应定位回本行"
            );
        }
    }

    #[test]
    fn y_of_offset_matches_top_of_line() {
        let doc = doc("一\n二\n三\n四");
        let layout = layout(&doc, 4, 40.0);

        assert_eq!(layout.y_of_offset(0), Some(0.0));
        assert_eq!(layout.y_of_offset(4), Some(20.0), "第二行起点在 20px");
        assert_eq!(layout.y_of_offset(8), Some(40.0));
        assert_eq!(layout.y_of_offset(100), None, "章外偏移没有垂直位置");
    }

    #[test]
    fn line_at_y_maps_vertical_positions_to_lines() {
        let doc = doc("一\n二\n三\n四");
        let layout = layout(&doc, 4, 40.0);

        assert_eq!(layout.line_at_y(0.0), Some(0));
        assert_eq!(layout.line_at_y(19.0), Some(0));
        assert_eq!(layout.line_at_y(20.0), Some(1));
        assert_eq!(layout.line_at_y(41.0), Some(2));
        assert_eq!(layout.line_at_y(80.0), None, "越过章末");
        assert_eq!(layout.line_at_y(-1.0), None);
    }

    #[test]
    fn page_of_offset_agrees_with_page_of_line() {
        let doc = doc("一\n二\n三\n四\n五");
        let layout = layout(&doc, 5, 40.0);

        assert_eq!(layout.page_of_offset(0), Some(0));
        assert_eq!(layout.page_of_offset(8), Some(1));
        assert_eq!(layout.page_of_offset(16), Some(2));
        assert_eq!(layout.page_of_offset(100), None);
    }

    #[test]
    fn block_lookup_is_consistent_with_spans() {
        let doc = doc("第1章 甲\n正文一。\n\n正文二。");
        let layout = layout(&doc, 4, 60.0);

        for span in &layout.blocks {
            assert_eq!(layout.lines_of_block(span.block), Some(span.lines.clone()));
            for line in span.lines.clone() {
                assert_eq!(
                    layout.block_of_line(line),
                    Some(span.block),
                    "行 {line} 应属于块 {}",
                    span.block
                );
            }
        }
        assert_eq!(layout.block_of_line(layout.lines.len()), None);
    }
}
