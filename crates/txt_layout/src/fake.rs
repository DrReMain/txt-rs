use crate::line::LineBox;
use crate::measure::Measure;

/// 固定字宽的假度量：不碰字体，专门给测试和算法调参用。
///
/// 每个字符都按 `char_width` 算宽，不考虑中西文差异、不做禁则处理。
/// 它存在的意义是让分页、定位这些算法能在没有字体的环境（包括 CI）里被精确验证。
#[derive(Debug, Clone, Copy)]
pub struct FakeMeasure {
    pub char_width: f32,
    pub line_height: f32,
}

impl FakeMeasure {
    pub fn new(char_width: f32, line_height: f32) -> Self {
        Self {
            char_width,
            line_height,
        }
    }
}

impl Default for FakeMeasure {
    fn default() -> Self {
        Self::new(10.0, 20.0)
    }
}

impl Measure for FakeMeasure {
    fn wrap(&mut self, text: &str, width: f32) -> Vec<LineBox> {
        let mut lines: Vec<LineBox> = Vec::new();
        let mut line_start = 0usize;
        let mut line_width = 0.0f32;

        for (index, ch) in text.char_indices() {
            if ch == '\n' {
                let end = index + ch.len_utf8();
                lines.push(LineBox::new(line_start as u32..end as u32, line_width));
                line_start = end;
                line_width = 0.0;
                continue;
            }

            let advance = self.char_width;
            if line_width > 0.0 && line_width + advance > width {
                lines.push(LineBox::new(line_start as u32..index as u32, line_width));
                line_start = index;
                line_width = 0.0;
            }
            line_width += advance;
        }

        if line_start < text.len() || lines.is_empty() {
            let end = text.len();
            lines.push(LineBox::new(line_start as u32..end as u32, line_width));
        }

        lines
    }

    fn line_height(&self) -> f32 {
        self.line_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake() -> FakeMeasure {
        FakeMeasure::new(10.0, 20.0)
    }

    fn ranges(lines: &[LineBox]) -> Vec<(u32, u32)> {
        lines
            .iter()
            .map(|line| (line.start(), line.end()))
            .collect()
    }

    fn assert_tiles(text: &str, lines: &[LineBox]) {
        let mut expected = 0u32;
        for line in lines {
            assert_eq!(line.start(), expected, "行必须首尾相接");
            expected = line.end();
        }
        assert_eq!(expected, text.len() as u32, "行必须覆盖整段");
    }

    #[test]
    fn empty_text_is_one_empty_line() {
        let mut measure = fake();
        let lines = measure.wrap("", 100.0);

        assert_eq!(lines.len(), 1);
        assert!(lines[0].is_empty());
        assert_eq!(lines[0].width, 0.0);
    }

    #[test]
    fn ascii_wraps_at_fixed_advance() {
        let mut measure = fake();
        let lines = measure.wrap("aaaa", 20.0);

        assert_eq!(ranges(&lines), vec![(0, 2), (2, 4)]);
        assert!(lines.iter().all(|line| line.width <= 20.0));
    }

    #[test]
    fn cjk_chars_count_as_one_advance_each() {
        let mut measure = fake();
        let text = "一二三四五";
        let lines = measure.wrap(text, 25.0);

        assert_eq!(ranges(&lines), vec![(0, 6), (6, 12), (12, 15)]);
        assert_tiles(text, &lines);
    }

    #[test]
    fn hard_break_starts_a_new_line() {
        let mut measure = fake();
        let text = "ab\ncd";
        let lines = measure.wrap(text, 1000.0);

        assert_eq!(ranges(&lines), vec![(0, 3), (3, 5)]);
        assert_tiles(text, &lines);
    }

    #[test]
    fn overwide_char_still_occupies_one_line() {
        let mut measure = fake();
        let lines = measure.wrap("一二三", 5.0);

        assert_eq!(lines.len(), 3, "放不下也要各占一行，不能死循环");
        assert_tiles("一二三", &lines);
    }

    #[test]
    fn trailing_newline_does_not_add_empty_line() {
        let mut measure = fake();
        let text = "ab\n";
        let lines = measure.wrap(text, 1000.0);

        assert_eq!(ranges(&lines), vec![(0, 3)]);
        assert_tiles(text, &lines);
    }

    #[test]
    fn lines_never_exceed_width_when_they_can_wrap() {
        let mut measure = fake();
        let text = "abcdefghijklmnop";
        let lines = measure.wrap(text, 35.0);

        assert!(lines.iter().all(|line| line.width <= 35.0));
        assert_tiles(text, &lines);
    }

    #[test]
    fn line_height_is_stable() {
        let measure = fake();

        assert_eq!(measure.line_height(), 20.0);
    }
}
