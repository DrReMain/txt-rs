use core::ops::Range;

/// 一个可见行：一段文字折行后的一行。
///
/// `range` 是段内的字节区间，首尾相接覆盖整段（与 `txt_doc::block::Block` 同一纪律），
/// 所以行尾的换行符也算在本行里，画字前要 `trim_end_matches(['\r','\n'])`。
#[derive(Debug, Clone, PartialEq)]
pub struct LineBox {
    pub range: Range<u32>,
    pub width: f32,
}

impl LineBox {
    pub fn new(range: Range<u32>, width: f32) -> Self {
        Self { range, width }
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

    /// 偏移是否落在本行内（半开区间：含起点、不含终点）
    pub fn contains(&self, offset: u32) -> bool {
        self.range.start <= offset && offset < self.range.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_is_half_open() {
        let line = LineBox::new(3..9, 40.0);

        assert_eq!(line.byte_len(), 6);
        assert!(!line.is_empty());
    }

    #[test]
    fn empty_line_has_zero_width_length() {
        let line = LineBox::new(5..5, 0.0);

        assert!(line.is_empty());
        assert_eq!(line.byte_len(), 0);
    }

    #[test]
    fn contains_covers_start_but_not_end() {
        let line = LineBox::new(3..9, 40.0);

        assert!(line.contains(3));
        assert!(line.contains(8));
        assert!(!line.contains(9), "终点属于下一行");
        assert!(!line.contains(2));
    }
}
