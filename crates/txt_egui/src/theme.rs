use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, Visuals};

/// 一个阅读预设的全部颜色。只有 5 个色值，换主题就是换这 5 个 `Color32`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadingStyle {
    pub name: &'static str,
    pub bg: Color32,
    pub fg: Color32,
    pub fg2: Color32,
    pub line: Color32,
    pub mark: Color32,
}

impl ReadingStyle {
    pub const PAPER: Self = Self {
        name: "纸白",
        bg: Color32::from_rgb(0xF7, 0xF8, 0xFA),
        fg: Color32::from_rgb(0x1C, 0x1D, 0x24),
        fg2: Color32::from_rgb(0x6A, 0x6B, 0x7A),
        line: Color32::from_rgb(0xE2, 0xE3, 0xE8),
        mark: Color32::from_rgb(0x17, 0x89, 0xA8),
    };

    pub const CREAM: Self = Self {
        name: "米黄",
        bg: Color32::from_rgb(0xF5, 0xEE, 0xE0),
        fg: Color32::from_rgb(0x37, 0x30, 0x2A),
        fg2: Color32::from_rgb(0x84, 0x74, 0x63),
        line: Color32::from_rgb(0xDD, 0xD0, 0xBA),
        mark: Color32::from_rgb(0xA0, 0x6A, 0x28),
    };

    pub const GRAPHITE: Self = Self {
        name: "石墨",
        bg: Color32::from_rgb(0x14, 0x15, 0x19),
        fg: Color32::from_rgb(0xC6, 0xC7, 0xCD),
        fg2: Color32::from_rgb(0x7A, 0x7B, 0x85),
        line: Color32::from_rgb(0x2A, 0x2B, 0x32),
        mark: Color32::from_rgb(0x58, 0xC7, 0xDC),
    };

    pub const INK: Self = Self {
        name: "墨褐",
        bg: Color32::from_rgb(0x1A, 0x16, 0x13),
        fg: Color32::from_rgb(0xCF, 0xC3, 0xB1),
        fg2: Color32::from_rgb(0x8A, 0x7B, 0x6A),
        line: Color32::from_rgb(0x2F, 0x28, 0x22),
        mark: Color32::from_rgb(0xC9, 0x9B, 0x65),
    };

    pub const ALL: [Self; 4] = [Self::PAPER, Self::CREAM, Self::GRAPHITE, Self::INK];

    /// 暗色预设需要把玻璃、阴影、粒子都调成另一套参数。
    pub fn is_dark(self) -> bool {
        let sum = self.bg.r() as u16 + self.bg.g() as u16 + self.bg.b() as u16;
        sum < 0x80 * 3
    }
}

/// 界面令牌。外壳固定亮色，不跟随系统。
pub struct Theme {
    pub ink: Color32,
    pub ink2: Color32,
    pub ink3: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub accent_deep: Color32,
    pub danger: Color32,

    pub glass_fill: Color32,
    pub glass_fill_strong: Color32,
    pub glass_rim: Color32,
    pub glass_edge: Color32,

    pub radius_win: u8,
    pub radius_panel: u8,
    pub radius_card: u8,
    pub radius_ctl: u8,

    pub space_s: f32,
    pub space_m: f32,
    pub space_l: f32,
    pub space_xl: f32,

    pub cap: f32,
    pub body: f32,
    pub lead: f32,
    pub h1: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            ink: Color32::from_rgb(0x16, 0x16, 0x1C),
            ink2: Color32::from_rgb(0x5C, 0x5C, 0x6B),
            ink3: Color32::from_rgb(0x93, 0x94, 0xA5),
            accent: Color32::from_rgb(0x2F, 0xA8, 0xF0),
            accent2: Color32::from_rgb(0x4B, 0xE0, 0xEA),
            accent_deep: Color32::from_rgb(0x17, 0x80, 0xC8),
            danger: Color32::from_rgb(0xE5, 0x48, 0x4D),

            glass_fill: Color32::from_white_alpha(168),
            glass_fill_strong: Color32::from_white_alpha(220),
            glass_rim: Color32::from_white_alpha(148),
            glass_edge: Color32::from_white_alpha(235),

            radius_win: 30,
            radius_panel: 24,
            radius_card: 22,
            radius_ctl: 12,

            space_s: 10.0,
            space_m: 14.0,
            space_l: 22.0,
            space_xl: 34.0,

            cap: 11.0,
            body: 13.0,
            lead: 15.0,
            h1: 30.0,
        }
    }
}

impl Theme {
    pub fn apply(&self, ctx: &egui::Context) {
        ctx.all_styles_mut(|style| self.write_into(style));
    }

    pub fn write_into(&self, style: &mut egui::Style) {
        style.spacing.item_spacing = egui::vec2(self.space_s, self.space_s);
        style.spacing.button_padding = egui::vec2(self.space_m, self.space_m);

        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(self.body, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(self.body, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(self.h1, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(self.cap, FontFamily::Proportional),
        );

        let mut visuals = Visuals::light();
        visuals.override_text_color = Some(self.ink);
        visuals.panel_fill = Color32::from_rgb(0xF4, 0xF5, 0xF8);
        visuals.window_fill = Color32::from_rgb(0xF4, 0xF5, 0xF8);
        visuals.extreme_bg_color = self.glass_fill_strong;
        visuals.faint_bg_color = self.glass_fill;
        visuals.hyperlink_color = self.accent_deep;
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.30);
        visuals.selection.stroke = Stroke::new(1.0, self.accent);

        let r = CornerRadius::same(self.radius_ctl);
        visuals.widgets.noninteractive.corner_radius = r;
        visuals.widgets.inactive.corner_radius = r;
        visuals.widgets.hovered.corner_radius = r;
        visuals.widgets.active.corner_radius = r;
        visuals.widgets.open.corner_radius = r;

        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.glass_rim);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.ink2);
        visuals.widgets.inactive.bg_fill = self.glass_fill;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.ink);
        visuals.widgets.hovered.bg_fill = self.glass_fill_strong;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.ink);
        visuals.widgets.active.bg_fill = self.glass_fill_strong;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.accent_deep);

        style.visuals = visuals;
    }
}

/// 临时方案：从系统里捞一个中文字体装进 egui。
/// 正式版必须内置字体文件（并且子集化），这里只是让开发期能看到中文。
pub fn install_cjk_font(ctx: &egui::Context) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::Arc;

        use eframe::egui::FontData;

        const CANDIDATES: [&str; 4] = [
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simhei.ttf",
            "/System/Library/Fonts/PingFang.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ];

        let mut fonts = egui::FontDefinitions::default();
        for path in CANDIDATES {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "cjk".to_owned());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_presets_and_two_of_them_dark() {
        assert_eq!(ReadingStyle::ALL.len(), 4);
        let dark = ReadingStyle::ALL.iter().filter(|s| s.is_dark()).count();
        assert_eq!(dark, 2);
    }

    #[test]
    fn panel_fill_is_not_the_reading_bg() {
        // 外壳与阅读层是两套底色，别混用
        let ctx = egui::Context::default();
        Theme::default().apply(&ctx);
        let style = ctx.style_of(egui::Theme::Light);
        assert_ne!(style.visuals.panel_fill, ReadingStyle::PAPER.bg);
    }
}
