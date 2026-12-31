//! End-to-end public API test. No platform Bluetooth library or display required.
use plugbay_bt::{
    Action, Controller, MockScenario, MockTransport, Transport, TransportError,
    adapter::{RadioAdapter, Scan},
};
use plugbay_core::{Command, Connection, DeviceId, DeviceModel, Equalizer, NoiseControlMode};
use std::{
    io,
    sync::{Arc, Condvar, Mutex},
};

fn id() -> DeviceId {
    DeviceId("adapter:1".into())
}

struct Adapter {
    first: bool,
}
impl RadioAdapter for Adapter {
    fn scan(&mut self) -> Scan {
        Scan {
            classic: Ok(vec![(id(), DeviceModel::NothingEarA)]),
            ble: Ok(vec![]),
        }
    }
    fn open(&mut self, device: &DeviceId, model: DeviceModel) -> io::Result<Box<dyn Transport>> {
        assert_eq!(device, &id());
        Ok(Box::new(Link {
            peer: MockTransport::new(model, [40, 50, 60]),
            fail_refresh: std::mem::take(&mut self.first),
            reads: 0,
        }))
    }
}
struct Link {
    peer: MockTransport,
    fail_refresh: bool,
    reads: usize,
}
impl Transport for Link {
    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        self.peer.write(frame)
    }
    fn read(&mut self) -> io::Result<Vec<u8>> {
        self.reads += 1;
        if self.fail_refresh && self.reads > 4 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.peer.read()
    }
}

#[test]
fn transport_timeout_is_published_before_completion_and_allows_reconnect() {
    let worker = Controller::spawn_with(|| Adapter { first: true });
    let run = |action| worker.send(action).unwrap().blocking_recv().unwrap();
    run(Action::Scan).unwrap();
    assert_eq!(
        worker.store.snapshot().devices[0].connection,
        Connection::Nearby
    );
    run(Action::Connect(id())).unwrap();
    assert_eq!(worker.store.snapshot().devices[0].battery.device, Some(40));
    assert!(matches!(
        run(Action::Refresh),
        Err(TransportError::Timeout(_))
    ));
    let snap = worker.store.snapshot();
    assert_eq!(snap.devices[0].connection, Connection::Disconnected);
    assert!(snap.error.is_some());
    run(Action::Connect(id())).unwrap();
    run(Action::Refresh).unwrap();
    assert!(matches!(
        run(Action::Level(id(), 0, 33)),
        Err(TransportError::Unsupported(_))
    ));
    assert!(matches!(
        run(Action::Simulate(id(), MockScenario::Disconnect)),
        Err(TransportError::Unsupported(_))
    ));
    assert_eq!(
        worker.store.snapshot().devices[0].connection,
        Connection::Connected
    );
    run(Action::Request(id(), Command::Eq(Equalizer::Bass))).unwrap();
    let snap = worker.store.snapshot();
    assert!(snap.error.is_none());
    assert_eq!(snap.devices[0].eq, Some(Equalizer::Bass));
    assert_eq!(snap.devices[0].battery.left, Some(40));
}

#[test]
fn emulator_faults_disconnect_only_the_target_and_allow_all_profiles_to_reconnect() {
    let worker = Controller::spawn(true);
    let run = |action| worker.send(action).unwrap().blocking_recv().unwrap();
    run(Action::Scan).unwrap();
    let initial = worker.store.snapshot();
    for device in &initial.devices {
        for scenario in [MockScenario::Timeout, MockScenario::Disconnect] {
            let error = run(Action::Simulate(device.id.clone(), scenario)).unwrap_err();
            assert!(matches!(
                (scenario, &error),
                (MockScenario::Timeout, TransportError::Timeout(_))
                    | (MockScenario::Disconnect, TransportError::Disconnected(_))
            ));
            let snapshot = worker.store.snapshot();
            assert_eq!(snapshot.error, Some(error.message()));
            for other in &snapshot.devices {
                assert_eq!(
                    other.connection,
                    if other.id == device.id {
                        Connection::Disconnected
                    } else {
                        Connection::Connected
                    }
                );
            }
            run(Action::Connect(device.id.clone())).unwrap();
            run(Action::Request(device.id.clone(), Command::Battery)).unwrap();
            let snapshot = worker.store.snapshot();
            let reconnected = snapshot.devices.iter().find(|d| d.id == device.id).unwrap();
            assert_eq!(reconnected.connection, Connection::Connected);
            assert_eq!(reconnected.battery, device.battery);
            assert!(snapshot.error.is_none());
        }
    }
}

