pub mod app;
mod assets;
pub mod chrome;
pub mod feature;
pub mod theme;
pub mod ui;

pub use app::{Root, Route};

use gpui::{App, AppContext};

fn open_root(cx: &mut App) {
    cx.text_system()
        .add_fonts(assets::fonts())
        .expect("failed to load bundled fonts");

    chrome::install_app_menu(cx);

    let options = chrome::window_options(cx);
    cx.open_window(options, |window, cx| cx.new(|cx| Root::new(window, cx)))
        .unwrap();
    cx.activate(true);
}

// 桌面入口。真正的装配在 open_root 里，bin 只负责把控制权交进来
#[cfg(not(target_family = "wasm"))]
pub fn run() {
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(open_root);
}

// Web 端：由浏览器驱动帧，所以用 run_embedded。
// 它返回的句柄必须一直持有，drop 掉整个 app 就没了
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use std::cell::RefCell;

    thread_local! {
        static APP: RefCell<Option<gpui::ApplicationHandle>> = RefCell::new(None);
    }

    gpui_platform::web_init();
    let handle = gpui_platform::application()
        .with_assets(assets::Assets)
        .run_embedded(open_root);
    APP.with(|cell| *cell.borrow_mut() = Some(handle));
}

#[cfg(test)]
mod tests;
