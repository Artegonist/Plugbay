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
    pub id: String,
    pub name: String,
    pub bus: Bus,
    pub vendor_id: u16,
    pub product_id: u16,
}

/// The core implements this trait; the UI knows nothing else about hardware.
pub trait DeviceSource {
    fn scan(&mut self) -> Vec<Device>;
}

pub struct DemoSource;

impl DeviceSource for DemoSource {
    fn scan(&mut self) -> Vec<Device> {
        let demo = |id: &str, name: &str, bus, vendor_id, product_id| Device {
            id: id.into(),
            name: name.into(),
            bus,
            vendor_id,
            product_id,
        };
        vec![
            demo("1", "Demo Keyboard", Bus::Usb, 0x1234, 0x0001),
            demo("2", "Demo Mouse", Bus::Usb, 0x1234, 0x0002),
            demo("3", "Demo Headphones", Bus::Bluetooth, 0x1234, 0x0003),
        ]
    }
}
