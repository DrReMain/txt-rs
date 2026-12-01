use eframe::egui;

pub struct TxtApp;

impl eframe::App for TxtApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("txt-rs");
            ui.label("同一份 App，原生窗口与浏览器共用");
        });
    }
}
