mod app;
mod device;
mod theme;

fn main() -> eframe::Result {
    eframe::run_native(
        "Plugbay",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default().with_inner_size([900.0, 560.0]),
            ..Default::default()
        },
        Box::new(|_cc| {
            Ok(Box::new(app::PlugbayApp::new(Box::new(device::DemoSource))))
        }),
    )
}
