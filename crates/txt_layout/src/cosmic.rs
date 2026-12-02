use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping};

use crate::line::LineBox;
use crate::measure::Measure;

/// 首选字体族，按顺序取第一个系统里真有的。中文阅读用黑体系，避免宋体的衬线干扰。
pub const PREFERRED_FAMILIES: &[&str] = &[
    "PingFang SC",
    "Microsoft YaHei",
    "Noto Sans SC",
    "Source Han Sans SC",
    "Hiragino Sans GB",
    "WenQuanYi Micro Hei",
    "SimSun",
];

/// 字号与行距。行距默认 1.6 倍字号，中文阅读的常见比例。
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub family: Option<String>,
    pub font_size: f32,
    pub line_height: f32,
}

impl TextStyle {
    pub fn new(font_size: f32) -> Self {
        Self {
            family: None,
            font_size,
            line_height: font_size * 1.6,
        }
    }

    pub fn with_family(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }
}

/// 用 cosmic-text 做真实度量：折行、字宽、行高都由它给。
pub struct CosmicMeasure {
    fonts: FontSystem,
    buffer: Buffer,
    style: TextStyle,
    resolved_family: Option<String>,
}

impl CosmicMeasure {
    pub fn new(style: TextStyle) -> Self {
        let mut fonts = FontSystem::new();

        let requested = style.family.clone();
        let family = requested
            .as_deref()
            .and_then(|name| find_family(&fonts, name))
            .or_else(|| {
                PREFERRED_FAMILIES
                    .iter()
                    .find_map(|name| find_family(&fonts, name))
            });

        let metrics = Metrics::new(style.font_size, style.line_height);
        let buffer = Buffer::new(&mut fonts, metrics);

        Self {
            fonts,
            buffer,
            style,
            resolved_family: family,
        }
    }

    /// 实际选中的字体族名。`None` 表示没找到任何首选字体，落回 cosmic 的默认族。
    pub fn resolved_family(&self) -> Option<&str> {
        self.resolved_family.as_deref()
    }

    pub fn style(&self) -> &TextStyle {
        &self.style
    }

    fn attrs_for(family: Option<&str>) -> Attrs<'_> {
        match family {
            Some(name) => Attrs::new().family(Family::Name(name)),
            None => Attrs::new().family(Family::SansSerif),
        }
    }
}

fn find_family(fonts: &FontSystem, name: &str) -> Option<String> {
    fonts
        .db()
        .faces()
        .flat_map(|face| face.families.iter().map(|(family, _)| family.as_str()))
        .find(|family| *family == name)
        .map(|family| family.to_owned())
}

impl Measure for CosmicMeasure {
    fn wrap(&mut self, text: &str, width: f32) -> Vec<LineBox> {
        if text.is_empty() {
            return vec![LineBox::new(0..0, 0.0)];
        }

        self.buffer
            .set_metrics(Metrics::new(self.style.font_size, self.style.line_height));
        self.buffer.set_size(Some(width), None);

        let family = self.resolved_family.clone();
        let attrs = Self::attrs_for(family.as_deref());
        self.buffer.set_text(text, &attrs, Shaping::Advanced, None);
        self.buffer.shape_until_scroll(&mut self.fonts, false);

        let mut line_starts: Vec<u32> = Vec::new();
        line_starts.push(0);
        for (index, ch) in text.char_indices() {
            if ch == '\n' {
                line_starts.push((index + ch.len_utf8()) as u32);
            }
        }

        let mut lines: Vec<LineBox> = Vec::new();
        let mut cursor = 0u32;

        for run in self.buffer.layout_runs() {
            let base = line_starts
                .get(run.line_i)
                .copied()
                .unwrap_or(text.len() as u32);

            let start = run
                .glyphs
                .first()
                .map(|glyph| base + glyph.start as u32)
                .unwrap_or(base)
                .max(cursor);

            if let Some(previous) = lines.last_mut() {
                previous.range.end = start;
            }

            lines.push(LineBox::new(start..start, run.line_w));
            cursor = start;
        }

        if let Some(last) = lines.last_mut() {
            last.range.end = text.len() as u32;
        }

        while lines.len() > 1 {
            let last = lines.last().unwrap();
            if last.is_empty() {
                let end = last.range.end;
                lines.pop();
                if let Some(previous) = lines.last_mut() {
                    previous.range.end = end;
                }
            } else {
                break;
            }
        }

        if lines.is_empty() {
            lines.push(LineBox::new(0..text.len() as u32, 0.0));
        }

        lines
    }

