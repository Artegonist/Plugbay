mod app;
mod device;

fn main() -> eframe::Result {
    eframe::run_native(
        "Plugbay",
        eframe::NativeOptions::default(),
        Box::new(|_cc| {
            Ok(Box::new(app::PlugbayApp::new(Box::new(device::DemoSource))))
        }),
    )
}
