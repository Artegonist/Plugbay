//! Live control readback. Opt in to reversible writes with --verify-controls.
#[cfg(feature = "native")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use plugbay_bt::{Action, DeviceManager};
    use plugbay_core::{Command, DeviceModel, NoiseControlMode, TapAction};
    if std::env::args().any(|a| a == "--soak") {
        return soak();
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let mut manager = DeviceManager::new(false)?;
    manager.apply(Action::Scan)?;
    let mut found = manager
        .snapshot
        .devices
        .iter()
        .filter(|d| d.model == DeviceModel::RealmeBudsAir8Pro);
    let id = found
        .next()
        .ok_or("Air 8 Pro not found; pair in system Bluetooth settings first")?
        .id
        .clone();
    if found.next().is_some() {
        return Err("More than one Air 8 Pro found; connect only the test pair".into());
    }
    if std::env::args().any(|a| a == "--identity") {
        use plugbay_bt::adapter::RadioAdapter;
        manager.apply(Action::Disconnect(id.clone()))?;
        let mut adapter = plugbay_bt::native_adapter();
        let mut link = adapter.open(&id, DeviceModel::RealmeBudsAir8Pro)?;
        println!(
            "TL product ID: {:06X}",
            plugbay_protocols::realme::Buds::product_id(link.as_mut())?
        );
        return Ok(());
    }
    manager.apply(Action::Connect(id.clone()))?;
    let original = manager
        .snapshot
        .devices
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .clone();
    println!("Air 8 Pro: {original:#?}");
    if std::env::args().any(|a| a == "--verify-controls") {
        // Always attempt restoration, even when a SET or its readback failed.
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for mode in [
                NoiseControlMode::Off,
                NoiseControlMode::Transparency,
                NoiseControlMode::On,
            ] {
                manager.apply(Action::Request(id.clone(), Command::Anc(mode)))?;
                let actual = manager
                    .snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == id)
                    .unwrap()
                    .anc;
                println!("ANC requested={mode:?}, readback={actual:?}");
                if actual != Some(mode) {
                    return Err("ANC readback mismatch".into());
                }
            }
            if let Some(initial) = original.latency {
                manager.apply(Action::Request(id.clone(), Command::Latency(!initial)))?;
                let actual = manager
                    .snapshot
                    .devices
                    .iter()
                    .find(|d| d.id == id)
                    .unwrap()
                    .latency;
                println!("Game requested={}, readback={actual:?}", !initial);
                if actual != Some(!initial) {
                    return Err("Game readback mismatch".into());
                }
            }
            if let Some(bindings) = &original.tap_bindings {
                for &binding in bindings {
                    let changed = plugbay_core::TapBinding {
                        action: if binding.action == TapAction::NextTrack {
                            TapAction::Disabled
                        } else {
                            TapAction::NextTrack
                        },
                        ..binding
                    };
                    manager.apply(Action::Request(id.clone(), Command::TapBinding(changed)))?;
                    let actual = &manager
                        .snapshot
                        .devices
                        .iter()
                        .find(|d| d.id == id)
                        .unwrap()
                        .tap_bindings;
                    println!("Tap requested={changed:?}, readback={actual:?}");
                    if !actual.as_ref().is_some_and(|all| all.contains(&changed)) {
                        return Err("Tap readback mismatch".into());
                    }
                    manager.apply(Action::Request(id.clone(), Command::TapBinding(binding)))?;
                }
            }
            Ok(())
        })();
        let mut restore_failed = false;
        let restore = original
            .anc
            .map(Command::Anc)
            .into_iter()
            .chain(original.latency.map(Command::Latency))
            .chain(
                original
                    .tap_bindings
                    .unwrap_or_default()
                    .into_iter()
                    .map(Command::TapBinding),
            );
        for command in restore {
            if let Err(error) = manager.apply(Action::Request(id.clone(), command)) {
                eprintln!("Restore failed for {command:?}: {error}");
                restore_failed = true;
            }
        }
        manager.apply(Action::Disconnect(id.clone()))?;
        result?;
        if restore_failed {
            return Err("Some original settings could not be restored".into());
        }
        println!("Live ANC/game/tap verification passed; original settings restored");
    } else {
        manager.apply(Action::Disconnect(id))?;
    }
    Ok(())
}

/// Exercise the same worker and cancellation path as the UI without changing settings.
#[cfg(feature = "native")]
fn soak() -> Result<(), Box<dyn std::error::Error>> {
    use plugbay_bt::{Action, Controller};
    use plugbay_core::{Command, DeviceModel};
    use std::time::Duration;
    let worker = Controller::spawn(false);
    let run = |action| -> Result<(), Box<dyn std::error::Error>> {
        wait_for(worker.send(action)?)?;
        Ok(())
    };
    run(Action::Scan)?;
    let peers: Vec<_> = worker
        .store
        .snapshot()
        .devices
        .into_iter()
        .filter(|d| d.model == DeviceModel::RealmeBudsAir8Pro)
        .collect();
    if peers.len() != 1 {
        return Err("Connect exactly one Air 8 Pro before --soak".into());
    }
    let id = peers[0].id.clone();
    for delay_ms in [1, 10, 50, 200] {
        run(Action::Disconnect(id.clone()))?;
        pause(Duration::from_secs(1));
        let opening = worker.send(Action::Connect(id.clone()))?;
        pause(Duration::from_millis(delay_ms));
        let closing = worker.send(Action::Disconnect(id.clone()))?;
        println!(
            "Cancelled open after {delay_ms} ms: {:?}",
            wait_for(opening)
        );
        wait_for(closing)?;
        pause(Duration::from_secs(2));
        run(Action::Connect(id.clone()))?;
        run(Action::Request(id.clone(), Command::Battery))?;
        println!("Reconnect and battery read passed after {delay_ms} ms cancellation");
    }
    pause(Duration::from_secs(5));
    run(Action::Disconnect(id))?;
    pause(Duration::from_secs(5));
    println!("Worker lifecycle soak passed");
    Ok(())
}
#[cfg(feature = "native")]
fn wait_for(mut completion: plugbay_bt::Completion) -> Result<(), Box<dyn std::error::Error>> {
    let start = std::time::Instant::now();
    loop {
        match completion.try_recv() {
            Ok(result) => return result.map_err(Into::into),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                return Err("Radio worker stopped".into());
            }
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                if start.elapsed().as_secs() >= 45 {
                    return Err("Radio worker completion timed out".into());
                }
                pause(std::time::Duration::from_millis(10));
            }
        }
    }
}

#[cfg(feature = "native")]
fn pause(duration: std::time::Duration) {
    let start = std::time::Instant::now();
    while start.elapsed() < duration {
        // Match the GUI's main run loop instead of blocking native callbacks.
        #[cfg(target_os = "macos")]
        objc2::rc::autoreleasepool(|_| {
            use objc2_foundation::{NSDate, NSRunLoop};
            NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.001));
        });
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(not(feature = "native"))]
fn main() {
    eprintln!("Requires --features native");
}
