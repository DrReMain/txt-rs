// 排版契约：正文是一份字节数组，阅读区是它的**行对齐滑动窗口**。
// 这里只有纯计算：行表、窗口、翻页、进度。折行由调用方用真实 shaper 量好再喂进来。
//
// 四条硬规则：
//   1. 窗口起点永远落在"行首"，不会切半个字；
//   2. 窗口不跨章——章末不足一屏就留白；
//   3. 真值是"顶部行首字节"（Locator），行号与页数是派生量，字号一变就重算；
//   4. 行高量化成整数像素，纵向位置全靠它累加，所以最后一行永远是整行。

/// 阅读区可用尺寸。单位与客户端一致（逻辑像素）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
}

/// 一套排版参数。字号、行高、段距都要进行表的缓存键，否则换字号会命中旧行表
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub font_size: f32,
    /// 行高 = 字号的倍数
    pub line_height: f32,
    /// 段与段之间的空隙
    pub para_gap: f32,
}

impl TypeStyle {
    // 取整不是审美问题：小数行高累加会有误差，最后一行就会被切掉一截
    pub fn line_px(&self) -> f32 {
        (self.font_size * self.line_height).round()
    }
}

/// 一屏能放几行。视口比一行还矮也得给 1，否则窗口永远推不动
pub fn rows_per_page(height: f32, line_px: f32) -> usize {
    if line_px <= 0. {
        return 1;
    }
    ((height / line_px).floor() as usize).max(1)
}

/// 一章的行表：每条视觉行的**章内行首字节**。
/// 懒量时它只是前缀，`complete` 为假就说明后面还有没量到的段落
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChapterMetrics {
    rows: Vec<u32>,
    complete: bool,
}

impl ChapterMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, byte: u32) {
        self.rows.push(byte);
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn complete(&self) -> bool {
        self.complete
    }

    pub fn mark_complete(&mut self) {
        self.complete = true;
    }

    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// 包含这个字节的那一行。行首字节单调递增，二分即可；落在第一行之前按第 0 行算
    pub fn row_of(&self, byte: u32) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        self.rows
            .partition_point(|&start| start <= byte)
            .saturating_sub(1)
    }

    /// 窗口顶部那行的行首字节。窗口只记行号，字节由行表查，不重复存
    pub fn top_byte(&self, window: Window) -> u32 {
        self.rows.get(window.row_start).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub row_start: usize,
    pub row_count: usize,
}

/// 翻页翻到章外去了。上层负责换章：往后从第 0 行开始，往前底对齐
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cross {
    Stay,
    NextChapter,
    PrevChapter,
}

/// 按锚点字节定位窗口。用于"进章"与"改字号/改窗口大小后保位"
///
/// 不往回压：锚点在哪一行，窗口就从哪一行开始。往回压会让"末尾只有几行的短页"
/// 变成一个塞满的页，来回翻章就再也回不到原来那一屏
pub fn window_at(metrics: &ChapterMetrics, anchor: u32, row_count: usize) -> Window {
    Window {
        row_start: metrics.row_of(anchor),
        row_count: row_count.max(1),
    }
}

/// 反向跨章：落在上一章"顺读时的那一屏"，而不是开头
///
/// 顺读的窗口是 0, R, 2R, ...，末尾那一屏可能只有几行、其余留白。
/// 这里按同一套步进取最后一屏，`A → B → A` 才能回到完全一样的画面
pub fn last_screen(metrics: &ChapterMetrics, row_count: usize) -> Window {
    let row_count = row_count.max(1);
    let last_row = metrics.len().saturating_sub(1);
    Window {
        row_start: (last_row / row_count) * row_count,
        row_count,
    }
}

/// 章内翻页。越界只报 `Cross`，不自己换章——换章要读数据，那是上层的事
pub fn turn(window: Window, forward: bool, total_rows: usize) -> (Window, Cross) {
    if forward {
        let next = window.row_start + window.row_count;
        if next >= total_rows {
            (window, Cross::NextChapter)
        } else {
            (
                Window {
                    row_start: next,
                    ..window
                },
                Cross::Stay,
            )
        }
    } else if window.row_start == 0 {
        (window, Cross::PrevChapter)
    } else {
        (
            Window {
                row_start: window.row_start.saturating_sub(window.row_count),
                ..window
            },
            Cross::Stay,
        )
    }
}

