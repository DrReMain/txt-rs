use core::ops::Range;

use txt_core::pattern::SplitRules;

use crate::block::Block;
use crate::head;

/// 一本已经切好块的书。
///
/// 借用原文而不复制：客户端自己持有 `String`，`Doc` 只是它上面的一层索引。
/// 这样"原文一份、块表一份"，不会出现两份文本互相不同步的问题。
#[derive(Debug, Clone)]
pub struct Doc<'a> {
    text: &'a str,
    blocks: Vec<Block>,
}

impl<'a> Doc<'a> {
    pub fn new(text: &'a str, rules: &SplitRules) -> Self {
        let blocks = head::split(text, rules);

        debug_assert_eq!(
            blocks.last().map(Block::end),
            if text.is_empty() {
                None
            } else {
                Some(text.len() as u32)
            },
            "块序列必须覆盖到文本末尾"
        );

        Self { text, blocks }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }

    /// 偏移落在第几块。半开区间语义：块的终点属于下一块；等于全文长度返回 `None`。
    pub fn block_at(&self, offset: u32) -> Option<usize> {
        if offset >= self.text.len() as u32 {
            return None;
        }

        let index = self.blocks.partition_point(|block| block.end() <= offset);

        let block = self.blocks.get(index)?;
        debug_assert!(
            block.contains(offset),
            "块表出现缝隙：偏移 {offset} 不在任何块内"
        );
        Some(index)
    }

    /// 从第 `index` 块开始的可见窗口候选。取几块由排版层按窗口高度决定。
    pub fn blocks_from(&self, index: usize) -> &[Block] {
        &self.blocks[index.min(self.blocks.len())..]
    }

    /// 原文字节区间（带行尾符）。
    pub fn slice(&self, index: usize) -> Option<&'a str> {
        let block = self.blocks.get(index)?;
        Some(&self.text[block.start() as usize..block.end() as usize])
    }

    /// 去掉行尾符之后的文本，排版层画字用这个。
    pub fn plain(&self, index: usize) -> Option<&'a str> {
        Some(self.slice(index)?.trim_end_matches(['\r', '\n']))
    }

    /// 第 `index` 块之后的第一条标题块。
    pub fn heading_after(&self, index: usize) -> Option<usize> {
        let from = index.saturating_add(1);
        self.blocks
            .get(from..)?
            .iter()
            .position(|block| block.kind.is_heading())
            .map(|offset| from + offset)
    }

    /// 覆盖某段字节区间的块下标范围，供"按偏移取一屏"的场景用。
    pub fn indices_covering(&self, range: Range<u32>) -> Option<Range<usize>> {
        if range.is_empty() {
            return None;
        }
        let start = self.block_at(range.start)?;
        let end = self.block_at(range.end - 1)?;
        Some(start..end + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockKind;

    const BOOK: &str = "第1章 甲\n正文一。\n第2章 乙\n正文二。";

    fn doc() -> Doc<'static> {
        Doc::new(BOOK, &SplitRules::default())
    }

    #[test]
    fn empty_text_has_no_blocks() {
        let doc = Doc::new("", &SplitRules::default());

        assert!(doc.is_empty());
        assert_eq!(doc.len(), 0);
        assert_eq!(doc.block_at(0), None);
        assert_eq!(doc.blocks_from(0).len(), 0);
    }

    #[test]
    fn block_at_maps_offsets_to_blocks() {
        let doc = doc();

        assert_eq!(doc.len(), 4);
        assert_eq!(doc.block_at(0), Some(0));
        assert_eq!(doc.block_at(11), Some(0), "块内最后一个字节仍属本块");
        assert_eq!(doc.block_at(12), Some(1));
        assert_eq!(doc.block_at(36), Some(2));
        assert_eq!(doc.block_at(48), Some(3), "末块最后一个字节");
    }

    #[test]
    fn boundary_belongs_to_the_next_block() {
        let doc = doc();

        let first_end = doc.block(0).unwrap().end();
        assert_eq!(doc.block_at(first_end - 1), Some(0));
        assert_eq!(doc.block_at(first_end), Some(1), "终点属于下一块");
    }

    #[test]
    fn offsets_past_end_are_none() {
        let doc = doc();
        let len = doc.text().len() as u32;

        assert_eq!(doc.block_at(len), None);
        assert_eq!(doc.block_at(len + 1), None);
        assert_eq!(doc.block_at(u32::MAX), None);
    }

    #[test]
    fn slice_keeps_terminal_and_plain_strips_it() {
        let doc = doc();

        assert_eq!(doc.slice(0), Some("第1章 甲\n"));
        assert_eq!(doc.plain(0), Some("第1章 甲"));
        assert_eq!(doc.plain(1), Some("正文一。"));
        assert_eq!(doc.plain(4), None);
    }

    #[test]
    fn slices_rebuild_the_text() {
        let doc = doc();

        let rebuilt: String = (0..doc.len())
            .filter_map(|index| doc.slice(index))
            .collect();

        assert_eq!(rebuilt, BOOK, "块切片必须能无损拼回原文");
    }

    #[test]
    fn blocks_from_clamps_out_of_range_index() {
        let doc = doc();

        assert_eq!(doc.blocks_from(0).len(), 4);
        assert_eq!(doc.blocks_from(2).len(), 2);
        assert_eq!(doc.blocks_from(4).len(), 0);
        assert_eq!(doc.blocks_from(usize::MAX).len(), 0);
    }

    #[test]
    fn heading_after_finds_the_next_heading() {
        let doc = doc();

        assert_eq!(doc.heading_after(0), Some(2));
        assert_eq!(doc.heading_after(2), None);
        assert_eq!(doc.heading_after(usize::MAX), None);
    }

    #[test]
    fn indices_covering_spans_whole_blocks() {
        let doc = doc();

        assert_eq!(doc.indices_covering(0..49), Some(0..4));
        assert_eq!(doc.indices_covering(13..14), Some(1..2));
        assert_eq!(doc.indices_covering(11..12), Some(0..1));
        assert_eq!(doc.indices_covering(49..49), None, "空区间无意义");
    }

    #[test]
    fn headings_and_paragraphs_stay_distinguishable() {
        let doc = doc();
        let kinds: Vec<BlockKind> = doc.blocks().iter().map(|block| block.kind).collect();

        assert_eq!(
            kinds,
            vec![
                BlockKind::Heading,
                BlockKind::Paragraph,
                BlockKind::Heading,
                BlockKind::Paragraph,
            ]
        );
    }
}
