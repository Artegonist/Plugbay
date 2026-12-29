//! Run without a display, Bluetooth permission or platform libraries:
//! cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
use plugbay_bt::{
    Action, Controller, MockTransport, Transport,
    adapter::{RadioAdapter, Scan},
};
use plugbay_core::{Command, DeviceId, DeviceModel};
use std::io;

fn models() -> impl Iterator<Item = DeviceModel> {
    DeviceModel::CATALOG.iter().map(|&(_, model)| model)
}

struct DemoAdapter;

fn id(model: DeviceModel) -> DeviceId {
    DeviceId(format!("headless:{model:?}"))
}

impl RadioAdapter for DemoAdapter {
    fn scan(&mut self) -> Scan {
        let (classic, ble): (Vec<_>, Vec<_>) = models()
            .map(|model| (id(model), model))
            .partition(|(_, model)| !model.is_ble());
        Scan {
            classic: Ok(classic),
            ble: Ok(ble),
        }
    }

    fn open(&mut self, device: &DeviceId, model: DeviceModel) -> io::Result<Box<dyn Transport>> {
        if !models().any(|m| m == model) || *device != id(model) {
            return Err(io::ErrorKind::NotFound.into());
        }
        // Replace this with one OS link. The shared worker keeps the drivers.
        Ok(Box::new(MockTransport::new(model, [80, 75, 60])))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let controller = Controller::spawn_with(|| DemoAdapter);
    let run = |action| -> Result<(), Box<dyn std::error::Error>> {
        controller.send(action)?.blocking_recv()??;
        Ok(())
    };
    run(Action::Scan)?;
    for model in models() {
        run(Action::Connect(id(model)))?;
        run(Action::Request(id(model), Command::Battery))?;
    }
    run(Action::Refresh)?;
    for device in controller.store.snapshot().devices {
        println!(
            "{}: {:?}, battery {:?}",
            device.name, device.connection, device.battery
        );
    }
    Ok(())
}
