mod pager;
mod view;

pub use pager::{OpenAt, Opening, Pager, Paragraph};
pub use view::ReadingView;

// 左右热区各占正文宽度的三成，中间四成留给"点一下出工具条"。
// 用比例而不是定宽：窗口一宽，定宽的热区在屏幕上就是细细一条，很难点到
pub const EDGE_ZONE_RATIO: f32 = 0.3;

// 正文占满宽度，只留内边距：不为不同窗口尺寸做栏宽适配。
// 上下留白要比胶囊高一点，胶囊浮在这段留白里，不压正文
pub const PAD_X: f32 = 40.;
pub const PAD_Y: f32 = 56.;

// 行高倍数。真实行高由 `TypeStyle::line_px` 取整，
// 段末留白正好一行：这样"第 n 行就落在 n × line_px"是恒等式
pub const LINE_HEIGHT: f32 = 1.9;

// 字号档位：14–28 整数。太小伤眼，太大一屏放不下几行
pub const FONT_SIZE_MIN: f32 = 14.;
pub const FONT_SIZE_MAX: f32 = 28.;
pub const FONT_SIZE_DEFAULT: f32 = 17.;

// 懒量：一次至少量三屏（一屏 + 两屏余量），翻到边界再续量
pub const MEASURE_SCREENS: usize = 3;

// 阅读页只报告"点在哪一区"，翻页、开胶囊都是 Root 的事
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingEvent {
    LeftZone,
    CenterZone,
    RightZone,
}
