#[cfg(not(target_family = "wasm"))]
fn main() {
    txt_gpui::run();
}

#[cfg(target_family = "wasm")]
fn main() {
    txt_gpui::run_web();
}
