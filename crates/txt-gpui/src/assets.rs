use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

pub mod icons {
    pub const MINUS: &str = "icons/minus.svg";
    pub const SQUARE: &str = "icons/square.svg";
    pub const RESTORE: &str = "icons/restore.svg";
    pub const CLOSE: &str = "icons/x.svg";
}

pub mod logo {
    pub const MARK_64: &str = "logo/txt-logo-64.png";
    pub const MARK_512: &str = "logo/txt-logo-512.png";
}

const ASSETS: &[(&str, &[u8])] = &[
    (icons::MINUS, include_bytes!("../assets/icons/minus.svg")),
    (icons::SQUARE, include_bytes!("../assets/icons/square.svg")),
    (
        icons::RESTORE,
        include_bytes!("../assets/icons/restore.svg"),
    ),
    (icons::CLOSE, include_bytes!("../assets/icons/x.svg")),
    (
        logo::MARK_64,
        include_bytes!("../assets/logo/txt-logo-64.png"),
    ),
    (
        logo::MARK_512,
        include_bytes!("../assets/logo/txt-logo-512.png"),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ASSETS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ASSETS
            .iter()
            .filter(|(name, _)| path.is_empty() || name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

// ---------------------------------------------------------------------------
// 字体
// ---------------------------------------------------------------------------

pub const FONT_FAMILY: &str = "霞鹜文楷 轻便版";

// 必须是 TrueType 轮廓（glyf/loca）：wasm 下 CID-keyed CFF 的 .otf 会光栅化成乱码。
const FONTS: &[&[u8]] = &[include_bytes!("../assets/fonts/LXGWWenKaiLite-Regular.ttf")];

pub fn bundled_fonts() -> Vec<Cow<'static, [u8]>> {
    FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect()
}

/// 注册内置字体。失败只记日志、返回 false，不 panic ——
/// web 上 panic 的结果就是一块白屏，而且错误信息会被吞掉。
pub fn register_fonts(cx: &App) -> bool {
    match cx.text_system().add_fonts(bundled_fonts()) {
        Ok(()) => true,
        Err(err) => {
            log::error!("内置字体加载失败：{err}");
            false
        }
    }
}
