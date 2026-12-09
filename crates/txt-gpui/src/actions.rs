//! 应用级快捷键。
//!
//! 骨架期就把 action / key_context 这条线立起来，后面加功能只是「加 action +
//! 加一条 binding」；等 UI 长到 20 个按钮再补，就是全局重构。
//! 约定：action 的 handler 挂在**根视图**上（键盘事件从焦点往上冒泡，
//! 挂在子视图上不一定收得到）。

use gpui::{App, KeyBinding, actions};

actions!(
    gpui,
    [
        NextChapter,
        PrevChapter,
        IncreaseFontSize,
        DecreaseFontSize,
        ToggleTheme
    ]
);

pub fn bind(cx: &mut App) {
    cx.bind_keys([
        // 阅读器上下文。`space` 翻页是阅读器的默认直觉，骨架期先接到「下一章」
        KeyBinding::new("space", NextChapter, Some("reader")),
        KeyBinding::new("pagedown", NextChapter, Some("reader")),
        KeyBinding::new("pageup", PrevChapter, Some("reader")),
        KeyBinding::new("j", NextChapter, Some("reader")),
        KeyBinding::new("k", PrevChapter, Some("reader")),
        // 字号：和 zed 的 zoom 键位一致
        KeyBinding::new("cmd-=", IncreaseFontSize, Some("reader")),
        KeyBinding::new("cmd-+", IncreaseFontSize, Some("reader")),
        KeyBinding::new("cmd--", DecreaseFontSize, Some("reader")),
        KeyBinding::new("cmd-t", ToggleTheme, Some("reader")),
    ]);
}

/// 键位字符串写错只会在运行期 panic（`KeyBinding::new` 内部解析失败就 abort），
/// 所以这里用编译期就能跑的用例把字符串先验一遍。
#[cfg(test)]
mod tests {
    /// 和 `bind` 里的字符串必须保持一致；改键位时两边一起改。
    const BINDINGS: &[&str] = &[
        "space", "pagedown", "pageup", "j", "k", "cmd-=", "cmd-+", "cmd--", "cmd-t",
    ];

    #[test]
    fn every_binding_parses() {
        for source in BINDINGS {
            assert!(
                gpui::Keystroke::parse(source).is_ok(),
                "快捷键 {source} 无法解析"
            );
        }
    }
}
