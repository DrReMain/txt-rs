#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(target_family = "wasm", no_main)]

use anyhow::Result;
use gpui::{App, AppContext as _};
use gpui_platform::application;

use txt_gpui::assets::{self, Assets};

fn bootstrap(cx: &mut App) -> Result<()> {
    assets::register_fonts(cx);
    txt_gpui::ThemeState::init(cx);
    txt_gpui::actions::bind(cx);

    let options = txt_gpui::ui::window::options(cx, "txt");
    cx.open_window(options, |window, cx| {
        let root = cx.new(txt_gpui::app::Root::new);
        let focus_handle = root.read(cx).focus_handle();
        window.focus(&focus_handle, cx);
        root
    })?;

    cx.activate(true);
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn main() -> Result<()> {
    application().with_assets(Assets).run(|cx| {
        if let Err(err) = bootstrap(cx) {
            log::error!("启动失败：{err:#}");
            cx.quit();
        }
    });
    Ok(())
}

// Web 端：由浏览器驱动帧，所以用 run_embedded
// 它返回的句柄必须一直持有，drop 掉整个 app 就没了
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use std::cell::RefCell;

    thread_local! {
        static APP: RefCell<Option<gpui::ApplicationHandle>> = RefCell::new(None);
    }

    gpui_platform::web_init();
    let handle = application().with_assets(Assets).run_embedded(|cx| {
        if let Err(err) = bootstrap(cx) {
            log::error!("启动失败：{err:#}");
            cx.quit();
        }
    });
    APP.with(|cell| *cell.borrow_mut() = Some(handle));
}
