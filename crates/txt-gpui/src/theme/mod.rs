#![allow(dead_code)]

use std::sync::LazyLock;

use gpui::{Hsla, rgba};

pub mod paper;
pub mod tokens;

use tokens as t;

#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: Hsla,
    // 卡片 / 面板 / hover 底色
    pub surface: Hsla,
    // 被按下的表面
    pub surface_raised: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    // 强调色或危险色底上的前景，恒为高对比的那一端
    pub text_on_accent: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    pub accent_ring: Hsla,
    pub danger: Hsla,
    pub danger_pressed: Hsla,
    // 浮层遮罩：压暗下层内容，本身不是可见色块
    pub scrim: Hsla,
}

fn c(hex: u32) -> Hsla {
    Hsla::from(rgba((hex << 8) | 0xff))
}

static SHELL: LazyLock<Theme> = LazyLock::new(|| Theme {
    bg: c(t::NEAR_BLACK),
    surface: c(t::SURFACE_2),
    surface_raised: c(t::SURFACE_3),
    text: c(t::WHITE),
    text_muted: c(t::SILVER),
    text_on_accent: c(t::WHITE),
    border: c(t::WHITE).alpha(0.08),
    accent: c(t::BLUE),
    accent_ring: c(t::BLUE).alpha(0.55),
    danger: c(t::DANGER),
    danger_pressed: c(t::DANGER_PRESSED),
    scrim: c(t::VOID).opacity(0.5),
});

pub fn shell() -> &'static Theme {
    &SHELL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn shell_semantics_point_the_right_way(_cx: &mut gpui::TestAppContext) {
        let theme = shell();

        assert!(
            theme.text.l > theme.bg.l + 0.5,
            "text 与 bg 的亮度差过小：{} vs {}",
            theme.text.l,
            theme.bg.l
        );
        assert!(theme.text_muted.l > theme.bg.l, "次级文字看不清");
        assert!(
            theme.surface.l > theme.bg.l,
            "卡片应该比内容区更亮，否则浮不起来"
        );

        // 蓝：0x0099ff，色相在 203 度附近
        assert!(
            (theme.accent.h * 360. - 203.).abs() < 8.,
            "强调色不是设计稿的蓝：{}",
            theme.accent.h * 360.
        );
        // 红：0xe8112a，色相在 351 度附近
        assert!(
            theme.danger.h * 360. < 10. || theme.danger.h * 360. > 340.,
            "危险色不是红：{}",
            theme.danger.h * 360.
        );
        assert!(theme.border.a < 0.2, "描边必须很淡，否则是格子而不是边界");
    }

    // 同一个 hex 不该被解析成偏色：0xffffff 必须是纯白
    #[gpui::test]
    fn hex_is_read_as_rgb_not_rgba(_cx: &mut gpui::TestAppContext) {
        let white = c(0xffffff);
        assert!((white.l - 1.).abs() < 0.001, "白色亮度 {}", white.l);
        assert!(white.s < 0.001, "白色饱和度 {}", white.s);
    }
}
