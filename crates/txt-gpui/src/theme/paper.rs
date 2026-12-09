use std::sync::LazyLock;

use gpui::{Hsla, rgba};

// 阅读页的三种纸。这里只有"主色 + 墨色 + 纹理参数"，没有应用级主题：
// 外壳永远是暗的，纸只是阅读区内部的样式
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaperKind {
    Graphite,
    Sepia,
    Rice,
}

impl PaperKind {
    pub const ALL: [PaperKind; 3] = [Self::Graphite, Self::Sepia, Self::Rice];

    // 界面不给纸起名字，只给代码一个稳定的代号：debug_selector 与测试断言都靠它
    pub fn code(self) -> &'static str {
        match self {
            Self::Graphite => "graphite",
            Self::Sepia => "sepia",
            Self::Rice => "rice",
        }
    }

    // 落盘的偏好要能读回来。认不出就当没写过，交给调用方回落到默认纸
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

// 纸纹的生成参数。tile 是 512×512 的无缝位图，见 ui/grain.rs
#[derive(Clone, Copy, Debug)]
pub struct GrainSpec {
    // 颗粒：一半压暗、一半提亮，比例分开调，"纸"与"旧纸"的差别就在这两个数上
    pub dark: u32,
    pub light: u32,
    pub dark_alpha: f32,
    pub light_alpha: f32,
    // 纤维：细短线上叠一点方向感，纯噪声看起来像电视雪花而不是纸
    pub fiber: f32,
}

pub struct Paper {
    // 纸面主色
    pub bg: Hsla,
    // 纸上浮起的东西：卡片、选中的纸样
    pub card: Hsla,
    // 正文
    pub ink: Hsla,
    // 次级文字：提示、页码
    pub ink_muted: Hsla,
    // 最弱的一层：分隔线、禁用态
    pub ink_faint: Hsla,
    pub grain: GrainSpec,
}

fn c(hex: u32) -> Hsla {
    Hsla::from(rgba((hex << 8) | 0xff))
}

static GRAPHITE: LazyLock<Paper> = LazyLock::new(|| Paper {
    bg: c(0x24252a),
    card: c(0x2d2e34),
    ink: c(0xd9d6cf),
    ink_muted: c(0x9c9890),
    ink_faint: c(0x6b6862),
    grain: GrainSpec {
        dark: 0x101216,
        light: 0x40434b,
        dark_alpha: 0.11,
        light_alpha: 0.055,
        fiber: 0.035,
    },
});

static SEPIA: LazyLock<Paper> = LazyLock::new(|| Paper {
    bg: c(0xcfb894),
    card: c(0xdcc7a6),
    ink: c(0x33281c),
    ink_muted: c(0x6b5943),
    ink_faint: c(0x9b8a72),
    grain: GrainSpec {
        dark: 0x6b5334,
        light: 0xf3e6cc,
        dark_alpha: 0.075,
        light_alpha: 0.07,
        fiber: 0.05,
    },
});

static RICE: LazyLock<Paper> = LazyLock::new(|| Paper {
    bg: c(0xf4efe3),
    card: c(0xfbf8f0),
    ink: c(0x23211d),
    ink_muted: c(0x6f6a60),
    ink_faint: c(0xa29b8f),
    grain: GrainSpec {
        dark: 0x8a8172,
        light: 0xffffff,
        dark_alpha: 0.05,
        light_alpha: 0.05,
        fiber: 0.045,
    },
});

pub fn get(kind: PaperKind) -> &'static Paper {
    match kind {
        PaperKind::Graphite => &GRAPHITE,
        PaperKind::Sepia => &SEPIA,
        PaperKind::Rice => &RICE,
    }
}

// 首次进入阅读页用哪张纸
pub fn default_kind() -> PaperKind {
    PaperKind::Graphite
}

#[cfg(test)]
mod tests {
    use super::*;

    // 纸必须读得清：正文与纸面的亮度差要够，且方向要对（深纸浅字 / 浅纸深字）
    #[gpui::test]
    fn every_paper_keeps_ink_readable(_cx: &mut gpui::TestAppContext) {
        for kind in PaperKind::ALL {
            let paper = get(kind);
            let gap = (paper.ink.l - paper.bg.l).abs();
            assert!(gap > 0.35, "{} 的墨与纸亮度差太小：{:.3}", kind.code(), gap);
            assert!(
                paper.ink_muted.l != paper.bg.l,
                "{} 的次级文字与纸面同亮度",
                kind.code()
            );
            assert!(
                paper.card.l > paper.bg.l,
                "{} 的卡片没比纸面更亮，浮不起来",
                kind.code()
            );
        }
    }

    // 石墨是深纸浅字，另外两张是浅纸深字——这条反过来就说明预设写反了
    #[gpui::test]
    fn papers_point_the_way_they_are_named(_cx: &mut gpui::TestAppContext) {
        let graphite = get(PaperKind::Graphite);
        assert!(graphite.bg.l < 0.3, "石墨纸不够深：{}", graphite.bg.l);
        assert!(graphite.ink.l > graphite.bg.l, "石墨纸应该是浅色字");

        for kind in [PaperKind::Sepia, PaperKind::Rice] {
            let paper = get(kind);
            assert!(paper.bg.l > 0.6, "{} 不够浅：{}", kind.code(), paper.bg.l);
            assert!(paper.ink.l < paper.bg.l, "{} 应该是深色字", kind.code());
        }

        // 三张纸必须互相看得出区别，否则"预设"没有意义
        let hues = PaperKind::ALL.map(|kind| get(kind).bg.h);
        assert!(
            (hues[0] - hues[1]).abs() > 0.01 || (hues[1] - hues[2]).abs() > 0.01,
            "三张纸的色相几乎一样"
        );
    }
}
