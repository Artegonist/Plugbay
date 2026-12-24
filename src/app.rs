use crate::device::{Bus, Device, DeviceSource};
use crate::theme::{Theme, THEMES};
use eframe::egui::{self, Frame, Margin, RichText, Sense, Stroke};

pub struct PlugbayApp {
    source: Box<dyn DeviceSource>,
    devices: Vec<Device>,
    selected: Option<usize>,
    search: String,
    filter: Option<Bus>,
    theme: Theme,
}

fn panel(t: Theme) -> Frame {
    Frame::new()
        .fill(t.panel)
        .corner_radius(12)
        .inner_margin(12)
        .outer_margin(Margin::same(5))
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
            theme: THEMES[0],
        }
    }

    fn card(&self, ui: &mut egui::Ui, i: usize) -> bool {
        let (t, d) = (self.theme, &self.devices[i]);
        let border = if self.selected == Some(i) { t.accent } else { t.card };
        let color = if d.connected { t.text } else { t.dim };
        Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(2.0, border))
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(170.0);
                ui.label(RichText::new(&d.name).strong().color(color));
                let state = if d.connected { "connected" } else { "offline" };
                ui.label(RichText::new(format!("{} · {state}", d.bus.label())).small().color(t.dim));
            })
            .response
            .interact(Sense::click())
            .clicked()
    }
}

impl eframe::App for PlugbayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.theme.apply(ctx);
        let t = self.theme;
        let bare = Frame::new().fill(t.bg);

        egui::TopBottomPanel::top("top")
            .frame(panel(t))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Plugbay");
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search"));
                    if ui.button("Refresh").clicked() {
                        self.devices = self.source.scan();
                        self.selected = None;
                    }
                    egui::ComboBox::from_id_salt("theme")
                        .selected_text(self.theme.name)
                        .show_ui(ui, |ui| {
                            for th in THEMES {
                                ui.selectable_value(&mut self.theme, th, th.name);
                            }
                        });
                });
            });

        egui::SidePanel::left("filters")
            .frame(panel(t))
            .resizable(false)
            .exact_width(120.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.label(RichText::new("Devices").small().color(t.dim));
                ui.selectable_value(&mut self.filter, None, "All");
                for bus in [Bus::Usb, Bus::Bluetooth] {
                    ui.selectable_value(&mut self.filter, Some(bus), bus.label());
                }
            });

        egui::SidePanel::right("details")
            .frame(panel(t))
            .resizable(false)
            .exact_width(210.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let Some(i) = self.selected else {
                    ui.label(RichText::new("Select a device").color(t.dim));
                    return;
                };
                let d = &mut self.devices[i];
                ui.heading(&d.name);
                ui.label(format!("Bus: {}", d.bus.label()));
                ui.monospace(format!("{:04x}:{:04x}", d.vendor_id, d.product_id));
                ui.add_space(8.0);
                ui.checkbox(&mut d.connected, "Connected (demo)");
            });

        egui::CentralPanel::default()
            .frame(bare.inner_margin(5))
            .show(ctx, |ui| {
                let query = self.search.to_lowercase();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..self.devices.len() {
                            let d = &self.devices[i];
                            if self.filter.map_or(true, |b| b == d.bus)
                                && d.name.to_lowercase().contains(&query)
                                && self.card(ui, i)
                            {
                                self.selected = Some(i);
                            }
                        }
                    });
                });
            });
    }
}