    fn line_height(&self) -> f32 {
        self.style.line_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure() -> CosmicMeasure {
        CosmicMeasure::new(TextStyle::new(18.0))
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
    fn resolves_a_cjk_family_on_this_machine() {
        let measure = measure();

        assert!(
            measure.resolved_family().is_some(),
            "本机至少应有一个首选字体族：{:?}",
            PREFERRED_FAMILIES
        );
    }

    #[test]
    fn empty_text_is_one_empty_line() {
        let mut measure = measure();
        let lines = measure.wrap("", 400.0);

        assert_eq!(lines.len(), 1);
        assert!(lines[0].is_empty());
        assert_eq!(lines[0].width, 0.0);
    }

    #[test]
    fn short_text_stays_on_one_line() {
        let mut measure = measure();
        let text = "一二三";
        let lines = measure.wrap(text, 400.0);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].range, 0..9);
        assert!(lines[0].width > 0.0);
        assert_tiles(text, &lines);
    }

    #[test]
    fn long_text_wraps_and_tiles() {
        let mut measure = measure();
        let text = "他站在窗前，看着远处的山脊线一点点被暮色吞掉。第一段文字应当足够长，长到需要折成好几行才能放得下，这样才能看出换行是怎么发生的。";
        let lines = measure.wrap(text, 400.0);

        assert!(lines.len() > 1, "这段文字应当折成多行");
        assert!(lines.iter().all(|line| line.width <= 400.0 + 0.5));
        assert_tiles(text, &lines);
        assert_eq!(lines.last().unwrap().end(), text.len() as u32);
    }

    #[test]
    fn hard_break_keeps_its_newline_in_the_range() {
        let mut measure = measure();
        let text = "第一行\n第二行";
        let lines = measure.wrap(text, 1000.0);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].range, 0..10);
        assert_eq!(lines[1].range, 10..19);
        assert_tiles(text, &lines);
    }

    #[test]
    fn trailing_newline_does_not_add_an_empty_line() {
        let mut measure = measure();
        let text = "正文。\n";
        let lines = measure.wrap(text, 1000.0);

        assert_eq!(lines.len(), 1, "块尾的换行不能多折出一行");
        assert_eq!(lines[0].range, 0..10);
        assert_tiles(text, &lines);
    }

    #[test]
    fn reuse_across_calls_is_stable() {
        let mut measure = measure();

        let first = measure.wrap("一二三", 400.0);
        let second = measure.wrap("四五六七", 400.0);
        let third = measure.wrap("一二三", 400.0);

        assert_eq!(first, third, "同一个测量器重复量同一段应当一致");
        assert_eq!(second[0].range, 0..12);
    }

    #[test]
    fn crlf_paragraph_keeps_ranges_contiguous() {
        let mut measure = measure();
        let text = "甲\r\n乙";
        let lines = measure.wrap(text, 1000.0);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].range, 0..5, "CRLF 两字节都归本行");
        assert_eq!(lines[1].range, 5..8);
        assert_tiles(text, &lines);
    }

    #[test]
    fn line_height_follows_style() {
        let measure = CosmicMeasure::new(TextStyle::new(18.0));

        assert!((measure.line_height() - 28.8).abs() < 1e-3);
    }

    #[test]
    fn unknown_family_falls_back_instead_of_vanishing() {
        let style = TextStyle::new(18.0).with_family("No Such Font Family 12345");
        let measure = CosmicMeasure::new(style);

        assert_ne!(
            measure.resolved_family(),
            Some("No Such Font Family 12345"),
            "不存在的字体族不能被当成选中"
        );
        assert!(
            measure.resolved_family().is_none()
                || PREFERRED_FAMILIES.contains(&measure.resolved_family().unwrap()),
            "应当落到首选字体族之一"
        );
    }
}
