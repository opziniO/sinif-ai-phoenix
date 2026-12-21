mod elo;
mod firebase;
mod models;
mod storage;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([460.0, 840.0])
            .with_min_inner_size([360.0, 620.0])
            .with_title("Sınıf AI Quiz"),
        ..Default::default()
    };

    eframe::run_native(
        "Sınıf AI Quiz",
        options,
        Box::new(|cc| Ok(Box::new(ui::QuizApp::new(cc)))),
    )
}
