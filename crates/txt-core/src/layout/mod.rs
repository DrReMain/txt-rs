mod metrics;
mod paging;

pub use metrics::ChapterMetrics;
pub use paging::{Cross, Window, last_screen, percent, rows_per_page, turn, window_at};

// 文字区的物理尺寸（像素）。由客户端量出来，不是排版层猜的
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
}

// 排版唯一需要知道的字体参数。族名、字重这些属于渲染层，排版只关心"多高、多宽"
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub font_size: f32,
    // 行高相对字号的倍数，取整后才是真实行高
    pub line_height: f32,
}

impl TypeStyle {
    pub fn new(font_size: f32, line_height: f32) -> Self {
        Self {
            font_size,
            line_height,
        }
    }

    // 行高必须取整：行表里的第 n 行就在 n × line_px，
    // 一旦带小数，字与模型之间会逐行累积错位，最后表现为末尾半行被裁掉
    pub fn line_px(self) -> f32 {
        (self.font_size * self.line_height).round().max(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_height_is_whole_pixels() {
        for size in [14., 17.5, 21., 28.] {
            let px = TypeStyle::new(size, 1.9).line_px();
            assert_eq!(px, px.round(), "{size} 算出了半像素行高：{px}");
        }
    }

    #[test]
    fn tiny_font_still_gets_one_pixel_per_line() {
        assert_eq!(TypeStyle::new(0.2, 1.9).line_px(), 1.);
    }
}
