use crate::device::{Bus, Device, DeviceSource};
use eframe::egui;

pub struct PlugbayApp {
    source: Box<dyn DeviceSource>,
    devices: Vec<Device>,
    selected: Option<String>,
    search: String,
    filter: Option<Bus>,
}

impl PlugbayApp {
    pub fn new(mut source: Box<dyn DeviceSource>) -> Self {
        let devices = source.scan();
        Self {
            source,
            devices,
            selected: None,
            search: String::new(),
            filter: None,
        }
    }
}

impl eframe::App for PlugbayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Plugbay");
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search"));
                if ui.button("Refresh").clicked() {
                    self.devices = self.source.scan();
                }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(format!("Devices: {}", self.devices.len()));
        });

        egui::SidePanel::left("filters").show(ctx, |ui| {
            ui.selectable_value(&mut self.filter, None, "All");
            for bus in [Bus::Usb, Bus::Bluetooth] {
                ui.selectable_value(&mut self.filter, Some(bus), bus.label());
            }
        });

        egui::SidePanel::right("details")
            .min_width(220.0)
            .show(ctx, |ui| {
                let device = self
                    .devices
                    .iter()
                    .find(|d| Some(&d.id) == self.selected.as_ref());
                match device {
                    Some(d) => {
                        ui.heading(&d.name);
                        ui.label(format!("Bus: {}", d.bus.label()));
                        ui.monospace(format!("VID:PID {:04x}:{:04x}", d.vendor_id, d.product_id));
                    }
                    None => {
                        ui.label("Select a device");
                    }
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            let query = self.search.to_lowercase();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for d in &self.devices {
                    let bus_ok = self.filter.map_or(true, |b| b == d.bus);
                    if bus_ok && d.name.to_lowercase().contains(&query) {
                        let active = self.selected.as_ref() == Some(&d.id);
                        if ui.selectable_label(active, &d.name).clicked() {
                            self.selected = Some(d.id.clone());
                        }
                    }
                }
            });
        });
    }
}
