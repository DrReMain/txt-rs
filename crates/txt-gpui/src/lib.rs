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
    cx.open_window(options, |window, cx| {
        cx.new(|cx| Root::boot(window, cx, boot()))
    })
    .unwrap();
    cx.activate(true);
}

// 桌面端落盘，web 端只有内存：浏览器里还没有 IndexedDB 这条接缝
fn boot() -> app::Boot {
    #[cfg(not(target_family = "wasm"))]
    return app::Boot::Disk(app::storage::default_root());
    #[cfg(target_family = "wasm")]
    return app::Boot::Memory;
}

#[cfg(not(target_family = "wasm"))]
pub fn run() {
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(open_root);
}

// Web 端：由浏览器驱动帧，所以用 run_embedded。
// 它返回的句柄必须一直持有，drop 掉整个 app 就没了。
// 注意这里**不是** wasm 入口：入口是 bin 的 `main()`（trunk 用 wasm-bindgen 把它接上），
// 如果只靠 `#[wasm_bindgen(start)]`，bin 的空 main 不会引用库，链接器会把整个库丢掉
#[cfg(target_family = "wasm")]
pub fn run_web() {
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
