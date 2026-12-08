use super::ChapterMetrics;
use core::ops::Range;

// 阅读区一屏里放哪几行。不存页码、不存字节：换字号或换窗口后，
// 同一个 Window 可以由同一套规则重新推导出来
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub row_start: usize,
    pub row_count: usize,
}

impl Window {
    pub fn new(row_start: usize, row_count: usize) -> Self {
        Self {
            row_start,
            row_count,
        }
    }

    pub fn rows(self) -> Range<usize> {
        self.row_start..self.row_start + self.row_count
    }
}

// 翻页撞到章边界时只报"该换章了"，换章是上层的事：
// 排版层不知道上一章在哪、下一章有多长，也不该知道
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cross {
    Stay,
    NextChapter,
    PrevChapter,
}

// 一屏能放几整行。取 floor：半行从构造上就不该存在
pub fn rows_per_page(viewport_height: f32, line_px: f32) -> usize {
    if line_px <= 0. {
        return 1;
    }
    ((viewport_height / line_px).floor() as usize).max(1)
}

// 锚点定位：把"读者正在读的那个字节"所在行顶到第一行。
// 只向不往回压——压回去会把锚点之后的未读内容挤出屏幕
pub fn window_at(metrics: &ChapterMetrics, anchor_byte: u32, row_count: usize) -> Window {
    Window::new(metrics.row_of(anchor_byte), row_count)
}

// 反向跨章的落点：与顺读同一步进，落在上一章的最后一屏。
// 这样"一章末尾只剩几行、其余留白"的短页翻过去再翻回来，画面是一致的
pub fn last_screen(metrics: &ChapterMetrics, row_count: usize) -> Window {
    let total = metrics.row_count();
    if total == 0 {
        return Window::new(0, row_count);
    }
    let start = (total - 1) / row_count * row_count;
    Window::new(start, row_count)
}

// 章内翻页。越界不返越界的窗口，而是明确地告诉调用方"该换章"
pub fn turn(window: Window, forward: bool, total_rows: usize) -> (Window, Cross) {
    if forward {
        let next = window.row_start + window.row_count;
        if next >= total_rows {
            (Window::new(0, window.row_count), Cross::NextChapter)
        } else {
            (Window::new(next, window.row_count), Cross::Stay)
        }
    } else if window.row_start == 0 {
        (window, Cross::PrevChapter)
    } else {
        let next = window.row_start.saturating_sub(window.row_count);
        (Window::new(next, window.row_count), Cross::Stay)
    }
}

// 整本进度按字节算：章号跳变会让"刚进第二章就显示 50%"这种谎话出现
pub fn percent(before_chapter: u32, top_byte: u32, total_bytes: u64) -> f32 {
    if total_bytes == 0 {
        return 0.;
    }
    let read = u64::from(before_chapter) + u64::from(top_byte);
    (read as f32 / total_bytes as f32).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(rows: u32) -> ChapterMetrics {
        let mut metrics = ChapterMetrics::new();
        for row in 0..rows {
            metrics.push_rows(&[row * 30]);
        }
        metrics
    }

    #[test]
    fn rows_per_page_floors_and_keeps_one() {
        assert_eq!(rows_per_page(600., 32.), 18);
        assert_eq!(rows_per_page(31., 32.), 1);
        assert_eq!(rows_per_page(600., 0.), 1);
    }

    #[test]
    fn window_at_never_presses_the_anchor_backwards() {
        let metrics = metrics(20);
        let window = window_at(&metrics, 75, 6);

        assert_eq!(window.row_start, 2, "75 落在第 2 行（60..90）");
        assert_eq!(window.row_count, 6);
    }

    #[test]
    fn last_screen_uses_the_same_step_as_reading_forward() {
        let metrics = metrics(10);

        assert_eq!(last_screen(&metrics, 3).row_start, 9);
        assert_eq!(last_screen(&metrics, 4).row_start, 8);
        assert_eq!(last_screen(&metrics, 20).row_start, 0);
        assert_eq!(last_screen(&ChapterMetrics::new(), 5).row_start, 0);
    }

    #[test]
    fn turn_stays_inside_the_chapter() {
        let (window, cross) = turn(Window::new(0, 3), true, 10);

        assert_eq!(cross, Cross::Stay);
        assert_eq!(window.row_start, 3);
    }

    #[test]
    fn turn_reports_both_chapter_boundaries() {
        assert_eq!(turn(Window::new(9, 3), true, 10).1, Cross::NextChapter);
        assert_eq!(turn(Window::new(10, 3), true, 10).1, Cross::NextChapter);
        assert_eq!(turn(Window::new(0, 3), false, 10).1, Cross::PrevChapter);
    }

    #[test]
    fn turn_backwards_does_not_go_negative() {
        let (window, cross) = turn(Window::new(1, 3), false, 10);

        assert_eq!(cross, Cross::Stay);
        assert_eq!(window.row_start, 0);
    }

    #[test]
    fn a_short_last_page_is_still_exactly_one_screen() {
        // 7 行、每屏 3 行：最后"一屏"从第 6 行起，只有 1 行有字、2 行留白
        let window = last_screen(&metrics(7), 3);

        assert_eq!(window.row_start, 6);
        assert_eq!(window.row_count, 3);
    }

    #[test]
    fn percent_counts_bytes_not_chapters() {
        assert!((percent(0, 0, 1000) - 0.).abs() < 1e-6);
        assert!((percent(400, 100, 1000) - 0.5).abs() < 1e-6);
        assert!((percent(9999, 9999, 1000) - 1.).abs() < 1e-6);
        assert_eq!(percent(0, 0, 0), 0.);
    }
}
