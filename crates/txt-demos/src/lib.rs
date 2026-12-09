pub mod demos;

use anyhow::Result;
use gpui::{App, AppContext as _, Bounds, Context, Render, WindowBounds, WindowOptions, px, size};

use txt_gpui::assets::{self, Assets};
use txt_gpui::ui::ThemeState;

fn bootstrap<D>(cx: &mut App, title: &'static str, new_demo: fn(&mut Context<D>) -> D) -> Result<()>
where
    D: Render + 'static,
{
    assets::register_fonts(cx);
    ThemeState::init(cx);

    let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(480.), px(360.))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        ..Default::default()
    };

    cx.open_window(options, move |_window, cx| cx.new(new_demo))?;
    cx.activate(true);
    Ok(())
}

fn run<D>(cx: &mut App, title: &'static str, new_demo: fn(&mut Context<D>) -> D)
where
    D: Render + 'static,
{
    if let Err(err) = bootstrap(cx, title, new_demo) {
        log::error!("启动失败：{err:#}");
        cx.quit();
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn launch<D>(title: &'static str, new_demo: fn(&mut Context<D>) -> D)
where
    D: Render + 'static,
{
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| run(cx, title, new_demo));
}

// Web 端：由浏览器驱动帧，返回的句柄必须一直持有，drop 掉 app 就没了。
#[cfg(target_family = "wasm")]
thread_local! {
    static APP: std::cell::RefCell<Option<gpui::ApplicationHandle>> = std::cell::RefCell::new(None);
}

#[cfg(target_family = "wasm")]
pub fn launch<D>(title: &'static str, new_demo: fn(&mut Context<D>) -> D)
where
    D: Render + 'static,
{
    gpui_platform::web_init();
    let handle = gpui_platform::application()
        .with_assets(Assets)
        .run_embedded(move |cx| run(cx, title, new_demo));
    APP.with(|cell| *cell.borrow_mut() = Some(handle));
}

/// 生成两条入口：桌面 `main`、web `wasm_bindgen(start)`。
#[macro_export]
macro_rules! demo_entry {
    ($title:literal, $ty:ty) => {
        #[cfg(not(target_family = "wasm"))]
        fn main() {
            $crate::launch::<$ty>($title, <$ty>::new);
        }

        #[cfg(target_family = "wasm")]
        #[wasm_bindgen::prelude::wasm_bindgen(start)]
        pub fn start() {
            $crate::launch::<$ty>($title, <$ty>::new);
        }
    };
}
