use std::ops::Range;

use crate::theme::tokens;

// 顶栏：左"书库"右"导入"。固定高度，不随书单滚动
pub const HEADER_H: f32 = 72.;
// 与阅读页同一套左右边距，切页面时内容左沿不会跳
pub const PAD_X: f32 = tokens::S9;
// 书单区自己的上内边距
pub const PAD_TOP: f32 = tokens::S2;

// 封面是 200x250 的竖长方形，接近真书比例；书名画在封面里，最多两行
pub const CARD_W: f32 = 200.;
pub const COVER_H: f32 = 250.;
// 封面下方一行账目：左边章节数 + 大小，右边阅读进度
pub const META_GAP: f32 = 10.;
pub const META_H: f32 = 22.;
pub const CARD_H: f32 = COVER_H + META_GAP + META_H;
pub const GAP: f32 = 24.;

// 书单底部的内边距：滚到底时最后一行下面留出这段，不至于贴着窗口底边。
// 它算在内容高度里，所以滚到顶部时内容照样被窗口底边裁掉，顶上不会凭空多出空白
pub const BOTTOM_PAD: f32 = 40.;

// 右侧那条常驻的滚动条区：格子的宽度要先把这块减掉，否则最后一张卡会被压在条子下面
pub const STRIP_W: f32 = 16.;
pub const STRIP_GAP: f32 = 8.;
// 轨道上下各让开这么多，别贴着窗口边
pub const TRACK_INSET: f32 = 24.;
pub const THUMB_W: f32 = 6.;
// 书再多，滑块也得留个能按住的高度
pub const THUMB_MIN: f32 = 48.;
// 滚轮给的是"行"，一行按多少像素折算
pub const WHEEL_LINE: f32 = 40.;

// 一行卡片占的纵向高度（含行距）
pub const ROW_PITCH: f32 = CARD_H + GAP;

// 一行能放几张。只由窗口宽度决定，不看布局结果，事件回调里也算得出
pub fn columns(window_w: f32) -> usize {
    let grid_w = (window_w - 2. * PAD_X - STRIP_W - STRIP_GAP).max(1.);
    (((grid_w + GAP) / (CARD_W + GAP)).floor() as usize).max(1)
}

pub fn rows(book_count: usize, columns: usize) -> usize {
    book_count.div_ceil(columns.max(1))
}

// 内容总高：行高 × 行数 + 行距 + 底部内边距
pub fn content_height(rows: usize) -> f32 {
    if rows == 0 {
        0.
    } else {
        rows as f32 * CARD_H + (rows - 1) as f32 * GAP + BOTTOM_PAD
    }
}

// 这一屏该画哪几行。上下各多带一行当缓冲，滚动时不会看到正在补进来的空行。
// 返回值里的 `top` 是被跳过的行占掉的高度，用来把余下的卡片摆回原位
pub struct Visible {
    pub range: Range<usize>,
    pub top: f32,
}

pub fn visible_rows(rows: usize, scroll: f32, viewport_h: f32) -> Visible {
    if rows == 0 {
        return Visible {
            range: 0..0,
            top: 0.,
        };
    }

    let first = if scroll > 0. {
        // 视口顶上那一行本身是半截的，再多带一行当缓冲
        ((scroll / ROW_PITCH).floor() as usize)
            .min(rows - 1)
            .saturating_sub(1)
    } else {
        0
    };
    let last =
        ((((first as f32 * ROW_PITCH + viewport_h) / ROW_PITCH).ceil() as usize) + 1).min(rows);

    Visible {
        range: first..last.max(first + 1),
        top: first as f32 * ROW_PITCH,
    }
}

// 卡片上只写"多少 KB / MB"，字节数精度到个位反而没人看
pub fn size_of(bytes: u64) -> String {
    const KB: f64 = 1024.;
    const MB: f64 = 1024. * 1024.;
    let bytes = bytes as f64;
    if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_shrink_with_the_window_and_never_hit_zero() {
        assert_eq!(columns(1280.), 5);
        assert_eq!(columns(880.), 3);
        assert_eq!(columns(240.), 1);
    }

    #[test]
    fn content_height_matches_the_row_pitch() {
        assert_eq!(content_height(0), 0.);
        assert_eq!(content_height(1), CARD_H + BOTTOM_PAD);
        assert_eq!(content_height(3), 3. * CARD_H + 2. * GAP + BOTTOM_PAD);
    }

    #[test]
    fn visible_rows_cover_the_viewport_with_a_buffer() {
        let visible = visible_rows(12, 0., 604.);
        // 604 高的视口露出第 0、1 两行（第 2 行只露一截），再带一行缓冲 → 0..3
        assert_eq!(visible.range, 0..3, "两行多一点，加一行缓冲");
        assert_eq!(visible.top, 0.);

        let scrolled = visible_rows(12, ROW_PITCH * 3., 604.);
        assert_eq!(scrolled.range, 2..5);
        assert_eq!(scrolled.top, 2. * ROW_PITCH, "被跳过的两行要补回来");
    }

    #[test]
    fn visible_rows_never_exceed_the_row_count() {
        let visible = visible_rows(2, 0., 4000.);

        assert_eq!(visible.range, 0..2, "只有两行就别硬撑出缓冲行");
    }

    #[test]
    fn size_is_human_readable() {
        assert_eq!(size_of(900), "900 B");
        assert_eq!(size_of(4096), "4 KB");
        assert_eq!(size_of(3 * 1024 * 1024), "3.0 MB");
    }
}