/// 整本进度，按字节算。章号/章数是派生量，用它对不齐章与章之间的进度
pub fn percent(before_chapter: u32, top_byte: u32, total_bytes: u32) -> f32 {
    if total_bytes == 0 {
        return 0.;
    }
    ((before_chapter as f64 + top_byte as f64) / total_bytes as f64).clamp(0., 1.) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(rows: &[u32]) -> ChapterMetrics {
        let mut m = ChapterMetrics::new();
        for byte in rows {
            m.push(*byte);
        }
        m.mark_complete();
        m
    }

    fn style() -> TypeStyle {
        TypeStyle {
            font_size: 17.,
            line_height: 1.9,
            para_gap: 12.,
        }
    }

    #[test]
    fn line_px_is_a_whole_number() {
        // 17 × 1.9 = 32.3，不取整就会累计出误差，最后一行被切一半
        assert_eq!(style().line_px(), 32.);
    }

    #[test]
    fn rows_per_page_rounds_down_and_never_zero() {
        assert_eq!(rows_per_page(600., 32.), 18);
        assert_eq!(rows_per_page(31., 32.), 1);
        assert_eq!(rows_per_page(0., 32.), 1);
    }

    #[test]
    fn an_anchor_lands_on_the_row_that_contains_it() {
        let m = metrics(&[0, 40, 80, 120]);
        assert_eq!(m.row_of(0), 0);
        assert_eq!(m.row_of(39), 0);
        assert_eq!(m.row_of(40), 1);
        assert_eq!(m.row_of(119), 2);
        assert_eq!(m.row_of(120), 3);
        // 超出末尾按最后一行算，别越界
        assert_eq!(m.row_of(999), 3);
    }

    #[test]
    fn window_at_keeps_the_anchor_visible() {
        let m = metrics(&[0, 40, 80, 120, 160, 200]);
        let w = window_at(&m, 80, 3);
        assert_eq!(w.row_start, 2);
        assert_eq!(m.top_byte(w), 80);
    }

    #[test]
    fn window_at_never_pulls_back_from_the_anchor() {
        // 锚点在第 5 行、窗口 3 行：就从第 5 行开始，末尾留白是正常的
        let m = metrics(&[0, 40, 80, 120, 160, 200]);
        let w = window_at(&m, 200, 3);
        assert_eq!(w.row_start, 5);
    }

    #[test]
    fn window_at_on_an_empty_chapter_is_safe() {
        let m = metrics(&[]);
        let w = window_at(&m, 0, 18);
        assert_eq!(w.row_start, 0);
        assert_eq!(m.top_byte(w), 0);
    }

    #[test]
    fn turning_inside_a_chapter_moves_by_a_page() {
        let w = Window {
            row_start: 0,
            row_count: 18,
        };
        let (next, cross) = turn(w, true, 100);
        assert_eq!(next.row_start, 18);
        assert_eq!(cross, Cross::Stay);

        let (back, cross) = turn(next, false, 100);
        assert_eq!(back.row_start, 0);
        assert_eq!(cross, Cross::Stay);
    }

    #[test]
    fn the_last_page_reports_the_next_chapter_but_stays_put() {
        // 20 行、一屏 18 行：末页只有 2 行，仍算"放得下"，再往后才跨章
        let w = Window {
            row_start: 2,
            row_count: 18,
        };
        let (same, cross) = super::turn(w, true, 20);
        assert_eq!(same, w);
        assert_eq!(cross, Cross::NextChapter);
    }

    #[test]
    fn the_first_page_reports_the_previous_chapter() {
        let w = Window {
            row_start: 0,
            row_count: 18,
        };
        let (same, cross) = turn(w, false, 100);
        assert_eq!(same, w);
        assert_eq!(cross, Cross::PrevChapter);
    }

    #[test]
    fn going_back_lands_on_the_last_screen_of_the_previous_chapter() {
        // 100 行、一屏 18：顺读的最后一屏从第 90 行开始（末尾 10 行留白），
        // 反向回来必须是同一屏，否则 A → B → A 就换了画面
        let m = metrics(&(0..100).map(|i| i * 40).collect::<Vec<_>>());
        let w = last_screen(&m, 18);
        assert_eq!(w.row_start, 90);
        assert_eq!(m.top_byte(w), 90 * 40);
    }

    #[test]
    fn forward_and_backward_agree_on_the_short_tail_page() {
        // 20 行、一屏 18：顺读是 0 → 18（尾页 2 行 + 留白）。反向回来要落在 18
        let m = metrics(&(0..20).map(|i| i * 40).collect::<Vec<_>>());
        let mut w = Window {
            row_start: 0,
            row_count: 18,
        };
        let (next, cross) = super::turn(w, true, m.len());
        assert_eq!(next.row_start, 18);
        assert_eq!(cross, Cross::Stay);
        w = next;
        let (_, cross) = super::turn(w, true, m.len());
        assert_eq!(cross, Cross::NextChapter);

        assert_eq!(last_screen(&m, 18), w);
        // 从那一屏再往回，回到开头，窗口完全一致
        let (back, cross) = super::turn(w, false, m.len());
        assert_eq!(back.row_start, 0);
        assert_eq!(cross, Cross::Stay);
    }

    #[test]
    fn last_screen_of_a_short_chapter_is_the_first() {
        // 只有 5 行，一屏 18 行：最后一屏就是第一屏
        let m = metrics(&(0..5).map(|i| i * 40).collect::<Vec<_>>());
        assert_eq!(last_screen(&m, 18).row_start, 0);
    }

    #[test]
    fn progress_is_measured_in_bytes_and_stays_monotonic() {
        assert_eq!(percent(0, 0, 1000), 0.);
        assert_eq!(percent(0, 500, 1000), 0.5);
        // 章末到下一章开头：只差最后一行，进度必须连续
        let end = percent(0, 990, 1000);
        let next = percent(1000, 0, 1000);
        assert!(next >= end);
        assert!(end > 0.98);
        // 空书不除零
        assert_eq!(percent(0, 0, 0), 0.);
    }
}
