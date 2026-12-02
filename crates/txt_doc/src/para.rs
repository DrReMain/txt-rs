use core::ops::Range;

use txt_core::line::Lines;

use crate::block::Block;

/// 把一段文本切成段/空行块。块首尾相接，覆盖全文，不含标题判定（那是 `head` 的活）
pub fn split(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut blank: Option<Range<u32>> = None;

    for line in Lines::new(text) {
        let start = line.start as u32;
        let end = line_end(text, line.start, line.len);
        if line.trimmed.is_empty() {
            blank = Some(match blank {
                Some(range) => range.start..end,
                None => start..end,
            });
            continue;
        }

        if let Some(range) = blank.take() {
            blocks.push(Block::blank(range));
        }

        blocks.push(Block::paragraph(start..end));
    }

    if let Some(range) = blank {
        blocks.push(Block::blank(range));
    }

    debug_assert_eq!(
        blocks.last().map(Block::end),
        if text.is_empty() {
            None
        } else {
            Some(text.len() as u32)
        },
        "块序列必须覆盖到文本末尾"
    );

    blocks
}

/// 本行连同它后面那一段行尾符一起算进块范围，保证块与块之间不留缝隙。
///
/// `Lines` 把 `\n` `\r\n` `\r` 都当成行尾，但 `LineFacts` 只给出行内容，
/// 所以这里要看一眼行尾之后的字节，按 CRLF / CR / LF 补齐长度。
fn line_end(text: &str, start: usize, len: usize) -> u32 {
    let mut end = start + len;
    let bytes = text.as_bytes();

    match bytes.get(end) {
        Some(b'\r') if bytes.get(end + 1) == Some(&b'\n') => end += 2,
        Some(b'\r') | Some(b'\n') => end += 1,
        _ => {}
    }

    end as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockKind;

    fn kinds(blocks: &[Block]) -> Vec<BlockKind> {
        blocks.iter().map(|block| block.kind).collect()
    }

    fn ranges(blocks: &[Block]) -> Vec<Range<u32>> {
        blocks.iter().map(|block| block.range.clone()).collect()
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
    fn three_paragraphs_tile_the_text() {
        // 每段 9 字节（三个汉字），加换行共 29 字节
        let text = "第一段\n第二段\n第三段";
        let blocks = split(text);

        assert_eq!(kinds(&blocks), vec![BlockKind::Paragraph; 3]);
        assert_eq!(ranges(&blocks), vec![0..10, 10..20, 20..29]);
        assert_tiles(text, &blocks);
    }

    #[test]
    fn blank_runs_collapse_into_one_block() {
        // "一"(3) + 三个换行（第一个收尾行 1，后两个是空行） + "二"(3) + 换行 = 10 字节
        let text = "一\n\n\n二\n";
        let blocks = split(text);

        assert_eq!(
            kinds(&blocks),
            vec![BlockKind::Paragraph, BlockKind::Blank, BlockKind::Paragraph]
        );
        assert_eq!(blocks[1].range, 4..6, "连续两个空行合成一块");
        assert_tiles(text, &blocks);
    }

    #[test]
    fn crlf_and_leading_spaces_stay_in_the_range() {
        // 两个全角空格(6) + "缩进段"(9) + CRLF(2) + 空行(2) + "正文"(6) + CRLF(2) = 27
        let text = "　　缩进段\r\n\r\n正文\r\n";
        let blocks = split(text);

        assert_eq!(
            kinds(&blocks),
            vec![BlockKind::Paragraph, BlockKind::Blank, BlockKind::Paragraph]
        );
        assert_eq!(blocks[0].range, 0..17, "全角缩进与 CRLF 都算进本块");
        assert_eq!(&text[0..17], "　　缩进段\r\n");
        assert_tiles(text, &blocks);
    }

    #[test]
    fn a_line_of_full_width_spaces_is_blank() {
        let text = "正文\n　　\n正文";
        let blocks = split(text);

        assert_eq!(
            kinds(&blocks),
            vec![BlockKind::Paragraph, BlockKind::Blank, BlockKind::Paragraph]
        );
        assert_tiles(text, &blocks);
    }

    #[test]
    fn empty_text_yields_no_blocks() {
        assert!(split("").is_empty());
    }

    #[test]
    fn newline_only_text_is_one_blank_block() {
        let blocks = split("\n\n\n");

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, BlockKind::Blank);
        assert_eq!(blocks[0].range, 0..3);
    }

    #[test]
    fn trailing_newline_belongs_to_the_last_block() {
        // "甲"(3) + 换行 + "乙"(3) + 换行 = 8 字节
        let text = "甲\n乙\n";
        let blocks = split(text);

        assert_eq!(ranges(&blocks), vec![0..4, 4..8]);
        assert_tiles(text, &blocks);
    }

    #[test]
    fn concatenated_slices_rebuild_the_text() {
        // 3 + 2 + 2 + 3 + 1 + 1 + 3 = 15 字节
        let text = "一\r\n\r\n二\n\n三";
        let blocks = split(text);

        let rebuilt: String = blocks
            .iter()
            .map(|block| &text[block.start() as usize..block.end() as usize])
            .collect();

        assert_eq!(rebuilt, text, "块切片必须能无损拼回原文");
    }
}
