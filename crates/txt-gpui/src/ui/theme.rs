use gpui::{App, Global, Rgba, rgb};

pub use crate::domain::Appearance;

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// 窗口/正文底色
    pub surface: Rgba,
    /// 标题栏、卡片、按钮底
    pub surface_elevated: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    /// accent 上的前景色
    pub on_accent: Rgba,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            surface: rgb(0x16161a),
            surface_elevated: rgb(0x232329),
            border: rgb(0x2f2f37),
            text: rgb(0xe6e6e9),
            text_muted: rgb(0x8f8f99),
            accent: rgb(0x7c9cff),
            on_accent: rgb(0x0b0b0d),
        }
    }

    pub fn light() -> Self {
        Self {
            surface: rgb(0xf7f4ee),
            surface_elevated: rgb(0xffffff),
            border: rgb(0xded8cc),
            text: rgb(0x24232a),
            text_muted: rgb(0x6b6a72),
            accent: rgb(0x3f63d8),
            on_accent: rgb(0xffffff),
        }
    }

    pub fn of(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Dark => Self::dark(),
            Appearance::Light => Self::light(),
        }
    }
}

/// 全局主题状态。gpui 的 `Global` 是「不需要 Entity 就能读的 app 级单例」，
/// 主题、配置、遥测这类东西都适合放这里。
#[derive(Clone, Copy, Debug)]
pub struct ThemeState {
    pub appearance: Appearance,
    pub theme: Theme,
}

impl Global for ThemeState {}

impl ThemeState {
    pub fn init(cx: &mut App) {
        Self::set(cx, Appearance::Dark);
    }

    pub fn set(cx: &mut App, appearance: Appearance) {
        cx.set_global(Self {
            appearance,
            theme: Theme::of(appearance),
        });
    }

    /// 没初始化时也不 panic，退到 dark —— 组件可以在任何时机安全地问「现在什么主题」。
    pub fn current(cx: &App) -> Theme {
        cx.try_global::<Self>()
            .map(|state| state.theme)
            .unwrap_or_else(Theme::dark)
    }

    pub fn appearance(cx: &App) -> Appearance {
        cx.try_global::<Self>()
            .map(|state| state.appearance)
            .unwrap_or_default()
    }

    pub fn toggle(cx: &mut App) {
        Self::set(cx, Self::appearance(cx).toggled());
    }
}