#[test]
fn slow_mock_response_keeps_the_worker_queue_and_transport_usable() {
    let worker = Controller::spawn(true);
    worker
        .send(Action::Scan)
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
    let id = DeviceId("mock-freebuds".into());
    let other = DeviceId("mock-ear-a".into());
    let started = std::time::Instant::now();
    let slow = worker
        .send(Action::Simulate(id.clone(), MockScenario::SlowResponse))
        .unwrap();
    let queued = worker
        .send(Action::Request(other.clone(), Command::Eq(Equalizer::Bass)))
        .unwrap();
    slow.blocking_recv().unwrap().unwrap();
    assert!(started.elapsed() >= std::time::Duration::from_secs(2));
    queued.blocking_recv().unwrap().unwrap();
    // The delay is consumed by one response, and the next command stays valid.
    worker
        .send(Action::Request(id, Command::Anc(NoiseControlMode::Off)))
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
    let snapshot = worker.store.snapshot();
    assert!(snapshot.error.is_none());
    assert!(
        snapshot
            .devices
            .iter()
            .all(|d| d.connection == Connection::Connected)
    );
    assert_eq!(
        snapshot.devices.iter().find(|d| d.id == other).unwrap().eq,
        Some(Equalizer::Bass)
    );
}

#[test]
fn all_profiles_survive_a_round_trip_without_cross_talk() {
    let worker = Controller::spawn(true);
    let run = |action| {
        worker
            .send(action)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap()
    };
    run(Action::Scan);
    let initial = worker.store.snapshot();
    assert_eq!(initial.devices.len(), DeviceModel::CATALOG.len());
    // Levels representable even by headsets which report in fifths.
    let level = |i: usize| (i % 5 + 1) as u8 * 20;
    for (i, d) in initial.devices.iter().enumerate() {
        let id = d.id.clone();
        assert_eq!(d.model, DeviceModel::CATALOG[i].1);
        assert_eq!(d.model.single_cell(), d.battery.left.is_none());
        assert_eq!(d.capabilities.anc, d.anc.is_some());
        assert_eq!(d.capabilities.equalizer, d.eq.is_some());
        run(Action::Disconnect(id.clone()));
        run(Action::Connect(id.clone()));
        run(Action::Level(id.clone(), 0, level(i)));
        if d.capabilities.watch {
            run(Action::Request(id.clone(), Command::Notify(123)));
        }
        if d.capabilities.equalizer {
            for &preset in d.model.presets() {
                run(Action::Request(id.clone(), Command::Eq(preset)));
                assert_eq!(worker.store.snapshot().devices[i].eq, Some(preset));
            }
        }
        if d.capabilities.anc {
            for mode in [
                NoiseControlMode::On,
                NoiseControlMode::Off,
                NoiseControlMode::Transparency,
            ] {
                let op = Command::Anc(mode);
                if d.capabilities.supports(op) {
                    run(Action::Request(id.clone(), op));
                    assert_eq!(worker.store.snapshot().devices[i].anc, Some(mode));
                } else {
                    assert!(matches!(
                        worker
                            .send(Action::Request(id.clone(), op))
                            .unwrap()
                            .blocking_recv()
                            .unwrap(),
                        Err(TransportError::Unsupported(_))
                    ));
                }
            }
        }
    }
    run(Action::Refresh);
    for (i, d) in worker.store.snapshot().devices.iter().enumerate() {
        assert_eq!(d.battery.left.or(d.battery.device), Some(level(i)));
        assert_eq!(
            d.anc,
            d.capabilities
                .anc
                .then_some(if d.model == DeviceModel::BoseQc35 {
                    NoiseControlMode::Off
                } else {
                    NoiseControlMode::Transparency
                })
        );
        assert_eq!(
            d.eq,
            d.capabilities
                .equalizer
                .then(|| *d.model.presets().last().unwrap())
        );
    }
}

struct BlockingScan(Arc<(Mutex<(bool, bool)>, Condvar)>);
impl RadioAdapter for BlockingScan {
    fn scan(&mut self) -> Scan {
        let (state, ready) = &*self.0;
        let mut state = state.lock().unwrap();
        state.0 = true;
        ready.notify_all();
        while !state.1 {
            state = ready.wait(state).unwrap();
        }
        Scan {
            classic: Ok(vec![]),
            ble: Ok(vec![]),
        }
    }

