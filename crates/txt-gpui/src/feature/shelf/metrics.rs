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
pub const GAP: f32 = 20.;

// 书名成立在封面里的一块固定高度的文字带：两行、居中对齐。
//
// 为什么不只靠 `line_clamp`：clamp 落在"截断"这条路径上，只在量到确切宽度时才生效，
// 一旦字体回退或量宽时机不对，行数就会漏出来（超长书名会画成三行、把封面中线挤歪）。
// 固定高度 + 裁切是布局层面的硬约束，与文本引擎的行为无关：位置可算、卡片不会变形
pub const TITLE_LINE: f32 = 26.;
pub const TITLE_LINES: f32 = 2.;
pub const TITLE_H: f32 = TITLE_LINE * TITLE_LINES;

// 书单底部的内边距：滚到底时最后一行下面留出这段，不至于贴着窗口底边。
// 它算在滚动内容里，所以滚到顶部时内容照样被窗口底边裁掉，顶上不会凭空多出空白
pub const BOTTOM_PAD: f32 = 40.;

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
    fn cards_are_one_cover_plus_one_meta_row() {
        assert_eq!(CARD_H, COVER_H + META_GAP + META_H);
    }

    #[test]
    fn title_band_is_exactly_two_lines() {
        assert_eq!(TITLE_H, TITLE_LINE * 2.);
    }

    #[test]
    fn size_is_human_readable() {
        assert_eq!(size_of(900), "900 B");
        assert_eq!(size_of(4096), "4 KB");
        assert_eq!(size_of(3 * 1024 * 1024), "3.0 MB");
    }
}
