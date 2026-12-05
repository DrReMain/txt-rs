// wasm 下入口是 wasm_bindgen(start)，不是 fn main
#![cfg_attr(target_family = "wasm", no_main)]

mod assets;
mod chrome;
mod theme;

use assets::Assets;
use gpui::{App, Context, Window, div, prelude::*};
use gpui_platform::application;

use assets::FONT_FAMILY;

struct Root;

impl Render for Root {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg)
            .font_family(FONT_FAMILY)
            // 标题栏在 Windows / macOS 上是自绘的，在 Web 上是 0 高度
            .child(chrome::titlebar(window))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.text)
                    .text_3xl()
                    .child("正文区"),
            )
    }
}

fn load_bundled_fonts(cx: &mut App) {
    cx.text_system()
        .add_fonts(assets::fonts())
        .expect("failed to load bundled fonts");
}

fn open_root(cx: &mut App) {
    load_bundled_fonts(cx);
    chrome::install_app_menu(cx);

    let options = chrome::window_options(cx);
    cx.open_window(options, |_window, cx| cx.new(|_cx| Root))
        .unwrap();
    cx.activate(true);
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    application().with_assets(Assets).run(open_root);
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
    let handle = application().with_assets(Assets).run_embedded(open_root);
    APP.with(|cell| *cell.borrow_mut() = Some(handle));
}
