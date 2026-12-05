use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

const ASSETS: &[(&str, &[u8])] = &[
    (
        "icons/minus.svg",
        include_bytes!("../assets/icons/minus.svg"),
    ),
    (
        "icons/square.svg",
        include_bytes!("../assets/icons/square.svg"),
    ),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
    (
        "icons/restore.svg",
        include_bytes!("../assets/icons/restore.svg"),
    ),
    (
        "logo/txt-logo-64.png",
        include_bytes!("../assets/logo/txt-logo-64.png"),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let hit = ASSETS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes));
        Ok(hit)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

// 启动时整块交给 TextSystem 的字体，不走 AssetSource：
// 字体是按字节注册的，没有"用路径查资源"这层语义，混进 ASSETS 会让 load() 的契约变模糊。
// 必须是 TrueType 轮廓（glyf/loca）：wasm 下 CID-keyed CFF 的 .otf 会光栅化成乱码。
const FONTS: &[&[u8]] = &[include_bytes!("../assets/fonts/LXGWWenKaiLite-Regular.ttf")];

pub const FONT_FAMILY: &str = "霞鹜文楷 轻便版";

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect()
}
