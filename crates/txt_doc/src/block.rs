use core::ops::Range;

/// 非标题块的 `level` 值。标题从 1 开始，0 专门表示"这是个非标题块"。
pub const LEVEL_NONE: u8 = 0;

/// 一级标题。V1 不做卷/章层级，先占着一级。
pub const LEVEL_HEADING: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Heading,
    Paragraph,
    Blank,
}

impl BlockKind {
    pub fn is_heading(self) -> bool {
        matches!(self, Self::Heading)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Block {
    pub range: Range<u32>,
    pub kind: BlockKind,
    pub level: u8,
}

impl Block {
    pub fn new(range: Range<u32>, kind: BlockKind, level: u8) -> Self {
        Self { range, kind, level }
    }

    pub fn paragraph(range: Range<u32>) -> Self {
        Self::new(range, BlockKind::Paragraph, LEVEL_NONE)
    }

    pub fn blank(range: Range<u32>) -> Self {
        Self::new(range, BlockKind::Blank, LEVEL_NONE)
    }

    pub fn heading(range: Range<u32>, level: u8) -> Self {
        debug_assert!(level >= LEVEL_HEADING, "标题的 level 至少为 1");
        Self::new(range, BlockKind::Heading, level)
    }

    pub fn start(&self) -> u32 {
        self.range.start
    }

    pub fn end(&self) -> u32 {
        self.range.end
    }

    pub fn byte_len(&self) -> u32 {
        self.range.end - self.range.start
    }

    pub fn is_empty(&self) -> bool {
        self.range.start == self.range.end
    }

    /// 偏移是否落在本块内（半开区间：含起点、不含终点）
    pub fn contains(&self, offset: u32) -> bool {
        self.range.start <= offset && offset < self.range.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn constructors_stamp_kind_and_level() {
        let paragraph = Block::paragraph(0..10);
        assert_eq!(paragraph.kind, BlockKind::Paragraph);
        assert_eq!(paragraph.level, LEVEL_NONE);

        let blank = Block::blank(10..10);
        assert_eq!(blank.kind, BlockKind::Blank);
        assert_eq!(blank.level, LEVEL_NONE);
        assert!(blank.is_empty());

        let heading = Block::heading(10..24, LEVEL_HEADING);
        assert_eq!(heading.kind, BlockKind::Heading);
        assert_eq!(heading.level, LEVEL_HEADING);
        assert!(heading.kind.is_heading());
    }

    #[test]
    fn offsets_are_half_open() {
        let block = Block::paragraph(5..12);

        assert_eq!(block.start(), 5);
        assert_eq!(block.end(), 12);
        assert_eq!(block.byte_len(), 7);

        assert!(!block.contains(4));
        assert!(block.contains(5));
        assert!(block.contains(11));
        assert!(!block.contains(12));
    }

    #[test]
    fn empty_block_contains_nothing() {
        let block = Block::blank(7..7);

        assert!(block.is_empty());
        assert_eq!(block.byte_len(), 0);
        assert!(!block.contains(7));
    }

    #[test]
    fn equality_covers_every_field() {
        let base = Block::paragraph(0..10);

        assert_eq!(base, Block::paragraph(0..10));
        assert_ne!(base, Block::paragraph(0..11));
        assert_ne!(base, Block::new(0..10, BlockKind::Blank, LEVEL_NONE));
        assert_ne!(base, Block::new(0..10, BlockKind::Paragraph, LEVEL_HEADING));
    }

    #[test]
    fn blocks_work_as_hash_keys() {
        let mut set = HashSet::new();
        set.insert(Block::paragraph(0..10));
        set.insert(Block::paragraph(0..10));
        set.insert(Block::heading(10..20, LEVEL_HEADING));

        assert_eq!(set.len(), 2);
    }

    #[test]
    #[cfg(debug_assertions)]
    fn heading_level_must_be_at_least_one() {
        let result = std::panic::catch_unwind(|| Block::heading(0..10, LEVEL_NONE));
        assert!(result.is_err(), "标题的 level 为 0 应在调试期被断言拦下");
    }
}
