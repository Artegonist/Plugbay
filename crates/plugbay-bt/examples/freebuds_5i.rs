//! Read only the connected FreeBuds 5i; never print Bluetooth identifiers.
#[cfg(feature = "native")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use plugbay_bt::{Action, DeviceManager};
    use plugbay_core::DeviceModel;
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let mut manager = DeviceManager::new(false)?;
    manager.apply(Action::Scan)?;
    let mut found = manager
        .snapshot
        .devices
        .iter()
        .filter(|d| d.model == DeviceModel::HuaweiFreeBuds5i);
    let id = found.next().ok_or("FreeBuds 5i not found")?.id.clone();
    if found.next().is_some() {
        return Err("More than one FreeBuds 5i found".into());
    }
    manager.apply(Action::Connect(id.clone()))?;
    let d = manager
        .snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .ok_or("FreeBuds 5i no longer present")?;
    println!(
        "FreeBuds 5i: {:?}, ANC: {:?}, EQ: {:?}",
        d.battery, d.anc, d.eq
    );
    manager.apply(Action::Disconnect(id))?;
    Ok(())
}
#[cfg(not(feature = "native"))]
fn main() {
    eprintln!("Requires --features native");
}
