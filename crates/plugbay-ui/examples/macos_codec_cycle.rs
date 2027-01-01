//! Explicit, reversible Air8 Pro hardware check through the macOS UI preflight.
#[cfg(target_os = "macos")]
#[path = "../src/macos/audio.rs"]
mod audio;

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use audio::{DriverStatus, driver_status, validate_codec_action};
    use plugbay_bt::{Action, DeviceManager};
    use plugbay_core::{AudioCodec, Command, Connection, DeviceModel};
    if !std::env::args().any(|arg| arg == "--verify-codecs") {
        return Err(
            "Close Plugbay and opt in with --verify-codecs; settings will be restored".into(),
        );
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let mut manager = DeviceManager::new(false)?;
    manager.apply(Action::Scan)?;
    let peers: Vec<_> = manager
        .snapshot
        .devices
        .iter()
        .filter(|d| d.model == DeviceModel::RealmeBudsAir8Pro)
        .cloned()
        .collect();
    if peers.len() != 1 {
        return Err("Connect exactly one Air8 Pro".into());
    }
    let id = peers[0].id.clone();
    manager.apply(Action::Connect(id.clone()))?;
    let original = manager
        .snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .clone();
    let initial = original.codec.as_ref().ok_or("No codec readback")?.current;
    let status = driver_status();
    println!(
        "HAL={status:?}, original codec={initial:?}, battery={:?}",
        original.battery
    );
    if initial == AudioCodec::LhdcV5 && status != DriverStatus::Ready {
        return Err("Cannot safely restore an initial LHDC selection until HAL is loaded".into());
    }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let lhdc = Action::Request(id.clone(), Command::Codec(AudioCodec::LhdcV5));
        if status != DriverStatus::Ready {
            let reason = validate_codec_action(&lhdc, &manager.snapshot, false, false)
                .expect_err("Unloaded HAL must block LHDC before any write");
            println!("LHDC safely blocked: {reason}");
            if status == DriverStatus::Missing {
                println!("{}", audio::INSTALL_COMMAND);
            }
            manager.apply(Action::Request(id.clone(), Command::Battery))?;
        }
        for codec in [AudioCodec::Sbc, AudioCodec::Aac] {
            let action = Action::Request(id.clone(), Command::Codec(codec));
            validate_codec_action(&action, &manager.snapshot, false, false)?;
            let started = std::time::Instant::now();
            manager.apply(action)?;
            manager.apply(Action::Request(id.clone(), Command::Battery))?;
            let d = manager
                .snapshot
                .devices
                .iter()
                .find(|d| d.id == id)
                .unwrap();
            if d.connection != Connection::Connected
                || d.codec.is_none()
                || d.tap_bindings.is_none()
            {
                return Err("Controls were not recovered after codec selection".into());
            }
            println!(
                "Requested={codec:?}, readback={:?}, reconnected in {:?}, battery={:?}",
                d.codec.as_ref().unwrap().current,
                started.elapsed(),
                d.battery
            );
        }
        Ok(())
    })();
    if manager
        .snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .connection
        != Connection::Connected
    {
        manager.apply(Action::Connect(id.clone()))?;
    }
    let restore = std::iter::once(Command::Codec(initial))
        .chain(original.anc.map(Command::Anc))
        .chain(original.latency.map(Command::Latency))
        .chain(
            original
                .tap_bindings
                .unwrap_or_default()
                .into_iter()
                .map(Command::TapBinding),
        );
    for command in restore {
        manager.apply(Action::Request(id.clone(), command))?;
    }
    let restored = manager
        .snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .unwrap();
    if restored.codec.as_ref().map(|info| info.current) != Some(initial) {
        return Err("Original codec readback was not restored".into());
    }
    manager.apply(Action::Disconnect(id))?;
    result?;
    println!("Live codec cycle passed; original codec/ANC/game/taps restored");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This explicit HAL check requires macOS");
}
