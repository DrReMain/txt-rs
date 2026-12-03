use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    let window = eframe::web_sys::window()
        .ok_or_else(|| JsValue::from_str("没有 window: 不是在浏览器里跑"))?;

    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("没有 document"))?;

    let canvas = document
        .get_element_by_id("txt-canvas")
        .ok_or_else(|| JsValue::from_str("页面上找不到 id 为 txt-canvas 的元素"))?
        .dyn_into::<eframe::web_sys::HtmlCanvasElement>()
        .map_err(|_| JsValue::from_str("id 为 txt-canvas 的元素不是 canvas"))?;

    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|_cc| Ok(Box::new(crate::app::TxtApp::default()))),
        )
        .await
}
