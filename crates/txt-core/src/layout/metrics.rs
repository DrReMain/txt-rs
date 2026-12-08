// 一章的行表：每条视觉行的行首字节（章内偏移）。
//
// 行号与字节互为索引：`row_of(byte)` 给"这个字节落在第几行"，`row_start(row)`
// 给"第几行从哪个字节开始"。窗口只存行号，于是"翻页"只是换一个行号，
// 文字本身不重排、也不切字符串。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChapterMetrics {
    rows: Vec<u32>,
    complete: bool,
}

impl ChapterMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.rows.clear();
        self.complete = false;
    }

    // 量到底了：后面不会再有行，`last_screen` 才敢用总行数算
    pub fn seal(&mut self) {
        self.complete = true;
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn row_starts(&self) -> &[u32] {
        &self.rows
    }

    pub fn row_start(&self, row: usize) -> Option<u32> {
        self.rows.get(row).copied()
    }

    // 一段的所有视觉行：行首字节按顺序推入。
    // 非单调的输入说明折行算错了，直接丢弃而不是让行表变形
    pub fn push_rows(&mut self, starts: &[u32]) {
        for &start in starts {
            match self.rows.last() {
                Some(&last) if start <= last => continue,
                _ => self.rows.push(start),
            }
        }
    }

    // 段末留白：它是"一行"，但没有字。
    // 记成一行而不是给容器加间距，是因为"第 n 行就在 n × line_px"必须成立
    pub fn push_gap(&mut self, at: u32) {
        let at = match self.rows.last() {
            Some(&last) => at.max(last),
            None => at,
        };
        self.rows.push(at);
    }

    // 包含该字节的行。空表或越界一律算第 0 行：调用方拿到的窗口至少是合法的
    pub fn row_of(&self, byte: u32) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        match self.rows.binary_search(&byte) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(rows: &[u32]) -> ChapterMetrics {
        let mut metrics = ChapterMetrics::new();
        metrics.push_rows(rows);
        metrics
    }

    #[test]
    fn row_of_finds_the_row_that_contains_a_byte() {
        let metrics = metrics(&[0, 30, 60, 90]);

        assert_eq!(metrics.row_of(0), 0);
        assert_eq!(metrics.row_of(29), 0);
        assert_eq!(metrics.row_of(30), 1);
        assert_eq!(metrics.row_of(75), 2);
    }

    // 章末之后的字节落在最后一行，不能报越界
    #[test]
    fn row_of_past_the_end_lands_on_the_last_row() {
        let metrics = metrics(&[0, 30, 60]);

        assert_eq!(metrics.row_of(900), 2);
    }

    #[test]
    fn empty_metrics_answer_row_zero() {
        assert_eq!(ChapterMetrics::new().row_of(7), 0);
    }

    // 折行算错导致的乱序行首必须被挡在表外，否则二分全错
    #[test]
    fn rows_stay_monotonic() {
        let metrics = metrics(&[0, 30, 25, 60]);

        assert_eq!(metrics.row_starts(), &[0, 30, 60]);
    }

    #[test]
    fn gaps_never_go_backwards() {
        let mut metrics = metrics(&[0, 30]);
        metrics.push_gap(10);

        assert_eq!(metrics.row_starts(), &[0, 30, 30]);
    }

    #[test]
    fn sealing_marks_the_table_complete() {
        let mut metrics = metrics(&[0]);
        assert!(!metrics.is_complete());
        metrics.seal();
        assert!(metrics.is_complete());

        metrics.reset();
        assert!(!metrics.is_complete());
        assert_eq!(metrics.row_count(), 0);
    }
}