    fn open(&mut self, _: &DeviceId, _: DeviceModel) -> io::Result<Box<dyn Transport>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[test]
fn command_queue_rejects_overflow_and_accepts_work_after_drain() {
    let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let worker = Controller::spawn_with({
        let gate = gate.clone();
        move || BlockingScan(gate)
    });

    let running = worker.send(Action::Scan).unwrap();
    {
        let (state, ready) = &*gate;
        let mut state = state.lock().unwrap();
        while !state.0 {
            state = ready.wait(state).unwrap();
        }
    }

    let queued: Vec<_> = (0..16)
        .map(|_| worker.send(Action::Scan).unwrap())
        .collect();
    assert_eq!(
        worker.send(Action::Scan).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    {
        let (state, ready) = &*gate;
        state.lock().unwrap().1 = true;
        ready.notify_all();
    }
    running.blocking_recv().unwrap().unwrap();
    for completion in queued {
        completion.blocking_recv().unwrap().unwrap();
    }
    worker
        .send(Action::Scan)
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
}

#[cfg(feature = "native")]
mod usb {
    use super::*;
    use plugbay_bt::DeviceManager;
    enum Discovery {
        UsbOnly,
        UsbFailed,
        MissingHelper,
    }
    struct Radio(Discovery);
    struct Headset(usize);
    impl Transport for Headset {
        fn write(&mut self, _: &[u8]) -> io::Result<()> {
            panic!("battery bridge is read-only")
        }
        fn read(&mut self) -> io::Result<Vec<u8>> {
            self.0 += 1;
            match self.0 {
                1 => Ok(vec![]),
                2 => Ok(vec![0]),
                _ => Err(io::ErrorKind::NotFound.into()),
            }
        }
    }
    impl RadioAdapter for Radio {
        fn scan(&mut self) -> Scan {
            match self.0 {
                Discovery::UsbOnly => Scan {
                    classic: Err(io::ErrorKind::NetworkDown.into()),
                    ble: Err(io::ErrorKind::NetworkDown.into()),
                },
                _ => Scan {
                    classic: Ok(vec![(id(), DeviceModel::SonyXm5)]),
                    ble: Ok(vec![]),
                },
            }
        }
        fn usb(&mut self) -> io::Result<Vec<(DeviceId, String)>> {
            match self.0 {
                Discovery::UsbOnly => Ok(vec![(DeviceId("usb:1038:12ad".into()), "Arctis".into())]),
                Discovery::UsbFailed => Err(io::ErrorKind::PermissionDenied.into()),
                Discovery::MissingHelper => Ok(vec![]),
            }
        }
        fn open(&mut self, _: &DeviceId, model: DeviceModel) -> io::Result<Box<dyn Transport>> {
            assert_eq!(model, DeviceModel::UsbHeadset);
            Ok(Box::new(Headset(0)))
        }
    }
    #[test]
    fn usb_works_with_bluetooth_off_and_reports_unplug() {
        let mut hub = DeviceManager::with_adapter(Radio(Discovery::UsbOnly));
        hub.apply(Action::Scan).unwrap();
        assert!(matches!(
            hub.scan_warning(),
            Some(("Bluetooth", TransportError::Scan { .. }))
        ));
        assert_eq!(hub.snapshot.devices[0].name, "Arctis");
        let id = hub.snapshot.devices[0].id.clone();
        hub.apply(Action::Connect(id.clone())).unwrap();
        hub.apply(Action::Scan).unwrap();
        assert!(!hub.snapshot.bluetooth);
        assert_eq!(hub.snapshot.devices.len(), 1);
        assert_eq!(hub.snapshot.devices[0].battery.device, None);
        assert!(matches!(
            hub.apply(Action::Request(id, Command::ReadAnc)),
            Err(TransportError::Unsupported(_))
        ));
        hub.apply(Action::Refresh).unwrap();
        assert_eq!(hub.snapshot.devices[0].battery.device, Some(0));
        assert!(matches!(
            hub.apply(Action::Refresh),
            Err(TransportError::Usb(_))
        ));
        assert_eq!(hub.snapshot.devices[0].connection, Connection::Disconnected);
    }
    #[test]
    fn bluetooth_survives_absent_or_failed_usb_helper() {
        for mode in [Discovery::MissingHelper, Discovery::UsbFailed] {
            let failed = matches!(mode, Discovery::UsbFailed);
            let mut hub = DeviceManager::with_adapter(Radio(mode));
            hub.apply(Action::Scan).unwrap();
            assert!(hub.snapshot.bluetooth);
            assert_eq!(hub.snapshot.devices[0].id, id());
            assert_eq!(hub.snapshot.error.is_some(), failed);
            if failed {
                assert!(matches!(
                    hub.scan_warning(),
                    Some(("USB HID", TransportError::Usb(_)))
                ));
            }
        }
    }
}

#[test]
fn dropping_controller_cancels_queued_work_without_waiting_for_scan() {
    let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let worker = Controller::spawn_with({
        let gate = gate.clone();
        move || BlockingScan(gate)
    });
    let running = worker.send(Action::Scan).unwrap();
    let (state, ready) = &*gate;
    let mut locked = ready
        .wait_timeout_while(
            state.lock().unwrap(),
            std::time::Duration::from_secs(3),
            |s| !s.0,
        )
        .unwrap()
        .0;
    assert!(locked.0);
    let queued = worker.send(Action::Scan).unwrap();
    drop(worker);
    locked.1 = true;
    ready.notify_all();
    drop(locked);
    running.blocking_recv().unwrap().unwrap();
    assert!(queued.blocking_recv().is_err());
}

#[test]
fn disconnect_during_open_drops_the_link_before_handshake() {
    struct Opening(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
    impl RadioAdapter for Opening {
        fn scan(&mut self) -> Scan {
            Adapter { first: false }.scan()
        }
        fn open(&mut self, _: &DeviceId, _: DeviceModel) -> io::Result<Box<dyn Transport>> {
            self.0.send(()).unwrap();
            self.1
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            struct Unused;
            impl Transport for Unused {
                fn write(&mut self, _: &[u8]) -> io::Result<()> {
                    panic!("superseded write")
                }
                fn read(&mut self) -> io::Result<Vec<u8>> {
                    panic!("superseded read")
                }
            }
            Ok(Box::new(Unused))
        }
    }
    let (started, ready) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let worker = Controller::spawn_with(move || Opening(started, wait));
    worker
        .send(Action::Scan)
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
    let opening = worker.send(Action::Connect(id())).unwrap();
    ready
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    let closing = worker.send(Action::Disconnect(id())).unwrap();
    release.send(()).unwrap();
    assert!(matches!(
        opening.blocking_recv().unwrap(),
        Err(TransportError::Disconnected(_))
    ));
    closing.blocking_recv().unwrap().unwrap();
    let snap = worker.store.snapshot();
    assert_eq!(snap.devices[0].connection, Connection::Disconnected);
    assert!(snap.devices[0].last_sync.is_none());
}

#[test]
fn dropping_controller_during_refresh_stops_before_next_wire_operation() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };
    use std::time::Duration;
    struct GatedLink {
        peer: MockTransport,
        calls: Arc<AtomicUsize>,
        started: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }
    impl Transport for GatedLink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.peer.write(bytes)
        }
        fn read(&mut self) -> io::Result<Vec<u8>> {
            // Three initial FreeBuds reads: battery, ANC, EQ. Block the first poll.
            if self.calls.load(Ordering::SeqCst) == 4 {
                self.started.send(()).unwrap();
                self.release.recv_timeout(Duration::from_secs(3)).unwrap();
            }
            self.peer.read()
        }
    }
    struct Radio(Option<GatedLink>);
    impl RadioAdapter for Radio {
        fn scan(&mut self) -> Scan {
            Scan {
                classic: Ok(vec![(id(), DeviceModel::HuaweiFreeBuds5i)]),
                ble: Ok(vec![]),
            }
        }
        fn open(&mut self, _: &DeviceId, _: DeviceModel) -> io::Result<Box<dyn Transport>> {
            Ok(Box::new(self.0.take().unwrap()))
        }
    }
    let (started, wait) = mpsc::channel();
    let (go, release) = mpsc::channel();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let worker = Controller::spawn_with(move || {
        Radio(Some(GatedLink {
            peer: MockTransport::new(DeviceModel::HuaweiFreeBuds5i, [60, 70, 80]),
            calls,
            started,
            release,
        }))
    });
    for action in [Action::Scan, Action::Connect(id())] {
        worker
            .send(action)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
    }
    let refresh = worker.send(Action::Refresh).unwrap();
    wait.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(worker);
    go.send(()).unwrap();
    assert!(matches!(
        refresh.blocking_recv().unwrap(),
        Err(TransportError::Disconnected(_))
    ));
    assert_eq!(count.load(Ordering::SeqCst), 4);
}
