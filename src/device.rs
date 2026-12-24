#[derive(Clone, Copy, PartialEq)]
pub enum Bus {
    Usb,
    Bluetooth,
}

impl Bus {
    pub fn label(self) -> &'static str {
        match self {
            Bus::Usb => "USB",
            Bus::Bluetooth => "Bluetooth",
        }
    }
}

#[derive(Clone)]
pub struct Device {
    pub name: String,
    pub bus: Bus,
    pub vendor_id: u16,
    pub product_id: u16,
    pub connected: bool,
}

/// The core implements this trait; the UI knows nothing else about hardware.
pub trait DeviceSource {
    fn scan(&mut self) -> Vec<Device>;
}

/// Phantom devices for working on the UI without the core.
pub struct DemoSource;

impl DeviceSource for DemoSource {
    fn scan(&mut self) -> Vec<Device> {
        use Bus::{Bluetooth as Bt, Usb};
        [
            ("Phantom Keyboard", Usb, true),
            ("Phantom Mouse", Usb, true),
            ("Phantom Headphones", Bt, true),
            ("Phantom Webcam", Usb, true),
            ("Phantom Gamepad", Bt, false),
            ("Phantom Flash Drive", Usb, false),
            ("Phantom Speaker", Bt, true),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, bus, connected))| Device {
            name: name.into(),
            bus,
            vendor_id: 0x1234,
            product_id: i as u16 + 1,
            connected,
        })
        .collect()
    }
}
