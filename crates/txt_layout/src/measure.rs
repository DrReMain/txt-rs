use crate::line::LineBox;

/// 一段文字的折行能力。上层（分页、定位）只依赖这个接口，不认字体引擎。
pub trait Measure {
    /// 把一段文字按像素宽度折成若干可见行。行区间首尾相接、覆盖整段。
    fn wrap(&mut self, text: &str, width: f32) -> Vec<LineBox>;

    /// 单行行高（含行距），排版层堆页时按它累加。
    fn line_height(&self) -> f32;
}
