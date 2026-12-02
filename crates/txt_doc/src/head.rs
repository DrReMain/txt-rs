use txt_core::hygiene::dedupe_neighbor_candidates;
use txt_core::pattern::SplitRules;
use txt_core::stats::scan;

use crate::block::{Block, BlockKind, LEVEL_HEADING};
use crate::para;

/// 把起始偏移与标题行相同的段落块升级成标题块，返回升级的块数。
///
/// `blocks` 按 `start` 升序（`para::split` 的产出保证），`starts` 也升序
/// （`heading_starts` 的产出保证）。所以这里用两个游标归并，整体 O(块数 + 标题数)。
pub fn mark(blocks: &mut [Block], starts: &[u32]) -> usize {
    let mut count = 0usize;
    let mut cursor = 0usize;

    for block in blocks.iter_mut() {
        if block.kind != BlockKind::Paragraph {
            continue;
        }

        while cursor < starts.len() && starts[cursor] < block.start() {
            cursor += 1;
        }

        if cursor < starts.len() && starts[cursor] == block.start() {
            block.kind = BlockKind::Heading;
            block.level = LEVEL_HEADING;
            count += 1;
            cursor += 1;
        }
    }

    count
}

/// 跑一遍折章前半段（扫描 + 邻接去重），只取"最终被采信的标题行"起始偏移。
///
/// 这里刻意不调 `txt_core::split::split`：折章会把前导空行并进首章，
/// 首章的 `start` 并不等于标题行的位置，拿章节边界推标题会错位。
pub fn heading_starts(text: &str, rules: &SplitRules) -> Vec<u32> {
    let (mut headings, _) = scan(text, rules);
    dedupe_neighbor_candidates(&mut headings);
    headings
        .into_iter()
        .map(|heading| heading.start as u32)
        .collect()
}

/// 段落切分 + 标题标记，一步到位。
pub fn split(text: &str, rules: &SplitRules) -> Vec<Block> {
    let mut blocks = para::split(text);
    let starts = heading_starts(text, rules);
    mark(&mut blocks, &starts);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::LEVEL_NONE;

    fn kinds(blocks: &[Block]) -> Vec<BlockKind> {
        blocks.iter().map(|block| block.kind).collect()
    }

    fn assert_tiles(text: &str, blocks: &[Block]) {
        let mut expected = 0u32;
        for block in blocks {
            assert_eq!(block.start(), expected, "块必须首尾相接");
            expected = block.end();
        }
        assert_eq!(expected, text.len() as u32, "块必须覆盖到文本末尾");
    }

    #[test]
    fn marks_heading_lines() {
        let rules = SplitRules::default();
        let text = "第1章 甲\n正文一。\n第2章 乙\n正文二。";
        let blocks = split(text, &rules);

        assert_eq!(
            kinds(&blocks),
            vec![
                BlockKind::Heading,
                BlockKind::Paragraph,
                BlockKind::Heading,
                BlockKind::Paragraph,
            ]
        );
        assert_eq!(blocks[0].level, LEVEL_HEADING);
        assert_eq!(blocks[1].level, LEVEL_NONE);
        assert_tiles(text, &blocks);
    }

    #[test]
    fn text_without_headings_keeps_all_paragraphs() {
        let rules = SplitRules::default();
        let text = "第一段文字。\n第二段文字。";
        let blocks = split(text, &rules);

        assert_eq!(kinds(&blocks), vec![BlockKind::Paragraph; 2]);
        assert!(blocks.iter().all(|block| !block.kind.is_heading()));
    }

    #[test]
    fn blank_blocks_never_become_headings() {
        let rules = SplitRules::default();
        let text = "第1章 甲\n\n\n正文。";
        let blocks = split(text, &rules);

        assert_eq!(
            kinds(&blocks),
            vec![BlockKind::Heading, BlockKind::Blank, BlockKind::Paragraph]
        );
        assert_eq!(blocks[1].level, LEVEL_NONE);
    }

    #[test]
    fn crlf_heading_range_covers_terminal() {
        let rules = SplitRules::default();
        let text = "第1章 甲\r\n正文。";
        let blocks = split(text, &rules);

        assert_eq!(blocks[0].kind, BlockKind::Heading);
        assert_eq!(blocks[0].range, 0..13, "标题块含 CRLF");
        assert_eq!(&text[0..13], "第1章 甲\r\n");
    }

    #[test]
    fn heading_at_offset_zero_is_marked() {
        let rules = SplitRules::default();
        let text = "第1章 甲\n正文。";
        let blocks = split(text, &rules);

        assert_eq!(blocks[0].range, 0..12, "标题行 11 字节 + LF");
        assert_eq!(blocks[0].kind, BlockKind::Heading);
        assert_tiles(text, &blocks);
    }

    #[test]
    fn repeated_candidate_is_marked_only_once() {
        let rules = SplitRules::default();
        let text = "第1章 甲\n正文一。\n第1章 甲\n正文二。";
        let blocks = split(text, &rules);

        let headings: Vec<&Block> = blocks
            .iter()
            .filter(|block| block.kind == BlockKind::Heading)
            .collect();
        assert_eq!(headings.len(), 1, "相邻重复候选只保留第一条");
    }

    #[test]
    fn starts_are_ascending() {
        let rules = SplitRules::default();
        let text = "前言。\n第1章 甲\n正文。\n第2章 乙\n";
        let starts = heading_starts(text, &rules);

        assert_eq!(starts.len(), 2);
        assert!(starts[0] < starts[1]);
    }

    #[test]
    fn marking_preserves_tiling() {
        let rules = SplitRules::default();
        let text = "前言。\n\n第1章 甲\n\n正文。\n\n第2章 乙\n正文二。\n";
        let blocks = split(text, &rules);

        assert_tiles(text, &blocks);
    }
}
